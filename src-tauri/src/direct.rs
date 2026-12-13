use super::{emit_chunk, emit_status_reset, ApiChatResult, ApiChatUsage, ApiProfile, Turn};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    env,
    ffi::OsString,
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};
use tauri::AppHandle;

pub(super) fn supported(provider: &str) -> bool {
    matches!(provider, "codex" | "antigravity" | "grok" | "opencode")
}

pub(super) fn sanitize_model(raw: &str) -> Result<Option<String>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "CLI 默认模型" {
        return Ok(None);
    }
    if trimmed.len() > 200
        || trimmed.starts_with('-')
        || !trimmed.bytes().all(|c| c.is_ascii_graphic())
    {
        return Err("直连模型名称格式无效（仅允许可见 ASCII 字符且不能以 - 开头）".into());
    }
    Ok(Some(trimmed.to_owned()))
}

fn is_allowed_env_for_provider(provider: &str, upper_name: &str) -> bool {
    let prefixes: &[&str] = match provider {
        "codex" => &["OPENAI_", "CODEX_"],
        "antigravity" => &["ANTIGRAVITY_", "AGY_", "GOOGLE_", "GEMINI_"],
        "grok" => &["XAI_", "GROK_"],
        "opencode" => &["OPENCODE_"],
        _ => &[],
    };
    prefixes.iter().any(|p| upper_name.starts_with(p))
}

fn is_sensitive_env_name(upper_name: &str) -> bool {
    upper_name == "SSLKEYLOGFILE"
        || upper_name.ends_with("_API_KEY")
        || upper_name.ends_with("_BASE_URL")
        || upper_name.ends_with("_API_BASE")
        || upper_name.ends_with("_SECRET_KEY")
}

fn foreign_env_keys<I>(provider: &str, keys: I) -> Vec<OsString>
where
    I: IntoIterator<Item = OsString>,
{
    keys.into_iter()
        .filter(|key| {
            let upper = key.to_string_lossy().to_ascii_uppercase();
            is_sensitive_env_name(&upper) && !is_allowed_env_for_provider(provider, &upper)
        })
        .collect()
}

fn scrub_foreign_env(cmd: &mut Command, provider: &str) {
    for key in foreign_env_keys(provider, env::vars_os().map(|(k, _)| k)) {
        cmd.env_remove(key);
    }
}

fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    let clean: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if clean.is_empty() || clean.len() % 4 != 0 {
        return Err("图片 Base64 数据长度无效".into());
    }
    let val = |b: u8| -> Result<u8, String> {
        match b {
            b'A'..=b'Z' => Ok(b - b'A'),
            b'a'..=b'z' => Ok(b - b'a' + 26),
            b'0'..=b'9' => Ok(b - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err("图片 Base64 数据包含非法字符".into()),
        }
    };
    let mut out = Vec::with_capacity(clean.len() / 4 * 3);
    for (i, chunk) in clean.chunks_exact(4).enumerate() {
        let is_last = (i + 1) * 4 == clean.len();
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        if chunk[2] == b'=' {
            if !is_last || chunk[3] != b'=' {
                return Err("图片 Base64 填充无效".into());
            }
            out.push((a << 2) | (b >> 4));
        } else if chunk[3] == b'=' {
            if !is_last {
                return Err("图片 Base64 填充无效".into());
            }
            let c = val(chunk[2])?;
            out.push((a << 2) | (b >> 4));
            out.push((b << 4) | (c >> 2));
        } else {
            let c = val(chunk[2])?;
            let d = val(chunk[3])?;
            out.push((a << 2) | (b >> 4));
            out.push((b << 4) | (c >> 2));
            out.push((c << 6) | d);
        }
    }
    Ok(out)
}

fn image_ext_for_mime(mime: &str) -> Result<&'static str, String> {
    match mime.trim() {
        "image/png" => Ok("png"),
        "image/jpeg" => Ok("jpg"),
        "image/webp" => Ok("webp"),
        "image/gif" => Ok("gif"),
        _ => Err("不支持的图片格式（仅支持 PNG/JPEG/WEBP/GIF）".into()),
    }
}

struct TempFiles(Vec<PathBuf>);

impl Drop for TempFiles {
    fn drop(&mut self) {
        for p in &self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

fn prepare_direct_images(
    provider: &str,
    messages: &[Turn],
    cwd: &Path,
    id: &str,
) -> Result<TempFiles, String> {
    let mut paths = Vec::new();
    for (idx, turn) in messages.iter().enumerate() {
        if turn.images.is_empty() {
            continue;
        }
        if idx + 1 != messages.len() || turn.role != "user" {
            return Err("仅当前发送的用户消息支持附带图片".into());
        }
        if provider != "codex" {
            return Err(
                "目前直连 CLI 仅 Codex 支持原生图片附件，其他直连模式请改用文本文件或视觉 API"
                    .into(),
            );
        }
        if turn.images.len() > 3 {
            return Err("单次最多支持 3 张图片".into());
        }
        let safe_id: String = id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .take(32)
            .collect();
        let prefix = if safe_id.is_empty() {
            "img".to_owned()
        } else {
            safe_id
        };
        for (img_idx, img) in turn.images.iter().enumerate() {
            let ext = image_ext_for_mime(&img.mime)?;
            let bytes = decode_base64(&img.data_base64)?;
            if bytes.is_empty() || bytes.len() > 5 * 1024 * 1024 {
                return Err("单张图片大小须在 5MB 以内".into());
            }
            let path = cwd.join(format!("tmp_img_{prefix}_{img_idx}.{ext}"));
            std::fs::write(&path, bytes).map_err(|_| "写入临时图片附件失败")?;
            paths.push(path);
        }
    }
    Ok(TempFiles(paths))
}

fn validate_direct_turns(messages: &[Turn]) -> Result<(), String> {
    if messages.is_empty() || messages.len() > 22 {
        return Err("直连对话过长或格式无效，请缩短消息或新建上下文".into());
    }
    let mut chat_count = 0usize;
    for (idx, m) in messages.iter().enumerate() {
        match m.role.as_str() {
            "system" => {
                if idx != 0 || !m.images.is_empty() {
                    return Err("系统提示词位置或格式无效".into());
                }
            }
            "user" | "assistant" => {
                chat_count += 1;
            }
            _ => return Err("直连对话格式无效".into()),
        }
    }
    if chat_count == 0
        || chat_count > 21
        || messages.last().is_none_or(|m| m.role != "user")
        || json!(messages).to_string().len() > 512 * 1024
    {
        return Err("直连对话过长或格式无效，请缩短消息或新建上下文".into());
    }
    Ok(())
}

struct DirectRunOptions<'a> {
    v2: bool,
    model: Option<&'a str>,
    images: &'a [PathBuf],
    strict_readonly_fallback: bool,
}

fn build_direct_prompt(
    messages: &[Turn],
    bound_work_dir: Option<&Path>,
    blocked_retry_tools: Option<&[String]>,
) -> String {
    let (system_prompt, history) = if messages.first().is_some_and(|m| m.role == "system") {
        (Some(messages[0].content.trim()), &messages[1..])
    } else {
        (None, messages)
    };
    let history_json = json!(history
        .iter()
        .map(|t| json!({ "role": t.role, "content": t.content }))
        .collect::<Vec<_>>());
    let dir_notice = bound_work_dir
        .map(|dir| {
            format!(
                "当前已绑定项目只读工作目录：{}。你可以在只读/Plan 边界内直接读取该目录下的文件回答问题，但禁止修改工作区文件或执行破坏性命令。\n",
                dir.to_string_lossy()
            )
        })
        .unwrap_or_default();
    let retry_notice = blocked_retry_tools
        .filter(|tools| !tools.is_empty())
        .map(|tools| {
            format!(
                "注意：无交互模式已拦截以下需要弹窗审批的工具（{}）。请勿再次调用这些工具，直接基于已有对话材料与可读文件完成分析并给出独立结论。\n",
                tools.join("、")
            )
        })
        .unwrap_or_default();
    let base_guard = "当前处于无交互只读/Plan 对话模式（后台无法弹窗审批终端命令或未预授权的外部/MCP 工具），禁止修改工作区文件或执行破坏性命令。\n请优先基于对话材料与只读目录文件在单轮内一次性给出完整分析与最终结论，不要停留在“我先去核对/查询……”之类的过渡句。\n";
    match system_prompt.filter(|s| !s.is_empty()) {
        Some(sys) => format!(
            "{base_guard}{dir_notice}{retry_notice}系统提示词/上下文约束：\n{sys}\n\n请仅回复最后一条用户消息。以下是本话题的对话记录（JSON）：\n{history_json}"
        ),
        None => format!(
            "{base_guard}{dir_notice}{retry_notice}请仅回复最后一条用户消息。以下是本话题的对话记录（JSON）：\n{history_json}"
        ),
    }
}

#[cfg(any(windows, test))]
fn find_opencode_windows_npm(modules: &Path, arch: &str) -> Option<PathBuf> {
    for direct_rel in [
        "@opencode/cli/bin/opencode.exe",
        "opencode-ai/bin/opencode.exe",
    ] {
        let path = modules.join(direct_rel);
        if path.is_file() {
            return Some(path);
        }
    }
    let arches: &[&str] = if arch == "arm64" {
        &["arm64", "x64"]
    } else {
        &[arch]
    };
    for root in ["@opencode/cli/node_modules", "opencode-ai/node_modules", ""] {
        let base = if root.is_empty() {
            modules.to_path_buf()
        } else {
            modules.join(root)
        };
        for target_arch in arches {
            for pkg in [
                format!("@opencode/cli-windows-{target_arch}"),
                format!("@opencode/cli-windows-{target_arch}-baseline"),
                format!("opencode-windows-{target_arch}"),
                format!("@opencode/opencode-windows-{target_arch}"),
                format!("opencode-windows-{target_arch}-baseline"),
                format!("@opencode/opencode-windows-{target_arch}-baseline"),
            ] {
                let path = base.join(pkg).join("bin/opencode.exe");
                if path.is_file() {
                    return Some(path);
                }
            }
        }
    }
    None
}

// Never run a shell, npm .cmd wrapper or a path supplied by a conversation.
pub(super) fn executable(provider: &str) -> Result<PathBuf, String> {
    let name = match provider {
        "antigravity" => "agy",
        "codex" | "grok" | "opencode" => provider,
        _ => return Err("未知 CLI".into()),
    };
    let mut dirs = Vec::new();
    if let Some(home) = env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) {
        let home = PathBuf::from(home);
        dirs.push(home.join(format!(".{name}/bin")));
        dirs.push(home.join(".local/bin"));
    }
    #[cfg(windows)]
    if let Some(local) = env::var_os("LOCALAPPDATA") {
        dirs.push(PathBuf::from(local).join(format!("{name}/bin")));
    }
    if let Some(path) = env::var_os("PATH") {
        dirs.extend(env::split_paths(&path));
    }
    #[cfg(not(windows))]
    dirs.extend([
        "/opt/homebrew/bin".into(),
        "/usr/local/bin".into(),
        "/usr/bin".into(),
    ]);
    for dir in dirs.into_iter().filter(|d| d.is_absolute()) {
        let bin = dir.join(format!("{name}{}", env::consts::EXE_SUFFIX));
        if bin.is_file() {
            return Ok(bin);
        }
        #[cfg(windows)]
        {
            let modules = dir.join("node_modules");
            if !modules.is_dir() {
                continue;
            }
            let arch = if cfg!(target_arch = "aarch64") {
                "arm64"
            } else {
                "x64"
            };
            if name == "codex" {
                let triple = format!("{}-pc-windows-msvc", env::consts::ARCH);
                for root in [modules.join("@openai/codex/node_modules"), modules.clone()] {
                    for sub in ["bin", "codex"] {
                        let path = root.join(format!(
                            "@openai/codex-win32-{arch}/vendor/{triple}/{sub}/codex.exe"
                        ));
                        if path.is_file() {
                            return Ok(path);
                        }
                    }
                }
            }
            if name == "opencode" {
                if let Some(path) = find_opencode_windows_npm(&modules, arch) {
                    return Ok(path);
                }
            }
        }
    }
    Err(format!(
        "未找到 {name}，请确认官方 CLI 已安装并在 PATH 中，然后重启 Mayflower"
    ))
}

fn cli_work_dir(provider: &str) -> Result<PathBuf, String> {
    let home = env::var_os(if cfg!(windows) {
        "LOCALAPPDATA"
    } else {
        "HOME"
    })
    .ok_or("找不到本机用户目录")?;
    let cwd = PathBuf::from(home).join(".mayflower/cli").join(provider);
    std::fs::create_dir_all(&cwd).map_err(|_| "无法创建 CLI 工作目录")?;
    Ok(cwd)
}

fn opencode_major(bin: &std::path::Path, cwd: &std::path::Path, id: &str) -> Result<u8, String> {
    let mut probe = Command::new(bin);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        probe.creation_flags(0x08000000);
    }
    probe
        .current_dir(cwd)
        .env("OPENCODE_DISABLE_AUTOUPDATE", "true")
        .arg("--version");
    scrub_foreign_env(&mut probe, "opencode");
    let raw = super::exchange(
        probe,
        id.to_owned(),
        String::new(),
        "无法启动 OpenCode",
        "无法确认 OpenCode 版本",
    )?;
    String::from_utf8_lossy(&raw)
        .split_whitespace()
        .find_map(|s| {
            s.trim_start_matches('v')
                .split_once('.')?
                .0
                .parse::<u8>()
                .ok()
        })
        .filter(|n| matches!(n, 1 | 2))
        .ok_or_else(|| "仅支持 OpenCode 1.x 和 2.x".into())
}

fn configure(cmd: &mut Command, provider: &str, opts: &DirectRunOptions<'_>) -> Result<(), String> {
    match provider {
        "codex" => {
            cmd.args([
                "exec",
                "--ephemeral",
                "--skip-git-repo-check",
                "--sandbox",
                "read-only",
                "--color",
                "never",
            ]);
            if let Some(m) = opts.model {
                cmd.args(["-m", m]);
            }
            for img in opts.images {
                cmd.arg("-i").arg(img);
            }
            cmd.arg("-");
        }
        "antigravity" => {
            cmd.args([
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--mode",
                "plan",
                "--sandbox",
                "--print-timeout",
                "175s",
            ]);
            if opts.strict_readonly_fallback {
                cmd.arg("--disable-slash-commands");
            }
            if let Some(m) = opts.model {
                cmd.args(["--model", m]);
            }
        }
        "grok" => {
            cmd.args([
                "--no-memory",
                "--permission-mode",
                "plan",
                "--no-subagents",
                "--output-format",
                "streaming-json",
            ]);
            #[cfg(not(windows))]
            cmd.args(["--sandbox", "enabled"]);
            if opts.strict_readonly_fallback {
                cmd.args(["--tools", "read_file,list_dir,grep"]);
            }
            if let Some(m) = opts.model {
                cmd.args(["-m", m]);
            }
            cmd.arg("-p");
        }
        "opencode" => {
            cmd.args(["run", "--format", "json", "--agent", "plan"])
                .env("OPENCODE_DISABLE_AUTOUPDATE", "true");
            if opts.v2 {
                cmd.arg("--standalone");
            }
            if let Some(m) = opts.model {
                cmd.args(["-m", m]);
            }
        }
        _ => return Err("未知 CLI".into()),
    }
    scrub_foreign_env(cmd, provider);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    Ok(())
}

fn parse_usage_obj(data: &Value) -> Option<ApiChatUsage> {
    let u = data.get("usage").filter(|u| u.is_object())?;
    let input_tokens = u.get("input_tokens").and_then(|v| v.as_u64());
    let output_tokens = u.get("output_tokens").and_then(|v| v.as_u64());
    let total_tokens = u.get("total_tokens").and_then(|v| v.as_u64()).or_else(|| {
        input_tokens
            .zip(output_tokens)
            .map(|(i, o)| i.saturating_add(o))
    });
    if input_tokens.is_none() && output_tokens.is_none() && total_tokens.is_none() {
        return None;
    }
    Some(ApiChatUsage {
        input_tokens,
        output_tokens,
        total_tokens,
    })
}

fn stream_line_delta(provider: &str, line: &str) -> (Option<String>, Option<String>) {
    if provider == "codex" {
        return if line.is_empty() {
            (None, None)
        } else {
            (Some(line.to_owned()), None)
        };
    }
    let Ok(event) = serde_json::from_str::<Value>(line.trim()) else {
        return (None, None);
    };
    if provider == "antigravity" && event["event"] == "step_update" {
        let step = &event["step_update"];
        let delta = step["text_delta"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let step_type = step["step_type"].as_str().unwrap_or("");
        if step_type == "agent_response" {
            return (delta, None);
        }
        if step_type.contains("think") || step_type.contains("reason") {
            return (None, delta);
        }
    }
    if provider == "grok" {
        let kind = event["type"].as_str().unwrap_or("");
        let data = event["data"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        if kind == "text" {
            return (data, None);
        }
        if kind == "thought" {
            return (None, data);
        }
    }
    if provider == "opencode" {
        let kind = event["type"].as_str().unwrap_or("");
        let text = event["part"]["text"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        if kind == "text" {
            return (text, None);
        }
        if kind == "reasoning" {
            return (None, text);
        }
    }
    (None, None)
}

#[derive(Debug)]
enum DirectParseOutcome {
    Completed(ApiChatResult),
    HeadlessBlocked { blocked_tools: Vec<String> },
}

fn sanitize_tool_label(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(80)
        .collect();
    if cleaned.is_empty() {
        "未授权工具".into()
    } else {
        cleaned
    }
}

fn push_unique_label(out: &mut Vec<String>, seen: &mut HashSet<String>, label: &str) {
    let clean = sanitize_tool_label(label);
    if seen.insert(clean.clone()) {
        out.push(clean);
    }
}

fn extract_grok_stderr_blocked_tools(stderr_text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for line in stderr_text.lines() {
        let lower = line.to_ascii_lowercase();
        if let Some(pos) = lower.find("permission required:") {
            let after = line[pos + "permission required:".len()..].trim();
            if let Some(tool) = after.split_whitespace().next() {
                push_unique_label(&mut out, &mut seen, tool);
            }
        }
    }
    out
}

fn sanitize_stderr_hint(stderr: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(stderr);
    let compact: String = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" | ");
    if compact.is_empty() {
        return None;
    }
    let cleaned: String = compact
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let lower = cleaned.to_ascii_lowercase();
    if [
        "sk-",
        "bearer ",
        "api_key=",
        "token=",
        "password=",
        "secret=",
    ]
    .iter()
    .any(|pat| lower.contains(pat))
    {
        return None;
    }
    let truncated: String = cleaned.trim().chars().take(180).collect();
    if truncated.is_empty() {
        None
    } else {
        Some(truncated)
    }
}

fn parse_direct_outcome(
    provider: &str,
    stdout: &[u8],
    stderr: &[u8],
    duration_ms: u64,
) -> Result<DirectParseOutcome, String> {
    let raw = std::str::from_utf8(stdout).map_err(|_| "CLI 输出编码异常")?;
    let stderr_text = String::from_utf8_lossy(stderr);
    let mut result = String::new();
    let mut streamed_text = String::new();
    let mut reasoning = String::new();
    let mut usage: Option<ApiChatUsage> = None;

    if provider == "codex" {
        result = raw.trim().to_owned();
    } else if provider == "grok" {
        let mut saw_json = false;
        let mut stop_reason: Option<String> = None;
        let mut call_names: std::collections::HashMap<String, String> =
            std::collections::HashMap::new();
        let mut failed_tools: Vec<String> = Vec::new();
        let mut seen_failed: HashSet<String> = HashSet::new();

        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(event) = serde_json::from_str::<Value>(trimmed) else {
                continue;
            };
            saw_json = true;
            match event["type"].as_str().unwrap_or("") {
                "error" => return Err("Grok CLI 返回错误，请检查本机登录和模型权限".into()),
                "text" => {
                    if let Some(t) = event["data"].as_str() {
                        result.push_str(t);
                    }
                }
                "thought" => {
                    if let Some(t) = event["data"].as_str() {
                        reasoning.push_str(t);
                    }
                }
                "tool_call" => {
                    if let Some(call_id) = event["toolCallId"].as_str() {
                        let tool_name = if event["toolName"] == "use_tool" {
                            event["rawInput"]["tool_name"]
                                .as_str()
                                .or_else(|| event["toolName"].as_str())
                        } else {
                            event["toolName"]
                                .as_str()
                                .or_else(|| event["title"].as_str())
                        };
                        if let Some(name) = tool_name {
                            call_names.insert(call_id.to_owned(), sanitize_tool_label(name));
                        }
                    }
                }
                "tool_call_update" => {
                    if event["status"].as_str() == Some("failed") {
                        if let Some(call_id) = event["toolCallId"].as_str() {
                            if let Some(name) = call_names.get(call_id) {
                                push_unique_label(&mut failed_tools, &mut seen_failed, name);
                            }
                        }
                    }
                }
                "usage" => {
                    usage = parse_usage_obj(&event).or(usage);
                }
                "end" => {
                    stop_reason = event["stopReason"].as_str().map(str::to_owned);
                    usage = parse_usage_obj(&event).or(usage);
                }
                _ => {}
            }
        }

        if !saw_json {
            result = raw.trim().to_owned();
        } else if stop_reason.as_deref() == Some("cancelled") {
            let mut blocked = extract_grok_stderr_blocked_tools(&stderr_text);
            if blocked.is_empty() {
                blocked = failed_tools;
            }
            if blocked.is_empty() {
                blocked.push("需要交互审批的工具".into());
            }
            return Ok(DirectParseOutcome::HeadlessBlocked {
                blocked_tools: blocked,
            });
        }
    } else {
        let mut denied_actions: Vec<String> = Vec::new();
        let mut seen_denied: HashSet<String> = HashSet::new();

        for line in raw.lines() {
            let Ok(event) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            if event["type"] == "error" || event["event"] == "error" {
                return Err("CLI 返回错误，请检查本机登录和模型权限".into());
            }
            if provider == "antigravity" {
                if event["event"] == "step_update" {
                    let step = &event["step_update"];
                    let step_type = step["step_type"].as_str().unwrap_or("");
                    if step_type == "agent_response" {
                        if let Some(delta) = step["text_delta"].as_str() {
                            streamed_text.push_str(delta);
                        }
                    } else if (step_type.contains("think") || step_type.contains("reason"))
                        && step["text_delta"].as_str().is_some()
                    {
                        reasoning.push_str(step["text_delta"].as_str().unwrap_or_default());
                    }
                }
                if event["event"] == "result" {
                    let data = event
                        .get("result")
                        .filter(|r| r.is_object())
                        .unwrap_or(&event);
                    if data["status"]
                        .as_str()
                        .is_some_and(|s| !s.is_empty() && !s.eq_ignore_ascii_case("success"))
                    {
                        return Err("Antigravity 请求未完成，请检查登录和权限".into());
                    }
                    result = data["response"].as_str().unwrap_or_default().trim().into();
                    if result.is_empty() && !streamed_text.trim().is_empty() {
                        result = streamed_text.trim().into();
                    }
                    usage = parse_usage_obj(data).or(usage);
                    if let Some(items) = data
                        .get("denied_actions")
                        .or_else(|| event.get("denied_actions"))
                        .and_then(|v| v.as_array())
                    {
                        for item in items {
                            if let Some(label) = item
                                .get("display_name")
                                .or_else(|| item.get("action"))
                                .and_then(|v| v.as_str())
                            {
                                push_unique_label(&mut denied_actions, &mut seen_denied, label);
                            }
                        }
                    }
                }
            }
            if provider == "opencode" {
                if event["type"] == "text" {
                    if let Some(t) = event["part"]["text"].as_str() {
                        result.push_str(t);
                    }
                } else if event["type"] == "reasoning" {
                    if let Some(t) = event["part"]["text"].as_str() {
                        reasoning.push_str(t);
                    }
                }
            }
        }

        if provider == "antigravity" && result.trim().is_empty() && !denied_actions.is_empty() {
            return Ok(DirectParseOutcome::HeadlessBlocked {
                blocked_tools: denied_actions,
            });
        }
    }

    if result.trim().is_empty() {
        if let Some(hint) = sanitize_stderr_hint(stderr) {
            return Err(format!(
                "CLI 未返回文字，请检查登录、默认模型和权限（{hint}）"
            ));
        }
        return Err("CLI 未返回文字，请检查登录、默认模型和权限".into());
    }
    Ok(DirectParseOutcome::Completed(ApiChatResult {
        content: result.trim().to_owned(),
        reasoning: if reasoning.trim().is_empty() {
            None
        } else {
            Some(reasoning)
        },
        usage,
        duration_ms,
    }))
}

#[allow(dead_code)]
fn parse_direct_result(
    provider: &str,
    bytes: &[u8],
    duration_ms: u64,
) -> Result<ApiChatResult, String> {
    match parse_direct_outcome(provider, bytes, &[], duration_ms)? {
        DirectParseOutcome::Completed(res) => Ok(res),
        DirectParseOutcome::HeadlessBlocked { blocked_tools } => Err(format!(
            "CLI 请求被无交互权限策略拦截（{}）",
            blocked_tools.join("、")
        )),
    }
}

fn push_unique(out: &mut Vec<String>, seen: &mut HashSet<String>, candidate: &str) {
    let trimmed = candidate.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('-')
        || !trimmed.bytes().all(|c| c.is_ascii_graphic())
    {
        return;
    }
    if seen.insert(trimmed.to_owned()) {
        out.push(trimmed.to_owned());
    }
}

fn parse_agy_models(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let id = if let Some((left, _)) = trimmed.split_once('\t') {
            left.trim()
        } else if !trimmed.contains(' ') {
            trimmed
        } else {
            continue;
        };
        push_unique(&mut out, &mut seen, id);
    }
    out
}

fn parse_grok_models(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed
            .strip_prefix("* ")
            .or_else(|| trimmed.strip_prefix("- "))
        else {
            continue;
        };
        if let Some(id) = rest.split_whitespace().next() {
            push_unique(&mut out, &mut seen, id);
        }
    }
    out
}

fn parse_opencode_models(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.contains(' ') {
            continue;
        }
        push_unique(&mut out, &mut seen, trimmed);
    }
    out
}

pub(super) fn list_models(provider: &str) -> Result<Vec<String>, String> {
    let bin = executable(provider)?;
    if provider == "codex" {
        return Ok(Vec::new());
    }
    let cwd = cli_work_dir(provider)?;
    let mut cmd = Command::new(bin);
    cmd.current_dir(&cwd);
    match provider {
        "antigravity" | "grok" | "opencode" => {
            cmd.arg("models");
            if provider == "opencode" {
                cmd.env("OPENCODE_DISABLE_AUTOUPDATE", "true");
            }
        }
        _ => return Err("未知 CLI".into()),
    }
    scrub_foreign_env(&mut cmd, provider);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let id = format!(
        "cli_models_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    let raw = super::exchange(
        cmd,
        id,
        String::new(),
        "无法启动本机 CLI",
        "获取 CLI 模型列表失败或超时，请检查本机登录状态",
    )?;
    let text = String::from_utf8_lossy(&raw);
    Ok(match provider {
        "antigravity" => parse_agy_models(&text),
        "grok" => parse_grok_models(&text),
        "opencode" => parse_opencode_models(&text),
        _ => Vec::new(),
    })
}

fn resolve_exec_work_dir(raw: Option<&str>) -> Option<PathBuf> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        return None;
    }
    let canon = PathBuf::from(trimmed).canonicalize().ok()?;
    if canon.is_dir() {
        Some(canon)
    } else {
        None
    }
}

fn execute_direct_attempt(
    bin: &Path,
    exec_cwd: &Path,
    provider: &str,
    opts: &DirectRunOptions<'_>,
    messages: &[Turn],
    bound_work_dir: Option<&Path>,
    blocked_retry_tools: Option<&[String]>,
    req_id: &str,
    app: Option<&AppHandle>,
    duration_started: Instant,
) -> Result<DirectParseOutcome, String> {
    let mut cmd = Command::new(bin);
    configure(&mut cmd, provider, opts)?;
    cmd.current_dir(exec_cwd);
    let prompt = build_direct_prompt(messages, bound_work_dir, blocked_retry_tools);
    let input = if provider == "antigravity" {
        format!("{}\n", json!({"event":"user","message":{"content":prompt}}))
    } else {
        prompt
    };
    let req_id_emit = req_id.to_owned();
    let output = super::exchange_streaming_with_stderr(
        cmd,
        req_id.to_owned(),
        input,
        "无法启动本机 CLI",
        "CLI 执行失败或超时，请检查 CLI 版本、登录状态和模型权限",
        |line_bytes| {
            if let Ok(line_str) = std::str::from_utf8(line_bytes) {
                let (delta, reasoning_delta) = stream_line_delta(provider, line_str);
                emit_chunk(app, &req_id_emit, delta, reasoning_delta);
            }
        },
    )?;
    parse_direct_outcome(
        provider,
        &output.stdout,
        &output.stderr,
        duration_started.elapsed().as_millis() as u64,
    )
}

pub(super) fn run(
    profile: &ApiProfile,
    messages: &[Turn],
    id: String,
    work_dir: Option<&str>,
    app: Option<&AppHandle>,
) -> Result<ApiChatResult, String> {
    let started = Instant::now();
    validate_direct_turns(messages)?;
    let provider = profile.provider.as_str();
    let model = sanitize_model(&profile.model)?;
    let bin = executable(provider)?;
    let temp_dir = cli_work_dir(provider)?;
    let bound_work_dir = resolve_exec_work_dir(work_dir);
    let exec_cwd = bound_work_dir.as_deref().unwrap_or(&temp_dir);
    let temp_images = prepare_direct_images(provider, messages, &temp_dir, &id)?;
    let v2 = provider == "opencode" && opencode_major(&bin, exec_cwd, &id)? == 2;
    let first_opts = DirectRunOptions {
        v2,
        model: model.as_deref(),
        images: &temp_images.0,
        strict_readonly_fallback: false,
    };
    match execute_direct_attempt(
        &bin,
        exec_cwd,
        provider,
        &first_opts,
        messages,
        bound_work_dir.as_deref(),
        None,
        &id,
        app,
        started,
    )? {
        DirectParseOutcome::Completed(res) => Ok(res),
        DirectParseOutcome::HeadlessBlocked { blocked_tools } => {
            let blocked_label = blocked_tools.join("、");
            emit_status_reset(
                app,
                &id,
                &format!("无交互模式拦截了 {blocked_label}，正在纯只读模式重新生成结论…"),
            );
            let retry_opts = DirectRunOptions {
                v2,
                model: model.as_deref(),
                images: &temp_images.0,
                strict_readonly_fallback: true,
            };
            match execute_direct_attempt(
                &bin,
                exec_cwd,
                provider,
                &retry_opts,
                messages,
                bound_work_dir.as_deref(),
                Some(&blocked_tools),
                &id,
                app,
                started,
            )? {
                DirectParseOutcome::Completed(mut res) => {
                    res.duration_ms = started.elapsed().as_millis() as u64;
                    res.content.push_str(&format!(
                        "\n\n> ℹ️ 无交互只读模式说明：本机 CLI 无法在后台弹窗审批工具（{blocked_label}），已自动切换纯只读分析模式完成结论。"
                    ));
                    Ok(res)
                }
                DirectParseOutcome::HeadlessBlocked {
                    blocked_tools: retry_blocked,
                } => Err(format!(
                    "无交互只读模式拦截了工具审批（{}），无法继续生成。请检查本机 CLI 只读权限或仅基于上下文提问。",
                    retry_blocked.join("、")
                )),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api_chat::ApiImageInput;

    #[test]
    fn commands_are_fixed_do_not_skip_permissions_and_pass_model_safely() {
        for name in ["codex", "antigravity", "opencode", "grok"] {
            for fallback in [false, true] {
                let mut cmd = Command::new("unused");
                let opts = DirectRunOptions {
                    v2: false,
                    model: Some("demo-model"),
                    images: &[],
                    strict_readonly_fallback: fallback,
                };
                configure(&mut cmd, name, &opts).unwrap();
                let args = cmd
                    .get_args()
                    .map(|a| a.to_str().unwrap())
                    .collect::<Vec<_>>();
                assert!(!args.iter().any(|a| {
                    a.contains("dangerously")
                        || a.contains("bypass")
                        || a.contains("always-approve")
                }));
                assert!(args.contains(&"read-only") || args.contains(&"plan"));
                assert!(args.contains(&"demo-model"));
                if name == "antigravity" {
                    assert_eq!(args.contains(&"--disable-slash-commands"), fallback);
                }
                if name == "grok" {
                    assert!(args.contains(&"streaming-json"));
                    assert!(args.contains(&"--no-subagents"));
                    assert_eq!(args.contains(&"--tools"), fallback);
                }
            }
        }
        let mut codex_img = Command::new("unused");
        let img_list = [PathBuf::from("shot.png")];
        configure(
            &mut codex_img,
            "codex",
            &DirectRunOptions {
                v2: false,
                model: None,
                images: &img_list,
                strict_readonly_fallback: false,
            },
        )
        .unwrap();
        let codex_args = codex_img
            .get_args()
            .map(|a| a.to_str().unwrap())
            .collect::<Vec<_>>();
        assert!(codex_args.windows(2).any(|w| w == ["-i", "shot.png"]));

        let mut v2 = Command::new("unused");
        configure(
            &mut v2,
            "opencode",
            &DirectRunOptions {
                v2: true,
                model: None,
                images: &[],
                strict_readonly_fallback: false,
            },
        )
        .unwrap();
        let v2_args = v2
            .get_args()
            .map(|a| a.to_str().unwrap())
            .collect::<Vec<_>>();
        assert!(v2_args.contains(&"--standalone"));
        assert!(!v2_args.contains(&"-m"));
        assert!(executable("cmd").is_err());
    }

    #[test]
    fn base64_decoder_and_image_guard() {
        assert_eq!(decode_base64("SGVsbG8=").unwrap(), b"Hello");
        assert_eq!(decode_base64("T0s=").unwrap(), b"OK");
        assert_eq!(decode_base64("YWJj").unwrap(), b"abc");
        assert!(decode_base64("").is_err());
        assert!(decode_base64("bad*char").is_err());

        let cwd = std::env::temp_dir().join(format!("mayflower_img_test_{}", std::process::id()));
        std::fs::create_dir_all(&cwd).unwrap();
        let turns = vec![Turn {
            role: "user".into(),
            content: "看图".into(),
            images: vec![ApiImageInput {
                mime: "image/png".into(),
                data_base64: "T0s=".into(),
                name: "ok.png".into(),
            }],
        }];
        assert!(prepare_direct_images("grok", &turns, &cwd, "r1").is_err());
        {
            let guard = prepare_direct_images("codex", &turns, &cwd, "r2").unwrap();
            assert_eq!(guard.0.len(), 1);
            assert!(guard.0[0].is_file());
        }
        assert!(!cwd.join("tmp_img_r2_0.png").exists());
        let _ = std::fs::remove_dir_all(&cwd);
    }

    #[test]
    fn builds_system_prompt_and_validates_turns() {
        let turns = vec![
            Turn {
                role: "system".into(),
                content: "请简短回答".into(),
                images: vec![],
            },
            Turn {
                role: "user".into(),
                content: "你好".into(),
                images: vec![],
            },
        ];
        assert!(validate_direct_turns(&turns).is_ok());
        let prompt = build_direct_prompt(&turns, None, None);
        assert!(prompt.contains("请简短回答"));
        assert!(prompt.contains("\"你好\""));
        assert!(prompt.contains("无交互只读/Plan"));
        assert!(!prompt.contains("当前已绑定项目只读工作目录"));

        let bound_dir = PathBuf::from(if cfg!(windows) {
            r"C:\Dev\demo"
        } else {
            "/tmp/demo"
        });
        let blocked = vec!["rag-mcp__search_knowledge".to_owned()];
        let prompt_with_dir = build_direct_prompt(&turns, Some(&bound_dir), Some(&blocked));
        assert!(prompt_with_dir.contains("当前已绑定项目只读工作目录："));
        assert!(prompt_with_dir.contains("demo"));
        assert!(prompt_with_dir.contains("rag-mcp__search_knowledge"));
    }

    #[test]
    fn sanitizes_direct_models_and_treats_placeholder_as_default() {
        assert_eq!(sanitize_model("").unwrap(), None);
        assert_eq!(sanitize_model("   ").unwrap(), None);
        assert_eq!(sanitize_model("CLI 默认模型").unwrap(), None);
        assert_eq!(
            sanitize_model("  gemini-4-neon-high ").unwrap().as_deref(),
            Some("gemini-4-neon-high")
        );
        for bad in ["--evil", "bad model", "bad\nline"] {
            assert!(sanitize_model(bad).is_err(), "should reject {bad}");
        }
    }

    #[test]
    fn scrubs_foreign_api_env_vars_per_provider() {
        let keys = [
            "DEEPSEEK_API_KEY",
            "MY_AI_BASE_URL",
            "OPENAI_API_KEY",
            "XAI_API_KEY",
            "GEMINI_API_KEY",
            "OPENCODE_API_KEY",
            "SSLKEYLOGFILE",
            "PATH",
        ]
        .into_iter()
        .map(OsString::from)
        .collect::<Vec<_>>();

        let removed_codex: Vec<String> = foreign_env_keys("codex", keys.clone())
            .into_iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        assert!(removed_codex.contains(&"DEEPSEEK_API_KEY".into()));
        assert!(removed_codex.contains(&"MY_AI_BASE_URL".into()));
        assert!(removed_codex.contains(&"XAI_API_KEY".into()));
        assert!(removed_codex.contains(&"SSLKEYLOGFILE".into()));
        assert!(!removed_codex.contains(&"OPENAI_API_KEY".into()));
        assert!(!removed_codex.contains(&"PATH".into()));

        let removed_grok: Vec<String> = foreign_env_keys("grok", keys)
            .into_iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        assert!(removed_grok.contains(&"OPENAI_API_KEY".into()));
        assert!(!removed_grok.contains(&"XAI_API_KEY".into()));
    }

    #[test]
    fn parses_cli_model_lists() {
        let agy_raw = "Fetching available models...\ngemini-4-neon-high\tGemini 4 Neon (High)\nclaude-sonnet-5-5-high\tClaude Sonnet 5.5 (High)\n";
        assert_eq!(
            parse_agy_models(agy_raw),
            vec!["gemini-4-neon-high", "claude-sonnet-5-5-high"]
        );

        let grok_raw = "You are logged in with grok.com.\n\nDefault model: grok-4.7\n\nAvailable models:\n  * grok-4.7 (default)\n  - grok-4.7-build-fast\n  - grok-4.6\n";
        assert_eq!(
            parse_grok_models(grok_raw),
            vec!["grok-4.7", "grok-4.7-build-fast", "grok-4.6"]
        );

        let oc_raw = "openai/gpt-5\nanthropic/claude-sonnet-4\n";
        assert_eq!(
            parse_opencode_models(oc_raw),
            vec!["openai/gpt-5", "anthropic/claude-sonnet-4"]
        );
    }

    #[test]
    fn cli_pipe_round_trip() {
        const MARK: &str = "MAYFLOWER_PIPE_TEST";
        if std::env::var_os(MARK).is_some() {
            let body = std::io::read_to_string(std::io::stdin()).unwrap();
            assert_eq!(body, "中文 & | $(example)");
            println!("pipe-ok");
            return;
        }
        let mut cmd = Command::new(std::env::current_exe().unwrap());
        cmd.env(MARK, "1")
            .args(["cli_pipe_round_trip", "--nocapture"]);
        let raw = super::super::exchange(
            cmd,
            "pipe-test".into(),
            "中文 & | $(example)".into(),
            "spawn",
            "run",
        )
        .unwrap();
        assert!(String::from_utf8_lossy(&raw).contains("pipe-ok"));
    }

    #[test]
    fn streams_and_returns_only_model_text_with_usage_and_reasoning() {
        assert_eq!(
            parse_direct_result("codex", b" ok\n", 15).unwrap().content,
            "ok"
        );
        assert_eq!(
            parse_direct_result("grok", b" ok\n", 20).unwrap().content,
            "ok"
        );
        assert_eq!(
            stream_line_delta(
                "antigravity",
                r#"{"event":"step_update","step_update":{"step_type":"agent_response","text_delta":"hi"}}"#
            ),
            (Some("hi".into()), None)
        );
        let agy_res = parse_direct_result(
            "antigravity",
            br#"{"event":"result","result":{"status":"SUCCESS","response":"ok","usage":{"input_tokens":12,"output_tokens":3,"total_tokens":15}}}"#,
            30,
        )
        .unwrap();
        assert_eq!(agy_res.content, "ok");
        assert_eq!(
            agy_res.usage.as_ref().and_then(|u| u.total_tokens),
            Some(15)
        );

        let oc_res = parse_direct_result(
            "opencode",
            br#"{"type":"tool_use","part":{"text":"ignore"}}
{"type":"reasoning","part":{"text":"step1"}}
{"type":"text","part":{"text":"ok"}}"#,
            40,
        )
        .unwrap();
        assert_eq!(oc_res.content, "ok");
        assert_eq!(oc_res.reasoning.as_deref(), Some("step1"));
        assert!(parse_direct_result(
            "antigravity",
            br#"{"event":"result","status":"ERROR","response":"ignore"}"#,
            10
        )
        .is_err());
    }

    #[test]
    fn detects_agy_denied_actions_and_grok_streaming_json_outcomes() {
        // 1) agy denied_actions with empty response triggers HeadlessBlocked
        let agy_blocked = br#"{"event":"init","init":{"cwd":"C:\\Dev\\demo"}}
{"event":"result","result":{"status":"SUCCESS","response":"","denied_actions":[{"action":"command","display_name":"Bash"}]}}"#;
        match parse_direct_outcome("antigravity", agy_blocked, b"", 25).unwrap() {
            DirectParseOutcome::HeadlessBlocked { blocked_tools } => {
                assert_eq!(blocked_tools, vec!["Bash"]);
            }
            DirectParseOutcome::Completed(_) => panic!("expected HeadlessBlocked"),
        }

        // 2) agy fallback to streamed agent_response text when result.response is empty
        let agy_stream_fallback = r#"{"event":"step_update","step_update":{"step_type":"agent_response","text_delta":"最终结论"}}
{"event":"result","result":{"status":"SUCCESS","response":""}}"#
            .as_bytes();
        match parse_direct_outcome("antigravity", agy_stream_fallback, b"", 25).unwrap() {
            DirectParseOutcome::Completed(res) => assert_eq!(res.content, "最终结论"),
            DirectParseOutcome::HeadlessBlocked { .. } => panic!("expected Completed"),
        }

        // 3) grok streaming-json normal completion with thought + text + usage
        assert_eq!(
            stream_line_delta("grok", r#"{"type":"thought","data":"先思考"}"#),
            (None, Some("先思考".into()))
        );
        assert_eq!(
            stream_line_delta("grok", r#"{"type":"text","data":"结论"}"#),
            (Some("结论".into()), None)
        );
        let grok_ok = r#"{"type":"thought","data":"核对中"}
{"type":"text","data":"独立判断："}
{"type":"text","data":"可行。"}
{"type":"end","stopReason":"end_turn","usage":{"input_tokens":100,"output_tokens":20,"total_tokens":120}}"#
            .as_bytes();
        match parse_direct_outcome("grok", grok_ok, b"", 40).unwrap() {
            DirectParseOutcome::Completed(res) => {
                assert_eq!(res.content, "独立判断：可行。");
                assert_eq!(res.reasoning.as_deref(), Some("核对中"));
                assert_eq!(res.usage.and_then(|u| u.total_tokens), Some(120));
            }
            DirectParseOutcome::HeadlessBlocked { .. } => panic!("expected Completed"),
        }

        // 4) grok cancelled on headless permission required does NOT return aborted preamble
        let grok_cancelled = r#"{"type":"text","data":"我先核对本地知识库，再给独立判断。"}
{"type":"tool_call","toolCallId":"c1","toolName":"use_tool","rawInput":{"tool_name":"rag-mcp__get_index_stats"}}
{"type":"tool_call_update","toolCallId":"c1","status":"failed"}
{"type":"end","stopReason":"cancelled"}"#
            .as_bytes();
        let grok_stderr =
            b"permission required: rag-mcp__get_index_stats was not run, as a headless run cannot ask for approval\n";
        match parse_direct_outcome("grok", grok_cancelled, grok_stderr, 50).unwrap() {
            DirectParseOutcome::HeadlessBlocked { blocked_tools } => {
                assert_eq!(blocked_tools, vec!["rag-mcp__get_index_stats"]);
            }
            DirectParseOutcome::Completed(_) => panic!("expected HeadlessBlocked"),
        }
    }

    #[test]
    fn finds_opencode_windows_npm_layouts() {
        let root = std::env::temp_dir().join(format!(
            "mayflower_opencode_npm_test_{}_{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&root);

        let touch = |sub: &str, rel: &str| {
            let p = root.join(sub).join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, b"").unwrap();
            p
        };

        // 0. Missing or empty node_modules returns None.
        assert_eq!(
            find_opencode_windows_npm(&root.join("missing"), "x64"),
            None
        );
        let empty = root.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        assert_eq!(find_opencode_windows_npm(&empty, "x64"), None);

        // 1. @opencode/cli/bin/opencode.exe is preferred over nested platform package when both exist.
        let c1 = root.join("case1");
        let _nested1 = touch(
            "case1",
            "@opencode/cli/node_modules/@opencode/cli-windows-x64/bin/opencode.exe",
        );
        let cli_bin = touch("case1", "@opencode/cli/bin/opencode.exe");
        assert_eq!(find_opencode_windows_npm(&c1, "x64"), Some(cli_bin));

        // 2. Nested @opencode/cli/node_modules/@opencode/cli-windows-x64/bin/opencode.exe is found when bin/opencode.exe is absent.
        let c2 = root.join("case2");
        let nested_x64 = touch(
            "case2",
            "@opencode/cli/node_modules/@opencode/cli-windows-x64/bin/opencode.exe",
        );
        assert_eq!(find_opencode_windows_npm(&c2, "x64"), Some(nested_x64));

        // 3. Hoisted @opencode/cli-windows-x64-baseline/bin/opencode.exe is found.
        let c3 = root.join("case3");
        let baseline_exe = touch(
            "case3",
            "@opencode/cli-windows-x64-baseline/bin/opencode.exe",
        );
        assert_eq!(find_opencode_windows_npm(&c3, "x64"), Some(baseline_exe));

        // 4. Legacy v1 opencode-ai/node_modules/opencode-windows-x64/bin/opencode.exe is still found.
        let c4 = root.join("case4");
        let v1_exe = touch(
            "case4",
            "opencode-ai/node_modules/opencode-windows-x64/bin/opencode.exe",
        );
        assert_eq!(find_opencode_windows_npm(&c4, "x64"), Some(v1_exe));

        // 5. arm64 falls back to @opencode/cli-windows-x64/bin/opencode.exe when no arm64 package is present.
        let c5 = root.join("case5");
        let hoisted_x64 = touch("case5", "@opencode/cli-windows-x64/bin/opencode.exe");
        assert_eq!(find_opencode_windows_npm(&c5, "arm64"), Some(hoisted_x64));

        let _ = std::fs::remove_dir_all(&root);
    }
}
