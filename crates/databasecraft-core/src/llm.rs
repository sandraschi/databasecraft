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
        match std::env::var("DATABASECRAFT_NLQ_ENGINE")
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "llm" => NlqEngine::Llm,
            "keyword" => NlqEngine::Keyword,
            _ => NlqEngine::Auto,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LlmConfig {
    pub base_url: String,
    pub model: Option<String>,
    pub timeout: Duration,
}

impl LlmConfig {
    pub fn from_env() -> Self {
        let base_url = std::env::var("DATABASECRAFT_OLLAMA_URL")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_OLLAMA_URL.to_string());
        let model = std::env::var("DATABASECRAFT_NLQ_MODEL")
            .ok()
            .filter(|s| !s.trim().is_empty());
        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            model,
            timeout: Duration::from_secs(180),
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
}
