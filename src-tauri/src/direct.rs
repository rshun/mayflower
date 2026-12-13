use super::{ApiProfile, Turn};
use serde_json::{json, Value};
use std::{collections::HashSet, env, ffi::OsString, path::PathBuf, process::Command};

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
                for root in ["@opencode/cli/node_modules", "opencode-ai/node_modules", ""] {
                    for ns in ["", "@opencode/"] {
                        let path = modules
                            .join(root)
                            .join(format!("{ns}opencode-windows-{arch}/bin/opencode.exe"));
                        if path.is_file() {
                            return Ok(path);
                        }
                    }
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

fn configure(
    cmd: &mut Command,
    provider: &str,
    v2: bool,
    model: Option<&str>,
) -> Result<(), String> {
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
            if let Some(m) = model {
                cmd.args(["-m", m]);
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
            if let Some(m) = model {
                cmd.args(["--model", m]);
            }
        }
        "grok" => {
            cmd.args([
                "--no-memory",
                "--permission-mode",
                "plan",
                "--output-format",
                "plain",
            ]);
            #[cfg(not(windows))]
            cmd.args(["--sandbox", "enabled"]);
            if let Some(m) = model {
                cmd.args(["-m", m]);
            }
            cmd.arg("-p");
        }
        "opencode" => {
            cmd.args(["run", "--format", "json", "--agent", "plan"])
                .env("OPENCODE_DISABLE_AUTOUPDATE", "true");
            if v2 {
                cmd.arg("--standalone");
            }
            if let Some(m) = model {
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

fn answer(provider: &str, bytes: &[u8]) -> Result<String, String> {
    let raw = std::str::from_utf8(bytes).map_err(|_| "CLI 输出编码异常")?;
    let mut result = String::new();
    if matches!(provider, "codex" | "grok") {
        result = raw.trim().to_owned();
    } else {
        for line in raw.lines() {
            let Ok(event) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            if event["type"] == "error" || event["event"] == "error" {
                return Err("CLI 返回错误，请检查本机登录和模型权限".into());
            }
            if provider == "antigravity" && event["event"] == "result" {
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
            }
            if provider == "opencode" && event["type"] == "text" {
                if let Some(t) = event["part"]["text"].as_str() {
                    result.push_str(t)
                }
            }
        }
    }
    if result.trim().is_empty() {
        return Err("CLI 未返回文字，请检查登录、默认模型和权限".into());
    }
    Ok(result)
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

pub(super) fn run(profile: &ApiProfile, messages: &[Turn], id: String) -> Result<String, String> {
    let provider = profile.provider.as_str();
    let model = sanitize_model(&profile.model)?;
    let bin = executable(provider)?;
    // Do not expose the selected project directory as the CLI workspace.
    let cwd = cli_work_dir(provider)?;
    let v2 = provider == "opencode" && opencode_major(&bin, &cwd, &id)? == 2;
    let mut cmd = Command::new(bin);
    configure(&mut cmd, provider, v2, model.as_deref())?;
    cmd.current_dir(cwd);
    let prompt = format!(
        "当前处于只读/Plan 对话模式，允许按本机全局配置复用只读 Skill/MCP，但禁止修改工作区文件或执行破坏性命令。请仅回复最后一条用户消息。以下是本话题的对话记录（JSON）：\n{}",
        json!(messages)
    );
    let input = if provider == "antigravity" {
        format!("{}\n", json!({"event":"user","message":{"content":prompt}}))
    } else {
        prompt
    };
    let raw = super::exchange(
        cmd,
        id,
        input,
        "无法启动本机 CLI",
        "CLI 执行失败或超时，请检查 CLI 版本、登录状态和模型权限",
    )?;
    answer(provider, &raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_are_fixed_do_not_skip_permissions_and_pass_model_safely() {
        for name in ["codex", "antigravity", "opencode", "grok"] {
            let mut cmd = Command::new("unused");
            configure(&mut cmd, name, false, Some("demo-model")).unwrap();
            let args = cmd
                .get_args()
                .map(|a| a.to_str().unwrap())
                .collect::<Vec<_>>();
            assert!(!args
                .iter()
                .any(|a| a.contains("dangerously") || a.contains("bypass")));
            assert!(args.contains(&"read-only") || args.contains(&"plan"));
            assert!(args.contains(&"demo-model"));
        }
        let mut v2 = Command::new("unused");
        configure(&mut v2, "opencode", true, None).unwrap();
        let v2_args = v2
            .get_args()
            .map(|a| a.to_str().unwrap())
            .collect::<Vec<_>>();
        assert!(v2_args.contains(&"--standalone"));
        assert!(!v2_args.contains(&"-m"));
        assert!(executable("cmd").is_err());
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
    fn returns_only_model_text() {
        assert_eq!(answer("codex", b" ok\n").unwrap(), "ok");
        assert_eq!(answer("grok", b" ok\n").unwrap(), "ok");
        assert_eq!(
            answer(
                "antigravity",
                br#"{"event":"result","result":{"status":"SUCCESS","response":"ok"}}"#
            )
            .unwrap(),
            "ok"
        );
        assert_eq!(
            answer(
                "opencode",
                br#"{"type":"tool_use","part":{"text":"ignore"}}
{"type":"text","part":{"text":"ok"}}"#
            )
            .unwrap(),
            "ok"
        );
        assert!(answer(
            "antigravity",
            br#"{"event":"result","status":"ERROR","response":"ignore"}"#
        )
        .is_err());
    }
}
