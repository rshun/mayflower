use crate::mcp_client::{self, McpProbeResult};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

const MAX_SKILL_INDEX_BYTES: u64 = 256 * 1024;
const MAX_SKILL_READ_BYTES: u64 = 64 * 1024;
const MAX_MCP_CONFIG_BYTES: u64 = 512 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionsConfig {
    #[serde(default = "default_skills_dirs")]
    pub skills_dirs: Vec<String>,
    #[serde(default = "default_mcp_config_path_str")]
    pub mcp_config_path: String,
    #[serde(default)]
    pub disabled_skills: Vec<String>,
    #[serde(default)]
    pub disabled_mcp_servers: Vec<String>,
    #[serde(default = "default_true")]
    pub auto_inject_skill_index: bool,
    #[serde(default = "default_true")]
    pub enable_api_mcp_tools: bool,
    #[serde(default = "default_true")]
    pub include_project_skills: bool,
}

fn default_true() -> bool {
    true
}

fn default_skills_dirs() -> Vec<String> {
    vec![
        "~/.gemini/config/skills".to_owned(),
        "~/.agents/skills".to_owned(),
        "~/.mayflower/skills".to_owned(),
    ]
}

fn default_mcp_config_path_str() -> String {
    "~/.mayflower/mcp_config.json".to_owned()
}

impl Default for ExtensionsConfig {
    fn default() -> Self {
        Self {
            skills_dirs: default_skills_dirs(),
            mcp_config_path: default_mcp_config_path_str(),
            disabled_skills: Vec::new(),
            disabled_mcp_servers: Vec::new(),
            auto_inject_skill_index: true,
            enable_api_mcp_tools: true,
            include_project_skills: true,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedExtensionPathItem {
    pub label: String,
    pub path: String,
    pub resolved_path: String,
    pub exists: bool,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedExtensionPaths {
    pub config_path: String,
    pub config_exists: bool,
    pub items: Vec<DetectedExtensionPathItem>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillSummary {
    pub name: String,
    pub description: String,
    pub scope: String,
    pub source_dir: String,
    pub skill_dir: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillContent {
    pub name: String,
    pub description: String,
    pub scope: String,
    pub content: String,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServerSummary {
    pub name: String,
    pub transport: String,
    pub command_preview: Option<String>,
    pub url_preview: Option<String>,
    pub env_key_names: Vec<String>,
    pub header_key_names: Vec<String>,
    pub enabled: bool,
    pub config_disabled: bool,
    pub config_error: Option<String>,
}

// Intentionally does NOT derive Serialize so secrets in env/headers can never cross Tauri IPC.
#[derive(Debug, Clone)]
pub(crate) enum RawMcpTransport {
    Stdio {
        command: String,
        args: Vec<String>,
        env: HashMap<String, String>,
        cwd: Option<String>,
    },
    Http {
        url: String,
        headers: HashMap<String, String>,
    },
}

#[derive(Debug, Clone)]
pub(crate) struct RawMcpServer {
    pub name: String,
    pub transport: RawMcpTransport,
    pub enabled: bool,
    pub config_disabled: bool,
    pub config_error: Option<String>,
}

pub(crate) fn user_home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        env::var_os("USERPROFILE")
            .or_else(|| env::var_os("HOME"))
            .map(PathBuf::from)
    }
    #[cfg(not(windows))]
    {
        env::var_os("HOME").map(PathBuf::from)
    }
}

pub(crate) fn expand_tilde(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        if let Some(home) = user_home_dir() {
            return home;
        }
    } else if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
    {
        if let Some(home) = user_home_dir() {
            let mut out = home;
            for part in rest.split(['/', '\\']).filter(|s| !s.is_empty()) {
                out.push(part);
            }
            return out;
        }
    }
    PathBuf::from(trimmed)
}

fn default_extensions_config_path() -> Result<PathBuf, String> {
    let home = user_home_dir().ok_or("找不到本机用户目录")?;
    Ok(home.join(".mayflower").join("extensions.json"))
}

fn sanitize_config(mut cfg: ExtensionsConfig) -> ExtensionsConfig {
    let mut seen_dirs = HashSet::new();
    let mut clean_dirs = Vec::new();
    for d in cfg.skills_dirs {
        let t = d.trim().to_owned();
        if t.is_empty() {
            continue;
        }
        let key = t.to_ascii_lowercase();
        if seen_dirs.insert(key) {
            clean_dirs.push(t);
        }
    }
    cfg.skills_dirs = clean_dirs;
    cfg.mcp_config_path = cfg.mcp_config_path.trim().to_owned();
    if cfg.mcp_config_path.is_empty() {
        cfg.mcp_config_path = default_mcp_config_path_str();
    }
    cfg.disabled_skills = cfg
        .disabled_skills
        .into_iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    cfg.disabled_mcp_servers = cfg
        .disabled_mcp_servers
        .into_iter()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    cfg
}

pub(crate) fn load_extensions_config_from_path(path: &Path) -> ExtensionsConfig {
    let Ok(raw) = fs::read_to_string(path) else {
        return ExtensionsConfig::default();
    };
    let parsed = serde_json::from_str::<ExtensionsConfig>(&raw).unwrap_or_default();
    sanitize_config(parsed)
}

pub(crate) fn load_extensions_config() -> ExtensionsConfig {
    let Ok(path) = default_extensions_config_path() else {
        return ExtensionsConfig::default();
    };
    load_extensions_config_from_path(&path)
}

fn save_extensions_config_to_path(
    path: &Path,
    cfg: ExtensionsConfig,
) -> Result<ExtensionsConfig, String> {
    let clean = sanitize_config(cfg);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建扩展配置目录失败: {e}"))?;
    }
    let json =
        serde_json::to_string_pretty(&clean).map_err(|e| format!("序列化扩展配置失败: {e}"))?;
    fs::write(path, format!("{json}\n")).map_err(|e| format!("保存扩展配置失败: {e}"))?;
    Ok(clean)
}

#[tauri::command]
pub fn get_extensions_config() -> ExtensionsConfig {
    load_extensions_config()
}

#[tauri::command]
pub fn save_extensions_config(config: ExtensionsConfig) -> Result<ExtensionsConfig, String> {
    let path = default_extensions_config_path()?;
    save_extensions_config_to_path(&path, config)
}

#[tauri::command]
pub fn detect_common_extension_paths() -> Result<DetectedExtensionPaths, String> {
    let cfg_path = default_extensions_config_path()?;
    let candidates = [
        (
            "Gemini 全局 Skills",
            "~/.gemini/config/skills",
            "skills_dir",
        ),
        (
            "Gemini MCP 配置",
            "~/.gemini/config/mcp_config.json",
            "mcp_file",
        ),
        ("通用 Agent Skills", "~/.agents/skills", "skills_dir"),
        ("Mayflower Skills", "~/.mayflower/skills", "skills_dir"),
        (
            "Mayflower MCP 配置",
            "~/.mayflower/mcp_config.json",
            "mcp_file",
        ),
    ];
    let items = candidates
        .into_iter()
        .map(|(label, path, kind)| {
            let resolved = expand_tilde(path);
            let exists = if kind == "skills_dir" {
                fs::metadata(&resolved).map(|m| m.is_dir()).unwrap_or(false)
            } else {
                fs::metadata(&resolved)
                    .map(|m| m.is_file())
                    .unwrap_or(false)
            };
            DetectedExtensionPathItem {
                label: label.to_owned(),
                path: path.to_owned(),
                resolved_path: resolved.to_string_lossy().into_owned(),
                exists,
                kind: kind.to_owned(),
            }
        })
        .collect();
    Ok(DetectedExtensionPaths {
        config_path: cfg_path.to_string_lossy().into_owned(),
        config_exists: cfg_path.is_file(),
        items,
    })
}

fn unquote_yaml_scalar(raw: &str) -> String {
    let s = raw.trim();
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        return s[1..s.len() - 1].trim().to_owned();
    }
    s.to_owned()
}

pub(crate) fn parse_skill_frontmatter(raw: &str) -> (Option<String>, Option<String>, String) {
    let normalized = raw.replace("\r\n", "\n");
    let trimmed_start = normalized.trim_start_matches('\u{feff}');
    let mut name: Option<String> = None;
    let mut description: Option<String> = None;
    let mut body = trimmed_start.to_owned();

    if let Some(after_open) = trimmed_start.strip_prefix("---\n") {
        let mut fm_lines = Vec::new();
        let mut found_close = false;
        let mut offset = "---\n".len();
        for line in after_open.split_inclusive('\n') {
            offset += line.len();
            let clean_line = line.trim_end_matches('\n');
            if clean_line.trim() == "---" {
                found_close = true;
                break;
            }
            fm_lines.push(clean_line.to_owned());
        }
        if found_close {
            body = trimmed_start[offset..].trim_start_matches('\n').to_owned();
            let mut idx = 0usize;
            while idx < fm_lines.len() {
                let line = &fm_lines[idx];
                let t = line.trim();
                if t.is_empty() || t.starts_with('#') {
                    idx += 1;
                    continue;
                }
                if let Some((k, rest)) = line.split_once(':') {
                    let key = k.trim();
                    let val = rest.trim();
                    if val == ">-" || val == ">" || val == "|-" || val == "|" {
                        let is_literal = val.starts_with('|');
                        idx += 1;
                        let mut block_lines = Vec::new();
                        while idx < fm_lines.len() {
                            let next = &fm_lines[idx];
                            if next.trim().is_empty() {
                                block_lines.push(String::new());
                                idx += 1;
                                continue;
                            }
                            if next.starts_with(' ') || next.starts_with('\t') {
                                block_lines.push(next.trim().to_owned());
                                idx += 1;
                            } else {
                                break;
                            }
                        }
                        let joined = if is_literal {
                            block_lines.join("\n")
                        } else {
                            block_lines
                                .into_iter()
                                .filter(|l| !l.is_empty())
                                .collect::<Vec<_>>()
                                .join(" ")
                        }
                        .trim()
                        .to_owned();
                        if !joined.is_empty() {
                            if key == "name" && name.is_none() {
                                name = Some(joined);
                            } else if key == "description" && description.is_none() {
                                description = Some(joined);
                            }
                        }
                        continue;
                    }
                    let scalar = unquote_yaml_scalar(val);
                    if !scalar.is_empty() {
                        if key == "name" && name.is_none() {
                            name = Some(scalar);
                        } else if key == "description" && description.is_none() {
                            description = Some(scalar);
                        }
                    }
                }
                idx += 1;
            }
        }
    }

    (name, description, body)
}

fn fallback_description_from_body(body: &str) -> String {
    for line in body.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') || t.starts_with("```") {
            continue;
        }
        return t.chars().take(180).collect();
    }
    "自定义 Skill 指南".to_owned()
}

fn resolve_skill_md_in_dir(dir: &Path) -> Option<PathBuf> {
    for fname in ["SKILL.md", "skill.md"] {
        let cand = dir.join(fname);
        if fs::metadata(&cand).map(|m| m.is_file()).unwrap_or(false) {
            return Some(cand);
        }
    }
    None
}

pub(crate) fn discover_skills_with_paths(
    cfg: &ExtensionsConfig,
    work_dir: Option<&str>,
) -> Vec<(SkillSummary, PathBuf)> {
    let mut roots: Vec<(PathBuf, &str)> = Vec::new();
    if cfg.include_project_skills {
        if let Some(wd) = work_dir.map(str::trim).filter(|s| !s.is_empty()) {
            let proj_root = PathBuf::from(wd);
            if proj_root.is_dir() {
                roots.push((proj_root.join(".agents/skills"), "project"));
                roots.push((proj_root.join(".agent/skills"), "project"));
                roots.push((proj_root.join(".claude/skills"), "project"));
            }
        }
    }
    for dir in &cfg.skills_dirs {
        let resolved = expand_tilde(dir);
        roots.push((resolved, "global"));
    }

    let disabled_set: HashSet<String> = cfg
        .disabled_skills
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .collect();
    let mut seen_names = HashSet::new();
    let mut found = Vec::new();

    for (root, scope) in roots {
        if !fs::metadata(&root).map(|m| m.is_dir()).unwrap_or(false) {
            continue;
        }
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        let mut child_dirs = Vec::new();
        for entry in entries.flatten() {
            let p = entry.path();
            if fs::metadata(&p).map(|m| m.is_dir()).unwrap_or(false) {
                child_dirs.push(p);
            }
        }
        child_dirs.sort();

        for skill_dir in child_dirs {
            let Some(skill_md) = resolve_skill_md_in_dir(&skill_dir) else {
                continue;
            };
            let Ok(meta) = fs::metadata(&skill_md) else {
                continue;
            };
            if meta.len() > MAX_SKILL_INDEX_BYTES {
                continue;
            }
            let Ok(raw) = fs::read_to_string(&skill_md) else {
                continue;
            };
            let dir_name = skill_dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("skill")
                .to_owned();
            let (parsed_name, parsed_desc, body) = parse_skill_frontmatter(&raw);
            let final_name = parsed_name
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or(dir_name);
            let name_key = final_name.to_ascii_lowercase();
            if !seen_names.insert(name_key.clone()) {
                continue;
            }
            let final_desc = parsed_desc
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| fallback_description_from_body(&body));
            let enabled = !disabled_set.contains(&name_key);
            found.push((
                SkillSummary {
                    name: final_name,
                    description: final_desc,
                    scope: scope.to_owned(),
                    source_dir: root.to_string_lossy().into_owned(),
                    skill_dir: skill_dir.to_string_lossy().into_owned(),
                    enabled,
                },
                skill_md,
            ));
        }
    }

    found
}

#[tauri::command]
pub fn list_skills(work_dir: Option<String>) -> Vec<SkillSummary> {
    let cfg = load_extensions_config();
    discover_skills_with_paths(&cfg, work_dir.as_deref())
        .into_iter()
        .map(|(summary, _)| summary)
        .collect()
}

pub(crate) fn read_skill_from_config(
    cfg: &ExtensionsConfig,
    name: &str,
    work_dir: Option<&str>,
) -> Result<SkillContent, String> {
    let target = name.trim().to_ascii_lowercase();
    if target.is_empty() {
        return Err("Skill 名称不能为空".into());
    }
    let items = discover_skills_with_paths(cfg, work_dir);
    let Some((summary, path)) = items
        .into_iter()
        .find(|(s, _)| s.name.to_ascii_lowercase() == target)
    else {
        return Err(format!("未找到 Skill：{name}"));
    };
    let raw = fs::read_to_string(&path).map_err(|e| format!("读取 Skill 内容失败: {e}"))?;
    let (_, _, body) = parse_skill_frontmatter(&raw);
    let body_trimmed = body.trim();
    let max_chars = MAX_SKILL_READ_BYTES as usize;
    let mut truncated = false;
    let content = if body_trimmed.len() > max_chars {
        truncated = true;
        let mut end = max_chars;
        while end > 0 && !body_trimmed.is_char_boundary(end) {
            end -= 1;
        }
        format!(
            "{}\n\n…（Skill 正文过长，已截断至 64KB）",
            &body_trimmed[..end]
        )
    } else {
        body_trimmed.to_owned()
    };
    Ok(SkillContent {
        name: summary.name,
        description: summary.description,
        scope: summary.scope,
        content,
        truncated,
    })
}

#[tauri::command]
pub fn read_skill(name: String, work_dir: Option<String>) -> Result<SkillContent, String> {
    let cfg = load_extensions_config();
    read_skill_from_config(&cfg, &name, work_dir.as_deref())
}

fn validate_mcp_http_url(raw: &str) -> Result<String, String> {
    let url = tauri::Url::parse(raw.trim()).map_err(|_| "MCP URL 格式无效".to_owned())?;
    let local = matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
    if !(url.scheme() == "https" || (local && url.scheme() == "http"))
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("MCP HTTP 地址仅支持 HTTPS（本机回环可用 HTTP），且不允许内嵌凭据".into());
    }
    Ok(url.to_string())
}

fn sanitize_url_preview(raw: &str) -> String {
    let Ok(mut url) = tauri::Url::parse(raw.trim()) else {
        return "[无效 URL]".to_owned();
    };
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url.set_query(None);
    url.set_fragment(None);
    url.to_string()
}

fn is_sensitive_arg_value(arg: &str) -> bool {
    let lower = arg.to_ascii_lowercase();
    if lower.starts_with("sk-") || lower.starts_with("ghp_") || lower.starts_with("bearer ") {
        return true;
    }
    for key in [
        "key=",
        "token=",
        "secret=",
        "password=",
        "passwd=",
        "auth=",
        "apikey=",
        "api_key=",
    ] {
        if lower.contains(key) {
            return true;
        }
    }
    false
}

fn sanitize_command_preview(command: &str, args: &[String]) -> String {
    let bin_name = Path::new(command.trim())
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(command.trim());
    if args.is_empty() {
        return bin_name.to_owned();
    }
    let mut parts = vec![bin_name.to_owned()];
    let mut prev_flag_sensitive = false;
    for arg in args.iter().take(6) {
        let lower = arg.to_ascii_lowercase();
        if prev_flag_sensitive || is_sensitive_arg_value(arg) {
            parts.push("[已隐藏]".to_owned());
            prev_flag_sensitive = false;
        } else {
            prev_flag_sensitive = lower.starts_with('-')
                && (lower.contains("token")
                    || lower.contains("key")
                    || lower.contains("secret")
                    || lower.contains("password")
                    || lower.contains("auth"));
            let short: String = arg.chars().take(48).collect();
            parts.push(short);
        }
    }
    if args.len() > 6 {
        parts.push(format!("…(+{} 参数)", args.len() - 6));
    }
    parts.join(" ")
}

fn parse_string_map(val: Option<&Value>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Some(obj) = val.and_then(|v| v.as_object()) else {
        return map;
    };
    for (k, v) in obj {
        if let Some(s) = v.as_str() {
            map.insert(k.clone(), s.to_owned());
        } else if v.is_number() || v.is_boolean() {
            map.insert(k.clone(), v.to_string());
        }
    }
    map
}

pub(crate) fn parse_mcp_servers_from_file(
    cfg: &ExtensionsConfig,
) -> Result<Vec<RawMcpServer>, String> {
    let path = expand_tilde(&cfg.mcp_config_path);
    if !fs::metadata(&path).map(|m| m.is_file()).unwrap_or(false) {
        return Ok(Vec::new());
    }
    let meta = fs::metadata(&path).map_err(|e| format!("读取 MCP 配置信息失败: {e}"))?;
    if meta.len() > MAX_MCP_CONFIG_BYTES {
        return Err("MCP 配置文件超过 512KB 上限".into());
    }
    let raw = fs::read_to_string(&path).map_err(|e| format!("读取 MCP 配置文件失败: {e}"))?;
    let val: Value =
        serde_json::from_str(&raw).map_err(|e| format!("MCP 配置 JSON 格式无效: {e}"))?;
    let servers_obj = val
        .get("mcpServers")
        .or_else(|| val.get("servers"))
        .and_then(|v| v.as_object());
    let Some(servers_obj) = servers_obj else {
        return Ok(Vec::new());
    };

    let disabled_set: HashSet<&str> = cfg
        .disabled_mcp_servers
        .iter()
        .map(String::as_str)
        .collect();
    let mut names: Vec<&String> = servers_obj.keys().collect();
    names.sort();

    let mut out = Vec::new();
    for name in names {
        let entry = &servers_obj[name];
        let Some(obj) = entry.as_object() else {
            continue;
        };
        let config_disabled = obj
            .get("disabled")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let enabled = !config_disabled && !disabled_set.contains(name.as_str());

        if let Some(url_raw) = obj
            .get("url")
            .or_else(|| obj.get("serverUrl"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let headers = parse_string_map(obj.get("headers"));
            let config_error = validate_mcp_http_url(url_raw).err();
            out.push(RawMcpServer {
                name: name.clone(),
                transport: RawMcpTransport::Http {
                    url: url_raw.to_owned(),
                    headers,
                },
                enabled,
                config_disabled,
                config_error,
            });
            continue;
        }

        let command = obj
            .get("command")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("")
            .to_owned();
        let args = obj
            .get("args")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| item.as_str().map(str::to_owned))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let env_map = parse_string_map(obj.get("env"));
        let cwd = obj
            .get("cwd")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let config_error = if command.is_empty() {
            Some("缺少 command 或 url 字段".to_owned())
        } else {
            None
        };
        out.push(RawMcpServer {
            name: name.clone(),
            transport: RawMcpTransport::Stdio {
                command,
                args,
                env: env_map,
                cwd,
            },
            enabled,
            config_disabled,
            config_error,
        });
    }
    Ok(out)
}

pub(crate) fn summarize_mcp_server(raw: &RawMcpServer) -> McpServerSummary {
    match &raw.transport {
        RawMcpTransport::Stdio {
            command, args, env, ..
        } => {
            let mut env_keys: Vec<String> = env.keys().cloned().collect();
            env_keys.sort();
            McpServerSummary {
                name: raw.name.clone(),
                transport: "stdio".to_owned(),
                command_preview: Some(sanitize_command_preview(command, args)),
                url_preview: None,
                env_key_names: env_keys,
                header_key_names: Vec::new(),
                enabled: raw.enabled,
                config_disabled: raw.config_disabled,
                config_error: raw.config_error.clone(),
            }
        }
        RawMcpTransport::Http { url, headers } => {
            let mut header_keys: Vec<String> = headers.keys().cloned().collect();
            header_keys.sort();
            McpServerSummary {
                name: raw.name.clone(),
                transport: "http".to_owned(),
                command_preview: None,
                url_preview: Some(sanitize_url_preview(url)),
                env_key_names: Vec::new(),
                header_key_names: header_keys,
                enabled: raw.enabled,
                config_disabled: raw.config_disabled,
                config_error: raw.config_error.clone(),
            }
        }
    }
}

#[tauri::command]
pub fn list_mcp_servers() -> Result<Vec<McpServerSummary>, String> {
    let cfg = load_extensions_config();
    let raw_list = parse_mcp_servers_from_file(&cfg)?;
    Ok(raw_list.iter().map(summarize_mcp_server).collect())
}

#[tauri::command]
pub async fn probe_mcp_server(server_name: String) -> Result<McpProbeResult, String> {
    let cfg = load_extensions_config();
    let raw_list = parse_mcp_servers_from_file(&cfg)?;
    let target = raw_list
        .into_iter()
        .find(|s| s.name == server_name)
        .ok_or_else(|| format!("未在 MCP 配置中找到服务：{server_name}"))?;
    tauri::async_runtime::spawn_blocking(move || mcp_client::probe_server(&target))
        .await
        .map_err(|_| "探测 MCP 服务任务异常".to_string())
}

#[tauri::command]
pub fn open_extension_path(
    app: AppHandle,
    target_kind: String,
    path_override: Option<String>,
) -> Result<String, String> {
    let cfg = load_extensions_config();
    let target: PathBuf = match target_kind.as_str() {
        "extensions_config" => {
            let p = default_extensions_config_path()?;
            if !p.exists() {
                save_extensions_config_to_path(&p, cfg)?;
            }
            p
        }
        "mcp_config" => {
            let p = expand_tilde(&cfg.mcp_config_path);
            let default_p = expand_tilde(&default_mcp_config_path_str());
            if !p.exists() && p == default_p {
                if let Some(parent) = p.parent() {
                    fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {e}"))?;
                }
                fs::write(&p, "{\n  \"mcpServers\": {}\n}\n")
                    .map_err(|e| format!("创建默认 MCP 配置文件失败: {e}"))?;
            }
            if !p.exists() {
                return Err(format!("MCP 配置文件不存在：{}", p.to_string_lossy()));
            }
            p
        }
        "skills_dir" => {
            let req_raw = path_override
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("未指定 Skills 目录")?;
            let allowed = cfg
                .skills_dirs
                .iter()
                .any(|d| d.trim().eq_ignore_ascii_case(req_raw))
                || matches!(
                    req_raw,
                    "~/.mayflower/skills" | "~/.gemini/config/skills" | "~/.agents/skills"
                );
            if !allowed {
                return Err("仅允许打开已配置或标准通用 Skills 目录".into());
            }
            let p = expand_tilde(req_raw);
            let mayflower_skills = expand_tilde("~/.mayflower/skills");
            if !p.exists() && p == mayflower_skills {
                fs::create_dir_all(&p).map_err(|e| format!("创建 Skills 目录失败: {e}"))?;
            }
            if !fs::metadata(&p).map(|m| m.is_dir()).unwrap_or(false) {
                return Err(format!("Skills 目录不存在：{}", p.to_string_lossy()));
            }
            p
        }
        _ => return Err("未知的扩展路径类型".into()),
    };

    let target_str = target.to_string_lossy().into_owned();
    app.opener()
        .open_path(target_str.clone(), None::<&str>)
        .map_err(|e| format!("无法打开路径: {e}"))?;
    Ok(target_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!(
            "mayflower_ext_test_{tag}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parses_yaml_frontmatter_single_and_folded_multiline() {
        let single =
            "---\nname: \"my-skill\"\ndescription: 'Quick check skill'\n---\n\n# Body\nDo step 1.";
        let (n1, d1, b1) = parse_skill_frontmatter(single);
        assert_eq!(n1.as_deref(), Some("my-skill"));
        assert_eq!(d1.as_deref(), Some("Quick check skill"));
        assert!(b1.starts_with("# Body"));

        let folded = "---\nname: agy-style\ndescription: >-\n  First line of description\n  second line here.\n---\nDetails here.";
        let (n2, d2, b2) = parse_skill_frontmatter(folded);
        assert_eq!(n2.as_deref(), Some("agy-style"));
        assert_eq!(
            d2.as_deref(),
            Some("First line of description second line here.")
        );
        assert_eq!(b2.trim(), "Details here.");
    }

    #[test]
    fn discovers_skills_with_project_precedence_and_reads_content() {
        let root = temp_dir("skills");
        let global_skills = root.join("global_skills");
        let proj_dir = root.join("proj");
        let proj_skills = proj_dir.join(".agents/skills");
        fs::create_dir_all(global_skills.join("shared-skill")).unwrap();
        fs::create_dir_all(global_skills.join("global-only")).unwrap();
        fs::create_dir_all(proj_skills.join("shared-skill")).unwrap();

        fs::write(
            global_skills.join("shared-skill/SKILL.md"),
            "---\nname: shared-skill\ndescription: Global version\n---\nGlobal body",
        )
        .unwrap();
        fs::write(
            global_skills.join("global-only/SKILL.md"),
            "---\nname: global-only\ndescription: Only global\n---\nGlobal only body",
        )
        .unwrap();
        fs::write(
            proj_skills.join("shared-skill/SKILL.md"),
            "---\nname: shared-skill\ndescription: Project version\n---\nProject body",
        )
        .unwrap();

        let cfg = ExtensionsConfig {
            skills_dirs: vec![global_skills.to_string_lossy().into_owned()],
            disabled_skills: vec!["global-only".to_owned()],
            ..ExtensionsConfig::default()
        };
        let list = discover_skills_with_paths(&cfg, Some(&proj_dir.to_string_lossy()));
        assert_eq!(list.len(), 2);
        let shared = list.iter().find(|(s, _)| s.name == "shared-skill").unwrap();
        assert_eq!(shared.0.scope, "project");
        assert_eq!(shared.0.description, "Project version");
        assert!(shared.0.enabled);

        let disabled = list.iter().find(|(s, _)| s.name == "global-only").unwrap();
        assert!(!disabled.0.enabled);

        let content =
            read_skill_from_config(&cfg, "shared-skill", Some(&proj_dir.to_string_lossy()))
                .unwrap();
        assert_eq!(content.content, "Project body");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn parses_mcp_config_and_redacts_secrets_from_summary() {
        let root = temp_dir("mcp");
        let mcp_file = root.join("mcp_config.json");
        fs::write(
            &mcp_file,
            r#"{
              "mcpServers": {
                "local-db": {
                  "command": "npx",
                  "args": ["-y", "sqlite-mcp", "--token", "secret_arg_123"],
                  "env": {
                    "DB_API_KEY": "real_secret_value_should_never_leak",
                    "ENV_NAME": "prod"
                  }
                },
                "remote-mcp": {
                  "url": "https://mcp.example.com/mcp?secret=bad_query",
                  "headers": {
                    "Authorization": "Bearer real_bearer_secret_999"
                  }
                },
                "off-srv": {
                  "command": "node",
                  "disabled": true
                }
              }
            }"#,
        )
        .unwrap();

        let cfg = ExtensionsConfig {
            mcp_config_path: mcp_file.to_string_lossy().into_owned(),
            ..ExtensionsConfig::default()
        };
        let raw = parse_mcp_servers_from_file(&cfg).unwrap();
        assert_eq!(raw.len(), 3);
        let summaries: Vec<McpServerSummary> = raw.iter().map(summarize_mcp_server).collect();
        let json_out = serde_json::to_string(&summaries).unwrap();

        assert!(!json_out.contains("real_secret_value_should_never_leak"));
        assert!(!json_out.contains("real_bearer_secret_999"));
        assert!(!json_out.contains("secret_arg_123"));
        assert!(!json_out.contains("bad_query"));
        assert!(json_out.contains("DB_API_KEY"));
        assert!(json_out.contains("Authorization"));

        let off = summaries.iter().find(|s| s.name == "off-srv").unwrap();
        assert!(!off.enabled);
        assert!(off.config_disabled);

        let _ = fs::remove_dir_all(&root);
    }
}
