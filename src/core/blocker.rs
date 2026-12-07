use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use url::Url;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BlockCategory {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub domains: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BlockReason {
    Custom,
    Category(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct WebsiteBlocker {
    pub categories: Vec<BlockCategory>,
    pub custom_blocked_domains: Vec<String>,
    pub allowed_domains: Vec<String>,
    pub paused_domains: Vec<String>,
}

impl Default for WebsiteBlocker {
    fn default() -> Self {
        Self {
            categories: vec![
                category(
                    "social",
                    "Social",
                    &["facebook.com", "instagram.com", "tiktok.com", "x.com"],
                ),
                category(
                    "gaming",
                    "Gaming",
                    &["roblox.com", "steampowered.com", "twitch.tv"],
                ),
                category(
                    "gambling",
                    "Gambling",
                    &["bet365.com", "draftkings.com", "pokerstars.com"],
                ),
                category(
                    "adult",
                    "Adult",
                    &["pornhub.com", "xvideos.com", "xhamster.com"],
                ),
                category(
                    "shopping",
                    "Shopping",
                    &["amazon.com", "ebay.com", "aliexpress.com"],
                ),
                category(
                    "news",
                    "News",
                    &["cnn.com", "foxnews.com", "dailymail.co.uk"],
                ),
            ],
            custom_blocked_domains: Vec::new(),
            allowed_domains: Vec::new(),
            paused_domains: Vec::new(),
        }
    }
}

impl WebsiteBlocker {
    pub fn check_host(&self, host: &str) -> Option<BlockReason> {
        let host = normalize_host(host)?;
        if matches_domain(&host, &self.allowed_domains)
            || matches_domain(&host, &self.paused_domains)
        {
            return None;
        }
        if matches_domain(&host, &self.custom_blocked_domains) {
            return Some(BlockReason::Custom);
        }
        self.categories
            .iter()
            .find(|category| category.enabled && matches_domain(&host, &category.domains))
            .map(|category| BlockReason::Category(category.name.clone()))
    }

    pub fn toggle_category(&mut self, id: &str, enabled: bool) -> bool {
        let Some(category) = self.categories.iter_mut().find(|item| item.id == id) else {
            return false;
        };
        category.enabled = enabled;
        true
    }

    pub fn add_custom_domain(&mut self, domain: &str) -> bool {
        let Some(domain) = normalize_domain(domain) else {
            return false;
        };
        if self
            .custom_blocked_domains
            .iter()
            .any(|item| item == &domain)
        {
            return false;
        }
        self.custom_blocked_domains.push(domain);
        true
    }

    #[cfg(test)]
    pub fn set_allowed(&mut self, domain: &str, allowed: bool) -> bool {
        update_domain_list(&mut self.allowed_domains, domain, allowed)
    }

    #[cfg(test)]
    pub fn set_paused(&mut self, domain: &str, paused: bool) -> bool {
        update_domain_list(&mut self.paused_domains, domain, paused)
    }

    pub fn load(path: &Path) -> Self {
        match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                eprintln!("pane: failed to parse Website Blocker settings: {error}");
                Self::default()
            }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(error) => {
                eprintln!("pane: failed to read Website Blocker settings: {error}");
                Self::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        save_json(path, self)
    }
}

fn category(id: &str, name: &str, domains: &[&str]) -> BlockCategory {
    BlockCategory {
        id: id.to_string(),
        name: name.to_string(),
        enabled: false,
        domains: domains.iter().map(|domain| (*domain).to_string()).collect(),
    }
}

fn normalize_host(host: &str) -> Option<String> {
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    (!host.is_empty()).then(|| host.to_string())
}

fn normalize_domain(domain: &str) -> Option<String> {
    let domain = domain
        .trim()
        .trim_start_matches("*.")
        .trim_start_matches('.')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if domain.is_empty()
        || domain.contains('/')
        || domain.contains(':')
        || domain.chars().any(char::is_whitespace)
    {
        return None;
    }
    let parsed = Url::parse(&format!("https://{domain}")).ok()?;
    if parsed.username() != ""
        || parsed.password().is_some()
        || parsed.port().is_some()
        || parsed.path() != "/"
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return None;
    }
    parsed.host_str().map(str::to_ascii_lowercase)
}

fn matches_domain(host: &str, domains: &[String]) -> bool {
    domains.iter().any(|domain| {
        normalize_domain(domain).is_some_and(|domain| {
            host == domain
                || host
                    .strip_suffix(&domain)
                    .is_some_and(|prefix| prefix.ends_with('.'))
        })
    })
}

#[cfg(test)]
fn update_domain_list(list: &mut Vec<String>, input: &str, present: bool) -> bool {
    let Some(domain) = normalize_domain(input) else {
        return false;
    };
    let exists = list
        .iter()
        .any(|item| normalize_domain(item).as_deref() == Some(&domain));
    match (present, exists) {
        (true, false) => list.push(domain),
        (false, true) => list.retain(|item| normalize_domain(item).as_deref() != Some(&domain)),
        _ => return false,
    }
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ManualRuleAction {
    Allow,
    Block,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ManualRule {
    pub id: Uuid,
    pub domain: String,
    pub action: ManualRuleAction,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FilterList {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub domains: Vec<String>,
    pub subscription_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ShieldLists {
    pub lists: Vec<FilterList>,
    pub custom_subscriptions: Vec<FilterList>,
    pub manual_rules: Vec<ManualRule>,
}

impl Default for ShieldLists {
    fn default() -> Self {
        Self {
            lists: vec![
                FilterList {
                    id: "pane-tracker-domains".to_string(),
                    name: "Pane Tracker Domains".to_string(),
                    enabled: true,
                    domains: vec![
                        "doubleclick.net".to_string(),
                        "googlesyndication.com".to_string(),
                        "google-analytics.com".to_string(),
                    ],
                    subscription_url: None,
                },
                FilterList {
                    id: "pane-social-trackers".to_string(),
                    name: "Pane Social Trackers".to_string(),
                    enabled: true,
                    domains: vec![
                        "connect.facebook.net".to_string(),
                        "analytics.tiktok.com".to_string(),
                    ],
                    subscription_url: None,
                },
            ],
            custom_subscriptions: Vec::new(),
            manual_rules: Vec::new(),
        }
    }
}

impl ShieldLists {
    pub fn add_subscription(&mut self, name: String, url: String) -> bool {
        let Ok(parsed_url) = Url::parse(&url) else {
            return false;
        };
        if parsed_url.scheme() != "https"
            || parsed_url.host_str().is_none()
            || self
                .custom_subscriptions
                .iter()
                .any(|item| item.subscription_url.as_deref() == Some(&url))
        {
            return false;
        }
        self.custom_subscriptions.push(FilterList {
            id: Uuid::new_v4().to_string(),
            name,
            enabled: true,
            domains: Vec::new(),
            subscription_url: Some(url),
        });
        true
    }

    pub fn add_manual_rule(&mut self, domain: &str, action: ManualRuleAction) -> bool {
        let Some(domain) = normalize_domain(domain) else {
            return false;
        };
        if self
            .manual_rules
            .iter()
            .any(|rule| rule.domain == domain && rule.action == action)
        {
            return false;
        }
        self.manual_rules.push(ManualRule {
            id: Uuid::new_v4(),
            domain,
            action,
        });
        true
    }

    pub fn compile_json(&self) -> Result<String, serde_json::Error> {
        let mut rules = Vec::new();
        for list in self.lists.iter().chain(&self.custom_subscriptions) {
            if list.enabled {
                rules.extend(domain_rules(
                    list.domains.iter().map(String::as_str),
                    "block",
                ));
            }
        }
        for rule in &self.manual_rules {
            let action = match rule.action {
                ManualRuleAction::Allow => "ignore-previous-rules",
                ManualRuleAction::Block => "block",
            };
            rules.extend(domain_rules([rule.domain.as_str()], action));
        }
        serde_json::to_string(&rules)
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        save_json(path, self)
    }

    pub fn load(path: &Path) -> Self {
        match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                eprintln!("pane: failed to parse Shield list settings: {error}");
                Self::default()
            }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(error) => {
                eprintln!("pane: failed to read Shield list settings: {error}");
                Self::default()
            }
        }
    }
}

pub fn parse_domain_list(contents: &str) -> Vec<String> {
    let mut domains = Vec::new();
    for line in contents.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with('[') || line.starts_with('!') {
            continue;
        }
        let candidate = line
            .split_whitespace()
            .last()
            .filter(|value| *value != "0.0.0.0" && *value != "127.0.0.1")
            .unwrap_or(line);
        if let Some(domain) = normalize_domain(candidate) {
            if domain.contains('.') && !domains.contains(&domain) {
                domains.push(domain);
            }
        }
    }
    domains
}

fn domain_rules<'a>(domains: impl IntoIterator<Item = &'a str>, action: &str) -> Vec<Value> {
    domains
        .into_iter()
        .filter_map(normalize_domain)
        .map(|domain| {
            json!({
                "trigger": {
                    "url-filter": ".*",
                    "if-domain": [domain, format!("*.{domain}")]
                },
                "action": { "type": action }
            })
        })
        .collect()
}

#[cfg(test)]
pub fn merge_content_blocker_json(
    built_in_json: &str,
    pane_rules_json: &str,
) -> Result<String, serde_json::Error> {
    let mut built_in: Vec<Value> = serde_json::from_str(built_in_json)?;
    let mut pane_rules: Vec<Value> = serde_json::from_str(pane_rules_json)?;
    built_in.append(&mut pane_rules);
    serde_json::to_string(&built_in)
}

fn save_json(path: &Path, value: &impl Serialize) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let temp_path = path.with_extension("json.tmp");
    fs::write(&temp_path, bytes)?;
    fs::rename(temp_path, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn category_and_custom_domains_match_subdomains() {
        let mut blocker = WebsiteBlocker::default();
        assert!(blocker.toggle_category("social", true));
        assert_eq!(
            blocker.check_host("m.instagram.com"),
            Some(BlockReason::Category("Social".into()))
        );
        assert!(blocker.add_custom_domain("blocked.example"));
        assert_eq!(
            blocker.check_host("shop.blocked.example"),
            Some(BlockReason::Custom)
        );
    }

    #[test]
    fn explicit_allow_or_pause_takes_precedence() {
        let mut blocker = WebsiteBlocker::default();
        blocker.toggle_category("social", true);
        blocker.set_allowed("instagram.com", true);
        assert_eq!(blocker.check_host("www.instagram.com"), None);
        blocker.set_allowed("instagram.com", false);
        blocker.set_paused("instagram.com", true);
        assert_eq!(blocker.check_host("instagram.com"), None);
    }

    #[test]
    fn compiles_and_merges_valid_webkit_content_blocker_json() {
        let mut lists = ShieldLists::default();
        lists.add_manual_rule("example.com", ManualRuleAction::Block);
        lists.add_manual_rule("trusted.example", ManualRuleAction::Allow);
        let manual = lists.compile_json().unwrap();
        let merged = merge_content_blocker_json(
            r#"[{"action":{"type":"block"},"trigger":{"url-filter":"x"}}]"#,
            &manual,
        )
        .unwrap();
        let rules: Value = serde_json::from_str(&merged).unwrap();
        assert_eq!(rules.as_array().unwrap().len(), 8);
        assert!(rules.as_array().unwrap().iter().any(|rule| {
            rule["action"]["type"] == "ignore-previous-rules"
                && rule["trigger"]["if-domain"][0] == "trusted.example"
        }));
    }

    #[test]
    fn rejects_invalid_domains_and_non_https_subscriptions() {
        let mut lists = ShieldLists::default();
        assert!(!lists.add_manual_rule("https://bad.example/path", ManualRuleAction::Block));
        assert!(!lists.add_subscription("Unsafe".into(), "http://lists.example/rules".into()));
    }

    #[test]
    fn parses_plain_and_hosts_file_domain_lists() {
        assert_eq!(
            parse_domain_list(
                "# tracker list\n0.0.0.0 ads.example\n127.0.0.1 metrics.example\nsafe.example"
            ),
            vec!["ads.example", "metrics.example", "safe.example"]
        );
    }
}
