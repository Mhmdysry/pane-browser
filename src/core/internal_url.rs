#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InternalRoute {
    Settings,
    SettingsAppearance,
    SettingsProfiles,
    SettingsLayout,
    SettingsSearch,
    SettingsPrivacy,
    SettingsWebsites,
    SettingsSync,
    SettingsBackup,
    Vault,
    Shield,
    Bookmarks,
    Downloads,
    History,
    Tools,
    Shortcuts,
    Tasks,
    Reading,
    Import,
    Devices,
    Passkeys,
    Updates,
    Scripts,
}

impl InternalRoute {
    pub fn parse(input: &str) -> Option<Self> {
        let normalized = input.trim().trim_end_matches('/').to_ascii_lowercase();
        match normalized.as_str() {
            "pane://settings" | "pane://settings/general" => Some(Self::Settings),
            "pane://settings/appearance" => Some(Self::SettingsAppearance),
            "pane://settings/profiles" => Some(Self::SettingsProfiles),
            "pane://settings/layout" => Some(Self::SettingsLayout),
            "pane://settings/search" => Some(Self::SettingsSearch),
            "pane://settings/privacy" => Some(Self::SettingsPrivacy),
            "pane://settings/websites" => Some(Self::SettingsWebsites),
            "pane://settings/sync" | "pane://settings/ai" => Some(Self::SettingsSync),
            "pane://settings/backup" | "pane://settings/advanced" => Some(Self::SettingsBackup),
            "pane://vault" => Some(Self::Vault),
            "pane://shield" => Some(Self::Shield),
            "pane://bookmarks" => Some(Self::Bookmarks),
            "pane://downloads" => Some(Self::Downloads),
            "pane://history" => Some(Self::History),
            "pane://tools" => Some(Self::Tools),
            "pane://shortcuts" => Some(Self::Shortcuts),
            "pane://tasks" => Some(Self::Tasks),
            "pane://reading" => Some(Self::Reading),
            "pane://import" => Some(Self::Import),
            "pane://devices" => Some(Self::Devices),
            "pane://passkeys" => Some(Self::Passkeys),
            "pane://updates" => Some(Self::Updates),
            "pane://scripts" => Some(Self::Scripts),
            _ => None,
        }
    }

    pub fn url(self) -> &'static str {
        match self {
            Self::Settings => "pane://settings",
            Self::SettingsAppearance => "pane://settings/appearance",
            Self::SettingsProfiles => "pane://settings/profiles",
            Self::SettingsLayout => "pane://settings/layout",
            Self::SettingsSearch => "pane://settings/search",
            Self::SettingsPrivacy => "pane://settings/privacy",
            Self::SettingsWebsites => "pane://settings/websites",
            Self::SettingsSync => "pane://settings/sync",
            Self::SettingsBackup => "pane://settings/backup",
            Self::Vault => "pane://vault",
            Self::Shield => "pane://shield",
            Self::Bookmarks => "pane://bookmarks",
            Self::Downloads => "pane://downloads",
            Self::History => "pane://history",
            Self::Tools => "pane://tools",
            Self::Shortcuts => "pane://shortcuts",
            Self::Tasks => "pane://tasks",
            Self::Reading => "pane://reading",
            Self::Import => "pane://import",
            Self::Devices => "pane://devices",
            Self::Passkeys => "pane://passkeys",
            Self::Updates => "pane://updates",
            Self::Scripts => "pane://scripts",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Settings => "Settings",
            Self::SettingsAppearance => "Appearance",
            Self::SettingsProfiles => "Profiles",
            Self::SettingsLayout => "Layout & Tabs",
            Self::SettingsSearch => "Search",
            Self::SettingsPrivacy => "Privacy & Security",
            Self::SettingsWebsites => "Websites",
            Self::SettingsSync => "Sync & AI",
            Self::SettingsBackup => "Advanced & Backup",
            Self::Vault => "Password Vault",
            Self::Shield => "Shield",
            Self::Bookmarks => "Bookmarks",
            Self::Downloads => "Downloads",
            Self::History => "History",
            Self::Tools => "Browsing tools",
            Self::Shortcuts => "Keyboard shortcuts",
            Self::Tasks => "Task manager",
            Self::Reading => "Reading list",
            Self::Import => "Import from a browser",
            Self::Devices => "Tabs on other devices",
            Self::Passkeys => "Passkeys",
            Self::Updates => "About Pane",
            Self::Scripts => "Scripts",
        }
    }

    pub fn icon_name(self) -> &'static str {
        match self {
            Self::Settings => "pane-sliders-symbolic",
            Self::SettingsAppearance => "pane-palette-symbolic",
            Self::SettingsProfiles => "pane-users-symbolic",
            Self::SettingsLayout => "pane-layout-symbolic",
            Self::SettingsSearch => "pane-search-symbolic",
            Self::SettingsPrivacy | Self::Shield => "pane-shield-on-symbolic",
            Self::SettingsWebsites => "pane-globe-symbolic",
            Self::SettingsSync => "pane-m3-sync-symbolic",
            Self::SettingsBackup => "pane-restore-symbolic",
            Self::Vault => "pane-m3-vault-symbolic",
            Self::Bookmarks => "pane-bookmark-symbolic",
            Self::Downloads => "pane-download-symbolic",
            Self::History => "pane-restore-symbolic",
            Self::Tools => "pane-sliders-symbolic",
            Self::Shortcuts => "pane-settings-symbolic",
            Self::Tasks => "pane-inspector-symbolic",
            Self::Reading => "pane-bookmark-symbolic",
            Self::Import => "pane-download-symbolic",
            Self::Devices => "pane-globe-symbolic",
            Self::Passkeys => "pane-lock-symbolic",
            Self::Updates => "pane-restore-symbolic",
            Self::Scripts => "pane-code-symbolic",
        }
    }

    pub fn settings_section(self) -> Option<&'static str> {
        match self {
            Self::Settings => Some("general"),
            Self::SettingsAppearance => Some("appearance"),
            Self::SettingsProfiles => Some("profiles"),
            Self::SettingsLayout => Some("layout"),
            Self::SettingsSearch => Some("search"),
            Self::SettingsPrivacy => Some("privacy"),
            Self::SettingsWebsites => Some("websites"),
            Self::SettingsSync => Some("sync"),
            Self::SettingsBackup => Some("backup"),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_case_insensitively_and_trims_whitespace_and_slashes() {
        assert_eq!(
            InternalRoute::parse("  PANE://Settings/Appearance/// "),
            Some(InternalRoute::SettingsAppearance)
        );
        assert_eq!(
            InternalRoute::parse("pane://settings/"),
            Some(InternalRoute::Settings)
        );
        assert_eq!(
            InternalRoute::parse("pane://settings/profiles"),
            Some(InternalRoute::SettingsProfiles)
        );
        assert_eq!(
            InternalRoute::parse("pane://settings/websites"),
            Some(InternalRoute::SettingsWebsites)
        );
    }

    #[test]
    fn routes_have_canonical_urls() {
        for route in [
            InternalRoute::Settings,
            InternalRoute::SettingsAppearance,
            InternalRoute::SettingsProfiles,
            InternalRoute::SettingsLayout,
            InternalRoute::SettingsSearch,
            InternalRoute::SettingsPrivacy,
            InternalRoute::SettingsWebsites,
            InternalRoute::SettingsSync,
            InternalRoute::SettingsBackup,
            InternalRoute::Vault,
            InternalRoute::Shield,
            InternalRoute::Bookmarks,
            InternalRoute::Downloads,
            InternalRoute::History,
            InternalRoute::Tools,
            InternalRoute::Shortcuts,
            InternalRoute::Tasks,
            InternalRoute::Reading,
            InternalRoute::Import,
            InternalRoute::Devices,
            InternalRoute::Passkeys,
            InternalRoute::Updates,
            InternalRoute::Scripts,
        ] {
            assert_eq!(InternalRoute::parse(route.url()), Some(route));
            assert!(!route.title().is_empty());
            assert!(!route.icon_name().is_empty());
        }
    }

    #[test]
    fn unknown_pane_routes_are_not_accepted() {
        assert_eq!(InternalRoute::parse("pane://foo"), None);
    }
}
