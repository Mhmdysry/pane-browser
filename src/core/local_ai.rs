use std::io::{BufRead, BufReader};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use url::Url;

pub const DEFAULT_OLLAMA_ENDPOINT: &str = "http://127.0.0.1:11434";
pub const DEFAULT_LLAMA_SERVER_ENDPOINT: &str = "http://127.0.0.1:8080";
pub const DEFAULT_AI_CONTEXT_CHARS: usize = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LocalAiBackend {
    #[default]
    Ollama,
    LlamaServer,
}

impl LocalAiBackend {
    pub fn all() -> [Self; 2] {
        [Self::Ollama, Self::LlamaServer]
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Ollama => "Ollama (127.0.0.1:11434)",
            Self::LlamaServer => "llama-server (127.0.0.1:8080)",
        }
    }

    pub fn default_endpoint(self) -> &'static str {
        match self {
            Self::Ollama => DEFAULT_OLLAMA_ENDPOINT,
            Self::LlamaServer => DEFAULT_LLAMA_SERVER_ENDPOINT,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalAiSettings {
    pub enabled: bool,
    pub backend: LocalAiBackend,
    pub endpoint: String,
    pub model: String,
    pub max_context_chars: usize,
}

impl Default for LocalAiSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            backend: LocalAiBackend::Ollama,
            endpoint: DEFAULT_OLLAMA_ENDPOINT.to_string(),
            model: String::new(),
            max_context_chars: DEFAULT_AI_CONTEXT_CHARS,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

pub const COLLECT_AI_CONTEXT_JS: &str = r#"(function(){
  try {
    const title = document.title || '';
    const url = location.href || '';
    const raw = (document.body && document.body.innerText) ? document.body.innerText : '';
    const text = raw.replace(/\s+/g, ' ').trim().slice(0, 24000);
    return JSON.stringify({ title, url, text });
  } catch (e) {
    return JSON.stringify({ title: '', url: '', text: '' });
  }
})()"#;

/// Restricts Local AI traffic strictly to loopback hosts so page contents never leave the device.
pub fn validate_local_ai_endpoint(raw: &str) -> Result<String, &'static str> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("Local AI endpoint cannot be empty.");
    }
    let parsed = Url::parse(trimmed)
        .map_err(|_| "Enter a valid local HTTP URL (e.g. http://127.0.0.1:11434).")?;
    if parsed.scheme() != "http" {
        return Err("Local AI endpoint must use http:// on loopback.");
    }
    let host = parsed.host_str().unwrap_or("");
    let is_loopback = matches!(host, "127.0.0.1" | "localhost" | "[::1]" | "::1");
    if !is_loopback {
        return Err("Privacy guard: Local AI only allows localhost / 127.0.0.1 endpoints.");
    }
    let base = match parsed.port() {
        Some(port) => format!("http://{host}:{port}"),
        None => format!("http://{host}"),
    };
    Ok(base)
}

pub fn truncate_page_context(text: &str, max_chars: usize) -> String {
    let clean = text.trim();
    let limit = max_chars.clamp(512, 32_000);
    if clean.chars().count() <= limit {
        return clean.to_string();
    }
    let mut out: String = clean.chars().take(limit).collect();
    out.push_str("\n[truncated for local model context]");
    out
}

pub fn probe_local_models(settings: &LocalAiSettings) -> Result<Vec<String>, String> {
    let base = validate_local_ai_endpoint(&settings.endpoint).map_err(str::to_string)?;
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(2))
        .timeout_read(Duration::from_secs(4))
        .build();
    match settings.backend {
        LocalAiBackend::Ollama => {
            let url = format!("{base}/api/tags");
            let resp = agent.get(&url).call().map_err(|err| {
                format!("No Ollama daemon at {base}: {err}. Start with `ollama serve`.")
            })?;
            let raw = resp
                .into_string()
                .map_err(|err| format!("Failed reading Ollama model list: {err}"))?;
            parse_ollama_tags_json(&raw)
        }
        LocalAiBackend::LlamaServer => {
            let url = format!("{base}/v1/models");
            let resp = agent.get(&url).call().map_err(|err| {
                format!("No llama-server at {base}: {err}. Start `llama-server --port 8080`.")
            })?;
            let raw = resp
                .into_string()
                .map_err(|err| format!("Failed reading llama-server model list: {err}"))?;
            parse_openai_models_json(&raw)
        }
    }
}

pub fn stream_chat_completion(
    settings: &LocalAiSettings,
    page_title: &str,
    page_url: &str,
    page_text: &str,
    history: &[ChatMessage],
    on_chunk: &mut dyn FnMut(&str),
) -> Result<String, String> {
    if !settings.enabled {
        return Err("Local AI assistant is disabled in Settings → Sync & AI.".to_string());
    }
    let base = validate_local_ai_endpoint(&settings.endpoint).map_err(str::to_string)?;
    let model = resolve_model_name(settings)?;
    let messages = build_prompt_messages(
        page_title,
        page_url,
        page_text,
        history,
        settings.max_context_chars,
    );

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(3))
        .timeout_read(Duration::from_secs(60))
        .build();

    match settings.backend {
        LocalAiBackend::Ollama => {
            let url = format!("{base}/api/chat");
            let payload = json!({
                "model": model,
                "messages": messages,
                "stream": true
            });
            let resp = agent
                .post(&url)
                .set("Content-Type", "application/json")
                .send_string(&payload.to_string())
                .map_err(|err| format!("Ollama chat error: {err}"))?;
            let reader = BufReader::new(resp.into_reader());
            let mut full = String::new();
            for line in reader.lines() {
                let line = line.map_err(|err| format!("Stream read error: {err}"))?;
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if let Some((chunk, done)) = parse_ollama_stream_line(trimmed)? {
                    if !chunk.is_empty() {
                        full.push_str(&chunk);
                        on_chunk(&chunk);
                    }
                    if done {
                        break;
                    }
                }
            }
            if full.trim().is_empty() {
                return Err("Local model returned an empty response.".to_string());
            }
            Ok(full)
        }
        LocalAiBackend::LlamaServer => {
            let url = format!("{base}/v1/chat/completions");
            let payload = json!({
                "model": model,
                "messages": messages,
                "stream": true
            });
            let resp = agent
                .post(&url)
                .set("Content-Type", "application/json")
                .send_string(&payload.to_string())
                .map_err(|err| format!("llama-server chat error: {err}"))?;
            let reader = BufReader::new(resp.into_reader());
            let mut full = String::new();
            for line in reader.lines() {
                let line = line.map_err(|err| format!("Stream read error: {err}"))?;
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if trimmed == "data: [DONE]" {
                    break;
                }
                if let Some(chunk) = parse_openai_sse_line(trimmed)? {
                    if !chunk.is_empty() {
                        full.push_str(&chunk);
                        on_chunk(&chunk);
                    }
                }
            }
            if full.trim().is_empty() {
                return Err("llama-server returned an empty response.".to_string());
            }
            Ok(full)
        }
    }
}

fn resolve_model_name(settings: &LocalAiSettings) -> Result<String, String> {
    let trimmed = settings.model.trim();
    if !trimmed.is_empty() {
        return Ok(trimmed.to_string());
    }
    let discovered = probe_local_models(settings)?;
    discovered.into_iter().next().ok_or_else(|| {
        "No local models installed. Run `ollama pull llama3.2:3b` or set a model in Settings → Sync & AI."
            .to_string()
    })
}

fn build_prompt_messages(
    page_title: &str,
    page_url: &str,
    page_text: &str,
    history: &[ChatMessage],
    max_context_chars: usize,
) -> Vec<Value> {
    let context_block = if page_text.trim().is_empty() {
        "No active webpage content was provided. Answer the user's question directly and concisely."
            .to_string()
    } else {
        let clipped = truncate_page_context(page_text, max_context_chars);
        format!(
            "You are Pane Local AI running 100% locally on the user's computer.\nUse the following active page content to answer concisely and accurately:\nTitle: {page_title}\nURL: {page_url}\nContent:\n{clipped}"
        )
    };
    let mut out = vec![json!({
        "role": "system",
        "content": context_block,
    })];
    for msg in history {
        out.push(json!({
            "role": msg.role,
            "content": msg.content,
        }));
    }
    out
}

pub fn parse_ollama_tags_json(raw: &str) -> Result<Vec<String>, String> {
    let val: Value =
        serde_json::from_str(raw).map_err(|err| format!("Invalid Ollama tags JSON: {err}"))?;
    let models = val
        .get("models")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|m| m.get("name").and_then(Value::as_str).map(str::to_string))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Ok(models)
}

pub fn parse_ollama_stream_line(line: &str) -> Result<Option<(String, bool)>, String> {
    let val: Value =
        serde_json::from_str(line).map_err(|err| format!("Invalid Ollama chunk JSON: {err}"))?;
    if let Some(err) = val.get("error").and_then(Value::as_str) {
        return Err(err.to_string());
    }
    let chunk = val
        .get("message")
        .and_then(|m| m.get("content"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let done = val.get("done").and_then(Value::as_bool).unwrap_or(false);
    Ok(Some((chunk, done)))
}

pub fn parse_openai_models_json(raw: &str) -> Result<Vec<String>, String> {
    let val: Value =
        serde_json::from_str(raw).map_err(|err| format!("Invalid /v1/models JSON: {err}"))?;
    let models = val
        .get("data")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|m| m.get("id").and_then(Value::as_str).map(str::to_string))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Ok(models)
}

pub fn parse_openai_sse_line(line: &str) -> Result<Option<String>, String> {
    let payload = line.strip_prefix("data:").unwrap_or(line).trim();
    if payload.is_empty() || payload == "[DONE]" {
        return Ok(None);
    }
    let val: Value =
        serde_json::from_str(payload).map_err(|err| format!("Invalid SSE JSON chunk: {err}"))?;
    if let Some(err) = val
        .get("error")
        .and_then(|e| e.get("message"))
        .and_then(Value::as_str)
    {
        return Err(err.to_string());
    }
    let delta = val
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("delta"))
        .and_then(|d| d.get("content"))
        .and_then(Value::as_str);
    let fallback_msg = val
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(Value::as_str);
    Ok(delta.or(fallback_msg).map(str::to_string))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_validator_rejects_remote_hosts_and_https() {
        assert_eq!(
            validate_local_ai_endpoint("http://127.0.0.1:11434/").unwrap(),
            "http://127.0.0.1:11434"
        );
        assert_eq!(
            validate_local_ai_endpoint("http://localhost:8080").unwrap(),
            "http://localhost:8080"
        );
        assert!(validate_local_ai_endpoint("https://api.openai.com").is_err());
        assert!(validate_local_ai_endpoint("http://192.168.1.50:11434").is_err());
        assert!(validate_local_ai_endpoint("").is_err());
    }

    #[test]
    fn parses_ollama_and_llama_server_responses() {
        let tags = r#"{"models":[{"name":"llama3.2:3b"},{"name":"qwen2.5:7b"}]}"#;
        assert_eq!(
            parse_ollama_tags_json(tags).unwrap(),
            vec!["llama3.2:3b", "qwen2.5:7b"]
        );
        let chunk = r#"{"message":{"role":"assistant","content":"Hello "},"done":false}"#;
        assert_eq!(
            parse_ollama_stream_line(chunk).unwrap(),
            Some(("Hello ".to_string(), false))
        );

        let models = r#"{"data":[{"id":"qwen2.5-coder.gguf"}]}"#;
        assert_eq!(
            parse_openai_models_json(models).unwrap(),
            vec!["qwen2.5-coder.gguf"]
        );
        let sse = r#"data: {"choices":[{"delta":{"content":"world"}}]}"#;
        assert_eq!(
            parse_openai_sse_line(sse).unwrap(),
            Some("world".to_string())
        );
    }

    #[test]
    fn truncates_page_context_cleanly() {
        let huge = "a".repeat(2_000);
        let clipped = truncate_page_context(&huge, 600);
        assert!(clipped.contains("[truncated for local model context]"));
        assert!(clipped.len() < 700);
    }
}
