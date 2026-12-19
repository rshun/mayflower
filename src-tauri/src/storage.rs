use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredMessage {
    pub id: String,
    pub chat_id: String,
    pub bot_id: String,
    pub seq_id: i64,
    pub sender_type: String,
    pub sender_name: String,
    pub text: String,
    pub payload_json: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub id: String,
    pub chat_id: String,
    pub sender_name: String,
    pub text: String,
    pub created_at: String,
}

pub struct LocalStore {
    conn: Mutex<Connection>,
}

impl LocalStore {
    pub fn open(db_path: &Path) -> Result<Self, String> {
        if let Some(parent) = db_path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(|e| format!("create data dir: {e}"))?;
        }
        let conn = Connection::open(db_path).map_err(|e| format!("open sqlite: {e}"))?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA busy_timeout = 5000;
            PRAGMA synchronous = NORMAL;

            CREATE TABLE IF NOT EXISTS kv_state (
                key TEXT PRIMARY KEY,
                value_json TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS messages (
                id TEXT PRIMARY KEY,
                chat_id TEXT NOT NULL,
                bot_id TEXT NOT NULL DEFAULT '',
                seq_id INTEGER NOT NULL DEFAULT 0,
                sender_type TEXT NOT NULL,
                sender_name TEXT NOT NULL,
                text TEXT NOT NULL,
                payload_json TEXT NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE UNIQUE INDEX IF NOT EXISTS idx_messages_bot_seq
                ON messages (bot_id, seq_id)
                WHERE bot_id <> '' AND seq_id > 0;

            CREATE INDEX IF NOT EXISTS idx_messages_chat_time
                ON messages (chat_id, created_at ASC);

            CREATE TABLE IF NOT EXISTS bot_cursors (
                bot_id TEXT PRIMARY KEY,
                last_seq_id INTEGER NOT NULL DEFAULT 0,
                updated_at TEXT NOT NULL
            );
            ",
        )
        .map_err(|e| format!("migrate sqlite: {e}"))?;

        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn get_kv(&self, key: &str) -> Result<Option<String>, String> {
        let conn = self.conn.lock().map_err(|_| "store mutex poisoned".to_string())?;
        conn.query_row(
            "SELECT value_json FROM kv_state WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("get_kv: {e}"))
    }

    pub fn set_kv(&self, key: &str, value_json: &str) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "store mutex poisoned".to_string())?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO kv_state (key, value_json, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
            params![key, value_json, now],
        )
        .map_err(|e| format!("set_kv: {e}"))?;
        Ok(())
    }

    pub fn upsert_message(&self, msg: &StoredMessage) -> Result<bool, String> {
        let conn = self.conn.lock().map_err(|_| "store mutex poisoned".to_string())?;
        if !msg.bot_id.is_empty() && msg.seq_id > 0 {
            let exists: Option<String> = conn
                .query_row(
                    "SELECT id FROM messages WHERE bot_id = ?1 AND seq_id = ?2",
                    params![msg.bot_id, msg.seq_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| format!("check dedup: {e}"))?;
            if exists.is_some() {
                return Ok(false);
            }
        }
        let changed = conn
            .execute(
                "INSERT INTO messages (id, chat_id, bot_id, seq_id, sender_type, sender_name, text, payload_json, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(id) DO UPDATE SET
                   text = excluded.text,
                   payload_json = excluded.payload_json",
                params![
                    msg.id,
                    msg.chat_id,
                    msg.bot_id,
                    msg.seq_id,
                    msg.sender_type,
                    msg.sender_name,
                    msg.text,
                    msg.payload_json,
                    msg.created_at
                ],
            )
            .map_err(|e| format!("upsert_message: {e}"))?;
        Ok(changed > 0)
    }

    pub fn list_messages(&self, chat_id: &str, limit: i64) -> Result<Vec<StoredMessage>, String> {
        let conn = self.conn.lock().map_err(|_| "store mutex poisoned".to_string())?;
        let lim = if limit <= 0 || limit > 2000 { 500 } else { limit };
        let mut stmt = conn
            .prepare(
                "SELECT id, chat_id, bot_id, seq_id, sender_type, sender_name, text, payload_json, created_at
                 FROM messages
                 WHERE chat_id = ?1
                 ORDER BY created_at ASC, rowid ASC
                 LIMIT ?2",
            )
            .map_err(|e| format!("prepare list_messages: {e}"))?;
        let rows = stmt
            .query_map(params![chat_id, lim], |row| {
                Ok(StoredMessage {
                    id: row.get(0)?,
                    chat_id: row.get(1)?,
                    bot_id: row.get(2)?,
                    seq_id: row.get(3)?,
                    sender_type: row.get(4)?,
                    sender_name: row.get(5)?,
                    text: row.get(6)?,
                    payload_json: row.get(7)?,
                    created_at: row.get(8)?,
                })
            })
            .map_err(|e| format!("query list_messages: {e}"))?;

        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(|e| format!("scan message: {e}"))?);
        }
        Ok(out)
    }

    pub fn search_messages(
        &self,
        query: &str,
        chat_id: Option<&str>,
        limit: i64,
    ) -> Result<Vec<SearchHit>, String> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let pattern = format!("%{}%", q);
        let lim = if limit <= 0 || limit > 200 { 50 } else { limit };
        let conn = self.conn.lock().map_err(|_| "store mutex poisoned".to_string())?;

        let mut out = Vec::new();
        if let Some(cid) = chat_id.filter(|s| !s.trim().is_empty()) {
            let mut stmt = conn
                .prepare(
                    "SELECT id, chat_id, sender_name, text, created_at
                     FROM messages
                     WHERE chat_id = ?1 AND text LIKE ?2
                     ORDER BY created_at DESC, rowid DESC
                     LIMIT ?3",
                )
                .map_err(|e| format!("prepare search: {e}"))?;
            let rows = stmt
                .query_map(params![cid, pattern, lim], |row| {
                    Ok(SearchHit {
                        id: row.get(0)?,
                        chat_id: row.get(1)?,
                        sender_name: row.get(2)?,
                        text: row.get(3)?,
                        created_at: row.get(4)?,
                    })
                })
                .map_err(|e| format!("query search: {e}"))?;
            for item in rows {
                out.push(item.map_err(|e| format!("scan hit: {e}"))?);
            }
        } else {
            let mut stmt = conn
                .prepare(
                    "SELECT id, chat_id, sender_name, text, created_at
                     FROM messages
                     WHERE text LIKE ?1
                     ORDER BY created_at DESC, rowid DESC
                     LIMIT ?2",
                )
                .map_err(|e| format!("prepare global search: {e}"))?;
            let rows = stmt
                .query_map(params![pattern, lim], |row| {
                    Ok(SearchHit {
                        id: row.get(0)?,
                        chat_id: row.get(1)?,
                        sender_name: row.get(2)?,
                        text: row.get(3)?,
                        created_at: row.get(4)?,
                    })
                })
                .map_err(|e| format!("query global search: {e}"))?;
            for item in rows {
                out.push(item.map_err(|e| format!("scan hit: {e}"))?);
            }
        }
        Ok(out)
    }

    pub fn get_cursor(&self, bot_id: &str) -> Result<i64, String> {
        let conn = self.conn.lock().map_err(|_| "store mutex poisoned".to_string())?;
        let seq: Option<i64> = conn
            .query_row(
                "SELECT last_seq_id FROM bot_cursors WHERE bot_id = ?1",
                params![bot_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("get_cursor: {e}"))?;
        Ok(seq.unwrap_or(0))
    }

    pub fn set_cursor(&self, bot_id: &str, last_seq_id: i64) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "store mutex poisoned".to_string())?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO bot_cursors (bot_id, last_seq_id, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(bot_id) DO UPDATE SET
               last_seq_id = MAX(bot_cursors.last_seq_id, excluded.last_seq_id),
               updated_at = excluded.updated_at",
            params![bot_id, last_seq_id, now],
        )
        .map_err(|e| format!("set_cursor: {e}"))?;
        Ok(())
    }

    pub fn delete_messages_by_chat(&self, chat_id: &str) -> Result<usize, String> {
        let cid = chat_id.trim();
        if cid.is_empty() {
            return Ok(0);
        }
        let conn = self.conn.lock().map_err(|_| "store mutex poisoned".to_string())?;
        let deleted = conn
            .execute("DELETE FROM messages WHERE chat_id = ?1", params![cid])
            .map_err(|e| format!("delete_messages_by_chat: {e}"))?;
        Ok(deleted)
    }

    pub fn delete_messages_by_ids(
        &self,
        chat_id: &str,
        message_ids: &[String],
    ) -> Result<usize, String> {
        let cid = chat_id.trim();
        if cid.is_empty() || message_ids.is_empty() {
            return Ok(0);
        }
        let mut conn = self.conn.lock().map_err(|_| "store mutex poisoned".to_string())?;
        let tx = conn
            .transaction()
            .map_err(|e| format!("begin delete_messages_by_ids tx: {e}"))?;
        let mut total = 0usize;
        {
            let mut stmt = tx
                .prepare("DELETE FROM messages WHERE chat_id = ?1 AND id = ?2")
                .map_err(|e| format!("prepare delete_messages_by_ids: {e}"))?;
            for raw_id in message_ids {
                let mid = raw_id.trim();
                if mid.is_empty() {
                    continue;
                }
                let changed = stmt
                    .execute(params![cid, mid])
                    .map_err(|e| format!("exec delete_messages_by_ids: {e}"))?;
                total += changed;
            }
        }
        tx.commit()
            .map_err(|e| format!("commit delete_messages_by_ids tx: {e}"))?;
        Ok(total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_and_roundtrip_operations_succeed() {
        let store = LocalStore::open(Path::new(":memory:")).expect("open in-memory LocalStore");

        assert_eq!(store.get_kv("workbench_v1").unwrap(), None);
        store.set_kv("workbench_v1", r#"{"ok":true}"#).unwrap();
        assert_eq!(
            store.get_kv("workbench_v1").unwrap().as_deref(),
            Some(r#"{"ok":true}"#)
        );

        let msg1 = StoredMessage {
            id: "m1".to_string(),
            chat_id: "dm:bot_codex".to_string(),
            bot_id: "bot_codex".to_string(),
            seq_id: 1,
            sender_type: "bot".to_string(),
            sender_name: "Codex".to_string(),
            text: "hello moonstone".to_string(),
            payload_json: r#"{"id":"m1"}"#.to_string(),
            created_at: "2026-12-12T00:00:00Z".to_string(),
        };
        let msg2 = StoredMessage {
            id: "m2".to_string(),
            chat_id: "dm:bot_codex".to_string(),
            bot_id: "bot_codex".to_string(),
            seq_id: 2,
            sender_type: "bot".to_string(),
            sender_name: "Codex".to_string(),
            text: "second message".to_string(),
            payload_json: r#"{"id":"m2"}"#.to_string(),
            created_at: "2026-12-12T00:00:00Z".to_string(),
        };

        assert!(store.upsert_message(&msg1).unwrap());
        assert!(!store.upsert_message(&msg1).unwrap(), "duplicate (bot_id, seq_id) should be skipped");
        assert!(store.upsert_message(&msg2).unwrap());

        let listed = store.list_messages("dm:bot_codex", 50).unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].id, "m1");
        assert_eq!(listed[1].id, "m2");

        let hits = store.search_messages("moonstone", Some("dm:bot_codex"), 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "m1");

        assert_eq!(store.get_cursor("bot_codex").unwrap(), 0);
        store.set_cursor("bot_codex", 5).unwrap();
        store.set_cursor("bot_codex", 3).unwrap();
        assert_eq!(store.get_cursor("bot_codex").unwrap(), 5);

        assert_eq!(store.delete_messages_by_chat("dm:bot_codex").unwrap(), 2);
        assert!(store.list_messages("dm:bot_codex", 50).unwrap().is_empty());
    }

    #[test]
    fn delete_messages_by_ids_removes_only_selected_rows_in_target_chat() {
        let store = LocalStore::open(Path::new(":memory:")).expect("open in-memory LocalStore");

        for (id, chat, seq) in [
            ("m1", "dm:bot_grok", 1),
            ("m2", "dm:bot_grok", 2),
            ("m3", "dm:bot_grok", 3),
            ("other1", "dm:bot_codex", 1),
        ] {
            store
                .upsert_message(&StoredMessage {
                    id: id.to_string(),
                    chat_id: chat.to_string(),
                    bot_id: "bot_test".to_string(),
                    seq_id: if chat == "dm:bot_grok" { seq } else { 100 + seq },
                    sender_type: "bot".to_string(),
                    sender_name: "Bot".to_string(),
                    text: format!("msg {id}"),
                    payload_json: format!(r#"{{"id":"{id}"}}"#),
                    created_at: format!("2026-12-12T00:00:0{seq}Z"),
                })
                .unwrap();
        }

        let deleted = store
            .delete_messages_by_ids(
                "dm:bot_grok",
                &[
                    "m1".to_string(),
                    "m3".to_string(),
                    "other1".to_string(),
                    "nonexistent".to_string(),
                ],
            )
            .unwrap();
        assert_eq!(deleted, 2);

        let remaining_grok = store.list_messages("dm:bot_grok", 50).unwrap();
        assert_eq!(remaining_grok.len(), 1);
        assert_eq!(remaining_grok[0].id, "m2");

        let remaining_codex = store.list_messages("dm:bot_codex", 50).unwrap();
        assert_eq!(remaining_codex.len(), 1);
        assert_eq!(remaining_codex[0].id, "other1");
    }

    #[test]
    fn open_recovers_partially_migrated_v010_database() {
        let unique = format!(
            "moonstone_migration_test_{}_{}.db",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or(0)
        );
        let db_path = std::env::temp_dir().join("moonstone_tests").join(unique);
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }

        // Simulate v0.1.0 database state where migration aborted right before idx_messages_chat_time
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "
                PRAGMA journal_mode = WAL;
                CREATE TABLE IF NOT EXISTS kv_state (
                    key TEXT PRIMARY KEY,
                    value_json TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS messages (
                    id TEXT PRIMARY KEY,
                    chat_id TEXT NOT NULL,
                    bot_id TEXT NOT NULL DEFAULT '',
                    seq_id INTEGER NOT NULL DEFAULT 0,
                    sender_type TEXT NOT NULL,
                    sender_name TEXT NOT NULL,
                    text TEXT NOT NULL,
                    payload_json TEXT NOT NULL,
                    created_at TEXT NOT NULL
                );
                CREATE UNIQUE INDEX IF NOT EXISTS idx_messages_bot_seq
                    ON messages (bot_id, seq_id)
                    WHERE bot_id <> '' AND seq_id > 0;
                ",
            )
            .unwrap();
        }

        let store = LocalStore::open(&db_path).expect("recover partially migrated database");
        store.set_cursor("bot_antigravity", 12).unwrap();
        assert_eq!(store.get_cursor("bot_antigravity").unwrap(), 12);
    }
}
