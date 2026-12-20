mod appearance;
mod layout_tab;
mod privacy_tab;
mod profiles_tab;
mod sync_tab;
mod websites_tab;

use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use gtk4::gdk;
use gtk4::prelude::*;
use gtk4::{
    Align, Box as GtkBox, Button, Entry, EntryIconPosition, EventControllerKey, FileDialog, Label,
    Orientation, PropagationPhase, ScrolledWindow, Stack, StackTransitionType, Switch,
};
use uuid::Uuid;

use crate::core::blocker::{BlockReason, ShieldLists, WebsiteBlocker};
use crate::core::bookmarks::BookmarkStore;
use crate::core::curtain::CurtainStore;
use crate::core::download_engine::{DownloadEngine, DownloadSettings};
use crate::core::internal_url::InternalRoute;
use crate::core::privacy::ClearBrowsingDataOptions;
use crate::core::settings::{SearchEngine, Settings};
use crate::core::spaces::{ProfileTintStrength, Space, SpaceAccent};
use crate::core::translate::{
    validate_endpoint_url, TranslationProvider, DEFAULT_LOCAL_OFFLINE_TRANSLATE_URL,
    SUPPORTED_LANGUAGES,
};
use crate::core::userscripts::UserscriptStore;
use crate::ui::icons::icon_image;
use crate::ui::motion::STRUCTURAL_MS;
use crate::ui::new_tab::SwitchSpaceFn;

pub(super) type SettingsDraft = Rc<RefCell<Settings>>;
pub(super) type RebuildCallback = Rc<dyn Fn()>;
pub(super) type RebuildSlot = Rc<RefCell<Option<RebuildCallback>>>;
pub type ProfileAppearanceFn =
    Rc<dyn Fn(Uuid, Option<String>, ProfileTintStrength, Option<String>)>;

#[derive(Clone, Copy)]
pub struct SettingIndexItem {
    pub category: &'static str,
    pub route: InternalRoute,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub keywords: &'static str,
}

const SETTINGS_INDEX: &[SettingIndexItem] = &[
    SettingIndexItem {
        category: "General",
        route: InternalRoute::Settings,
        title: "Compact Navigation Bar",
        subtitle: "Tighter vertical toolbar spacing while browsing.",
        keywords: "toolbar headerbar compact navigation bar",
    },
    SettingIndexItem {
        category: "General",
        route: InternalRoute::Settings,
        title: "Welcome Onboarding Wizard",
        subtitle: "Revisit theme, search, and privacy defaults anytime.",
        keywords: "welcome setup onboarding wizard start",
    },
    SettingIndexItem {
        category: "General",
        route: InternalRoute::Settings,
        title: "Downloads Folder & Auto-Retry",
        subtitle: "Default save directory and stalled transfer recovery.",
        keywords: "downloads save folder directory retry speed",
    },
    SettingIndexItem {
        category: "Appearance",
        route: InternalRoute::SettingsAppearance,
        title: "Theme Mode & Surface Intensity",
        subtitle: "System, Light, Dark, No Tint (#171717), Soft, Balanced, or Pure OLED.",
        keywords: "theme dark light oled no tint charcoal surface 171717 color",
    },
    SettingIndexItem {
        category: "Appearance",
        route: InternalRoute::SettingsAppearance,
        title: "Global Accent & Custom Themes",
        subtitle: "Pick from 50 accent presets or customize surface hex colors.",
        keywords: "accent preset color theme custom",
    },
    SettingIndexItem {
        category: "Appearance",
        route: InternalRoute::SettingsAppearance,
        title: "Dusk Dark Mode for Websites",
        subtitle: "Gently darken bright websites while preserving photos and media.",
        keywords: "dusk dark web force dark mode websites",
    },
    SettingIndexItem {
        category: "Profiles",
        route: InternalRoute::SettingsProfiles,
        title: "Profiles, Colors & Tint Strength",
        subtitle: "Customize Safari hues, hex colors, tint strength, and cookie isolation.",
        keywords: "profile space tint strength color hex cookies work personal",
    },
    SettingIndexItem {
        category: "Profiles",
        route: InternalRoute::SettingsProfiles,
        title: "Per-Profile Start Page Wallpaper",
        subtitle: "Assign an individual Start Page wallpaper to each profile.",
        keywords: "wallpaper background image profile start page",
    },
    SettingIndexItem {
        category: "Layout & Tabs",
        route: InternalRoute::SettingsLayout,
        title: "Sidebar Position & New Tab Layout",
        subtitle: "Left or Right sidebar placement, Balanced/Minimal/Focused Start Page.",
        keywords: "sidebar left right new tab balanced minimal focused",
    },
    SettingIndexItem {
        category: "Layout & Tabs",
        route: InternalRoute::SettingsLayout,
        title: "Top Sites, Custom Shortcuts & Toolbar Order",
        subtitle: "Reorder top toolbar icons and manage custom New Tab tiles.",
        keywords: "shortcuts tiles toolbar top sites icons order",
    },
    SettingIndexItem {
        category: "Search",
        route: InternalRoute::SettingsSearch,
        title: "Default Search Engine",
        subtitle: "Google, DuckDuckGo, Kagi, Brave, Ecosia, or custom %s template.",
        keywords: "search engine google duckduckgo kagi brave ecosia custom",
    },
    SettingIndexItem {
        category: "Privacy",
        route: InternalRoute::SettingsPrivacy,
        title: "Global Shield & Tracking Protection",
        subtitle: "Ad/tracker blocking, third-party cookies, GPC, DNT, and WebRTC guard.",
        keywords: "shield adblock tracker cookies gpc dnt webrtc privacy",
    },
    SettingIndexItem {
        category: "Privacy",
        route: InternalRoute::SettingsPrivacy,
        title: "HTTPS-Only Mode & Clear Browsing Data",
        subtitle: "Upgrade connections to HTTPS and erase history, cookies, or cache.",
        keywords: "https encryption clear browsing data history cache cookies",
    },
    SettingIndexItem {
        category: "Websites",
        route: InternalRoute::SettingsWebsites,
        title: "Curtain — Hidden Page Elements",
        subtitle: "Inspect and reset CSS selectors hidden with Ctrl+Shift+H.",
        keywords: "curtain hide distracting items elements selector websites",
    },
    SettingIndexItem {
        category: "Websites",
        route: InternalRoute::SettingsWebsites,
        title: "Per-Site Dusk Exclusions & Page Zoom",
        subtitle: "Manage paused dark-mode domains and reset saved per-site zoom.",
        keywords: "zoom font scale dusk paused sites overrides websites",
    },
    SettingIndexItem {
        category: "Sync & AI",
        route: InternalRoute::SettingsSync,
        title: "Password Vault & OS Keyring",
        subtitle: "Local AES-256-GCM credential vault backed by OS Keyring or Master Passphrase.",
        keywords: "vault password keyring kwallet secret service autofill login",
    },
    SettingIndexItem {
        category: "Sync & AI",
        route: InternalRoute::SettingsSync,
        title: "Peer-to-Peer Folder Sync (CRDT)",
        subtitle:
            "Sync Spaces, Pins, Bookmarks, site rules, and Preferences via Syncthing/Nextcloud.",
        keywords: "sync folder crdt syncthing nextcloud bookmarks pins spaces",
    },
    SettingIndexItem {
        category: "Sync & AI",
        route: InternalRoute::SettingsSync,
        title: "Coding Agent MCP Socket",
        subtitle:
            "Opt-in 0600 local Unix domain socket and pane --mcp-stdio server with consent prompt.",
        keywords: "mcp coding agent socket claude cursor stdio bridge",
    },
    SettingIndexItem {
        category: "Sync & AI",
        route: InternalRoute::SettingsSync,
        title: "Local AI Side Panel (Ollama / llama.cpp)",
        subtitle:
            "Summarize pages and chat against localhost Ollama or llama-server (Ctrl+Shift+A).",
        keywords: "ai assistant ollama llama llm summarize local chat side panel",
    },
    SettingIndexItem {
        category: "Sync & AI",
        route: InternalRoute::SettingsSync,
        title: "Offline Translation Sidecar",
        subtitle:
            "Use local argos-translate-cli or localhost LibreTranslate with zero remote calls.",
        keywords: "offline translate argos sidecar local translation",
    },
    SettingIndexItem {
        category: "Backup & Advanced",
        route: InternalRoute::SettingsBackup,
        title: "Encrypted Backup (.panebackup) & JSON Export",
        subtitle: "AES-256-GCM encrypted backup across settings, profiles, pins, and rules.",
        keywords: "backup export import restore aes encrypted json",
    },
    SettingIndexItem {
        category: "Backup & Advanced",
        route: InternalRoute::SettingsBackup,
        title: "In-Page Translation Provider",
        subtitle: "Configure LibreTranslate, Google, or custom endpoint and default language.",
        keywords: "translation translate libretranslate language endpoint",
    },
];

pub fn filter_settings_index(query: &str) -> Vec<&'static SettingIndexItem> {
    let needle = query.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    SETTINGS_INDEX
        .iter()
        .filter(|item| {
            item.title.to_ascii_lowercase().contains(&needle)
                || item.subtitle.to_ascii_lowercase().contains(&needle)
                || item.category.to_ascii_lowercase().contains(&needle)
                || item.keywords.contains(&needle)
        })
        .collect()
}

pub struct SettingsPageCallbacks {
    pub tab_position: gtk4::DropDown,
    pub on_change: Rc<dyn Fn(Settings)>,
    pub on_route: Rc<dyn Fn(String)>,
    pub on_back: Rc<dyn Fn()>,
    pub on_welcome: Rc<dyn Fn()>,
    pub on_clear_data: Rc<dyn Fn(ClearBrowsingDataOptions)>,
    pub on_shield_change: Rc<dyn Fn(bool)>,
    pub on_shield_data_change: Rc<dyn Fn(WebsiteBlocker, ShieldLists)>,
    pub on_backup_export: Rc<dyn Fn(String, PathBuf) -> Result<(), String>>,
    pub on_backup_import: Rc<dyn Fn(String, PathBuf) -> Result<(), String>>,
    pub on_bookmarks_change: Rc<dyn Fn(BookmarkStore)>,
    pub on_open_url: Rc<dyn Fn(String, bool)>,
    pub on_download_settings_change: Rc<dyn Fn(DownloadSettings)>,
    pub on_userscripts_change: Rc<dyn Fn(UserscriptStore)>,
    pub on_create_space: Rc<dyn Fn(String, SpaceAccent, String, bool) -> Uuid>,
    pub on_update_space: Rc<dyn Fn(Uuid, String, SpaceAccent, String, bool)>,
    pub on_update_profile_appearance: ProfileAppearanceFn,
    pub on_delete_space: Rc<dyn Fn(Uuid)>,
    pub on_switch_space: SwitchSpaceFn,
    pub on_curtain_change: Rc<dyn Fn(CurtainStore)>,
    pub vault_unlocked: bool,
    pub vault_backend_label: String,
    pub on_vault_unlock_keyring: Rc<dyn Fn() -> Result<(), String>>,
    pub on_vault_lock: Rc<dyn Fn()>,
    pub on_sync_now: Rc<dyn Fn() -> Result<String, String>>,
    pub on_mcp_toggle: Rc<dyn Fn(bool) -> Result<String, String>>,
    pub mcp_socket_path: String,
    pub spaces: Vec<Space>,
    pub active_space_id: Uuid,
    pub curtain_store: CurtainStore,
    pub website_blocker: WebsiteBlocker,
    pub shield_lists: ShieldLists,
    pub bookmark_store: BookmarkStore,
    pub download_engine: DownloadEngine,
    pub userscript_store: UserscriptStore,
    pub blocked_count: usize,
    pub blocked_site: Option<(String, BlockReason)>,
}

#[derive(Clone)]
pub struct SettingsPageHandle {
    pub root: GtkBox,
    select_section: Option<Rc<dyn Fn(InternalRoute) -> bool>>,
}

impl SettingsPageHandle {
    /// Transitions smoothly in-place between `pane://settings*` sections.
    /// Returns `false` if this page is a non-settings route placeholder.
    pub fn select_route(&self, route: InternalRoute) -> bool {
        self.select_section
            .as_ref()
            .is_some_and(|select| select(route))
    }

    pub fn from_root(root: GtkBox) -> Self {
        Self {
            root,
            select_section: None,
        }
    }
}

pub fn build_settings_page(
    route: InternalRoute,
    settings: Settings,
    shield_enabled: bool,
    callbacks: SettingsPageCallbacks,
) -> SettingsPageHandle {
    let SettingsPageCallbacks {
        tab_position,
        on_change,
        on_route,
        on_back,
        on_welcome,
        on_clear_data,
        on_shield_change,
        on_shield_data_change,
        on_backup_export,
        on_backup_import,
        on_bookmarks_change,
        on_open_url,
        on_download_settings_change,
        on_userscripts_change,
        on_create_space,
        on_update_space,
        on_update_profile_appearance,
        on_delete_space,
        on_switch_space,
        on_curtain_change,
        vault_unlocked,
        vault_backend_label,
        on_vault_unlock_keyring,
        on_vault_lock,
        on_sync_now,
        on_mcp_toggle,
        mcp_socket_path,
        spaces,
        active_space_id,
        curtain_store,
        website_blocker,
        shield_lists,
        bookmark_store,
        download_engine,
        userscript_store,
        blocked_count,
        blocked_site,
    } = callbacks;
    let draft = Rc::new(RefCell::new(settings));
    let root = GtkBox::new(Orientation::Vertical, 0);
    root.add_css_class("pane-internal-page");
    root.set_hexpand(true);
    root.set_vexpand(true);

    if route == InternalRoute::Shield {
        let root = crate::ui::shield_page::build(
            website_blocker,
            shield_lists,
            shield_enabled,
            blocked_count,
            crate::ui::shield_page::ShieldPageCallbacks {
                on_global_toggle: on_shield_change,
                on_change: on_shield_data_change,
                on_route,
                on_back,
            },
            blocked_site,
        );
        return SettingsPageHandle {
            root,
            select_section: None,
        };
    }

    if route == InternalRoute::Bookmarks {
        let root = crate::ui::bookmarks_page::build(
            bookmark_store,
            crate::ui::bookmarks_page::BookmarksPageCallbacks {
                on_change: on_bookmarks_change,
                on_open_url,
            },
        );
        return SettingsPageHandle {
            root,
            select_section: None,
        };
    }

    if route == InternalRoute::Downloads {
        let dl_settings = draft.borrow().downloads.clone();
        let root = crate::ui::downloads_page::build(
            download_engine,
            crate::ui::downloads_page::DownloadsPageCallbacks {
                settings: dl_settings,
                on_update_settings: on_download_settings_change,
            },
        );
        return SettingsPageHandle {
            root,
            select_section: None,
        };
    }

    if route == InternalRoute::Scripts {
        let root = crate::ui::scripts_page::build(
            userscript_store,
            crate::ui::scripts_page::ScriptsPageCallbacks {
                on_change: on_userscripts_change,
            },
        );
        return SettingsPageHandle {
            root,
            select_section: None,
        };
    }

    let toolbar = GtkBox::new(Orientation::Vertical, 8);
    toolbar.add_css_class("pane-preferences-header");
    let tools = GtkBox::new(Orientation::Horizontal, 12);
    let page_title = Label::new(Some("Settings"));
    page_title.add_css_class("pane-pref-title");
    page_title.set_hexpand(true);
    page_title.set_halign(Align::Start);
    tools.append(&page_title);

    let search_entry = Entry::new();
    search_entry.add_css_class("pane-settings-search");
    search_entry.update_property(&[gtk4::accessible::Property::Label("Search settings")]);
    search_entry.set_placeholder_text(Some("Search settings…"));
    search_entry.set_tooltip_text(Some("Search settings (Ctrl+F)"));
    search_entry.set_icon_from_icon_name(EntryIconPosition::Primary, Some("pane-search-symbolic"));
    search_entry.set_icon_activatable(EntryIconPosition::Primary, false);
    search_entry.set_icon_activatable(EntryIconPosition::Secondary, true);
    search_entry.set_icon_tooltip_text(EntryIconPosition::Secondary, Some("Clear search"));
    search_entry.set_width_chars(12);
    search_entry.set_max_width_chars(26);
    tools.append(&search_entry);

    let rail = GtkBox::new(Orientation::Horizontal, 4);
    rail.set_halign(Align::Center);
    let mut rail_buttons = Vec::new();
    for (title, icon, target_route) in [
        (
            "General",
            "pane-m3-settings-symbolic",
            InternalRoute::Settings,
        ),
        (
            "Appearance",
            "pane-palette-symbolic",
            InternalRoute::SettingsAppearance,
        ),
        (
            "Profiles",
            "pane-users-symbolic",
            InternalRoute::SettingsProfiles,
        ),
        (
            "Layout",
            "pane-layout-symbolic",
            InternalRoute::SettingsLayout,
        ),
        (
            "Search",
            "pane-search-symbolic",
            InternalRoute::SettingsSearch,
        ),
        (
            "Privacy",
            "pane-m3-shield-symbolic",
            InternalRoute::SettingsPrivacy,
        ),
        (
            "Websites",
            "pane-sliders-symbolic",
            InternalRoute::SettingsWebsites,
        ),
        (
            "Sync & AI",
            "pane-m3-sync-symbolic",
            InternalRoute::SettingsSync,
        ),
        (
            "Advanced",
            "pane-restore-symbolic",
            InternalRoute::SettingsBackup,
        ),
    ] {
        let button = category_button(title, icon, route == target_route);
        button.set_tooltip_text(Some(target_route.title()));
        button.update_state(&[gtk4::accessible::State::Selected(Some(
            route == target_route,
        ))]);
        button.connect_clicked({
            let on_route = on_route.clone();
            let search_entry = search_entry.clone();
            let url = target_route.url().to_string();
            move |_| {
                search_entry.set_text("");
                on_route(url.clone());
            }
        });
        rail_buttons.push((target_route, button.clone()));
        rail.append(&button);
    }

    let managers = gtk4::MenuButton::new();
    managers.add_css_class("flat");
    managers.add_css_class("pane-managers");
    managers.set_label("Library");
    let popover = gtk4::Popover::new();
    let menu = GtkBox::new(Orientation::Vertical, 4);
    menu.add_css_class("pane-context-menu");
    for (title, icon, target_route) in [
        (
            "Shield Rules",
            "pane-shield-on-symbolic",
            InternalRoute::Shield,
        ),
        (
            "Bookmarks",
            "pane-m3-bookmarks-symbolic",
            InternalRoute::Bookmarks,
        ),
        (
            "Downloads",
            "pane-m3-downloads-symbolic",
            InternalRoute::Downloads,
        ),
        (
            "Userscripts",
            "pane-m3-scripts-symbolic",
            InternalRoute::Scripts,
        ),
        (
            "Password Vault",
            "pane-m3-vault-symbolic",
            InternalRoute::Vault,
        ),
    ] {
        let button = Button::new();
        button.add_css_class("flat");
        button.add_css_class("pane-context-item");
        let line = GtkBox::new(Orientation::Horizontal, 8);
        line.append(&icon_image(icon, 16));
        line.append(&Label::new(Some(title)));
        button.set_child(Some(&line));
        let open = on_route.clone();
        let pop = popover.downgrade();
        button.connect_clicked(move |_| {
            if let Some(pop) = pop.upgrade() {
                pop.popdown();
            }
            open(target_route.url().to_owned());
        });
        menu.append(&button);
    }
    popover.set_child(Some(&menu));
    managers.set_popover(Some(&popover));
    tools.append(&managers);
    toolbar.append(&crate::ui::clamp::centered(&tools, 744));
    let rail_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Automatic)
        .vscrollbar_policy(gtk4::PolicyType::Never)
        .propagate_natural_height(true)
        .child(&rail)
        .build();
    toolbar.append(&rail_scroll);
    root.append(&toolbar);

    let stack = Stack::new();
    stack.set_hexpand(true);
    stack.set_vexpand(true);
    stack.set_transition_type(StackTransitionType::Crossfade);
    stack.set_transition_duration(STRUCTURAL_MS);

    let general_content = build_page_container(
        "General",
        Some("Choose how Pane opens and where downloads go."),
    );
    append_general(
        &general_content,
        &draft,
        on_change.clone(),
        on_download_settings_change,
        on_welcome.clone(),
        on_route.clone(),
    );
    stack.add_named(&wrap_scroller(&general_content), Some("general"));

    let appearance_content = build_page_container(
        InternalRoute::SettingsAppearance.title(),
        Some("Choose a theme, accent color and how websites appear at night."),
    );
    appearance_content.append(&appearance::build(&draft, on_change.clone()));
    stack.add_named(&wrap_scroller(&appearance_content), Some("appearance"));

    let profiles_content = build_page_container(
        InternalRoute::SettingsProfiles.title(),
        Some("Give each profile its own colors, wallpaper and sign-ins."),
    );
    profiles_content.append(&profiles_tab::build(profiles_tab::ProfilesTabCallbacks {
        spaces,
        active_space_id,
        on_create_space,
        on_update_space,
        on_update_profile_appearance,
        on_delete_space,
        on_switch_space,
    }));
    stack.add_named(&wrap_scroller(&profiles_content), Some("profiles"));

    let layout_content = build_page_container(
        InternalRoute::SettingsLayout.title(),
        Some("Arrange the sidebar, customize your Start Page and choose toolbar buttons."),
    );
    layout_content.append(&pref_group(
        None,
        vec![pref_row(
            "Tab position",
            Some("Show tabs above the page or in the sidebar."),
            &tab_position,
        )],
    ));
    layout_content.append(&layout_tab::build(&draft, on_change.clone()));
    stack.add_named(&wrap_scroller(&layout_content), Some("layout"));

    let search_content = build_page_container(
        InternalRoute::SettingsSearch.title(),
        Some("Choose your default address bar and Start Page search provider."),
    );
    append_search(&search_content, &draft, on_change.clone());
    stack.add_named(&wrap_scroller(&search_content), Some("search"));

    let privacy_content = build_page_container(
        InternalRoute::SettingsPrivacy.title(),
        Some("Manage tracking protection, secure connections and browsing data."),
    );
    privacy_content.append(&privacy_tab::build(
        &draft,
        on_change.clone(),
        shield_enabled,
        on_shield_change,
        on_clear_data,
    ));
    stack.add_named(&wrap_scroller(&privacy_content), Some("privacy"));

    let websites_content = build_page_container(
        InternalRoute::SettingsWebsites.title(),
        Some("Review hidden items, dark mode exceptions and zoom levels for each website."),
    );
    websites_content.append(&websites_tab::build(
        &draft,
        on_change.clone(),
        curtain_store,
        on_curtain_change,
        on_route.clone(),
    ));
    stack.add_named(&wrap_scroller(&websites_content), Some("websites"));

    let sync_content = build_page_container(
        InternalRoute::SettingsSync.title(),
        Some("Manage saved passwords, folder sync and local AI tools."),
    );
    sync_content.append(&sync_tab::build(
        &draft,
        sync_tab::SyncTabCallbacks {
            on_change: on_change.clone(),
            on_route: on_route.clone(),
            vault_unlocked,
            vault_backend_label,
            on_vault_unlock_keyring,
            on_vault_lock,
            on_sync_now,
            on_mcp_toggle,
            mcp_socket_path,
        },
    ));
    stack.add_named(&wrap_scroller(&sync_content), Some("sync"));

    let advanced_content = build_page_container(
        "Backup & Advanced",
        Some("Back up your data, transfer settings and choose a translation service."),
    );
    append_backup(
        &advanced_content,
        &draft,
        on_change.clone(),
        on_welcome,
        on_backup_export,
        on_backup_import,
    );
    append_translation(&advanced_content, &draft, on_change);
    stack.add_named(&wrap_scroller(&advanced_content), Some("backup"));

    let search_results_page = build_page_container("Search results", None);
    let search_results_host = GtkBox::new(Orientation::Vertical, 8);
    search_results_page.append(&search_results_host);
    stack.add_named(&wrap_scroller(&search_results_page), Some("search_results"));
    let first_result = Rc::new(RefCell::new(None::<Button>));

    let last_section = Rc::new(RefCell::new(
        route.settings_section().unwrap_or("general").to_string(),
    ));
    stack.set_visible_child_name(&last_section.borrow());
    root.append(&stack);

    // Search entry filtering (< 2ms budget)
    {
        let stack = stack.clone();
        let search_results_host = search_results_host.clone();
        let last_section = last_section.clone();
        let on_route = on_route.clone();
        let search_entry_clear = search_entry.downgrade();
        let first_result = first_result.clone();
        search_entry.connect_changed(move |entry| {
            let t0 = Instant::now();
            let query = entry.text().to_string();
            let trimmed = query.trim();
            first_result.borrow_mut().take();
            if trimmed.is_empty() {
                entry.set_icon_from_icon_name(EntryIconPosition::Secondary, None);
                stack.set_visible_child_name(&last_section.borrow());
                return;
            }
            entry
                .set_icon_from_icon_name(EntryIconPosition::Secondary, Some("pane-close-symbolic"));
            let matches = filter_settings_index(trimmed);
            while let Some(child) = search_results_host.first_child() {
                search_results_host.remove(&child);
            }
            if matches.is_empty() {
                let empty = Label::new(Some(&format!(
                    "No results for “{trimmed}”. Try “cookies”, “tint”, “curtain”, or “zoom”."
                )));
                empty.add_css_class("pane-settings-caption");
                empty.set_halign(Align::Start);
                empty.set_wrap(true);
                let box_card = GtkBox::new(Orientation::Vertical, 6);
                box_card.add_css_class("pane-settings-section");
                box_card.append(&empty);
                search_results_host.append(&box_card);
            } else {
                let count_label = Label::new(Some(&format!(
                    "{} matching setting{}",
                    matches.len(),
                    if matches.len() == 1 { "" } else { "s" }
                )));
                count_label.add_css_class("pane-section-label");
                count_label.set_halign(Align::Start);
                search_results_host.append(&count_label);

                let mut rows = Vec::with_capacity(matches.len());
                for item in matches {
                    let open = Button::with_label(&format!("Open {}", item.category));
                    open.add_css_class("flat");
                    open.add_css_class("pane-outlined-action");
                    open.update_property(&[gtk4::accessible::Property::Label(&format!(
                        "Open {} in {}",
                        item.title, item.category
                    ))]);
                    if rows.is_empty() {
                        first_result.replace(Some(open.clone()));
                    }
                    let on_route = on_route.clone();
                    let url = item.route.url().to_string();
                    let search_clear = search_entry_clear.clone();
                    open.connect_clicked(move |_| {
                        if let Some(search_entry) = search_clear.upgrade() {
                            search_entry.grab_focus();
                            search_entry.set_text("");
                        }
                        on_route(url.clone());
                    });
                    rows.push(pref_row(item.title, Some(item.subtitle), &open));
                }
                search_results_host.append(&pref_group(None, rows));
            }
            stack.set_visible_child_name("search_results");
            if std::env::var_os("PANE_PERF_LOG").is_some() {
                eprintln!("pane-perf: settings_search_us={}", t0.elapsed().as_micros());
            }
        });
    }
    search_entry.connect_icon_press(|entry, pos| {
        if pos == EntryIconPosition::Secondary {
            entry.set_text("");
        }
    });

    {
        let first_result = first_result.clone();
        search_entry.connect_activate(move |_| {
            let result = first_result.borrow().clone();
            if let Some(result) = result {
                result.emit_clicked();
            }
        });
    }

    // Keyboard shortcuts are scoped to Settings.
    {
        let key_ctrl = EventControllerKey::new();
        key_ctrl.set_propagation_phase(PropagationPhase::Capture);
        let search_entry = search_entry.clone();
        let stack = stack.clone();
        key_ctrl.connect_key_pressed(move |_, key, _, modifier| {
            if modifier.contains(gdk::ModifierType::CONTROL_MASK)
                && matches!(key, gdk::Key::f | gdk::Key::F)
            {
                search_entry.grab_focus();
                return gtk4::glib::Propagation::Stop;
            }
            if stack.visible_child_name().as_deref() == Some("search_results") {
                if key == gdk::Key::Escape {
                    search_entry.grab_focus();
                    search_entry.set_text("");
                    return gtk4::glib::Propagation::Stop;
                }
                if key == gdk::Key::Down
                    && search_entry
                        .root()
                        .and_then(|root| root.focus())
                        .is_some_and(|focus| focus.is_ancestor(&search_entry))
                {
                    if let Some(result) = first_result.borrow().as_ref() {
                        result.grab_focus();
                        return gtk4::glib::Propagation::Stop;
                    }
                }
            }
            gtk4::glib::Propagation::Proceed
        });
        root.add_controller(key_ctrl);
    }

    let select_section = Rc::new(move |next_route: InternalRoute| -> bool {
        let Some(section) = next_route.settings_section() else {
            return false;
        };
        *last_section.borrow_mut() = section.to_string();
        if !search_entry.text().is_empty() {
            search_entry.set_text("");
        }
        for (candidate, button) in &rail_buttons {
            let active = *candidate == next_route;
            button.update_state(&[gtk4::accessible::State::Selected(Some(active))]);
            if active {
                button.add_css_class("active");
            } else {
                button.remove_css_class("active");
            }
        }
        stack.set_visible_child_name(section);
        true
    });

    SettingsPageHandle {
        root,
        select_section: Some(select_section),
    }
}

pub(super) fn pref_group(title: Option<&str>, rows: Vec<GtkBox>) -> GtkBox {
    let wrap = GtkBox::new(Orientation::Vertical, 6);
    if let Some(title) = title {
        let label = Label::new(Some(title));
        label.add_css_class("pane-section-label");
        label.set_halign(Align::Start);
        wrap.append(&label);
    }
    let card = GtkBox::new(Orientation::Vertical, 0);
    card.add_css_class("pane-pref-group");
    for row in rows {
        card.append(&row);
    }
    wrap.append(&card);
    wrap
}

pub(super) fn pref_row(
    title: &str,
    subtitle: Option<&str>,
    control: &impl IsA<gtk4::Widget>,
) -> GtkBox {
    let control: &gtk4::Widget = control.as_ref();
    let row = GtkBox::new(Orientation::Horizontal, 16);
    row.add_css_class("pane-pref-row");
    let text_col = GtkBox::new(Orientation::Vertical, 4);
    text_col.set_hexpand(true);
    text_col.set_valign(Align::Center);
    let title_label = Label::new(Some(title));
    title_label.set_halign(Align::Start);
    title_label.set_xalign(0.0);
    title_label.set_wrap(true);
    title_label.add_css_class("pane-pref-title");
    if control.is::<Switch>()
        || control.is::<gtk4::DropDown>()
        || control.is::<Entry>()
        || control.is::<gtk4::SpinButton>()
    {
        title_label.set_mnemonic_widget(Some(control));
        control.update_relation(&[gtk4::accessible::Relation::LabelledBy(&[
            title_label.upcast_ref()
        ])]);
    }
    text_col.append(&title_label);
    if let Some(subtitle) = subtitle {
        let sub_label = Label::new(Some(subtitle));
        sub_label.add_css_class("pane-settings-caption");
        sub_label.set_halign(Align::Start);
        sub_label.set_wrap(true);
        sub_label.set_xalign(0.0);
        sub_label.set_max_width_chars(65);
        text_col.append(&sub_label);
    }
    row.append(&text_col);
    control.set_valign(Align::Center);
    row.append(control);
    row
}

fn build_page_container(title: &str, subtitle: Option<&str>) -> GtkBox {
    let content = GtkBox::new(Orientation::Vertical, 16);
    content.add_css_class("pane-settings-content");
    content.set_hexpand(true);

    let header = GtkBox::new(Orientation::Vertical, 4);
    let heading = Label::new(Some(title));
    heading.add_css_class("pane-settings-title");
    heading.set_halign(Align::Start);
    heading.set_wrap(true);
    header.append(&heading);
    if let Some(subtitle) = subtitle {
        let lead = Label::new(Some(subtitle));
        lead.add_css_class("pane-settings-subtitle");
        lead.set_halign(Align::Start);
        lead.set_wrap(true);
        lead.set_xalign(0.0);
        header.append(&lead);
    }
    content.append(&header);
    content
}

fn wrap_scroller(child: &GtkBox) -> ScrolledWindow {
    let scroller = ScrolledWindow::new();
    scroller.set_hexpand(true);
    scroller.set_vexpand(true);
    scroller.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Automatic);
    scroller.set_child(Some(&crate::ui::clamp::centered(child, 792)));
    scroller
}

fn category_button(title: &str, icon: &str, active: bool) -> Button {
    let button = Button::new();
    button.add_css_class("flat");
    button.add_css_class("pane-category");
    if active {
        button.add_css_class("active");
    }
    let row = GtkBox::new(Orientation::Vertical, 4);
    row.append(&icon_image(icon, 20));
    let label = Label::new(Some(title));
    label.set_hexpand(true);
    row.append(&label);
    button.set_child(Some(&row));
    button
}

fn append_general(
    content: &GtkBox,
    draft: &SettingsDraft,
    on_change: Rc<dyn Fn(Settings)>,
    on_download_settings_change: Rc<dyn Fn(DownloadSettings)>,
    on_welcome: Rc<dyn Fn()>,
    on_route: Rc<dyn Fn(String)>,
) {
    let settings = draft.borrow().clone();

    let compact_switch = Switch::new();
    compact_switch.set_active(settings.toolbar.compact_header);
    compact_switch.connect_active_notify({
        let draft = draft.clone();
        let on_change = on_change;
        move |sw| {
            let active = sw.is_active();
            edit(&draft, &on_change, |next| {
                next.toolbar.compact_header = active
            });
        }
    });

    let welcome_btn = Button::with_label("Open Setup Wizard…");
    welcome_btn.add_css_class("flat");
    welcome_btn.add_css_class("pane-outlined-action");
    welcome_btn.connect_clicked(move |_| on_welcome());

    content.append(&pref_group(
        Some("Startup & Workspace"),
        vec![
            pref_row(
                "Compact Navigation Bar",
                Some("Tighter toolbar spacing when browsing."),
                &compact_switch,
            ),
            pref_row(
                "Onboarding & Walkthrough",
                Some("Revisit theme, search, and privacy defaults anytime."),
                &welcome_btn,
            ),
        ],
    ));

    let dl_dir_text = settings
        .downloads
        .effective_dir()
        .to_string_lossy()
        .to_string();
    let dl_dir_btn = Button::with_label(&dl_dir_text);
    dl_dir_btn.add_css_class("flat");
    dl_dir_btn.add_css_class("pane-outlined-action");
    {
        let draft = draft.clone();
        let on_dl = on_download_settings_change.clone();
        dl_dir_btn.connect_clicked(move |btn| {
            let parent = btn.root().and_then(|r| r.downcast::<gtk4::Window>().ok());
            let dialog = FileDialog::new();
            let draft = draft.clone();
            let on_dl = on_dl.clone();
            let btn = btn.clone();
            dialog.select_folder(
                parent.as_ref(),
                None::<&gtk4::gio::Cancellable>,
                move |res| {
                    if let Ok(file) = res {
                        if let Some(path) = file.path() {
                            let value = path.to_string_lossy().to_string();
                            btn.set_label(&value);
                            let next_dl = {
                                let mut s = draft.borrow_mut();
                                s.downloads.custom_save_dir = Some(value);
                                s.downloads.clone()
                            };
                            on_dl(next_dl);
                        }
                    }
                },
            );
        });
    }

    let retry_switch = Switch::new();
    retry_switch.set_active(settings.downloads.auto_stall_retry);
    retry_switch.connect_active_notify({
        let draft = draft.clone();
        let on_dl = on_download_settings_change;
        move |sw| {
            let active = sw.is_active();
            let next_dl = {
                let mut s = draft.borrow_mut();
                s.downloads.auto_stall_retry = active;
                s.downloads.clone()
            };
            on_dl(next_dl);
        }
    });

    let open_downloads = Button::with_label("View Queue");
    open_downloads.add_css_class("flat");
    open_downloads.add_css_class("pane-outlined-action");
    {
        let on_route = on_route.clone();
        open_downloads
            .connect_clicked(move |_| on_route(InternalRoute::Downloads.url().to_string()));
    }

    content.append(&pref_group(
        Some("Downloads"),
        vec![
            pref_row("Save Downloads To", None, &dl_dir_btn),
            pref_row(
                "Auto-Retry Stalled Transfers",
                Some("Automatically resume dropped connections cleanly."),
                &retry_switch,
            ),
            pref_row("Downloads Manager", None, &open_downloads),
        ],
    ));

    let shortcuts_row = GtkBox::new(Orientation::Horizontal, 6);
    let browse_row = GtkBox::new(Orientation::Horizontal, 8);
    for (name, target) in [
        ("Browsing tools", InternalRoute::Tools),
        ("Import", InternalRoute::Import),
        ("Updates", InternalRoute::Updates),
    ] {
        let button = Button::with_label(name);
        button.add_css_class("flat");
        button.add_css_class("pane-outlined-action");
        let on_route = on_route.clone();
        button.connect_clicked(move |_| on_route(target.url().into()));
        browse_row.append(&button);
    }
    for (title, target) in [
        ("Shield Rules", InternalRoute::Shield),
        ("Bookmarks", InternalRoute::Bookmarks),
        ("Scripts", InternalRoute::Scripts),
    ] {
        let btn = Button::with_label(title);
        btn.add_css_class("flat");
        btn.add_css_class("pane-outlined-action");
        let on_route = on_route.clone();
        let url = target.url().to_string();
        btn.connect_clicked(move |_| on_route(url.clone()));
        shortcuts_row.append(&btn);
    }
    content.append(&pref_group(
        Some("Tools & Managers"),
        vec![
            pref_row(
                "Browser features",
                Some("Tabs, shortcuts, history and migration."),
                &browse_row,
            ),
            pref_row(
                "Built-In Workspace Pages",
                Some("Open dedicated full-page managers."),
                &shortcuts_row,
            ),
        ],
    ));
}

fn append_search(content: &GtkBox, draft: &SettingsDraft, on_change: Rc<dyn Fn(Settings)>) {
    let names = ["Google", "DuckDuckGo", "Kagi", "Brave", "Ecosia", "Custom"];
    let dropdown = gtk4::DropDown::from_strings(&names);
    let settings = draft.borrow().clone();
    let selected = match &settings.search_engine {
        SearchEngine::Google => 0,
        SearchEngine::DuckDuckGo => 1,
        SearchEngine::Kagi => 2,
        SearchEngine::Brave => 3,
        SearchEngine::Ecosia => 4,
        SearchEngine::Custom(_) => 5,
    };
    dropdown.set_selected(selected);

    let summary = Label::new(Some(settings.search_engine.summary()));
    summary.add_css_class("pane-settings-caption");
    summary.set_halign(Align::Start);
    summary.set_wrap(true);

    let template = gtk4::Entry::new();
    template.set_placeholder_text(Some("Custom search URL containing %s"));
    template.set_text(&settings.custom_search_template);
    template.set_hexpand(true);
    template.set_visible(selected == 5);

    let error = Label::new(None);
    error.add_css_class("pane-settings-caption");
    error.set_halign(Align::Start);

    dropdown.connect_selected_notify({
        let on_change = on_change.clone();
        let template = template.clone();
        let draft = draft.clone();
        let summary = summary.clone();
        move |dropdown| {
            let idx = dropdown.selected();
            template.set_visible(idx == 5);
            let engine = match idx {
                0 => SearchEngine::Google,
                1 => SearchEngine::DuckDuckGo,
                2 => SearchEngine::Kagi,
                3 => SearchEngine::Brave,
                4 => SearchEngine::Ecosia,
                _ => SearchEngine::Custom(template.text().to_string()),
            };
            summary.set_text(engine.summary());
            edit(&draft, &on_change, |next| {
                next.search_engine = engine;
            });
        }
    });
    template.connect_changed({
        let on_change = on_change;
        let draft = draft.clone();
        let error = error.clone();
        move |entry| {
            let value = entry.text().to_string();
            if value.contains("%s") {
                error.set_text("");
                edit(&draft, &on_change, |next| {
                    next.custom_search_template = value.clone();
                    if matches!(next.search_engine, SearchEngine::Custom(_)) {
                        next.search_engine = SearchEngine::Custom(value);
                    }
                });
            } else {
                error.set_text("Custom search URL must include %s.");
            }
        }
    });

    content.append(&pref_group(
        Some("Search Engine"),
        vec![pref_row(
            "Default Search Provider",
            Some("Used for address bar searches and the Start Page."),
            &dropdown,
        )],
    ));
    content.append(&summary);
    content.append(&template);
    content.append(&error);
}

fn append_translation(content: &GtkBox, draft: &SettingsDraft, on_change: Rc<dyn Fn(Settings)>) {
    let settings = draft.borrow().clone();
    let provider_names: Vec<&str> = TranslationProvider::all()
        .iter()
        .map(|p| p.display_name())
        .collect();
    let provider_dropdown = gtk4::DropDown::from_strings(&provider_names);
    let selected_provider = TranslationProvider::all()
        .iter()
        .position(|p| *p == settings.translation.provider)
        .unwrap_or(0);
    provider_dropdown.set_selected(selected_provider as u32);

    let endpoint_entry = gtk4::Entry::new();
    endpoint_entry.set_placeholder_text(Some("https://libretranslate.com/translate"));
    let active_endpoint = match settings.translation.provider {
        TranslationProvider::LibreTranslate | TranslationProvider::LocalOffline => {
            settings.translation.libretranslate_url.clone()
        }
        TranslationProvider::Custom => settings.translation.custom_endpoint_url.clone(),
        TranslationProvider::Google => String::new(),
    };
    endpoint_entry.set_text(&active_endpoint);
    endpoint_entry.set_visible(settings.translation.provider != TranslationProvider::Google);

    let endpoint_error = Label::new(None);
    endpoint_error.add_css_class("pane-settings-caption");
    endpoint_error.set_halign(Align::Start);
    endpoint_error.set_visible(false);

    let lang_names: Vec<&str> = SUPPORTED_LANGUAGES.iter().map(|(_, n)| *n).collect();
    let lang_dropdown = gtk4::DropDown::from_strings(&lang_names);
    let selected_lang = SUPPORTED_LANGUAGES
        .iter()
        .position(|(code, _)| *code == settings.translation.default_target_lang)
        .unwrap_or(0);
    lang_dropdown.set_selected(selected_lang as u32);

    {
        let draft = draft.clone();
        let on_change = on_change.clone();
        let endpoint_entry = endpoint_entry.clone();
        let endpoint_error = endpoint_error.clone();
        provider_dropdown.connect_selected_notify(move |dd| {
            let provider = TranslationProvider::all()
                .get(dd.selected() as usize)
                .copied()
                .unwrap_or(TranslationProvider::LibreTranslate);
            endpoint_entry.set_visible(provider != TranslationProvider::Google);
            endpoint_error.set_visible(false);
            let current = draft.borrow().translation.clone();
            match provider {
                TranslationProvider::LibreTranslate => {
                    endpoint_entry.set_text(&current.libretranslate_url)
                }
                TranslationProvider::LocalOffline => {
                    let local_url =
                        if crate::core::translate::is_localhost_url(&current.libretranslate_url) {
                            current.libretranslate_url
                        } else {
                            DEFAULT_LOCAL_OFFLINE_TRANSLATE_URL.to_string()
                        };
                    endpoint_entry.set_text(&local_url);
                }
                TranslationProvider::Custom => {
                    endpoint_entry.set_text(&current.custom_endpoint_url)
                }
                TranslationProvider::Google => {}
            }
            edit(&draft, &on_change, |next| {
                next.translation.provider = provider;
            });
        });
    }
    {
        let draft = draft.clone();
        let on_change = on_change.clone();
        let endpoint_error = endpoint_error.clone();
        endpoint_entry.connect_changed(move |entry| {
            let value = entry.text().to_string();
            let provider = draft.borrow().translation.provider;
            if provider == TranslationProvider::Google {
                return;
            }
            match validate_endpoint_url(&value) {
                Ok(clean) => {
                    endpoint_error.set_visible(false);
                    edit(&draft, &on_change, |next| match provider {
                        TranslationProvider::LibreTranslate | TranslationProvider::LocalOffline => {
                            next.translation.libretranslate_url = clean.clone()
                        }
                        TranslationProvider::Custom => next.translation.custom_endpoint_url = clean,
                        TranslationProvider::Google => {}
                    });
                }
                Err(err) => {
                    endpoint_error.set_text(err);
                    endpoint_error.set_visible(true);
                }
            }
        });
    }
    {
        let draft = draft.clone();
        let on_change = on_change;
        lang_dropdown.connect_selected_notify(move |dd| {
            if let Some((code, _)) = SUPPORTED_LANGUAGES.get(dd.selected() as usize) {
                edit(&draft, &on_change, |next| {
                    next.translation.default_target_lang = (*code).to_string();
                });
            }
        });
    }

    content.append(&pref_group(
        Some("In-Page Translation (Opt-In)"),
        vec![
            pref_row(
                "Translation Provider",
                Some("Page text is only sent when you explicitly click Translate."),
                &provider_dropdown,
            ),
            pref_row("Default Target Language", None, &lang_dropdown),
        ],
    ));
    content.append(&endpoint_entry);
    content.append(&endpoint_error);
}

fn append_backup(
    content: &GtkBox,
    draft: &SettingsDraft,
    on_change: Rc<dyn Fn(Settings)>,
    on_welcome: Rc<dyn Fn()>,
    on_backup_export: Rc<dyn Fn(String, PathBuf) -> Result<(), String>>,
    on_backup_import: Rc<dyn Fn(String, PathBuf) -> Result<(), String>>,
) {
    let status = Label::new(None);
    status.add_css_class("pane-settings-caption");
    status.set_halign(Align::Start);
    status.set_wrap(true);

    let export = Button::with_label("Export JSON…");
    let import = Button::with_label("Import JSON…");
    let welcome = Button::with_label("Run Welcome Setup");
    let encrypted_export = Button::with_label("Export Encrypted (.panebackup)…");
    let encrypted_import = Button::with_label("Restore Encrypted (.panebackup)…");
    for button in [
        &export,
        &import,
        &welcome,
        &encrypted_export,
        &encrypted_import,
    ] {
        button.add_css_class("flat");
        button.add_css_class("pane-outlined-action");
    }
    export.connect_clicked({
        let draft = draft.clone();
        let status = status.clone();
        move |button| {
            let dialog = FileDialog::new();
            let parent = button
                .root()
                .and_then(|root| root.downcast::<gtk4::Window>().ok());
            dialog.save(parent.as_ref(), None::<&gtk4::gio::Cancellable>, {
                let draft = draft.clone();
                let status = status.clone();
                move |result| {
                    if let Ok(file) = result {
                        let exported = draft.borrow().export_settings_json();
                        let res = file
                            .path()
                            .ok_or_else(|| "Choose a file path".to_string())
                            .and_then(|path| {
                                let json = exported.map_err(|error| error.to_string())?;
                                fs::write(path, json).map_err(|error| error.to_string())
                            });
                        match res {
                            Ok(()) => status.set_text("Settings exported successfully."),
                            Err(error) => status.set_text(&format!("Export failed: {error}")),
                        }
                    }
                }
            });
        }
    });
    import.connect_clicked({
        let draft = draft.clone();
        let on_change = on_change;
        let status = status.clone();
        move |button| {
            let dialog = FileDialog::new();
            let parent = button
                .root()
                .and_then(|root| root.downcast::<gtk4::Window>().ok());
            dialog.open(parent.as_ref(), None::<&gtk4::gio::Cancellable>, {
                let draft = draft.clone();
                let on_change = on_change.clone();
                let status = status.clone();
                move |result| {
                    if let Ok(file) = result {
                        let res = file
                            .path()
                            .ok_or_else(|| "Choose a local JSON file".to_string())
                            .and_then(|path| {
                                fs::read_to_string(path).map_err(|error| error.to_string())
                            })
                            .and_then(|json| {
                                Settings::import_settings_json(&json)
                                    .map_err(|error| error.to_string())
                            });
                        match res {
                            Ok(settings) => {
                                *draft.borrow_mut() = settings.clone();
                                on_change(settings);
                                status.set_text("Settings imported and applied.");
                            }
                            Err(error) => status.set_text(&format!("Import failed: {error}")),
                        }
                    }
                }
            });
        }
    });
    welcome.connect_clicked(move |_| on_welcome());
    encrypted_export.connect_clicked({
        let callback = on_backup_export;
        let status = status.clone();
        move |button| {
            let dialog = FileDialog::new();
            let parent = button
                .root()
                .and_then(|root| root.downcast::<gtk4::Window>().ok());
            let dialog_parent = parent.clone();
            dialog.save(dialog_parent.as_ref(), None::<&gtk4::gio::Cancellable>, {
                let callback = callback.clone();
                let status = status.clone();
                move |result| {
                    if let Ok(file) = result {
                        let Some(path) = file.path() else {
                            status.set_text("Export failed: choose a local file path.");
                            return;
                        };
                        crate::ui::modals::prompt_passphrase(
                            parent.as_ref(),
                            "Encrypt backup",
                            "Export",
                            move |passphrase| match callback(passphrase, path) {
                                Ok(()) => status.set_text("Encrypted backup exported."),
                                Err(error) => {
                                    status.set_text(&format!("Encrypted export failed: {error}"))
                                }
                            },
                        );
                    }
                }
            });
        }
    });
    encrypted_import.connect_clicked({
        let callback = on_backup_import;
        let status = status.clone();
        move |button| {
            let dialog = FileDialog::new();
            let parent = button
                .root()
                .and_then(|root| root.downcast::<gtk4::Window>().ok());
            let dialog_parent = parent.clone();
            dialog.open(dialog_parent.as_ref(), None::<&gtk4::gio::Cancellable>, {
                let callback = callback.clone();
                let status = status.clone();
                move |result| {
                    if let Ok(file) = result {
                        let Some(path) = file.path() else {
                            status.set_text("Restore failed: choose a local backup file.");
                            return;
                        };
                        crate::ui::modals::prompt_passphrase(
                            parent.as_ref(),
                            "Restore encrypted backup",
                            "Restore",
                            move |passphrase| match callback(passphrase, path) {
                                Ok(()) => status.set_text("Encrypted backup restored."),
                                Err(error) => status.set_text(&format!("Restore failed: {error}")),
                            },
                        );
                    }
                }
            });
        }
    });

    let encrypted_controls = GtkBox::new(Orientation::Horizontal, 6);
    encrypted_controls.append(&encrypted_export);
    encrypted_controls.append(&encrypted_import);

    let json_controls = GtkBox::new(Orientation::Horizontal, 6);
    json_controls.append(&export);
    json_controls.append(&import);

    content.append(&pref_group(
        Some("Backup & Portable Config"),
        vec![
            pref_row(
                "Encrypted Full Backup",
                Some("AES-GCM archive with profiles, settings, pins, and shield rules."),
                &encrypted_controls,
            ),
            pref_row(
                "Plain Settings JSON",
                Some("Export or load just core browser settings."),
                &json_controls,
            ),
            pref_row(
                "Welcome Onboarding",
                Some("Re-run the initial setup flow."),
                &welcome,
            ),
        ],
    ));
    content.append(&status);
}

pub(super) fn edit(
    draft: &SettingsDraft,
    on_change: &Rc<dyn Fn(Settings)>,
    update: impl FnOnce(&mut Settings),
) {
    let settings = {
        let mut settings = draft.borrow_mut();
        update(&mut settings);
        settings.clone()
    };
    on_change(settings);
}

#[cfg(test)]
mod tests {
    use super::filter_settings_index;

    #[test]
    fn settings_search_matches_titles_keywords_and_categories() {
        assert!(filter_settings_index("").is_empty());
        assert!(filter_settings_index("   ").is_empty());

        let curtain = filter_settings_index("curtain");
        assert_eq!(curtain.len(), 1);
        assert_eq!(curtain[0].route.settings_section(), Some("websites"));

        let cookies = filter_settings_index("cookies");
        assert!(cookies.len() >= 2);
        assert!(cookies
            .iter()
            .any(|item| item.route.settings_section() == Some("privacy")));
        assert!(cookies
            .iter()
            .any(|item| item.route.settings_section() == Some("profiles")));

        let vault = filter_settings_index("vault");
        assert!(vault
            .iter()
            .any(|item| item.route.settings_section() == Some("sync")));
    }
}
