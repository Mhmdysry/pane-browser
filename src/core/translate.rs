use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use url::Url;

pub const DEFAULT_LIBRETRANSLATE_URL: &str = "https://libretranslate.com/translate";
pub const SUPPORTED_LANGUAGES: &[(&str, &str)] = &[
    ("en", "English"),
    ("ar", "Arabic"),
    ("es", "Spanish"),
    ("fr", "French"),
    ("de", "German"),
    ("pt", "Portuguese"),
    ("it", "Italian"),
    ("ja", "Japanese"),
    ("zh", "Chinese"),
    ("ko", "Korean"),
    ("ru", "Russian"),
    ("tr", "Turkish"),
];

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TranslationProvider {
    #[default]
    LibreTranslate,
    Google,
    Custom,
}

impl TranslationProvider {
    pub fn all() -> [Self; 3] {
        [Self::LibreTranslate, Self::Google, Self::Custom]
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::LibreTranslate => "LibreTranslate",
            Self::Google => "Google Translate",
            Self::Custom => "Custom API URL",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct TranslationSettings {
    pub provider: TranslationProvider,
    pub libretranslate_url: String,
    pub custom_endpoint_url: String,
    pub default_target_lang: String,
}

impl Default for TranslationSettings {
    fn default() -> Self {
        Self {
            provider: TranslationProvider::LibreTranslate,
            libretranslate_url: DEFAULT_LIBRETRANSLATE_URL.to_string(),
            custom_endpoint_url: String::new(),
            default_target_lang: "en".to_string(),
        }
    }
}

pub fn validate_endpoint_url(raw: &str) -> Result<String, &'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Translation endpoint URL cannot be empty.");
    }
    let parsed = Url::parse(trimmed).map_err(|_| "Enter a valid translation endpoint URL.")?;
    let is_local = matches!(parsed.host_str(), Some("localhost" | "127.0.0.1" | "::1"));
    match parsed.scheme() {
        "https" => Ok(parsed.to_string()),
        "http" if is_local => Ok(parsed.to_string()),
        _ => Err(
            "Remote translation endpoints must use https:// (http:// is allowed for localhost).",
        ),
    }
}

/// JS snippet that collects visible text nodes (excluding scripts/styles/code), stores
/// originals in `window.__paneOriginalTexts`, and returns JSON array of strings.
pub const COLLECT_TEXT_SEGMENTS_JS: &str = r#"(function() {
    if (!window.__paneOriginalTexts) {
        const walker = document.createTreeWalker(document.body || document.documentElement, NodeFilter.SHOW_TEXT, {
            acceptNode(node) {
                if (!node.nodeValue || !node.nodeValue.trim()) return NodeFilter.FILTER_REJECT;
                const parent = node.parentElement;
                if (!parent) return NodeFilter.FILTER_REJECT;
                const tag = parent.tagName.toLowerCase();
                if (["script","style","noscript","code","pre","textarea","input"].includes(tag)) {
                    return NodeFilter.FILTER_REJECT;
                }
                return NodeFilter.FILTER_ACCEPT;
            }
        });
        const nodes = [];
        const originals = [];
        let cur;
        while ((cur = walker.nextNode()) && nodes.length < 320) {
            nodes.push(cur);
            originals.push(cur.nodeValue);
        }
        window.__paneTranslationNodes = nodes;
        window.__paneOriginalTexts = originals;
    }
    return JSON.stringify(window.__paneOriginalTexts);
})();"#;

pub const RESTORE_ORIGINAL_TEXTS_JS: &str = r#"(function() {
    const nodes = window.__paneTranslationNodes;
    const originals = window.__paneOriginalTexts;
    if (!nodes || !originals) return false;
    for (let i = 0; i < Math.min(nodes.length, originals.length); i++) {
        nodes[i].nodeValue = originals[i];
    }
    return true;
})();"#;

pub fn build_apply_translation_js(translated_segments: &[String]) -> String {
    let payload = serde_json::to_string(translated_segments).unwrap_or_else(|_| "[]".to_string());
    format!(
        r#"(function() {{
            const nodes = window.__paneTranslationNodes || [];
            const translated = {payload};
            for (let i = 0; i < Math.min(nodes.length, translated.length); i++) {{
                if (typeof translated[i] === "string" && translated[i].length > 0) {{
                    nodes[i].nodeValue = translated[i];
                }}
            }}
            return true;
        }})();"#
    )
}

pub fn translate_segments(
    settings: &TranslationSettings,
    segments: &[String],
    source_lang: &str,
    target_lang: &str,
) -> Result<Vec<String>, String> {
    if segments.is_empty() {
        return Ok(Vec::new());
    }
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(15))
        .build();

    let mut output = Vec::with_capacity(segments.len());
    // Group segments into bounded batches using a clear delimiter so pages translate quickly.
    const SEP: &str = "\n<<<PANE_SEG>>>\n";
    let mut i = 0;
    while i < segments.len() {
        let mut batch = Vec::new();
        let mut char_len = 0usize;
        while i < segments.len() && batch.len() < 20 && char_len + segments[i].len() < 1800 {
            char_len += segments[i].len() + SEP.len();
            batch.push(segments[i].as_str());
            i += 1;
        }
        if batch.is_empty() {
            batch.push(segments[i].as_str());
            i += 1;
        }
        let joined = batch.join(SEP);
        let translated_joined = match settings.provider {
            TranslationProvider::LibreTranslate => {
                let endpoint =
                    validate_endpoint_url(&settings.libretranslate_url).map_err(str::to_string)?;
                post_json_translate(&agent, &endpoint, &joined, source_lang, target_lang)?
            }
            TranslationProvider::Custom => {
                let endpoint =
                    validate_endpoint_url(&settings.custom_endpoint_url).map_err(str::to_string)?;
                post_json_translate(&agent, &endpoint, &joined, source_lang, target_lang)?
            }
            TranslationProvider::Google => {
                google_translate_text(&agent, &joined, source_lang, target_lang)?
            }
        };
        let parts: Vec<String> = split_translated_segments(&translated_joined, batch.len());
        output.extend(parts);
    }
    Ok(output)
}

fn post_json_translate(
    agent: &ureq::Agent,
    endpoint: &str,
    text: &str,
    source: &str,
    target: &str,
) -> Result<String, String> {
    let body = json!({
        "q": text,
        "source": source,
        "target": target,
        "format": "text"
    });
    let resp = agent
        .post(endpoint)
        .set("Content-Type", "application/json")
        .send_string(&body.to_string())
        .map_err(|err| format!("Translation request failed: {err}"))?;
    let raw = resp
        .into_string()
        .map_err(|err| format!("Could not read translation response: {err}"))?;
    let json: Value = serde_json::from_str(&raw)
        .map_err(|err| format!("Invalid translation JSON response: {err}"))?;
    parse_libretranslate_response(&json)
}

fn google_translate_text(
    agent: &ureq::Agent,
    text: &str,
    source: &str,
    target: &str,
) -> Result<String, String> {
    let mut url = Url::parse("https://translate.googleapis.com/translate_a/single")
        .map_err(|err| err.to_string())?;
    url.query_pairs_mut()
        .append_pair("client", "gtx")
        .append_pair("sl", source)
        .append_pair("tl", target)
        .append_pair("dt", "t")
        .append_pair("q", text);
    let resp = agent
        .get(url.as_str())
        .call()
        .map_err(|err| format!("Google translation failed: {err}"))?;
    let raw = resp
        .into_string()
        .map_err(|err| format!("Could not read Google translation response: {err}"))?;
    let json: Value = serde_json::from_str(&raw)
        .map_err(|err| format!("Invalid Google translation response: {err}"))?;
    parse_google_response(&json)
}

pub fn parse_libretranslate_response(value: &Value) -> Result<String, String> {
    if let Some(text) = value.get("translatedText").and_then(Value::as_str) {
        return Ok(text.to_string());
    }
    if let Some(err) = value.get("error").and_then(Value::as_str) {
        return Err(err.to_string());
    }
    Err("Translation endpoint response missing 'translatedText'.".to_string())
}

pub fn parse_google_response(value: &Value) -> Result<String, String> {
    let sentences = value
        .get(0)
        .and_then(Value::as_array)
        .ok_or_else(|| "Unexpected Google Translate payload.".to_string())?;
    let mut out = String::new();
    for item in sentences {
        if let Some(piece) = item.get(0).and_then(Value::as_str) {
            out.push_str(piece);
        }
    }
    Ok(out)
}

fn split_translated_segments(text: &str, expected_count: usize) -> Vec<String> {
    let mut parts: Vec<String> = text
        .split("<<<PANE_SEG>>>")
        .map(|s| s.trim_matches('\n').to_string())
        .collect();
    if parts.len() == expected_count {
        return parts;
    }
    // Graceful fallback if the translation engine modified sentinel spacing slightly.
    if parts.len() > expected_count {
        parts.truncate(expected_count);
        return parts;
    }
    while parts.len() < expected_count {
        parts.push(String::new());
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_validation_allows_https_and_localhost_only() {
        assert!(validate_endpoint_url("https://libretranslate.com/translate").is_ok());
        assert!(validate_endpoint_url("http://127.0.0.1:5000/translate").is_ok());
        assert!(validate_endpoint_url("http://localhost:5000/translate").is_ok());
        assert!(validate_endpoint_url("http://remote.example/translate").is_err());
        assert!(validate_endpoint_url("").is_err());
    }

    #[test]
    fn parses_libretranslate_and_google_responses() {
        let lt = json!({ "translatedText": "Hola<<<PANE_SEG>>>Mundo" });
        assert_eq!(
            parse_libretranslate_response(&lt).unwrap(),
            "Hola<<<PANE_SEG>>>Mundo"
        );
        assert_eq!(
            split_translated_segments("Hola\n<<<PANE_SEG>>>\nMundo", 2),
            vec!["Hola", "Mundo"]
        );

        let google = json!([[
            ["Bonjour ", "Hello ", null, null, 1],
            ["monde", "world", null, null, 1]
        ]]);
        assert_eq!(parse_google_response(&google).unwrap(), "Bonjour monde");
    }
}
