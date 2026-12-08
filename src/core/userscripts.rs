use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use url::Url;
use uuid::Uuid;

use crate::core::session::data_dir;

pub const DEFAULT_SCRIPT_TEMPLATE: &str = r#"// ==UserScript==
// @name        My Custom Script
// @namespace   pane.local
// @version     0.1.0
// @description Clean-room example script for Pane Browser.
// @match       https://example.com/*
// @grant       GM_addStyle
// @run-at      document-end
// ==/UserScript==

GM_addStyle("body { scroll-behavior: smooth; }");
"#;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ScriptRunAt {
    DocumentStart,
    #[default]
    DocumentEnd,
    DocumentIdle,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Userscript {
    pub id: Uuid,
    pub name: String,
    pub namespace: String,
    pub version: String,
    pub description: String,
    pub matches: Vec<String>,
    pub excludes: Vec<String>,
    pub grants: Vec<String>,
    #[serde(default)]
    pub run_at: ScriptRunAt,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub code: String,
    #[serde(default)]
    pub updated_at: u64,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParsedMetadata {
    pub name: String,
    pub namespace: String,
    pub version: String,
    pub description: String,
    pub matches: Vec<String>,
    pub excludes: Vec<String>,
    pub grants: Vec<String>,
    pub run_at: ScriptRunAt,
    pub update_url: Option<String>,
}

pub fn parse_userscript_metadata(code: &str) -> ParsedMetadata {
    let mut meta = ParsedMetadata {
        name: "Untitled Script".to_string(),
        namespace: "pane.local".to_string(),
        version: "0.1.0".to_string(),
        ..Default::default()
    };
    let mut in_block = false;
    for raw in code.lines() {
        let line = raw.trim();
        if line.contains("==UserScript==") {
            in_block = true;
            continue;
        }
        if line.contains("==/UserScript==") {
            break;
        }
        if !in_block {
            continue;
        }
        let cleaned = line.trim_start_matches("//").trim();
        if !cleaned.starts_with('@') {
            continue;
        }
        let mut parts = cleaned.splitn(2, char::is_whitespace);
        let key = parts.next().unwrap_or("");
        let val = parts.next().unwrap_or("").trim();
        if val.is_empty() {
            continue;
        }
        match key {
            "@name" => meta.name = val.to_string(),
            "@namespace" => meta.namespace = val.to_string(),
            "@version" => meta.version = val.to_string(),
            "@description" => meta.description = val.to_string(),
            "@match" | "@include" => meta.matches.push(val.to_string()),
            "@exclude" => meta.excludes.push(val.to_string()),
            "@grant" => {
                if val != "none" {
                    meta.grants.push(val.to_string());
                }
            }
            "@run-at" => {
                meta.run_at = match val {
                    "document-start" => ScriptRunAt::DocumentStart,
                    "document-idle" => ScriptRunAt::DocumentIdle,
                    _ => ScriptRunAt::DocumentEnd,
                };
            }
            "@updateURL" | "@downloadURL" => {
                if meta.update_url.is_none() {
                    meta.update_url = Some(val.to_string());
                }
            }
            _ => {}
        }
    }
    meta
}

impl Userscript {
    pub fn from_code(code: String, source_url: Option<String>) -> Self {
        let meta = parse_userscript_metadata(&code);
        Self {
            id: Uuid::new_v4(),
            name: meta.name,
            namespace: meta.namespace,
            version: meta.version,
            description: meta.description,
            matches: meta.matches,
            excludes: meta.excludes,
            grants: meta.grants,
            run_at: meta.run_at,
            source_url: source_url.or(meta.update_url),
            enabled: true,
            code,
            updated_at: unix_now(),
        }
    }

    pub fn update_code(&mut self, code: String) {
        let meta = parse_userscript_metadata(&code);
        self.name = meta.name;
        self.namespace = meta.namespace;
        self.version = meta.version;
        self.description = meta.description;
        self.matches = meta.matches;
        self.excludes = meta.excludes;
        self.grants = meta.grants;
        self.run_at = meta.run_at;
        if let Some(url) = meta.update_url {
            self.source_url = Some(url);
        }
        self.code = code;
        self.updated_at = unix_now();
    }

    #[cfg(test)]
    pub fn matches_url(&self, url: &str) -> bool {
        if !self.enabled || self.matches.is_empty() {
            return false;
        }
        if self.excludes.iter().any(|p| matches_pattern(p, url)) {
            return false;
        }
        self.matches.iter().any(|p| matches_pattern(p, url))
    }

    pub fn wrap_with_gm_bridge(&self) -> String {
        let info_json = serde_json::json!({
            "script": {
                "name": self.name,
                "namespace": self.namespace,
                "version": self.version,
                "description": self.description,
            }
        });
        let storage_prefix = format!("__pane_gm_{}_", self.id);
        let match_patterns = serde_json::to_string(&self.matches).unwrap_or_else(|_| "[]".into());
        let exclude_patterns =
            serde_json::to_string(&self.excludes).unwrap_or_else(|_| "[]".into());
        format!(
            r#"(function() {{
    function __paneWildcard(pat, str) {{
        if (pat === "<all_urls>") return /^https?:\/\//i.test(str);
        const esc = pat.replace(/[.+?^${{}}()|[\]\\]/g, "\\$&").replace(/\*/g, ".*");
        try {{ return new RegExp("^" + esc + "$").test(str); }} catch (_) {{ return false; }}
    }}
    const __matches = {match_patterns};
    const __excludes = {exclude_patterns};
    const __href = location.href;
    if (!__matches.some(p => __paneWildcard(p, __href))) return;
    if (__excludes.some(p => __paneWildcard(p, __href))) return;

    const GM_info = {info_json};
    const __prefix = {storage_prefix:?};
    function GM_addStyle(css) {{
        const s = document.createElement("style");
        s.textContent = css;
        (document.head || document.documentElement).appendChild(s);
        return s;
    }}
    function GM_getValue(k, def) {{
        try {{
            const raw = localStorage.getItem(__prefix + k);
            return raw === null ? def : JSON.parse(raw);
        }} catch (_) {{ return def; }}
    }}
    function GM_setValue(k, v) {{
        try {{ localStorage.setItem(__prefix + k, JSON.stringify(v)); }} catch (_) {{}}
    }}
    function GM_deleteValue(k) {{
        try {{ localStorage.removeItem(__prefix + k); }} catch (_) {{}}
    }}
    function GM_listValues() {{
        const keys = [];
        try {{
            for (let i = 0; i < localStorage.length; i++) {{
                const k = localStorage.key(i);
                if (k && k.startsWith(__prefix)) keys.push(k.slice(__prefix.length));
            }}
        }} catch (_) {{}}
        return keys;
    }}
    function GM_openInTab(url) {{
        try {{
            window.webkit?.messageHandlers?.paneGm?.postMessage(JSON.stringify({{
                action: "open_tab",
                url: url
            }}));
        }} catch (_) {{}}
    }}
    function GM_xmlhttpRequest(details) {{
        const reqId = Math.random().toString(36).slice(2);
        window.__paneGmCallbacks = window.__paneGmCallbacks || {{}};
        window.__paneGmCallbacks[reqId] = details;
        try {{
            window.webkit?.messageHandlers?.paneGm?.postMessage(JSON.stringify({{
                action: "xhr",
                id: reqId,
                method: details.method || "GET",
                url: details.url,
                headers: details.headers || {{}},
                data: details.data || null
            }}));
        }} catch (err) {{
            if (details.onerror) details.onerror({{ error: String(err) }});
        }}
    }}
    const GM = {{
        info: GM_info,
        addStyle: async (c) => GM_addStyle(c),
        getValue: async (k, d) => GM_getValue(k, d),
        setValue: async (k, v) => GM_setValue(k, v),
        deleteValue: async (k) => GM_deleteValue(k),
        listValues: async () => GM_listValues(),
        openInTab: async (u) => GM_openInTab(u),
        xmlHttpRequest: GM_xmlhttpRequest
    }};
    {code}
}})();"#,
            code = self.code
        )
    }
}

#[cfg(test)]
pub fn matches_pattern(pattern: &str, url: &str) -> bool {
    let pattern = pattern.trim();
    let Ok(parsed_url) = Url::parse(url) else {
        return false;
    };
    if !matches!(parsed_url.scheme(), "http" | "https") {
        return false;
    }
    if pattern == "<all_urls>" {
        return true;
    }
    let Some((pat_scheme, rest)) = pattern.split_once("://") else {
        return wildcard_match(pattern, url);
    };
    if pat_scheme != "*" && !pat_scheme.eq_ignore_ascii_case(parsed_url.scheme()) {
        return false;
    }
    let (pat_host, pat_path) = match rest.split_once('/') {
        Some((h, p)) => (h, format!("/{p}")),
        None => (rest, "/*".to_string()),
    };
    let Some(url_host) = parsed_url.host_str() else {
        return false;
    };
    let host_ok = if pat_host == "*" {
        true
    } else if let Some(sub) = pat_host.strip_prefix("*.") {
        url_host.eq_ignore_ascii_case(sub)
            || url_host
                .to_ascii_lowercase()
                .ends_with(&format!(".{}", sub.to_ascii_lowercase()))
    } else {
        url_host.eq_ignore_ascii_case(pat_host)
    };
    if !host_ok {
        return false;
    }
    let mut full_path = parsed_url.path().to_string();
    if let Some(q) = parsed_url.query() {
        full_path.push('?');
        full_path.push_str(q);
    }
    wildcard_match(&pat_path, &full_path)
}

#[cfg(test)]
fn wildcard_match(pattern: &str, text: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == text;
    }
    let mut remainder = text;
    for (idx, part) in parts.iter().enumerate() {
        if part.is_empty() {
            continue;
        }
        if idx == 0 && !pattern.starts_with('*') {
            let Some(rest) = remainder.strip_prefix(part) else {
                return false;
            };
            remainder = rest;
        } else if idx + 1 == parts.len() && !pattern.ends_with('*') {
            return remainder.ends_with(part);
        } else {
            let Some(pos) = remainder.find(part) else {
                return false;
            };
            remainder = &remainder[pos + part.len()..];
        }
    }
    true
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct UserscriptStore {
    pub scripts: Vec<Userscript>,
}

impl UserscriptStore {
    pub fn store_path() -> PathBuf {
        data_dir().join("userscripts.json")
    }

    pub fn load(path: &Path) -> Self {
        match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(err) => {
                eprintln!("pane: failed to read userscripts: {err}");
                Self::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let payload = serde_json::to_vec_pretty(self)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, payload)?;
        fs::rename(tmp, path)
    }

    pub fn upsert_from_code(&mut self, source_url: String, code: String) -> Uuid {
        if let Some(existing) = self
            .scripts
            .iter_mut()
            .find(|s| s.source_url.as_deref() == Some(source_url.as_str()))
        {
            existing.update_code(code);
            return existing.id;
        }
        let script = Userscript::from_code(code, Some(source_url));
        let id = script.id;
        self.scripts.push(script);
        id
    }
}

pub fn fetch_script_code(raw_url: &str) -> Result<String, String> {
    let parsed = Url::parse(raw_url.trim()).map_err(|_| "Enter a valid HTTPS script URL.")?;
    if parsed.scheme() != "https" {
        return Err("Remote userscript installs require https://.".to_string());
    }
    let resp = ureq::get(parsed.as_str())
        .call()
        .map_err(|err| format!("Failed to fetch userscript: {err}"))?;
    resp.into_string()
        .map_err(|err| format!("Could not read userscript body: {err}"))
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_metadata_and_matches_wildcard_patterns() {
        let script = Userscript::from_code(
            r#"// ==UserScript==
// @name         GitHub Tweaks
// @namespace    pane.test
// @version      1.2.0
// @match        https://*.github.com/*
// @exclude      https://gist.github.com/*
// @grant        GM_addStyle
// @run-at       document-start
// ==/UserScript==
console.log("hi");"#
                .to_string(),
            None,
        );
        assert_eq!(script.name, "GitHub Tweaks");
        assert_eq!(script.version, "1.2.0");
        assert_eq!(script.run_at, ScriptRunAt::DocumentStart);
        assert!(script.matches_url("https://github.com/Mhmdysry/pane-browser"));
        assert!(script.matches_url("https://docs.github.com/en"));
        assert!(!script.matches_url("https://gist.github.com/user/1"));
        assert!(!script.matches_url("pane://scripts"));
    }

    #[test]
    fn gm_bridge_wraps_script_with_info_and_storage() {
        let script = Userscript::from_code(DEFAULT_SCRIPT_TEMPLATE.to_string(), None);
        let wrapped = script.wrap_with_gm_bridge();
        assert!(wrapped.contains("GM_info"));
        assert!(wrapped.contains("GM_addStyle"));
        assert!(wrapped.contains("GM_xmlhttpRequest"));
    }
}
