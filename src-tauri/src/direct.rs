use super::{ApiProfile, Turn};
use serde_json::{json, Value};
use std::{env, path::PathBuf, process::Command};

pub(super) fn supported(provider: &str) -> bool {
    matches!(provider, "codex" | "antigravity" | "grok" | "opencode")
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

fn configure(cmd: &mut Command, provider: &str, v2: bool) -> Result<(), String> {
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
                "-",
            ]);
        }
        "antigravity" => {
            cmd.args([
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--disable-slash-commands",
                "--mode",
                "plan",
                "--sandbox",
                "--print-timeout",
                "175s",
            ]);
        }
        "grok" => {
            cmd.args([
                "--no-memory",
                "--permission-mode",
                "plan",
                "--tools",
                "",
                "--output-format",
                "plain",
                "-p",
            ]);
        }
        "opencode" => {
            cmd.args(["run", "--format", "json", "--agent", "plan"])
                .env("OPENCODE_DISABLE_AUTOUPDATE", "true");
            if v2 {
                cmd.arg("--standalone");
            } else {
                cmd.env("OPENCODE_CONFIG_CONTENT", r#"{"permission":{"*":"deny"}}"#);
            }
        }
        _ => return Err("未知 CLI".into()),
    }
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

pub(super) fn run(profile: &ApiProfile, messages: &[Turn], id: String) -> Result<String, String> {
    let provider = profile.provider.as_str();
    let bin = executable(provider)?;
    // Do not expose the selected project directory as the CLI workspace.
    let home = env::var_os(if cfg!(windows) {
        "LOCALAPPDATA"
    } else {
        "HOME"
    })
    .ok_or("找不到本机用户目录")?;
    let cwd = PathBuf::from(home).join(".mayflower/cli").join(provider);
    std::fs::create_dir_all(&cwd).map_err(|_| "无法创建 CLI 工作目录")?;
    let v2 = provider == "opencode" && opencode_major(&bin, &cwd, &id)? == 2;
    let mut cmd = Command::new(bin);
    configure(&mut cmd, provider, v2)?;
    if v2 {
        // V2 reads ordered rules from a workspace file. Never replace user settings.
        use std::io::Write;
        let dir = cwd.join("restricted-v2");
        std::fs::create_dir_all(&dir).map_err(|_| "无法创建 OpenCode 工作目录")?;
        let path = dir.join("opencode.json");
        let rules = br#"{"permissions":[{"action":"*","resource":"*","effect":"deny"}]}"#;
        match std::fs::File::create_new(&path) {
            Ok(mut file) => file
                .write_all(rules)
                .map_err(|_| "无法写入 OpenCode 工作区权限")?,
            Err(e)
                if e.kind() == std::io::ErrorKind::AlreadyExists
                    && std::fs::read(&path).is_ok_and(|b| b == rules) => {}
            _ => return Err("OpenCode 工作区权限配置存在冲突，已停止调用".into()),
        }
        cmd.current_dir(dir);
    } else {
        cmd.current_dir(cwd);
    }
    let prompt = format!(
        "仅用文字回复最后一条用户消息。不要调用工具、访问文件或执行命令。以下是本话题的对话记录（JSON）：\n{}",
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
    fn commands_are_fixed_and_do_not_skip_permissions() {
        for name in ["codex", "antigravity", "opencode", "grok"] {
            let mut cmd = Command::new("unused");
            configure(&mut cmd, name, false).unwrap();
            let args = cmd
                .get_args()
                .map(|a| a.to_str().unwrap())
                .collect::<Vec<_>>();
            assert!(!args
                .iter()
                .any(|a| a.contains("dangerously") || a.contains("bypass")));
            assert!(args.contains(&"read-only") || args.contains(&"plan"));
        }
        let mut v2 = Command::new("unused");
        configure(&mut v2, "opencode", true).unwrap();
        assert!(v2.get_args().any(|arg| arg == "--standalone"));
        assert!(executable("cmd").is_err());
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
