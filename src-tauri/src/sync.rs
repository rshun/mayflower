use crate::secrets;
use crate::updater::sha256_bytes;
use crate::AppState;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::State;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CloudSyncCandidate {
    pub provider: String,
    pub path: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocalDeviceInfo {
    pub os_prefix: String,
    pub hostname_hint: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncPeerStateEntry {
    pub device_id: String,
    pub payload: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncPullResult {
    pub ready: bool,
    pub warning: Option<String>,
    pub peer_states: Vec<SyncPeerStateEntry>,
    pub remote_ops: Vec<String>,
    pub new_watermarks: BTreeMap<String, u64>,
    pub skipped_corrupt_lines: usize,
}

pub fn validate_device_id(device_id: &str) -> Result<(), String> {
    let valid_prefix = device_id.starts_with("win-")
        || device_id.starts_with("mac-")
        || device_id.starts_with("lin-");
    if !valid_prefix || device_id.len() < 8 || device_id.len() > 48 {
        return Err("同步设备标识格式无效".into());
    }
    if !device_id
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err("同步设备标识仅允许小写字母、数字和短横线".into());
    }
    Ok(())
}

pub fn validate_ops_file(file_name: &str) -> Result<(), String> {
    let bytes = file_name.as_bytes();
    let valid = bytes.len() == 17
        && file_name.starts_with("ops-")
        && file_name.ends_with(".jsonl")
        && bytes[4..8].iter().all(|b| b.is_ascii_digit())
        && bytes[8] == b'-'
        && bytes[9..11].iter().all(|b| b.is_ascii_digit());
    if !valid {
        return Err("同步操作日志文件名格式无效".into());
    }
    Ok(())
}

pub fn validate_attachment_name(file_name: &str) -> Result<(), String> {
    let Some((hash, ext)) = file_name.split_once('.') else {
        return Err("同步附件文件名无效".into());
    };
    if hash.len() != 64 || !hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return Err("同步附件哈希无效".into());
    }
    if ext.is_empty()
        || ext.len() > 10
        || !ext.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    {
        return Err("同步附件扩展名无效".into());
    }
    Ok(())
}

fn contains_api_key_pattern(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i + 20 < bytes.len() {
        if &bytes[i..i + 3] == b"sk-" {
            let mut run = 0usize;
            while i + 3 + run < bytes.len() && bytes[i + 3 + run].is_ascii_alphanumeric() {
                run += 1;
            }
            if run >= 16 {
                return true;
            }
        }
        if i + 24 < bytes.len() && &bytes[i..i + 4] == b"ghp_" {
            let mut run = 0usize;
            while i + 4 + run < bytes.len() && bytes[i + 4 + run].is_ascii_alphanumeric() {
                run += 1;
            }
            if run >= 20 {
                return true;
            }
        }
        i += 1;
    }
    false
}

/// Enforces the zero-credentials-in-cloud boundary before writing any plaintext sync artifact.
/// Encrypted envelopes (`"schema":"moonstone.e2ee.v1"` or legacy `"mayflower.e2ee.v1"`) are verified structurally.
pub fn assert_no_secrets_in_payload(raw: &str) -> Result<(), String> {
    if let Ok(val) = serde_json::from_str::<Value>(raw) {
        if matches!(
            val.get("schema").and_then(|v| v.as_str()),
            Some("moonstone.e2ee.v1") | Some("mayflower.e2ee.v1")
        ) {
            if val.get("ciphertext").and_then(|v| v.as_str()).is_some()
                && val.get("iv").and_then(|v| v.as_str()).is_some()
                && val.get("salt").and_then(|v| v.as_str()).is_some()
            {
                return Ok(());
            }
            return Err("无效的 E2EE 同步信封格式".into());
        }
    }

    const FORBIDDEN_MARKERS: &[&str] = &[
        "\"secretId\"",
        "\"tokenSecretId\"",
        "\"DESKTOP_TOKEN\"",
        "\"exePath\"",
        "\"logPath\"",
        "BEGIN RSA PRIVATE KEY",
        "BEGIN OPENSSH PRIVATE KEY",
        "BEGIN EC PRIVATE KEY",
    ];
    for marker in FORBIDDEN_MARKERS {
        if raw.contains(marker) {
            return Err(format!("安全拦截：同步数据包含禁止出机的字段 ({marker})"));
        }
    }
    if contains_api_key_pattern(raw) {
        return Err("安全拦截：同步明文疑似包含 API Key 或访问令牌，已阻止写入".into());
    }
    Ok(())
}

pub fn write_file_atomic(target: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = target.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| format!("创建同步目录失败: {e}"))?;
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_name = format!(
        ".{}.{}.{}.tmp",
        target
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("sync"),
        std::process::id(),
        nanos
    );
    let tmp_path = target.with_file_name(tmp_name);
    {
        let mut f = File::create(&tmp_path).map_err(|e| format!("创建临时同步文件失败: {e}"))?;
        f.write_all(bytes)
            .map_err(|e| format!("写入临时同步文件失败: {e}"))?;
        f.sync_all().map_err(|e| format!("刷盘临时同步文件失败: {e}"))?;
    }
    fs::rename(&tmp_path, target).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!("原子替换同步文件失败: {e}")
    })
}

/// Reads complete `\n`-terminated JSON lines from `path` starting at `byte_offset`.
/// Never advances the watermark past an incomplete trailing line (cloud partial upload tolerance).
pub fn read_ops_since(path: &Path, byte_offset: u64) -> Result<(Vec<String>, u64, usize), String> {
    let meta = match fs::metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((vec![], 0, 0)),
        Err(e) => return Err(format!("读取同步日志文件信息失败: {e}")),
    };
    let len = meta.len();
    if byte_offset >= len {
        return Ok((vec![], len, 0));
    }

    let mut file = File::open(path).map_err(|e| format!("打开同步日志文件失败: {e}"))?;
    file.seek(SeekFrom::Start(byte_offset))
        .map_err(|e| format!("定位同步日志偏移失败: {e}"))?;

    let mut reader = BufReader::new(file);
    let mut cursor = byte_offset;
    let mut valid_lines = Vec::new();
    let mut skipped_corrupt = 0usize;
    let mut buf = Vec::new();

    loop {
        buf.clear();
        let read_bytes = reader
            .read_until(b'\n', &mut buf)
            .map_err(|e| format!("读取同步日志增量失败: {e}"))?;
        if read_bytes == 0 {
            break;
        }
        if !buf.ends_with(b"\n") {
            // Incomplete line (still syncing via cloud provider); hold watermark before this line.
            break;
        }
        cursor = cursor.saturating_add(read_bytes as u64);
        let Ok(line_str) = std::str::from_utf8(&buf) else {
            skipped_corrupt += 1;
            continue;
        };
        let trimmed = line_str.trim();
        if trimmed.is_empty() {
            continue;
        }
        match serde_json::from_str::<Value>(trimmed) {
            Ok(v) if v.is_object() => valid_lines.push(trimmed.to_owned()),
            _ => skipped_corrupt += 1,
        }
    }

    Ok((valid_lines, cursor, skipped_corrupt))
}

fn ensure_sync_root(sync_dir: &str) -> Result<PathBuf, String> {
    let trimmed = sync_dir.trim();
    if trimmed.is_empty() {
        return Err("请先选择网盘同步目录".into());
    }
    let root = PathBuf::from(trimmed);
    if !root.is_absolute() {
        return Err("同步目录必须为绝对路径".into());
    }
    if root.exists() && !root.is_dir() {
        return Err("同步路径不是有效的文件夹".into());
    }
    Ok(root)
}

fn write_manifest_if_missing(root: &Path) -> Result<(), String> {
    let manifest_path = root.join("manifest.json");
    if manifest_path.exists() {
        return Ok(());
    }
    let manifest = serde_json::json!({
        "schema": "moonstone.sync.v1",
        "layout": "per-device-exclusive-write",
        "note": "Zero credentials. Each device only writes under devices/<deviceId>/."
    });
    let serialized = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    write_file_atomic(&manifest_path, serialized.as_bytes())
}

#[tauri::command]
pub fn detect_cloud_sync_dirs() -> Vec<CloudSyncCandidate> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    let mut push_if_dir = |provider: &str, path: PathBuf| {
        if path.is_dir() {
            let s = path.to_string_lossy().to_string();
            if seen.insert(s.clone()) {
                out.push(CloudSyncCandidate {
                    provider: provider.to_owned(),
                    path: s,
                });
            }
        }
    };

    for env_key in ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"] {
        if let Some(val) = std::env::var_os(env_key).filter(|v| !v.is_empty()) {
            let base = PathBuf::from(val);
            push_if_dir("OneDrive", base.join("MoonstoneSync"));
            push_if_dir("OneDrive", base.join("MayflowerSync"));
        }
    }

    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);
    if let Some(h) = home {
        push_if_dir("Dropbox", h.join("Dropbox").join("MoonstoneSync"));
        push_if_dir("Dropbox", h.join("Dropbox").join("MayflowerSync"));
        push_if_dir("OneDrive", h.join("OneDrive").join("MoonstoneSync"));
        push_if_dir("OneDrive", h.join("OneDrive").join("MayflowerSync"));
        let cloud_storage = h.join("Library").join("CloudStorage");
        if let Ok(entries) = fs::read_dir(&cloud_storage) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                let lower = name.to_ascii_lowercase();
                if lower.starts_with("onedrive") {
                    push_if_dir("OneDrive", entry.path().join("MoonstoneSync"));
                    push_if_dir("OneDrive", entry.path().join("MayflowerSync"));
                } else if lower.starts_with("dropbox") {
                    push_if_dir("Dropbox", entry.path().join("MoonstoneSync"));
                    push_if_dir("Dropbox", entry.path().join("MayflowerSync"));
                }
            }
        }
        let icloud = h
            .join("Library")
            .join("Mobile Documents")
            .join("com~apple~CloudDocs");
        push_if_dir("iCloud Drive", icloud.join("MoonstoneSync"));
        push_if_dir("iCloud Drive", icloud.join("MayflowerSync"));
    }

    out
}

#[tauri::command]
pub fn get_local_device_info() -> LocalDeviceInfo {
    let os_prefix = if cfg!(windows) {
        "win"
    } else if cfg!(target_os = "macos") {
        "mac"
    } else {
        "lin"
    }
    .to_owned();
    let hostname_hint = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| os_prefix.clone());
    LocalDeviceInfo {
        os_prefix,
        hostname_hint,
    }
}

#[tauri::command]
pub fn sync_write_device_state(
    sync_dir: String,
    device_id: String,
    state_payload: String,
) -> Result<(), String> {
    validate_device_id(&device_id)?;
    assert_no_secrets_in_payload(&state_payload)?;
    let root = ensure_sync_root(&sync_dir)?;
    fs::create_dir_all(root.join("devices").join(&device_id))
        .map_err(|e| format!("创建设备同步目录失败: {e}"))?;
    write_manifest_if_missing(&root)?;
    let state_path = root.join("devices").join(&device_id).join("state.json");
    write_file_atomic(&state_path, state_payload.as_bytes())
}

#[tauri::command]
pub fn sync_append_device_ops(
    sync_dir: String,
    device_id: String,
    ops_file: String,
    lines: Vec<String>,
) -> Result<usize, String> {
    validate_device_id(&device_id)?;
    validate_ops_file(&ops_file)?;
    if lines.is_empty() {
        return Ok(0);
    }
    for line in &lines {
        if line.contains('\n') || line.contains('\r') {
            return Err("单条同步操作不允许包含换行符".into());
        }
        assert_no_secrets_in_payload(line)?;
        let parsed: Value =
            serde_json::from_str(line).map_err(|_| "同步操作记录不是合法 JSON".to_string())?;
        if !parsed.is_object() {
            return Err("同步操作记录必须是 JSON 对象".into());
        }
    }

    let root = ensure_sync_root(&sync_dir)?;
    let dev_dir = root.join("devices").join(&device_id);
    fs::create_dir_all(&dev_dir).map_err(|e| format!("创建设备同步目录失败: {e}"))?;
    write_manifest_if_missing(&root)?;

    let ops_path = dev_dir.join(&ops_file);
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&ops_path)
        .map_err(|e| format!("打开同步日志文件失败: {e}"))?;

    for line in &lines {
        writeln!(file, "{}", line.trim()).map_err(|e| format!("追加同步日志失败: {e}"))?;
    }
    file.flush().map_err(|e| format!("刷新同步日志失败: {e}"))?;
    Ok(lines.len())
}

#[tauri::command]
pub fn sync_pull_remote_changes(
    sync_dir: String,
    local_device_id: String,
    watermarks: BTreeMap<String, u64>,
) -> Result<SyncPullResult, String> {
    validate_device_id(&local_device_id)?;
    let root = ensure_sync_root(&sync_dir)?;
    let devices_dir = root.join("devices");
    if !devices_dir.exists() {
        return Ok(SyncPullResult {
            ready: root.exists(),
            warning: if root.exists() {
                None
            } else {
                Some("等待网盘目录就绪".into())
            },
            peer_states: vec![],
            remote_ops: vec![],
            new_watermarks: watermarks,
            skipped_corrupt_lines: 0,
        });
    }

    let mut peer_states = Vec::new();
    let mut remote_ops = Vec::new();
    let mut new_watermarks = watermarks;
    let mut skipped_corrupt_lines = 0usize;
    let mut warnings: Vec<String> = Vec::new();

    let entries = match fs::read_dir(&devices_dir) {
        Ok(e) => e,
        Err(e) => {
            return Ok(SyncPullResult {
                ready: false,
                warning: Some(format!("等待网盘目录就绪: {e}")),
                peer_states: vec![],
                remote_ops: vec![],
                new_watermarks,
                skipped_corrupt_lines: 0,
            });
        }
    };

    let mut peer_dirs: Vec<(String, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let dev_id = entry.file_name().to_string_lossy().to_string();
        if dev_id == local_device_id || validate_device_id(&dev_id).is_err() {
            continue;
        }
        if entry.path().is_dir() {
            peer_dirs.push((dev_id, entry.path()));
        }
    }
    peer_dirs.sort_by(|a, b| a.0.cmp(&b.0));

    for (dev_id, dir_path) in peer_dirs {
        let state_path = dir_path.join("state.json");
        if state_path.is_file() {
            match fs::read_to_string(&state_path) {
                Ok(raw) => {
                    if serde_json::from_str::<Value>(&raw).is_ok() {
                        peer_states.push(SyncPeerStateEntry {
                            device_id: dev_id.clone(),
                            payload: raw,
                        });
                    } else {
                        warnings.push(format!("设备 {dev_id} 状态文件正在同步中，稍后重试"));
                    }
                }
                Err(e) => {
                    warnings.push(format!("读取设备 {dev_id} 状态暂未就绪: {e}"));
                }
            }
        }

        let mut ops_files: Vec<(String, PathBuf)> = Vec::new();
        if let Ok(files) = fs::read_dir(&dir_path) {
            for f in files.flatten() {
                let name = f.file_name().to_string_lossy().to_string();
                if validate_ops_file(&name).is_ok() && f.path().is_file() {
                    ops_files.push((name, f.path()));
                }
            }
        }
        ops_files.sort_by(|a, b| a.0.cmp(&b.0));

        for (ops_name, ops_path) in ops_files {
            let wm_key = format!("{dev_id}/{ops_name}");
            let start_offset = *new_watermarks.get(&wm_key).unwrap_or(&0);
            match read_ops_since(&ops_path, start_offset) {
                Ok((lines, end_offset, skipped)) => {
                    remote_ops.extend(lines);
                    new_watermarks.insert(wm_key, end_offset);
                    skipped_corrupt_lines += skipped;
                }
                Err(e) => {
                    warnings.push(format!("读取 {dev_id}/{ops_name} 失败: {e}"));
                }
            }
        }
    }

    Ok(SyncPullResult {
        ready: true,
        warning: if warnings.is_empty() {
            None
        } else {
            Some(warnings.join("；"))
        },
        peer_states,
        remote_ops,
        new_watermarks,
        skipped_corrupt_lines,
    })
}

#[tauri::command]
pub fn sync_store_attachment(
    sync_dir: String,
    ext: String,
    bytes: Vec<u8>,
) -> Result<String, String> {
    if bytes.is_empty() || bytes.len() > 24 * 1024 * 1024 {
        return Err("同步附件大小超出限制（上限 24MB）".into());
    }
    let clean_ext: String = ext
        .trim()
        .trim_start_matches('.')
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .take(10)
        .collect();
    let final_ext = if clean_ext.is_empty() {
        "bin".to_owned()
    } else {
        clean_ext
    };
    let hash = sha256_bytes(&bytes);
    let file_name = format!("{hash}.{final_ext}");
    validate_attachment_name(&file_name)?;

    let root = ensure_sync_root(&sync_dir)?;
    let attach_dir = root.join("attachments");
    fs::create_dir_all(&attach_dir).map_err(|e| format!("创建同步附件目录失败: {e}"))?;
    let target = attach_dir.join(&file_name);
    if !target.exists() {
        write_file_atomic(&target, &bytes)?;
    }
    Ok(file_name)
}

#[tauri::command]
pub fn sync_read_attachment(sync_dir: String, file_name: String) -> Result<Vec<u8>, String> {
    validate_attachment_name(&file_name)?;
    let root = ensure_sync_root(&sync_dir)?;
    let target = root.join("attachments").join(&file_name);
    fs::read(&target).map_err(|e| format!("读取同步附件失败: {e}"))
}

#[tauri::command]
pub fn sync_match_local_repos(
    dev_roots: Vec<String>,
    repo_hints: Vec<String>,
) -> HashMap<String, String> {
    let wanted: HashSet<String> = repo_hints
        .into_iter()
        .map(|h| h.trim().to_ascii_lowercase())
        .filter(|h| !h.is_empty() && !h.contains('/') && !h.contains('\\') && h != "..")
        .collect();
    let mut matched = HashMap::new();
    if wanted.is_empty() {
        return matched;
    }

    for root_raw in dev_roots {
        let root = PathBuf::from(root_raw.trim());
        if !root.is_dir() {
            continue;
        }
        if let Some(root_name) = root.file_name().and_then(|n| n.to_str()) {
            let key = root_name.to_ascii_lowercase();
            if wanted.contains(&key) && !matched.contains_key(&key) {
                matched.insert(key, root.to_string_lossy().to_string());
            }
        }
        if let Ok(level1) = fs::read_dir(&root) {
            for e1 in level1.flatten() {
                let p1 = e1.path();
                if !p1.is_dir() {
                    continue;
                }
                let name1 = e1.file_name().to_string_lossy().to_string();
                if name1.starts_with('.') || name1 == "node_modules" || name1 == "target" {
                    continue;
                }
                let key1 = name1.to_ascii_lowercase();
                if wanted.contains(&key1) && !matched.contains_key(&key1) {
                    matched.insert(key1, p1.to_string_lossy().to_string());
                }
                if let Ok(level2) = fs::read_dir(&p1) {
                    for e2 in level2.flatten() {
                        let p2 = e2.path();
                        if !p2.is_dir() {
                            continue;
                        }
                        let name2 = e2.file_name().to_string_lossy().to_string();
                        if name2.starts_with('.') || name2 == "node_modules" || name2 == "target" {
                            continue;
                        }
                        let key2 = name2.to_ascii_lowercase();
                        if wanted.contains(&key2) && !matched.contains_key(&key2) {
                            matched.insert(key2, p2.to_string_lossy().to_string());
                        }
                    }
                }
            }
        }
    }
    matched
}

#[tauri::command]
pub fn sync_save_passphrase(state: State<'_, AppState>, passphrase: String) -> Result<(), String> {
    secrets::save_sync_passphrase(&state.data_dir, &passphrase)
}

#[tauri::command]
pub fn sync_has_passphrase(state: State<'_, AppState>) -> Result<bool, String> {
    secrets::has_sync_passphrase(&state.data_dir)
}

#[tauri::command]
pub fn sync_load_passphrase(state: State<'_, AppState>) -> Result<String, String> {
    secrets::load_sync_passphrase(&state.data_dir)
}

#[tauri::command]
pub fn sync_delete_passphrase(state: State<'_, AppState>) -> Result<(), String> {
    secrets::delete_sync_passphrase(&state.data_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_device_ops_and_attachment_names() {
        assert!(validate_device_id("win-ab12cd34").is_ok());
        assert!(validate_device_id("mac-studio-01").is_ok());
        for bad in ["win-../x", "WIN-123456", "other-12345", "win-1", "win-a/b"] {
            assert!(validate_device_id(bad).is_err(), "should reject {bad}");
        }

        assert!(validate_ops_file("ops-2026-12.jsonl").is_ok());
        for bad in ["ops-2026-12.json", "../ops-2026-12.jsonl", "ops-26-12.jsonl"] {
            assert!(validate_ops_file(bad).is_err(), "should reject {bad}");
        }

        let sha = "a".repeat(64);
        assert!(validate_attachment_name(&format!("{sha}.png")).is_ok());
        assert!(validate_attachment_name("../bad.png").is_err());
        assert!(validate_attachment_name(&format!("{sha}.PNG")).is_err());
    }

    #[test]
    fn blocks_secrets_in_plaintext_sync_and_allows_e2ee_envelope() {
        assert!(assert_no_secrets_in_payload(r#"{"projects":[]}"#).is_ok());
        assert!(assert_no_secrets_in_payload(r#"{"secretId":"sec_1234"}"#).is_err());
        assert!(assert_no_secrets_in_payload(r#"{"DESKTOP_TOKEN":"abc"}"#).is_err());
        assert!(assert_no_secrets_in_payload(r#"{"apiKey":"sk-abcdefghijklmnopqrst"}"#).is_err());
        assert!(
            assert_no_secrets_in_payload(
                r#"{"schema":"moonstone.e2ee.v1","salt":"ab","iv":"cd","ciphertext":"ef"}"#
            )
            .is_ok()
        );
        // Legacy Mayflower E2EE envelopes remain accepted for smooth migration.
        assert!(
            assert_no_secrets_in_payload(
                r#"{"schema":"mayflower.e2ee.v1","salt":"ab","iv":"cd","ciphertext":"ef"}"#
            )
            .is_ok()
        );
    }

    #[test]
    fn reads_incremental_ops_with_watermark_and_tolerates_incomplete_trailing_line() {
        let dir = std::env::temp_dir().join(format!("moonstone_sync_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        sync_write_device_state(
            dir.to_string_lossy().into_owned(),
            "mac-peer-0001".into(),
            r#"{"projects":[],"requirements":[]}"#.into(),
        )
        .unwrap();

        let peer_ops_path = dir.join("devices").join("mac-peer-0001").join("ops-2026-12.jsonl");
        let line1 = r#"{"op":"upsert_message","id":"m1"}"#;
        let line2_partial = r#"{"op":"upsert_message","id":"m2""#; // missing closing brace + \n
        fs::write(&peer_ops_path, format!("{line1}\n{line2_partial}")).unwrap();

        let pull1 = sync_pull_remote_changes(
            dir.to_string_lossy().into_owned(),
            "win-local-0001".into(),
            BTreeMap::new(),
        )
        .unwrap();
        assert_eq!(pull1.peer_states.len(), 1);
        assert_eq!(pull1.remote_ops, vec![line1.to_owned()]);
        let wm = *pull1
            .new_watermarks
            .get("mac-peer-0001/ops-2026-12.jsonl")
            .unwrap();
        assert_eq!(wm as usize, line1.len() + 1);

        // Complete the partial line + add corrupt line + line3
        let mut f = OpenOptions::new().append(true).open(&peer_ops_path).unwrap();
        write!(
            f,
            "}}\n{{corrupt_json\n{{\"op\":\"delete_message\",\"id\":\"m1\"}}\n"
        )
        .unwrap();
        drop(f);

        let pull2 = sync_pull_remote_changes(
            dir.to_string_lossy().into_owned(),
            "win-local-0001".into(),
            pull1.new_watermarks,
        )
        .unwrap();
        assert_eq!(pull2.remote_ops.len(), 2);
        assert_eq!(pull2.skipped_corrupt_lines, 1);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn matches_local_repos_by_hint_case_insensitively() {
        let dir = std::env::temp_dir().join(format!("moonstone_repo_match_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let repo_dir = dir.join("workspace").join("Moonstone");
        fs::create_dir_all(&repo_dir).unwrap();

        let matched = sync_match_local_repos(
            vec![dir.to_string_lossy().into_owned()],
            vec!["moonstone".into(), "other".into()],
        );
        assert_eq!(
            matched.get("moonstone").map(String::as_str),
            Some(repo_dir.to_string_lossy().as_ref())
        );
        assert!(!matched.contains_key("other"));

        let _ = fs::remove_dir_all(&dir);
    }
}
