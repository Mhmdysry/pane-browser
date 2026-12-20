use std::cell::{Cell, RefCell};
use std::collections::{hash_map::Entry as HashEntry, HashMap, HashSet, VecDeque};
use std::rc::{Rc, Weak};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, Entry, EntryIconPosition,
    EventControllerKey, Grid, HeaderBar, Label, MenuButton, Orientation, Paned, Popover,
    ProgressBar, PropagationPhase, ScrolledWindow,
};
use uuid::Uuid;
use webkit6::prelude::*;
use webkit6::{NetworkSession, UserContentManager, WebView, WebsiteDataTypes};

use crate::core::address::{
    fallback_title, normalized_host, resolve_input, resolve_input_with_engine,
};
use crate::core::backup::{export_encrypted_backup, import_encrypted_backup, BackupPayload};
use crate::core::blocker::{BlockReason, ShieldLists, WebsiteBlocker};
use crate::core::bookmarks::BookmarkStore;
use crate::core::curtain::{build_curtain_picker_js, CurtainStore};
use crate::core::download_engine::{DownloadEngine, DownloadSettings};
use crate::core::history::{HistoryStore, OpenTab, Suggestion, SuggestionKind};
use crate::core::internal_url::InternalRoute;
use crate::core::local_ai::{
    stream_chat_completion, validate_local_ai_endpoint, COLLECT_AI_CONTEXT_JS,
};
use crate::core::mcp_bridge::{default_socket_path, McpBridgeHandle, McpResponse, PendingMcpCall};
use crate::core::media_capture::{classify_media_url, CapturedMediaItem, SniffedMediaPayload};
use crate::core::page_tools::{is_dusk_active_for_host, READER_MODE_TOGGLE_JS};
use crate::core::pins::PinStore;
use crate::core::privacy::{strip_tracking_params, ClearBrowsingDataOptions, HttpsBypassAllowlist};
use crate::core::recently_closed::RecentlyClosedStack;
use crate::core::session::{
    clamp_sidebar_width, data_dir, load_session, save_session, session_path, SessionData,
    SessionSnapshot, SESSION_VERSION, SIDEBAR_MIN_WIDTH,
};
use crate::core::settings::{
    load_settings, save_settings, settings_path, SearchEngine, Settings, SidebarSide, ToolbarItem,
    CURRENT_ONBOARDING_VERSION,
};
use crate::core::spaces::{ProfileTintStrength, Space, SpaceAccent, SpaceStore, PERSONAL_SPACE_ID};
use crate::core::splits::{SplitAxis, SplitStore};
use crate::core::sync::{default_sync_state_path, run_folder_sync};
use crate::core::tab_model::{TabEntry, TabList};
use crate::core::theme_model::{ProfileThemeOverride, ThemeMode};
use crate::core::translate::{
    build_apply_translation_js, translate_segments, TranslationProvider, COLLECT_TEXT_SEGMENTS_JS,
    RESTORE_ORIGINAL_TEXTS_JS,
};
use crate::core::userscripts::UserscriptStore;
use crate::core::vault::{origin_for_url, probe_os_keyring_available, VaultState};
use crate::core::webapp::{install_desktop_shortcut, validate_webapp_url};
use crate::ui::ai_panel::{AiPanel, AiPanelCallbacks};
use crate::ui::curtain::CurtainManager;
use crate::ui::downloads::DownloadManager;
use crate::ui::dusk::DuskManager;
use crate::ui::find_bar::FindBar;
use crate::ui::icons::{
    icon_button, icon_image, label_icon_control, register_icon_theme, set_button_icon,
};
use crate::ui::media_popover::{MediaPopover, MediaPopoverCallbacks};
use crate::ui::modals::present_action_modal;
use crate::ui::motion::STRUCTURAL_MS;
use crate::ui::new_tab::{build_new_tab_view, NewTabCallbacks, NewTabConfig};
use crate::ui::profile_ripple::ProfileRippleOverlay;
use crate::ui::settings_page::{build_settings_page, SettingsPageCallbacks, SettingsPageHandle};
use crate::ui::shield::ShieldManager;
use crate::ui::sidebar::{SidebarCallbacks, SidebarSnapshot, SidebarView};
use crate::ui::site_info::{SiteInfoCallbacks, SiteInfoPopover, SiteInfoState};
use crate::ui::split_stage::{PaneContent, SplitPaneSlot, SplitStage};
use crate::ui::theme::SpaceThemeProvider;
use crate::ui::translation_bar::{TranslationBar, TranslationBarCallbacks};
use crate::ui::webview::{
    apply_user_content_scripts, build_persistent_session, build_session_for_space, build_webview,
    WebViewCallbacks,
};
use crate::ui::welcome::build_welcome_page;

mod actions;
mod chrome;
mod devices;
mod library;
mod logins;
mod migration;
mod pages;
mod panels;
mod passkeys;
mod tabs;
mod updates;
mod video;
use actions::Command as BrowserCommand;

struct WindowInner {
    marked: HashSet<Uuid>,
    mark_anchor: Option<Uuid>,
    last_active: HashMap<Uuid, std::time::Instant>,
    sleeping: HashMap<Uuid, Option<webkit6::WebViewSessionState>>,
    tabs: TabList,
    webviews: HashMap<Uuid, WebView>,
    user_content_managers: HashMap<Uuid, UserContentManager>,
    new_tab_views: HashMap<Uuid, GtkBox>,
    new_tab_compact: HashMap<Uuid, bool>,
    internal_views: HashMap<Uuid, SettingsPageHandle>,
    internal_routes: HashMap<Uuid, InternalRoute>,
    favicons: HashMap<Uuid, gdk::Texture>,
    history: HistoryStore,
    settings: Settings,
    spaces: SpaceStore,
    pins: PinStore,
    splits: SplitStore,
    sessions: HashMap<Uuid, NetworkSession>,
    active_space_id: Uuid,
    autocomplete_suggestions: Vec<Suggestion>,
    autocomplete_selected: Option<usize>,
    sidebar_visible: bool,
    sidebar_width: i32,
    is_incognito: bool,
    is_webapp: bool,
    website_blocker: WebsiteBlocker,
    shield_lists: ShieldLists,
    bookmarks: BookmarkStore,
    download_engine: DownloadEngine,
    userscripts: UserscriptStore,
    captured_media: HashMap<Uuid, Vec<CapturedMediaItem>>,
    recently_closed: RecentlyClosedStack,
    reader_tabs: HashSet<Uuid>,
    https_bypass: HttpsBypassAllowlist,
    pending_http: HashMap<Uuid, (String, String)>,
    blocked_sites: HashMap<Uuid, (String, BlockReason, String)>,
    pending_popup: Option<String>,
    vault: Rc<RefCell<VaultState>>,
    login_prompt: Option<logins::Prompt>,
    mcp_handle: Option<McpBridgeHandle>,
    mcp_consented_clients: HashMap<String, bool>,
    mcp_consent_busy: bool,
    mcp_pending_queue: VecDeque<PendingMcpCall>,
    update_preferences: crate::core::updates::Preferences,
    update_busy: bool,
    sharing: crate::core::devices::Sharing,
    last_shared: u64,
    sharing_busy: bool,
    sharing_error: bool,
    sync_in_flight: bool,
}

#[derive(Clone)]
struct BrowserController {
    self_weak: Weak<BrowserController>,
    app: Application,
    inner: Rc<RefCell<WindowInner>>,
    shield: ShieldManager,
    dusk: DuskManager,
    curtain: CurtainManager,
    window: ApplicationWindow,
    window_stack: gtk4::Stack,
    profile_ripple: ProfileRippleOverlay,
    last_theme_dark: Rc<Cell<bool>>,
    header_controls: Vec<(ToolbarItem, gtk4::Widget)>,
    start_toolbar_box: GtkBox,
    end_toolbar_box: GtkBox,
    header_bar: HeaderBar,
    toolbar_overflow: GtkBox,
    narrow_header: Rc<Cell<bool>>,
    address: Rc<chrome::AddressState>,
    root_paned: Paned,
    main_col: GtkBox,
    sidebar: GtkBox,
    sidebar_view: Rc<RefCell<Option<SidebarView>>>,
    tab_strip: GtkBox,
    strip_items: GtkBox,
    strip_menu: Popover,
    floating: Rc<RefCell<Option<video::FloatingVideo>>>,
    panel: GtkBox,
    panel_owner: Rc<RefCell<Option<String>>>,
    notice_label: Label,
    notice_serial: Rc<Cell<u64>>,
    sidebar_save_timer: Rc<RefCell<Option<glib::SourceId>>>,
    stage: SplitStage,
    address_entry: Entry,
    webapp_title_label: Label,
    back_btn: Button,
    forward_btn: Button,
    reload_btn: Button,
    site_shield_btn: Button,
    site_info: SiteInfoPopover,
    popup_revealer: gtk4::Revealer,
    popup_label: Label,
    vault_revealer: gtk4::Revealer,
    vault_label: Label,
    vault_save_btn: Button,
    agent_pill: GtkBox,
    translation_bar: TranslationBar,
    ai_panel: AiPanel,
    progress_bar: ProgressBar,
    history_path: std::path::PathBuf,
    zoom_label: Label,
    autocomplete_popover: Popover,
    autocomplete_box: GtkBox,
    find_bar: FindBar,
    downloads: DownloadManager,
    media_popover: MediaPopover,
    space_theme: SpaceThemeProvider,
    settings_shield_btn: Button,
    quick_reader_btn: Button,
    quick_dusk_btn: Button,
    quick_curtain_btn: Button,
    quick_reopen_btn: Button,
    quick_webapp_btn: Button,
    quick_theme_buttons: Vec<(ThemeMode, Button)>,
    split_btn: MenuButton,
    split_new_btn: Button,
    split_axis_btn: Button,
    split_unsplit_btn: Button,
}

#[derive(Clone)]
enum WindowLaunchMode {
    Normal,
    Incognito,
    WebApp(String),
}

thread_local! {
    // Remember only a regular browser. Desktop links never target a private
    // window or a site-specific web app.
    static REGULAR_WINDOW: RefCell<Weak<BrowserController>> = const { RefCell::new(Weak::new()) };
}

pub fn build_and_present(app: &Application) {
    present_urls(app, vec![], false);
}

pub fn build_incognito_and_present(app: &Application) {
    present_urls(app, vec![], true);
}

pub fn present_urls(app: &Application, urls: Vec<String>, private: bool) {
    let controller = if private {
        build_window(app, WindowLaunchMode::Incognito)
    } else {
        REGULAR_WINDOW.with(|slot| {
            let existing = slot
                .borrow()
                .upgrade()
                .filter(|c| c.window.application().is_some() && c.window.is_visible());
            existing.unwrap_or_else(|| {
                let window = build_window(app, WindowLaunchMode::Normal);
                *slot.borrow_mut() = Rc::downgrade(&window);
                window
            })
        })
    };
    for url in urls {
        let blank = controller
            .inner
            .borrow()
            .tabs
            .active()
            .is_some_and(|tab| tab.url.is_empty());
        if blank {
            controller.navigate_active(&url);
        } else {
            controller.open_url_in_new_tab(url);
        }
    }
    controller.window.present();
}

pub fn build_webapp_and_present(app: &Application, initial_url: String) {
    match validate_webapp_url(&initial_url) {
        Ok(valid_url) => {
            let _ = build_window(app, WindowLaunchMode::WebApp(valid_url));
        }
        Err(err) => {
            eprintln!("pane: ignoring invalid --app URL: {err}");
            build_and_present(app);
        }
    }
}

fn build_window(app: &Application, mode: WindowLaunchMode) -> Rc<BrowserController> {
    let incognito = matches!(mode, WindowLaunchMode::Incognito);
    let webapp_url = match &mode {
        WindowLaunchMode::WebApp(url) => Some(url.clone()),
        _ => None,
    };
    let is_webapp = webapp_url.is_some();

    if let Err(error) = register_icon_theme() {
        eprintln!("pane: failed to register bundled icons: {error}");
    }
    let space_theme = SpaceThemeProvider::new();

    let restored_session = if incognito || is_webapp {
        SessionData::default()
    } else {
        load_session(&session_path())
    };
    let restored_sidebar_width = clamp_sidebar_width(restored_session.sidebar_width);
    let settings = load_settings(&settings_path());
    let history_path = data_dir().join("history.json");
    let history = if incognito {
        HistoryStore::default()
    } else {
        HistoryStore::load(&history_path)
    };
    let bookmarks = BookmarkStore::load(&BookmarkStore::bookmarks_path());
    let recently_closed = RecentlyClosedStack {
        entries: restored_session.recently_closed.iter().cloned().collect(),
    };
    let spaces = SpaceStore::load(&SpaceStore::spaces_path());
    let website_blocker = WebsiteBlocker::load(&data_dir().join("website_blocker.json"));
    let shield_lists = ShieldLists::load(&data_dir().join("shield_lists.json"));
    let download_engine = DownloadEngine::load_default(settings.downloads.clone());
    let userscripts = UserscriptStore::load(&UserscriptStore::store_path());
    let additional_rules_json = shield_lists.compile_json().unwrap_or_else(|error| {
        eprintln!("pane: failed to compile saved Shield lists: {error}");
        "[]".to_string()
    });
    let active_space_id = spaces
        .get(restored_session.active_space_id)
        .map_or(PERSONAL_SPACE_ID, |space| space.id);
    let active_profile = spaces.get(active_space_id).map_or_else(
        ProfileThemeOverride::default,
        ProfileThemeOverride::from_space,
    );
    let theme_is_dark = space_theme.apply_profile(&settings.theme, active_profile);
    let last_theme_dark = Rc::new(Cell::new(theme_is_dark));
    let dusk = DuskManager::new(settings.dusk.clone(), theme_is_dark);
    let curtain = CurtainManager::new(CurtainStore::load(&CurtainStore::store_path()));
    let pins = PinStore::load(&PinStore::pins_path());
    let mut initial_vault = VaultState::default();
    if !incognito
        && !is_webapp
        && initial_vault.has_vault_file()
        && initial_vault.file_uses_keyring_seal()
        && probe_os_keyring_available()
    {
        let _ = initial_vault.unlock_with_os_keyring();
    }
    let vault = Rc::new(RefCell::new(initial_vault));
    let mcp_handle = if !incognito && !is_webapp && settings.mcp.enabled {
        McpBridgeHandle::start(default_socket_path()).ok()
    } else {
        None
    };
    let shield = ShieldManager::new_with_additional_rules(
        restored_session.shield_enabled,
        restored_session.shield_paused_hosts.clone(),
        additional_rules_json,
    );
    let network_session = if incognito {
        NetworkSession::new_ephemeral()
    } else {
        build_persistent_session()
    };
    let mut sessions = HashMap::new();
    sessions.insert(PERSONAL_SPACE_ID, network_session.clone());
    let tab_list = if let Some(url) = webapp_url {
        let tab = TabEntry::new_with_url(url, None, false);
        let tab_id = tab.id;
        TabList::from_restored(vec![tab], Some(tab_id))
    } else {
        let mut restored_tabs = restored_session.to_lazy_tabs();
        for tab in &mut restored_tabs {
            if spaces.get(tab.space_id).is_none() {
                tab.space_id = PERSONAL_SPACE_ID;
            }
        }
        if restored_session.version < SESSION_VERSION && active_space_id == PERSONAL_SPACE_ID {
            TabList::from_restored(restored_tabs, restored_session.active_tab_id)
        } else {
            TabList::from_restored_with_spaces(
                restored_tabs,
                active_space_id,
                restored_session.active_tab_id,
                restored_session.active_tab_by_space.clone(),
            )
        }
    };
    let valid_tabs: HashSet<_> = tab_list.tabs().iter().map(|tab| tab.id).collect();
    let restored_splits = if is_webapp {
        Vec::new()
    } else {
        restored_session
            .splits
            .iter()
            .filter(|split| {
                spaces.get(split.space_id).is_some()
                    && split.tabs.iter().all(|tab_id| {
                        tab_list
                            .get(*tab_id)
                            .is_some_and(|tab| tab.space_id == split.space_id)
                    })
            })
            .cloned()
            .collect()
    };
    let splits = SplitStore::from_restored(restored_splits, &valid_tabs);

    let window = ApplicationWindow::builder()
        .application(app)
        .title("Pane")
        .default_width(if is_webapp { 1080 } else { 1280 })
        .default_height(if is_webapp { 740 } else { 820 })
        .build();
    window.set_icon_name(Some("app.pane.Browser"));

    let sidebar_visible = !is_webapp && restored_session.sidebar_visible;
    let root_paned = Paned::new(Orientation::Horizontal);
    root_paned.add_css_class("pane-window");
    root_paned.add_css_class("pane-root-paned");
    if !sidebar_visible {
        root_paned.add_css_class("sidebar-hidden");
    }

    // --- Left vertical sidebar ---
    let sidebar = GtkBox::new(Orientation::Vertical, 0);
    sidebar.set_width_request(SIDEBAR_MIN_WIDTH);
    sidebar.set_overflow(gtk4::Overflow::Hidden);
    sidebar.set_visible(sidebar_visible);

    // --- Right main stage ---
    let main_col = GtkBox::new(Orientation::Vertical, 0);
    main_col.set_width_request(320);
    main_col.set_hexpand(true);
    main_col.set_vexpand(true);
    main_col.set_overflow(gtk4::Overflow::Hidden);

    let header_bar = HeaderBar::new();
    header_bar.set_show_title_buttons(true);
    header_bar.add_css_class("pane-headerbar");

    let toggle_sidebar_btn = icon_button("pane-sidebar-symbolic", "Toggle Sidebar (Ctrl+S)");

    let back_btn = icon_button("pane-back-symbolic", "Back (Alt+Left)");

    let forward_btn = icon_button("pane-forward-symbolic", "Forward (Alt+Right)");

    let reload_btn = icon_button("pane-reload-symbolic", "Reload (Ctrl+R)");

    let address_entry = Entry::new();
    address_entry.add_css_class("pane-address");
    address_entry.update_property(&[gtk4::accessible::Property::Label(
        "Search or enter a website address",
    )]);
    address_entry.set_hexpand(true);
    address_entry.set_placeholder_text(Some("Search or enter a website"));
    address_entry.set_width_chars(10);
    address_entry.set_max_width_chars(72);
    address_entry.set_icon_from_icon_name(EntryIconPosition::Primary, Some("pane-search-symbolic"));
    address_entry.set_icon_activatable(EntryIconPosition::Primary, true);
    address_entry
        .set_icon_tooltip_text(EntryIconPosition::Primary, Some("Search or enter website"));

    let site_shield_btn = icon_button(
        "pane-shield-on-symbolic",
        "Pause or resume Shield on this site",
    );

    let inspector_btn = icon_button("pane-inspector-symbolic", "Web Inspector (F12)");

    let settings_content = GtkBox::new(Orientation::Vertical, 8);
    settings_content.add_css_class("pane-settings-popover");
    settings_content.set_margin_top(12);
    settings_content.set_margin_bottom(12);
    settings_content.set_margin_start(12);
    settings_content.set_margin_end(12);
    settings_content.set_size_request(320, -1);

    // Reuse the actual toolbar controls here on narrow windows.
    let toolbar_overflow = GtkBox::new(Orientation::Horizontal, 8);
    toolbar_overflow.add_css_class("pane-toolbar-overflow");
    toolbar_overflow.set_halign(Align::Center);
    toolbar_overflow.set_visible(false);
    settings_content.append(&toolbar_overflow);

    // Zoom and appearance share the first row.
    let top_row = GtkBox::new(Orientation::Horizontal, 8);
    let zoom_row = GtkBox::new(Orientation::Horizontal, 4);
    zoom_row.add_css_class("pane-zoom-group");
    zoom_row.set_hexpand(true);
    let zoom_out_btn = icon_button("pane-minus-symbolic", "Zoom out (Ctrl+-)");
    let zoom_label = Label::new(Some("100%"));
    zoom_label.set_hexpand(true);
    let zoom_reset_btn = Button::new();
    zoom_reset_btn.add_css_class("flat");
    zoom_reset_btn.add_css_class("pane-nav-btn");
    label_icon_control(&zoom_reset_btn, "Reset Zoom (100%)");
    zoom_reset_btn.set_child(Some(&zoom_label));
    let zoom_in_btn = icon_button("pane-plus-symbolic", "Zoom in (Ctrl++)");
    zoom_row.append(&zoom_out_btn);
    zoom_row.append(&zoom_reset_btn);
    zoom_row.append(&zoom_in_btn);

    let quick_theme_row = GtkBox::new(Orientation::Horizontal, 4);
    quick_theme_row.add_css_class("pane-zoom-group");
    let mut quick_theme_buttons = Vec::new();
    for (title, mode) in [
        ("Auto", ThemeMode::System),
        ("Light", ThemeMode::Light),
        ("Dark", ThemeMode::Dark),
    ] {
        let button = Button::with_label(title);
        button.add_css_class("flat");
        button.add_css_class("pane-qs-seg");
        if settings.theme.mode == mode && settings.theme.active_custom_theme_id.is_none() {
            button.add_css_class("selected");
        }
        quick_theme_buttons.push((mode, button.clone()));
        quick_theme_row.append(&button);
    }
    top_row.append(&zoom_row);
    top_row.append(&quick_theme_row);
    settings_content.append(&top_row);

    // Page tools
    let qs_grid = Grid::new();
    qs_grid.set_row_spacing(4);
    qs_grid.set_column_spacing(8);
    qs_grid.set_column_homogeneous(true);

    let settings_shield_btn = qs_tile_button("pane-m3-shield-symbolic", "Shield: On");
    let quick_dusk_btn = qs_tile_button("pane-m3-dusk-symbolic", "Dusk: Off");
    let quick_reader_btn = qs_tile_button("pane-m3-reader-symbolic", "Reader");
    quick_reader_btn.set_tooltip_text(Some("Reader Mode (Ctrl+Alt+R)"));
    let quick_curtain_btn = qs_tile_button("pane-m3-curtain-symbolic", "Hide Items");
    quick_curtain_btn.set_tooltip_text(Some("Hide Distracting Items (Ctrl+Shift+H)"));
    let quick_translate_btn = qs_tile_button("pane-m3-translate-symbolic", "Translate");
    quick_translate_btn.set_tooltip_text(Some("Translate Page (Ctrl+Shift+L)"));
    let quick_webapp_btn = qs_tile_button("pane-m3-webapp-symbolic", "Install App");

    qs_grid.attach(&settings_shield_btn, 0, 0, 1, 1);
    qs_grid.attach(&quick_dusk_btn, 1, 0, 1, 1);
    qs_grid.attach(&quick_reader_btn, 0, 1, 1, 1);
    qs_grid.attach(&quick_curtain_btn, 1, 1, 1, 1);
    qs_grid.attach(&quick_translate_btn, 0, 2, 1, 1);
    qs_grid.attach(&quick_webapp_btn, 1, 2, 1, 1);
    settings_content.append(&quick_settings_heading("Page tools"));
    settings_content.append(&qs_grid);

    // Library shortcuts
    let lib_divider = GtkBox::new(Orientation::Horizontal, 0);
    lib_divider.add_css_class("pane-section-divider");
    settings_content.append(&lib_divider);

    settings_content.append(&quick_settings_heading("Library"));
    let lib_row = GtkBox::new(Orientation::Horizontal, 4);
    lib_row.set_homogeneous(true);
    let quick_bookmarks_mgr_btn = qs_mini_button("pane-m3-bookmarks-symbolic", "Bookmarks");
    quick_bookmarks_mgr_btn.set_tooltip_text(Some("Bookmarks Manager (Ctrl+Shift+B)"));
    let quick_downloads_btn = qs_mini_button("pane-m3-downloads-symbolic", "Downloads");
    let quick_scripts_btn = qs_mini_button("pane-m3-scripts-symbolic", "Scripts");
    let quick_ai_btn = qs_mini_button("pane-m3-sparkle-symbolic", "Local AI");
    quick_ai_btn.set_tooltip_text(Some("Local AI Side Panel (Ctrl+Shift+A)"));
    lib_row.append(&quick_bookmarks_mgr_btn);
    lib_row.append(&quick_downloads_btn);
    lib_row.append(&quick_scripts_btn);
    lib_row.append(&quick_ai_btn);
    settings_content.append(&lib_row);

    // Bottom footer: Full Settings, Incognito, Reopen Closed Tab
    let foot_divider = GtkBox::new(Orientation::Horizontal, 0);
    foot_divider.add_css_class("pane-section-divider");
    settings_content.append(&foot_divider);

    let foot_row = GtkBox::new(Orientation::Horizontal, 8);
    let open_settings_btn = qs_tile_button("pane-m3-settings-symbolic", "Settings");
    open_settings_btn.set_hexpand(true);
    open_settings_btn.set_tooltip_text(Some("Open Full Settings (Ctrl+,)"));
    let incognito_btn = qs_tile_button("pane-m3-incognito-symbolic", "Incognito");
    incognito_btn.set_hexpand(true);
    incognito_btn.set_tooltip_text(Some("New Incognito Window (Ctrl+Shift+N)"));
    let quick_reopen_btn = icon_button(
        "pane-m3-reopen-symbolic",
        "Reopen Closed Tab (Ctrl+Shift+T)",
    );
    quick_reopen_btn.add_css_class("pane-qs-icon-btn");
    foot_row.append(&open_settings_btn);
    foot_row.append(&incognito_btn);
    foot_row.append(&quick_reopen_btn);
    settings_content.append(&foot_row);

    let settings_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .propagate_natural_height(true)
        .max_content_height(480)
        .child(&settings_content)
        .build();

    let settings_popover = Popover::new();
    settings_popover.add_css_class("pane-quick-popover");
    settings_popover.set_child(Some(&settings_scroll));
    let settings_btn = MenuButton::new();
    settings_btn.set_child(Some(&icon_image("pane-settings-symbolic", 16)));
    label_icon_control(&settings_btn, "Quick Settings");
    settings_btn.add_css_class("flat");
    settings_btn.add_css_class("pane-nav-btn");
    settings_btn.set_popover(Some(&settings_popover));

    let split_new_btn = left_aligned_flat_button("Split Active Tab", "pane-split-menu-action");
    let split_axis_btn =
        left_aligned_flat_button("Change Split Direction", "pane-split-menu-action");
    let split_unsplit_btn =
        left_aligned_flat_button("Unsplit Active Pane", "pane-split-menu-action");
    let split_menu = GtkBox::new(Orientation::Vertical, 2);
    split_menu.add_css_class("pane-split-menu");
    split_menu.append(&split_new_btn);
    split_menu.append(&split_axis_btn);
    split_menu.append(&split_unsplit_btn);
    let split_popover = Popover::new();
    split_popover.set_child(Some(&split_menu));
    let split_btn = MenuButton::new();
    split_btn.set_child(Some(&icon_image("pane-split-h-symbolic", 16)));
    label_icon_control(&split_btn, "Split View (Ctrl+Shift+D)");
    split_btn.add_css_class("flat");
    split_btn.add_css_class("pane-nav-btn");
    split_btn.set_popover(Some(&split_popover));

    let start_toolbar_box = GtkBox::new(Orientation::Horizontal, 2);
    start_toolbar_box.add_css_class("pane-toolbar");
    for widget in [
        toggle_sidebar_btn.clone().upcast::<gtk4::Widget>(),
        back_btn.clone().upcast(),
        forward_btn.clone().upcast(),
        reload_btn.clone().upcast(),
    ] {
        start_toolbar_box.append(&widget);
    }
    let end_toolbar_box = GtkBox::new(Orientation::Horizontal, 2);
    end_toolbar_box.add_css_class("pane-toolbar");
    let incognito_badge = Label::new(Some("Incognito"));
    incognito_badge.add_css_class("pane-incognito-badge");
    incognito_badge.set_visible(incognito);
    let agent_pill = GtkBox::new(Orientation::Horizontal, 4);
    agent_pill.add_css_class("pane-agent-pill");
    let agent_pill_label = Label::new(Some("Coding Agent Active"));
    let agent_disconnect_btn = Button::with_label("Disconnect");
    agent_disconnect_btn.add_css_class("flat");
    agent_disconnect_btn.add_css_class("pane-agent-pill-btn");
    agent_pill.append(&agent_pill_label);
    agent_pill.append(&agent_disconnect_btn);
    agent_pill.set_visible(false);
    let webapp_open_full_btn = Button::with_label("Open in Pane");
    webapp_open_full_btn.add_css_class("flat");
    webapp_open_full_btn.add_css_class("pane-outlined-action");
    webapp_open_full_btn.set_visible(is_webapp);
    for widget in [
        site_shield_btn.clone().upcast::<gtk4::Widget>(),
        inspector_btn.clone().upcast(),
        split_btn.clone().upcast(),
        webapp_open_full_btn.clone().upcast(),
        settings_btn.clone().upcast(),
    ] {
        end_toolbar_box.append(&widget);
    }
    let webapp_title_label = Label::new(Some("Pane App"));
    webapp_title_label.add_css_class("pane-webapp-title");
    webapp_title_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);

    header_bar.pack_start(&start_toolbar_box);
    if is_webapp {
        header_bar.set_title_widget(Some(&webapp_title_label));
        toggle_sidebar_btn.set_visible(false);
        site_shield_btn.set_visible(false);
        inspector_btn.set_visible(false);
        split_btn.set_visible(false);
    } else {
        header_bar.set_title_widget(Some(&crate::ui::clamp::centered(&address_entry, 680)));
    }
    header_bar.pack_end(&end_toolbar_box);
    header_bar.pack_end(&agent_pill);
    if incognito {
        header_bar.add_css_class("pane-private");
        header_bar.pack_end(&incognito_badge);
    }

    let progress_bar = ProgressBar::new();
    progress_bar.add_css_class("pane-progress");
    progress_bar.set_visible(false);

    let stage = SplitStage::new();
    stage.set_sidebar_visible(sidebar_visible);

    let find_bar = FindBar::new();
    let tab_strip = GtkBox::new(Orientation::Horizontal, 4);
    tab_strip.add_css_class("pane-tab-strip");
    let strip_items = GtkBox::new(Orientation::Horizontal, 4);
    strip_items.set_hexpand(true);
    tab_strip.append(
        &ScrolledWindow::builder()
            .child(&strip_items)
            .hexpand(true)
            .hscrollbar_policy(gtk4::PolicyType::Automatic)
            .vscrollbar_policy(gtk4::PolicyType::Never)
            .build(),
    );
    let strip_add = icon_button("pane-plus-symbolic", "New tab");
    tab_strip.append(&strip_add);
    let strip_menu = Popover::new();
    strip_menu.set_parent(&tab_strip);
    main_col.append(&tab_strip);
    main_col.append(&progress_bar);
    main_col.append(&find_bar.widget());
    let popup_revealer = gtk4::Revealer::new();
    popup_revealer.set_transition_type(gtk4::RevealerTransitionType::SlideDown);
    popup_revealer.set_transition_duration(STRUCTURAL_MS);
    popup_revealer.set_reveal_child(false);
    popup_revealer.set_visible(false);
    popup_revealer.connect_child_revealed_notify(|rev| {
        if !rev.reveals_child() && !rev.is_child_revealed() {
            rev.set_visible(false);
        }
    });
    let popup_row = GtkBox::new(Orientation::Horizontal, 8);
    popup_row.add_css_class("pane-popup-notice");
    let popup_label = Label::new(Some(""));
    popup_label.set_hexpand(true);
    popup_label.set_halign(Align::Start);
    let popup_allow_btn = Button::with_label("Allow once");
    popup_allow_btn.add_css_class("flat");
    popup_allow_btn.add_css_class("pane-settings-action");
    let popup_dismiss_btn = Button::with_label("Dismiss");
    popup_dismiss_btn.add_css_class("flat");
    popup_dismiss_btn.add_css_class("pane-settings-action");
    popup_row.append(&popup_label);
    popup_row.append(&popup_allow_btn);
    popup_row.append(&popup_dismiss_btn);
    popup_revealer.set_child(Some(&popup_row));
    main_col.append(&popup_revealer);

    let vault_revealer = gtk4::Revealer::new();
    vault_revealer.set_transition_type(gtk4::RevealerTransitionType::SlideDown);
    vault_revealer.set_transition_duration(STRUCTURAL_MS);
    vault_revealer.set_reveal_child(false);
    vault_revealer.set_visible(false);
    vault_revealer.connect_child_revealed_notify(|rev| {
        if !rev.reveals_child() && !rev.is_child_revealed() {
            rev.set_visible(false);
        }
    });
    let vault_row = GtkBox::new(Orientation::Horizontal, 8);
    vault_row.add_css_class("pane-popup-notice");
    let vault_label = Label::new(Some(""));
    vault_label.set_hexpand(true);
    vault_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    vault_label.set_halign(Align::Start);
    let vault_save_btn = Button::with_label("Save Login");
    vault_save_btn.add_css_class("flat");
    vault_save_btn.add_css_class("pane-settings-action");
    let vault_dismiss_btn = Button::with_label("Not Now");
    vault_dismiss_btn.add_css_class("flat");
    vault_dismiss_btn.add_css_class("pane-settings-action");
    vault_row.append(&vault_label);
    vault_row.append(&vault_save_btn);
    vault_row.append(&vault_dismiss_btn);
    vault_revealer.set_child(Some(&vault_row));
    main_col.append(&vault_revealer);

    let autocomplete_box = GtkBox::new(Orientation::Vertical, 2);
    autocomplete_box.add_css_class("pane-autocomplete");
    let autocomplete_popover = Popover::new();
    autocomplete_popover.set_autohide(false);
    autocomplete_popover.set_has_arrow(false);
    autocomplete_popover.set_child(Some(&autocomplete_box));
    autocomplete_popover.set_parent(&address_entry);

    if settings.sidebar_side == SidebarSide::Left {
        root_paned.set_start_child(Some(&sidebar));
        root_paned.set_end_child(Some(&main_col));
        root_paned.set_resize_start_child(false);
        root_paned.set_shrink_start_child(false);
        root_paned.set_resize_end_child(true);
        root_paned.set_shrink_end_child(false);
        root_paned.set_position(restored_sidebar_width);
    } else {
        root_paned.set_start_child(Some(&main_col));
        root_paned.set_end_child(Some(&sidebar));
        root_paned.set_resize_start_child(true);
        root_paned.set_shrink_start_child(false);
        root_paned.set_resize_end_child(false);
        root_paned.set_shrink_end_child(false);
    }
    let window_stack = gtk4::Stack::new();
    window_stack.set_transition_type(gtk4::StackTransitionType::Crossfade);
    window_stack.set_transition_duration(STRUCTURAL_MS);
    window_stack.add_named(&root_paned, Some("browser"));
    window_stack.set_visible_child_name("browser");
    let profile_ripple = ProfileRippleOverlay::new();
    let root_overlay = gtk4::Overlay::new();
    root_overlay.set_child(Some(&window_stack));
    root_overlay.add_overlay(profile_ripple.widget());
    let notice_label = Label::new(None);
    notice_label.set_wrap(true);
    notice_label.set_max_width_chars(66);
    notice_label.add_css_class("pane-toast");
    notice_label.set_halign(Align::Center);
    notice_label.set_valign(Align::End);
    notice_label.set_can_target(false);
    notice_label.set_visible(false);
    root_overlay.add_overlay(&notice_label);
    window.set_child(Some(&root_overlay));
    window.set_titlebar(Some(&header_bar));

    let panel = GtkBox::new(Orientation::Vertical, 4);
    panel.set_width_request(336);
    panel.add_css_class("pane-web-panel");
    panel.set_visible(false);
    let initial_sidebar_side = settings.sidebar_side;
    let controller = Rc::new_cyclic(|weak: &Weak<BrowserController>| {
        let downloads = DownloadManager::new(
            &network_session,
            Rc::new({
                let weak = weak.clone();
                move || {
                    if let Some(ctrl) = weak.upgrade() {
                        ctrl.open_settings_tab("pane://downloads");
                    }
                }
            }),
        );
        let media_popover = MediaPopover::new(MediaPopoverCallbacks {
            save_dir: {
                let weak = weak.clone();
                Rc::new(move || {
                    weak.upgrade()
                        .map(|c| c.inner.borrow().settings.downloads.effective_dir())
                        .unwrap_or_else(crate::core::downloads::default_download_dir)
                })
            },
            on_queue_multipart: {
                let weak = weak.clone();
                Rc::new(move |url, filename| {
                    if let Some(ctrl) = weak.upgrade() {
                        ctrl.queue_multipart_download(&url, filename.as_deref());
                    }
                })
            },
        });
        let translation_bar = TranslationBar::new(TranslationBarCallbacks {
            on_translate: {
                let weak = weak.clone();
                Rc::new(move |source, target| {
                    if let Some(ctrl) = weak.upgrade() {
                        ctrl.translate_active_page(source, target);
                    }
                })
            },
            on_restore: {
                let weak = weak.clone();
                Rc::new(move || {
                    if let Some(ctrl) = weak.upgrade() {
                        ctrl.restore_active_translation();
                    }
                })
            },
        });
        let ai_panel = AiPanel::new(AiPanelCallbacks {
            on_summarize: {
                let weak = weak.clone();
                Rc::new(move || {
                    if let Some(ctrl) = weak.upgrade() {
                        ctrl.run_ai_prompt(
                            "Summarize the key points of this webpage concisely using bullet points.",
                            true,
                        );
                    }
                })
            },
            on_ask: {
                let weak = weak.clone();
                Rc::new(move |question| {
                    if let Some(ctrl) = weak.upgrade() {
                        ctrl.run_ai_prompt(&question, false);
                    }
                })
            },
            on_open_settings: {
                let weak = weak.clone();
                Rc::new(move || {
                    if let Some(ctrl) = weak.upgrade() {
                        ctrl.open_settings_tab(InternalRoute::SettingsSync.url());
                    }
                })
            },
        });
        BrowserController {
            self_weak: weak.clone(),
            app: app.clone(),
            inner: Rc::new(RefCell::new(WindowInner {
                marked: HashSet::new(),
                mark_anchor: None,
                last_active: HashMap::new(),
                sleeping: HashMap::new(),
                tabs: tab_list,
                webviews: HashMap::new(),
                user_content_managers: HashMap::new(),
                new_tab_views: HashMap::new(),
                new_tab_compact: HashMap::new(),
                internal_views: HashMap::new(),
                internal_routes: HashMap::new(),
                favicons: HashMap::new(),
                history,
                settings,
                spaces,
                pins,
                splits,
                sessions,
                active_space_id,
                autocomplete_suggestions: Vec::new(),
                autocomplete_selected: None,
                sidebar_visible,
                sidebar_width: restored_sidebar_width,
                is_incognito: incognito,
                is_webapp,
                website_blocker,
                shield_lists,
                bookmarks,
                download_engine,
                userscripts,
                captured_media: HashMap::new(),
                recently_closed,
                reader_tabs: HashSet::new(),
                https_bypass: HttpsBypassAllowlist::default(),
                pending_http: HashMap::new(),
                blocked_sites: HashMap::new(),
                pending_popup: None,
                vault,
                login_prompt: None,
                mcp_handle,
                mcp_consented_clients: HashMap::new(),
                mcp_consent_busy: false,
                mcp_pending_queue: VecDeque::new(),
                update_preferences: if incognito || is_webapp {
                    Default::default()
                } else {
                    crate::core::updates::Preferences::load()
                },
                update_busy: false,
                sharing: if incognito || is_webapp {
                    Default::default()
                } else {
                    crate::core::devices::Sharing::load()
                },
                last_shared: 0,
                sharing_busy: false,
                sharing_error: false,
                sync_in_flight: false,
            })),
            shield,
            dusk,
            curtain,
            window: window.clone(),
            window_stack: window_stack.clone(),
            profile_ripple: profile_ripple.clone(),
            last_theme_dark: last_theme_dark.clone(),
            start_toolbar_box,
            end_toolbar_box,
            header_bar: header_bar.clone(),
            toolbar_overflow,
            narrow_header: Rc::new(Cell::new(false)),
            address: Rc::new(chrome::AddressState::default()),
            header_controls: vec![
                (
                    ToolbarItem::SidebarToggle,
                    toggle_sidebar_btn.clone().upcast(),
                ),
                (ToolbarItem::Back, back_btn.clone().upcast()),
                (ToolbarItem::Forward, forward_btn.clone().upcast()),
                (ToolbarItem::Reload, reload_btn.clone().upcast()),
                (ToolbarItem::Shield, site_shield_btn.clone().upcast()),
                (ToolbarItem::Downloads, downloads.button().clone().upcast()),
                (ToolbarItem::Inspector, inspector_btn.clone().upcast()),
                (ToolbarItem::Split, split_btn.clone().upcast()),
                (ToolbarItem::Settings, settings_btn.clone().upcast()),
            ],
            root_paned: root_paned.clone(),
            main_col: main_col.clone(),
            sidebar,
            sidebar_view: Rc::new(RefCell::new(None)),
            tab_strip,
            strip_items,
            strip_menu,
            floating: Rc::new(RefCell::new(None)),
            panel,
            panel_owner: Rc::new(RefCell::new(None)),
            notice_label,
            notice_serial: Rc::new(Cell::new(0)),
            sidebar_save_timer: Rc::new(RefCell::new(None)),
            stage,
            address_entry: address_entry.clone(),
            webapp_title_label,
            back_btn,
            forward_btn,
            reload_btn,
            site_shield_btn,
            site_info: SiteInfoPopover::new(
                &address_entry,
                SiteInfoCallbacks {
                    on_toggle_shield: {
                        let weak = weak.clone();
                        Rc::new(move || {
                            if let Some(ctrl) = weak.upgrade() {
                                ctrl.toggle_shield_for_active_site();
                            }
                        })
                    },
                    on_clear_site_data: {
                        let weak = weak.clone();
                        Rc::new(move || {
                            if let Some(ctrl) = weak.upgrade() {
                                ctrl.clear_active_site_data();
                            }
                        })
                    },
                    on_toggle_bookmark: {
                        let weak = weak.clone();
                        Rc::new(move || {
                            if let Some(ctrl) = weak.upgrade() {
                                ctrl.toggle_active_bookmark();
                            }
                        })
                    },
                    on_toggle_dusk_site: {
                        let weak = weak.clone();
                        Rc::new(move || {
                            if let Some(ctrl) = weak.upgrade() {
                                ctrl.toggle_dusk_for_active_site();
                            }
                        })
                    },
                    on_start_curtain: {
                        let weak = weak.clone();
                        Rc::new(move || {
                            if let Some(ctrl) = weak.upgrade() {
                                ctrl.start_curtain_picker();
                            }
                        })
                    },
                    on_reset_curtain: {
                        let weak = weak.clone();
                        Rc::new(move || {
                            if let Some(ctrl) = weak.upgrade() {
                                ctrl.reset_curtain_for_active_site();
                            }
                        })
                    },
                    on_create_webapp: {
                        let weak = weak.clone();
                        Rc::new(move || {
                            if let Some(ctrl) = weak.upgrade() {
                                ctrl.prompt_create_webapp();
                            }
                        })
                    },
                    on_open_media: {
                        let weak = weak.clone();
                        Rc::new(move || {
                            if let Some(ctrl) = weak.upgrade() {
                                ctrl.media_popover.show();
                            }
                        })
                    },
                    on_vault_action: {
                        let weak = weak.clone();
                        Rc::new(move || {
                            if let Some(ctrl) = weak.upgrade() {
                                ctrl.handle_site_info_vault_action();
                            }
                        })
                    },
                },
            ),
            popup_revealer,
            popup_label,
            vault_revealer,
            vault_label,
            vault_save_btn: vault_save_btn.clone(),
            agent_pill,
            translation_bar,
            ai_panel,
            progress_bar,
            history_path,
            zoom_label,
            autocomplete_popover,
            autocomplete_box,
            find_bar,
            downloads,
            media_popover,
            space_theme,
            settings_shield_btn: settings_shield_btn.clone(),
            quick_reader_btn: quick_reader_btn.clone(),
            quick_dusk_btn: quick_dusk_btn.clone(),
            quick_curtain_btn: quick_curtain_btn.clone(),
            quick_reopen_btn: quick_reopen_btn.clone(),
            quick_webapp_btn: quick_webapp_btn.clone(),
            quick_theme_buttons: quick_theme_buttons.clone(),
            split_btn,
            split_new_btn,
            split_axis_btn,
            split_unsplit_btn,
        }
    });
    {
        let weak = Rc::downgrade(&controller);
        strip_add.connect_clicked(move |_| {
            if let Some(c) = weak.upgrade() {
                c.open_blank_tab();
            }
        });
    }
    for (index, (name, icon, cmd)) in [
        ("Tabs", "pane-page-symbolic", BrowserCommand::Tabs),
        ("History", "pane-restore-symbolic", BrowserCommand::History),
        ("Commands", "pane-search-symbolic", BrowserCommand::Palette),
        ("Tools", "pane-sliders-symbolic", BrowserCommand::Tools),
        ("Print", "pane-page-symbolic", BrowserCommand::Print),
        ("Save PDF", "pane-download-symbolic", BrowserCommand::Pdf),
        ("Screenshot", "pane-page-symbolic", BrowserCommand::Capture),
        (
            "Full page",
            "pane-page-symbolic",
            BrowserCommand::FullCapture,
        ),
        (
            "Float video",
            "pane-split-h-symbolic",
            BrowserCommand::Video,
        ),
        ("Side panel", "pane-sidebar-symbolic", BrowserCommand::Panel),
        (
            "Save article",
            "pane-bookmark-symbolic",
            BrowserCommand::ReadLater,
        ),
        (
            "Reading list",
            "pane-m3-reader-symbolic",
            BrowserCommand::Reading,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let b = qs_tile_button(icon, name);
        let popover = settings_popover.downgrade();
        let weak = Rc::downgrade(&controller);
        b.connect_clicked(move |_| {
            if let Some(popover) = popover.upgrade() {
                popover.popdown();
            }
            if let Some(c) = weak.upgrade() {
                c.run_command(cmd);
            }
        });
        qs_grid.attach(&b, index as i32 % 2, 3 + index as i32 / 2, 1, 1);
    }
    controller.downloads.button().set_visible(!is_webapp);
    controller.media_popover.button().set_visible(!is_webapp);
    controller.end_toolbar_box.insert_child_after(
        &controller.downloads.button(),
        Some(&controller.site_shield_btn),
    );
    controller.end_toolbar_box.insert_child_after(
        &controller.media_popover.button(),
        Some(&controller.downloads.button()),
    );
    controller
        .main_col
        .append(controller.translation_bar.widget());
    let content_row = GtkBox::new(Orientation::Horizontal, 0);
    content_row.set_hexpand(true);
    content_row.set_vexpand(true);
    let browsing_panes = Paned::new(Orientation::Horizontal);
    browsing_panes.set_hexpand(true);
    browsing_panes.set_start_child(Some(&controller.stage.widget()));
    browsing_panes.set_end_child(Some(&controller.panel));
    browsing_panes.set_resize_end_child(false);
    browsing_panes.set_shrink_end_child(false);
    content_row.append(&browsing_panes);
    content_row.append(controller.ai_panel.widget());
    controller.main_col.append(&content_row);

    let sidebar_view = SidebarView::new(make_sidebar_callbacks(&controller));
    controller.sidebar.append(&sidebar_view.widget());
    *controller.sidebar_view.borrow_mut() = Some(sidebar_view);

    let settings_controls = [
        zoom_out_btn.clone(),
        zoom_in_btn.clone(),
        zoom_reset_btn.clone(),
        settings_shield_btn.clone(),
    ];
    controller.wire_controls(&toggle_sidebar_btn, &inspector_btn, &settings_controls);
    for (mode, button) in quick_theme_buttons {
        let ctrl = controller.clone();
        button.connect_clicked(move |_| ctrl.set_theme_mode(mode));
    }
    {
        let ctrl = controller.clone();
        let popover = settings_popover.clone();
        open_settings_btn.connect_clicked(move |_| {
            popover.popdown();
            ctrl.open_settings_tab("pane://settings");
        });
    }
    {
        let ctrl = controller.clone();
        let popover = settings_popover.clone();
        incognito_btn.connect_clicked(move |_| {
            popover.popdown();
            build_incognito_and_present(&ctrl.app);
        });
    }
    {
        let ctrl = controller.clone();
        let popover = settings_popover.clone();
        quick_reader_btn.connect_clicked(move |_| {
            popover.popdown();
            ctrl.toggle_reader_mode();
        });
    }
    {
        let ctrl = controller.clone();
        let popover = settings_popover.clone();
        quick_dusk_btn.connect_clicked(move |_| {
            popover.popdown();
            ctrl.toggle_dusk_global();
        });
    }
    {
        let ctrl = controller.clone();
        let popover = settings_popover.clone();
        quick_curtain_btn.connect_clicked(move |_| {
            popover.popdown();
            ctrl.start_curtain_picker();
        });
    }
    {
        let ctrl = controller.clone();
        let popover = settings_popover.clone();
        quick_translate_btn.connect_clicked(move |_| {
            popover.popdown();
            ctrl.toggle_translation_bar();
        });
    }
    {
        let ctrl = controller.clone();
        let popover = settings_popover.clone();
        quick_bookmarks_mgr_btn.connect_clicked(move |_| {
            popover.popdown();
            ctrl.open_settings_tab("pane://bookmarks");
        });
    }
    {
        let ctrl = controller.clone();
        let popover = settings_popover.clone();
        quick_downloads_btn.connect_clicked(move |_| {
            popover.popdown();
            ctrl.open_settings_tab("pane://downloads");
        });
    }
    {
        let ctrl = controller.clone();
        let popover = settings_popover.clone();
        quick_scripts_btn.connect_clicked(move |_| {
            popover.popdown();
            ctrl.open_settings_tab("pane://scripts");
        });
    }
    {
        let ctrl = controller.clone();
        let popover = settings_popover.clone();
        quick_ai_btn.connect_clicked(move |_| {
            popover.popdown();
            ctrl.toggle_ai_panel();
        });
    }
    {
        let ctrl = controller.clone();
        let popover = settings_popover.clone();
        quick_reopen_btn.connect_clicked(move |_| {
            popover.popdown();
            ctrl.reopen_last_closed_tab();
        });
    }
    {
        let ctrl = controller.clone();
        let popover = settings_popover.clone();
        quick_webapp_btn.connect_clicked(move |_| {
            popover.popdown();
            ctrl.prompt_create_webapp();
        });
    }
    {
        let ctrl = controller.clone();
        webapp_open_full_btn.connect_clicked(move |_| {
            let url = ctrl
                .inner
                .borrow()
                .tabs
                .active()
                .map(|t| t.url.clone())
                .unwrap_or_default();
            present_urls(
                &ctrl.app,
                crate::core::reading::web_address(&url)
                    .into_iter()
                    .collect(),
                false,
            );
        });
    }
    {
        let ctrl = controller.clone();
        address_entry.connect_icon_press(move |_, position| match position {
            EntryIconPosition::Primary => ctrl.site_info.show(),
            EntryIconPosition::Secondary => ctrl.toggle_reader_mode(),
            _ => {}
        });
    }
    {
        let ctrl = controller.clone();
        popup_allow_btn.connect_clicked(move |_| {
            let url = ctrl.inner.borrow_mut().pending_popup.take();
            ctrl.popup_revealer.set_reveal_child(false);
            if let Some(url) = url {
                ctrl.open_url_in_new_tab(url);
            }
        });
    }
    {
        let ctrl = controller.clone();
        popup_dismiss_btn.connect_clicked(move |_| {
            ctrl.inner.borrow_mut().pending_popup = None;
            ctrl.popup_revealer.set_reveal_child(false);
        });
    }
    {
        let ctrl = controller.clone();
        vault_save_btn.connect_clicked(move |_| {
            ctrl.accept_login_prompt();
        });
    }
    {
        let ctrl = controller.clone();
        vault_dismiss_btn.connect_clicked(move |_| {
            ctrl.dismiss_login();
        });
    }
    {
        let ctrl = controller.clone();
        agent_disconnect_btn.connect_clicked(move |_| {
            ctrl.disconnect_mcp_agent();
        });
    }
    {
        let weak = Rc::downgrade(&controller);
        glib::timeout_add_local(Duration::from_millis(50), move || {
            let Some(ctrl) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            ctrl.poll_mcp_bridge();
            glib::ControlFlow::Continue
        });
    }
    {
        let weak = Rc::downgrade(&controller);
        glib::timeout_add_local(Duration::from_secs(5), move || {
            let Some(ctrl) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if ctrl.window.application().is_none() {
                return glib::ControlFlow::Break;
            }
            ctrl.automatic_update_if_due();
            ctrl.publish_tabs_if_due();
            ctrl.maybe_trigger_periodic_sync();
            glib::ControlFlow::Continue
        });
    }
    {
        let weak = Rc::downgrade(&controller);
        glib::timeout_add_local(Duration::from_secs(30), move || {
            let Some(c) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if c.window.application().is_none() {
                return glib::ControlFlow::Break;
            }
            c.sleep_background(true);
            glib::ControlFlow::Continue
        });
    }
    controller.wire_shortcuts();
    controller.wire_chrome();
    controller.apply_toolbar_settings();

    let initial_settings = controller.inner.borrow().settings.clone();
    if !incognito
        && !is_webapp
        && initial_settings.onboarding_completed_version < CURRENT_ONBOARDING_VERSION
    {
        controller.open_welcome_setup();
    }

    let initializing_sidebar_pos = Rc::new(Cell::new(true));
    {
        let ctrl = controller.clone();
        let initializing = initializing_sidebar_pos.clone();
        root_paned.connect_position_notify(move |paned| {
            let (sidebar_visible, side) = {
                let inner = ctrl.inner.borrow();
                (inner.sidebar_visible, inner.settings.sidebar_side)
            };
            if !sidebar_visible || initializing.get() {
                return;
            }
            let pos = paned.position();
            let width = match side {
                SidebarSide::Left => pos,
                SidebarSide::Right => paned.width().saturating_sub(pos),
            };
            let clamped = clamp_sidebar_width(width);
            let clamped_pos = match side {
                SidebarSide::Left => clamped,
                SidebarSide::Right => (paned.width() - clamped).max(320),
            };
            if pos != clamped_pos {
                paned.set_position(clamped_pos);
                return;
            }
            let changed = {
                let mut inner = ctrl.inner.borrow_mut();
                if inner.sidebar_width != clamped {
                    inner.sidebar_width = clamped;
                    true
                } else {
                    false
                }
            };
            if changed {
                ctrl.schedule_persist_session();
            }
        });
    }
    {
        let paned = root_paned.clone();
        let initializing = initializing_sidebar_pos.clone();
        glib::idle_add_local_once(move || {
            let position = match initial_sidebar_side {
                SidebarSide::Left => restored_sidebar_width,
                SidebarSide::Right => (paned.width() - restored_sidebar_width).max(320),
            };
            paned.set_position(position);
            initializing.set(false);
        });
    }

    // Activate only the saved active tab — every other restored tab stays lazy until clicked.
    let active_id = controller.inner.borrow().tabs.active_id();
    if let Some(active_id) = active_id {
        controller.activate_tab(active_id, false);
    } else {
        controller.refresh_ui();
    }

    // Save session cleanly on window close.
    {
        let ctrl = controller.clone();
        window.connect_close_request(move |_| {
            if let Some(source_id) = ctrl.sidebar_save_timer.borrow_mut().take() {
                source_id.remove();
            }
            ctrl.close_panel();
            ctrl.unfloat();
            ctrl.persist_session();
            let clear_on_exit = {
                let inner = ctrl.inner.borrow();
                !inner.is_incognito && !inner.is_webapp && inner.settings.privacy.clear_on_exit
            };
            if clear_on_exit {
                ctrl.clear_browsing_data(ClearBrowsingDataOptions {
                    history: true,
                    cookies_and_site_data: true,
                    cache: true,
                    downloads: false,
                });
            }
            glib::Propagation::Proceed
        });
    }

    window.present();

    // Focus the address bar automatically when starting on a blank tab.
    let is_blank = controller
        .inner
        .borrow()
        .tabs
        .active()
        .is_some_and(|t| t.url.is_empty());
    if is_blank {
        controller.focus_address_bar();
    }
    controller
}

fn make_sidebar_callbacks(controller: &Rc<BrowserController>) -> SidebarCallbacks {
    let weak = Rc::downgrade(controller);
    SidebarCallbacks {
        on_tab_action: {
            let weak = weak.clone();
            Rc::new(move |action| {
                if let Some(c) = weak.upgrade() {
                    c.tab_action(action);
                }
            })
        },
        on_open_library: {
            let weak = weak.clone();
            Rc::new(move |route| {
                if let Some(controller) = weak.upgrade() {
                    controller.open_settings_tab(route.url());
                }
            })
        },
        on_new_tab: {
            let weak = weak.clone();
            Rc::new(move || {
                if let Some(controller) = weak.upgrade() {
                    controller.open_blank_tab();
                }
            })
        },
        on_select_tab: {
            let weak = weak.clone();
            Rc::new(move |id| {
                if let Some(controller) = weak.upgrade() {
                    controller.activate_tab(id, true);
                }
            })
        },
        on_close_tab: {
            let weak = weak.clone();
            Rc::new(move |id| {
                if let Some(controller) = weak.upgrade() {
                    controller.close_tab(id);
                }
            })
        },
        on_activate_pin: {
            let weak = weak.clone();
            Rc::new(move |id| {
                if let Some(controller) = weak.upgrade() {
                    controller.activate_pin(id);
                }
            })
        },
        on_reset_pin_home: {
            let weak = weak.clone();
            Rc::new(move |id| {
                if let Some(controller) = weak.upgrade() {
                    controller.reset_pin_home(id);
                }
            })
        },
        on_pin_tab: {
            let weak = weak.clone();
            Rc::new(move |id, favorite| {
                if let Some(controller) = weak.upgrade() {
                    controller.pin_tab(id, favorite);
                }
            })
        },
        on_unpin: {
            let weak = weak.clone();
            Rc::new(move |id| {
                if let Some(controller) = weak.upgrade() {
                    controller.unpin(id);
                }
            })
        },
        on_move_pin_to_folder: {
            let weak = weak.clone();
            Rc::new(move |id, folder_id| {
                if let Some(controller) = weak.upgrade() {
                    controller.move_pin_to_folder(id, folder_id);
                }
            })
        },
        on_move_pin_to_space: {
            let weak = weak.clone();
            Rc::new(move |id, space_id| {
                if let Some(controller) = weak.upgrade() {
                    controller.move_pin_to_space(id, space_id);
                }
            })
        },
        on_create_folder: {
            let weak = weak.clone();
            Rc::new(move |name| {
                if let Some(controller) = weak.upgrade() {
                    controller.create_pin_folder(name);
                }
            })
        },
        on_toggle_folder: {
            let weak = weak.clone();
            Rc::new(move |id| {
                if let Some(controller) = weak.upgrade() {
                    controller.toggle_pin_folder(id);
                }
            })
        },
        on_rename_folder: {
            let weak = weak.clone();
            Rc::new(move |id, name| {
                if let Some(controller) = weak.upgrade() {
                    controller.rename_pin_folder(id, name);
                }
            })
        },
        on_delete_folder: {
            let weak = weak.clone();
            Rc::new(move |id| {
                if let Some(controller) = weak.upgrade() {
                    controller.delete_pin_folder(id);
                }
            })
        },
        on_move_tab_to_space: {
            let weak = weak.clone();
            Rc::new(move |tab_id, space_id| {
                if let Some(controller) = weak.upgrade() {
                    controller.move_tab_to_space(tab_id, space_id);
                }
            })
        },
        on_split_with_tab: {
            let weak = weak.clone();
            Rc::new(move |id| {
                if let Some(controller) = weak.upgrade() {
                    controller.split_with_tab(id);
                }
            })
        },
        on_unsplit_tab: {
            let weak = weak.clone();
            Rc::new(move |id| {
                if let Some(controller) = weak.upgrade() {
                    controller.unsplit_tab(id);
                }
            })
        },
        on_switch_space: {
            let weak = weak.clone();
            Rc::new(move |id, origin| {
                if let Some(controller) = weak.upgrade() {
                    controller.switch_space_with_origin(id, origin);
                }
            })
        },
        on_create_space: {
            let weak = weak.clone();
            Rc::new(move |name, accent, icon, shared| {
                if let Some(controller) = weak.upgrade() {
                    controller.create_space(name, accent, icon, shared);
                }
            })
        },
        on_update_space: {
            let weak = weak.clone();
            Rc::new(move |id, name, accent, icon, shared| {
                if let Some(controller) = weak.upgrade() {
                    controller.update_space(id, name, accent, icon, shared);
                }
            })
        },
        on_delete_space: {
            let weak = weak.clone();
            Rc::new(move |id| {
                if let Some(controller) = weak.upgrade() {
                    controller.delete_space(id);
                }
            })
        },
        on_open_profiles_settings: Rc::new({
            let weak = weak.clone();
            move || {
                if let Some(controller) = weak.upgrade() {
                    controller.open_settings_tab("pane://settings/profiles");
                }
            }
        }),
        on_toggle_mute: {
            let weak = weak.clone();
            Rc::new(move |id| {
                if let Some(controller) = weak.upgrade() {
                    controller.toggle_tab_mute(id);
                }
            })
        },
    }
}

impl BrowserController {
    fn wire_controls(
        &self,
        toggle_sidebar_btn: &Button,
        inspector_btn: &Button,
        settings_controls: &[Button; 4],
    ) {
        let [zoom_out_btn, zoom_in_btn, zoom_reset_btn, settings_shield_btn] = settings_controls;
        {
            let ctrl = self.clone();
            toggle_sidebar_btn.connect_clicked(move |_| {
                ctrl.toggle_sidebar();
            });
        }

        {
            let ctrl = self.clone();
            self.back_btn.connect_clicked(move |_| {
                if let Some(wv) = ctrl.active_webview() {
                    wv.go_back();
                }
            });
        }

        {
            let ctrl = self.clone();
            self.forward_btn.connect_clicked(move |_| {
                if let Some(wv) = ctrl.active_webview() {
                    wv.go_forward();
                }
            });
        }

        {
            let ctrl = self.clone();
            self.reload_btn.connect_clicked(move |_| {
                if let Some(wv) = ctrl.active_webview() {
                    if wv.is_loading() {
                        wv.stop_loading();
                    } else {
                        wv.reload();
                    }
                }
            });
        }

        {
            let ctrl = self.clone();
            self.address_entry.connect_activate(move |entry| {
                let raw = entry.text().to_string();
                ctrl.address.dirty.set(false);
                let selected = {
                    let inner = ctrl.inner.borrow();
                    inner
                        .autocomplete_selected
                        .and_then(|index| inner.autocomplete_suggestions.get(index).cloned())
                };
                if let Some(suggestion) = selected {
                    ctrl.activate_suggestion(suggestion);
                } else {
                    let engine = ctrl.inner.borrow().settings.search_engine.clone();
                    let resolved = if engine == SearchEngine::Google {
                        resolve_input(&raw)
                    } else {
                        resolve_input_with_engine(&raw, &engine)
                    };
                    if let Some(url) = resolved {
                        ctrl.address_entry.remove_css_class("error");
                        ctrl.address_entry.set_tooltip_text(None);
                        ctrl.autocomplete_popover.popdown();
                        ctrl.navigate_active(&url);
                    } else if !raw.trim().is_empty() {
                        ctrl.address_entry.add_css_class("error");
                        ctrl.address_entry
                            .set_tooltip_text(Some("Custom search URL must include %s"));
                    }
                }
            });
        }

        {
            let key_ctrl = EventControllerKey::new();
            key_ctrl.set_propagation_phase(PropagationPhase::Capture);
            let ctrl = self.clone();
            key_ctrl.connect_key_pressed(move |_, key, _, _| match key {
                gdk::Key::Down => {
                    ctrl.move_autocomplete_selection(1);
                    glib::Propagation::Stop
                }
                gdk::Key::Up => {
                    ctrl.move_autocomplete_selection(-1);
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            });
            self.address_entry.add_controller(key_ctrl);
        }

        {
            let ctrl = self.clone();
            zoom_out_btn.connect_clicked(move |_| ctrl.adjust_zoom(-0.1));
        }
        {
            let ctrl = self.clone();
            zoom_in_btn.connect_clicked(move |_| ctrl.adjust_zoom(0.1));
        }
        {
            let ctrl = self.clone();
            zoom_reset_btn.connect_clicked(move |_| ctrl.set_zoom(1.0));
        }
        {
            let ctrl = self.clone();
            settings_shield_btn.connect_clicked(move |_| {
                ctrl.toggle_global_shield();
            });
        }

        {
            let ctrl = self.clone();
            self.site_shield_btn.connect_clicked(move |_| {
                ctrl.toggle_shield_for_active_site();
            });
        }

        {
            let ctrl = self.clone();
            inspector_btn.connect_clicked(move |_| {
                ctrl.open_inspector();
            });
        }

        {
            let weak = self.self_weak.clone();
            self.split_new_btn.connect_clicked(move |_| {
                if let Some(ctrl) = weak.upgrade() {
                    ctrl.split_active_with_blank();
                }
            });
        }
        {
            let weak = self.self_weak.clone();
            self.split_axis_btn.connect_clicked(move |_| {
                if let Some(ctrl) = weak.upgrade() {
                    ctrl.toggle_split_axis();
                }
            });
        }
        {
            let weak = self.self_weak.clone();
            self.split_unsplit_btn.connect_clicked(move |_| {
                if let Some(ctrl) = weak.upgrade() {
                    let active_id = { ctrl.inner.borrow().tabs.active_id() };
                    if let Some(tab_id) = active_id {
                        ctrl.unsplit_tab(tab_id);
                    }
                }
            });
        }
    }

    fn toggle_global_shield(&self) {
        self.shield.toggle_global();
        self.persist_session();
        self.refresh_ui();
        if let Some(wv) = self.active_webview() {
            wv.reload();
        }
    }

    fn set_global_shield(&self, enabled: bool) {
        if self.shield.is_enabled() != enabled {
            self.toggle_global_shield();
        }
    }

    fn set_shield_data(&self, blocker: WebsiteBlocker, lists: ShieldLists) {
        let rules = match lists.compile_json() {
            Ok(rules) => rules,
            Err(error) => {
                eprintln!("pane: failed to compile Shield lists: {error}");
                return;
            }
        };
        if let Err(error) = blocker.save(&data_dir().join("website_blocker.json")) {
            eprintln!("pane: failed to save Website Blocker settings: {error}");
            return;
        }
        if let Err(error) = lists.save(&data_dir().join("shield_lists.json")) {
            eprintln!("pane: failed to save Shield list settings: {error}");
            return;
        }
        {
            let mut inner = self.inner.borrow_mut();
            inner.website_blocker = blocker;
            inner.shield_lists = lists;
        }
        self.shield.set_additional_rules(rules);
        let webviews = self
            .inner
            .borrow()
            .webviews
            .values()
            .cloned()
            .collect::<Vec<_>>();
        for webview in webviews {
            webview.reload();
        }
        self.refresh_ui();
    }

    fn export_backup(&self, passphrase: &str, path: &std::path::Path) -> Result<(), String> {
        let (settings, blocker, lists) = {
            let inner = self.inner.borrow();
            (
                inner
                    .settings
                    .export_settings_json()
                    .map_err(|error| error.to_string())?,
                serde_json::to_string_pretty(&inner.website_blocker)
                    .map_err(|error| error.to_string())?,
                serde_json::to_string_pretty(&inner.shield_lists)
                    .map_err(|error| error.to_string())?,
            )
        };
        let read_or_default =
            |path: &std::path::Path, fallback: &str| match std::fs::read_to_string(path) {
                Ok(contents) => Ok(contents),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    Ok(fallback.to_string())
                }
                Err(error) => Err(error.to_string()),
            };
        let spaces = read_or_default(
            &SpaceStore::spaces_path(),
            &serde_json::to_string(&SpaceStore::default()).map_err(|error| error.to_string())?,
        )?;
        let pins = read_or_default(
            &PinStore::pins_path(),
            &serde_json::to_string(&PinStore::default()).map_err(|error| error.to_string())?,
        )?;
        let payload = BackupPayload {
            settings_json: settings,
            spaces_json: spaces,
            pins_json: pins,
            website_blocker_json: blocker,
            shield_lists_json: lists,
        };
        let encrypted =
            export_encrypted_backup(passphrase, &payload).map_err(|error| error.to_string())?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        std::fs::write(path, encrypted).map_err(|error| error.to_string())
    }

    fn import_backup(&self, passphrase: &str, path: &std::path::Path) -> Result<Settings, String> {
        let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
        let payload =
            import_encrypted_backup(passphrase, &bytes).map_err(|error| error.to_string())?;
        let settings = Settings::import_settings_json(&payload.settings_json)
            .map_err(|error| error.to_string())?;
        let spaces: SpaceStore =
            serde_json::from_str(&payload.spaces_json).map_err(|error| error.to_string())?;
        let pins: PinStore =
            serde_json::from_str(&payload.pins_json).map_err(|error| error.to_string())?;
        let blocker: WebsiteBlocker = serde_json::from_str(&payload.website_blocker_json)
            .map_err(|error| error.to_string())?;
        let lists: ShieldLists =
            serde_json::from_str(&payload.shield_lists_json).map_err(|error| error.to_string())?;

        save_settings(&settings_path(), &settings).map_err(|error| error.to_string())?;
        spaces
            .save(&SpaceStore::spaces_path())
            .map_err(|error| error.to_string())?;
        pins.save(&PinStore::pins_path())
            .map_err(|error| error.to_string())?;
        blocker
            .save(&data_dir().join("website_blocker.json"))
            .map_err(|error| error.to_string())?;
        lists
            .save(&data_dir().join("shield_lists.json"))
            .map_err(|error| error.to_string())?;

        {
            let mut inner = self.inner.borrow_mut();
            inner.spaces = spaces;
            inner.pins = pins;
            inner.website_blocker = blocker.clone();
            inner.shield_lists = lists.clone();
            if inner.spaces.get(inner.active_space_id).is_none() {
                inner.active_space_id = PERSONAL_SPACE_ID;
            }
        }
        self.set_shield_data(blocker, lists);
        self.invalidate_new_tab_views();
        self.apply_settings(settings);
        self.refresh_ui();
        Ok(self.inner.borrow().settings.clone())
    }

    fn wire_shortcuts(&self) {
        let key_ctrl = EventControllerKey::new();
        key_ctrl.set_propagation_phase(PropagationPhase::Capture);
        let weak = self.self_weak.clone();
        key_ctrl.connect_key_pressed(move |_, key, _, mods| {
            if weak
                .upgrade()
                .is_some_and(|ctrl| ctrl.handle_command_key(key, mods))
            {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        self.window.add_controller(key_ctrl);
    }

    fn focus_address_bar(&self) {
        self.address_entry.grab_focus();
        self.address_entry.select_region(0, -1);
    }

    fn update_autocomplete(&self, query: &str) {
        let suggestions = {
            let inner = self.inner.borrow();
            let open_tabs = inner
                .tabs
                .tabs()
                .iter()
                .map(|tab| OpenTab {
                    id: tab.id,
                    url: tab.url.clone(),
                    title: tab.display_title().to_string(),
                })
                .collect::<Vec<_>>();
            inner.history.suggest(query, &open_tabs, 8)
        };
        {
            let mut inner = self.inner.borrow_mut();
            inner.autocomplete_suggestions = suggestions.clone();
            inner.autocomplete_selected = None;
        }
        self.autocomplete_box
            .set_width_request((self.address_entry.width() - 24).clamp(280, 640));
        self.render_autocomplete(&suggestions, None);
        if suggestions.is_empty() {
            self.autocomplete_popover.popdown();
        } else {
            self.autocomplete_popover.popup();
        }
    }

    fn move_autocomplete_selection(&self, delta: isize) {
        if !self.autocomplete_popover.is_visible() {
            return;
        }
        let selected = {
            let mut inner = self.inner.borrow_mut();
            let len = inner.autocomplete_suggestions.len();
            if len == 0 {
                return;
            }
            let current =
                inner
                    .autocomplete_selected
                    .unwrap_or_else(|| if delta < 0 { 0 } else { len - 1 });
            let next = (current as isize + delta).rem_euclid(len as isize) as usize;
            inner.autocomplete_selected = Some(next);
            next
        };
        let suggestions = self.inner.borrow().autocomplete_suggestions.clone();
        self.render_autocomplete(&suggestions, Some(selected));
    }

    fn render_autocomplete(&self, suggestions: &[Suggestion], selected: Option<usize>) {
        while let Some(child) = self.autocomplete_box.first_child() {
            self.autocomplete_box.remove(&child);
        }
        for (index, suggestion) in suggestions.iter().enumerate() {
            let row = GtkBox::new(Orientation::Horizontal, 8);
            row.add_css_class("pane-suggestion-row");
            if selected == Some(index) {
                row.add_css_class("selected");
            }
            let icon = match &suggestion.kind {
                SuggestionKind::OpenTab(_) => "pane-page-symbolic",
                SuggestionKind::History => "pane-history-symbolic",
            };
            row.append(&icon_image(icon, 16));
            let text = GtkBox::new(Orientation::Vertical, 2);
            let title = Label::new(Some(&suggestion.title));
            title.set_single_line_mode(true);
            title.set_max_width_chars(48);
            title.set_halign(Align::Start);
            title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            let url = Label::new(Some(&suggestion.url));
            url.set_max_width_chars(48);
            url.set_single_line_mode(true);
            url.set_halign(Align::Start);
            url.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            url.add_css_class("pane-settings-caption");
            text.append(&title);
            text.append(&url);
            text.set_hexpand(true);
            row.append(&text);
            if matches!(&suggestion.kind, SuggestionKind::OpenTab(_)) {
                let badge = Label::new(Some("Open tab"));
                badge.add_css_class("pane-open-tab-badge");
                row.append(&badge);
            }
            let button = Button::new();
            button.add_css_class("flat");
            button.add_css_class("pane-suggestion");
            button.set_focus_on_click(false);
            button.set_focusable(false);
            button.set_child(Some(&row));
            let ctrl = self.clone();
            let suggestion = suggestion.clone();
            button.connect_clicked(move |_| ctrl.activate_suggestion(suggestion.clone()));
            self.autocomplete_box.append(&button);
        }
    }

    fn activate_suggestion(&self, suggestion: Suggestion) {
        self.address.dirty.set(false);
        self.autocomplete_popover.popdown();
        self.inner.borrow_mut().autocomplete_selected = None;
        match suggestion.kind {
            SuggestionKind::OpenTab(id) => {
                self.activate_tab(id, true);
                let is_blank = self
                    .inner
                    .borrow()
                    .tabs
                    .get(id)
                    .is_some_and(|tab| tab.url.is_empty());
                if is_blank {
                    self.address_entry.set_text("");
                    self.focus_address_bar();
                } else {
                    if let Some(webview) = self.active_webview() {
                        webview.grab_focus();
                    }
                    self.refresh_chrome();
                }
            }
            SuggestionKind::History => self.navigate_active(&suggestion.url),
        }
    }

    fn adjust_zoom(&self, delta: f64) {
        let host = self
            .inner
            .borrow()
            .tabs
            .active()
            .and_then(|tab| normalized_host(&tab.url));
        if let Some(host) = host {
            let level = self.inner.borrow().settings.zoom_for_host(&host) + delta;
            self.set_zoom(level);
        }
    }

    fn set_zoom(&self, level: f64) {
        let host = self
            .inner
            .borrow()
            .tabs
            .active()
            .and_then(|tab| normalized_host(&tab.url));
        let Some(host) = host else {
            return;
        };
        let (zoom, webview) = {
            let mut inner = self.inner.borrow_mut();
            inner.settings.set_zoom_for_host(&host, level);
            (
                inner.settings.zoom_for_host(&host),
                inner
                    .tabs
                    .active_id()
                    .and_then(|id| inner.webviews.get(&id).cloned()),
            )
        };
        if let Some(webview) = webview {
            webview.set_zoom_level(zoom);
        }
        self.zoom_label.set_text(&format!("{:.0}%", zoom * 100.0));
        self.persist_settings();
    }

    fn apply_zoom_for_uri(&self, id: Uuid, uri: &str) {
        let Some(host) = normalized_host(uri) else {
            return;
        };
        let (zoom, webview) = {
            let inner = self.inner.borrow();
            (
                inner.settings.zoom_for_host(&host),
                inner.webviews.get(&id).cloned(),
            )
        };
        if let Some(webview) = webview {
            webview.set_zoom_level(zoom);
        }
    }

    fn persist_settings(&self) {
        let settings = self.inner.borrow().settings.clone();
        if let Err(error) = save_settings(&settings_path(), &settings) {
            eprintln!("pane: failed to save settings: {error}");
        }
    }

    fn apply_settings(&self, mut settings: Settings) {
        settings
            .new_tab
            .set_wallpaper_dim(settings.new_tab.wallpaper_dim);
        let (
            space_id,
            side_changed,
            new_side,
            new_tab_changed,
            sessions,
            content_managers,
            privacy_changed,
            privacy,
            userscripts,
        ) = {
            let mut inner = self.inner.borrow_mut();
            let side_changed = inner.settings.sidebar_side != settings.sidebar_side;
            let new_tab_changed = inner.settings.new_tab != settings.new_tab
                || inner.settings.search_engine != settings.search_engine;
            let privacy_changed = inner.settings.privacy != settings.privacy;
            inner.settings = settings.clone();
            inner
                .download_engine
                .update_settings(settings.downloads.clone());
            (
                inner.active_space_id,
                side_changed,
                settings.sidebar_side,
                new_tab_changed,
                inner.sessions.values().cloned().collect::<Vec<_>>(),
                inner
                    .user_content_managers
                    .values()
                    .cloned()
                    .collect::<Vec<_>>(),
                privacy_changed,
                settings.privacy.clone(),
                inner.userscripts.scripts.clone(),
            )
        };
        let profile = self.inner.borrow().spaces.get(space_id).map_or_else(
            ProfileThemeOverride::default,
            ProfileThemeOverride::from_space,
        );
        let theme_is_dark = self.space_theme.apply_profile(&settings.theme, profile);
        self.last_theme_dark.set(theme_is_dark);
        self.dusk.update_state(settings.dusk.clone(), theme_is_dark);
        if settings.toolbar.compact_header {
            self.header_bar.add_css_class("compact");
        } else {
            self.header_bar.remove_css_class("compact");
        }
        for session in sessions {
            crate::ui::webview::apply_session_privacy(&session, &privacy);
        }
        for manager in content_managers {
            apply_user_content_scripts(&manager, &privacy, &userscripts, self.vault_allowed());
        }
        let webviews = self
            .inner
            .borrow()
            .webviews
            .values()
            .cloned()
            .collect::<Vec<_>>();
        for webview in webviews {
            if let Some(settings) = webkit6::prelude::WebViewExt::settings(&webview) {
                settings.set_enable_webrtc(!privacy.webrtc_protection);
            }
        }
        if privacy_changed {
            self.close_panel();
            let webviews = self
                .inner
                .borrow()
                .webviews
                .values()
                .cloned()
                .collect::<Vec<_>>();
            for webview in webviews {
                webview.reload();
            }
        }
        if side_changed {
            self.reposition_sidebar(new_side);
        }
        self.apply_toolbar_settings();
        self.persist_settings();
        if new_tab_changed {
            self.invalidate_new_tab_views();
        }
        self.refresh_ui();
    }

    fn apply_toolbar_settings(&self) {
        let (settings, is_webapp) = {
            let inner = self.inner.borrow();
            (inner.settings.clone(), inner.is_webapp)
        };
        let browser_visible = self.window_stack.visible_child_name().as_deref() == Some("browser");
        if settings.toolbar.compact_header {
            self.header_bar.add_css_class("compact");
        } else {
            self.header_bar.remove_css_class("compact");
        }
        if is_webapp {
            return;
        }
        for (item, widget) in &self.header_controls {
            widget.set_visible(browser_visible && settings.toolbar.is_visible(*item));
        }
        self.address_entry.set_visible(browser_visible);
        self.media_popover.button().set_visible(browser_visible);
        let mut order = settings.toolbar.visible_items.clone();
        if !order.contains(&ToolbarItem::Settings) {
            order.push(ToolbarItem::Settings);
        }
        let narrow = self.narrow_header.get();
        self.toolbar_overflow.set_visible(
            browser_visible
                && narrow
                && order.iter().any(|item| {
                    matches!(
                        item,
                        ToolbarItem::Inspector | ToolbarItem::Split | ToolbarItem::Shield
                    )
                }),
        );
        for item in order {
            if let Some((_, widget)) = self
                .header_controls
                .iter()
                .find(|(candidate, _)| *candidate == item)
            {
                let target_box = if matches!(
                    item,
                    ToolbarItem::SidebarToggle
                        | ToolbarItem::Back
                        | ToolbarItem::Forward
                        | ToolbarItem::Reload
                ) {
                    &self.start_toolbar_box
                } else if narrow
                    && matches!(
                        item,
                        ToolbarItem::Inspector | ToolbarItem::Split | ToolbarItem::Shield
                    )
                {
                    &self.toolbar_overflow
                } else {
                    &self.end_toolbar_box
                };
                if let Some(parent) = widget.parent() {
                    if let Ok(parent_box) = parent.downcast::<GtkBox>() {
                        parent_box.remove(widget);
                    }
                }
                target_box.append(widget);
            }
        }
        let media_btn = self.media_popover.button();
        if let Some(parent) = media_btn.parent() {
            if let Ok(parent_box) = parent.downcast::<GtkBox>() {
                parent_box.remove(&media_btn);
            }
        }
        let downloads = self.downloads.button();
        let after = settings
            .toolbar
            .is_visible(ToolbarItem::Downloads)
            .then_some(&downloads);
        self.end_toolbar_box.insert_child_after(&media_btn, after);
    }

    fn reposition_sidebar(&self, side: SidebarSide) {
        self.root_paned.set_start_child(None::<&gtk4::Widget>);
        self.root_paned.set_end_child(None::<&gtk4::Widget>);
        match side {
            SidebarSide::Left => {
                self.root_paned.set_start_child(Some(&self.sidebar));
                self.root_paned.set_end_child(Some(&self.main_col));
                self.root_paned.set_resize_start_child(false);
                self.root_paned.set_shrink_start_child(false);
                self.root_paned.set_resize_end_child(true);
                self.root_paned.set_shrink_end_child(false);
                let width = { clamp_sidebar_width(self.inner.borrow().sidebar_width) };
                self.root_paned.set_position(width);
            }
            SidebarSide::Right => {
                self.root_paned.set_start_child(Some(&self.main_col));
                self.root_paned.set_end_child(Some(&self.sidebar));
                self.root_paned.set_resize_start_child(true);
                self.root_paned.set_shrink_start_child(false);
                self.root_paned.set_resize_end_child(false);
                self.root_paned.set_shrink_end_child(false);
                let width = { clamp_sidebar_width(self.inner.borrow().sidebar_width) };
                self.root_paned
                    .set_position((self.root_paned.width() - width).max(320));
            }
        }
    }

    fn set_welcome_visible(&self, visible: bool) {
        self.window_stack
            .set_visible_child_name(if visible { "welcome" } else { "browser" });
        self.apply_toolbar_settings();
        self.window
            .set_title(Some(if visible { "Welcome to Pane" } else { "Pane" }));
    }

    fn open_welcome_setup(&self) {
        if let Some(old_page) = self.window_stack.child_by_name("welcome") {
            self.window_stack.remove(&old_page);
        }
        let settings = self.inner.borrow().settings.clone();
        let update_ctrl = self.clone();
        let complete_ctrl = self.clone();
        let backup_ctrl = self.clone();
        let page = build_welcome_page(
            settings,
            self.shield.is_enabled(),
            Rc::new(move |settings| update_ctrl.apply_settings(settings)),
            Rc::new(move |settings| {
                complete_ctrl.apply_settings(settings);
                complete_ctrl.set_welcome_visible(false);
            }),
            {
                let controller = self.clone();
                Rc::new(move |enabled| controller.set_global_shield(enabled))
            },
            Rc::new(move |passphrase, path| backup_ctrl.import_backup(&passphrase, &path)),
        );
        self.window_stack.add_named(&page, Some("welcome"));
        self.set_welcome_visible(true);
    }

    fn apply_theme_for_space(&self, space_id: Uuid) {
        let (theme, profile) = {
            let inner = self.inner.borrow();
            (
                inner.settings.theme.clone(),
                inner.spaces.get(space_id).map_or_else(
                    ProfileThemeOverride::default,
                    ProfileThemeOverride::from_space,
                ),
            )
        };
        let is_dark = self.space_theme.apply_profile(&theme, profile);
        self.last_theme_dark.set(is_dark);
    }

    fn set_theme_mode(&self, mode: ThemeMode) {
        let mut settings = self.inner.borrow().settings.clone();
        settings.theme.mode = mode;
        settings.theme.active_custom_theme_id = None;
        self.apply_settings(settings);
    }

    fn clear_browsing_data(&self, options: ClearBrowsingDataOptions) {
        if options.history {
            self.inner.borrow_mut().history.clear();
            if !self.inner.borrow().is_incognito {
                if let Err(error) = self.inner.borrow().history.save(&self.history_path) {
                    eprintln!("pane: failed to clear browsing history: {error}");
                }
            }
            if self.address.dirty.get() {
                self.update_autocomplete(&self.address_entry.text());
            }
            self.invalidate_new_tab_views();
        }
        let sessions = self
            .inner
            .borrow()
            .sessions
            .values()
            .cloned()
            .collect::<Vec<_>>();
        for session in sessions {
            let Some(manager) = session.website_data_manager() else {
                continue;
            };
            if options.cookies_and_site_data {
                manager.clear(
                    WebsiteDataTypes::ALL,
                    gtk4::glib::TimeSpan::from_seconds(0),
                    None::<&gtk4::gio::Cancellable>,
                    |result| {
                        if let Err(error) = result {
                            eprintln!("pane: failed to clear website data: {error}");
                        }
                    },
                );
            } else if options.cache {
                manager.clear(
                    WebsiteDataTypes::DISK_CACHE | WebsiteDataTypes::MEMORY_CACHE,
                    gtk4::glib::TimeSpan::from_seconds(0),
                    None::<&gtk4::gio::Cancellable>,
                    |result| {
                        if let Err(error) = result {
                            eprintln!("pane: failed to clear web cache: {error}");
                        }
                    },
                );
            }
        }
        if options.downloads {
            self.downloads.clear_finished();
            self.inner.borrow().download_engine.clear_finished();
        }
    }

    fn clear_active_site_data(&self) {
        let (host, space_id) = {
            let inner = self.inner.borrow();
            let Some(tab) = inner.tabs.active() else {
                return;
            };
            (web_host(&tab.url), tab.space_id)
        };
        let Some(host) = host else {
            return;
        };
        let session = self.session_for_space(space_id);
        let Some(manager) = session.website_data_manager() else {
            return;
        };
        let target_host = host.clone();
        let manager_for_remove = manager.clone();
        let site_info = self.site_info.clone();
        manager.fetch(
            WebsiteDataTypes::ALL,
            None::<&gtk4::gio::Cancellable>,
            move |result| match result {
                Ok(records) => {
                    let matches = records
                        .iter()
                        .filter(|record| {
                            record.name().is_some_and(|name| {
                                let name = name.to_ascii_lowercase();
                                name == target_host || name.ends_with(&format!(".{target_host}"))
                            })
                        })
                        .collect::<Vec<_>>();
                    if !matches.is_empty() {
                        let outcome: std::sync::Arc<std::sync::Mutex<Option<Result<(), String>>>> =
                            std::sync::Arc::new(std::sync::Mutex::new(None));
                        let outcome_done = outcome.clone();
                        let site_info_done = site_info.clone();
                        let host_done = target_host.clone();
                        let mut ticks = 0u16;
                        glib::timeout_add_local(std::time::Duration::from_millis(20), move || {
                            ticks = ticks.saturating_add(1);
                            if let Some(result) =
                                outcome_done.lock().ok().and_then(|mut guard| guard.take())
                            {
                                match result {
                                    Ok(()) => site_info_done.set_cleared(&host_done),
                                    Err(error) => {
                                        eprintln!("pane: failed to clear site data: {error}")
                                    }
                                }
                                return glib::ControlFlow::Break;
                            }
                            if ticks >= 500 {
                                return glib::ControlFlow::Break;
                            }
                            glib::ControlFlow::Continue
                        });
                        manager_for_remove.remove(
                            WebsiteDataTypes::ALL,
                            &matches,
                            None::<&gtk4::gio::Cancellable>,
                            move |result| {
                                if let Ok(mut guard) = outcome.lock() {
                                    *guard = Some(result.map_err(|error| error.to_string()));
                                }
                            },
                        );
                    } else {
                        site_info.set_cleared(&target_host);
                    }
                }
                Err(error) => eprintln!("pane: failed to inspect site data: {error}"),
            },
        );
    }

    fn show_popup_blocked(&self, url: String) {
        let host = normalized_host(&url).unwrap_or_else(|| "this site".to_string());
        self.popup_label
            .set_text(&format!("Popup blocked from {host}"));
        self.inner.borrow_mut().pending_popup = Some(url);
        self.popup_revealer.set_visible(true);
        self.popup_revealer.set_reveal_child(true);
    }

    fn show_https_interstitial(&self, tab_id: Uuid, url: String) {
        let (old_wv, old_internal) = {
            let mut inner = self.inner.borrow_mut();
            let previous = inner
                .tabs
                .get(tab_id)
                .map(|tab| tab.url.clone())
                .unwrap_or_default();
            inner.blocked_sites.remove(&tab_id);
            inner.pending_http.insert(tab_id, (url, previous));
            if let Some(tab) = inner.tabs.get_mut(tab_id) {
                tab.url = InternalRoute::SettingsPrivacy.url().to_string();
                tab.title = "HTTPS-Only Warning".to_string();
                tab.is_built = false;
                tab.is_loading = false;
            }
            inner.internal_routes.remove(&tab_id);
            (
                inner.webviews.remove(&tab_id),
                inner.internal_views.remove(&tab_id),
            )
        };
        if let Some(wv) = old_wv {
            self.detach_and_remove_webview(tab_id, wv);
        }
        if let Some(handle) = old_internal {
            self.stage.remove_internal(tab_id, &handle.root);
        }
        self.activate_tab(tab_id, true);
    }

    fn show_blocked_site(&self, tab_id: Uuid, host: String, reason: BlockReason) {
        let (old_wv, old_internal) = {
            let mut inner = self.inner.borrow_mut();
            let previous = inner
                .tabs
                .get(tab_id)
                .map(|tab| tab.url.clone())
                .unwrap_or_default();
            inner.pending_http.remove(&tab_id);
            inner.blocked_sites.insert(tab_id, (host, reason, previous));
            if let Some(tab) = inner.tabs.get_mut(tab_id) {
                tab.url = InternalRoute::Shield.url().to_string();
                tab.title = "Website Blocked".to_string();
                tab.is_built = false;
                tab.is_loading = false;
            }
            inner.internal_routes.remove(&tab_id);
            (
                inner.webviews.remove(&tab_id),
                inner.internal_views.remove(&tab_id),
            )
        };
        if let Some(wv) = old_wv {
            self.detach_and_remove_webview(tab_id, wv);
        }
        if let Some(handle) = old_internal {
            self.stage.remove_internal(tab_id, &handle.root);
        }
        self.activate_tab(tab_id, true);
    }

    fn toggle_sidebar(&self) {
        let (visible, width, side) = {
            let mut inner = self.inner.borrow_mut();
            inner.sidebar_visible = !inner.sidebar_visible;
            (
                inner.sidebar_visible,
                clamp_sidebar_width(inner.sidebar_width),
                inner.settings.sidebar_side,
            )
        };
        self.sidebar.set_visible(visible);
        if visible {
            self.root_paned.remove_css_class("sidebar-hidden");
            let position = match side {
                SidebarSide::Left => width,
                SidebarSide::Right => (self.root_paned.width() - width).max(320),
            };
            self.root_paned.set_position(position);
        } else {
            self.root_paned.add_css_class("sidebar-hidden");
        }
        self.stage.set_sidebar_visible(visible);
        self.persist_session();
    }

    fn select_space_index(&self, index: usize) {
        let space_id = self.inner.borrow().spaces.id_at(index);
        if let Some(space_id) = space_id {
            self.switch_space(space_id);
        }
    }

    fn switch_relative_space(&self, delta: isize) {
        let next = {
            let inner = self.inner.borrow();
            inner.spaces.relative_id(inner.active_space_id, delta)
        };
        if let Some(space_id) = next {
            self.switch_space(space_id);
        }
    }

    fn switch_space(&self, space_id: Uuid) {
        self.switch_space_with_origin(space_id, None);
    }

    fn switch_space_with_origin(&self, space_id: Uuid, origin: Option<(f64, f64)>) {
        let started = std::time::Instant::now();
        let (already_active, tab_id, rgb, strength_scale) = {
            let mut inner = self.inner.borrow_mut();
            let Some(space) = inner.spaces.get(space_id).cloned() else {
                return;
            };
            if inner.active_space_id == space_id {
                (true, Uuid::nil(), (0, 0, 0), 0.0)
            } else {
                let rgb = space.effective_rgb().unwrap_or((180, 185, 196));
                let scale = match space.tint_strength {
                    ProfileTintStrength::Off => 0.55,
                    ProfileTintStrength::Subtle => 0.75,
                    ProfileTintStrength::Balanced => 1.0,
                    ProfileTintStrength::Rich => 1.3,
                };
                inner.active_space_id = space_id;
                (
                    false,
                    inner.tabs.ensure_active_in_space(space_id),
                    rgb,
                    scale,
                )
            }
        };
        if already_active {
            if let Some(sidebar) = self.sidebar_view.borrow().as_ref() {
                sidebar.pulse_active_profile_icon();
            }
            return;
        }
        self.activate_tab(tab_id, true);
        if let Some((ox, oy)) = origin.filter(|_| crate::ui::theme::animations_enabled()) {
            self.profile_ripple
                .trigger(ox, oy, rgb, self.last_theme_dark.get(), strength_scale);
        }
        if std::env::var_os("PANE_PERF_LOG").is_some() {
            eprintln!(
                "pane-perf: space_switch_us={}",
                started.elapsed().as_micros()
            );
        }
    }

    fn create_space(&self, name: String, accent: SpaceAccent, icon: String, shares_sign_ins: bool) {
        let space_id = self.create_space_returning_id(name, accent, icon, shares_sign_ins);
        self.switch_space(space_id);
    }

    fn create_space_returning_id(
        &self,
        name: String,
        accent: SpaceAccent,
        icon: String,
        shares_sign_ins: bool,
    ) -> Uuid {
        let space_id = {
            let mut inner = self.inner.borrow_mut();
            let id = inner.spaces.create(name, accent, icon, shares_sign_ins);
            save_spaces(&inner.spaces);
            id
        };
        self.invalidate_new_tab_views();
        self.refresh_ui();
        space_id
    }

    fn invalidate_new_tab_views(&self) {
        let stale_views = {
            let mut inner = self.inner.borrow_mut();
            inner.new_tab_compact.clear();
            inner.new_tab_views.drain().collect::<Vec<_>>()
        };
        for (tab_id, page) in stale_views {
            self.stage.remove_new_tab(tab_id, &page);
        }
        let active = {
            let inner = self.inner.borrow();
            inner
                .tabs
                .active()
                .filter(|tab| {
                    tab.url.is_empty()
                        || inner.splits.split_for_tab(tab.id).is_some_and(|split| {
                            split
                                .tabs
                                .iter()
                                .any(|id| inner.tabs.get(*id).is_some_and(|t| t.url.is_empty()))
                        })
                })
                .map(|tab| tab.id)
        };
        if let Some(active_id) = active {
            self.activate_tab(active_id, false);
        }
    }

    fn update_profile_appearance(
        &self,
        space_id: Uuid,
        custom_color: Option<String>,
        tint_strength: ProfileTintStrength,
        wallpaper_path: Option<String>,
    ) {
        let updated = {
            let mut inner = self.inner.borrow_mut();
            let updated = inner.spaces.update_profile_appearance(
                space_id,
                custom_color,
                tint_strength,
                wallpaper_path,
            );
            if updated {
                save_spaces(&inner.spaces);
            }
            updated
        };
        if updated {
            self.invalidate_new_tab_views();
            if self.inner.borrow().active_space_id == space_id {
                self.apply_theme_for_space(space_id);
            }
            self.refresh_ui();
        }
    }

    fn update_space(
        &self,
        space_id: Uuid,
        name: String,
        accent: SpaceAccent,
        icon: String,
        shares_sign_ins: bool,
    ) {
        let (updated, session_changed, removed_webviews) = {
            let mut inner = self.inner.borrow_mut();
            let was_isolated = inner
                .spaces
                .get(space_id)
                .is_some_and(Space::uses_isolated_session);
            let updated = inner
                .spaces
                .update(space_id, name, accent, icon, shares_sign_ins);
            let is_isolated = inner
                .spaces
                .get(space_id)
                .is_some_and(Space::uses_isolated_session);
            let session_changed = updated && was_isolated != is_isolated;
            let removed_webviews = if session_changed {
                let tab_ids: Vec<_> = inner
                    .tabs
                    .tabs_in_space(space_id)
                    .into_iter()
                    .map(|tab| tab.id)
                    .collect();
                tab_ids
                    .into_iter()
                    .filter_map(|tab_id| {
                        if let Some(tab) = inner.tabs.get_mut(tab_id) {
                            tab.is_built = false;
                            tab.is_loading = false;
                        }
                        inner.webviews.remove(&tab_id).map(|view| (tab_id, view))
                    })
                    .collect::<Vec<_>>()
            } else {
                Vec::new()
            };
            save_spaces(&inner.spaces);
            (updated, session_changed, removed_webviews)
        };
        for (tab_id, view) in removed_webviews {
            self.detach_and_remove_webview(tab_id, view);
        }
        if updated {
            self.invalidate_new_tab_views();
        }
        if updated && self.inner.borrow().active_space_id == space_id {
            self.apply_theme_for_space(space_id);
            if session_changed {
                let active_id = { self.inner.borrow().tabs.active_id() };
                if let Some(active_id) = active_id {
                    self.activate_tab(active_id, true);
                    return;
                }
            }
        }
        self.refresh_ui();
    }

    fn delete_space(&self, space_id: Uuid) {
        if space_id == PERSONAL_SPACE_ID {
            return;
        }
        let (removed_webviews, removed_pages, removed_internal, switched) = {
            let mut inner = self.inner.borrow_mut();
            if !inner.spaces.delete(space_id) {
                return;
            }
            let was_active = inner.active_space_id == space_id;
            let removed_tabs = inner.tabs.remove_space_tabs(space_id);
            let removed_webviews = removed_tabs
                .iter()
                .filter_map(|id| inner.webviews.remove(id).map(|view| (*id, view)))
                .collect::<Vec<_>>();
            let removed_pages = removed_tabs
                .iter()
                .filter_map(|id| {
                    inner.new_tab_compact.remove(id);
                    inner.new_tab_views.remove(id).map(|view| (*id, view))
                })
                .collect::<Vec<_>>();
            let removed_internal = removed_tabs
                .iter()
                .filter_map(|id| {
                    inner.internal_routes.remove(id);
                    inner.internal_views.remove(id).map(|view| (*id, view))
                })
                .collect::<Vec<_>>();
            for id in &removed_tabs {
                inner.marked.remove(id);
                inner.sleeping.remove(id);
                inner.last_active.remove(id);
                inner.favicons.remove(id);
                inner.pending_http.remove(id);
                inner.blocked_sites.remove(id);
                inner.user_content_managers.remove(id);
                inner.captured_media.remove(id);
            }
            inner.pins.remove_space(space_id);
            inner.splits.remove_space(space_id);
            inner.sessions.remove(&space_id);
            if was_active {
                inner.active_space_id = PERSONAL_SPACE_ID;
                inner.tabs.ensure_active_in_space(PERSONAL_SPACE_ID);
            }
            save_spaces(&inner.spaces);
            save_pins(&inner.pins);
            (
                removed_webviews,
                removed_pages,
                removed_internal,
                was_active,
            )
        };
        for (tab_id, view) in removed_webviews {
            self.detach_and_remove_webview(tab_id, view);
        }
        for (tab_id, view) in removed_pages {
            self.stage.remove_new_tab(tab_id, &view);
        }
        for (tab_id, handle) in removed_internal {
            self.stage.remove_internal(tab_id, &handle.root);
        }
        if switched {
            let tab_id = self
                .inner
                .borrow()
                .tabs
                .active_id()
                .expect("Personal Space has an active tab");
            self.activate_tab(tab_id, true);
        } else {
            self.persist_session();
            self.refresh_ui();
        }
    }

    fn move_tab_to_space(&self, tab_id: Uuid, target_space_id: Uuid) {
        self.inner.borrow_mut().sleeping.remove(&tab_id);
        let (
            removed_webview,
            removed_page,
            removed_internal,
            active_replacement,
            visible_split_changed,
        ) = {
            let mut inner = self.inner.borrow_mut();
            if inner.spaces.get(target_space_id).is_none() {
                return;
            }
            let visible_split_changed = inner
                .splits
                .split_for_tab(tab_id)
                .is_some_and(|split| self.stage.is_showing_split(split.id));
            let was_global_active = inner.tabs.active_id() == Some(tab_id);
            let Some(tab) = inner.tabs.get_mut(tab_id) else {
                return;
            };
            tab.is_built = false;
            tab.is_loading = false;
            inner.favicons.remove(&tab_id);
            inner.pending_http.remove(&tab_id);
            inner.blocked_sites.remove(&tab_id);
            let removed_webview = inner.webviews.remove(&tab_id);
            let removed_page = inner.new_tab_views.remove(&tab_id);
            inner.new_tab_compact.remove(&tab_id);
            inner.internal_routes.remove(&tab_id);
            let removed_internal = inner.internal_views.remove(&tab_id);
            inner.splits.remove_tab(tab_id);
            let active_replacement = inner
                .tabs
                .move_to_space(tab_id, target_space_id)
                .filter(|_| was_global_active);
            (
                removed_webview,
                removed_page,
                removed_internal,
                active_replacement,
                visible_split_changed,
            )
        };
        if let Some(view) = removed_webview {
            self.detach_and_remove_webview(tab_id, view);
        }
        if let Some(view) = removed_page {
            self.stage.remove_new_tab(tab_id, &view);
        }
        if let Some(handle) = removed_internal {
            self.stage.remove_internal(tab_id, &handle.root);
        }
        if let Some(active_id) = active_replacement {
            self.activate_tab(active_id, true);
        } else if visible_split_changed {
            let active_id = { self.inner.borrow().tabs.active_id() };
            if let Some(active_id) = active_id {
                self.activate_tab(active_id, true);
            }
        } else {
            self.persist_session();
            self.refresh_ui();
        }
    }

    fn pin_tab(&self, tab_id: Uuid, as_favorite: bool) {
        {
            let mut inner = self.inner.borrow_mut();
            let Some(tab) = inner.tabs.get(tab_id).cloned() else {
                return;
            };
            if tab.url.is_empty() {
                return;
            }
            if let Some(pin_id) = tab.pin_id.filter(|id| inner.pins.get_pin(*id).is_some()) {
                inner.pins.set_favorite(pin_id, as_favorite);
            } else {
                let pin_id =
                    inner
                        .pins
                        .add_pin(tab.space_id, tab.url, tab.title, as_favorite, None);
                if let Some(tab) = inner.tabs.get_mut(tab_id) {
                    tab.pin_id = Some(pin_id);
                }
            };
            save_pins(&inner.pins);
        }
        self.persist_session();
        self.invalidate_new_tab_views();
        self.refresh_ui();
    }

    fn toggle_active_pin(&self) {
        let active = {
            let inner = self.inner.borrow();
            inner.tabs.active().map(|tab| (tab.id, tab.pin_id))
        };
        if let Some((_, Some(pin_id))) = active {
            self.unpin(pin_id);
        } else if let Some((tab_id, None)) = active {
            self.pin_tab(tab_id, false);
        }
    }

    fn unpin(&self, pin_id: Uuid) {
        {
            let mut inner = self.inner.borrow_mut();
            inner.pins.remove_pin(pin_id);
            for tab in inner
                .tabs
                .tabs()
                .iter()
                .map(|tab| tab.id)
                .collect::<Vec<_>>()
            {
                if let Some(tab) = inner.tabs.get_mut(tab) {
                    if tab.pin_id == Some(pin_id) {
                        tab.pin_id = None;
                    }
                }
            }
            save_pins(&inner.pins);
        }
        self.persist_session();
        self.invalidate_new_tab_views();
        self.refresh_ui();
    }

    fn move_pin_to_folder(&self, pin_id: Uuid, folder_id: Option<Uuid>) {
        let mut inner = self.inner.borrow_mut();
        if inner.pins.move_pin_to_folder(pin_id, folder_id) {
            save_pins(&inner.pins);
        }
        drop(inner);
        self.invalidate_new_tab_views();
        self.refresh_ui();
    }

    fn move_pin_to_space(&self, pin_id: Uuid, target_space_id: Uuid) {
        {
            let mut inner = self.inner.borrow_mut();
            if inner.spaces.get(target_space_id).is_none()
                || !inner.pins.move_pin_to_space(pin_id, target_space_id)
            {
                return;
            }
            let linked_tabs = inner
                .tabs
                .tabs()
                .iter()
                .filter(|tab| tab.pin_id == Some(pin_id))
                .map(|tab| tab.id)
                .collect::<Vec<_>>();
            for tab_id in linked_tabs {
                if let Some(tab) = inner.tabs.get_mut(tab_id) {
                    tab.pin_id = None;
                }
            }
            save_pins(&inner.pins);
        }
        self.persist_session();
        self.invalidate_new_tab_views();
        self.refresh_ui();
    }

    fn create_pin_folder(&self, name: String) {
        let mut inner = self.inner.borrow_mut();
        let space_id = inner.active_space_id;
        inner.pins.create_folder(space_id, name);
        save_pins(&inner.pins);
        drop(inner);
        self.refresh_ui();
    }

    fn toggle_pin_folder(&self, folder_id: Uuid) {
        let mut inner = self.inner.borrow_mut();
        inner.pins.toggle_folder_collapsed(folder_id);
        save_pins(&inner.pins);
        drop(inner);
        self.refresh_ui();
    }

    fn rename_pin_folder(&self, folder_id: Uuid, name: String) {
        let mut inner = self.inner.borrow_mut();
        if inner.pins.rename_folder(folder_id, name) {
            save_pins(&inner.pins);
        }
        drop(inner);
        self.refresh_ui();
    }

    fn delete_pin_folder(&self, folder_id: Uuid) {
        let mut inner = self.inner.borrow_mut();
        inner.pins.delete_folder(folder_id);
        save_pins(&inner.pins);
        drop(inner);
        self.refresh_ui();
    }

    fn activate_pin(&self, pin_id: Uuid) {
        let pin = self.inner.borrow().pins.get_pin(pin_id).cloned();
        let Some(pin) = pin else {
            return;
        };
        if self.inner.borrow().spaces.get(pin.space_id).is_none() {
            return;
        }
        self.switch_space(pin.space_id);
        let existing = self
            .inner
            .borrow()
            .tabs
            .find_by_pin(pin_id)
            .map(|tab| (tab.id, tab.url.clone()));
        if let Some((tab_id, url)) = existing {
            let active_id = self.inner.borrow().tabs.active_id();
            if active_id == Some(tab_id) {
                if url != pin.home_url {
                    self.navigate_active(&pin.home_url);
                }
            } else {
                self.activate_tab(tab_id, true);
            }
        } else {
            let tab_id = {
                let mut inner = self.inner.borrow_mut();
                inner.tabs.add(
                    TabEntry::new_with_url_in_space(
                        pin.space_id,
                        pin.home_url,
                        Some(pin.title),
                        false,
                        Some(pin.id),
                    ),
                    true,
                )
            };
            self.activate_tab(tab_id, true);
        }
    }

    fn reset_pin_home(&self, pin_id: Uuid) {
        let pin = self.inner.borrow().pins.get_pin(pin_id).cloned();
        if let Some(pin) = pin {
            if self.inner.borrow().spaces.get(pin.space_id).is_none() {
                return;
            }
            self.switch_space(pin.space_id);
            let existing = self
                .inner
                .borrow()
                .tabs
                .find_by_pin(pin_id)
                .map(|tab| tab.id);
            if let Some(tab_id) = existing {
                self.activate_tab(tab_id, true);
                self.navigate_active(&pin.home_url);
            } else {
                self.activate_pin(pin_id);
            }
        }
    }

    fn split_active_with_blank(&self) {
        let new_tab_id = {
            let mut inner = self.inner.borrow_mut();
            let Some(anchor) = inner.tabs.active_id() else {
                return;
            };
            if inner
                .splits
                .split_for_tab(anchor)
                .is_some_and(|split| split.is_full())
            {
                return;
            }
            let space_id = inner.active_space_id;
            let new_tab_id = inner
                .tabs
                .add(TabEntry::new_blank_in_space(space_id), false);
            if inner
                .splits
                .add_or_split(space_id, anchor, new_tab_id, SplitAxis::Horizontal)
                .is_none()
            {
                inner.tabs.close_in_space(new_tab_id);
                return;
            }
            new_tab_id
        };
        self.activate_tab(new_tab_id, true);
        self.focus_address_bar();
    }

    fn split_with_tab(&self, tab_id: Uuid) {
        let split_result = {
            let mut inner = self.inner.borrow_mut();
            let Some(anchor) = inner.tabs.active_id() else {
                return;
            };
            if anchor == tab_id
                || !inner
                    .tabs
                    .get(tab_id)
                    .is_some_and(|tab| tab.space_id == inner.active_space_id)
            {
                return;
            }
            if inner
                .splits
                .split_for_tab(anchor)
                .is_some_and(|split| split.is_full() || split.contains(tab_id))
            {
                return;
            }
            let space_id = inner.active_space_id;
            inner
                .splits
                .add_or_split(space_id, anchor, tab_id, SplitAxis::Horizontal)
        };
        if split_result.is_some() {
            self.activate_tab(tab_id, true);
        }
    }

    fn toggle_split_axis(&self) {
        let active_id = self.inner.borrow().tabs.active_id();
        let Some(active_id) = active_id else {
            return;
        };
        let updated = {
            let mut inner = self.inner.borrow_mut();
            inner
                .splits
                .split_for_tab_mut(active_id)
                .map(|split| split.toggle_axis())
                .is_some()
        };
        if updated {
            self.activate_tab(active_id, true);
        }
    }

    fn focus_split_pane(&self, delta: isize) {
        let active_id = self.inner.borrow().tabs.active_id();
        let Some(active_id) = active_id else {
            return;
        };
        let focused = {
            let mut inner = self.inner.borrow_mut();
            inner
                .splits
                .split_for_tab_mut(active_id)
                .and_then(|split| split.cycle_focus(delta))
        };
        if let Some(tab_id) = focused {
            self.activate_tab(tab_id, true);
        }
    }

    fn unsplit_tab(&self, tab_id: Uuid) {
        let active_id = self.inner.borrow().tabs.active_id();
        let removed = self.inner.borrow_mut().splits.remove_tab(tab_id).is_some();
        if removed {
            if let Some(active_id) = active_id {
                self.activate_tab(active_id, true);
            } else {
                self.persist_session();
                self.refresh_ui();
            }
        }
    }

    fn open_inspector(&self) {
        if let Some(wv) = self.active_webview() {
            if let Some(inspector) = wv.inspector() {
                inspector.show();
            }
        }
    }

    fn open_blank_tab(&self) {
        let id = {
            let mut inner = self.inner.borrow_mut();
            let space_id = inner.active_space_id;
            let tab = if space_id == PERSONAL_SPACE_ID {
                TabEntry::new_blank()
            } else {
                TabEntry::new_blank_in_space(space_id)
            };
            inner.tabs.add(tab, true)
        };
        self.activate_tab(id, true);
        self.focus_address_bar();
    }

    fn open_url_in_new_tab(&self, url: String) {
        let id = {
            let mut inner = self.inner.borrow_mut();
            let space_id = inner.active_space_id;
            let tab = if space_id == PERSONAL_SPACE_ID {
                TabEntry::new_with_url(url, None, false)
            } else {
                TabEntry::new_with_url_in_space(space_id, url, None, false, None)
            };
            inner.tabs.add(tab, true)
        };
        self.activate_tab(id, true);
    }

    fn open_settings_tab(&self, url: &str) {
        let existing_id = {
            let mut inner = self.inner.borrow_mut();
            let space_id = inner.active_space_id;
            let existing_id = inner
                .tabs
                .tabs_in_space(space_id)
                .into_iter()
                .find(
                    |tab| match (InternalRoute::parse(url), InternalRoute::parse(&tab.url)) {
                        (Some(requested), Some(existing)) => {
                            requested == existing
                                || (requested.settings_section().is_some()
                                    && existing.settings_section().is_some())
                        }
                        _ => false,
                    },
                )
                .map(|tab| tab.id);
            if let Some(tab_id) = existing_id {
                if let Some(tab) = inner.tabs.get_mut(tab_id) {
                    tab.url = url.to_string();
                    tab.title = fallback_title(url);
                    tab.is_built = false;
                }
            }
            existing_id
        };
        if let Some(tab_id) = existing_id {
            self.activate_tab(tab_id, true);
        } else {
            self.open_url_in_new_tab(url.to_string());
        }
    }

    fn detach_and_remove_webview(&self, tab_id: Uuid, webview: WebView) {
        if self.is_floating(tab_id) {
            self.unfloat();
        }
        self.find_bar.detach_webview(&webview);
        self.inner
            .borrow_mut()
            .user_content_managers
            .remove(&tab_id);
        self.stage.remove_webview(tab_id, &webview);
    }

    fn return_from_interstitial(&self, tab_id: Uuid, previous_url: &str, blocked_target: &str) {
        let (prev_to_load, old_handle) = {
            let mut inner = self.inner.borrow_mut();
            inner.pending_http.remove(&tab_id);
            inner.blocked_sites.remove(&tab_id);
            inner.tabs.select(tab_id);
            if !previous_url.is_empty()
                && previous_url != blocked_target
                && InternalRoute::parse(previous_url).is_none()
            {
                (Some(previous_url.to_string()), None)
            } else {
                inner.internal_routes.remove(&tab_id);
                if let Some(tab) = inner.tabs.get_mut(tab_id) {
                    tab.url.clear();
                    tab.title = "New Tab".to_string();
                    tab.is_built = false;
                }
                (None, inner.internal_views.remove(&tab_id))
            }
        };
        if let Some(handle) = old_handle {
            self.stage.remove_internal(tab_id, &handle.root);
        }
        if let Some(prev) = prev_to_load {
            self.navigate_active(&prev);
        } else {
            self.activate_tab(tab_id, true);
        }
    }

    fn close_active_tab(&self) {
        let active_id = self.inner.borrow().tabs.active_id();
        if let Some(id) = active_id {
            self.close_tab(id);
        }
    }

    fn close_tab(&self, id: Uuid) {
        let (
            removed_wv,
            removed_new_tab,
            removed_internal,
            next_active,
            was_active,
            visible_split_changed,
        ) = {
            let mut inner = self.inner.borrow_mut();
            let Some(tab) = inner.tabs.get(id).cloned() else {
                return;
            };
            inner.marked.remove(&id);
            inner.sleeping.remove(&id);
            inner.last_active.remove(&id);
            let was_active = inner.tabs.active_id() == Some(id);
            let visible_split_changed = inner
                .splits
                .split_for_tab(id)
                .is_some_and(|split| self.stage.is_showing_split(split.id));
            inner.favicons.remove(&id);
            inner.pending_http.remove(&id);
            inner.blocked_sites.remove(&id);
            inner.reader_tabs.remove(&id);
            inner.captured_media.remove(&id);
            if tab.pin_id.is_none()
                && !tab.url.trim().is_empty()
                && !inner.is_incognito
                && !inner.is_webapp
            {
                inner
                    .recently_closed
                    .push(&tab.url, &tab.title, tab.space_id);
            }
            let wv = inner.webviews.remove(&id);
            let new_tab = inner.new_tab_views.remove(&id);
            inner.new_tab_compact.remove(&id);
            inner.internal_routes.remove(&id);
            let internal = inner.internal_views.remove(&id);
            inner.splits.remove_tab(id);
            if tab.pin_id.is_some() {
                if let Some(tab) = inner.tabs.get_mut(id) {
                    tab.is_built = false;
                    tab.is_loading = false;
                    tab.is_playing_audio = false;
                    tab.is_muted = false;
                }
                if was_active {
                    let replacement = inner
                        .tabs
                        .tabs_in_space(tab.space_id)
                        .into_iter()
                        .filter(|candidate| candidate.id != id)
                        .find(|candidate| candidate.pin_id.is_none())
                        .or_else(|| {
                            inner
                                .tabs
                                .tabs_in_space(tab.space_id)
                                .into_iter()
                                .find(|candidate| candidate.id != id)
                        })
                        .map(|candidate| candidate.id);
                    let next_id = replacement.unwrap_or_else(|| {
                        inner
                            .tabs
                            .add(TabEntry::new_blank_in_space(tab.space_id), false)
                    });
                    inner.tabs.select(next_id);
                }
            } else {
                inner.tabs.close_in_space(id);
            }
            let next = inner.tabs.active_id();
            (
                wv,
                new_tab,
                internal,
                next,
                was_active,
                visible_split_changed,
            )
        };

        if let Some(wv) = removed_wv {
            self.detach_and_remove_webview(id, wv);
        }
        if let Some(new_tab) = removed_new_tab {
            self.stage.remove_new_tab(id, &new_tab);
        }
        if let Some(handle) = removed_internal {
            self.stage.remove_internal(id, &handle.root);
        }

        if was_active || visible_split_changed {
            if let Some(next_id) = next_active {
                self.activate_tab(next_id, true);
            }
        } else {
            self.persist_session();
            self.refresh_ui();
        }
    }

    fn cycle_tab(&self, delta: isize) {
        let next = {
            let mut inner = self.inner.borrow_mut();
            let space_id = inner.active_space_id;
            inner.tabs.select_relative_in_space(space_id, delta)
        };
        if let Some(id) = next {
            self.activate_tab(id, true);
        }
    }

    fn select_tab_index_in_active_space(&self, index: usize) {
        let next = {
            let mut inner = self.inner.borrow_mut();
            let space_id = inner.active_space_id;
            inner.tabs.select_index_in_space(space_id, index)
        };
        if let Some(id) = next {
            self.activate_tab(id, true);
        }
    }

    /// Activates `id`, lazily constructing its `webkit6::WebView` only if it has a URL
    /// and has not been instantiated yet.
    fn activate_tab(&self, id: Uuid, save: bool) {
        let redock = {
            let s = self.inner.borrow();
            self.floating.borrow().as_ref().is_some_and(|p| {
                p.tab == id
                    || s.splits
                        .split_for_tab(id)
                        .is_some_and(|split| split.contains(p.tab))
                    || s.tabs.get(id).map(|t| t.space_id) != s.tabs.get(p.tab).map(|t| t.space_id)
            })
        };
        if redock {
            self.unfloat();
        }
        let (url_to_build, space_id, split) = {
            let mut inner = self.inner.borrow_mut();
            Self::mark_activity(&mut inner, id);
            if !inner.tabs.select(id) {
                return;
            }
            let Some(space_id) = inner.tabs.get(id).map(|tab| tab.space_id) else {
                return;
            };
            inner.active_space_id = space_id;
            let split = inner.splits.split_for_tab_mut(id).map(|split| {
                split.focused = Some(id);
                split.clone()
            });
            let already_built = inner.webviews.contains_key(&id);
            let url = inner
                .tabs
                .get(id)
                .map(|t| t.url.clone())
                .unwrap_or_default();
            let build_url =
                if !already_built && !url.is_empty() && InternalRoute::parse(&url).is_none() {
                    Some(url)
                } else {
                    None
                };
            (build_url, space_id, split)
        };

        self.apply_theme_for_space(space_id);

        if let Some(split) = split {
            let tabs = {
                let inner = self.inner.borrow();
                split
                    .tabs
                    .iter()
                    .filter_map(|tab_id| inner.tabs.get(*tab_id).cloned())
                    .collect::<Vec<_>>()
            };
            let mut panes = Vec::with_capacity(tabs.len());
            for tab in tabs {
                let content = if let Some(route) = InternalRoute::parse(&tab.url) {
                    self.ensure_internal_view(tab.id, route)
                        .map(PaneContent::Internal)
                } else if tab.url.is_empty() {
                    self.ensure_new_tab_view_with_compact(tab.id, true);
                    self.inner
                        .borrow()
                        .new_tab_views
                        .get(&tab.id)
                        .cloned()
                        .map(PaneContent::NewTab)
                } else {
                    let webview = self.ensure_webview(tab.id, &tab.url);
                    Some(PaneContent::WebView(webview))
                };
                if let Some(content) = content {
                    panes.push(SplitPaneSlot {
                        tab_id: tab.id,
                        content,
                        is_focused: split.focused == Some(tab.id),
                    });
                }
            }
            let pane_is_webview = panes
                .iter()
                .map(|pane| matches!(&pane.content, PaneContent::WebView(_)))
                .collect::<Vec<_>>();
            if self.stage.matches_split(&split, &pane_is_webview) {
                self.stage.update_focus_ring(id);
            } else {
                let weak = self.self_weak.clone();
                let on_focus = Rc::new(move |tab_id| {
                    if let Some(ctrl) = weak.upgrade() {
                        ctrl.activate_tab(tab_id, true);
                    }
                });
                let weak = self.self_weak.clone();
                let on_unsplit = Rc::new(move |tab_id| {
                    if let Some(ctrl) = weak.upgrade() {
                        ctrl.unsplit_tab(tab_id);
                    }
                });
                let weak = self.self_weak.clone();
                let on_close = Rc::new(move |tab_id| {
                    if let Some(ctrl) = weak.upgrade() {
                        ctrl.close_tab(tab_id);
                    }
                });
                let weak = self.self_weak.clone();
                let on_resize = Rc::new(move |split_id: Uuid, sizes: Vec<f64>| {
                    if let Some(ctrl) = weak.upgrade() {
                        let updated = {
                            let mut inner = ctrl.inner.borrow_mut();
                            if let Some(split) = inner.splits.split_by_id_mut(split_id) {
                                split.set_sizes(&sizes);
                                true
                            } else {
                                false
                            }
                        };
                        if updated {
                            ctrl.persist_session();
                        }
                    }
                });
                self.stage
                    .show_split(&split, panes, on_focus, on_unsplit, on_close, on_resize);
            }
        } else {
            let route = self
                .inner
                .borrow()
                .tabs
                .get(id)
                .and_then(|tab| InternalRoute::parse(&tab.url));
            if let Some(route) = route {
                self.ensure_internal_view(id, route);
            } else if let Some(url) = url_to_build {
                self.ensure_webview(id, &url);
            } else if !self.inner.borrow().webviews.contains_key(&id)
                && !self.inner.borrow().internal_views.contains_key(&id)
            {
                self.ensure_new_tab_view_with_compact(id, false);
            }
            let content = {
                let inner = self.inner.borrow();
                inner
                    .webviews
                    .get(&id)
                    .cloned()
                    .map(PaneContent::WebView)
                    .or_else(|| {
                        inner
                            .internal_views
                            .get(&id)
                            .map(|handle| handle.root.clone())
                            .map(PaneContent::Internal)
                    })
                    .or_else(|| {
                        inner
                            .new_tab_views
                            .get(&id)
                            .cloned()
                            .map(PaneContent::NewTab)
                    })
            };
            if let Some(content) = content {
                self.stage.show_single(id, content);
            }
        }
        let active_webview = { self.inner.borrow().webviews.get(&id).cloned() };
        self.find_bar.set_webview(active_webview.as_ref());
        if let Some(webview) = active_webview {
            webview.grab_focus();
        }

        if save {
            self.persist_session();
        }
        self.refresh_ui();
    }

    fn ensure_new_tab_view_with_compact(&self, tab_id: Uuid, compact: bool) {
        let (existing_page, existing_compact) = {
            let inner = self.inner.borrow();
            (
                inner.new_tab_views.get(&tab_id).cloned(),
                inner.new_tab_compact.get(&tab_id).copied(),
            )
        };
        if existing_page.is_some() && existing_compact == Some(compact) {
            return;
        }
        if let Some(page) = existing_page {
            {
                let mut inner = self.inner.borrow_mut();
                inner.new_tab_views.remove(&tab_id);
                inner.new_tab_compact.remove(&tab_id);
            }
            self.stage.remove_new_tab(tab_id, &page);
        }
        let space_id = {
            let inner = self.inner.borrow();
            inner
                .tabs
                .get(tab_id)
                .map_or(inner.active_space_id, |tab| tab.space_id)
        };
        let favicon_db = self
            .session_for_space(space_id)
            .website_data_manager()
            .filter(|manager| manager.is_favicons_enabled())
            .and_then(|manager| manager.favicon_database());
        let config = {
            let inner = self.inner.borrow();
            let favorites = inner
                .pins
                .favorites_for(space_id)
                .into_iter()
                .cloned()
                .collect::<Vec<_>>();
            let settings = inner.settings.new_tab.clone();
            let top_sites = if settings.show_top_sites
                && settings.layout == crate::core::settings::NewTabLayout::Balanced
            {
                let shown: HashSet<_> = favorites
                    .iter()
                    .map(|pin| pin.home_url.as_str())
                    .chain(settings.custom_tiles.iter().map(|tile| tile.url.as_str()))
                    .filter_map(normalized_host)
                    .collect();
                inner
                    .history
                    .top_sites(8 + shown.len())
                    .into_iter()
                    .filter(|site| !shown.contains(&site.host))
                    .take(8)
                    .collect()
            } else {
                Vec::new()
            };
            NewTabConfig {
                spaces: inner.spaces.spaces().to_vec(),
                active_space_id: space_id,
                engine_name: inner.settings.search_engine.display_name().to_string(),
                favorites,
                favicons: inner
                    .tabs
                    .tabs_in_space(space_id)
                    .into_iter()
                    .filter_map(|tab| Some((tab.url.clone(), inner.favicons.get(&tab.id)?.clone())))
                    .collect(),
                favicon_db,
                private: inner.is_incognito,
                top_sites,
                compact,
                settings,
            }
        };
        let ctrl = self.clone();
        let on_submit = Rc::new(move |input: String| ctrl.submit_new_tab_input(input));
        let ctrl = self.clone();
        let on_open_url = Rc::new(move |url: String| ctrl.navigate_active(&url));
        let ctrl = self.clone();
        let on_add_tile = Rc::new(move |title: String, url: String| {
            let mut settings = ctrl.inner.borrow().settings.clone();
            settings
                .new_tab
                .custom_tiles
                .push(crate::core::settings::CustomTile {
                    id: Uuid::new_v4(),
                    title,
                    url,
                });
            ctrl.apply_settings(settings);
        });
        let ctrl = self.clone();
        let on_remove_tile = Rc::new(move |tile_id| {
            let mut settings = ctrl.inner.borrow().settings.clone();
            settings
                .new_tab
                .custom_tiles
                .retain(|tile| tile.id != tile_id);
            ctrl.apply_settings(settings);
        });
        let ctrl = self.clone();
        let on_switch_space = Rc::new(move |space_id, origin| {
            ctrl.switch_space_with_origin(space_id, origin);
        });
        let ctrl = self.clone();
        let on_manage_profiles = Rc::new(move || {
            ctrl.open_settings_tab("pane://settings/profiles");
        });
        let weak = self.self_weak.clone();
        let on_customize = Rc::new(move || {
            if let Some(ctrl) = weak.upgrade() {
                ctrl.open_settings_tab(InternalRoute::SettingsLayout.url());
            }
        });
        let weak = self.self_weak.clone();
        let on_activate_pin = Rc::new(move |id| {
            if let Some(ctrl) = weak.upgrade() {
                ctrl.activate_pin(id);
            }
        });
        let page = build_new_tab_view(
            &config,
            NewTabCallbacks {
                on_submit,
                on_open_url,
                on_add_tile,
                on_remove_tile,
                on_switch_space,
                on_customize,
                on_activate_pin,
                on_manage_profiles,
            },
        );
        {
            let mut inner = self.inner.borrow_mut();
            inner.new_tab_views.insert(tab_id, page);
            inner.new_tab_compact.insert(tab_id, compact);
        }
    }

    fn ensure_internal_view(&self, tab_id: Uuid, route: InternalRoute) -> Option<GtkBox> {
        let (existing, existing_route, pending_http) = {
            let inner = self.inner.borrow();
            (
                inner.internal_views.get(&tab_id).cloned(),
                inner.internal_routes.get(&tab_id).copied(),
                inner.pending_http.get(&tab_id).cloned(),
            )
        };
        let custom = match route {
            InternalRoute::Devices => Some(self.devices_page()),
            InternalRoute::Import => Some(self.import_page()),
            InternalRoute::Passkeys => Some(self.passkeys_page()),
            InternalRoute::Updates => Some(self.updates_page()),
            InternalRoute::History => Some(self.history_page()),
            InternalRoute::Tools => Some(self.browsing_tools_page()),
            InternalRoute::Reading => Some(self.reading_page()),
            InternalRoute::Shortcuts => Some(self.shortcut_page()),
            InternalRoute::Tasks => Some(self.task_page()),
            _ => None,
        };
        if let Some(root) = custom {
            if let Some(old) = existing {
                self.stage.remove_internal(tab_id, &old.root);
            }
            let mut state = self.inner.borrow_mut();
            state
                .internal_views
                .insert(tab_id, SettingsPageHandle::from_root(root.clone()));
            state.internal_routes.insert(tab_id, route);
            return Some(root);
        }
        if route == InternalRoute::SettingsPrivacy {
            if let Some((target_url, previous_url)) = pending_http {
                if let Some(handle) = existing.clone() {
                    self.stage.remove_internal(tab_id, &handle.root);
                }
                let weak = self.self_weak.clone();
                let continue_url = target_url.clone();
                let target_for_back = target_url.clone();
                let root = build_https_interstitial(
                    &target_url,
                    Rc::new(move || {
                        if let Some(controller) = weak.upgrade() {
                            {
                                let mut inner = controller.inner.borrow_mut();
                                inner.pending_http.remove(&tab_id);
                                if let Some(host) = normalized_host(&continue_url) {
                                    inner.https_bypass.allow_for_session(&host);
                                }
                                inner.tabs.select(tab_id);
                            }
                            controller.navigate_active(&continue_url);
                        }
                    }),
                    {
                        let weak = self.self_weak.clone();
                        Rc::new(move || {
                            if let Some(controller) = weak.upgrade() {
                                controller.return_from_interstitial(
                                    tab_id,
                                    &previous_url,
                                    &target_for_back,
                                );
                            }
                        })
                    },
                );
                let handle = SettingsPageHandle::from_root(root);
                let root = handle.root.clone();
                let mut inner = self.inner.borrow_mut();
                inner.internal_views.insert(tab_id, handle);
                inner.internal_routes.insert(tab_id, route);
                return Some(root);
            }
        }
        if route == InternalRoute::Vault {
            if let Some(handle) = existing {
                self.stage.remove_internal(tab_id, &handle.root);
            }
            let weak = self.self_weak.clone();
            let vault_rc = self.inner.borrow().vault.clone();
            let root = crate::ui::vault_page::build(
                vault_rc,
                crate::ui::vault_page::VaultPageCallbacks {
                    on_open_passkeys: {
                        let weak = weak.clone();
                        Rc::new(move || {
                            if let Some(ctrl) = weak.upgrade() {
                                ctrl.open_settings_tab(InternalRoute::Passkeys.url());
                            }
                        })
                    },
                    on_open_sync_settings: Rc::new(move || {
                        if let Some(ctrl) = weak.upgrade() {
                            ctrl.navigate_active(InternalRoute::SettingsSync.url());
                        }
                    }),
                },
            );
            let handle = SettingsPageHandle::from_root(root);
            let root = handle.root.clone();
            let mut inner = self.inner.borrow_mut();
            inner.internal_views.insert(tab_id, handle);
            inner.internal_routes.insert(tab_id, route);
            return Some(root);
        }
        let blocked_entry = if route == InternalRoute::Shield {
            self.inner.borrow().blocked_sites.get(&tab_id).cloned()
        } else {
            None
        };
        if existing_route == Some(route)
            && route != InternalRoute::Bookmarks
            && route != InternalRoute::Vault
            && blocked_entry.is_none()
        {
            return existing.map(|handle| handle.root);
        }
        if let Some(handle) = existing {
            if blocked_entry.is_none() && handle.select_route(route) {
                self.inner
                    .borrow_mut()
                    .internal_routes
                    .insert(tab_id, route);
                return Some(handle.root);
            }
            self.stage.remove_internal(tab_id, &handle.root);
        }
        let settings = self.inner.borrow().settings.clone();
        let weak = self.self_weak.clone();
        let on_change = Rc::new(move |mut settings: Settings| {
            if let Some(controller) = weak.upgrade() {
                settings.tools = controller.inner.borrow().settings.tools.clone();
                controller.apply_settings(settings);
            }
        });
        let weak = self.self_weak.clone();
        let on_route = Rc::new(move |url: String| {
            if let Some(controller) = weak.upgrade() {
                controller.navigate_active(&url);
            }
        });
        let weak = self.self_weak.clone();
        let blocked_for_back = blocked_entry.clone();
        let on_back = Rc::new(move || {
            if let Some(controller) = weak.upgrade() {
                if let Some((host, _, previous_url)) = blocked_for_back.as_ref() {
                    controller.return_from_interstitial(tab_id, previous_url, host);
                } else if let Some(webview) = controller.active_webview() {
                    if webview.can_go_back() {
                        webview.go_back();
                    } else {
                        controller.return_from_interstitial(tab_id, "", "");
                    }
                } else {
                    controller.return_from_interstitial(tab_id, "", "");
                }
            }
        });
        let weak = self.self_weak.clone();
        let on_welcome = Rc::new(move || {
            if let Some(controller) = weak.upgrade() {
                let mut settings = controller.inner.borrow().settings.clone();
                settings.onboarding_completed_version = 0;
                controller.apply_settings(settings);
                controller.open_welcome_setup();
            }
        });
        let weak = self.self_weak.clone();
        let on_clear_data = Rc::new(move |options| {
            if let Some(controller) = weak.upgrade() {
                controller.clear_browsing_data(options);
            }
        });
        let weak = self.self_weak.clone();
        let on_shield_change = Rc::new(move |enabled| {
            if let Some(controller) = weak.upgrade() {
                controller.set_global_shield(enabled);
            }
        });
        let weak = self.self_weak.clone();
        let on_shield_data_change = Rc::new(move |blocker, lists| {
            if let Some(controller) = weak.upgrade() {
                controller.set_shield_data(blocker, lists);
            }
        });
        let weak = self.self_weak.clone();
        let on_backup_export = Rc::new(move |passphrase: String, path: std::path::PathBuf| {
            weak.upgrade()
                .ok_or_else(|| "Browser window is no longer available.".to_string())?
                .export_backup(&passphrase, &path)
        });
        let weak = self.self_weak.clone();
        let on_backup_import = Rc::new(move |passphrase: String, path: std::path::PathBuf| {
            weak.upgrade()
                .ok_or_else(|| "Browser window is no longer available.".to_string())?
                .import_backup(&passphrase, &path)
                .map(|_| ())
        });
        let weak = self.self_weak.clone();
        let on_bookmarks_change = Rc::new(move |store: BookmarkStore| {
            if let Some(controller) = weak.upgrade() {
                controller.set_bookmarks(store);
            }
        });
        let weak = self.self_weak.clone();
        let on_open_url = Rc::new(move |url: String, new_tab: bool| {
            if let Some(controller) = weak.upgrade() {
                if new_tab {
                    controller.open_url_in_new_tab(url);
                } else {
                    controller.navigate_active(&url);
                }
            }
        });
        let weak = self.self_weak.clone();
        let on_download_settings_change = Rc::new(move |dl: DownloadSettings| {
            if let Some(controller) = weak.upgrade() {
                controller.set_download_settings(dl);
            }
        });
        let weak = self.self_weak.clone();
        let on_userscripts_change = Rc::new(move |store: UserscriptStore| {
            if let Some(controller) = weak.upgrade() {
                controller.set_userscripts(store);
            }
        });
        let weak = self.self_weak.clone();
        let on_create_space = Rc::new(move |name, accent, icon, shares_sign_ins| {
            weak.upgrade().map_or(PERSONAL_SPACE_ID, |controller| {
                controller.create_space_returning_id(name, accent, icon, shares_sign_ins)
            })
        });
        let weak = self.self_weak.clone();
        let on_update_space = Rc::new(move |id, name, accent, icon, shares_sign_ins| {
            if let Some(controller) = weak.upgrade() {
                controller.update_space(id, name, accent, icon, shares_sign_ins);
            }
        });
        let weak = self.self_weak.clone();
        let on_update_profile_appearance =
            Rc::new(move |id, custom_color, tint_strength, wallpaper_path| {
                if let Some(controller) = weak.upgrade() {
                    controller.update_profile_appearance(
                        id,
                        custom_color,
                        tint_strength,
                        wallpaper_path,
                    );
                }
            });
        let weak = self.self_weak.clone();
        let on_delete_space = Rc::new(move |id| {
            if let Some(controller) = weak.upgrade() {
                controller.delete_space(id);
            }
        });
        let weak = self.self_weak.clone();
        let on_switch_space = Rc::new(move |id, origin| {
            if let Some(controller) = weak.upgrade() {
                controller.switch_space_with_origin(id, origin);
            }
        });
        let weak = self.self_weak.clone();
        let on_curtain_change = Rc::new(move |store: CurtainStore| {
            if let Some(controller) = weak.upgrade() {
                let _ = store.save(&CurtainStore::store_path());
                controller.curtain.update_store(store);
                controller.refresh_chrome();
            }
        });
        let weak = self.self_weak.clone();
        let on_vault_unlock_keyring = Rc::new(move || {
            weak.upgrade()
                .ok_or_else(|| "Browser window is no longer available.".to_string())?
                .unlock_vault_keyring()
        });
        let weak = self.self_weak.clone();
        let on_vault_lock = Rc::new(move || {
            if let Some(controller) = weak.upgrade() {
                controller.lock_vault();
            }
        });
        let weak = self.self_weak.clone();
        let on_sync_now = Rc::new(move || {
            weak.upgrade()
                .ok_or_else(|| "Browser window is no longer available.".to_string())?
                .sync_now_blocking()
        });
        let weak = self.self_weak.clone();
        let on_mcp_toggle = Rc::new(move |enabled: bool| {
            weak.upgrade()
                .ok_or_else(|| "Browser window is no longer available.".to_string())?
                .toggle_mcp_bridge(enabled)
        });
        let (
            spaces,
            active_space_id,
            website_blocker,
            shield_lists,
            bookmark_store,
            download_engine,
            userscript_store,
            blocked_count,
            blocked_site,
            vault_unlocked,
            vault_backend_label,
        ) = {
            let inner = self.inner.borrow();
            let blocked_count = inner
                .shield_lists
                .lists
                .iter()
                .chain(&inner.shield_lists.custom_subscriptions)
                .filter(|list| list.enabled)
                .map(|list| list.domains.len())
                .sum::<usize>()
                + inner.website_blocker.custom_blocked_domains.len();
            let vault_borrow = inner.vault.borrow();
            (
                inner.spaces.spaces().to_vec(),
                inner.active_space_id,
                inner.website_blocker.clone(),
                inner.shield_lists.clone(),
                inner.bookmarks.clone(),
                inner.download_engine.clone(),
                inner.userscripts.clone(),
                blocked_count,
                blocked_entry.map(|(host, reason, _)| (host, reason)),
                vault_borrow.is_unlocked(),
                vault_borrow.backend().display_name().to_string(),
            )
        };
        let curtain_store = self.curtain.store_snapshot();
        let handle = build_settings_page(
            route,
            settings,
            self.shield.is_enabled(),
            SettingsPageCallbacks {
                tab_position: self.tab_position_control(),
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
                mcp_socket_path: default_socket_path().display().to_string(),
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
            },
        );
        let stale_new_tab = {
            let mut inner = self.inner.borrow_mut();
            inner.new_tab_compact.remove(&tab_id);
            inner.new_tab_views.remove(&tab_id)
        };
        if let Some(stale) = stale_new_tab {
            self.stage.remove_new_tab(tab_id, &stale);
        }
        let root = handle.root.clone();
        let mut inner = self.inner.borrow_mut();
        inner.internal_views.insert(tab_id, handle);
        inner.internal_routes.insert(tab_id, route);
        Some(root)
    }

    fn submit_new_tab_input(&self, raw: String) {
        let engine = self.inner.borrow().settings.search_engine.clone();
        let resolved = if engine == SearchEngine::Google {
            resolve_input(&raw)
        } else {
            resolve_input_with_engine(&raw, &engine)
        };
        if let Some(url) = resolved {
            self.address_entry.remove_css_class("error");
            self.address_entry.set_tooltip_text(None);
            self.navigate_active(&url);
        } else if !raw.trim().is_empty() {
            self.address_entry.add_css_class("error");
            self.address_entry
                .set_tooltip_text(Some("Custom search URL must include %s"));
        }
    }

    fn navigate_active(&self, url: &str) {
        let redock = self
            .inner
            .borrow()
            .tabs
            .active_id()
            .is_some_and(|id| self.is_floating(id));
        if redock {
            self.return_video(false);
        }
        let sanitized = {
            let inner = self.inner.borrow();
            if inner.settings.privacy.strip_tracking_params {
                strip_tracking_params(url)
            } else {
                url.to_string()
            }
        };
        let url = sanitized.as_str();
        let active_id = { self.inner.borrow().tabs.active_id() };
        let Some(active_id) = active_id else {
            return;
        };

        if let Some(route) = InternalRoute::parse(url) {
            let (old_webview, stale_internal) = {
                let mut inner = self.inner.borrow_mut();
                inner.reader_tabs.remove(&active_id);
                inner.pending_http.remove(&active_id);
                let cleared_block = inner.blocked_sites.remove(&active_id).is_some();
                let stale_internal = if route == InternalRoute::Shield && cleared_block {
                    inner.internal_routes.remove(&active_id);
                    inner.internal_views.remove(&active_id)
                } else {
                    None
                };
                if let Some(tab) = inner.tabs.get_mut(active_id) {
                    tab.url = url.to_string();
                    tab.title = fallback_title(url);
                    tab.is_built = false;
                }
                (inner.webviews.remove(&active_id), stale_internal)
            };
            if let Some(webview) = old_webview {
                self.detach_and_remove_webview(active_id, webview);
            }
            if let Some(handle) = stale_internal {
                self.stage.remove_internal(active_id, &handle.root);
            }
            self.activate_tab(active_id, true);
            return;
        }

        let old_internal = {
            let mut inner = self.inner.borrow_mut();
            inner.reader_tabs.remove(&active_id);
            inner.pending_http.remove(&active_id);
            inner.blocked_sites.remove(&active_id);
            inner.internal_routes.remove(&active_id);
            inner.internal_views.remove(&active_id)
        };
        if let Some(handle) = old_internal {
            self.stage.remove_internal(active_id, &handle.root);
        }

        let existing_wv = {
            let mut inner = self.inner.borrow_mut();
            if let Some(tab) = inner.tabs.get_mut(active_id) {
                tab.url = url.to_string();
                tab.title = fallback_title(url);
            }
            inner.webviews.get(&active_id).cloned()
        };

        if let Some(wv) = existing_wv {
            wv.load_uri(url);
            wv.grab_focus();
        } else {
            self.ensure_webview(active_id, url);
            self.activate_tab(active_id, false);
            if let Some(webview) = self.active_webview() {
                webview.grab_focus();
            }
        }

        self.persist_session();
        self.refresh_ui();
    }

    fn session_for_space(&self, space_id: Uuid) -> NetworkSession {
        let session = {
            let inner = self.inner.borrow();
            if inner.is_incognito {
                return inner
                    .sessions
                    .get(&PERSONAL_SPACE_ID)
                    .expect("incognito session is initialized")
                    .clone();
            }
            let space = inner
                .spaces
                .get(space_id)
                .cloned()
                .unwrap_or_else(Space::personal);
            if space.uses_isolated_session() {
                inner.sessions.get(&space_id).cloned()
            } else {
                Some(
                    inner
                        .sessions
                        .get(&PERSONAL_SPACE_ID)
                        .expect("Personal WebKit session is initialized")
                        .clone(),
                )
            }
        };
        if let Some(session) = session {
            return session;
        }

        let isolated = build_session_for_space(space_id, false);
        self.downloads.attach_session(&isolated);
        let mut inner = self.inner.borrow_mut();
        match inner.sessions.entry(space_id) {
            HashEntry::Occupied(entry) => entry.get().clone(),
            HashEntry::Vacant(entry) => entry.insert(isolated).clone(),
        }
    }

    fn ensure_webview(&self, tab_id: Uuid, initial_url: &str) -> WebView {
        if let Some(existing) = self.inner.borrow().webviews.get(&tab_id).cloned() {
            return existing;
        }

        let callbacks = {
            let ctrl_title = self.clone();
            let ctrl_uri = self.clone();
            let ctrl_loading = self.clone();
            let ctrl_progress = self.clone();
            let ctrl_new_tab = self.clone();
            let ctrl_finished = self.clone();
            let ctrl_favicon = self.clone();
            let ctrl_popup = self.clone();
            let ctrl_http = self.clone();
            let ctrl_blocked = self.clone();
            let ctrl_check_blocked = self.clone();
            let ctrl_bypass = self.clone();
            let ctrl_audio = self.clone();
            let ctrl_media = self.clone();
            let ctrl_gm = self.clone();
            let ctrl_curtain = self.clone();
            let ctrl_vault = self.clone();
            let userscripts = self.inner.borrow().userscripts.scripts.clone();

            WebViewCallbacks {
                on_title_changed: Rc::new(move |id, title| {
                    {
                        let mut inner = ctrl_title.inner.borrow_mut();
                        if let Some(tab) = inner.tabs.get_mut(id) {
                            tab.title = title;
                        }
                    }
                    ctrl_title.persist_session();
                    ctrl_title.refresh_ui();
                }),
                on_uri_changed: Rc::new(move |id, uri| {
                    ctrl_uri.apply_zoom_for_uri(id, &uri);
                    {
                        let mut inner = ctrl_uri.inner.borrow_mut();
                        let changed = inner.tabs.get(id).is_some_and(|tab| tab.url != uri);
                        if changed {
                            inner.reader_tabs.remove(&id);
                            inner.captured_media.remove(&id);
                        }
                        if let Some(tab) = inner.tabs.get_mut(id) {
                            tab.url = uri.clone();
                            if tab.title == "New Tab" || tab.title.trim().is_empty() {
                                tab.title = fallback_title(&uri);
                            }
                        }
                    }
                    ctrl_uri.persist_session();
                    ctrl_uri.refresh_ui();
                }),
                on_loading_changed: Rc::new(move |id, loading| {
                    {
                        let mut inner = ctrl_loading.inner.borrow_mut();
                        if let Some(tab) = inner.tabs.get_mut(id) {
                            tab.is_loading = loading;
                        }
                    }
                    ctrl_loading.refresh_ui();
                }),
                on_progress_changed: Rc::new(move |id, progress| {
                    if ctrl_progress.inner.borrow().tabs.active_id() == Some(id) {
                        ctrl_progress.update_progress(progress);
                    }
                }),
                on_preview: {
                    let weak = self.self_weak.clone();
                    Rc::new(move |url| {
                        if let Some(c) = weak.upgrade() {
                            if c.inner.borrow().tabs.active_id() == Some(tab_id) {
                                c.open_panel(&url, false);
                            }
                        }
                    })
                },
                on_open_new_tab: Rc::new(move |url| {
                    ctrl_new_tab.open_url_in_new_tab(url);
                }),
                on_popup_blocked: Rc::new(move |url| ctrl_popup.show_popup_blocked(url)),
                on_http_warning: Rc::new(move |url| ctrl_http.show_https_interstitial(tab_id, url)),
                on_blocked_site: Rc::new(move |host, reason| {
                    ctrl_blocked.show_blocked_site(tab_id, host, reason)
                }),
                check_blocked_site: Rc::new(move |host| {
                    ctrl_check_blocked
                        .inner
                        .borrow()
                        .website_blocker
                        .check_host(host)
                }),
                is_https_bypassed: Rc::new(move |host| {
                    ctrl_bypass.inner.borrow().https_bypass.is_allowed(host)
                }),
                is_strip_tracking: {
                    let ctrl = self.clone();
                    Rc::new(move || ctrl.inner.borrow().settings.privacy.strip_tracking_params)
                },
                is_https_only: {
                    let ctrl = self.clone();
                    Rc::new(move || ctrl.inner.borrow().settings.privacy.https_only)
                },
                dusk: self.dusk.clone(),
                curtain: self.curtain.clone(),
                on_load_finished: Rc::new(move |id, url, title| {
                    if url.is_empty() {
                        return;
                    }
                    let is_incognito = ctrl_finished.inner.borrow().is_incognito;
                    if !is_incognito {
                        let mut inner = ctrl_finished.inner.borrow_mut();
                        let title = if title.trim().is_empty() {
                            fallback_title(&url)
                        } else {
                            title
                        };
                        inner
                            .history
                            .record_visit(&url, &title, current_unix_time());
                        let history = inner.history.clone();
                        drop(inner);
                        if let Err(error) = history.save(&ctrl_finished.history_path) {
                            eprintln!("pane: failed to save browsing history: {error}");
                        }
                    }
                    if ctrl_finished.inner.borrow().tabs.active_id() == Some(id)
                        && ctrl_finished.address.dirty.get()
                    {
                        ctrl_finished.update_autocomplete(&ctrl_finished.address_entry.text());
                    }
                }),
                on_favicon_changed: Rc::new(move |id, favicon| {
                    let mut inner = ctrl_favicon.inner.borrow_mut();
                    if let Some(favicon) = favicon {
                        inner.favicons.insert(id, favicon);
                    } else {
                        inner.favicons.remove(&id);
                    }
                    drop(inner);
                    ctrl_favicon.rebuild_sidebar_rows();
                }),
                on_audio_changed: Rc::new(move |id, playing| {
                    let changed = {
                        let mut inner = ctrl_audio.inner.borrow_mut();
                        if let Some(tab) = inner.tabs.get_mut(id) {
                            if tab.is_playing_audio != playing {
                                tab.is_playing_audio = playing;
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        }
                    };
                    if changed {
                        ctrl_audio.refresh_ui();
                    }
                }),
                on_media_captured: Rc::new(move |id, payload| {
                    ctrl_media.handle_media_captured(id, payload);
                }),
                on_gm_message: Rc::new(move |id, raw| {
                    ctrl_gm.handle_gm_message(id, raw);
                }),
                on_curtain_message: Rc::new(move |id, raw| {
                    ctrl_curtain.handle_curtain_message(id, raw);
                }),
                enable_vault: self.vault_allowed(),
                on_vault_capture: Rc::new(move |id, raw| {
                    ctrl_vault.handle_vault_capture(id, raw);
                }),
                userscripts,
            }
        };

        let initial_zoom = normalized_host(initial_url)
            .map(|host| self.inner.borrow().settings.zoom_for_host(&host))
            .unwrap_or(1.0);
        let (space_id, initial_muted) = self
            .inner
            .borrow()
            .tabs
            .get(tab_id)
            .map(|tab| (tab.space_id, tab.is_muted))
            .unwrap_or((PERSONAL_SPACE_ID, false));
        let session = self.session_for_space(space_id);
        let privacy = self.inner.borrow().settings.privacy.clone();
        let resume = self.inner.borrow_mut().sleeping.remove(&tab_id).flatten();
        let (wv, content_manager) = build_webview(
            tab_id,
            initial_url,
            initial_zoom,
            &session,
            &privacy,
            &self.shield,
            callbacks,
            resume,
        );
        if initial_muted {
            wv.set_is_muted(true);
        }
        let new_tab_view = {
            let mut inner = self.inner.borrow_mut();
            inner.new_tab_compact.remove(&tab_id);
            inner.new_tab_views.remove(&tab_id)
        };
        if let Some(new_tab_view) = new_tab_view {
            self.stage.remove_new_tab(tab_id, &new_tab_view);
        }
        let internal_view = {
            let mut inner = self.inner.borrow_mut();
            inner.pending_http.remove(&tab_id);
            inner.blocked_sites.remove(&tab_id);
            inner.internal_routes.remove(&tab_id);
            inner.internal_views.remove(&tab_id)
        };
        if let Some(handle) = internal_view {
            self.stage.remove_internal(tab_id, &handle.root);
        }

        {
            let mut inner = self.inner.borrow_mut();
            inner.last_active.insert(tab_id, std::time::Instant::now());
            inner.webviews.insert(tab_id, wv.clone());
            inner.user_content_managers.insert(tab_id, content_manager);
            if let Some(tab) = inner.tabs.get_mut(tab_id) {
                tab.is_built = true;
            }
        }
        self.wire_page_menu(&wv, tab_id);
        self.stage.register_webview(tab_id, &wv);

        wv
    }

    fn toggle_shield_for_active_site(&self) {
        let host = self
            .inner
            .borrow()
            .tabs
            .active()
            .and_then(|tab| web_host(&tab.url));
        let Some(host) = host else {
            return;
        };
        self.shield.toggle_host(&host);
        self.persist_session();
        self.refresh_chrome();
        if let Some(wv) = self.active_webview() {
            wv.reload();
        }
    }

    fn active_webview(&self) -> Option<WebView> {
        let inner = self.inner.borrow();
        let active_id = inner.tabs.active_id()?;
        inner.webviews.get(&active_id).cloned()
    }

    fn refresh_ui(&self) {
        self.rebuild_sidebar_rows();
        self.refresh_chrome();
    }

    fn rebuild_sidebar_rows(&self) {
        let snapshot = {
            let inner = self.inner.borrow();
            let space_id = inner.active_space_id;
            let folders: Vec<_> = inner
                .pins
                .folders_for(space_id)
                .into_iter()
                .cloned()
                .collect();
            let folder_pins: HashMap<_, _> = folders
                .iter()
                .map(|folder| {
                    (
                        folder.id,
                        inner
                            .pins
                            .pins_in_folder(folder.id)
                            .into_iter()
                            .cloned()
                            .collect(),
                    )
                })
                .collect();
            let favorites: Vec<_> = inner
                .pins
                .favorites_for(space_id)
                .into_iter()
                .cloned()
                .collect();
            let root_pins: Vec<_> = inner
                .pins
                .root_pinned_rows_for(space_id)
                .into_iter()
                .cloned()
                .collect();
            let mut visible_pins = favorites.clone();
            visible_pins.extend(root_pins.iter().cloned());
            visible_pins.extend(folder_pins.values().flatten().cloned());
            let pin_tabs = visible_pins
                .iter()
                .filter_map(|pin| {
                    inner
                        .tabs
                        .find_by_pin(pin.id)
                        .cloned()
                        .map(|tab| (pin.id, tab))
                })
                .collect();
            SidebarSnapshot {
                horizontal: inner.settings.tools.horizontal_tabs && !inner.is_webapp,
                open_pins: inner
                    .tabs
                    .tabs_in_space(space_id)
                    .into_iter()
                    .filter(|tab| tab.is_built || Some(tab.id) == inner.tabs.active_id())
                    .filter_map(|tab| inner.pins.get_pin(tab.pin_id?).cloned())
                    .collect(),
                active_route: inner
                    .tabs
                    .active()
                    .and_then(|tab| InternalRoute::parse(&tab.url)),
                marked: inner.marked.clone(),
                sleeping: inner.sleeping.keys().copied().collect(),
                spaces: inner.spaces.spaces().to_vec(),
                active_space_id: space_id,
                favorites,
                folders,
                folder_pins,
                root_pins,
                regular_tabs: inner
                    .tabs
                    .regular_tabs_in_space(space_id)
                    .into_iter()
                    .cloned()
                    .collect(),
                pin_tabs,
                active_tab_id: inner.tabs.active_id(),
                splits: inner
                    .splits
                    .all()
                    .iter()
                    .filter(|split| split.space_id == space_id)
                    .cloned()
                    .collect(),
                favicons: inner.favicons.clone(),
            }
        };
        let view = self.sidebar_view.borrow().clone();
        if let Some(view) = view {
            self.tab_strip.set_visible(snapshot.horizontal);
            view.refresh_strip(&snapshot, &self.strip_items, &self.strip_menu);
            view.refresh(&snapshot);
        }
    }

    fn refresh_chrome(&self) {
        self.check_login_prompt();
        self.check_panel_owner();
        let (active_tab, active_wv, active_split) = {
            let inner = self.inner.borrow();
            let active = inner.tabs.active().cloned();
            let wv = active
                .as_ref()
                .and_then(|t| inner.webviews.get(&t.id).cloned());
            let split = active
                .as_ref()
                .and_then(|tab| inner.splits.split_for_tab(tab.id))
                .map(|split| (split.axis, split.is_full()));
            (active, wv, split)
        };
        let has_active = active_tab.is_some();
        self.split_new_btn
            .set_sensitive(has_active && !active_split.is_some_and(|(_, full)| full));
        self.split_axis_btn.set_sensitive(active_split.is_some());
        self.split_unsplit_btn.set_sensitive(active_split.is_some());
        if active_split.is_some() {
            self.split_btn.add_css_class("pane-nav-active");
        } else {
            self.split_btn.remove_css_class("pane-nav-active");
        }
        if let Some((axis, _)) = active_split {
            set_left_button_text(
                &self.split_axis_btn,
                match axis {
                    SplitAxis::Horizontal => "Flip to Vertical",
                    SplitAxis::Vertical => "Flip to Horizontal",
                },
            );
        } else {
            set_left_button_text(&self.split_axis_btn, "Change Split Direction");
        }

        if let Some(tab) = active_tab.as_ref() {
            let (incognito, is_webapp, in_reader) = {
                let inner = self.inner.borrow();
                (
                    inner.is_incognito,
                    inner.is_webapp,
                    inner.reader_tabs.contains(&tab.id),
                )
            };
            let title = if tab.url.is_empty() {
                "Pane".to_string()
            } else {
                format!(
                    "{}{} — Pane",
                    if incognito { "Incognito · " } else { "" },
                    tab.display_title()
                )
            };
            self.window.set_title(Some(&title));
            if is_webapp {
                self.webapp_title_label.set_text(tab.display_title());
            }

            self.sync_address(tab);
            let is_web_url = tab.url.starts_with("http://") || tab.url.starts_with("https://");
            if is_web_url {
                self.address_entry.set_icon_from_icon_name(
                    EntryIconPosition::Secondary,
                    Some("pane-book-open-symbolic"),
                );
                self.address_entry
                    .set_icon_activatable(EntryIconPosition::Secondary, true);
                self.address_entry.set_icon_tooltip_text(
                    EntryIconPosition::Secondary,
                    Some(if in_reader {
                        "Exit Reader Mode (Ctrl+Alt+R)"
                    } else {
                        "Reader Mode (Ctrl+Alt+R)"
                    }),
                );
            } else {
                self.address_entry
                    .set_icon_from_icon_name(EntryIconPosition::Secondary, None);
            }
            if in_reader && is_web_url {
                self.address_entry.add_css_class("pane-reader-active");
            } else {
                self.address_entry.remove_css_class("pane-reader-active");
            }
            if let Some(route) = InternalRoute::parse(&tab.url) {
                self.address_entry
                    .set_icon_from_icon_name(EntryIconPosition::Primary, Some(route.icon_name()));
                self.address_entry
                    .set_icon_tooltip_text(EntryIconPosition::Primary, Some(route.title()));
                self.address_entry.remove_css_class("is-secure");
            } else if tab.url.starts_with("https://") {
                self.address_entry.set_icon_from_icon_name(
                    EntryIconPosition::Primary,
                    Some("pane-lock-symbolic"),
                );
                self.address_entry.set_icon_tooltip_text(
                    EntryIconPosition::Primary,
                    Some("Secure connection (HTTPS)"),
                );
                self.address_entry.add_css_class("is-secure");
            } else if !tab.url.is_empty() {
                self.address_entry.set_icon_from_icon_name(
                    EntryIconPosition::Primary,
                    Some("pane-globe-symbolic"),
                );
                self.address_entry
                    .set_icon_tooltip_text(EntryIconPosition::Primary, Some("Standard connection"));
                self.address_entry.remove_css_class("is-secure");
            } else {
                self.address_entry.set_icon_from_icon_name(
                    EntryIconPosition::Primary,
                    Some("pane-search-symbolic"),
                );
                self.address_entry.set_icon_tooltip_text(
                    EntryIconPosition::Primary,
                    Some("Search or enter website"),
                );
                self.address_entry.remove_css_class("is-secure");
            }
            let zoom = web_host(&tab.url)
                .map(|host| self.inner.borrow().settings.zoom_for_host(&host))
                .unwrap_or(1.0);
            self.zoom_label.set_text(&format!("{:.0}%", zoom * 100.0));
        }

        if let Some(wv) = active_wv.as_ref() {
            self.back_btn.set_sensitive(wv.can_go_back());
            self.forward_btn.set_sensitive(wv.can_go_forward());
            self.reload_btn.set_sensitive(true);
            set_button_icon(
                &self.reload_btn,
                if wv.is_loading() {
                    "pane-stop-symbolic"
                } else {
                    "pane-reload-symbolic"
                },
                16,
            );
            label_icon_control(
                &self.reload_btn,
                if wv.is_loading() {
                    "Stop loading"
                } else {
                    "Reload (Ctrl+R)"
                },
            );
            self.update_progress(wv.estimated_load_progress());
        } else {
            self.back_btn.set_sensitive(false);
            self.forward_btn.set_sensitive(false);
            self.reload_btn.set_sensitive(false);
            set_button_icon(&self.reload_btn, "pane-reload-symbolic", 16);
            label_icon_control(&self.reload_btn, "Reload (Ctrl+R)");
            self.progress_bar.set_visible(false);
        }

        let host = active_tab.as_ref().and_then(|tab| web_host(&tab.url));
        let global_on = self.shield.is_enabled();
        set_qs_tile_state(
            &self.settings_shield_btn,
            if global_on {
                "Shield: On"
            } else {
                "Shield: Off"
            },
            global_on,
        );
        match host {
            Some(ref h) => {
                self.site_shield_btn.set_sensitive(global_on);
                let active = self.shield.is_active_for(Some(h));
                set_button_icon(
                    &self.site_shield_btn,
                    if active {
                        "pane-shield-on-symbolic"
                    } else {
                        "pane-shield-off-symbolic"
                    },
                    16,
                );
                if active {
                    self.site_shield_btn.remove_css_class("pane-shield-paused");
                } else {
                    self.site_shield_btn.add_css_class("pane-shield-paused");
                }
                let action = if active {
                    "Pause Shield"
                } else {
                    "Resume Shield"
                };
                label_icon_control(&self.site_shield_btn, &format!("{action} on {h}"));
            }
            None => {
                self.site_shield_btn.set_sensitive(false);
                set_button_icon(&self.site_shield_btn, "pane-shield-on-symbolic", 16);
                self.site_shield_btn.remove_css_class("pane-shield-paused");
                label_icon_control(&self.site_shield_btn, "Shield applies to web pages");
            }
        }
        let dusk_global_on = self.dusk.is_effectively_enabled();
        let (http_bypassed, is_bookmarked, dusk_excluded, has_closed, is_web_tab, in_reader) = {
            let inner = self.inner.borrow();
            let active_url = active_tab
                .as_ref()
                .map(|tab| tab.url.as_str())
                .unwrap_or_default();
            let is_web_tab =
                active_url.starts_with("http://") || active_url.starts_with("https://");
            let is_bookmarked =
                !active_url.is_empty() && inner.bookmarks.find_by_url(active_url).is_some();
            let dusk_excluded = dusk_global_on
                && !active_url.is_empty()
                && !is_dusk_active_for_host(true, &inner.settings.dusk.excluded_hosts, active_url);
            let http_bypassed = host
                .as_deref()
                .is_some_and(|h| inner.https_bypass.is_allowed(h));
            let in_reader = active_tab
                .as_ref()
                .is_some_and(|tab| inner.reader_tabs.contains(&tab.id));
            (
                http_bypassed,
                is_bookmarked,
                dusk_excluded,
                !inner.recently_closed.is_empty(),
                is_web_tab,
                in_reader,
            )
        };
        set_qs_tile_state(
            &self.quick_reader_btn,
            if in_reader { "Exit Reader" } else { "Reader" },
            in_reader,
        );
        self.quick_reader_btn.set_sensitive(is_web_tab);
        set_qs_tile_state(
            &self.quick_dusk_btn,
            if dusk_global_on {
                "Dusk: On"
            } else {
                "Dusk: Off"
            },
            dusk_global_on,
        );
        {
            let active_mode = self.inner.borrow().settings.theme.mode;
            let has_custom = self
                .inner
                .borrow()
                .settings
                .theme
                .active_custom_theme_id
                .is_some();
            for (mode, button) in &self.quick_theme_buttons {
                let selected = !has_custom && *mode == active_mode;
                button.update_state(&[gtk4::accessible::State::Selected(Some(selected))]);
                if selected {
                    button.add_css_class("selected");
                } else {
                    button.remove_css_class("selected");
                }
            }
        }
        self.quick_reopen_btn.set_sensitive(has_closed);
        self.quick_curtain_btn.set_sensitive(is_web_tab);
        self.quick_webapp_btn.set_sensitive(is_web_tab);
        let curtain_count = active_tab
            .as_ref()
            .filter(|tab| InternalRoute::parse(&tab.url).is_none() && !tab.url.is_empty())
            .map_or(0, |tab| self.curtain.rule_count_for_url(&tab.url));
        let media_count = active_tab
            .as_ref()
            .and_then(|tab| {
                self.inner
                    .borrow()
                    .captured_media
                    .get(&tab.id)
                    .map(Vec::len)
            })
            .unwrap_or(0);
        self.sync_media_popover();
        let (vault_matches, vault_unlocked) = {
            let inner = self.inner.borrow();
            let vault = inner.vault.borrow();
            let matches = active_tab
                .as_ref()
                .map_or(0, |tab| vault.matching_origins(&tab.url).len());
            (matches, vault.is_unlocked())
        };
        self.site_info.update(SiteInfoState {
            host: host.as_deref(),
            is_https: active_tab
                .as_ref()
                .is_some_and(|tab| tab.url.starts_with("https://")),
            shield_active: host
                .as_deref()
                .is_some_and(|host| self.shield.is_active_for(Some(host))),
            http_bypassed,
            is_bookmarked,
            dusk_global_on,
            dusk_excluded,
            curtain_count,
            media_count,
            vault_matches,
            vault_unlocked,
        });
    }

    fn update_progress(&self, progress: f64) {
        if progress > 0.0 && progress < 1.0 {
            self.progress_bar.set_fraction(progress);
            self.progress_bar.set_visible(true);
        } else {
            self.progress_bar.set_visible(false);
        }
    }

    fn schedule_persist_session(&self) {
        if let Some(source_id) = self.sidebar_save_timer.borrow_mut().take() {
            source_id.remove();
        }
        let weak = self.self_weak.clone();
        let source_id = glib::timeout_add_local_once(Duration::from_millis(300), move || {
            if let Some(ctrl) = weak.upgrade() {
                *ctrl.sidebar_save_timer.borrow_mut() = None;
                ctrl.persist_session();
            }
        });
        *self.sidebar_save_timer.borrow_mut() = Some(source_id);
    }

    fn persist_session(&self) {
        {
            let inner = self.inner.borrow();
            if inner.is_incognito || inner.is_webapp {
                return;
            }
        }
        let data = {
            let inner = self.inner.borrow();
            let paused_hosts = self.shield.paused_hosts();
            let recently_closed: Vec<_> = inner.recently_closed.entries.iter().cloned().collect();
            SessionData::from_runtime_snapshot(SessionSnapshot {
                tabs: inner.tabs.tabs(),
                active_tab_id: inner.tabs.active_id(),
                active_space_id: inner.active_space_id,
                active_tab_by_space: inner.tabs.active_by_space(),
                splits: inner.splits.all(),
                shield_enabled: self.shield.is_enabled(),
                shield_paused_hosts: &paused_hosts,
                sidebar_visible: inner.sidebar_visible,
                sidebar_width: inner.sidebar_width,
                recently_closed: &recently_closed,
            })
        };
        if let Err(err) = save_session(&session_path(), &data) {
            eprintln!("pane: failed to save session: {err}");
        }
    }

    fn toggle_reader_mode(&self) {
        let Some((tab_id, url)) = self
            .inner
            .borrow()
            .tabs
            .active()
            .map(|tab| (tab.id, tab.url.clone()))
        else {
            return;
        };
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return;
        }
        let Some(webview) = self.active_webview() else {
            return;
        };
        let weak = self.self_weak.clone();
        webview.evaluate_javascript(
            READER_MODE_TOGGLE_JS,
            None,
            None,
            None::<&gtk4::gio::Cancellable>,
            move |result| {
                let Some(ctrl) = weak.upgrade() else {
                    return;
                };
                if let Ok(value) = result {
                    let active = value.to_boolean();
                    {
                        let mut inner = ctrl.inner.borrow_mut();
                        if active {
                            inner.reader_tabs.insert(tab_id);
                        } else {
                            inner.reader_tabs.remove(&tab_id);
                        }
                    }
                    ctrl.refresh_chrome();
                }
            },
        );
    }

    fn toggle_dusk_global(&self) {
        let mut settings = self.inner.borrow().settings.clone();
        settings.dusk.enabled = !settings.dusk.enabled;
        self.apply_settings(settings);
    }

    fn toggle_dusk_for_active_site(&self) {
        let active_url = self
            .inner
            .borrow()
            .tabs
            .active()
            .map(|tab| tab.url.clone())
            .unwrap_or_default();
        let Some(host) = normalized_host(&active_url) else {
            return;
        };
        let mut settings = self.inner.borrow().settings.clone();
        let currently_excluded = settings
            .dusk
            .excluded_hosts
            .iter()
            .any(|h| normalized_host(h).as_deref() == Some(host.as_str()));
        if currently_excluded {
            settings
                .dusk
                .excluded_hosts
                .retain(|h| normalized_host(h).as_deref() != Some(host.as_str()));
            self.site_info
                .set_status_message(&format!("Dusk Dark Mode enabled for {host}."));
        } else {
            settings.dusk.excluded_hosts.push(host.clone());
            self.site_info
                .set_status_message(&format!("Dusk Dark Mode paused for {host}."));
        }
        self.apply_settings(settings);
    }

    fn set_bookmarks(&self, store: BookmarkStore) {
        if let Err(err) = store.save(&BookmarkStore::bookmarks_path()) {
            eprintln!("pane: failed to save bookmarks: {err}");
        }
        self.inner.borrow_mut().bookmarks = store;
        self.refresh_chrome();
    }

    fn toggle_active_bookmark(&self) {
        let Some((title, url)) = self
            .inner
            .borrow()
            .tabs
            .active()
            .map(|t| (t.display_title().to_string(), t.url.clone()))
        else {
            return;
        };
        if url.trim().is_empty() {
            return;
        }
        let outcome = {
            let mut inner = self.inner.borrow_mut();
            let res = inner.bookmarks.toggle_bookmark(&title, &url);
            if res.is_ok() {
                if let Err(err) = inner.bookmarks.save(&BookmarkStore::bookmarks_path()) {
                    eprintln!("pane: failed to save bookmarks: {err}");
                }
            }
            res
        };
        self.refresh_chrome();
        match outcome {
            Ok(true) => self.site_info.set_status_message("Saved to Bookmarks."),
            Ok(false) => self.site_info.set_status_message("Removed from Bookmarks."),
            Err(err) => self.site_info.set_status_message(err),
        }
    }

    fn reopen_last_closed_tab(&self) {
        let record = {
            let mut inner = self.inner.borrow_mut();
            let space_id = inner.active_space_id;
            inner.recently_closed.pop_for_space_or_any(space_id)
        };
        let Some(record) = record else {
            return;
        };
        let tab_id = {
            let mut inner = self.inner.borrow_mut();
            let target_space = if inner.spaces.get(record.space_id).is_some() {
                record.space_id
            } else {
                inner.active_space_id
            };
            inner.active_space_id = target_space;
            let tab = TabEntry::new_with_url_in_space(
                target_space,
                record.url,
                Some(record.title),
                false,
                None,
            );
            inner.tabs.add(tab, true)
        };
        self.activate_tab(tab_id, true);
    }

    fn toggle_translation_bar(&self) {
        let (default_target, is_offline) = {
            let inner = self.inner.borrow();
            (
                inner.settings.translation.default_target_lang.clone(),
                inner.settings.translation.provider == TranslationProvider::LocalOffline,
            )
        };
        self.translation_bar.toggle(&default_target, is_offline);
    }

    fn translate_active_page(&self, source_lang: String, target_lang: String) {
        let Some(webview) = self.active_webview() else {
            self.translation_bar
                .set_status("Open a webpage before translating.", true);
            return;
        };
        let settings = self.inner.borrow().settings.translation.clone();
        self.translation_bar
            .set_offline_mode(settings.provider == TranslationProvider::LocalOffline);
        self.translation_bar.set_busy(
            true,
            if settings.provider == TranslationProvider::LocalOffline {
                "Offline · Translating locally…"
            } else {
                "Collecting page text…"
            },
        );
        let bar = self.translation_bar.clone();
        let wv_for_apply = webview.clone();
        webview.evaluate_javascript(
            COLLECT_TEXT_SEGMENTS_JS,
            None,
            None,
            None::<&gtk4::gio::Cancellable>,
            move |result| {
                let raw_json = match result {
                    Ok(value) => value.to_str().to_string(),
                    Err(err) => {
                        bar.set_status(&format!("Could not read page text: {err}"), true);
                        return;
                    }
                };
                let segments: Vec<String> = match serde_json::from_str(&raw_json) {
                    Ok(parsed) => parsed,
                    Err(err) => {
                        bar.set_status(&format!("Could not parse page segments: {err}"), true);
                        return;
                    }
                };
                if segments.is_empty() {
                    bar.set_status("No translatable text found on this page.", false);
                    return;
                }
                let segment_count = segments.len();
                bar.set_busy(true, &format!("Translating {segment_count} segments…"));

                type TranslationOutcome = Arc<Mutex<Option<Result<Vec<String>, String>>>>;
                let outcome: TranslationOutcome = Arc::new(Mutex::new(None));
                let outcome_worker = outcome.clone();
                let target_clone = target_lang.clone();
                std::thread::spawn(move || {
                    let res = translate_segments(&settings, &segments, &source_lang, &target_clone);
                    if let Ok(mut guard) = outcome_worker.lock() {
                        *guard = Some(res);
                    }
                });

                let bar_done = bar.clone();
                let target_done = target_lang.clone();
                let mut ticks = 0u16;
                glib::timeout_add_local(Duration::from_millis(50), move || {
                    ticks = ticks.saturating_add(1);
                    if let Some(res) = outcome.lock().ok().and_then(|mut g| g.take()) {
                        match res {
                            Ok(translated) => {
                                let count = translated.len();
                                let apply_js = build_apply_translation_js(&translated);
                                wv_for_apply.evaluate_javascript(
                                    &apply_js,
                                    None,
                                    None,
                                    None::<&gtk4::gio::Cancellable>,
                                    |_| {},
                                );
                                bar_done.set_translated(&target_done, count);
                            }
                            Err(err) => bar_done.set_status(&err, true),
                        }
                        return glib::ControlFlow::Break;
                    }
                    if ticks >= 600 {
                        bar_done.set_status("Translation timed out.", true);
                        return glib::ControlFlow::Break;
                    }
                    glib::ControlFlow::Continue
                });
            },
        );
    }

    fn restore_active_translation(&self) {
        let Some(webview) = self.active_webview() else {
            return;
        };
        webview.evaluate_javascript(
            RESTORE_ORIGINAL_TEXTS_JS,
            None,
            None,
            None::<&gtk4::gio::Cancellable>,
            |_| {},
        );
    }

    fn prompt_create_webapp(&self) {
        let Some((title, url)) = self
            .inner
            .borrow()
            .tabs
            .active()
            .map(|tab| (tab.display_title().to_string(), tab.url.clone()))
        else {
            return;
        };
        if let Err(err) = validate_webapp_url(&url) {
            self.site_info.set_status_message(err);
            return;
        }
        let body = GtkBox::new(Orientation::Vertical, 10);
        let name_entry = Entry::new();
        name_entry.set_text(&title);
        let url_entry = Entry::new();
        url_entry.set_text(&url);
        body.append(&Label::new(Some("App Name")));
        body.append(&name_entry);
        body.append(&Label::new(Some("Start URL")));
        body.append(&url_entry);

        let site_info = self.site_info.clone();
        present_action_modal(
            Some(self.window.upcast_ref::<gtk4::Window>()),
            "Install Web App Shortcut",
            Some("Creates a frameless desktop shortcut in your Linux application menu (--app)."),
            &body,
            "Create Shortcut",
            false,
            move || match install_desktop_shortcut(&name_entry.text(), &url_entry.text()) {
                Ok(path) => {
                    site_info.set_status_message(&format!(
                        "Installed desktop shortcut: {}",
                        path.file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("pane-webapp.desktop")
                    ));
                }
                Err(err) => site_info.set_status_message(&err),
            },
        );
    }

    fn toggle_tab_mute(&self, tab_id: Uuid) {
        let next_muted = {
            let mut inner = self.inner.borrow_mut();
            let Some(tab) = inner.tabs.get_mut(tab_id) else {
                return;
            };
            tab.is_muted = !tab.is_muted;
            tab.is_muted
        };
        if let Some(wv) = self.inner.borrow().webviews.get(&tab_id).cloned() {
            wv.set_is_muted(next_muted);
        }
        self.refresh_ui();
    }

    fn queue_multipart_download(&self, url: &str, filename: Option<&str>) {
        let engine = self.inner.borrow().download_engine.clone();
        if let Err(err) = engine.enqueue(url, filename) {
            eprintln!("pane: multi-part enqueue rejected: {err}");
        }
    }

    fn set_download_settings(&self, dl: DownloadSettings) {
        let (engine, snapshot) = {
            let mut inner = self.inner.borrow_mut();
            inner.settings.downloads = dl.clone();
            inner.download_engine.update_settings(dl);
            (inner.download_engine.clone(), inner.settings.clone())
        };
        drop(engine);
        if let Err(err) = save_settings(&settings_path(), &snapshot) {
            eprintln!("pane: failed to save download settings: {err}");
        }
    }

    fn set_userscripts(&self, store: UserscriptStore) {
        let _ = store.save(&UserscriptStore::store_path());
        let (privacy, managers, scripts) = {
            let mut inner = self.inner.borrow_mut();
            inner.userscripts = store;
            (
                inner.settings.privacy.clone(),
                inner
                    .user_content_managers
                    .values()
                    .cloned()
                    .collect::<Vec<_>>(),
                inner.userscripts.scripts.clone(),
            )
        };
        for manager in managers {
            apply_user_content_scripts(&manager, &privacy, &scripts, self.vault_allowed());
        }
    }

    fn handle_media_captured(&self, tab_id: Uuid, payload: SniffedMediaPayload) {
        let Some(kind) = classify_media_url(&payload.url, Some(&payload.mime)) else {
            return;
        };
        let is_active = {
            let mut inner = self.inner.borrow_mut();
            let entry = inner.captured_media.entry(tab_id).or_default();
            if entry.iter().any(|item| item.url == payload.url) {
                return;
            }
            entry.push(CapturedMediaItem {
                url: payload.url,
                mime_type: payload.mime,
                label: if payload.label.trim().is_empty() {
                    "Media stream".to_string()
                } else {
                    payload.label
                },
                kind,
            });
            inner.tabs.active_id() == Some(tab_id)
        };
        if is_active {
            self.sync_media_popover();
            self.refresh_chrome();
        }
    }

    fn sync_media_popover(&self) {
        let items = {
            let inner = self.inner.borrow();
            inner
                .tabs
                .active_id()
                .and_then(|id| inner.captured_media.get(&id).cloned())
                .unwrap_or_default()
        };
        self.media_popover.set_items(items);
    }

    fn handle_curtain_message(&self, tab_id: Uuid, raw: String) {
        let Ok(msg) = serde_json::from_str::<CurtainBridgeMessage>(&raw) else {
            return;
        };
        let url = {
            let inner = self.inner.borrow();
            inner
                .tabs
                .get(tab_id)
                .map(|tab| tab.url.clone())
                .unwrap_or_default()
        };
        if url.is_empty() || InternalRoute::parse(&url).is_some() {
            return;
        }
        match msg {
            CurtainBridgeMessage::Hide { selector } => {
                if self.curtain.add_rule(&url, &selector) {
                    self.refresh_chrome();
                }
            }
            CurtainBridgeMessage::Undo => {
                if self.curtain.undo_last(&url) {
                    self.refresh_chrome();
                }
            }
            CurtainBridgeMessage::Clear => {
                if self.curtain.clear_host(&url) {
                    self.refresh_chrome();
                }
            }
            CurtainBridgeMessage::Done => {
                self.refresh_chrome();
            }
        }
    }

    fn start_curtain_picker(&self) {
        let Some((url, webview)) = ({
            let inner = self.inner.borrow();
            inner.tabs.active().and_then(|tab| {
                inner
                    .webviews
                    .get(&tab.id)
                    .cloned()
                    .map(|wv| (tab.url.clone(), wv))
            })
        }) else {
            return;
        };
        if url.is_empty() || InternalRoute::parse(&url).is_some() {
            return;
        }
        let initial_count = self.curtain.rule_count_for_url(&url);
        let script = build_curtain_picker_js(initial_count);
        webview.evaluate_javascript(&script, None, None, None::<&gtk4::gio::Cancellable>, |_| {});
    }

    fn reset_curtain_for_active_site(&self) {
        let active_url = self
            .inner
            .borrow()
            .tabs
            .active()
            .map(|tab| tab.url.clone())
            .unwrap_or_default();
        if let Some(host) = normalized_host(&active_url) {
            if self.curtain.clear_host(&host) {
                self.site_info
                    .set_status_message(&format!("Restored all hidden items for {host}."));
            }
        }
        self.refresh_chrome();
    }

    fn handle_gm_message(&self, tab_id: Uuid, raw: String) {
        let Ok(msg) = serde_json::from_str::<GmBridgeMessage>(&raw) else {
            return;
        };
        match msg {
            GmBridgeMessage::OpenTab { url } => {
                if let Ok(parsed) = url::Url::parse(url.trim()) {
                    if matches!(parsed.scheme(), "http" | "https") {
                        self.open_url_in_new_tab(parsed.to_string());
                    }
                }
            }
            GmBridgeMessage::Xhr {
                id,
                method,
                url,
                headers,
                data,
            } => {
                let Ok(parsed) = url::Url::parse(url.trim()) else {
                    return;
                };
                if !matches!(parsed.scheme(), "http" | "https") {
                    return;
                }
                let Some(webview) = self.inner.borrow().webviews.get(&tab_id).cloned() else {
                    return;
                };
                let target_url = parsed.to_string();
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let mut req = ureq::request(&method, &target_url);
                    for (k, v) in headers {
                        req = req.set(&k, &v);
                    }
                    let result = if let Some(body) = data {
                        req.send_string(&body)
                    } else {
                        req.call()
                    };
                    let outcome = match result {
                        Ok(resp) => {
                            let status = resp.status();
                            let status_text = resp.status_text().to_string();
                            let text = resp.into_string().unwrap_or_default();
                            Ok((status, status_text, text))
                        }
                        Err(ureq::Error::Status(code, resp)) => {
                            let status_text = resp.status_text().to_string();
                            let text = resp.into_string().unwrap_or_default();
                            Ok((code, status_text, text))
                        }
                        Err(err) => Err(err.to_string()),
                    };
                    let _ = tx.send(outcome);
                });
                let id_json = serde_json::to_string(&id).unwrap_or_else(|_| "\"\"".to_string());
                glib::timeout_add_local(Duration::from_millis(40), move || match rx.try_recv() {
                    Ok(Ok((status, status_text, response_text))) => {
                        let payload_json = serde_json::json!({
                            "status": status,
                            "statusText": status_text,
                            "responseText": response_text,
                        })
                        .to_string();
                        let script = format!(
                            "(function(){{ const cb = window.__paneGmCallbacks && window.__paneGmCallbacks[{id_json}]; if (cb && cb.onload) cb.onload({payload_json}); if (window.__paneGmCallbacks) delete window.__paneGmCallbacks[{id_json}]; }})();"
                        );
                        webview.evaluate_javascript(
                            &script,
                            None,
                            None,
                            None::<&gtk4::gio::Cancellable>,
                            |_| {},
                        );
                        glib::ControlFlow::Break
                    }
                    Ok(Err(err)) => {
                        let payload_json = serde_json::json!({ "error": err }).to_string();
                        let script = format!(
                            "(function(){{ const cb = window.__paneGmCallbacks && window.__paneGmCallbacks[{id_json}]; if (cb && cb.onerror) cb.onerror({payload_json}); if (window.__paneGmCallbacks) delete window.__paneGmCallbacks[{id_json}]; }})();"
                        );
                        webview.evaluate_javascript(
                            &script,
                            None,
                            None,
                            None::<&gtk4::gio::Cancellable>,
                            |_| {},
                        );
                        glib::ControlFlow::Break
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
                });
            }
        }
    }

    fn unlock_vault_keyring(&self) -> Result<(), String> {
        let vault_rc = self.inner.borrow().vault.clone();
        let res = vault_rc.borrow_mut().unlock_with_os_keyring();
        if res.is_ok() {
            self.refresh_chrome();
        }
        res
    }

    fn lock_vault(&self) {
        self.dismiss_login();
        let vault_rc = self.inner.borrow().vault.clone();
        vault_rc.borrow_mut().lock();
        self.refresh_chrome();
    }

    fn toggle_mcp_bridge(&self, enabled: bool) -> Result<String, String> {
        let mut inner = self.inner.borrow_mut();
        if enabled {
            if inner.is_incognito || inner.is_webapp {
                return Err(
                    "Coding Agent MCP is unavailable in Incognito or WebApp windows.".to_string(),
                );
            }
            if inner.mcp_handle.is_none() {
                inner.mcp_handle = Some(McpBridgeHandle::start(default_socket_path())?);
            }
            Ok("Listening on local 0600 socket".to_string())
        } else {
            inner.mcp_handle = None;
            inner.mcp_consented_clients.clear();
            inner.mcp_consent_busy = false;
            while let Some(pending) = inner.mcp_pending_queue.pop_front() {
                let _ = pending.responder.send(McpResponse {
                    id: pending.request.id,
                    ok: false,
                    result: serde_json::Value::Null,
                    error: Some("Coding Agent MCP disabled by user.".to_string()),
                });
            }
            drop(inner);
            self.agent_pill.set_visible(false);
            Ok("Disabled (opt-in)".to_string())
        }
    }

    fn disconnect_mcp_agent(&self) {
        let mut inner = self.inner.borrow_mut();
        inner.mcp_consented_clients.clear();
        while let Some(pending) = inner.mcp_pending_queue.pop_front() {
            let _ = pending.responder.send(McpResponse {
                id: pending.request.id,
                ok: false,
                result: serde_json::Value::Null,
                error: Some("Coding Agent disconnected by user.".to_string()),
            });
        }
        drop(inner);
        self.agent_pill.set_visible(false);
    }

    fn poll_mcp_bridge(&self) {
        {
            let mut inner = self.inner.borrow_mut();
            let mut incoming = Vec::new();
            if let Some(handle) = inner.mcp_handle.as_ref() {
                while let Some(call) = handle.try_recv() {
                    incoming.push(call);
                }
            }
            for call in incoming {
                inner.mcp_pending_queue.push_back(call);
            }
        }
        self.process_next_mcp_call();
    }

    fn process_next_mcp_call(&self) {
        loop {
            let call = {
                let mut inner = self.inner.borrow_mut();
                if inner.mcp_consent_busy {
                    return;
                }
                inner.mcp_pending_queue.pop_front()
            };
            let Some(call) = call else {
                return;
            };
            let client = call.request.client_name.clone();
            let decision = self
                .inner
                .borrow()
                .mcp_consented_clients
                .get(&client)
                .copied();
            match decision {
                Some(true) => {
                    self.execute_mcp_call(call);
                }
                Some(false) => {
                    let _ = call.responder.send(McpResponse {
                        id: call.request.id,
                        ok: false,
                        result: serde_json::Value::Null,
                        error: Some(format!(
                            "Access denied for coding agent '{client}' in this session."
                        )),
                    });
                }
                None => {
                    self.inner.borrow_mut().mcp_consent_busy = true;
                    let body = GtkBox::new(Orientation::Vertical, 6);
                    let detail = Label::new(Some(&format!(
                        "Client \"{client}\" requested tool \"{}\" via the local Pane MCP socket.\n\nGranting session access allows reading open non-incognito tab URLs, visible page text, and running eval_js until you click Disconnect.",
                        call.request.tool
                    )));
                    detail.set_wrap(true);
                    detail.set_max_width_chars(54);
                    detail.set_halign(Align::Start);
                    body.append(&detail);

                    let decided = Rc::new(Cell::new(false));
                    let call_slot = Rc::new(RefCell::new(Some(call)));
                    let ctrl = self.clone();
                    let client_for_allow = client.clone();
                    let decided_allow = Rc::clone(&decided);
                    let call_for_allow = Rc::clone(&call_slot);

                    let modal = present_action_modal(
                        Some(self.window.upcast_ref::<gtk4::Window>()),
                        "Allow Coding Agent Access?",
                        Some("Opt-in local MCP session approval."),
                        &body,
                        "Allow for Session",
                        false,
                        move || {
                            decided_allow.set(true);
                            {
                                let mut inner = ctrl.inner.borrow_mut();
                                inner.mcp_consented_clients.insert(client_for_allow, true);
                                inner.mcp_consent_busy = false;
                            }
                            ctrl.agent_pill.set_visible(true);
                            if let Some(pending) = call_for_allow.borrow_mut().take() {
                                ctrl.execute_mcp_call(pending);
                            }
                            ctrl.process_next_mcp_call();
                        },
                    );
                    let ctrl_deny = self.clone();
                    modal.connect_destroy(move |_| {
                        if !decided.get() {
                            {
                                let mut inner = ctrl_deny.inner.borrow_mut();
                                inner.mcp_consented_clients.insert(client.clone(), false);
                                inner.mcp_consent_busy = false;
                            }
                            if let Some(pending) = call_slot.borrow_mut().take() {
                                let _ = pending.responder.send(McpResponse {
                                    id: pending.request.id,
                                    ok: false,
                                    result: serde_json::Value::Null,
                                    error: Some(
                                        "User declined Coding Agent MCP session request."
                                            .to_string(),
                                    ),
                                });
                            }
                            ctrl_deny.process_next_mcp_call();
                        }
                    });
                    return;
                }
            }
        }
    }

    fn execute_mcp_call(&self, call: PendingMcpCall) {
        let req = call.request;
        let reply = |ok: bool, result: serde_json::Value, error: Option<String>| {
            let _ = call.responder.send(McpResponse {
                id: req.id.clone(),
                ok,
                result,
                error,
            });
        };

        match req.tool.as_str() {
            "list_tabs" => {
                let inner = self.inner.borrow();
                if inner.is_incognito {
                    reply(
                        false,
                        serde_json::Value::Null,
                        Some("Incognito windows do not expose tabs to MCP agents.".to_string()),
                    );
                    return;
                }
                let active_id = inner.tabs.active_id();
                let list: Vec<serde_json::Value> = inner
                    .tabs
                    .tabs()
                    .iter()
                    .map(|t| {
                        serde_json::json!({
                            "id": t.id.to_string(),
                            "space_id": t.space_id.to_string(),
                            "title": t.title,
                            "url": t.url,
                            "is_active": Some(t.id) == active_id,
                        })
                    })
                    .collect();
                reply(true, serde_json::Value::Array(list), None);
            }
            "get_active_tab" => {
                let inner = self.inner.borrow();
                if inner.is_incognito {
                    reply(
                        false,
                        serde_json::Value::Null,
                        Some("Incognito tabs are hidden from MCP agents.".to_string()),
                    );
                    return;
                }
                if let Some(tab) = inner.tabs.active() {
                    reply(
                        true,
                        serde_json::json!({
                            "id": tab.id.to_string(),
                            "space_id": tab.space_id.to_string(),
                            "title": tab.title,
                            "url": tab.url,
                        }),
                        None,
                    );
                } else {
                    reply(
                        false,
                        serde_json::Value::Null,
                        Some("No active tab.".to_string()),
                    );
                }
            }
            "open_url" => {
                let raw_url = req
                    .args
                    .get("url")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("")
                    .trim();
                let allowed = InternalRoute::parse(raw_url).is_some()
                    || url::Url::parse(raw_url)
                        .ok()
                        .is_some_and(|u| matches!(u.scheme(), "http" | "https"));
                if !allowed {
                    reply(
                        false,
                        serde_json::Value::Null,
                        Some("URL must use http://, https://, or pane://.".to_string()),
                    );
                    return;
                }
                let opened = raw_url.to_string();
                self.open_url_in_new_tab(opened.clone());
                reply(true, serde_json::json!({ "opened": opened }), None);
            }
            "read_page_text" | "eval_js" => {
                let target_id = req
                    .args
                    .get("tab_id")
                    .and_then(serde_json::Value::as_str)
                    .and_then(|s| Uuid::parse_str(s).ok());
                let (webview, url, is_incognito) = {
                    let inner = self.inner.borrow();
                    if inner.is_incognito {
                        (None, String::new(), true)
                    } else {
                        let tab = match target_id {
                            Some(id) => inner.tabs.get(id),
                            None => inner.tabs.active(),
                        };
                        match tab {
                            Some(t) => (inner.webviews.get(&t.id).cloned(), t.url.clone(), false),
                            None => (None, String::new(), false),
                        }
                    }
                };
                if is_incognito {
                    reply(
                        false,
                        serde_json::Value::Null,
                        Some("Incognito tabs are hidden from MCP agents.".to_string()),
                    );
                    return;
                }
                if InternalRoute::parse(&url).is_some() {
                    reply(
                        false,
                        serde_json::Value::Null,
                        Some("Internal pane:// pages do not allow page script access.".to_string()),
                    );
                    return;
                }
                let Some(wv) = webview else {
                    reply(
                        false,
                        serde_json::Value::Null,
                        Some("Target tab has no loaded web page.".to_string()),
                    );
                    return;
                };
                let script = if req.tool == "read_page_text" {
                    "(function(){ return JSON.stringify({ title: document.title || '', url: location.href, text: (document.body && document.body.innerText) ? document.body.innerText : '' }); })()".to_string()
                } else {
                    let user_js = req
                        .args
                        .get("script")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("");
                    if user_js.trim().is_empty() {
                        reply(
                            false,
                            serde_json::Value::Null,
                            Some("Missing 'script' argument.".to_string()),
                        );
                        return;
                    }
                    let escaped =
                        serde_json::to_string(user_js).unwrap_or_else(|_| "\"\"".to_string());
                    format!(
                        "(function(){{ try {{ const r = eval({escaped}); return JSON.stringify(r === undefined ? null : r); }} catch(e) {{ return JSON.stringify({{ __paneEvalError: String(e) }}); }} }})()"
                    )
                };
                let responder = call.responder;
                let req_id = req.id;
                wv.evaluate_javascript(
                    &script,
                    None,
                    None,
                    None::<&gtk4::gio::Cancellable>,
                    move |res| match res {
                        Ok(val) => {
                            let s = val.to_str().to_string();
                            let parsed: serde_json::Value =
                                serde_json::from_str(&s).unwrap_or(serde_json::Value::String(s));
                            if let Some(err_msg) = parsed
                                .get("__paneEvalError")
                                .and_then(serde_json::Value::as_str)
                            {
                                let _ = responder.send(McpResponse {
                                    id: req_id,
                                    ok: false,
                                    result: serde_json::Value::Null,
                                    error: Some(err_msg.to_string()),
                                });
                            } else {
                                let _ = responder.send(McpResponse {
                                    id: req_id,
                                    ok: true,
                                    result: parsed,
                                    error: None,
                                });
                            }
                        }
                        Err(err) => {
                            let _ = responder.send(McpResponse {
                                id: req_id,
                                ok: false,
                                result: serde_json::Value::Null,
                                error: Some(format!("WebView JS error: {err}")),
                            });
                        }
                    },
                );
            }
            other => {
                reply(
                    false,
                    serde_json::Value::Null,
                    Some(format!("Unknown MCP tool '{other}'.")),
                );
            }
        }
    }

    fn maybe_trigger_periodic_sync(&self) {
        let should_run = {
            let inner = self.inner.borrow();
            if inner.is_incognito
                || inner.is_webapp
                || inner.sync_in_flight
                || !inner.settings.sync.enabled
                || inner
                    .settings
                    .sync
                    .folder_path
                    .as_deref()
                    .is_none_or(|p| p.trim().is_empty())
            {
                false
            } else {
                let now = current_unix_time();
                let last = inner.settings.sync.last_sync_unix.unwrap_or(0);
                now.saturating_sub(last) >= inner.settings.sync.interval_secs.max(15)
            }
        };
        if !should_run {
            return;
        }
        let (sync_cfg, mut spaces, mut pins, mut bookmarks, mut settings, mut curtain) = {
            let mut inner = self.inner.borrow_mut();
            inner.sync_in_flight = true;
            inner.settings.sync.ensure_device_id();
            (
                inner.settings.sync.clone(),
                inner.spaces.clone(),
                inner.pins.clone(),
                inner.bookmarks.clone(),
                inner.settings.clone(),
                self.curtain.store_snapshot(),
            )
        };
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let shadow_path = default_sync_state_path();
            let res = run_folder_sync(
                &sync_cfg,
                &shadow_path,
                &mut spaces,
                &mut pins,
                &mut bookmarks,
                &mut curtain,
                &mut settings,
            );
            let _ = tx.send((res, spaces, pins, bookmarks, curtain, settings));
        });
        let weak = self.self_weak.clone();
        glib::timeout_add_local(Duration::from_millis(40), move || match rx.try_recv() {
            Ok((res, spaces, pins, bookmarks, curtain, settings)) => {
                if let Some(ctrl) = weak.upgrade() {
                    ctrl.apply_sync_outcome(res, spaces, pins, bookmarks, curtain, settings);
                }
                glib::ControlFlow::Break
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                if let Some(ctrl) = weak.upgrade() {
                    ctrl.inner.borrow_mut().sync_in_flight = false;
                }
                glib::ControlFlow::Break
            }
        });
    }

    fn sync_now_blocking(&self) -> Result<String, String> {
        if self.inner.borrow().is_incognito || self.inner.borrow().is_webapp {
            return Err("Use a regular window to sync.".into());
        }
        if self.inner.borrow().sync_in_flight {
            return Err("Already syncing.".into());
        }
        let (sync_cfg, mut spaces, mut pins, mut bookmarks, mut settings, mut curtain) = {
            let mut inner = self.inner.borrow_mut();
            inner.settings.sync.ensure_device_id();
            (
                inner.settings.sync.clone(),
                inner.spaces.clone(),
                inner.pins.clone(),
                inner.bookmarks.clone(),
                inner.settings.clone(),
                self.curtain.store_snapshot(),
            )
        };
        let shadow_path = default_sync_state_path();
        let res = run_folder_sync(
            &sync_cfg,
            &shadow_path,
            &mut spaces,
            &mut pins,
            &mut bookmarks,
            &mut curtain,
            &mut settings,
        );
        self.apply_sync_outcome(res.clone(), spaces, pins, bookmarks, curtain, settings);
        res.map(|report| {
            if report.warnings.is_empty() {
                format!(
                    "Synced {} scopes ({} items)",
                    report.merged_scopes, report.merged_items
                )
            } else {
                format!("Synced with warnings: {}", report.warnings.join("; "))
            }
        })
    }

    fn apply_sync_outcome(
        &self,
        outcome: Result<crate::core::sync::SyncReport, String>,
        spaces: SpaceStore,
        pins: PinStore,
        bookmarks: BookmarkStore,
        curtain: CurtainStore,
        mut settings: Settings,
    ) {
        let now = current_unix_time();
        {
            let mut inner = self.inner.borrow_mut();
            inner.sync_in_flight = false;
            if outcome.is_ok() {
                settings.sync.last_sync_unix = Some(now);
                inner.spaces = spaces.clone();
                inner.pins = pins.clone();
                inner.bookmarks = bookmarks.clone();
                inner.settings = settings.clone();
            } else {
                inner.settings.sync.last_sync_unix = Some(now);
            }
        }
        if outcome.is_ok() {
            save_spaces(&spaces);
            save_pins(&pins);
            let _ = bookmarks.save(&BookmarkStore::bookmarks_path());
            let _ = curtain.save(&CurtainStore::store_path());
            let _ = save_settings(&settings_path(), &settings);
            self.curtain.update_store(curtain);
            self.invalidate_new_tab_views();
            self.apply_settings(settings);
            self.rebuild_sidebar_rows();
        }
    }

    fn toggle_ai_panel(&self) {
        self.close_panel();
        let ai_cfg = self.inner.borrow().settings.ai.clone();
        let status = if !ai_cfg.enabled {
            "Disabled · Enable in Sync & AI Settings".to_string()
        } else if ai_cfg.model.trim().is_empty() {
            format!("{} · auto model", ai_cfg.backend.display_name())
        } else {
            format!("{} · {}", ai_cfg.backend.display_name(), ai_cfg.model)
        };
        self.ai_panel.set_status(&status);
        self.ai_panel.toggle();
    }

    fn run_ai_prompt(&self, prompt: &str, is_summary: bool) {
        let ai_cfg = self.inner.borrow().settings.ai.clone();
        if !ai_cfg.enabled {
            self.ai_panel.open();
            self.ai_panel.begin_turn(prompt);
            self.ai_panel.finish_turn(Err(
                "Local AI is disabled. Enable it under Settings → Sync & AI.".to_string(),
            ));
            return;
        }
        if let Err(err) = validate_local_ai_endpoint(&ai_cfg.endpoint) {
            self.ai_panel.open();
            self.ai_panel.begin_turn(prompt);
            self.ai_panel.finish_turn(Err(err.to_string()));
            return;
        }

        let prior_history = self.ai_panel.history_snapshot();
        self.ai_panel.open();
        self.ai_panel.begin_turn(prompt);
        let mut messages = prior_history;
        // `begin_turn` already recorded the latest user message at the tail; if history snapshot
        // already ends with it or not, ensure `history_snapshot()` taken after `begin_turn` matches cleanly.
        messages.push(crate::core::local_ai::ChatMessage {
            role: "user".to_string(),
            content: prompt.to_string(),
        });

        let active_web = {
            let inner = self.inner.borrow();
            inner
                .tabs
                .active()
                .filter(|t| t.url.starts_with("http://") || t.url.starts_with("https://"))
                .and_then(|t| {
                    inner
                        .webviews
                        .get(&t.id)
                        .cloned()
                        .map(|wv| (wv, t.title.clone(), t.url.clone()))
                })
        };

        enum StreamEvent {
            Chunk(String),
            Done(Result<String, String>),
        }

        let launch_worker = {
            let panel = self.ai_panel.clone();
            let ai_cfg = ai_cfg.clone();
            move |page_title: String, page_url: String, page_text: String| {
                panel.set_status(&if is_summary {
                    "Summarizing on loopback…".to_string()
                } else {
                    "Streaming local reply…".to_string()
                });
                let (tx, rx) = std::sync::mpsc::channel::<StreamEvent>();
                std::thread::spawn(move || {
                    let res = stream_chat_completion(
                        &ai_cfg,
                        &page_title,
                        &page_url,
                        &page_text,
                        &messages,
                        &mut |chunk| {
                            let _ = tx.send(StreamEvent::Chunk(chunk.to_string()));
                        },
                    );
                    let _ = tx.send(StreamEvent::Done(res));
                });
                glib::timeout_add_local(Duration::from_millis(35), move || loop {
                    match rx.try_recv() {
                        Ok(StreamEvent::Chunk(chunk)) => panel.append_chunk(&chunk),
                        Ok(StreamEvent::Done(result)) => {
                            panel.finish_turn(result);
                            return glib::ControlFlow::Break;
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => {
                            return glib::ControlFlow::Continue;
                        }
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            panel.finish_turn(Err(
                                "Local AI background thread stopped unexpectedly.".to_string(),
                            ));
                            return glib::ControlFlow::Break;
                        }
                    }
                });
            }
        };

        if let Some((wv, fallback_title_str, fallback_url_str)) = active_web {
            wv.evaluate_javascript(
                COLLECT_AI_CONTEXT_JS,
                None,
                None,
                None::<&gtk4::gio::Cancellable>,
                move |res| {
                    #[derive(serde::Deserialize)]
                    struct PageCtx {
                        title: String,
                        url: String,
                        text: String,
                    }
                    let (t, u, body) = match res {
                        Ok(val) => {
                            let s = val.to_str();
                            if let Ok(ctx) = serde_json::from_str::<PageCtx>(s.as_str()) {
                                (ctx.title, ctx.url, ctx.text)
                            } else {
                                (fallback_title_str, fallback_url_str, String::new())
                            }
                        }
                        Err(_) => (fallback_title_str, fallback_url_str, String::new()),
                    };
                    launch_worker(t, u, body);
                },
            );
        } else {
            launch_worker(String::new(), String::new(), String::new());
        }
    }
}

#[derive(serde::Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum CurtainBridgeMessage {
    Hide { selector: String },
    Undo,
    Clear,
    Done,
}

#[derive(serde::Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum GmBridgeMessage {
    OpenTab {
        url: String,
    },
    Xhr {
        id: String,
        method: String,
        url: String,
        #[serde(default)]
        headers: HashMap<String, String>,
        #[serde(default)]
        data: Option<String>,
    },
}

fn build_https_interstitial(url: &str, on_continue: Rc<dyn Fn()>, on_back: Rc<dyn Fn()>) -> GtkBox {
    let page = GtkBox::new(Orientation::Vertical, 16);
    page.add_css_class("pane-https-interstitial");
    page.set_hexpand(true);
    page.set_vexpand(true);
    page.set_halign(Align::Center);
    page.set_valign(Align::Center);
    page.set_margin_top(32);
    page.set_margin_bottom(32);
    page.set_margin_start(32);
    page.set_margin_end(32);

    let icon = icon_image("pane-lock-symbolic", 32);
    icon.set_halign(Align::Center);
    let title = Label::new(Some("HTTPS-Only Protection"));
    title.add_css_class("pane-settings-title");
    title.set_halign(Align::Center);
    let detail = Label::new(Some(&format!(
        "Pane stopped an unencrypted connection to {}. Continue only if you trust this network.",
        normalized_host(url).unwrap_or_else(|| "this address".to_string())
    )));
    detail.add_css_class("pane-settings-caption");
    detail.set_halign(Align::Center);
    detail.set_justify(gtk4::Justification::Center);
    detail.set_wrap(true);
    detail.set_max_width_chars(64);

    let actions = GtkBox::new(Orientation::Horizontal, 8);
    actions.set_halign(Align::Center);
    let go_back = Button::with_label("Go Back");
    go_back.add_css_class("flat");
    go_back.add_css_class("pane-outlined-action");
    go_back.connect_clicked(move |_| on_back());
    let continue_http = Button::with_label("Continue to HTTP anyway");
    continue_http.add_css_class("flat");
    continue_http.add_css_class("pane-settings-danger");
    continue_http.connect_clicked(move |_| on_continue());
    actions.append(&go_back);
    actions.append(&continue_http);

    page.append(&icon);
    page.append(&title);
    page.append(&detail);
    page.append(&actions);
    page
}

fn quick_settings_heading(text: &str) -> Label {
    let label = Label::new(Some(text));
    label.set_halign(Align::Start);
    label.add_css_class("pane-qs-heading");
    label
}

fn qs_tile_button(icon_name: &str, text: &str) -> Button {
    let row = GtkBox::new(Orientation::Horizontal, 8);
    row.append(&icon_image(icon_name, 16));
    let label = Label::new(Some(text));
    label.set_halign(Align::Start);
    label.set_hexpand(true);
    label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    row.append(&label);
    let button = Button::new();
    button.add_css_class("flat");
    button.add_css_class("pane-qs-tile");
    button.set_child(Some(&row));
    button
}

fn qs_mini_button(icon_name: &str, text: &str) -> Button {
    let col = GtkBox::new(Orientation::Vertical, 4);
    col.set_halign(Align::Center);
    col.append(&icon_image(icon_name, 16));
    let label = Label::new(Some(text));
    label.add_css_class("pane-qs-mini-label");
    col.append(&label);
    let button = Button::new();
    button.add_css_class("flat");
    button.add_css_class("pane-qs-mini");
    button.set_child(Some(&col));
    button
}

fn set_qs_tile_state(button: &Button, text: &str, active: bool) {
    button.update_property(&[gtk4::accessible::Property::Label(text)]);
    button.update_state(&[gtk4::accessible::State::Pressed(if active {
        gtk4::AccessibleTristate::True
    } else {
        gtk4::AccessibleTristate::False
    })]);
    if let Some(row) = button.child().and_then(|c| c.downcast::<GtkBox>().ok()) {
        if let Some(label) = row.last_child().and_then(|c| c.downcast::<Label>().ok()) {
            label.set_text(text);
        }
    }
    if active {
        button.add_css_class("active");
    } else {
        button.remove_css_class("active");
    }
}

fn left_aligned_flat_button(text: &str, css_class: &str) -> Button {
    let label = Label::new(Some(text));
    label.set_halign(Align::Start);
    label.set_hexpand(true);
    let button = Button::new();
    button.set_child(Some(&label));
    button.add_css_class("flat");
    button.add_css_class(css_class);
    button
}

fn set_left_button_text(button: &Button, text: &str) {
    if let Some(label) = button
        .child()
        .and_then(|child| child.downcast::<Label>().ok())
    {
        label.set_text(text);
    }
}

fn save_spaces(spaces: &SpaceStore) {
    if let Err(error) = spaces.save(&SpaceStore::spaces_path()) {
        eprintln!("pane: failed to save Spaces: {error}");
    }
}

fn save_pins(pins: &PinStore) {
    if let Err(error) = pins.save(&PinStore::pins_path()) {
        eprintln!("pane: failed to save Pins: {error}");
    }
}

fn web_host(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    matches!(parsed.scheme(), "http" | "https")
        .then(|| normalized_host(url))
        .flatten()
}

fn current_unix_time() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}
