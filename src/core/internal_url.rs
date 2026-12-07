#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InternalRoute {
    Settings,
    SettingsAppearance,
    SettingsLayout,
    SettingsPrivacy,
    SettingsBackup,
    Shield,
    Bookmarks,
    Downloads,
    Scripts,
}

impl InternalRoute {
    pub fn parse(input: &str) -> Option<Self> {
        let normalized = input.trim().trim_end_matches('/').to_ascii_lowercase();
        match normalized.as_str() {
            "pane://settings" => Some(Self::Settings),
            "pane://settings/appearance" => Some(Self::SettingsAppearance),
            "pane://settings/layout" => Some(Self::SettingsLayout),
            "pane://settings/privacy" => Some(Self::SettingsPrivacy),
            "pane://settings/backup" => Some(Self::SettingsBackup),
            "pane://shield" => Some(Self::Shield),
            "pane://bookmarks" => Some(Self::Bookmarks),
            "pane://downloads" => Some(Self::Downloads),
            "pane://scripts" => Some(Self::Scripts),
            _ => None,
        }
    }

    pub fn url(self) -> &'static str {
        match self {
            Self::Settings => "pane://settings",
            Self::SettingsAppearance => "pane://settings/appearance",
            Self::SettingsLayout => "pane://settings/layout",
            Self::SettingsPrivacy => "pane://settings/privacy",
            Self::SettingsBackup => "pane://settings/backup",
            Self::Shield => "pane://shield",
            Self::Bookmarks => "pane://bookmarks",
            Self::Downloads => "pane://downloads",
            Self::Scripts => "pane://scripts",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Settings => "Settings",
            Self::SettingsAppearance => "Appearance",
            Self::SettingsLayout => "Layout & New Tab",
            Self::SettingsPrivacy => "Privacy & Security",
            Self::SettingsBackup => "Backup & Reset",
            Self::Shield => "Shield",
            Self::Bookmarks => "Bookmarks",
            Self::Downloads => "Downloads",
            Self::Scripts => "Scripts",
        }
    }

    pub fn icon_name(self) -> &'static str {
        match self {
            Self::Settings | Self::SettingsLayout => "pane-layout-symbolic",
            Self::SettingsAppearance => "pane-palette-symbolic",
            Self::SettingsPrivacy | Self::Shield => "pane-shield-on-symbolic",
            Self::SettingsBackup => "pane-restore-symbolic",
            Self::Bookmarks => "pane-bookmark-symbolic",
            Self::Downloads => "pane-download-symbolic",
            Self::Scripts => "pane-inspector-symbolic",
        }
    }

    pub fn settings_section(self) -> Option<&'static str> {
        match self {
            Self::Settings => Some("search"),
            Self::SettingsAppearance => Some("appearance"),
            Self::SettingsLayout => Some("layout"),
            Self::SettingsPrivacy => Some("privacy"),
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
    }

    #[test]
    fn routes_have_canonical_urls() {
        for route in [
            InternalRoute::Settings,
            InternalRoute::SettingsAppearance,
            InternalRoute::SettingsLayout,
            InternalRoute::SettingsPrivacy,
            InternalRoute::SettingsBackup,
            InternalRoute::Shield,
            InternalRoute::Bookmarks,
            InternalRoute::Downloads,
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
