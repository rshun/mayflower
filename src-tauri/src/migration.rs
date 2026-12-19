use chrono::Utc;
use rusqlite::Connection;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

const LEGACY_DATA_DIR_NAME: &str = "dev.mayflower.workbench";
const LEGACY_DB_NAME: &str = "mayflower.db";
const NEW_DB_NAME: &str = "moonstone.db";
const MIGRATION_MARKER_NAME: &str = ".migrated_from_mayflower";
const LEGACY_EXT_DIR_NAME: &str = ".mayflower";
const NEW_EXT_DIR_NAME: &str = ".moonstone";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MigrationReport {
    pub migrated_db: bool,
    pub migrated_ledger: bool,
    pub migrated_secrets: usize,
    pub migrated_extensions: bool,
    pub skipped_already_migrated: bool,
    pub warnings: Vec<String>,
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<usize, String> {
    fs::create_dir_all(dst).map_err(|e| format!("create dir {}: {e}", dst.display()))?;
    let mut copied = 0usize;
    let entries = fs::read_dir(src).map_err(|e| format!("read dir {}: {e}", src.display()))?;
    for entry in entries.flatten() {
        let src_path = entry.path();
        let file_name = entry.file_name();
        let dst_path = dst.join(file_name);
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            copied += copy_dir_recursive(&src_path, &dst_path)?;
        } else if file_type.is_file() && !dst_path.exists() {
            fs::copy(&src_path, &dst_path)
                .map_err(|e| format!("copy {} -> {}: {e}", src_path.display(), dst_path.display()))?;
            copied += 1;
        }
    }
    Ok(copied)
}

fn rewrite_legacy_extensions_json(raw: &str) -> Option<String> {
    let mut val: Value = serde_json::from_str(raw).ok()?;
    let obj = val.as_object_mut()?;
    let mut changed = false;

    if let Some(dirs) = obj.get_mut("skillsDirs").and_then(Value::as_array_mut) {
        for item in dirs.iter_mut() {
            if let Some(s) = item.as_str() {
                let normalized = s.trim();
                if normalized.eq_ignore_ascii_case("~/.mayflower/skills") {
                    *item = Value::String("~/.moonstone/skills".to_owned());
                    changed = true;
                }
            }
        }
    }

    if let Some(mcp_path) = obj.get_mut("mcpConfigPath") {
        if mcp_path
            .as_str()
            .map(|s| s.trim().eq_ignore_ascii_case("~/.mayflower/mcp_config.json"))
            .unwrap_or(false)
        {
            *mcp_path = Value::String("~/.moonstone/mcp_config.json".to_owned());
            changed = true;
        }
    }

    if let Some(sources) = obj.get_mut("mcpSources").and_then(Value::as_array_mut) {
        for src in sources.iter_mut() {
            let Some(src_obj) = src.as_object_mut() else {
                continue;
            };
            let is_legacy_builtin = src_obj
                .get("id")
                .and_then(Value::as_str)
                .map(|s| s.eq_ignore_ascii_case("mayflower"))
                .unwrap_or(false);
            if is_legacy_builtin {
                src_obj.insert("id".to_owned(), Value::String("moonstone".to_owned()));
                if src_obj
                    .get("label")
                    .and_then(Value::as_str)
                    .map(|s| s.trim() == "Mayflower 默认" || s.trim().eq_ignore_ascii_case("Mayflower Default"))
                    .unwrap_or(true)
                {
                    src_obj.insert("label".to_owned(), Value::String("Moonstone 默认".to_owned()));
                }
                changed = true;
            }
            if src_obj
                .get("path")
                .and_then(Value::as_str)
                .map(|s| s.trim().eq_ignore_ascii_case("~/.mayflower/mcp_config.json"))
                .unwrap_or(false)
            {
                src_obj.insert(
                    "path".to_owned(),
                    Value::String("~/.moonstone/mcp_config.json".to_owned()),
                );
                changed = true;
            }
        }
    }

    if !changed {
        return None;
    }
    serde_json::to_string_pretty(&val).ok()
}

fn migrate_sqlite_db(legacy_db: &Path, new_data_dir: &Path, new_db: &Path) -> Result<(), String> {
    fs::create_dir_all(new_data_dir)
        .map_err(|e| format!("create new data dir {}: {e}", new_data_dir.display()))?;
    let tmp_db = new_data_dir.join(format!(".{NEW_DB_NAME}.migrating"));
    if tmp_db.exists() {
        let _ = fs::remove_file(&tmp_db);
    }
    let tmp_str = tmp_db.to_string_lossy().to_string();

    {
        let conn = Connection::open(legacy_db)
            .map_err(|e| format!("open legacy db {}: {e}", legacy_db.display()))?;
        conn.busy_timeout(std::time::Duration::from_secs(5))
            .map_err(|e| format!("set legacy db busy_timeout: {e}"))?;
        conn.execute("VACUUM INTO ?1", [&tmp_str])
            .map_err(|e| format!("VACUUM INTO {}: {e}", tmp_db.display()))?;
    }

    if let Err(err) = fs::rename(&tmp_db, new_db) {
        let _ = fs::remove_file(&tmp_db);
        return Err(format!("rename migrated db to {}: {err}", new_db.display()));
    }
    Ok(())
}

fn migrate_extensions_dir(legacy_ext: &Path, new_ext: &Path) -> Result<bool, String> {
    if !legacy_ext.is_dir() || new_ext.exists() {
        return Ok(false);
    }
    fs::create_dir_all(new_ext)
        .map_err(|e| format!("create extensions dir {}: {e}", new_ext.display()))?;

    let legacy_cfg = legacy_ext.join("extensions.json");
    if legacy_cfg.is_file() {
        let raw = fs::read_to_string(&legacy_cfg)
            .map_err(|e| format!("read legacy extensions.json: {e}"))?;
        let out = rewrite_legacy_extensions_json(&raw).unwrap_or(raw);
        fs::write(new_ext.join("extensions.json"), out.as_bytes())
            .map_err(|e| format!("write migrated extensions.json: {e}"))?;
    }

    let legacy_mcp = legacy_ext.join("mcp_config.json");
    if legacy_mcp.is_file() {
        fs::copy(&legacy_mcp, new_ext.join("mcp_config.json"))
            .map_err(|e| format!("copy legacy mcp_config.json: {e}"))?;
    }

    let legacy_skills = legacy_ext.join("skills");
    if legacy_skills.is_dir() {
        let _ = copy_dir_recursive(&legacy_skills, &new_ext.join("skills"))?;
    }

    Ok(true)
}

/// Performs a one-time, idempotent, copy-only migration from legacy Mayflower
/// (`dev.mayflower.workbench` and `~/.mayflower`) into Moonstone.
///
/// Legacy files and directories are NEVER modified or deleted so rolling back
/// to Mayflower remains 100% safe.
pub fn migrate_from_legacy_mayflower_if_needed(
    new_data_dir: &Path,
    home_dir: Option<&Path>,
) -> MigrationReport {
    let mut report = MigrationReport::default();
    let marker_path = new_data_dir.join(MIGRATION_MARKER_NAME);
    if marker_path.is_file() {
        report.skipped_already_migrated = true;
        return report;
    }

    let legacy_data_dir: Option<PathBuf> = new_data_dir
        .parent()
        .map(|parent| parent.join(LEGACY_DATA_DIR_NAME))
        .filter(|dir| dir.is_dir() && dir != new_data_dir);
    let legacy_ext_dir = home_dir
        .map(|home| home.join(LEGACY_EXT_DIR_NAME))
        .filter(|dir| dir.is_dir());

    if legacy_data_dir.is_none() && legacy_ext_dir.is_none() {
        return report;
    }

    if let Some(ref old_dir) = legacy_data_dir {
        let legacy_db = old_dir.join(LEGACY_DB_NAME);
        let new_db = new_data_dir.join(NEW_DB_NAME);
        if legacy_db.is_file() && !new_db.exists() {
            match migrate_sqlite_db(&legacy_db, new_data_dir, &new_db) {
                Ok(()) => report.migrated_db = true,
                Err(err) => {
                    eprintln!("moonstone migration db warning: {err}");
                    report.warnings.push(err);
                }
            }
        }

        let legacy_ledger = old_dir.join(crate::usage_ledger::LEDGER_FILE_NAME);
        let new_ledger = new_data_dir.join(crate::usage_ledger::LEDGER_FILE_NAME);
        if legacy_ledger.is_file() && !new_ledger.exists() {
            if let Err(err) = fs::create_dir_all(new_data_dir)
                .map_err(|e| format!("create data dir for ledger: {e}"))
                .and_then(|_| {
                    fs::copy(&legacy_ledger, &new_ledger)
                        .map(|_| ())
                        .map_err(|e| format!("copy usage_ledger.jsonl: {e}"))
                })
            {
                eprintln!("moonstone migration ledger warning: {err}");
                report.warnings.push(err);
            } else {
                report.migrated_ledger = true;
            }
        }

        match crate::secrets::migrate_legacy_dpapi_secrets(old_dir, new_data_dir) {
            Ok(count) => report.migrated_secrets = count,
            Err(err) => {
                eprintln!("moonstone migration secrets warning: {err}");
                report.warnings.push(err);
            }
        }
    }

    if let (Some(home), Some(ref old_ext)) = (home_dir, &legacy_ext_dir) {
        let new_ext = home.join(NEW_EXT_DIR_NAME);
        match migrate_extensions_dir(old_ext, &new_ext) {
            Ok(migrated) => report.migrated_extensions = migrated,
            Err(err) => {
                eprintln!("moonstone migration extensions warning: {err}");
                report.warnings.push(err);
            }
        }
    }

    // Write marker only after attempt so no secrets are stored and reruns are idempotent.
    if report.warnings.is_empty() {
        if let Ok(()) = fs::create_dir_all(new_data_dir) {
            let marker = json!({
                "migratedAt": Utc::now().to_rfc3339(),
                "source": LEGACY_DATA_DIR_NAME,
                "migratedDb": report.migrated_db,
                "migratedLedger": report.migrated_ledger,
                "migratedSecrets": report.migrated_secrets,
                "migratedExtensions": report.migrated_extensions,
            });
            if let Ok(serialized) = serde_json::to_string_pretty(&marker) {
                let _ = fs::write(&marker_path, serialized.as_bytes());
            }
        }
    }

    report
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "moonstone_migration_test_{tag}_{}_{}",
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
    fn migrates_wal_sqlite_ledger_and_extensions_without_deleting_legacy() {
        let root = temp_root("full");
        let appdata_parent = root.join("appdata");
        let legacy_data = appdata_parent.join(LEGACY_DATA_DIR_NAME);
        let new_data = appdata_parent.join("dev.moonstone.workbench");
        let home = root.join("home");
        let legacy_ext = home.join(LEGACY_EXT_DIR_NAME);
        fs::create_dir_all(&legacy_data).unwrap();
        fs::create_dir_all(legacy_ext.join("skills").join("my-skill")).unwrap();

        // Populate a legacy WAL SQLite DB with uncommitted WAL data.
        let legacy_db = legacy_data.join(LEGACY_DB_NAME);
        {
            let conn = Connection::open(&legacy_db).unwrap();
            conn.execute_batch(
                "PRAGMA journal_mode=WAL;
                 CREATE TABLE kv_state (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 INSERT INTO kv_state (key, value) VALUES ('workbench', '{\"bots\":[\"codex\"]}');",
            )
            .unwrap();
            // Intentionally keep conn dropped without manual cleanup of rows.
        }

        // Populate legacy usage ledger.
        fs::write(
            legacy_data.join(crate::usage_ledger::LEDGER_FILE_NAME),
            "{\"event_id\":\"evt_1\"}\n",
        )
        .unwrap();

        // Populate legacy extensions directory.
        fs::write(
            legacy_ext.join("extensions.json"),
            r#"{
              "skillsDirs": ["~/.gemini/config/skills", "~/.mayflower/skills", "D:/custom/skills"],
              "mcpConfigPath": "~/.mayflower/mcp_config.json",
              "mcpSources": [
                {"id": "mayflower", "label": "Mayflower 默认", "path": "~/.mayflower/mcp_config.json", "format": "json", "enabled": true},
                {"id": "custom", "label": "My MCP", "path": "D:/custom/mcp.json", "format": "json", "enabled": true}
              ]
            }"#,
        )
        .unwrap();
        fs::write(
            legacy_ext.join("mcp_config.json"),
            r#"{"mcpServers":{}}"#,
        )
        .unwrap();
        fs::write(
            legacy_ext.join("skills").join("my-skill").join("SKILL.md"),
            "# My Skill\n",
        )
        .unwrap();
        // Ephemeral cli dir should NOT be copied.
        fs::create_dir_all(legacy_ext.join("cli").join("codex")).unwrap();
        fs::write(legacy_ext.join("cli").join("codex").join("temp.txt"), "x").unwrap();

        let report = migrate_from_legacy_mayflower_if_needed(&new_data, Some(&home));
        assert!(report.warnings.is_empty(), "unexpected warnings: {:?}", report.warnings);
        assert!(report.migrated_db);
        assert!(report.migrated_ledger);
        assert!(report.migrated_extensions);
        assert!(!report.skipped_already_migrated);

        // Verify migrated SQLite DB content.
        let new_db = new_data.join(NEW_DB_NAME);
        assert!(new_db.is_file());
        {
            let conn = Connection::open(&new_db).unwrap();
            let val: String = conn
                .query_row("SELECT value FROM kv_state WHERE key = 'workbench'", [], |r| r.get(0))
                .unwrap();
            assert_eq!(val, r#"{"bots":["codex"]}"#);
        }

        // Verify ledger copied.
        let ledger_text =
            fs::read_to_string(new_data.join(crate::usage_ledger::LEDGER_FILE_NAME)).unwrap();
        assert_eq!(ledger_text, "{\"event_id\":\"evt_1\"}\n");

        // Verify extensions copied and default paths rewritten.
        let new_ext = home.join(NEW_EXT_DIR_NAME);
        let cfg_text = fs::read_to_string(new_ext.join("extensions.json")).unwrap();
        let cfg_val: Value = serde_json::from_str(&cfg_text).unwrap();
        assert_eq!(cfg_val["skillsDirs"][1], "~/.moonstone/skills");
        assert_eq!(cfg_val["skillsDirs"][2], "D:/custom/skills");
        assert_eq!(cfg_val["mcpConfigPath"], "~/.moonstone/mcp_config.json");
        assert_eq!(cfg_val["mcpSources"][0]["id"], "moonstone");
        assert_eq!(cfg_val["mcpSources"][0]["label"], "Moonstone 默认");
        assert_eq!(cfg_val["mcpSources"][0]["path"], "~/.moonstone/mcp_config.json");
        assert_eq!(cfg_val["mcpSources"][1]["id"], "custom");
        assert!(new_ext.join("mcp_config.json").is_file());
        assert!(new_ext.join("skills").join("my-skill").join("SKILL.md").is_file());
        assert!(!new_ext.join("cli").exists());

        // Verify legacy files are untouched.
        assert!(legacy_db.is_file());
        assert!(legacy_ext.join("extensions.json").is_file());

        // Verify idempotency: modify new DB and re-run migration.
        {
            let conn = Connection::open(&new_db).unwrap();
            conn.execute(
                "UPDATE kv_state SET value = '{\"bots\":[\"updated\"]}' WHERE key = 'workbench'",
                [],
            )
            .unwrap();
        }
        let report2 = migrate_from_legacy_mayflower_if_needed(&new_data, Some(&home));
        assert!(report2.skipped_already_migrated);
        {
            let conn = Connection::open(&new_db).unwrap();
            let val: String = conn
                .query_row("SELECT value FROM kv_state WHERE key = 'workbench'", [], |r| r.get(0))
                .unwrap();
            assert_eq!(val, r#"{"bots":["updated"]}"#);
        }

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn never_overwrites_existing_moonstone_db() {
        let root = temp_root("no_overwrite");
        let appdata_parent = root.join("appdata");
        let legacy_data = appdata_parent.join(LEGACY_DATA_DIR_NAME);
        let new_data = appdata_parent.join("dev.moonstone.workbench");
        fs::create_dir_all(&legacy_data).unwrap();
        fs::create_dir_all(&new_data).unwrap();

        {
            let conn = Connection::open(legacy_data.join(LEGACY_DB_NAME)).unwrap();
            conn.execute_batch(
                "CREATE TABLE t (v TEXT); INSERT INTO t VALUES ('old');",
            )
            .unwrap();
        }
        {
            let conn = Connection::open(new_data.join(NEW_DB_NAME)).unwrap();
            conn.execute_batch(
                "CREATE TABLE t (v TEXT); INSERT INTO t VALUES ('new');",
            )
            .unwrap();
        }

        let report = migrate_from_legacy_mayflower_if_needed(&new_data, None);
        assert!(!report.migrated_db);
        let conn = Connection::open(new_data.join(NEW_DB_NAME)).unwrap();
        let val: String = conn.query_row("SELECT v FROM t", [], |r| r.get(0)).unwrap();
        assert_eq!(val, "new");

        let _ = fs::remove_dir_all(&root);
    }
}
