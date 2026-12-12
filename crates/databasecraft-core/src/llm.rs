//! Local language model access (Ollama) for natural-language queries.
//!
//! Configuration (environment):
//! - `DATABASECRAFT_OLLAMA_URL`  default `http://127.0.0.1:11434` (plain HTTP; local use)
//! - `DATABASECRAFT_NLQ_MODEL`   explicit model name; otherwise one is picked from the
//!   installed models (code-capable families first)
//! - `DATABASECRAFT_NLQ_ENGINE`  `auto` (default: model, keyword fallback), `llm`, `keyword`
//!
//! Auto-pick never chooses embedding models or Ollama `:cloud` models, so the schema
//! and question stay on this machine unless the user names a cloud model explicitly.
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unimplemented)]
#![deny(clippy::todo)]

use serde_json::{json, Value};
use std::time::Duration;

pub const DEFAULT_OLLAMA_URL: &str = "http://127.0.0.1:11434";

/// Model families tried in order when no model is configured.
const PREFERRED_FAMILIES: &[&str] = &[
    "qwen2.5-coder",
    "qwen3.8",
    "qwen3.6",
    "qwen",
    "gemma4",
    "mistral",
    "llama3",
    "gpt-oss",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NlqEngine {
    Auto,
    Llm,
    Keyword,
}

impl NlqEngine {
    pub fn from_env() -> Self {
        parse_engine(&std::env::var("DATABASECRAFT_NLQ_ENGINE").unwrap_or_default())
    }
}

#[derive(Debug, Clone)]
pub struct LlmConfig {
    pub base_url: String,
    pub model: Option<String>,
    pub timeout: Duration,
    pub engine: NlqEngine,
}

impl LlmConfig {
    pub fn from_env() -> Self {
        Self::from_parts(
            std::env::var("DATABASECRAFT_OLLAMA_URL")
                .ok()
                .filter(|s| !s.trim().is_empty()),
            std::env::var("DATABASECRAFT_NLQ_MODEL")
                .ok()
                .filter(|s| !s.trim().is_empty()),
            std::env::var("DATABASECRAFT_NLQ_ENGINE").ok(),
        )
    }

    fn from_parts(url: Option<String>, model: Option<String>, engine: Option<String>) -> Self {
        let base_url = url
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_OLLAMA_URL.to_string());
        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            model,
            timeout: Duration::from_secs(180),
            engine: parse_engine(engine.as_deref().unwrap_or("")),
        }
    }
}

/// Parse an engine name; unknown and empty values mean `Auto`.
pub fn parse_engine(s: &str) -> NlqEngine {
    match s.trim().to_ascii_lowercase().as_str() {
        "llm" => NlqEngine::Llm,
        "keyword" => NlqEngine::Keyword,
        _ => NlqEngine::Auto,
    }
}

impl NlqEngine {
    /// One-word name used in settings files and the UI.
    pub fn as_str(self) -> &'static str {
        match self {
            NlqEngine::Auto => "auto",
            NlqEngine::Llm => "llm",
            NlqEngine::Keyword => "keyword",
        }
    }
}

#[derive(Debug)]
pub struct LlmError(pub String);

impl std::fmt::Display for LlmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .build()
        .into()
}

/// Names of installed models, or an error if Ollama is not reachable.
pub fn list_models(cfg: &LlmConfig) -> Result<Vec<String>, LlmError> {
    let url = format!("{}/api/tags", cfg.base_url);
    let mut resp = agent(Duration::from_secs(3))
        .get(&url)
        .call()
        .map_err(|e| LlmError(format!("Ollama not reachable at {}: {e}", cfg.base_url)))?;
    if resp.status() != 200 {
        return Err(LlmError(format!(
            "Ollama /api/tags returned HTTP {}",
            resp.status()
        )));
    }
    let body: Value = resp
        .body_mut()
        .read_json()
        .map_err(|e| LlmError(format!("Ollama /api/tags: bad JSON: {e}")))?;
    Ok(body["models"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|m| m["name"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default())
}

/// Pick a local chat model: configured one if installed, else first preferred family.
pub fn pick_model(installed: &[String], configured: Option<&str>) -> Option<String> {
    if let Some(name) = configured {
        // Explicit choice wins, even a cloud model, but it must exist.
        return installed
            .iter()
            .find(|m| m.as_str() == name || m.split(':').next() == Some(name))
            .cloned();
    }
    let usable: Vec<&String> = installed
        .iter()
        .filter(|m| {
            let l = m.to_ascii_lowercase();
            !l.contains("embed") && !l.ends_with(":cloud") && !l.contains("-cloud")
        })
        .collect();
    for family in PREFERRED_FAMILIES {
        if let Some(m) = usable
            .iter()
            .find(|m| m.to_ascii_lowercase().starts_with(family))
        {
            return Some((*m).clone());
        }
    }
    usable.first().map(|m| (*m).clone())
}

/// One non-streaming chat turn with JSON-constrained output. Returns the message text.
pub fn chat_json(
    cfg: &LlmConfig,
    model: &str,
    system: &str,
    user: &str,
) -> Result<String, LlmError> {
    let url = format!("{}/api/chat", cfg.base_url);
    let body = json!({
        "model": model,
        "stream": false,
        "format": "json",
        "options": { "temperature": 0 },
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": user },
        ],
    });
    let mut resp = agent(cfg.timeout)
        .post(&url)
        .send_json(&body)
        .map_err(|e| LlmError(format!("Ollama chat request failed: {e}")))?;
    let status = resp.status();
    let reply: Value = resp
        .body_mut()
        .read_json()
        .map_err(|e| LlmError(format!("Ollama chat: bad JSON (HTTP {status}): {e}")))?;
    if status != 200 {
        return Err(LlmError(format!(
            "Ollama chat HTTP {status}: {}",
            reply["error"].as_str().unwrap_or("unknown error")
        )));
    }
    reply["message"]["content"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| LlmError("Ollama chat: no message content".to_string()))
}

/// One non-streaming chat turn with plain-text output. Returns the message text.
///
/// Errors are errors: unreachable server, HTTP failure, bad JSON and empty
/// replies all return `Err`, never invented text. The request sets
/// `num_ctx` 16384 so the skill preprompt fits a local model.
pub fn chat_text(
    cfg: &LlmConfig,
    model: &str,
    system: &str,
    user: &str,
) -> Result<String, LlmError> {
    let url = format!("{}/api/chat", cfg.base_url);
    let body = json!({
        "model": model,
        "stream": false,
        "think": false,
        "options": { "temperature": 0.0, "num_ctx": 16384 },
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": user },
        ],
    });
    let mut resp = agent(cfg.timeout)
        .post(&url)
        .send_json(&body)
        .map_err(|e| LlmError(format!("Ollama chat request failed: {e}")))?;
    let status = resp.status();
    let reply: Value = resp
        .body_mut()
        .read_json()
        .map_err(|e| LlmError(format!("Ollama chat: bad JSON (HTTP {status}): {e}")))?;
    if status != 200 {
        return Err(LlmError(format!(
            "Ollama chat HTTP {status}: {}",
            reply["error"].as_str().unwrap_or("unknown error")
        )));
    }
    reply["message"]["content"]
        .as_str()
        .map(str::to_string)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| LlmError("Ollama chat: no message content".to_string()))
}

const CONFIG_APP_DIR: &str = "databasecraft";
const CONFIG_FILE: &str = "llm.json";

/// Path of the persisted LLM settings file.
pub fn config_path() -> std::path::PathBuf {
    let base = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".to_string());
    std::path::PathBuf::from(base)
        .join(CONFIG_APP_DIR)
        .join(CONFIG_FILE)
}

/// Load persisted LLM settings, with environment variables overriding the file.
///
/// Missing file, bad JSON and unknown engine names fall back to the same
/// defaults as `from_env`, so a broken config never bricks the app.
pub fn load_config() -> LlmConfig {
    load_config_from(&config_path())
}

/// Save LLM settings for this user. Environment variables still win at load.
pub fn save_config(cfg: &LlmConfig) -> Result<(), LlmError> {
    save_config_to(cfg, &config_path())
}

fn load_config_from(path: &std::path::Path) -> LlmConfig {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(_) => return LlmConfig::from_env(),
    };
    let file: Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(_) => return LlmConfig::from_env(),
    };
    let mut cfg = LlmConfig::from_parts(
        file["base_url"].as_str().map(str::to_string),
        file["model"].as_str().map(str::to_string),
        file["engine"].as_str().map(str::to_string),
    );
    if let Some(secs) = file["timeout_secs"].as_u64() {
        if (10..=1800).contains(&secs) {
            cfg.timeout = Duration::from_secs(secs);
        }
    }
    // Environment variables win over the file when they are set.
    let env = LlmConfig::from_env();
    if std::env::var("DATABASECRAFT_OLLAMA_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .is_some()
    {
        cfg.base_url = env.base_url;
    }
    if std::env::var("DATABASECRAFT_NLQ_MODEL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .is_some()
    {
        cfg.model = env.model;
    }
    if !std::env::var("DATABASECRAFT_NLQ_ENGINE")
        .unwrap_or_default()
        .is_empty()
    {
        cfg.engine = env.engine;
    }
    cfg
}

fn save_config_to(cfg: &LlmConfig, path: &std::path::Path) -> Result<(), LlmError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| LlmError(format!("cannot create config dir: {e}")))?;
    }
    let body = json!({
        "base_url": cfg.base_url,
        "model": cfg.model,
        "timeout_secs": cfg.timeout.as_secs(),
        "engine": cfg.engine.as_str(),
    });
    let text = serde_json::to_string_pretty(&body)
        .map_err(|e| LlmError(format!("cannot encode config: {e}")))?;
    std::fs::write(path, text).map_err(|e| LlmError(format!("cannot write config: {e}")))
}

/// Clean a model's SQL: drop code fences, surrounding whitespace and trailing semicolons.
pub fn clean_sql(raw: &str) -> String {
    let mut s = raw.trim();
    if let Some(rest) = s.strip_prefix("```sql") {
        s = rest;
    } else if let Some(rest) = s.strip_prefix("```") {
        s = rest;
    }
    if let Some(rest) = s.strip_suffix("```") {
        s = rest;
    }
    s.trim().trim_end_matches(';').trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn pick_prefers_code_models_and_skips_cloud_and_embeddings() {
        let installed = names(&[
            "nomic-embed-text:latest",
            "deepseek-v4-flash:cloud",
            "llama3.1:8b",
            "qwen2.5-coder:32b-instruct-q4_K_M",
        ]);
        assert_eq!(
            pick_model(&installed, None).as_deref(),
            Some("qwen2.5-coder:32b-instruct-q4_K_M")
        );
        let only_cloud = names(&["kimi-k2.6:cloud", "nomic-embed-text:latest"]);
        assert_eq!(pick_model(&only_cloud, None), None);
    }

    #[test]
    fn explicit_model_must_exist() {
        let installed = names(&["gemma4:12b", "kimi-k2.6:cloud"]);
        assert_eq!(
            pick_model(&installed, Some("gemma4")).as_deref(),
            Some("gemma4:12b")
        );
        assert_eq!(
            pick_model(&installed, Some("kimi-k2.6:cloud")).as_deref(),
            Some("kimi-k2.6:cloud")
        );
        assert_eq!(pick_model(&installed, Some("missing:1b")), None);
    }

    #[test]
    fn clean_sql_strips_fences_and_semicolons() {
        assert_eq!(clean_sql("```sql\nSELECT 1;\n```"), "SELECT 1");
        assert_eq!(clean_sql("  SELECT * FROM t ;; "), "SELECT * FROM t");
    }

    #[test]
    fn parse_engine_names() {
        assert_eq!(parse_engine(""), NlqEngine::Auto);
        assert_eq!(parse_engine("auto"), NlqEngine::Auto);
        assert_eq!(parse_engine("LLM"), NlqEngine::Llm);
        assert_eq!(parse_engine("keyword"), NlqEngine::Keyword);
        assert_eq!(parse_engine("bogus"), NlqEngine::Auto);
        assert_eq!(NlqEngine::Keyword.as_str(), "keyword");
    }

    #[test]
    fn config_roundtrip_through_file() {
        let dir = std::env::temp_dir().join(format!("dbcfg-{}", std::process::id()));
        let path = dir.join("llm.json");
        let cfg = LlmConfig {
            base_url: "http://127.0.0.1:11434".to_string(),
            model: Some("qwen2.5-coder:7b".to_string()),
            timeout: Duration::from_secs(60),
            engine: NlqEngine::Llm,
        };
        save_config_to(&cfg, &path).expect("save works");
        let back = load_config_from(&path);
        assert_eq!(back.base_url, cfg.base_url);
        assert_eq!(back.model, cfg.model);
        assert_eq!(back.timeout, cfg.timeout);
        assert_eq!(back.engine, cfg.engine);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn config_missing_file_falls_back_to_env_defaults() {
        for key in [
            "DATABASECRAFT_OLLAMA_URL",
            "DATABASECRAFT_NLQ_MODEL",
            "DATABASECRAFT_NLQ_ENGINE",
        ] {
            std::env::remove_var(key);
        }
        let path = std::env::temp_dir().join(format!("dbcfg-missing-{}", std::process::id()));
        let cfg = load_config_from(&path.join("llm.json"));
        assert_eq!(cfg.base_url, DEFAULT_OLLAMA_URL);
        assert_eq!(cfg.engine, NlqEngine::Auto);
        assert_eq!(cfg.model, None);
    }

    #[test]
    fn chat_text_reports_unreachable_server_as_error() {
        let cfg = LlmConfig {
            base_url: "http://127.0.0.1:1".to_string(),
            model: None,
            timeout: Duration::from_secs(2),
            engine: NlqEngine::Auto,
        };
        let err = chat_text(&cfg, "none", "sys", "hi").expect_err("no server here");
        assert!(err.0.contains("failed"), "error names the failure: {err}");
    }
}
