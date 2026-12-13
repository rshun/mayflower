#[path = "direct.rs"]
mod direct;
use crate::{secrets, AppState};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{LazyLock, Mutex};
use tauri::State;

static REQUESTS: LazyLock<Mutex<HashMap<String, Child>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiProfile {
    provider: String,
    #[serde(default)]
    key_env: String,
    #[serde(default)]
    model: String,
    #[serde(default)]
    auth_mode: Option<String>,
    #[serde(default)]
    secret_id: Option<String>,
    #[serde(default)]
    base_url: Option<String>,
}

#[derive(Deserialize, Serialize)]
pub struct Turn {
    role: String,
    content: String,
}

fn normalize_base_url(base: &str) -> Result<tauri::Url, String> {
    let url = tauri::Url::parse(base.trim()).map_err(|_| "API 地址无效")?;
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
    Ok(url)
}

fn endpoint(base: &str) -> Result<String, String> {
    let mut url = normalize_base_url(base)?;
    let path = url.path().trim_end_matches('/');
    if !path.ends_with("/chat/completions") {
        url.set_path(&format!("{path}/chat/completions"));
    }
    Ok(url.to_string())
}

fn models_endpoint(base: &str) -> Result<String, String> {
    let mut url = normalize_base_url(base)?;
    let mut path = url.path().trim_end_matches('/');
    if let Some(prefix) = path.strip_suffix("/chat/completions") {
        path = prefix.trim_end_matches('/');
    }
    if !path.ends_with("/models") {
        url.set_path(&format!("{path}/models"));
    }
    Ok(url.to_string())
}

fn resolve_auth_mode(profile: &ApiProfile) -> Result<&'static str, String> {
    match profile.auth_mode.as_deref() {
        Some("stored") => Ok("stored"),
        Some("env") => Ok("env"),
        Some(_) => Err("未知密钥认证模式".into()),
        None => {
            if profile
                .secret_id
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
            {
                Ok("stored")
            } else {
                Ok("env")
            }
        }
    }
}

fn validate_key_env(name: &str) -> Result<&str, String> {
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
    Ok(prefix)
}

fn resolve_base_and_key(
    profile: &ApiProfile,
    data_dir: Option<&Path>,
    require_model: bool,
) -> Result<(String, String), String> {
    if require_model && (profile.model.trim().is_empty() || profile.model.len() > 200) {
        return Err("请填写有效模型名称".into());
    }

    let auth_mode = resolve_auth_mode(profile)?;
    let (base, key) = match auth_mode {
        "stored" => {
            let sid = profile
                .secret_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("请先填写并保存 API 密钥")?;
            let dir = data_dir.ok_or("找不到本机密钥存储目录")?;
            let key = secrets::load_secret(dir, sid)?;
            let base = match profile.provider.as_str() {
                "deepseek" => "https://api.deepseek.com".to_owned(),
                "compatible" => profile
                    .base_url
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or("请填写兼容接口地址 (Base URL)")?
                    .to_owned(),
                _ => return Err("服务商不支持".into()),
            };
            (base, key)
        }
        "env" => {
            let name = &profile.key_env;
            let prefix = validate_key_env(name)?;
            // Keep the destination paired with the secret outside the webview and saved workspace.
            let base = match profile.provider.as_str() {
                "deepseek" if name == "DEEPSEEK_API_KEY" => "https://api.deepseek.com".to_owned(),
                "compatible" if name != "DEEPSEEK_API_KEY" => profile
                    .base_url
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .map(Ok)
                    .unwrap_or_else(|| {
                        std::env::var(format!("{prefix}_BASE_URL")).map_err(|_| {
                            format!("未找到 {prefix}_BASE_URL，请填写接口地址或设置环境变量")
                        })
                    })?,
                _ => return Err("服务商与环境变量不匹配".into()),
            };
            let key = std::env::var(name)
                .map_err(|_| format!("未找到 {name}，请设置后重新启动 Mayflower"))?;
            secrets::validate_secret_value(&key)?;
            (base, key)
        }
        _ => unreachable!(),
    };

    normalize_base_url(&base)?;
    Ok((base, key))
}

fn curl_command(url: &str, key_env: &str) -> Result<Command, String> {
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
        url,
    ])
    .env_remove("SSLKEYLOGFILE");
    if !key_env.trim().is_empty() {
        cmd.env_remove(key_env.trim());
    }
    Ok(cmd)
}

#[tauri::command]
pub fn check_api_profile(state: State<'_, AppState>, profile: ApiProfile) -> Result<(), String> {
    if direct::supported(&profile.provider) {
        direct::sanitize_model(&profile.model)?;
        return direct::executable(&profile.provider).map(|_| ());
    }
    resolve_base_and_key(&profile, Some(&state.data_dir), true).map(|_| ())
}

#[tauri::command]
pub async fn list_api_models(
    state: State<'_, AppState>,
    profile: ApiProfile,
) -> Result<Vec<String>, String> {
    if direct::supported(&profile.provider) {
        let provider = profile.provider.clone();
        return tauri::async_runtime::spawn_blocking(move || direct::list_models(&provider))
            .await
            .map_err(|_| "获取模型列表任务异常".to_string())?;
    }
    let (base, key) = resolve_base_and_key(&profile, Some(&state.data_dir), false)?;
    let key_env = profile.key_env.clone();
    let req_id = format!(
        "models_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    tauri::async_runtime::spawn_blocking(move || list_models_http(&base, &key, &key_env, req_id))
        .await
        .map_err(|_| "获取模型列表任务异常".to_string())?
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

fn check_http_status(raw: &[u8]) -> Result<&str, String> {
    let raw = std::str::from_utf8(raw).map_err(|_| "响应编码无效")?;
    let (body, code) = raw.rsplit_once('\n').ok_or("API 未返回有效响应")?;
    match code {
        "200" => Ok(body),
        "401" | "403" => Err("鉴权失败，请检查密钥、环境变量和模型访问权限".into()),
        "402" => Err("API 账户余额不足".into()),
        "429" => Err("请求过于频繁或额度不足".into()),
        "400" | "404" | "422" => Err("请检查模型名称、兼容接口地址和上下文长度".into()),
        _ => Err("API 服务暂不可用".into()),
    }
}

fn parse_response(raw: &[u8], key: &str) -> Result<String, String> {
    let body = check_http_status(raw)?;
    let data: Value = serde_json::from_str(body).map_err(|_| "不是有效的 JSON 响应")?;
    let answer = data["choices"][0]["message"]["content"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or("接口未返回文字，请检查模型是否支持 Chat Completions")?;
    Ok(answer.replace(key, "[已隐藏]"))
}

fn parse_models_response(raw: &[u8]) -> Result<Vec<String>, String> {
    let body = check_http_status(raw)?;
    let data: Value = serde_json::from_str(body).map_err(|_| "模型列表响应不是有效的 JSON")?;
    let items = data["data"]
        .as_array()
        .ok_or("模型接口未返回 data 列表，请手动填写模型 ID")?;
    let mut unique = BTreeSet::new();
    for item in items {
        if let Some(id) = item["id"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
            unique.insert(id.to_owned());
        }
    }
    Ok(unique.into_iter().collect())
}

fn list_models_http(
    base: &str,
    key: &str,
    key_env: &str,
    id: String,
) -> Result<Vec<String>, String> {
    let url = models_endpoint(base)?;
    let config = format!("header = \"Authorization: Bearer {key}\"\n");
    let cmd = curl_command(&url, key_env)?;
    let raw = exchange(
        cmd,
        id,
        config,
        "无法启动系统 curl",
        "连接失败或超时，请检查网络与 API 地址",
    )?;
    parse_models_response(&raw)
}

fn complete(
    profile: ApiProfile,
    messages: Vec<Turn>,
    id: String,
    data_dir: &Path,
) -> Result<String, String> {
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
    let (base, key) = resolve_base_and_key(&profile, Some(data_dir), true)?;
    let url = endpoint(&base)?;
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
    let cmd = curl_command(&url, &profile.key_env)?;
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
    state: State<'_, AppState>,
    profile: ApiProfile,
    messages: Vec<Turn>,
    request_id: String,
) -> Result<String, String> {
    let data_dir = state.data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || complete(profile, messages, request_id, &data_dir))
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
            auth_mode: None,
            secret_id: None,
            base_url: None,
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
    fn local_compatible_models_list() {
        use std::io::{BufRead, BufReader};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!(
            "http://{}/v1/chat/completions",
            listener.local_addr().unwrap()
        );
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(&stream);
            let mut headers = String::new();
            while !headers.ends_with("\r\n\r\n") {
                assert!(reader.read_line(&mut headers).unwrap() > 0);
            }
            assert!(headers.starts_with("GET /v1/models "));
            assert!(headers.contains("Authorization: Bearer example_key"));
            let reply = r#"{"data":[{"id":"z-model"},{"id":"a-model"},{"id":"z-model"}]}"#;
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                reply.len(),
                reply
            )
            .unwrap();
        });
        let models = list_models_http(&base, "example_key", "", "models_test".into()).unwrap();
        assert_eq!(models, vec!["a-model", "z-model"]);
        server.join().unwrap();
    }

    #[test]
    fn endpoints_and_models_paths() {
        assert_eq!(
            endpoint("https://example.org/v1/").unwrap(),
            "https://example.org/v1/chat/completions"
        );
        assert_eq!(
            models_endpoint("https://example.org/v1/chat/completions").unwrap(),
            "https://example.org/v1/models"
        );
        assert_eq!(
            models_endpoint("https://api.deepseek.com").unwrap(),
            "https://api.deepseek.com/models"
        );
        assert!(endpoint("http://127.0.0.1:8888/v1").is_ok());
        for url in [
            "http://example.org",
            "file:///tmp",
            "https://user@example.org",
            "https://example.org/?key=value",
            "https://example.org/#frag",
        ] {
            assert!(endpoint(url).is_err());
        }
    }

    #[cfg(windows)]
    #[test]
    fn stored_secret_profile_resolves_with_explicit_base_url() {
        let dir =
            std::env::temp_dir().join(format!("mayflower_api_stored_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        secrets::save_secret(&dir, "sec_compat_1", "sk-stored-demo").unwrap();
        let profile = ApiProfile {
            provider: "compatible".into(),
            key_env: String::new(),
            model: "demo-model".into(),
            auth_mode: Some("stored".into()),
            secret_id: Some("sec_compat_1".into()),
            base_url: Some("https://api.example.com/v1".into()),
        };
        let (base, key) = resolve_base_and_key(&profile, Some(&dir), true).unwrap();
        assert_eq!(base, "https://api.example.com/v1");
        assert_eq!(key, "sk-stored-demo");
        let _ = std::fs::remove_dir_all(&dir);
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
