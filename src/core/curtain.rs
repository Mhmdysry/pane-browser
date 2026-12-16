use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::address::normalized_host;
use crate::core::session::data_dir;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct CurtainStore {
    pub rules_by_host: BTreeMap<String, Vec<String>>,
}

fn normalize_curtain_host(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.contains("://") {
        normalized_host(trimmed)
    } else {
        normalized_host(&format!("https://{trimmed}"))
    }
}

impl CurtainStore {
    pub fn store_path() -> PathBuf {
        data_dir().join("curtain_rules.json")
    }

    pub fn load(path: &Path) -> Self {
        match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(err) => {
                eprintln!("pane: failed to read curtain rules: {err}");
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

    pub fn add_rule(&mut self, host: &str, raw_selector: &str) -> bool {
        let Some(host) = normalize_curtain_host(host) else {
            return false;
        };
        let Some(selector) = sanitize_selector(raw_selector) else {
            return false;
        };
        let entry = self.rules_by_host.entry(host).or_default();
        if entry.contains(&selector) {
            return false;
        }
        entry.push(selector);
        true
    }

    pub fn undo_last(&mut self, host: &str) -> Option<String> {
        let host = normalize_curtain_host(host)?;
        let entry = self.rules_by_host.get_mut(&host)?;
        let popped = entry.pop();
        if entry.is_empty() {
            self.rules_by_host.remove(&host);
        }
        popped
    }

    pub fn remove_rule(&mut self, host: &str, selector: &str) -> bool {
        let Some(host) = normalize_curtain_host(host) else {
            return false;
        };
        let Some(entry) = self.rules_by_host.get_mut(&host) else {
            return false;
        };
        let before = entry.len();
        entry.retain(|item| item != selector);
        let removed = entry.len() != before;
        if entry.is_empty() {
            self.rules_by_host.remove(&host);
        }
        removed
    }

    pub fn clear_host(&mut self, host: &str) -> bool {
        let Some(host) = normalize_curtain_host(host) else {
            return false;
        };
        self.rules_by_host.remove(&host).is_some()
    }

    pub fn rules_for_host(&self, host: &str) -> &[String] {
        normalize_curtain_host(host)
            .and_then(|key| self.rules_by_host.get(&key).map(Vec::as_slice))
            .unwrap_or(&[])
    }

    pub fn build_css_for_url(&self, url: &str) -> Option<String> {
        let host = normalize_curtain_host(url)?;
        let rules = self.rules_by_host.get(&host)?;
        if rules.is_empty() {
            return None;
        }
        Some(format!(
            "{} {{\n  display: none !important;\n  visibility: hidden !important;\n}}\n",
            rules.join(",\n")
        ))
    }
}

pub fn sanitize_selector(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 400 {
        return None;
    }
    if trimmed.contains('{')
        || trimmed.contains('}')
        || trimmed.contains('@')
        || trimmed.contains('<')
        || trimmed.contains('\n')
        || trimmed.contains('\r')
        || trimmed.contains(';')
        || trimmed.starts_with('>')
        || trimmed.ends_with('>')
    {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if matches!(lower.as_str(), "html" | "body" | "head" | "*") {
        return None;
    }
    Some(trimmed.to_string())
}

/// Clean-room Safari "Hide Distracting Items" interactive element picker.
pub fn build_curtain_picker_js(initial_count: usize) -> String {
    format!(
        r###"(function() {{
    if (window.__paneCurtainController) {{
        window.__paneCurtainController.stop();
        return;
    }}

    const hiddenStack = [];
    let persistedCount = {initial_count};

    const overlay = document.createElement("div");
    overlay.id = "__pane-curtain-highlight";
    overlay.style.cssText = "position:fixed;pointer-events:none;z-index:2147483646;border:2px solid #5b9dff;background:rgba(91,157,255,0.16);border-radius:8px;transition:all 90ms ease-out;display:none;";

    const pill = document.createElement("div");
    pill.id = "__pane-curtain-pill";
    pill.style.cssText = "position:fixed;bottom:22px;left:50%;transform:translateX(-50%);z-index:2147483647;display:flex;align-items:center;gap:10px;padding:8px 14px;border-radius:999px;background:rgba(20,22,28,0.92);color:#f3f5fa;font:500 13px/1.2 -apple-system,BlinkMacSystemFont,Cantarell,sans-serif;box-shadow:0 10px 30px rgba(0,0,0,0.42);border:1px solid rgba(255,255,255,0.14);backdrop-filter:blur(12px);";

    const label = document.createElement("span");
    label.style.cssText = "margin-right:4px;opacity:0.92;";

    function makeBtn(text, primary) {{
        const btn = document.createElement("button");
        btn.type = "button";
        btn.textContent = text;
        btn.style.cssText = primary
            ? "border:none;border-radius:999px;padding:5px 12px;background:#5b9dff;color:#ffffff;font:600 12px/1.2 inherit;cursor:pointer;"
            : "border:1px solid rgba(255,255,255,0.16);border-radius:999px;padding:5px 10px;background:rgba(255,255,255,0.08);color:#f3f5fa;font:500 12px/1.2 inherit;cursor:pointer;";
        return btn;
    }}

    const undoBtn = makeBtn("Undo", false);
    const resetBtn = makeBtn("Reset Site", false);
    const doneBtn = makeBtn("Done", true);

    function syncLabel() {{
        const total = persistedCount + hiddenStack.length;
        label.textContent = total > 0
            ? ("Click items to hide · " + total + " hidden")
            : "Click any distracting element to hide";
        undoBtn.style.opacity = hiddenStack.length > 0 ? "1" : "0.45";
        undoBtn.disabled = hiddenStack.length === 0;
        resetBtn.style.display = total > 0 ? "" : "none";
    }}
    syncLabel();

    pill.appendChild(label);
    pill.appendChild(undoBtn);
    pill.appendChild(resetBtn);
    pill.appendChild(doneBtn);

    function postCurtain(payload) {{
        try {{
            window.webkit?.messageHandlers?.paneCurtain?.postMessage(JSON.stringify(payload));
        }} catch (_) {{}}
    }}

    function uniqueClassSelector(el) {{
        if (!el.classList || el.classList.length === 0) return null;
        for (const cls of el.classList) {{
            if (!cls || cls.length > 48 || /[:\[\]\/]/.test(cls)) continue;
            const sel = el.tagName.toLowerCase() + "." + CSS.escape(cls);
            try {{
                if (document.querySelectorAll(sel).length === 1) return sel;
            }} catch (_) {{}}
        }}
        return null;
    }}

    function computeSelector(el) {{
        if (!el || el === document.documentElement || el === document.body) return null;
        if (el.id && /^[A-Za-z_][A-Za-z0-9_-]*$/.test(el.id)) {{
            const idSel = "#" + CSS.escape(el.id);
            try {{
                if (document.querySelectorAll(idSel).length === 1) return idSel;
            }} catch (_) {{}}
        }}
        if (uniqueClassSelector(el)) return uniqueClassSelector(el);

        const parts = [];
        let cur = el;
        while (cur && cur.nodeType === 1 && cur !== document.body && cur !== document.documentElement && parts.length < 5) {{
            let tag = cur.tagName.toLowerCase();
            if (cur.id && /^[A-Za-z_][A-Za-z0-9_-]*$/.test(cur.id)) {{
                parts.unshift("#" + CSS.escape(cur.id));
                break;
            }}
            let siblingIndex = 1;
            let sib = cur.previousElementSibling;
            while (sib) {{
                if (sib.tagName === cur.tagName) siblingIndex++;
                sib = sib.previousElementSibling;
            }}
            const parent = cur.parentElement;
            const sameTagCount = parent ? Array.from(parent.children).filter(c => c.tagName === cur.tagName).length : 1;
            if (sameTagCount > 1) {{
                parts.unshift(tag + ":nth-of-type(" + siblingIndex + ")");
            }} else {{
                parts.unshift(tag);
            }}
            cur = parent;
        }}
        return parts.length ? parts.join(" > ") : null;
    }}

    function isUiElement(target) {{
        return !target || target === pill || pill.contains(target) || target === overlay || target === document.documentElement || target === document.body;
    }}

    function onMove(ev) {{
        const el = document.elementFromPoint(ev.clientX, ev.clientY);
        if (isUiElement(el)) {{
            overlay.style.display = "none";
            return;
        }}
        const rect = el.getBoundingClientRect();
        if (rect.width < 2 || rect.height < 2) {{
            overlay.style.display = "none";
            return;
        }}
        overlay.style.display = "block";
        overlay.style.left = rect.left + "px";
        overlay.style.top = rect.top + "px";
        overlay.style.width = rect.width + "px";
        overlay.style.height = rect.height + "px";
    }}

    function onClick(ev) {{
        const target = ev.target;
        if (pill.contains(target)) return;
        ev.preventDefault();
        ev.stopPropagation();
        if (isUiElement(target)) return;
        const selector = computeSelector(target);
        if (!selector) return;

        const prevTransition = target.style.transition;
        const prevOpacity = target.style.opacity;
        const prevDisplay = target.style.display;
        target.style.transition = "opacity 180ms ease-out";
        target.style.opacity = "0";
        overlay.style.display = "none";
        setTimeout(() => {{ target.style.display = "none"; }}, 180);

        hiddenStack.push({{ target, selector, prevTransition, prevOpacity, prevDisplay }});
        syncLabel();
        postCurtain({{ action: "hide", selector }});
    }}

    function onKeyDown(ev) {{
        if (ev.key === "Escape") {{
            ev.preventDefault();
            stop();
        }}
    }}

    undoBtn.addEventListener("click", (ev) => {{
        ev.stopPropagation();
        const entry = hiddenStack.pop();
        if (!entry) return;
        entry.target.style.display = entry.prevDisplay;
        entry.target.style.opacity = entry.prevOpacity;
        entry.target.style.transition = entry.prevTransition;
        syncLabel();
        postCurtain({{ action: "undo" }});
    }});

    resetBtn.addEventListener("click", (ev) => {{
        ev.stopPropagation();
        while (hiddenStack.length > 0) {{
            const entry = hiddenStack.pop();
            entry.target.style.display = entry.prevDisplay;
            entry.target.style.opacity = entry.prevOpacity;
            entry.target.style.transition = entry.prevTransition;
        }}
        persistedCount = 0;
        syncLabel();
        postCurtain({{ action: "clear" }});
    }});

    doneBtn.addEventListener("click", (ev) => {{
        ev.stopPropagation();
        stop();
    }});

    function stop() {{
        document.removeEventListener("mousemove", onMove, true);
        document.removeEventListener("click", onClick, true);
        document.removeEventListener("keydown", onKeyDown, true);
        overlay.remove();
        pill.remove();
        delete window.__paneCurtainController;
        postCurtain({{ action: "done" }});
    }}

    window.__paneCurtainController = {{ stop }};
    document.documentElement.appendChild(overlay);
    document.documentElement.appendChild(pill);
    document.addEventListener("mousemove", onMove, true);
    document.addEventListener("click", onClick, true);
    document.addEventListener("keydown", onKeyDown, true);
}})();"###,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn validates_and_persists_per_host_curtain_rules() {
        let dir = std::env::temp_dir().join(format!("pane-curtain-{}", Uuid::new_v4()));
        let path = dir.join("curtain_rules.json");
        let mut store = CurtainStore::default();

        assert!(store.add_rule("https://news.example.com/article", "div.cookie-banner"));
        assert!(!store.add_rule("news.example.com", "div.cookie-banner"));
        assert!(!store.add_rule("news.example.com", "body"));
        assert!(!store.add_rule("news.example.com", "div { display: block; }"));

        store.save(&path).expect("save should work");
        let mut reloaded = CurtainStore::load(&path);
        assert_eq!(
            reloaded.rules_for_host("NEWS.EXAMPLE.COM"),
            ["div.cookie-banner"]
        );
        let css = reloaded
            .build_css_for_url("https://news.example.com/other")
            .expect("css should be produced");
        assert!(css.contains("div.cookie-banner"));
        assert!(css.contains("display: none !important;"));

        assert_eq!(
            reloaded.undo_last("news.example.com"),
            Some("div.cookie-banner".to_string())
        );
        assert!(reloaded.rules_for_host("news.example.com").is_empty());
        let _ = fs::remove_dir_all(dir);
    }
}
