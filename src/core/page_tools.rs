use std::collections::HashSet;

use crate::core::address::normalized_host;

/// Clean-room Dusk forced dark web stylesheet injected into WebKit `UserContentManager`.
/// Double-inverts raster media, video, SVGs, and canvases so images remain natural.
pub const DUSK_USER_CSS: &str = r#"
:root {
    color-scheme: dark !important;
}
html {
    background-color: #111317 !important;
    filter: invert(0.92) hue-rotate(180deg) contrast(0.96) !important;
}
img,
video,
picture,
canvas,
svg,
iframe,
[style*="background-image"] {
    filter: invert(1) hue-rotate(180deg) !important;
}
picture img,
svg svg,
video img {
    filter: none !important;
}
"#;

/// Clean-room Reader Mode toggle script. Saves original DOM state in `window.__paneReaderBackup`
/// and cleanly restores it when invoked a second time without forcing a network reload.
pub const READER_MODE_TOGGLE_JS: &str = r#"(function() {
    const STYLE_ID = "__pane_reader_style";
    const SHELL_ID = "__pane_reader_shell";
    if (window.__paneReaderBackup) {
        const backup = window.__paneReaderBackup;
        const existingStyle = document.getElementById(STYLE_ID);
        if (existingStyle) existingStyle.remove();
        document.body.innerHTML = backup.bodyHtml;
        document.body.className = backup.bodyClass;
        document.body.setAttribute("style", backup.bodyStyle || "");
        window.scrollTo(0, backup.scrollY || 0);
        delete window.__paneReaderBackup;
        return false;
    }

    const body = document.body;
    if (!body) return false;

    function scoreNode(el) {
        const tag = (el.tagName || "").toLowerCase();
        if (["script","style","noscript","nav","aside","footer","header","form"].includes(tag)) return -1;
        const cls = ((el.className || "") + " " + (el.id || "")).toLowerCase();
        if (/\b(sidebar|nav|menu|footer|header|comment|promo|ad-|banner)\b/.test(cls)) return -1;
        const text = (el.innerText || "").trim();
        if (text.length < 180) return 0;
        const pCount = el.querySelectorAll("p").length;
        return text.length + pCount * 80;
    }

    let candidate = document.querySelector("article")
        || document.querySelector("main")
        || document.querySelector("[role='main']");
    if (!candidate || scoreNode(candidate) < 200) {
        let best = body;
        let bestScore = 0;
        for (const el of document.querySelectorAll("section, div, main, article")) {
            const s = scoreNode(el);
            if (s > bestScore) {
                bestScore = s;
                best = el;
            }
        }
        candidate = best;
    }

    const clone = candidate.cloneNode(true);
    for (const junk of clone.querySelectorAll("script, style, noscript, iframe, nav, aside, form, button, [role='navigation'], [aria-hidden='true']")) {
        junk.remove();
    }
    for (const el of clone.querySelectorAll("[style]")) {
        el.removeAttribute("style");
    }

    const rawText = (clone.innerText || "").trim();
    const words = rawText ? rawText.split(/\s+/).length : 0;
    const minutes = Math.max(1, Math.round(words / 220));
    const title = (document.querySelector("h1")?.innerText || document.title || location.hostname).trim();
    const host = location.hostname || "Article";

    window.__paneReaderBackup = {
        bodyHtml: body.innerHTML,
        bodyClass: body.className,
        bodyStyle: body.getAttribute("style") || "",
        scrollY: window.scrollY
    };

    const style = document.createElement("style");
    style.id = STYLE_ID;
    style.textContent = `
        html, body {
            margin: 0 !important;
            padding: 0 !important;
            background: #faf8f4 !important;
            color: #1f2328 !important;
            font-family: Georgia, "Noto Serif", serif !important;
        }
        #${SHELL_ID}[data-theme="dark"] {
            background: #14171c !important;
            color: #e6edf3 !important;
        }
        #${SHELL_ID}[data-theme="sepia"] {
            background: #f4ecd8 !important;
            color: #3d3222 !important;
        }
        #${SHELL_ID} {
            min-height: 100vh;
            padding: 32px 24px 72px;
            box-sizing: border-box;
        }
        #${SHELL_ID} .pane-reader-bar {
            max-width: 68ch;
            margin: 0 auto 28px;
            display: flex;
            flex-wrap: wrap;
            gap: 8px;
            align-items: center;
            justify-content: space-between;
            font-family: system-ui, -apple-system, sans-serif;
            font-size: 13px;
            opacity: 0.85;
            border-bottom: 1px solid rgba(127,127,127,0.22);
            padding-bottom: 12px;
        }
        #${SHELL_ID} .pane-reader-controls {
            display: flex;
            gap: 6px;
            align-items: center;
        }
        #${SHELL_ID} button {
            border: 1px solid rgba(127,127,127,0.32);
            background: transparent;
            color: inherit;
            border-radius: 6px;
            padding: 4px 10px;
            cursor: pointer;
            font-size: 12px;
        }
        #${SHELL_ID} article.pane-reader-body {
            max-width: 68ch;
            margin: 0 auto;
            font-size: var(--pane-reader-size, 19px);
            line-height: 1.72;
        }
        #${SHELL_ID}[data-font="sans"] article.pane-reader-body {
            font-family: system-ui, -apple-system, sans-serif;
        }
        #${SHELL_ID} h1.pane-reader-title {
            font-size: 2em;
            line-height: 1.24;
            margin: 0 0 8px;
        }
        #${SHELL_ID} .pane-reader-meta {
            font-family: system-ui, -apple-system, sans-serif;
            font-size: 13px;
            opacity: 0.65;
            margin-bottom: 28px;
        }
        #${SHELL_ID} img, #${SHELL_ID} figure {
            max-width: 100%;
            height: auto;
            border-radius: 8px;
        }
        #${SHELL_ID} pre, #${SHELL_ID} code {
            font-family: monospace;
            background: rgba(127,127,127,0.12);
            border-radius: 4px;
            padding: 2px 5px;
        }
        #${SHELL_ID} pre {
            padding: 12px;
            overflow-x: auto;
        }
        #${SHELL_ID} blockquote {
            border-left: 3px solid rgba(127,127,127,0.45);
            margin: 16px 0;
            padding: 4px 16px;
            opacity: 0.9;
        }
    `;
    document.head.appendChild(style);

    const prefersDark = window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches;
    const shell = document.createElement("div");
    shell.id = SHELL_ID;
    shell.setAttribute("data-theme", prefersDark ? "dark" : "light");
    shell.setAttribute("data-font", "serif");

    const bar = document.createElement("div");
    bar.className = "pane-reader-bar";
    const info = document.createElement("span");
    info.textContent = host + " · " + minutes + " min read";
    const controls = document.createElement("div");
    controls.className = "pane-reader-controls";

    let sizePx = 19;
    function addBtn(label, handler) {
        const b = document.createElement("button");
        b.type = "button";
        b.textContent = label;
        b.addEventListener("click", handler);
        controls.appendChild(b);
    }
    addBtn("A-", () => { sizePx = Math.max(14, sizePx - 2); shell.style.setProperty("--pane-reader-size", sizePx + "px"); });
    addBtn("A+", () => { sizePx = Math.min(28, sizePx + 2); shell.style.setProperty("--pane-reader-size", sizePx + "px"); });
    addBtn("Serif / Sans", () => {
        shell.setAttribute("data-font", shell.getAttribute("data-font") === "serif" ? "sans" : "serif");
    });
    addBtn("Light / Sepia / Dark", () => {
        const order = ["light", "sepia", "dark"];
        const cur = shell.getAttribute("data-theme") || "light";
        shell.setAttribute("data-theme", order[(order.indexOf(cur) + 1) % order.length]);
    });
    addBtn("Exit", () => {
        const b = window.__paneReaderBackup;
        if (!b) return;
        const st = document.getElementById(STYLE_ID);
        if (st) st.remove();
        document.body.innerHTML = b.bodyHtml;
        document.body.className = b.bodyClass;
        document.body.setAttribute("style", b.bodyStyle || "");
        window.scrollTo(0, b.scrollY || 0);
        delete window.__paneReaderBackup;
    });

    bar.appendChild(info);
    bar.appendChild(controls);

    const article = document.createElement("article");
    article.className = "pane-reader-body";
    const h1 = document.createElement("h1");
    h1.className = "pane-reader-title";
    h1.textContent = title;
    const meta = document.createElement("div");
    meta.className = "pane-reader-meta";
    meta.textContent = words + " words · " + minutes + " min read";

    article.appendChild(h1);
    article.appendChild(meta);
    article.appendChild(clone);
    shell.appendChild(bar);
    shell.appendChild(article);

    body.className = "";
    body.setAttribute("style", "");
    body.innerHTML = "";
    body.appendChild(shell);
    window.scrollTo(0, 0);
    return true;
})();"#;

pub fn is_dusk_active_for_host(dusk_enabled: bool, excluded_hosts: &[String], url: &str) -> bool {
    if !dusk_enabled {
        return false;
    }
    let Some(host) = normalized_host(url).map(|h| h.trim_end_matches('.').to_string()) else {
        return false;
    };
    let excluded: HashSet<String> = excluded_hosts
        .iter()
        .filter_map(|item| normalize_excluded_host(item))
        .collect();
    !excluded.contains(&host)
}

fn normalize_excluded_host(raw: &str) -> Option<String> {
    if let Some(host) = normalized_host(raw) {
        let trimmed = host.trim_end_matches('.');
        return (!trimmed.is_empty()).then(|| trimmed.to_string());
    }
    let host = raw.trim().trim_end_matches('.').to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    (!host.is_empty() && !host.contains('/') && !host.chars().any(char::is_whitespace))
        .then(|| host.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dusk_host_exclusion_normalizes_www_and_trailing_dots() {
        let excluded = vec!["www.Example.com.".to_string()];
        assert!(is_dusk_active_for_host(
            true,
            &excluded,
            "https://docs.rs/gtk4"
        ));
        assert!(!is_dusk_active_for_host(
            true,
            &excluded,
            "https://example.com/page"
        ));
        assert!(!is_dusk_active_for_host(false, &[], "https://docs.rs/gtk4"));
        assert!(!is_dusk_active_for_host(true, &[], "pane://settings"));
    }

    #[test]
    fn dusk_css_and_reader_script_contain_expected_markers() {
        assert!(DUSK_USER_CSS.contains("color-scheme: dark"));
        assert!(DUSK_USER_CSS.contains("picture img"));
        assert!(READER_MODE_TOGGLE_JS.contains("__paneReaderBackup"));
        assert!(READER_MODE_TOGGLE_JS.contains("__pane_reader_shell"));
    }
}
