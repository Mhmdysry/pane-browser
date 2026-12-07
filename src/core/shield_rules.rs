//! WebKit Content Blocker rule compiler for Shield.
//!
//! Rules and structure are ported from Office Commun's `Search`
//! (`Sources/Search/Shield.swift` and `Sources/Search/YouTubeAds.swift`),
//! MIT licensed — see `THIRD-PARTY-NOTICES.md`.

use serde::Serialize;
use sha2::{Digest, Sha256};

/// Third-party trackers and ad networks blocked at the WebKit networking layer
/// before a request is made. First-party requests remain untouched.
const UNWANTED_DOMAINS: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "googletagservices.com",
    "google-analytics.com",
    "googletagmanager.com",
    "adservice.google.com",
    "amazon-adsystem.com",
    "adnxs.com",
    "adsrvr.org",
    "criteo.com",
    "criteo.net",
    "taboola.com",
    "outbrain.com",
    "rubiconproject.com",
    "pubmatic.com",
    "openx.net",
    "casalemedia.com",
    "smartadserver.com",
    "sharethrough.com",
    "indexww.com",
    "bidswitch.net",
    "33across.com",
    "teads.tv",
    "moatads.com",
    "adroll.com",
    "scorecardresearch.com",
    "quantserve.com",
    "chartbeat.com",
    "hotjar.com",
    "mouseflow.com",
    "fullstory.com",
    "clarity.ms",
    "mixpanel.com",
    "amplitude.com",
    "segment.com",
    "segment.io",
    "branch.io",
    "appsflyer.com",
    "adjust.com",
    "analytics.tiktok.com",
    "connect.facebook.net",
    "ads-twitter.com",
    "analytics.twitter.com",
    "intergient.com",
    "btloader.com",
    "ad-delivery.net",
    "mentorsticks.com",
    "dns-finder.com",
    "confiant-integrations.net",
    "cloudflareinsights.com",
];

/// Conservative cosmetic ad-slot selectors hidden via WebKit's native stylesheet rule.
const GENERIC_SLOTS: &[&str] = &[
    ".adsbygoogle",
    "ins.adsbygoogle",
    "[id^=\"google_ads_\"]",
    "[id^=\"div-gpt-ad\"]",
    "[id^=\"taboola-\"]",
    "#taboola-below-article",
    "iframe[src*=\"doubleclick.net\"]",
    "iframe[src*=\"googlesyndication\"]",
    "iframe[src*=\"amazon-adsystem\"]",
    ".ad-slot",
    ".ad-slot-container",
    ".top-banner-ad-container",
    ".ad-leaderboard",
    ".ad-billboard",
    ".ad-giga",
    ".ad-mpu",
    ".ad-mrec",
    ".ad-unit",
    ".adunit",
    ".adslot",
    ".dfp-ad",
    ".gpt-ad",
    ".w_ad",
];

const SLOTS_BY_SITE: &[(&[&str], &str)] = &[
    (&["*as.com", "*elpais.com"], ".ad"),
    (&["*theguardian.com"], ".top-fronts-banner-ad-container"),
    (
        &["*independent.co.uk", "*the-independent.com"],
        "#billboard-wrapper",
    ),
    (&["*cnn.com"], ".ad-slot-header__wrapper"),
    (&["*albumoftheyear.org"], ".headerAd, .homePageAdSquare"),
];

const REDDIT_AD_SLOTS: &[&str] = &[
    "shreddit-ad-post",
    "shreddit-comments-page-ad",
    "shreddit-sidebar-ad",
    "shreddit-dynamic-ad-link",
    "comment-tree-ad",
    ".promotedlink",
];

const YOUTUBE_AD_PATHS: &[&str] = &[
    "/api/stats/ads",
    "/pagead/",
    "/ptracking",
    "/get_midroll_info",
    "/youtubei/v1/player/ad_break",
    "/pcs/activeview",
];

#[derive(Serialize)]
struct Rule {
    action: Action,
    trigger: Trigger,
}

#[derive(Serialize)]
struct Action {
    #[serde(skip_serializing_if = "Option::is_none")]
    selector: Option<String>,
    #[serde(rename = "type")]
    kind: &'static str,
}

#[derive(Serialize)]
struct Trigger {
    #[serde(rename = "if-domain", skip_serializing_if = "Option::is_none")]
    if_domain: Option<Vec<&'static str>>,
    #[serde(rename = "load-type", skip_serializing_if = "Option::is_none")]
    load_type: Option<Vec<&'static str>>,
    #[serde(rename = "url-filter")]
    url_filter: String,
}

/// Compiled JSON payload + deterministic content-addressed identifier for
/// `webkit6::UserContentFilterStore`.
pub struct CompiledRuleSource {
    pub identifier: String,
    pub json: String,
}

pub fn network_filter_for_domain(domain: &str) -> String {
    let escaped = domain.replace('.', "\\.");
    format!("^https?://([^/]+\\.)?{escaped}[:/]")
}

pub fn build_shield_rules() -> CompiledRuleSource {
    let mut rules: Vec<Rule> = Vec::with_capacity(
        UNWANTED_DOMAINS.len() + YOUTUBE_AD_PATHS.len() + SLOTS_BY_SITE.len() + 6,
    );

    // 1. Third-party tracker & ad-network network blocks.
    for domain in UNWANTED_DOMAINS {
        rules.push(Rule {
            trigger: Trigger {
                url_filter: network_filter_for_domain(domain),
                load_type: Some(vec!["third-party"]),
                if_domain: None,
            },
            action: Action {
                kind: "block",
                selector: None,
            },
        });
    }

    // 2. Conservative generic cosmetic slots.
    rules.push(Rule {
        trigger: Trigger {
            url_filter: ".*".to_string(),
            load_type: None,
            if_domain: None,
        },
        action: Action {
            kind: "css-display-none",
            selector: Some(GENERIC_SLOTS.join(", ")),
        },
    });

    // 3. YouTube ad-reporting and ad-break paths (from YouTubeAds.swift).
    for path in YOUTUBE_AD_PATHS {
        let escaped = path.replace('.', "\\.");
        rules.push(Rule {
            trigger: Trigger {
                url_filter: format!("^https?://([^/]+\\.)?youtube\\.com{escaped}"),
                load_type: None,
                if_domain: None,
            },
            action: Action {
                kind: "block",
                selector: None,
            },
        });
    }
    rules.push(Rule {
        trigger: Trigger {
            url_filter: "^https?://([^/]+\\.)?youtube\\.com/api/stats/qoe\\?.*adformat="
                .to_string(),
            load_type: None,
            if_domain: None,
        },
        action: Action {
            kind: "block",
            selector: None,
        },
    });

    let youtube_domains = vec!["*youtube.com", "*youtube-nocookie.com"];
    for filter in [
        "^https?://([^/]+\\.)?google\\.com/pagead/",
        "^https?://imasdk\\.googleapis\\.com/",
    ] {
        rules.push(Rule {
            trigger: Trigger {
                url_filter: filter.to_string(),
                load_type: None,
                if_domain: Some(youtube_domains.clone()),
            },
            action: Action {
                kind: "block",
                selector: None,
            },
        });
    }

    // Allow YouTube's lightweight ad_status.js probe on YouTube pages to avoid false wall triggers.
    rules.push(Rule {
        trigger: Trigger {
            url_filter: "^https?://static\\.doubleclick\\.net/instream/ad_status\\.js".to_string(),
            load_type: None,
            if_domain: Some(youtube_domains),
        },
        action: Action {
            kind: "ignore-previous-rules",
            selector: None,
        },
    });

    // 4. Site-specific cosmetic slots.
    for (sites, selector) in SLOTS_BY_SITE {
        rules.push(Rule {
            trigger: Trigger {
                url_filter: ".*".to_string(),
                load_type: None,
                if_domain: Some(sites.to_vec()),
            },
            action: Action {
                kind: "css-display-none",
                selector: Some((*selector).to_string()),
            },
        });
    }

    // 5. Reddit promoted posts.
    rules.push(Rule {
        trigger: Trigger {
            url_filter: ".*".to_string(),
            load_type: None,
            if_domain: Some(vec!["*reddit.com"]),
        },
        action: Action {
            kind: "css-display-none",
            selector: Some(REDDIT_AD_SLOTS.join(", ")),
        },
    });

    let json = serde_json::to_string(&rules).expect("shield rules must serialize cleanly");
    compiled_source(json)
}

pub fn build_shield_rules_with_extra(
    extra_json: &str,
) -> Result<CompiledRuleSource, serde_json::Error> {
    let base = build_shield_rules();
    let mut rules: Vec<serde_json::Value> = serde_json::from_str(&base.json)?;
    let mut extra: Vec<serde_json::Value> = serde_json::from_str(extra_json)?;
    rules.append(&mut extra);
    Ok(compiled_source(serde_json::to_string(&rules)?))
}

fn compiled_source(json: String) -> CompiledRuleSource {
    let digest = Sha256::digest(json.as_bytes());
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }

    CompiledRuleSource {
        identifier: format!("pane-shield-{hex}"),
        json,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_deterministic_webkit_content_blocker_json() {
        let first = build_shield_rules();
        let second = build_shield_rules();

        assert_eq!(first.identifier, second.identifier);
        assert!(first.identifier.starts_with("pane-shield-"));
        assert_eq!(first.identifier.len(), "pane-shield-".len() + 64);

        let parsed: serde_json::Value =
            serde_json::from_str(&first.json).expect("output must be valid JSON");
        let array = parsed.as_array().expect("root must be a JSON array");
        assert!(array.len() >= UNWANTED_DOMAINS.len() + YOUTUBE_AD_PATHS.len());

        // Verify every rule has required WebKit trigger.url-filter and action.type keys.
        for item in array {
            assert!(item["trigger"]["url-filter"].is_string());
            assert!(item["action"]["type"].is_string());
        }
    }

    #[test]
    fn escapes_dots_in_domain_filter() {
        assert_eq!(
            network_filter_for_domain("doubleclick.net"),
            "^https?://([^/]+\\.)?doubleclick\\.net[:/]"
        );
    }
}
