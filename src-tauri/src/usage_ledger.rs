use crate::AppState;
use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::{LazyLock, Mutex};
use tauri::State;

pub const LEDGER_SCHEMA_VERSION: u32 = 1;
pub const LEDGER_FILE_NAME: &str = "usage_ledger.jsonl";

static LEDGER_WRITE_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct NormalizedUsage {
    pub input_tokens: Option<u64>,
    pub cached_input_tokens: Option<u64>,
    pub cache_write_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub reasoning_tokens: Option<u64>,
    pub total_tokens_provider: Option<u64>,
}

impl NormalizedUsage {
    pub fn is_empty(&self) -> bool {
        self.input_tokens.is_none()
            && self.cached_input_tokens.is_none()
            && self.cache_write_tokens.is_none()
            && self.output_tokens.is_none()
            && self.reasoning_tokens.is_none()
            && self.total_tokens_provider.is_none()
    }
}

fn sum_opt(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.saturating_add(y)),
        (Some(x), None) | (None, Some(x)) => Some(x),
        (None, None) => None,
    }
}

pub fn merge_normalized_usage(
    acc: Option<NormalizedUsage>,
    next: Option<NormalizedUsage>,
) -> Option<NormalizedUsage> {
    match (acc, next) {
        (None, n) => n,
        (a, None) => a,
        (Some(a), Some(b)) => {
            let merged = NormalizedUsage {
                input_tokens: sum_opt(a.input_tokens, b.input_tokens),
                cached_input_tokens: sum_opt(a.cached_input_tokens, b.cached_input_tokens),
                cache_write_tokens: sum_opt(a.cache_write_tokens, b.cache_write_tokens),
                output_tokens: sum_opt(a.output_tokens, b.output_tokens),
                reasoning_tokens: sum_opt(a.reasoning_tokens, b.reasoning_tokens),
                total_tokens_provider: sum_opt(a.total_tokens_provider, b.total_tokens_provider),
            };
            if merged.is_empty() {
                None
            } else {
                Some(merged)
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerRecord {
    pub schema_version: u32,
    pub event_id: String,
    pub ended_at: String,
    pub channel: String,
    pub provider: String,
    pub model: String,
    pub input_tokens: Option<u64>,
    pub cached_input_tokens: Option<u64>,
    pub cache_write_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub reasoning_tokens: Option<u64>,
    pub total_tokens_provider: Option<u64>,
    pub requests: u64,
    pub source_version: Option<String>,
}

impl LedgerRecord {
    pub fn new(
        event_id: String,
        ended_at: String,
        channel: String,
        provider: String,
        model: String,
        usage: Option<&NormalizedUsage>,
        requests: u64,
    ) -> Self {
        let mut reasoning_tokens = usage.and_then(|u| u.reasoning_tokens);
        let output_tokens = usage.and_then(|u| u.output_tokens);
        if let (Some(r), Some(o)) = (reasoning_tokens, output_tokens) {
            if r > o {
                reasoning_tokens = Some(o);
            }
        }
        Self {
            schema_version: LEDGER_SCHEMA_VERSION,
            event_id,
            ended_at,
            channel,
            provider,
            model,
            input_tokens: usage.and_then(|u| u.input_tokens),
            cached_input_tokens: usage.and_then(|u| u.cached_input_tokens),
            cache_write_tokens: usage.and_then(|u| u.cache_write_tokens),
            output_tokens,
            reasoning_tokens,
            total_tokens_provider: usage.and_then(|u| u.total_tokens_provider),
            requests,
            source_version: Some(env!("CARGO_PKG_VERSION").to_owned()),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != LEDGER_SCHEMA_VERSION {
            return Err(format!(
                "invalid schema_version: expected {LEDGER_SCHEMA_VERSION}, got {}",
                self.schema_version
            ));
        }
        if !is_non_empty_single_line(&self.event_id) {
            return Err("event_id must be a non-empty single-line string".into());
        }
        if !is_non_empty_single_line(&self.ended_at) || !self.ended_at.ends_with('Z') {
            return Err("ended_at must be a UTC RFC 3339 timestamp ending in Z".into());
        }
        DateTime::parse_from_rfc3339(&self.ended_at)
            .map_err(|e| format!("invalid ended_at RFC 3339 timestamp: {e}"))?;
        if !is_valid_channel(&self.channel) {
            return Err(format!("invalid ledger channel: {}", self.channel));
        }
        if !is_non_empty_single_line(&self.provider) {
            return Err("provider must be a non-empty single-line string".into());
        }
        if !is_non_empty_single_line(&self.model) || self.model == "CLI 默认模型" {
            return Err("model must be a valid non-empty single-line string".into());
        }
        if let (Some(r), Some(o)) = (self.reasoning_tokens, self.output_tokens) {
            if r > o {
                return Err("reasoning_tokens must not exceed output_tokens".into());
            }
        }
        if self.requests < 1 {
            return Err("requests must be >= 1".into());
        }
        if let Some(ref ver) = self.source_version {
            if !is_non_empty_single_line(ver) {
                return Err("source_version must be a non-empty single-line string".into());
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotUsageRecordInput {
    pub event_id: String,
    #[serde(default)]
    pub ended_at: Option<String>,
    #[serde(default)]
    pub channel: Option<String>,
    pub provider: String,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub usage: Option<Value>,
    #[serde(default)]
    pub requests: Option<u64>,
}

pub fn is_non_empty_single_line(s: &str) -> bool {
    let trimmed = s.trim();
    !trimmed.is_empty() && !trimmed.chars().any(|c| c == '\n' || c == '\r' || c.is_control())
}

pub fn now_utc_rfc3339() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

pub fn normalize_ended_at(raw: Option<&str>) -> String {
    if let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
            return dt
                .with_timezone(&Utc)
                .to_rfc3339_opts(SecondsFormat::Secs, true);
        }
    }
    now_utc_rfc3339()
}

pub fn is_valid_channel(channel: &str) -> bool {
    matches!(
        channel,
        "direct_api" | "subscription" | "litellm" | "unknown"
    )
}

pub fn sanitize_single_line(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_owned();
    if cleaned.is_empty() {
        fallback.to_owned()
    } else {
        cleaned
    }
}

pub fn sanitize_model_name(raw: Option<&str>) -> String {
    let Some(s) = raw else {
        return "unknown".to_owned();
    };
    let cleaned: String = s
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_owned();
    if cleaned.is_empty() || cleaned == "CLI 默认模型" {
        "unknown".to_owned()
    } else {
        cleaned
    }
}

pub fn resolve_api_channel(explicit_channel: Option<&str>, base_url: Option<&str>) -> &'static str {
    if let Some(ch) = explicit_channel.map(str::trim) {
        match ch {
            "direct_api" => return "direct_api",
            "subscription" => return "subscription",
            "litellm" => return "litellm",
            "unknown" => return "unknown",
            _ => {}
        }
    }
    if let Some(raw_base) = base_url.map(str::trim).filter(|s| !s.is_empty()) {
        let lower = raw_base.to_ascii_lowercase();
        let trimmed_base = lower.trim_end_matches('/');
        if lower.contains("litellm") {
            return "litellm";
        }
        if let Ok(url) = tauri::Url::parse(raw_base) {
            let is_loopback = matches!(
                url.host_str(),
                Some("127.0.0.1" | "localhost" | "[::1]")
            );
            if is_loopback && url.port_or_known_default() == Some(4000) {
                return "litellm";
            }
        }
        for env_key in ["LITELLM_BASE_URL", "LITELLM_PROXY_URL"] {
            if let Ok(env_val) = std::env::var(env_key) {
                let env_norm = env_val.trim().trim_end_matches('/').to_ascii_lowercase();
                if !env_norm.is_empty() && trimmed_base == env_norm {
                    return "litellm";
                }
            }
        }
    }
    "direct_api"
}

pub fn normalize_allowed_bot_engine(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "opencode" => Some("opencode"),
        "grok" => Some("grok"),
        "antigravity" | "agy" => Some("antigravity"),
        // Skip codex / claude / claude_code (collected directly by AetherMeter adapters).
        _ => None,
    }
}

fn u64_at(val: &Value, key: &str) -> Option<u64> {
    val.get(key).and_then(|v| v.as_u64())
}

fn u64_pointer(val: &Value, ptr: &str) -> Option<u64> {
    val.pointer(ptr).and_then(|v| v.as_u64())
}

fn clamp_reasoning(reasoning: Option<u64>, output: Option<u64>) -> Option<u64> {
    match (reasoning, output) {
        (Some(r), Some(o)) if r > o => Some(o),
        _ => reasoning,
    }
}

/// Normalizes OpenAI / DeepSeek / Codex style usage where `prompt_tokens` (or `input_tokens`)
/// includes cached tokens. Subtracts `cached_input_tokens` so `input_tokens` reflects uncached
/// new input tokens only.
pub fn normalize_openai_usage(u: &Value) -> Option<NormalizedUsage> {
    if !u.is_object() {
        return None;
    }
    let raw_prompt = u64_at(u, "prompt_tokens").or_else(|| u64_at(u, "input_tokens"));
    let cached_input_tokens = u64_pointer(u, "/prompt_tokens_details/cached_tokens")
        .or_else(|| u64_pointer(u, "/input_tokens_details/cached_tokens"))
        .or_else(|| u64_at(u, "prompt_cache_hit_tokens"))
        .or_else(|| u64_at(u, "cached_input_tokens"))
        .or_else(|| u64_at(u, "cache_read_input_tokens"))
        .or_else(|| u64_at(u, "cached_content_token_count"));
    let cache_write_tokens = u64_at(u, "cache_creation_input_tokens")
        .or_else(|| u64_at(u, "cache_write_tokens"))
        .or_else(|| u64_pointer(u, "/prompt_tokens_details/cache_write_tokens"));
    let input_tokens = raw_prompt
        .map(|p| p.saturating_sub(cached_input_tokens.unwrap_or(0)))
        .or_else(|| u64_at(u, "prompt_cache_miss_tokens"));
    let output_tokens = u64_at(u, "completion_tokens").or_else(|| u64_at(u, "output_tokens"));
    let raw_reasoning = u64_pointer(u, "/completion_tokens_details/reasoning_tokens")
        .or_else(|| u64_pointer(u, "/output_tokens_details/reasoning_tokens"))
        .or_else(|| u64_pointer(u, "/output_tokens_details/thinking_tokens"))
        .or_else(|| u64_at(u, "reasoning_output_tokens"))
        .or_else(|| u64_at(u, "reasoning_tokens"))
        .or_else(|| u64_at(u, "thinking_tokens"));
    let reasoning_tokens = clamp_reasoning(raw_reasoning, output_tokens);
    let total_tokens_provider = u64_at(u, "total_tokens");

    let normalized = NormalizedUsage {
        input_tokens,
        cached_input_tokens,
        cache_write_tokens,
        output_tokens,
        reasoning_tokens,
        total_tokens_provider,
    };
    if normalized.is_empty() {
        None
    } else {
        Some(normalized)
    }
}

/// Normalizes Anthropic style usage where `input_tokens` already excludes cache read and cache
/// creation tokens.
pub fn normalize_anthropic_usage(u: &Value) -> Option<NormalizedUsage> {
    if !u.is_object() {
        return None;
    }
    let input_tokens = u64_at(u, "input_tokens");
    let cached_input_tokens =
        u64_at(u, "cache_read_input_tokens").or_else(|| u64_at(u, "cached_input_tokens"));
    let cache_write_tokens =
        u64_at(u, "cache_creation_input_tokens").or_else(|| u64_at(u, "cache_write_tokens"));
    let output_tokens = u64_at(u, "output_tokens");
    let raw_reasoning = u64_pointer(u, "/output_tokens_details/thinking_tokens")
        .or_else(|| u64_pointer(u, "/output_tokens_details/reasoning_tokens"))
        .or_else(|| u64_at(u, "thinking_tokens"))
        .or_else(|| u64_at(u, "reasoning_tokens"));
    let reasoning_tokens = clamp_reasoning(raw_reasoning, output_tokens);
    let total_tokens_provider = u64_at(u, "total_tokens");

    let normalized = NormalizedUsage {
        input_tokens,
        cached_input_tokens,
        cache_write_tokens,
        output_tokens,
        reasoning_tokens,
        total_tokens_provider,
    };
    if normalized.is_empty() {
        None
    } else {
        Some(normalized)
    }
}

/// Normalizes OpenCode `step_finish` `tokens` object (`input`, `output`, `reasoning`,
/// `cache.read`, `cache.write`, optional `total`).
pub fn normalize_opencode_tokens(t: &Value) -> Option<NormalizedUsage> {
    if !t.is_object() {
        return None;
    }
    let input_tokens = u64_at(t, "input");
    let cached_input_tokens = u64_pointer(t, "/cache/read");
    let cache_write_tokens = u64_pointer(t, "/cache/write");
    let raw_output = u64_at(t, "output");
    let reasoning_tokens = u64_at(t, "reasoning");
    let total_tokens_provider = u64_at(t, "total");

    let output_tokens = match (raw_output, reasoning_tokens) {
        (Some(out), Some(r)) if r > 0 => {
            let base = input_tokens
                .unwrap_or(0)
                .saturating_add(cached_input_tokens.unwrap_or(0))
                .saturating_add(cache_write_tokens.unwrap_or(0))
                .saturating_add(out);
            if total_tokens_provider == Some(base.saturating_add(r)) || r > out {
                Some(out.saturating_add(r))
            } else {
                Some(out)
            }
        }
        _ => raw_output,
    };
    let reasoning_tokens = clamp_reasoning(reasoning_tokens, output_tokens);

    let normalized = NormalizedUsage {
        input_tokens,
        cached_input_tokens,
        cache_write_tokens,
        output_tokens,
        reasoning_tokens,
        total_tokens_provider,
    };
    if normalized.is_empty() {
        None
    } else {
        Some(normalized)
    }
}

/// Normalizes arbitrary `agent-bot` `payload.usage` objects into non-overlapping token fields.
pub fn normalize_bot_usage(u: &Value) -> Option<NormalizedUsage> {
    if !u.is_object() {
        return None;
    }
    if (u.get("input").is_some() || u.get("cache").is_some())
        && u.get("input_tokens").is_none()
        && u.get("prompt_tokens").is_none()
    {
        return normalize_opencode_tokens(u);
    }
    if u.get("prompt_tokens").is_some()
        || u.get("prompt_tokens_details").is_some()
        || u.get("prompt_cache_hit_tokens").is_some()
    {
        return normalize_openai_usage(u);
    }
    if (u.get("cache_read_input_tokens").is_some()
        || u.get("cache_creation_input_tokens").is_some())
        && u.get("prompt_tokens").is_none()
    {
        return normalize_anthropic_usage(u);
    }

    let raw_input = u64_at(u, "input_tokens");
    let cached_input_tokens = u64_at(u, "cached_input_tokens")
        .or_else(|| u64_pointer(u, "/input_tokens_details/cached_tokens"));
    let cache_write_tokens = u64_at(u, "cache_write_tokens");
    let raw_output = u64_at(u, "output_tokens");
    let reasoning_tokens = u64_at(u, "reasoning_tokens")
        .or_else(|| u64_at(u, "reasoning_output_tokens"))
        .or_else(|| u64_at(u, "thinking_tokens"))
        .or_else(|| u64_pointer(u, "/output_tokens_details/reasoning_tokens"))
        .or_else(|| u64_pointer(u, "/output_tokens_details/thinking_tokens"))
        .or_else(|| u64_pointer(u, "/completion_tokens_details/reasoning_tokens"));
    let total_tokens_provider =
        u64_at(u, "total_tokens_provider").or_else(|| u64_at(u, "total_tokens"));

    let input_tokens = match (
        raw_input,
        cached_input_tokens,
        raw_output,
        total_tokens_provider,
    ) {
        (Some(i), Some(c), Some(o), Some(t))
            if c > 0
                && i >= c
                && i.saturating_add(o) == t
                && i.saturating_add(c)
                    .saturating_add(cache_write_tokens.unwrap_or(0))
                    .saturating_add(o)
                    != t =>
        {
            Some(i.saturating_sub(c))
        }
        _ => raw_input,
    };

    let output_tokens = match (raw_output, reasoning_tokens) {
        (Some(out), Some(r)) if r > out => Some(out.saturating_add(r)),
        _ => raw_output,
    };
    let reasoning_tokens = clamp_reasoning(reasoning_tokens, output_tokens);

    let normalized = NormalizedUsage {
        input_tokens,
        cached_input_tokens,
        cache_write_tokens,
        output_tokens,
        reasoning_tokens,
        total_tokens_provider,
    };
    if normalized.is_empty() {
        None
    } else {
        Some(normalized)
    }
}

pub fn append_record(data_dir: &Path, record: &LedgerRecord) -> Result<(), String> {
    record.validate()?;
    let line = serde_json::to_string(record).map_err(|e| format!("serialize ledger record: {e}"))?;
    if line.contains('\n') || line.contains('\r') {
        return Err("serialized ledger record must be single-line".into());
    }
    let _guard = LEDGER_WRITE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    fs::create_dir_all(data_dir).map_err(|e| format!("create ledger data_dir: {e}"))?;
    let path = data_dir.join(LEDGER_FILE_NAME);
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("open usage ledger ({}): {e}", path.display()))?;
    file.write_all(line.as_bytes())
        .and_then(|_| file.write_all(b"\n"))
        .and_then(|_| file.flush())
        .map_err(|e| format!("write usage ledger ({}): {e}", path.display()))?;
    Ok(())
}

pub fn record_bot_usage_to_dir(
    data_dir: &Path,
    input: BotUsageRecordInput,
) -> Result<bool, String> {
    let Some(provider) = normalize_allowed_bot_engine(&input.provider) else {
        return Ok(false);
    };
    let channel = input
        .channel
        .as_deref()
        .map(str::trim)
        .filter(|ch| is_valid_channel(ch))
        .unwrap_or("subscription")
        .to_owned();
    let ended_at = normalize_ended_at(input.ended_at.as_deref());
    let model = sanitize_model_name(input.model.as_deref());
    let usage = input.usage.as_ref().and_then(normalize_bot_usage);
    let event_id = sanitize_single_line(&input.event_id, "");
    let requests = input.requests.unwrap_or(1).max(1);
    let record = LedgerRecord::new(
        event_id,
        ended_at,
        channel,
        provider.to_owned(),
        model,
        usage.as_ref(),
        requests,
    );
    append_record(data_dir, &record)?;
    Ok(true)
}

#[tauri::command]
pub fn record_bot_usage(
    state: State<'_, AppState>,
    input: BotUsageRecordInput,
) -> Result<bool, String> {
    record_bot_usage_to_dir(&state.data_dir, input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashSet;
    use std::path::PathBuf;

    fn temp_test_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "mayflower_ledger_{tag}_{}_{nanos}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn normalizes_openai_deepseek_and_anthropic_non_overlapping_tokens() {
        let openai = json!({
            "prompt_tokens": 2000,
            "completion_tokens": 450,
            "total_tokens": 2450,
            "prompt_tokens_details": { "cached_tokens": 800 },
            "completion_tokens_details": { "reasoning_tokens": 200 }
        });
        assert_eq!(
            normalize_openai_usage(&openai),
            Some(NormalizedUsage {
                input_tokens: Some(1200),
                cached_input_tokens: Some(800),
                cache_write_tokens: None,
                output_tokens: Some(450),
                reasoning_tokens: Some(200),
                total_tokens_provider: Some(2450),
            })
        );

        let deepseek = json!({
            "prompt_tokens": 1500,
            "completion_tokens": 300,
            "total_tokens": 1800,
            "prompt_cache_hit_tokens": 1000,
            "prompt_cache_miss_tokens": 500,
            "completion_tokens_details": { "reasoning_tokens": 120 }
        });
        assert_eq!(
            normalize_openai_usage(&deepseek),
            Some(NormalizedUsage {
                input_tokens: Some(500),
                cached_input_tokens: Some(1000),
                cache_write_tokens: None,
                output_tokens: Some(300),
                reasoning_tokens: Some(120),
                total_tokens_provider: Some(1800),
            })
        );

        // Anthropic input_tokens does NOT include cache_read_input_tokens or cache_creation_input_tokens
        let anthropic = json!({
            "input_tokens": 350,
            "cache_read_input_tokens": 1200,
            "cache_creation_input_tokens": 400,
            "output_tokens": 220,
            "output_tokens_details": { "thinking_tokens": 90 }
        });
        assert_eq!(
            normalize_anthropic_usage(&anthropic),
            Some(NormalizedUsage {
                input_tokens: Some(350),
                cached_input_tokens: Some(1200),
                cache_write_tokens: Some(400),
                output_tokens: Some(220),
                reasoning_tokens: Some(90),
                total_tokens_provider: None,
            })
        );
    }

    #[test]
    fn validates_ledger_record_invariants_and_serializes_nulls_explicitly() {
        let valid = LedgerRecord::new(
            "api:req_1:r0".into(),
            "2026-12-15T12:34:56Z".into(),
            "direct_api".into(),
            "deepseek".into(),
            "deepseek-chat".into(),
            None,
            1,
        );
        valid.validate().unwrap();
        let line = serde_json::to_string(&valid).unwrap();
        let val: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(val["schema_version"], 1);
        assert_eq!(val["requests"], 1);
        assert_eq!(val["source_version"], env!("CARGO_PKG_VERSION"));
        for field in [
            "input_tokens",
            "cached_input_tokens",
            "cache_write_tokens",
            "output_tokens",
            "reasoning_tokens",
            "total_tokens_provider",
        ] {
            assert!(val.get(field).is_some(), "missing {field}");
            assert!(val[field].is_null(), "{field} must be null, not 0");
        }

        let mut bad_channel = valid.clone();
        bad_channel.channel = "api".into();
        assert!(bad_channel.validate().is_err());

        let mut bad_multiline = valid.clone();
        bad_multiline.model = "gpt-5\nevil".into();
        assert!(bad_multiline.validate().is_err());

        let mut bad_placeholder = valid.clone();
        bad_placeholder.model = "CLI 默认模型".into();
        assert!(bad_placeholder.validate().is_err());

        let mut bad_reasoning = valid.clone();
        bad_reasoning.output_tokens = Some(10);
        bad_reasoning.reasoning_tokens = Some(11);
        assert!(bad_reasoning.validate().is_err());

        let mut bad_requests = valid.clone();
        bad_requests.requests = 0;
        assert!(bad_requests.validate().is_err());

        let mut bad_tz = valid;
        bad_tz.ended_at = "2026-12-15T12:34:56+08:00".into();
        assert!(bad_tz.validate().is_err());
    }

    #[test]
    fn bot_usage_skips_codex_and_claude_and_records_allowed_engines() {
        let dir = temp_test_dir("bot_allowlist");

        for skipped in ["codex", "claude", "claude_code", "Claude-Code"] {
            let written = record_bot_usage_to_dir(
                &dir,
                BotUsageRecordInput {
                    event_id: format!("bot:b1:seq:1:{skipped}"),
                    ended_at: Some("2026-12-15T12:00:00Z".into()),
                    channel: None,
                    provider: skipped.into(),
                    model: Some("some-model".into()),
                    usage: Some(json!({"input_tokens": 10, "output_tokens": 5})),
                    requests: Some(1),
                },
            )
            .unwrap();
            assert!(!written, "engine {skipped} must be skipped");
        }
        assert!(!dir.join(LEDGER_FILE_NAME).exists());

        // opencode with usage
        assert!(record_bot_usage_to_dir(
            &dir,
            BotUsageRecordInput {
                event_id: "bot:b_oc:seq:10".into(),
                ended_at: Some("2026-12-15T12:01:00+08:00".into()),
                channel: None,
                provider: "opencode".into(),
                model: Some("openai/gpt-5".into()),
                usage: Some(json!({
                    "input": 100,
                    "output": 40,
                    "reasoning": 15,
                    "cache": { "read": 300, "write": 20 },
                    "total": 475
                })),
                requests: Some(1),
            }
        )
        .unwrap());

        // grok without usage -> requests: 1, all tokens null
        assert!(record_bot_usage_to_dir(
            &dir,
            BotUsageRecordInput {
                event_id: "bot:b_grok:seq:11".into(),
                ended_at: Some("2026-12-15T12:02:00Z".into()),
                channel: None,
                provider: "grok".into(),
                model: Some("CLI 默认模型".into()),
                usage: None,
                requests: None,
            }
        )
        .unwrap());

        // agy alias -> antigravity
        assert!(record_bot_usage_to_dir(
            &dir,
            BotUsageRecordInput {
                event_id: "bot:b_agy:seq:12".into(),
                ended_at: Some("2026-12-15T12:03:00Z".into()),
                channel: Some("subscription".into()),
                provider: "agy".into(),
                model: Some("gemini-4-neon-high".into()),
                usage: Some(json!({
                    "prompt_tokens": 500,
                    "completion_tokens": 80,
                    "prompt_tokens_details": { "cached_tokens": 200 },
                    "completion_tokens_details": { "reasoning_tokens": 30 }
                })),
                requests: Some(1),
            }
        )
        .unwrap());

        let content = fs::read_to_string(dir.join(LEDGER_FILE_NAME)).unwrap();
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines.len(), 3);

        let r0: LedgerRecord = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(r0.event_id, "bot:b_oc:seq:10");
        assert_eq!(r0.ended_at, "2026-12-15T04:01:00Z");
        assert_eq!(r0.channel, "subscription");
        assert_eq!(r0.provider, "opencode");
        assert_eq!(r0.model, "openai/gpt-5");
        assert_eq!(r0.input_tokens, Some(100));
        assert_eq!(r0.cached_input_tokens, Some(300));
        assert_eq!(r0.cache_write_tokens, Some(20));
        assert_eq!(r0.output_tokens, Some(55));
        assert_eq!(r0.reasoning_tokens, Some(15));
        assert_eq!(r0.total_tokens_provider, Some(475));
        assert_eq!(r0.requests, 1);

        let r1: LedgerRecord = serde_json::from_str(lines[1]).unwrap();
        assert_eq!(r1.provider, "grok");
        assert_eq!(r1.model, "unknown");
        assert_eq!(r1.input_tokens, None);
        assert_eq!(r1.output_tokens, None);
        assert_eq!(r1.requests, 1);

        let r2: LedgerRecord = serde_json::from_str(lines[2]).unwrap();
        assert_eq!(r2.provider, "antigravity");
        assert_eq!(r2.input_tokens, Some(300));
        assert_eq!(r2.cached_input_tokens, Some(200));
        assert_eq!(r2.output_tokens, Some(80));
        assert_eq!(r2.reasoning_tokens, Some(30));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn concurrent_append_record_produces_uncorrupted_jsonl_lines() {
        let dir = temp_test_dir("concurrent");
        let thread_count = 8usize;
        let per_thread = 25usize;
        let handles: Vec<_> = (0..thread_count)
            .map(|t| {
                let d = dir.clone();
                std::thread::spawn(move || {
                    for i in 0..per_thread {
                        let rec = LedgerRecord::new(
                            format!("api:t{t}:r{i}"),
                            "2026-12-15T12:34:56Z".into(),
                            "direct_api".into(),
                            "deepseek".into(),
                            "deepseek-chat".into(),
                            Some(&NormalizedUsage {
                                input_tokens: Some(100 + i as u64),
                                cached_input_tokens: Some(50),
                                cache_write_tokens: None,
                                output_tokens: Some(20),
                                reasoning_tokens: Some(5),
                                total_tokens_provider: Some(170 + i as u64),
                            }),
                            1,
                        );
                        append_record(&d, &rec).unwrap();
                    }
                })
            })
            .collect();

        for h in handles {
            h.join().unwrap();
        }

        let raw = fs::read_to_string(dir.join(LEDGER_FILE_NAME)).unwrap();
        assert!(raw.ends_with('\n'));
        let lines: Vec<&str> = raw.lines().collect();
        assert_eq!(lines.len(), thread_count * per_thread);

        let mut seen = HashSet::new();
        for line in lines {
            let rec: LedgerRecord = serde_json::from_str(line).unwrap();
            rec.validate().unwrap();
            assert!(seen.insert(rec.event_id));
        }
        assert_eq!(seen.len(), thread_count * per_thread);

        let _ = fs::remove_dir_all(&dir);
    }
}
