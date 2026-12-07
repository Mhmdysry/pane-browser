use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use url::Url;

const TRACKING_KEYS: &[&str] = &[
    "fbclid",
    "gclid",
    "dclid",
    "gbraid",
    "wbraid",
    "msclkid",
    "mc_eid",
    "ref_src",
    "yclid",
    "igshid",
    "ttclid",
    "twclid",
    "vero_id",
    "_hsenc",
    "_hsmi",
    "mkt_tok",
    "s_cid",
    "oly_anon_id",
    "oly_enc_id",
];

pub fn strip_tracking_params(input: &str) -> String {
    let Ok(mut url) = Url::parse(input) else {
        return input.to_string();
    };
    if !matches!(url.scheme(), "http" | "https") {
        return input.to_string();
    }

    let retained = url
        .query_pairs()
        .filter(|(key, _)| !is_tracking_key(key))
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect::<Vec<_>>();
    if retained.len() == url.query_pairs().count() {
        return input.to_string();
    }

    if retained.is_empty() {
        url.set_query(None);
    } else {
        url.query_pairs_mut().clear().extend_pairs(retained);
    }
    url.to_string()
}

fn is_tracking_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    key.starts_with("utm_") || TRACKING_KEYS.contains(&key.as_str())
}

#[cfg(test)]
pub fn upgrade_to_https(input: &str) -> Option<String> {
    let mut url = Url::parse(input).ok()?;
    if url.scheme() != "http" || url.host_str().is_none() {
        return None;
    }
    url.set_scheme("https").ok()?;
    Some(url.to_string())
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HttpsBypassAllowlist {
    hosts: HashSet<String>,
}

impl HttpsBypassAllowlist {
    pub fn allow_for_session(&mut self, host: &str) {
        if let Some(host) = normalize_host(host) {
            self.hosts.insert(host);
        }
    }

    pub fn is_allowed(&self, host: &str) -> bool {
        normalize_host(host).is_some_and(|host| self.hosts.contains(&host))
    }

    #[cfg(test)]
    pub fn remove(&mut self, host: &str) -> bool {
        normalize_host(host).is_some_and(|host| self.hosts.remove(&host))
    }
}

fn normalize_host(host: &str) -> Option<String> {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    (!host.is_empty()).then_some(host)
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct ClearBrowsingDataOptions {
    pub history: bool,
    pub cookies_and_site_data: bool,
    pub cache: bool,
    pub downloads: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_common_tracking_parameters_but_preserves_query_and_fragment() {
        assert_eq!(
            strip_tracking_params(
                "https://example.com/p?keep=1&utm_source=mail&FBCLID=abc&tag=a#section"
            ),
            "https://example.com/p?keep=1&tag=a#section"
        );
        assert_eq!(
            strip_tracking_params("https://example.com/?utm_campaign=x&gclid=y"),
            "https://example.com/"
        );
    }

    #[test]
    fn leaves_unmodified_and_non_http_urls_unchanged() {
        let url = "https://example.com/?q=rust#top";
        assert_eq!(strip_tracking_params(url), url);
        assert_eq!(strip_tracking_params("pane://settings"), "pane://settings");
    }

    #[test]
    fn upgrades_http_and_preserves_url_components() {
        assert_eq!(
            upgrade_to_https("http://example.com:8080/a?q=1#top").as_deref(),
            Some("https://example.com:8080/a?q=1#top")
        );
        assert_eq!(upgrade_to_https("https://example.com"), None);
        assert_eq!(upgrade_to_https("file:///tmp/page"), None);
    }

    #[test]
    fn https_bypass_is_normalized_and_session_scoped() {
        let mut allowlist = HttpsBypassAllowlist::default();
        allowlist.allow_for_session("WWW.Example.com.");
        assert!(allowlist.is_allowed("www.example.com"));
        assert!(!HttpsBypassAllowlist::default().is_allowed("www.example.com"));
        assert!(allowlist.remove("WWW.EXAMPLE.COM"));
        assert!(!allowlist.is_allowed("www.example.com"));
    }
}
