#[path = "direct.rs"]
mod direct;
use crate::{secrets, AppState};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;
use tauri::{AppHandle, Emitter, State};

static REQUESTS: LazyLock<Mutex<HashMap<String, Child>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

const STATUS_MARKER: &str = "\n__MF_HTTP_STATUS__:";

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

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiImageInput {
    pub mime: String,
    pub data_base64: String,
    #[serde(default)]
    pub name: String,
}

#[derive(Clone, Default, Deserialize, Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ApiChatUsage {
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub total_tokens: Option<u64>,
}

#[derive(Clone, Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ApiChatResult {
    pub content: String,
    pub reasoning: Option<String>,
    pub usage: Option<ApiChatUsage>,
    pub duration_ms: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiChatChunkEvent {
    pub request_id: String,
    pub delta: Option<String>,
    pub reasoning_delta: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reset: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_text: Option<String>,
}

#[derive(Deserialize, Serialize)]
pub struct Turn {
    pub role: String,
    pub content: String,
    #[serde(default)]
    pub images: Vec<ApiImageInput>,
}

pub(super) fn emit_chunk(
    app: Option<&AppHandle>,
    request_id: &str,
    delta: Option<String>,
    reasoning_delta: Option<String>,
) {
    let Some(handle) = app else {
        return;
    };
    let has_text = delta.as_ref().is_some_and(|s| !s.is_empty());
    let has_reasoning = reasoning_delta.as_ref().is_some_and(|s| !s.is_empty());
    if !has_text && !has_reasoning {
        return;
    }
    let _ = handle.emit(
        "api-chat-chunk",
        ApiChatChunkEvent {
            request_id: request_id.to_owned(),
            delta: delta.filter(|s| !s.is_empty()),
            reasoning_delta: reasoning_delta.filter(|s| !s.is_empty()),
            reset: None,
            status_text: None,
        },
    );
}

pub(super) fn emit_status_reset(app: Option<&AppHandle>, request_id: &str, status_text: &str) {
    let Some(handle) = app else {
        return;
    };
    let _ = handle.emit(
        "api-chat-chunk",
        ApiChatChunkEvent {
            request_id: request_id.to_owned(),
            delta: None,
            reasoning_delta: None,
            reset: Some(true),
            status_text: Some(status_text.to_owned()),
        },
    );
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

fn curl_command(url: &str, key_env: &str, stream: bool) -> Result<Command, String> {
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
    let write_out = if stream {
        "\n__MF_HTTP_STATUS__:%{http_code}"
    } else {
        "\n%{http_code}"
    };
    cmd.args([
        "-q",
        "--silent",
        "--globoff",
        "--noproxy",
        "localhost,127.0.0.1,::1",
        "--connect-timeout",
        "12",
        "--max-time",
        if stream { "420" } else { "45" },
        "--header",
        "Content-Type: application/json",
        "--write-out",
        write_out,
        "--config",
        "-",
        "--url",
        url,
    ]);
    if stream {
        cmd.arg("-N");
    }
    cmd.env_remove("SSLKEYLOGFILE");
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

fn http_code_error(code: &str) -> Result<(), String> {
    match code.trim() {
        "200" => Ok(()),
        "401" | "403" => Err("鉴权失败，请检查密钥、环境变量和模型访问权限".into()),
        "402" => Err("API 账户余额不足".into()),
        "429" => Err("请求过于频繁或额度不足".into()),
        "400" | "404" | "422" => Err("请检查模型名称、兼容接口地址和上下文长度".into()),
        _ => Err("API 服务暂不可用".into()),
    }
}

fn check_http_status(raw: &[u8]) -> Result<&str, String> {
    let raw = std::str::from_utf8(raw).map_err(|_| "响应编码无效")?;
    let (body, code) = raw.rsplit_once('\n').ok_or("API 未返回有效响应")?;
    http_code_error(code)?;
    Ok(body)
}

fn extract_usage(val: &Value) -> Option<ApiChatUsage> {
    let u = val.get("usage").filter(|u| u.is_object())?;
    let input_tokens = u
        .get("prompt_tokens")
        .or_else(|| u.get("input_tokens"))
        .and_then(|v| v.as_u64());
    let output_tokens = u
        .get("completion_tokens")
        .or_else(|| u.get("output_tokens"))
        .and_then(|v| v.as_u64());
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

fn redact(text: &str, key: &str) -> String {
    if key.is_empty() {
        text.to_owned()
    } else {
        text.replace(key, "[已隐藏]")
    }
}

fn parse_non_stream_json(body: &str, key: &str, duration_ms: u64) -> Result<ApiChatResult, String> {
    let data: Value = serde_json::from_str(body).map_err(|_| "不是有效的 JSON 响应")?;
    let msg = &data["choices"][0]["message"];
    let answer = msg["content"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or("接口未返回文字，请检查模型是否支持 Chat Completions")?;
    let reasoning = msg
        .get("reasoning_content")
        .or_else(|| msg.get("reasoning"))
        .and_then(|v| v.as_str())
        .map(|s| redact(s, key))
        .filter(|s| !s.trim().is_empty());
    Ok(ApiChatResult {
        content: redact(answer, key),
        reasoning,
        usage: extract_usage(&data),
        duration_ms,
    })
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
    let cmd = curl_command(&url, key_env, false)?;
    let raw = exchange(
        cmd,
        id,
        config,
        "无法启动系统 curl",
        "连接失败或超时，请检查网络与 API 地址",
    )?;
    parse_models_response(&raw)
}

fn valid_image_mime(mime: &str) -> bool {
    matches!(
        mime.trim(),
        "image/png" | "image/jpeg" | "image/webp" | "image/gif"
    )
}

fn build_api_messages_json(messages: &[Turn]) -> Result<(Vec<Value>, bool), String> {
    if messages.is_empty() || messages.len() > 26 {
        return Err("对话格式或长度无效".into());
    }
    let mut has_images = false;
    let mut non_system_count = 0usize;
    let mut out = Vec::with_capacity(messages.len());

    for (idx, turn) in messages.iter().enumerate() {
        match turn.role.as_str() {
            "system" => {
                if idx != 0 || !turn.images.is_empty() {
                    return Err("系统提示词位置或格式无效".into());
                }
                out.push(json!({ "role": "system", "content": turn.content }));
            }
            "user" | "assistant" => {
                non_system_count += 1;
                if turn.images.is_empty() {
                    out.push(json!({ "role": turn.role, "content": turn.content }));
                } else {
                    if turn.role != "user" || turn.images.len() > 3 {
                        return Err("仅用户消息支持最多 3 张图片附件".into());
                    }
                    has_images = true;
                    let mut parts = Vec::with_capacity(turn.images.len() + 1);
                    if !turn.content.is_empty() {
                        parts.push(json!({ "type": "text", "text": turn.content }));
                    }
                    for img in &turn.images {
                        let mime = img.mime.trim();
                        if !valid_image_mime(mime)
                            || img.data_base64.is_empty()
                            || img.data_base64.len() > 8 * 1024 * 1024
                            || !img.data_base64.bytes().all(|b| {
                                b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=')
                            })
                        {
                            return Err("图片格式无效或体积过大（仅支持 PNG/JPEG/WEBP/GIF）".into());
                        }
                        parts.push(json!({
                            "type": "image_url",
                            "image_url": { "url": format!("data:{mime};base64,{}", img.data_base64) }
                        }));
                    }
                    out.push(json!({ "role": "user", "content": parts }));
                }
            }
            _ => return Err("对话格式无效".into()),
        }
    }

    if non_system_count == 0 {
        return Err("对话格式无效".into());
    }
    Ok((out, has_images))
}

fn complete(
    profile: ApiProfile,
    messages: Vec<Turn>,
    id: String,
    data_dir: &Path,
    work_dir: Option<&str>,
    app: Option<&AppHandle>,
) -> Result<ApiChatResult, String> {
    if direct::supported(&profile.provider) {
        return direct::run(&profile, &messages, id, work_dir, app);
    }
    let (base, key) = resolve_base_and_key(&profile, Some(data_dir), true)?;
    let url = endpoint(&base)?;
    send(profile, messages, id, url, key, app)
}

fn send(
    profile: ApiProfile,
    messages: Vec<Turn>,
    id: String,
    url: String,
    key: String,
    app: Option<&AppHandle>,
) -> Result<ApiChatResult, String> {
    let started = Instant::now();
    let (api_messages, has_images) = build_api_messages_json(&messages)?;
    let mut payload = json!({
        "model": profile.model,
        "stream": true,
        "messages": api_messages
    });
    if profile.provider == "deepseek" {
        payload["stream_options"] = json!({ "include_usage": true });
    }
    let body = payload.to_string();
    let max_body = if has_images {
        16 * 1024 * 1024
    } else {
        512 * 1024
    };
    if body.len() > max_body {
        return Err("对话或附件过长，请新建上下文或精简内容".into());
    }
    // Neither the key nor the prompt goes into process arguments, files or logs.
    let config = format!(
        "header = \"Authorization: Bearer {key}\"\ndata-binary = {}\n",
        json!(body)
    );
    let cmd = curl_command(&url, &profile.key_env, true)?;

    let req_id_emit = id.clone();
    let key_clone = key.clone();
    let mut saw_sse = false;
    let mut stream_err = false;
    let mut content_acc = String::new();
    let mut reasoning_acc = String::new();
    let mut usage_acc: Option<ApiChatUsage> = None;

    let raw = exchange_streaming(
        cmd,
        id,
        config,
        "无法启动系统 curl",
        "连接失败或超时，请检查网络与 API 地址",
        |line_bytes| {
            let Ok(line_str) = std::str::from_utf8(line_bytes) else {
                return;
            };
            let trimmed = line_str.trim();
            let Some(data) = trimmed.strip_prefix("data:") else {
                return;
            };
            let data = data.trim();
            if data.is_empty() || data == "[DONE]" {
                return;
            }
            let Ok(val) = serde_json::from_str::<Value>(data) else {
                return;
            };
            saw_sse = true;
            if val.get("error").is_some_and(|e| !e.is_null()) {
                stream_err = true;
                return;
            }
            if let Some(u) = extract_usage(&val) {
                usage_acc = Some(u);
            }
            let delta_obj = &val["choices"][0]["delta"];
            let delta = delta_obj["content"]
                .as_str()
                .map(|s| redact(s, &key_clone))
                .filter(|s| !s.is_empty());
            let r_delta = delta_obj
                .get("reasoning_content")
                .or_else(|| delta_obj.get("reasoning"))
                .and_then(|v| v.as_str())
                .map(|s| redact(s, &key_clone))
                .filter(|s| !s.is_empty());
            if let Some(ref d) = delta {
                content_acc.push_str(d);
            }
            if let Some(ref rd) = r_delta {
                reasoning_acc.push_str(rd);
            }
            emit_chunk(app, &req_id_emit, delta, r_delta);
        },
    )?;

    let duration_ms = started.elapsed().as_millis() as u64;
    let raw_str = std::str::from_utf8(&raw).map_err(|_| "响应编码无效")?;
    let (resp_body, code) = raw_str
        .rsplit_once(STATUS_MARKER)
        .ok_or("API 未返回有效响应")?;
    http_code_error(code)?;

    if saw_sse {
        if stream_err && content_acc.trim().is_empty() {
            return Err("API 流式响应返回错误，请检查模型和额度".into());
        }
        if content_acc.trim().is_empty() {
            return Err("接口未返回文字，请检查模型是否支持 Chat Completions".into());
        }
        return Ok(ApiChatResult {
            content: content_acc,
            reasoning: if reasoning_acc.trim().is_empty() {
                None
            } else {
                Some(reasoning_acc)
            },
            usage: usage_acc,
            duration_ms,
        });
    }

    parse_non_stream_json(resp_body, &key, duration_ms)
}

pub(super) struct ExchangeOutput {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

pub(super) fn exchange(
    cmd: Command,
    id: String,
    config: String,
    start_error: &str,
    run_error: &str,
) -> Result<Vec<u8>, String> {
    exchange_streaming(cmd, id, config, start_error, run_error, |_| {})
}

pub(super) fn exchange_streaming<F>(
    cmd: Command,
    id: String,
    config: String,
    start_error: &str,
    run_error: &str,
    on_line: F,
) -> Result<Vec<u8>, String>
where
    F: FnMut(&[u8]),
{
    exchange_streaming_with_stderr(cmd, id, config, start_error, run_error, on_line)
        .map(|out| out.stdout)
}

pub(super) fn exchange_streaming_with_stderr<F>(
    mut cmd: Command,
    id: String,
    config: String,
    start_error: &str,
    run_error: &str,
    mut on_line: F,
) -> Result<ExchangeOutput, String>
where
    F: FnMut(&[u8]),
{
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let (mut input, output, err_output) = {
        let mut requests = REQUESTS.lock().map_err(|_| "请求状态异常")?;
        if requests.contains_key(&id) {
            return Err("请求已发送".into());
        }
        let mut child = cmd.spawn().map_err(|_| start_error)?;
        let pipes = (
            child.stdin.take().unwrap(),
            child.stdout.take().unwrap(),
            child.stderr.take().unwrap(),
        );
        requests.insert(id.clone(), child);
        pipes
    };

    const MAX_OUTPUT: usize = 4 * 1024 * 1024;
    const MAX_STDERR: usize = 16 * 1024;
    let stderr_handle = std::thread::spawn(move || {
        use std::io::Read;
        let mut reader = BufReader::new(err_output);
        let mut captured = Vec::new();
        let mut buf = [0u8; 2048];
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if captured.len() < MAX_STDERR {
                        let room = MAX_STDERR - captured.len();
                        let take = n.min(room);
                        captured.extend_from_slice(&buf[..take]);
                    }
                }
            }
        }
        captured
    });

    let (tx, rx) = std::sync::mpsc::channel::<Result<Vec<u8>, ()>>();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(output);
        let mut total = 0usize;
        let mut line = Vec::new();
        loop {
            line.clear();
            match reader.read_until(b'\n', &mut line) {
                Ok(0) => break,
                Ok(n) => {
                    total = total.saturating_add(n);
                    if total > MAX_OUTPUT {
                        let _ = tx.send(Err(()));
                        break;
                    }
                    if tx.send(Ok(line.clone())).is_err() {
                        break;
                    }
                }
                Err(_) => {
                    let _ = tx.send(Err(()));
                    break;
                }
            }
        }
    });

    let writer = std::thread::spawn(move || input.write_all(config.as_bytes()));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(435);
    let mut raw = Vec::new();
    let mut read_failed = false;
    let mut reader_done = false;

    loop {
        if !reader_done && !read_failed {
            match rx.recv_timeout(std::time::Duration::from_millis(25)) {
                Ok(Ok(chunk)) => {
                    on_line(&chunk);
                    raw.extend_from_slice(&chunk);
                    while !reader_done && !read_failed {
                        match rx.try_recv() {
                            Ok(Ok(next_chunk)) => {
                                on_line(&next_chunk);
                                raw.extend_from_slice(&next_chunk);
                            }
                            Ok(Err(())) => {
                                read_failed = true;
                            }
                            Err(std::sync::mpsc::TryRecvError::Empty) => break,
                            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                                reader_done = true;
                                break;
                            }
                        }
                    }
                }
                Ok(Err(())) => {
                    read_failed = true;
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    reader_done = true;
                }
            }
        } else {
            std::thread::sleep(std::time::Duration::from_millis(25));
        }

        let mut requests = REQUESTS.lock().map_err(|_| "请求状态异常")?;
        let child = requests.get_mut(&id).ok_or("已取消")?;
        let status = child.try_wait();
        if read_failed || status.is_err() || std::time::Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            requests.remove(&id);
            return Err(if read_failed {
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
            let drain_deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
            while !reader_done {
                let remaining = drain_deadline.saturating_duration_since(std::time::Instant::now());
                if remaining.is_zero() {
                    break;
                }
                match rx.recv_timeout(remaining) {
                    Ok(Ok(chunk)) => {
                        on_line(&chunk);
                        raw.extend_from_slice(&chunk);
                    }
                    Ok(Err(())) => return Err("请求传输失败或响应过大".into()),
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        reader_done = true;
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => break,
                }
            }
            let stderr = stderr_handle.join().unwrap_or_default();
            return Ok(ExchangeOutput {
                stdout: raw,
                stderr,
            });
        }
        drop(requests);
    }
}

#[tauri::command]
pub async fn api_chat(
    app: AppHandle,
    state: State<'_, AppState>,
    profile: ApiProfile,
    messages: Vec<Turn>,
    request_id: String,
    work_dir: Option<String>,
) -> Result<ApiChatResult, String> {
    let data_dir = state.data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        complete(
            profile,
            messages,
            request_id,
            &data_dir,
            work_dir.as_deref(),
            Some(&app),
        )
    })
    .await
    .map_err(|_| "请求任务异常".to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_compatible_streaming_and_non_stream_fallback() {
        use std::io::{BufRead, BufReader, Read};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = endpoint(&format!("http://{}/v1", listener.local_addr().unwrap())).unwrap();
        let server = std::thread::spawn(move || {
            // Request 1: SSE stream with reasoning + content + usage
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
            assert_eq!(data["stream"], true);
            assert_eq!(data["messages"][0]["role"], "system");
            assert_eq!(data["messages"][1]["content"], "你好\n\"test\"\\");
            let sse = concat!(
                "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"先想\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"收\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"到example_key\"}}]}\n\n",
                "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":10,\"completion_tokens\":5,\"total_tokens\":15}}\n\n",
                "data: [DONE]\n\n"
            );
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                sse.len(),
                sse
            )
            .unwrap();

            // Request 2: non-stream JSON fallback
            let (mut stream2, _) = listener.accept().unwrap();
            let mut reader2 = BufReader::new(&stream2);
            let mut headers2 = String::new();
            while !headers2.ends_with("\r\n\r\n") {
                assert!(reader2.read_line(&mut headers2).unwrap() > 0);
            }
            let size2 = headers2
                .to_ascii_lowercase()
                .lines()
                .find_map(|s| s.strip_prefix("content-length: "))
                .unwrap()
                .parse::<usize>()
                .unwrap();
            let mut body2 = vec![0; size2];
            reader2.read_exact(&mut body2).unwrap();
            let reply2 = r#"{"choices":[{"message":{"content":"普通返回","reasoning_content":"思路"}}],"usage":{"prompt_tokens":3,"completion_tokens":2}}"#;
            write!(
                stream2,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                reply2.len(),
                reply2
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
        let turns = vec![
            Turn {
                role: "system".into(),
                content: "你是助手".into(),
                images: vec![],
            },
            Turn {
                role: "user".into(),
                content: "你好\n\"test\"\\".into(),
                images: vec![],
            },
        ];
        let res = send(
            profile,
            turns,
            "test_sse".into(),
            url.clone(),
            "example_key".into(),
            None,
        )
        .unwrap();
        assert_eq!(res.content, "收到[已隐藏]");
        assert_eq!(res.reasoning.as_deref(), Some("先想"));
        assert_eq!(
            res.usage,
            Some(ApiChatUsage {
                input_tokens: Some(10),
                output_tokens: Some(5),
                total_tokens: Some(15),
            })
        );

        let profile2 = ApiProfile {
            provider: "compatible".into(),
            key_env: "EXAMPLE_API_KEY".into(),
            model: "example".into(),
            auth_mode: None,
            secret_id: None,
            base_url: None,
        };
        let res2 = send(
            profile2,
            vec![Turn {
                role: "user".into(),
                content: "hi".into(),
                images: vec![],
            }],
            "test_json".into(),
            url,
            "example_key".into(),
            None,
        )
        .unwrap();
        assert_eq!(res2.content, "普通返回");
        assert_eq!(res2.reasoning.as_deref(), Some("思路"));
        assert_eq!(res2.usage.as_ref().and_then(|u| u.total_tokens), Some(5));
        server.join().unwrap();
    }

    #[test]
    fn multimodal_payload_and_system_validation() {
        let turns = vec![Turn {
            role: "user".into(),
            content: "看图".into(),
            images: vec![ApiImageInput {
                mime: "image/png".into(),
                data_base64: "AAAA".into(),
                name: "shot.png".into(),
            }],
        }];
        let (msgs, has_img) = build_api_messages_json(&turns).unwrap();
        assert!(has_img);
        assert_eq!(msgs[0]["content"][0]["text"], "看图");
        assert_eq!(
            msgs[0]["content"][1]["image_url"]["url"],
            "data:image/png;base64,AAAA"
        );

        assert!(build_api_messages_json(&[
            Turn {
                role: "user".into(),
                content: "u".into(),
                images: vec![]
            },
            Turn {
                role: "system".into(),
                content: "late".into(),
                images: vec![]
            }
        ])
        .is_err());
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
            parse_non_stream_json(
                r#"{"choices":[{"message":{"content":"example_key"}}]}"#,
                "example_key",
                12
            )
            .unwrap()
            .content,
            "[已隐藏]"
        );
        assert!(!check_http_status(b"example_key\n401")
            .unwrap_err()
            .contains("example_key"));
    }

    #[test]
    fn exchange_streaming_with_stderr_captures_bounded_stderr() {
        const MARK: &str = "MAYFLOWER_STDERR_TEST";
        if std::env::var_os(MARK).is_some() {
            println!("out-line");
            eprintln!("permission required: rag-mcp__get_index_stats");
            return;
        }
        let mut cmd = Command::new(std::env::current_exe().unwrap());
        cmd.env(MARK, "1").args([
            "exchange_streaming_with_stderr_captures_bounded_stderr",
            "--nocapture",
        ]);
        let mut streamed_lines = Vec::new();
        let res = exchange_streaming_with_stderr(
            cmd,
            "stderr_test".into(),
            String::new(),
            "spawn",
            "run",
            |line| streamed_lines.push(String::from_utf8_lossy(line).into_owned()),
        )
        .unwrap();
        assert!(String::from_utf8_lossy(&res.stdout).contains("out-line"));
        assert!(streamed_lines.iter().any(|l| l.contains("out-line")));
        assert!(String::from_utf8_lossy(&res.stderr)
            .contains("permission required: rag-mcp__get_index_stats"));
    }
}
