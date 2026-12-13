#[path = "direct.rs"]
mod direct;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::{LazyLock, Mutex};

static REQUESTS: LazyLock<Mutex<HashMap<String, Child>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiProfile {
    provider: String,
    key_env: String,
    model: String,
}

#[derive(Deserialize, Serialize)]
pub struct Turn {
    role: String,
    content: String,
}

fn endpoint(base: &str) -> Result<String, String> {
    let mut url = tauri::Url::parse(base.trim()).map_err(|_| "API 地址无效")?;
    let local = matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
    if !(url.scheme() == "https" || (local && url.scheme() == "http"))
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("API 地址需要 HTTPS（本机可用 HTTP），不能包含凭据、查询或片段".into());
    }
    let path = url.path().trim_end_matches('/');
    if !path.ends_with("/chat/completions") {
        url.set_path(&format!("{path}/chat/completions"));
    }
    Ok(url.to_string())
}

fn resolve(profile: &ApiProfile) -> Result<(String, String), String> {
    let name = &profile.key_env;
    let prefix = name
        .strip_suffix("_API_KEY")
        .ok_or("变量名须以 _API_KEY 结尾")?;
    if prefix.is_empty()
        || name.len() > 100
        || !prefix
            .bytes()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
    {
        return Err("环境变量名只允许大写字母、数字和下划线".into());
    }
    if profile.model.trim().is_empty() || profile.model.len() > 200 {
        return Err("请填写有效模型名称".into());
    }
    // Keep the destination paired with the secret outside the webview and saved workspace.
    let base = match profile.provider.as_str() {
        "deepseek" if name == "DEEPSEEK_API_KEY" => "https://api.deepseek.com".to_owned(),
        "compatible" if name != "DEEPSEEK_API_KEY" => {
            std::env::var(format!("{prefix}_BASE_URL"))
                .map_err(|_| format!("未找到 {prefix}_BASE_URL，请设置后重新启动 Mayflower"))?
        }
        _ => return Err("服务商与环境变量不匹配".into()),
    };
    let url = endpoint(&base)?;
    let key =
        std::env::var(name).map_err(|_| format!("未找到 {name}，请设置后重新启动 Mayflower"))?;
    if key.is_empty()
        || key.len() > 8192
        || !key
            .bytes()
            .all(|c| c.is_ascii_graphic() && c != b'"' && c != b'\\')
    {
        return Err("API 密钥为空或格式无效".into());
    }
    Ok((url, key))
}

#[tauri::command]
pub fn check_api_profile(profile: ApiProfile) -> Result<(), String> {
    if direct::supported(&profile.provider) {
        return direct::executable(&profile.provider).map(|_| ());
    }
    resolve(&profile).map(|_| ())
}

#[tauri::command]
pub fn cancel_api_chat(request_id: String) -> Result<(), String> {
    if let Some(mut child) = REQUESTS
        .lock()
        .map_err(|_| "请求状态异常")?
        .remove(&request_id)
    {
        let _ = child.kill();
        let _ = child.wait();
    }
    Ok(())
}

fn parse_response(raw: &[u8], key: &str) -> Result<String, String> {
    let raw = std::str::from_utf8(raw).map_err(|_| "响应编码无效")?;
    let (body, code) = raw.rsplit_once('\n').ok_or("API 未返回有效响应")?;
    match code {
        "200" => {}
        "401" | "403" => return Err("鉴权失败，请检查环境变量和模型访问权限".into()),
        "402" => return Err("API 账户余额不足".into()),
        "429" => return Err("请求过于频繁或额度不足".into()),
        "400" | "404" | "422" => return Err("请检查模型名称、兼容接口地址和上下文长度".into()),
        _ => return Err("API 服务暂不可用".into()),
    }
    let data: Value = serde_json::from_str(body).map_err(|_| "不是有效的 JSON 响应")?;
    let answer = data["choices"][0]["message"]["content"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or("接口未返回文字，请检查模型是否支持 Chat Completions")?;
    Ok(answer.replace(key, "[已隐藏]"))
}

fn complete(profile: ApiProfile, messages: Vec<Turn>, id: String) -> Result<String, String> {
    if direct::supported(&profile.provider) {
        if messages.is_empty()
            || messages.len() > 21
            || messages.last().is_none_or(|m| m.role != "user")
            || messages
                .iter()
                .any(|m| !matches!(m.role.as_str(), "assistant" | "user"))
            || json!(&messages).to_string().len() > 512 * 1024
        {
            return Err("直连对话过长或格式无效，请缩短消息或新建话题".into());
        }
        return direct::run(&profile, &messages, id);
    }
    let (url, key) = resolve(&profile)?;
    send(profile, messages, id, url, key)
}

fn send(
    profile: ApiProfile,
    messages: Vec<Turn>,
    id: String,
    url: String,
    key: String,
) -> Result<String, String> {
    if messages.is_empty()
        || messages.len() > 25
        || messages
            .iter()
            .any(|m| !matches!(m.role.as_str(), "assistant" | "user"))
    {
        return Err("对话格式无效".into());
    }
    let body = json!({"model":profile.model, "stream":false, "messages":messages}).to_string();
    if body.len() > 512 * 1024 {
        return Err("对话过长，请新建话题或缩短消息".into());
    }
    // Neither the key nor the prompt goes into process arguments, files or logs.
    let config = format!(
        "header = \"Authorization: Bearer {key}\"\ndata-binary = {}\n",
        json!(body)
    );
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let root = std::env::var_os("SystemRoot").ok_or("找不到 Windows 系统目录")?;
        let mut c = Command::new(
            std::path::PathBuf::from(root)
                .join("System32")
                .join("curl.exe"),
        );
        c.creation_flags(0x08000000);
        c
    };
    #[cfg(not(windows))]
    let mut cmd = Command::new("/usr/bin/curl");
    cmd.args([
        "-q",
        "--silent",
        "--globoff",
        "--noproxy",
        "localhost,127.0.0.1,::1",
        "--connect-timeout",
        "12",
        "--max-time",
        "180",
        "--header",
        "Content-Type: application/json",
        "--write-out",
        "\n%{http_code}",
        "--config",
        "-",
        "--url",
        &url,
    ])
    .env_remove(&profile.key_env)
    .env_remove("SSLKEYLOGFILE");
    let raw = exchange(
        cmd,
        id,
        config,
        "无法启动系统 curl",
        "连接失败或超时，请检查网络与 API 地址",
    )?;
    parse_response(&raw, &key)
}

fn exchange(
    mut cmd: Command,
    id: String,
    config: String,
    start_error: &str,
    run_error: &str,
) -> Result<Vec<u8>, String> {
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let (mut input, output) = {
        let mut requests = REQUESTS.lock().map_err(|_| "请求状态异常")?;
        if requests.contains_key(&id) {
            return Err("请求已发送".into());
        }
        let mut child = cmd.spawn().map_err(|_| start_error)?;
        let pipes = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        requests.insert(id.clone(), child);
        pipes
    };
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut raw = Vec::new();
        let read = output.take(4 * 1024 * 1024 + 1).read_to_end(&mut raw);
        let _ = tx.send((read, raw));
    });
    let writer = std::thread::spawn(move || input.write_all(config.as_bytes()));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(190);
    let mut response = None;
    loop {
        if response.is_none() {
            response = rx.try_recv().ok();
        }
        let mut requests = REQUESTS.lock().map_err(|_| "请求状态异常")?;
        let child = requests.get_mut(&id).ok_or("已取消")?;
        let failed = response
            .as_ref()
            .is_some_and(|(r, b)| r.is_err() || b.len() > 4 * 1024 * 1024);
        let status = child.try_wait();
        if failed || status.is_err() || std::time::Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            requests.remove(&id);
            return Err(if failed {
                "请求传输失败或响应过大"
            } else {
                run_error
            }
            .into());
        }
        if let Ok(Some(exit)) = status {
            requests.remove(&id);
            drop(requests);
            if !exit.success() || !matches!(writer.join(), Ok(Ok(()))) {
                return Err(run_error.into());
            }
            let (read, raw) = response
                .or_else(|| rx.recv_timeout(std::time::Duration::from_secs(3)).ok())
                .ok_or(run_error)?;
            if read.is_err() || raw.len() > 4 * 1024 * 1024 {
                return Err("请求传输失败或响应过大".into());
            }
            return Ok(raw);
        }
        drop(requests);
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
}

#[tauri::command]
pub async fn api_chat(
    profile: ApiProfile,
    messages: Vec<Turn>,
    request_id: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || complete(profile, messages, request_id))
        .await
        .map_err(|_| "请求任务异常".to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_compatible_chat() {
        use std::io::{BufRead, BufReader};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = endpoint(&format!("http://{}/v1", listener.local_addr().unwrap())).unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(&stream);
            let mut headers = String::new();
            while !headers.ends_with("\r\n\r\n") {
                assert!(reader.read_line(&mut headers).unwrap() > 0);
            }
            assert!(headers.starts_with("POST /v1/chat/completions "));
            assert!(headers.contains("Authorization: Bearer example_key"));
            let size = headers
                .to_ascii_lowercase()
                .lines()
                .find_map(|s| s.strip_prefix("content-length: "))
                .unwrap()
                .parse::<usize>()
                .unwrap();
            let mut body = vec![0; size];
            reader.read_exact(&mut body).unwrap();
            let data: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(data["messages"][0]["content"], "你好\n\"test\"\\");
            let reply = r#"{"choices":[{"message":{"content":"收到"}}]}"#;
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                reply.len(),
                reply
            )
            .unwrap();
        });
        let profile = ApiProfile {
            provider: "compatible".into(),
            key_env: "EXAMPLE_API_KEY".into(),
            model: "example".into(),
        };
        let turns = vec![Turn {
            role: "user".into(),
            content: "你好\n\"test\"\\".into(),
        }];
        assert_eq!(
            send(profile, turns, "test".into(), url, "example_key".into()).unwrap(),
            "收到"
        );
        server.join().unwrap();
    }

    #[test]
    fn endpoints() {
        assert_eq!(
            endpoint("https://example.org/v1/").unwrap(),
            "https://example.org/v1/chat/completions"
        );
        assert!(endpoint("http://127.0.0.1:8888/v1").is_ok());
        for url in [
            "http://example.org",
            "file:///tmp",
            "https://user@example.org",
            "https://example.org/?key=value",
        ] {
            assert!(endpoint(url).is_err());
        }
    }

    #[test]
    fn errors_and_echo_do_not_expose_key() {
        assert_eq!(
            parse_response(
                b"{\"choices\":[{\"message\":{\"content\":\"example_key\"}}]}\n200",
                "example_key"
            )
            .unwrap(),
            "[已隐藏]"
        );
        assert!(!parse_response(b"example_key\n401", "example_key")
            .unwrap_err()
            .contains("example_key"));
    }
}
