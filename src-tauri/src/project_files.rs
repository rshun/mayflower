use serde::Serialize;
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};

const MAX_SCAN_DEPTH: usize = 6;
const MAX_SCANNED_ENTRIES: usize = 4000;
const MAX_TEXT_BYTES: u64 = 128 * 1024;
const MAX_IMAGE_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectFileEntry {
    pub rel_path: String,
    pub size: u64,
    pub is_image: bool,
    pub is_text: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectFileContent {
    pub rel_path: String,
    pub name: String,
    pub size: u64,
    pub mime: String,
    pub is_image: bool,
    pub text_content: Option<String>,
    pub data_base64: Option<String>,
}

fn is_ignored_dir(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        ".git"
            | "node_modules"
            | "target"
            | "dist"
            | "build"
            | ".next"
            | ".nuxt"
            | ".vite"
            | ".venv"
            | "venv"
            | "__pycache__"
            | ".idea"
            | ".vscode"
            | ".cargo"
            | "vendor"
            | "out"
            | ".cache"
    )
}

pub(crate) fn is_sensitive_rel_path(rel: &Path) -> bool {
    for comp in rel.components() {
        let s = comp.as_os_str().to_string_lossy().to_ascii_lowercase();
        if s == ".git" {
            return true;
        }
    }
    let Some(file_name) = rel
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
    else {
        return true;
    };
    if matches!(
        file_name.as_str(),
        ".env.example" | ".env.sample" | ".env.template"
    ) {
        return false;
    }
    if file_name == ".env"
        || file_name.starts_with(".env.")
        || file_name.ends_with(".env")
        || matches!(
            file_name.as_str(),
            "id_rsa"
                | "id_ed25519"
                | "id_dsa"
                | "id_ecdsa"
                | ".npmrc"
                | ".pypirc"
                | ".netrc"
                | ".htpasswd"
                | "secrets.json"
                | "secrets.yaml"
                | "secrets.yml"
                | "credentials.json"
        )
    {
        return true;
    }
    if let Some(ext) = rel
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
    {
        if matches!(
            ext.as_str(),
            "pem" | "key" | "p12" | "pfx" | "jks" | "keystore" | "kdbx"
        ) {
            return true;
        }
    }
    false
}

fn image_mime_for_path(path: &Path) -> Option<&'static str> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())?;
    match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        _ => None,
    }
}

fn is_supported_text_path(path: &Path) -> bool {
    let Some(file_name) = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
    else {
        return false;
    };
    if matches!(
        file_name.as_str(),
        "dockerfile" | "makefile" | ".gitignore" | ".editorconfig"
    ) || file_name.starts_with(".env.")
    {
        return true;
    }
    let Some(ext) = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
    else {
        return false;
    };
    matches!(
        ext.as_str(),
        "txt"
            | "md"
            | "markdown"
            | "log"
            | "json"
            | "jsonl"
            | "yaml"
            | "yml"
            | "toml"
            | "ini"
            | "cfg"
            | "conf"
            | "csv"
            | "tsv"
            | "xml"
            | "html"
            | "htm"
            | "css"
            | "scss"
            | "less"
            | "svg"
            | "js"
            | "jsx"
            | "mjs"
            | "cjs"
            | "ts"
            | "tsx"
            | "mts"
            | "cts"
            | "vue"
            | "svelte"
            | "rs"
            | "py"
            | "go"
            | "java"
            | "kt"
            | "swift"
            | "c"
            | "h"
            | "cpp"
            | "hpp"
            | "cc"
            | "cs"
            | "rb"
            | "php"
            | "sh"
            | "bash"
            | "zsh"
            | "ps1"
            | "bat"
            | "cmd"
            | "sql"
            | "graphql"
    )
}

fn normalize_rel_path(rel: &Path) -> String {
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn match_rank(rel_path: &str, query_lower: &str) -> Option<u8> {
    if query_lower.is_empty() {
        return Some(3);
    }
    let rel_lower = rel_path.to_ascii_lowercase();
    let file_lower = rel_lower.rsplit('/').next().unwrap_or(&rel_lower);
    if file_lower == query_lower {
        Some(0)
    } else if file_lower.starts_with(query_lower) {
        Some(1)
    } else if file_lower.contains(query_lower) {
        Some(2)
    } else if rel_lower.contains(query_lower) {
        Some(3)
    } else {
        None
    }
}

#[tauri::command]
pub fn list_project_files(
    work_dir: String,
    query: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<ProjectFileEntry>, String> {
    let trimmed_dir = work_dir.trim();
    if trimmed_dir.is_empty() {
        return Err("项目未绑定工作目录".into());
    }
    let root = PathBuf::from(trimmed_dir)
        .canonicalize()
        .map_err(|e| format!("项目工作目录无效: {e}"))?;
    if !root.is_dir() {
        return Err("项目工作目录不是有效文件夹".into());
    }

    let query_lower = query.unwrap_or_default().trim().to_ascii_lowercase();
    let cap = limit.unwrap_or(40).clamp(1, 200);

    let mut queue: VecDeque<(PathBuf, usize)> = VecDeque::new();
    let mut visited_dirs: HashSet<PathBuf> = HashSet::new();
    queue.push_back((root.clone(), 0));
    visited_dirs.insert(root.clone());

    let mut scanned = 0usize;
    let mut matches: Vec<(u8, ProjectFileEntry)> = Vec::new();

    while let Some((dir, depth)) = queue.pop_front() {
        if scanned >= MAX_SCANNED_ENTRIES {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            if scanned >= MAX_SCANNED_ENTRIES {
                break;
            }
            scanned += 1;

            let file_name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            let Ok(canon) = path.canonicalize() else {
                continue;
            };
            if !canon.starts_with(&root) {
                continue;
            }
            let Ok(meta) = std::fs::metadata(&canon) else {
                continue;
            };

            if meta.is_dir() {
                if depth < MAX_SCAN_DEPTH
                    && !is_ignored_dir(&file_name)
                    && visited_dirs.insert(canon.clone())
                {
                    queue.push_back((canon, depth + 1));
                }
                continue;
            }
            if !meta.is_file() {
                continue;
            }

            let Ok(rel) = canon.strip_prefix(&root) else {
                continue;
            };
            if is_sensitive_rel_path(rel) {
                continue;
            }

            let is_image = image_mime_for_path(rel).is_some();
            let is_text = !is_image && is_supported_text_path(rel);
            if !is_image && !is_text {
                continue;
            }

            let rel_str = normalize_rel_path(rel);
            let Some(rank) = match_rank(&rel_str, &query_lower) else {
                continue;
            };
            matches.push((
                rank,
                ProjectFileEntry {
                    rel_path: rel_str,
                    size: meta.len(),
                    is_image,
                    is_text,
                },
            ));
        }
    }

    matches.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.rel_path.len().cmp(&b.1.rel_path.len()))
            .then_with(|| a.1.rel_path.cmp(&b.1.rel_path))
    });
    Ok(matches.into_iter().take(cap).map(|(_, e)| e).collect())
}

#[tauri::command]
pub fn read_project_file(work_dir: String, rel_path: String) -> Result<ProjectFileContent, String> {
    let trimmed_dir = work_dir.trim();
    if trimmed_dir.is_empty() {
        return Err("项目未绑定工作目录".into());
    }
    let rel_trimmed = rel_path.trim();
    if rel_trimmed.is_empty() {
        return Err("文件路径不能为空".into());
    }
    let rel_input = Path::new(rel_trimmed);
    if rel_input.is_absolute() {
        return Err("仅支持读取项目工作目录内的相对路径".into());
    }

    let root = PathBuf::from(trimmed_dir)
        .canonicalize()
        .map_err(|e| format!("项目工作目录无效: {e}"))?;
    let target = root
        .join(rel_input)
        .canonicalize()
        .map_err(|_| format!("在项目目录中未找到文件：{rel_trimmed}"))?;
    if !target.starts_with(&root) {
        return Err("目标路径超出当前项目工作目录范围".into());
    }
    let meta = std::fs::metadata(&target).map_err(|_| "无法读取文件信息")?;
    if !meta.is_file() {
        return Err("目标不是普通文件".into());
    }

    let rel = target
        .strip_prefix(&root)
        .map_err(|_| "目标路径超出当前项目工作目录范围")?;
    if is_sensitive_rel_path(rel) {
        return Err("出于安全保护，默认禁止读取敏感凭据文件".into());
    }

    let rel_norm = normalize_rel_path(rel);
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| rel_norm.clone());
    let size = meta.len();

    if let Some(mime) = image_mime_for_path(rel) {
        if size > MAX_IMAGE_BYTES {
            return Err(format!("图片 {rel_norm} 超过 4MB 上限"));
        }
        let bytes = std::fs::read(&target).map_err(|e| format!("读取图片失败: {e}"))?;
        return Ok(ProjectFileContent {
            rel_path: rel_norm,
            name,
            size,
            mime: mime.to_owned(),
            is_image: true,
            text_content: None,
            data_base64: Some(encode_base64(&bytes)),
        });
    }

    if !is_supported_text_path(rel) {
        return Err(format!("暂不支持直接读取该二进制文件类型：{rel_norm}"));
    }
    if size > MAX_TEXT_BYTES {
        return Err(format!("文件 {rel_norm} 超过 128KB 读取上限"));
    }
    let bytes = std::fs::read(&target).map_err(|e| format!("读取文件失败: {e}"))?;
    if bytes.contains(&0) {
        return Err(format!(
            "文件 {rel_norm} 包含二进制空字节，暂不支持作为文本读取"
        ));
    }
    let text = match String::from_utf8(bytes) {
        Ok(s) => s,
        Err(e) => String::from_utf8_lossy(&e.into_bytes()).into_owned(),
    };

    Ok(ProjectFileContent {
        rel_path: rel_norm,
        name,
        size,
        mime: "text/plain".to_owned(),
        is_image: false,
        text_content: Some(text),
        data_base64: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_temp_project(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mayflower_proj_files_{tag}_{}_{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn lists_ranks_and_filters_sensitive_files() {
        let root = make_temp_project("list");
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join("node_modules/pkg")).unwrap();
        std::fs::write(root.join("README.md"), b"# Hello").unwrap();
        std::fs::write(root.join("src/secrets.rs"), b"pub fn ok() {}").unwrap();
        std::fs::write(root.join("src/readme_notes.md"), b"notes").unwrap();
        std::fs::write(root.join(".env"), b"SECRET=123").unwrap();
        std::fs::write(root.join(".env.example"), b"SECRET=placeholder").unwrap();
        std::fs::write(root.join("private.key"), b"key").unwrap();
        std::fs::write(root.join("node_modules/pkg/index.js"), b"x").unwrap();

        let all = list_project_files(root.to_string_lossy().into_owned(), None, Some(50)).unwrap();
        let paths: Vec<&str> = all.iter().map(|e| e.rel_path.as_str()).collect();
        assert!(paths.contains(&"README.md"));
        assert!(paths.contains(&"src/secrets.rs"));
        assert!(paths.contains(&".env.example"));
        assert!(!paths.contains(&".env"));
        assert!(!paths.contains(&"private.key"));
        assert!(!paths.iter().any(|p| p.contains("node_modules")));

        let ranked = list_project_files(
            root.to_string_lossy().into_owned(),
            Some("readme".into()),
            Some(10),
        )
        .unwrap();
        assert_eq!(ranked[0].rel_path, "README.md");
        assert_eq!(ranked[1].rel_path, "src/readme_notes.md");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn reads_text_and_image_and_blocks_traversal_and_secrets() {
        let root = make_temp_project("read");
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(
            root.join("docs/spec.md"),
            "中文规范内容\n```rs\nfn a() {}\n```",
        )
        .unwrap();
        std::fs::write(root.join("shot.png"), b"OK").unwrap();
        std::fs::write(root.join(".env"), b"TOKEN=secret").unwrap();
        std::fs::write(root.join("nullbyte.txt"), b"abc\0def").unwrap();
        std::fs::write(
            root.join("huge.txt"),
            vec![b'a'; (MAX_TEXT_BYTES as usize) + 10],
        )
        .unwrap();

        let md =
            read_project_file(root.to_string_lossy().into_owned(), "docs/spec.md".into()).unwrap();
        assert!(!md.is_image);
        assert!(md.text_content.unwrap().contains("中文规范内容"));

        let img =
            read_project_file(root.to_string_lossy().into_owned(), "shot.png".into()).unwrap();
        assert!(img.is_image);
        assert_eq!(img.mime, "image/png");
        assert_eq!(img.data_base64.as_deref(), Some("T0s="));

        assert!(read_project_file(root.to_string_lossy().into_owned(), ".env".into()).is_err());
        assert!(
            read_project_file(root.to_string_lossy().into_owned(), "../outside.txt".into())
                .is_err()
        );
        assert!(
            read_project_file(root.to_string_lossy().into_owned(), "nullbyte.txt".into()).is_err()
        );
        assert!(read_project_file(root.to_string_lossy().into_owned(), "huge.txt".into()).is_err());

        let _ = std::fs::remove_dir_all(&root);
    }
}
