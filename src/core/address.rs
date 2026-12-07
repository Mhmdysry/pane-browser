use url::Url;

use crate::core::internal_url::InternalRoute;
use crate::core::settings::SearchEngine;

/// Resolves raw user input from the unified address bar into a navigable URL.
///
/// Mirrors Search's one-field behavior:
/// - Explicit `http://`, `https://`, `file://`, or `about:` URLs pass through.
/// - `localhost`, IPv4 addresses, and hostnames containing a dot (without whitespace)
///   are upgraded to `https://` (or `http://` for `localhost` / loopback / `.local`).
/// - Everything else is turned into a search query.
pub fn resolve_input(raw: &str) -> Option<String> {
    resolve_input_with_engine(raw, &SearchEngine::Google)
}

pub fn resolve_input_with_engine(raw: &str, engine: &SearchEngine) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(route) = InternalRoute::parse(trimmed) {
        return Some(route.url().to_string());
    }

    // Explicit supported schemes pass straight through if parseable.
    if let Ok(parsed) = Url::parse(trimmed) {
        match parsed.scheme() {
            "http" | "https" | "file" | "about" => return Some(parsed.to_string()),
            _ => {}
        }
    }

    // No whitespace and looks like a host/IP/localhost -> navigate directly.
    if !trimmed.chars().any(char::is_whitespace) && looks_like_host(trimmed) {
        let scheme = if is_local_target(trimmed) {
            "http"
        } else {
            "https"
        };
        let candidate = format!("{scheme}://{trimmed}");
        if let Ok(parsed) = Url::parse(&candidate) {
            return Some(parsed.to_string());
        }
    }

    let (search_engine, query) = resolve_bang(trimmed).unwrap_or_else(|| (engine.clone(), trimmed));
    search_url(query, &search_engine)
}

/// Extracts a normalized lowercase hostname with leading `www.` stripped,
/// matching Search's `Dusk.host(of:)` / `Shield` per-site host keying.
pub fn normalized_host(raw_url: &str) -> Option<String> {
    let parsed = Url::parse(raw_url).ok()?;
    match parsed.scheme() {
        "http" | "https" => {}
        _ => return None,
    }
    let host = parsed.host_str()?.to_ascii_lowercase();
    if host.is_empty() {
        return None;
    }
    Some(host.strip_prefix("www.").unwrap_or(&host).to_string())
}

/// Short human-friendly label for a tab before a page title arrives.
pub fn fallback_title(raw_url: &str) -> String {
    if raw_url.is_empty() {
        return "New Tab".to_string();
    }
    if let Some(route) = InternalRoute::parse(raw_url) {
        return route.title().to_string();
    }
    if let Some(host) = normalized_host(raw_url) {
        return host;
    }
    raw_url.to_string()
}

fn resolve_bang(input: &str) -> Option<(SearchEngine, &str)> {
    let (keyword, query) = input.split_once(char::is_whitespace)?;
    let engine = match keyword.to_ascii_lowercase().as_str() {
        "!g" => SearchEngine::Google,
        "!ddg" => SearchEngine::DuckDuckGo,
        "!yt" => {
            SearchEngine::Custom("https://www.youtube.com/results?search_query=%s".to_string())
        }
        "!kagi" => SearchEngine::Kagi,
        "!brave" => SearchEngine::Brave,
        "!e" => SearchEngine::Ecosia,
        _ => return None,
    };
    Some((engine, query.trim()))
}

fn search_url(query: &str, engine: &SearchEngine) -> Option<String> {
    let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
    let template = engine.template_url();
    if matches!(engine, SearchEngine::Custom(_)) && !template.contains("%s") {
        return None;
    }
    Some(template.replace("%s", &encoded))
}

fn looks_like_host(input: &str) -> bool {
    let authority = input.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() {
        return false;
    }

    // Strip optional :port for inspection.
    let host_part = if authority.starts_with('[') {
        authority
    } else {
        authority.split(':').next().unwrap_or(authority)
    };

    if host_part.eq_ignore_ascii_case("localhost") {
        return true;
    }

    if host_part.parse::<std::net::IpAddr>().is_ok() {
        return true;
    }

    if let Some((_, tld)) = host_part.rsplit_once('.') {
        let valid_tld = tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic());
        let valid_chars = host_part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
        return valid_tld
            && valid_chars
            && !host_part.starts_with('.')
            && !host_part.ends_with('.')
            && !host_part.contains("..");
    }

    false
}

fn is_local_target(input: &str) -> bool {
    let authority = input.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority
        .split(':')
        .next()
        .unwrap_or(authority)
        .to_ascii_lowercase();
    host == "localhost"
        || host == "127.0.0.1"
        || host.ends_with(".local")
        || host.ends_with(".localhost")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_explicit_https_url() {
        assert_eq!(
            resolve_input("https://youtube.com/watch?v=123").as_deref(),
            Some("https://youtube.com/watch?v=123")
        );
    }

    #[test]
    fn upgrades_bare_domain_to_https() {
        assert_eq!(
            resolve_input("docs.google.com/document/u/0/").as_deref(),
            Some("https://docs.google.com/document/u/0/")
        );
    }

    #[test]
    fn keeps_localhost_on_http() {
        assert_eq!(
            resolve_input("localhost:3000/test").as_deref(),
            Some("http://localhost:3000/test")
        );
    }

    #[test]
    fn turns_words_into_search_query() {
        assert_eq!(
            resolve_input("webkitgtk hardware acceleration").as_deref(),
            Some("https://www.google.com/search?q=webkitgtk+hardware+acceleration")
        );
    }

    #[test]
    fn resolves_searches_with_selected_engine_and_bangs() {
        assert_eq!(
            resolve_input_with_engine("pane browser", &SearchEngine::DuckDuckGo).as_deref(),
            Some("https://duckduckgo.com/?q=pane+browser")
        );
        for (input, expected) in [
            ("!g rust", "https://www.google.com/search?q=rust"),
            ("!ddg rust", "https://duckduckgo.com/?q=rust"),
            (
                "!yt rust",
                "https://www.youtube.com/results?search_query=rust",
            ),
            ("!kagi rust", "https://kagi.com/search?q=rust"),
            ("!brave rust", "https://search.brave.com/search?q=rust"),
            ("!e rust", "https://www.ecosia.org/search?q=rust"),
        ] {
            assert_eq!(resolve_input(input).as_deref(), Some(expected));
        }
    }

    #[test]
    fn custom_search_templates_encode_queries() {
        let engine = SearchEngine::Custom("https://search.example/?query=%s".to_string());
        assert_eq!(
            resolve_input_with_engine("two words", &engine).as_deref(),
            Some("https://search.example/?query=two+words")
        );
    }

    #[test]
    fn rejects_custom_templates_without_a_query_placeholder() {
        let engine = SearchEngine::Custom("https://search.example/".to_string());
        assert_eq!(resolve_input_with_engine("query", &engine), None);
    }

    #[test]
    fn ignores_empty_input() {
        assert_eq!(resolve_input("   "), None);
    }

    #[test]
    fn resolves_pane_routes_and_uses_route_titles() {
        assert_eq!(
            resolve_input(" PANE://SETTINGS/ "),
            Some("pane://settings".to_string())
        );
        assert_eq!(fallback_title("pane://settings/appearance"), "Appearance");
        assert_eq!(
            resolve_input("pane://unknown"),
            Some("https://www.google.com/search?q=pane%3A%2F%2Funknown".to_string())
        );
    }

    #[test]
    fn normalizes_host_stripping_www() {
        assert_eq!(
            normalized_host("https://www.YouTube.com/watch?v=abc").as_deref(),
            Some("youtube.com")
        );
        assert_eq!(normalized_host("about:blank"), None);
    }
}
