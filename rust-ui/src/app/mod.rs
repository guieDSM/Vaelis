//! Single-window application. Views describe intent. Only the store dispatches
//! requests and only the core can confirm network state.
mod activity;
mod archive;
mod backups;
mod catalog;
mod credentials;
mod dialogs;
mod editors;
mod exceptions;
mod groups;
mod home;
mod navigation;
mod preview;
mod route_import;
mod routing;
mod rule_editor;
mod rule_sets;
mod selector;
mod settings;
mod speedtest;
mod test_input;
#[cfg(test)]
mod tests;
mod tray_popup;
#[cfg(test)]
mod tests_tray {
    use super::*;

    #[test]
    fn profile_click_revalidates_then_uses_connection_state_machine() {
        let ctx = Context::default();
        let options = Options::parse(["--mock", "--no-save", "--no-tray"].map(Into::into)).unwrap();
        let mut app = App::new(
            &ctx,
            options,
            Rc::new(Cell::new(false)),
            platform::RootWake::fallback(&ctx),
        );
        let until = |app: &mut App, ready: fn(&Store) -> bool| {
            let end = Instant::now() + Duration::from_secs(6);
            while !ready(&app.store) {
                assert!(Instant::now() < end);
                app.pump(&ctx);
                std::thread::yield_now();
            }
        };
        until(&mut app, |s| {
            s.catalog_version > 0 && s.ready_settings && !s.loading()
        });
        let group = app.store.profile(7).unwrap().group;
        let index = app.store.groups.iter().position(|g| g.id == group).unwrap();
        app.store.groups[index].archived = true;
        for id in [Id::MAX, 7] {
            app.action(&ctx, Action::Profile(id));
            assert_eq!(app.store.link.phase, Phase::Idle);
            assert!(app.store.issue.is_none());
        }
        app.store.groups[index].archived = false;
        app.action(&ctx, Action::Profile(7));
        until(&mut app, |s| s.link.phase == Phase::Online);
        assert_eq!(app.store.link.current(), Some(7));
        let other = app
            .store
            .profiles
            .iter()
            .find(|p| p.id != 7 && !app.store.is_archived(p))
            .unwrap()
            .id;
        app.action(&ctx, Action::Profile(other));
        assert!(
            matches!(&app.dialog, Some(Dialog::Confirm(Confirm::Restart(plan))) if plan.profile_id == other)
        );
        assert_eq!(app.store.link.current(), Some(7));
    }
}
#[cfg(test)]
mod tests_window {
    use super::*;
    use egui::SystemTheme::{Dark, Light, SystemDefault};

    #[test]
    fn capture_timeout_ends_only_the_capture_and_logs_an_operation_error() {
        let ctx = Context::default();
        let options = Options::parse(["--mock", "--no-save", "--no-tray"].map(Into::into)).unwrap();
        let mut app = App::new(
            &ctx,
            options,
            Rc::new(Cell::new(false)),
            platform::RootWake::fallback(&ctx),
        );
        assert!(app.geometry.is_none());
        for lang in [Lang::Ru, Lang::En] {
            app.prefs.lang = lang;
            app.capturing = Some("example.org".into());
            for message in [WireLog::Probe, WireLog::Capture] {
                app.event(Event::Log {
                    at: 1,
                    level: WireLevel::Error,
                    message,
                    code: Some(dto::Error::Timeout),
                });
                assert_eq!(app.capturing.is_none(), matches!(message, WireLog::Capture));
                let entry = app.log.latest_error().unwrap();
                assert!(entry.message.contains(lang.error(Issue::OperationTimeout)));
                assert!(!entry.message.contains(lang.error(Issue::Timeout)));
            }
        }
    }

    #[test]
    fn builtin_window_themes_follow_the_resolved_palette() {
        let cases = [
            ("warm-paper", Light),
            ("apple-light", Light),
            ("solarized-light", Light),
            ("alabaster-mono", Light),
            ("high-contrast-light", Light),
            ("obsidian-mono", Dark),
            ("apple-dark", Dark),
            ("midnight-oled", Dark),
            ("nord-frost", Dark),
            ("catppuccin-mocha", Dark),
            ("emerald-night", Dark),
            ("rose-pine", Dark),
            ("graphite", Dark),
            ("high-contrast-dark", Dark),
        ];
        assert_eq!(cases.len(), themes::BUILTIN_THEMES.len());
        for (preset, expected) in cases {
            assert!(themes::builtin_theme(preset).is_some());
            let prefs = Preferences {
                theme_preset: preset.into(),
                ..Preferences::default()
            };
            let (_, _, forced_dark) = themes::resolve_theme_pair(&prefs, &[]);
            assert_eq!(
                platform::viewport_system_theme(forced_dark, false),
                expected,
                "{preset}"
            );
        }
    }

    #[test]
    fn system_window_theme_defers_to_the_os() {
        assert_eq!(platform::viewport_system_theme(None, false), SystemDefault);
        for forced_dark in [None, Some(false), Some(true)] {
            assert_eq!(
                platform::viewport_system_theme(forced_dark, true),
                SystemDefault
            );
        }
    }

    #[test]
    fn window_theme_commands_are_sent_only_on_change() {
        let ctx = Context::default();
        let mut applied = None;
        for (theme, expected) in [
            (Light, Some(Light)),
            (Light, None),
            (Dark, Some(Dark)),
            (Light, Some(Light)),
        ] {
            let output = ctx.run(Default::default(), |ctx| {
                platform::sync_viewport_theme(ctx, &mut applied, theme);
            });
            let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
            let sent = commands.iter().filter_map(|command| match command {
                Window::SetTheme(theme) => Some(*theme),
                _ => None,
            });
            assert!(sent.eq(expected));
        }
    }

    #[test]
    fn window_title_contains_only_brand_and_optional_demo_label() {
        for lang in [Lang::En, Lang::Ru] {
            assert_eq!(window_title(false, lang), WINDOW_BRAND);
            assert_eq!(
                window_title(true, lang),
                format!("{WINDOW_BRAND} · {}", lang.demo())
            );
        }
    }
}
mod app_picker;
mod traffic;
mod transfer;
mod window_geometry;

use crate::{
    app_icon::{self, AppIcon, BUILTIN_ICONS},
    core_client::{Backend, Client, Command as Op, Event, Log as WireLog, Reply, WireLevel, dto},
    design::{
        components as c,
        themes::{self, CornerStyle, CustomThemeFile, Density, ThemeRuntime, ThemeWatcher},
        tokens::{self, Appearance, Palette, body, layout, medium, size},
    },
    files::{self, Clipboard, Destination, FileJob, FileResult, Files},
    i18n::{self, Lang},
    journal::Journal,
    model::{Entry, Id, Level, Start},
    platform::{self, Action, MenuState, Shell, TrayEvent},
    preferences::{Options, Preferences},
    search::{Filter, ProfileIndex},
    state::{Effect, Phase, Purpose, Store},
    validation::{self, Checked, Issue},
};
use dialogs::{Confirm, Decision, Dialog, dialog_buttons, dialog_header};
use eframe::egui::{
    self, Align, Align2, Color32, Context, FontId, Frame, Layout, Margin, Rect, RichText, Sense,
    Stroke, Ui, Vec2, ViewportCommand as Window, pos2, vec2,
};
use navigation::Page;
use std::{
    cell::Cell,
    collections::BTreeSet,
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};

const WINDOW_BRAND: &str = "Vaelis";

fn window_title(demo: bool, lang: Lang) -> String {
    if demo {
        format!("{WINDOW_BRAND} · {}", lang.demo())
    } else {
        WINDOW_BRAND.into()
    }
}

fn active_logo_variant(ctx: &Context, prefs: &Preferences) -> platform::LogoVariant {
    let runtime = ThemeRuntime::get(ctx);
    let dark = runtime
        .forced_dark
        .unwrap_or_else(|| ctx.style().visuals.dark_mode);
    let base = if dark {
        themes::BaseMode::Dark
    } else {
        themes::BaseMode::Light
    };
    let high_contrast =
        themes::builtin_theme(&prefs.theme_preset).is_some_and(|theme| theme.high_contrast);
    platform::logo_variant(&prefs.theme_preset, base, high_contrast)
}

fn logo_image(rgba: &image::RgbaImage) -> egui::ColorImage {
    let size = platform::LOGO_SIZE as usize;
    egui::ColorImage::from_rgba_unmultiplied([size, size], rgba.as_raw())
}

pub fn run() -> eframe::Result {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{}", crate::preferences::USAGE);
        return Ok(());
    }
    let mut options =
        Options::parse(args.clone()).map_err(|msg| eframe::Error::AppCreation(msg.into()))?;
    options.resolve_bundled_core();
    let prefs = Preferences::load(options.file().as_deref()).unwrap_or_default();
    if platform::should_auto_elevate(
        cfg!(windows),
        prefs.prefer_admin,
        options.elevated_attempt,
        options.backend.demo(),
        options.no_tray,
        options.no_save,
        options.preview.is_some(),
        platform::is_elevated(),
    ) && !options.owner_lock_held()
    {
        if platform::relaunch_elevated(&args) {
            return Ok(());
        }
        options.elevated_attempt = true;
    } else if cfg!(windows)
        && prefs.prefer_admin
        && !options.backend.demo()
        && !options.no_tray
        && !options.no_save
        && options.preview.is_none()
    {
        options.elevated_attempt = true;
    }
    let initial_png = app_icon::resolve_png(prefs.app_icon, None, options.config_dir().as_deref());
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(window_title(
            options.backend.demo(),
            options.lang.unwrap_or_default(),
        ))
        .with_inner_size(prefs.window.restore_size())
        .with_min_inner_size(layout::MIN)
        .with_maximized(prefs.window.maximized)
        .with_clamp_size_to_monitor_size(true)
        .with_app_id("Vaelis-UI")
        .with_drag_and_drop(true);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(&initial_png) {
        viewport = viewport.with_icon(icon);
    }
    let native = eframe::NativeOptions {
        viewport,
        persist_window: false,
        dithering: false,
        ..Default::default()
    };
    let hidden = Rc::new(Cell::new(false));
    let visibility = hidden.clone();
    #[cfg(windows)]
    return platform::event_loop::run(native, hidden, move |cc, wake| {
        Box::new(App::new(&cc.egui_ctx, options, visibility, wake))
    });
    #[cfg(not(windows))]
    {
        let create: eframe::AppCreator<'_> = Box::new(move |cc| {
            let wake = platform::RootWake::fallback(&cc.egui_ctx);
            Ok(Box::new(App::new(&cc.egui_ctx, options, visibility, wake)))
        });
        eframe::run_native("Vaelis", native, create)
    }
}

#[derive(Clone, PartialEq, Eq)]
struct StyleKey {
    lang: Lang,
    theme: Appearance,
    preset: String,
    accent: Option<String>,
    density: Density,
    font_scale: u16,
    corner_style: CornerStyle,
    reduce_motion: bool,
    custom_rev: usize,
}

impl StyleKey {
    fn from_prefs(prefs: &Preferences, custom_rev: usize) -> Self {
        Self {
            lang: prefs.lang,
            theme: prefs.theme,
            preset: prefs.theme_preset.clone(),
            accent: prefs.accent_override.clone(),
            density: prefs.density,
            font_scale: prefs.font_scale,
            corner_style: prefs.corner_style,
            reduce_motion: prefs.reduce_motion,
            custom_rev,
        }
    }
}

#[derive(Default)]
pub(super) struct UpdateState {
    pub check_req: Option<(u64, bool)>,
    pub check_job: Option<(u64, bool)>,
    pub download_req: Option<u64>,
    pub download_job: Option<u64>,
    pub info: Option<dto::UpdateInfo>,
    pub ready: Option<dto::UpdatePackage>,
    pub error: Option<Issue>,
    pub next_auto: Option<Instant>,
}

impl UpdateState {
    pub(super) fn checking(&self) -> bool {
        self.check_req.is_some() || self.check_job.is_some()
    }
    pub(super) fn downloading(&self) -> bool {
        self.download_req.is_some() || self.download_job.is_some()
    }
}

fn startup_profile(prefs: &Preferences, options: &Options) -> Option<Id> {
    (prefs.auto_connect_on_start
        && prefs.remember_selection
        && !options.backend.demo()
        && !options.no_save
        && !options.no_tray
        && options.preview.is_none())
    .then_some(prefs.selected)
    .flatten()
}

fn take_startup(pending: &mut Option<Id>, store: &Store) -> Option<Id> {
    if store.catalog_version == 0
        || !store.ready_settings
        || store.loading()
        || store.link.phase == Phase::Loading
    {
        return None;
    }
    let id = pending.take()?;
    let link = &store.link;
    (link.phase == Phase::Idle
        && !link.running()
        && !link.runtime.recovery_pending
        && link.selected == Some(id)
        && platform::tray_profile(store, id).is_some())
    .then_some(id)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Restart {
    Core,
    App,
}

struct App {
    restart: Option<Restart>,
    can_relaunch: bool,
    picker: app_picker::Picker,
    startup: Option<Id>,
    modes_applied: bool,
    backend: Backend,
    client: Option<Client>,
    store: Store,
    prefs: Preferences,
    prefs_path: Option<PathBuf>,
    #[cfg(test)]
    prefs_writes: usize,
    geometry: Option<window_geometry::Tracker>,
    custom_themes: Vec<CustomThemeFile>,
    custom_rev: usize,
    theme_watcher: ThemeWatcher,
    applied: StyleKey,
    viewport_theme: Option<egui::SystemTheme>,
    shell: Shell,
    root_wake: platform::RootWake,
    tray_popup: tray_popup::TrayPopup,
    files: Files,
    file_origin: u64,
    clipboard: Clipboard,
    logo: egui::TextureHandle,
    custom_icon: Option<Vec<u8>>,
    icon_thumbs: [egui::TextureHandle; 5],
    custom_icon_thumb: Option<egui::TextureHandle>,
    applied_icon: AppIcon,
    logo_variant: platform::LogoVariant,
    page: Page,
    dialog: Option<Dialog>,
    dialog_id: u64,
    dialog_issue: Option<Issue>,
    waiting: Option<u64>,
    notice: Option<(String, Instant)>,
    elevated_attempt: bool,
    auto_elevate_checked: bool,
    hidden: Rc<Cell<bool>>,
    exiting: bool,
    quit_requested: bool,
    next_tick: Instant,
    log: Journal,
    activity: activity::Activity,
    settings: settings::SettingsView,
    speed_ui: speedtest::Comparison,
    catalog: catalog::Catalog,
    capturing: Option<String>,
    route_view: Option<(Id, Box<dto::Route>)>,
    routing: routing::Routing,
    pause_question: Option<(Op, Purpose)>,
    update: UpdateState,
    preview: Option<preview::Preview>,
}

fn icon_texture(ctx: &Context, name: &str, png: &[u8]) -> egui::TextureHandle {
    ctx.load_texture(
        name,
        app_icon::color_image(png, 96),
        egui::TextureOptions::LINEAR,
    )
}

impl App {
    fn new(
        ctx: &Context,
        options: Options,
        hidden: Rc<Cell<bool>>,
        root_wake: platform::RootWake,
    ) -> Self {
        let mut prefs_path = options.file();
        let mut store = Store::default();
        let mut prefs = Preferences::load(prefs_path.as_deref()).unwrap_or_else(|issue| {
            // Keep the unreadable file intact.
            prefs_path = None;
            store.issue = Some(issue);
            Preferences::default()
        });
        if let Some(lang) = options.lang {
            prefs.lang = lang;
        }
        let startup = startup_profile(&prefs, &options);
        if let Some(theme) = options.theme {
            prefs.theme_preset = theme;
        }
        if options.preview.is_some() {
            prefs.reduce_motion = true;
        }
        let config_dir = prefs_path.as_deref().and_then(Path::parent);
        let themes_dir = config_dir.map(|dir| dir.join("themes"));
        let custom_themes = themes::load_custom_themes(themes_dir.as_deref());
        themes::sync_appearance_base(&mut prefs, &custom_themes);
        tokens::install_fonts(ctx);
        let (light, dark, forced_dark) = themes::resolve_theme_pair(&prefs, &custom_themes);
        let runtime = ThemeRuntime::from_parts(
            light,
            dark,
            forced_dark,
            prefs.density,
            prefs.corner_style,
            prefs.font_scale,
        );
        tokens::install_runtime(ctx, prefs.theme, runtime, prefs.reduce_motion);
        let mut theme_watcher = ThemeWatcher::default();
        theme_watcher.seed(prefs_path.as_deref(), themes_dir.as_deref());
        let applied_icon = prefs.app_icon;
        let custom_icon = app_icon::load_custom_icon(config_dir);
        let initial_png = app_icon::resolve_png(applied_icon, custom_icon.as_deref(), None);
        let icon_thumbs = BUILTIN_ICONS.map(|choice| {
            icon_texture(
                ctx,
                choice.id(),
                choice.builtin_png().unwrap_or(app_icon::DEFAULT_PNG),
            )
        });
        let custom_icon_thumb = custom_icon
            .as_deref()
            .map(|png| icon_texture(ctx, AppIcon::Custom.id(), png));
        let logo_variant = active_logo_variant(ctx, &prefs);
        let rgba = platform::logo_rgba(logo_variant, &initial_png);
        platform::set_window_icon(ctx, &rgba);
        let logo = ctx.load_texture("Vaelis", logo_image(&rgba), egui::TextureOptions::LINEAR);
        let mut shell = Shell::new(&root_wake, options.no_tray, &rgba);
        if let Err(e) = shell.keys(prefs.hotkeys) {
            prefs.hotkeys = false;
            store.issue = Some(e);
        }
        let settings = settings::SettingsView::default();
        let update = UpdateState {
            next_auto: (!options.backend.demo() && options.preview.is_none())
                .then(|| Instant::now() + Duration::from_secs(8)),
            ..Default::default()
        };
        let options_no_tray = options.no_tray;
        let options_no_save = options.no_save;
        let elevated_attempt = options.elevated_attempt
            || options_no_tray
            || options_no_save
            || options.preview.is_some();
        let mut app = Self {
            #[cfg(test)]
            prefs_writes: 0,
            restart: None,
            can_relaunch: !cfg!(test)
                && !options_no_save
                && !options.backend.demo()
                && options.preview.is_none(),
            picker: Default::default(),
            startup,
            modes_applied: false,
            backend: options.backend,
            client: None,
            store,
            applied: StyleKey::from_prefs(&prefs, 0),
            viewport_theme: None,
            log: Journal::new(prefs.log_limit),
            activity: activity::Activity::default(),
            settings,
            speed_ui: Default::default(),
            catalog: catalog::Catalog::default(),
            geometry: (!cfg!(test)
                && !options_no_save
                && options.preview.is_none()
                && prefs_path.is_some())
            .then(|| window_geometry::Tracker::new(prefs.window, Instant::now())),
            prefs,
            prefs_path,
            custom_themes,
            custom_rev: 0,
            theme_watcher,
            shell,
            root_wake,
            tray_popup: Default::default(),
            files: Files::default(),
            file_origin: 0,
            clipboard: Clipboard::default(),
            logo,
            custom_icon,
            icon_thumbs,
            custom_icon_thumb,
            applied_icon,
            logo_variant,
            page: Page::Home,
            dialog: None,
            dialog_id: 0,
            capturing: None,
            route_view: None,
            routing: routing::Routing::default(),
            pause_question: None,
            update,
            dialog_issue: None,
            waiting: None,
            notice: None,
            elevated_attempt,
            auto_elevate_checked: false,
            hidden,
            exiting: false,
            quit_requested: false,
            next_tick: Instant::now(),
            preview: options
                .preview
                .map(|path| preview::Preview::new(path, options.lang)),
        };
        app.set_title(ctx);
        app.sync_window_theme(ctx, forced_dark);
        app.open(ctx);
        app
    }

    fn set_title(&self, ctx: &Context) {
        ctx.send_viewport_cmd(Window::Title(window_title(
            self.backend.demo(),
            self.prefs.lang,
        )));
    }

    fn sync_window_theme(&mut self, ctx: &Context, forced_dark: Option<bool>) {
        // winit checks Windows high contrast in system mode, but exposes no HC query.
        let theme = platform::viewport_system_theme(forced_dark, false);
        platform::sync_viewport_theme(ctx, &mut self.viewport_theme, theme);
    }

    fn open(&mut self, _ctx: &Context) {
        self.modes_applied = false;
        self.store.link.selected = self.prefs.selected;
        self.store.link.desired.route_id = self.prefs.route;
        self.store.link.desired.tun = self.prefs.tun;
        self.store.link.desired.system_proxy = self.prefs.system_proxy;
        self.store.link.desired.system_dns = self.prefs.system_dns;
        self.store.favorites.clone_from(&self.prefs.favorites);
        let wake = self.root_wake.clone();
        match self.backend.open(move || wake.request_root()) {
            Ok(client) => {
                self.client = Some(client);
                self.store.start();
            }
            Err(e) => self.store.offline(e),
        }
    }

    fn reconnect(&mut self, ctx: &Context) {
        if self.store.link.phase == Phase::Offline {
            // Request ids and snapshot versions are scoped to a single peer.
            // Retain preferences but never resolve old ids against the new peer.
            self.client = None;
            self.dismiss();
            if self.store.catalog_version > 0 {
                self.prefs.favorites.clone_from(&self.store.favorites);
                self.prefs.selected = self.store.link.selected;
                self.prefs.route = self.store.link.desired.route_id;
            }
            self.store = Store::default();
            self.tray_popup.close();
            self.catalog = catalog::Catalog::default();
            self.routing = routing::Routing::default();
            self.route_view = None;
            self.settings = settings::SettingsView::default();
            self.capturing = None;
            self.activity = activity::Activity::default();
            self.speed_ui.reset();
            self.notice = None;
            self.go(Page::Home);
            self.open(ctx);
        }
    }

    fn mask_secrets(&mut self) {
        self.mask_network_credentials();
        match self.dialog.as_mut() {
            Some(
                Dialog::Keys(..) | Dialog::OtpCode(_) | Dialog::Export(_) | Dialog::Archive(_),
            ) => self.dismiss(),
            Some(Dialog::Group(form)) => form.reveal = false,
            Some(Dialog::Profile(form)) => form.reveal = false,
            Some(Dialog::Import(form)) => form.reveal = false,
            Some(Dialog::RouteImport(form)) => form.reveal = false,
            Some(Dialog::RuleSets(form)) => form.reveal = false,
            Some(Dialog::OtpNew(form)) => form.reveal = false,
            _ => {}
        }
    }

    fn flash(&mut self, text: impl Into<String>) {
        self.notice = Some((text.into(), Instant::now() + Duration::from_secs(3)));
    }
    fn report(&mut self, issue: Issue) {
        if issue == Issue::Cancelled {
            return;
        }
        if self.dialog.is_some() {
            self.dialog_issue = Some(issue);
        } else {
            self.store.issue = Some(issue);
        }
    }
    fn show_window(&mut self, ctx: &Context) {
        self.tray_popup.close();
        let was_hidden = self.hidden.replace(false);
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, Window::Visible(true));
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, Window::Minimized(false));
        if was_hidden
            && let Some(tracker) = &mut self.geometry
            && tracker.reopen(
                ctx.input(|i| {
                    i.raw
                        .viewports
                        .get(&egui::ViewportId::ROOT)
                        .and_then(|v| v.maximized)
                }),
                Instant::now(),
            )
        {
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, Window::Maximized(true));
        }
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, Window::Focus);
        self.root_wake.request_root();
    }
    fn unsaved(&self) -> bool {
        self.settings
            .draft
            .as_ref()
            .is_some_and(settings::Draft::changed)
            || matches!(
                self.dialog,
                Some(
                    Dialog::Answer(_)
                        | Dialog::Profile(_)
                        | Dialog::Group(_)
                        | Dialog::RouteForm(_)
                        | Dialog::Rule(_)
                        | Dialog::Import(_)
                        | Dialog::RouteImport(_)
                        | Dialog::Exception(_)
                        | Dialog::OtpNew(_)
                )
            )
    }
    fn close(&mut self, ctx: &Context) {
        self.cancel_theme_editor(ctx);
        if self.store.link.phase == Phase::Closing {
            return;
        }
        if self.unsaved() || (self.store.link.running() && !self.backend.demo()) {
            self.show_window(ctx);
            egui::Popup::close_all(ctx);
            self.quit_requested = true;
        } else {
            self.store.shutdown();
        }
    }

    fn request_start(&mut self, plan: Start) {
        self.store.issue = None;
        if let Err(e) = self.store.connect(plan) {
            self.store.issue = Some(e);
        }
    }
    fn toggle(&mut self, ctx: &Context) {
        if self.store.link.phase == Phase::Offline {
            self.reconnect(ctx);
            return;
        }
        if !self.store.link.ready() {
            return;
        }
        if self.store.link.running() {
            self.store.issue = self.store.stop().err();
        } else if let Some(profile_id) = self.store.link.current() {
            let start = Start {
                profile_id,
                ..self.store.link.desired.clone()
            };
            self.request_start(start);
        } else {
            self.show_window(ctx);
            self.import_profiles(None);
        }
    }
    fn apply_saved_modes(&mut self) {
        if self.modes_applied
            || self.store.catalog_version == 0
            || !self.store.ready_settings
            || self.store.link.running()
        {
            return;
        }
        self.modes_applied = true;
        if !self.prefs.remember_selection {
            return;
        }
        let cap = &self.store.capabilities;
        let settings = &self.store.settings;
        let desired = &mut self.store.link.desired;
        desired.tun = self.prefs.tun && cap.privileged;
        desired.system_proxy = self.prefs.system_proxy
            && cap.system_proxy
            && settings.mixed_enabled
            && settings.mixed_auth.is_none();
        desired.system_dns = self.prefs.system_dns
            && cap.system_dns
            && cap.privileged
            && validation::system_dns(&settings.dns).is_ok();
    }

    fn set_plan(&mut self, ctx: &Context, mut plan: Start) {
        if !self.store.link.ready() {
            return;
        }
        if self.store.link.running() {
            self.show_window(ctx);
            self.show(Dialog::Confirm(Confirm::Restart(plan)));
        } else {
            self.store.link.selected =
                Some(plan.profile_id).filter(|id| self.store.profile(*id).is_some());
            plan.profile_id = self.store.link.selected.unwrap_or_default();
            if self.prefs.remember_selection {
                self.prefs.tun = plan.tun;
                self.prefs.system_proxy = plan.system_proxy;
                self.prefs.system_dns = plan.system_dns;
                self.persist();
            }
            self.store.link.desired = plan;
        }
    }
    fn current_plan(&self) -> Start {
        Start {
            profile_id: self.store.link.current().unwrap_or_default(),
            ..self.store.link.desired.clone()
        }
    }
    fn action(&mut self, ctx: &Context, action: Action) {
        if self.store.link.phase == Phase::Closing {
            return;
        }
        if action == Action::Quit {
            self.close(ctx);
            return;
        }
        if self.dialog.is_some() || self.quit_requested {
            self.show_window(ctx);
            return;
        }
        match action {
            Action::Toggle => self.toggle(ctx),
            Action::Profile(id) => {
                let link = &self.store.link;
                if !link.ready()
                    || link.runtime.recovery_pending
                    || link.runtime.profile_id == Some(id)
                    || platform::tray_profile(&self.store, id).is_none()
                {
                    return;
                }
                let plan = Start {
                    profile_id: id,
                    ..self.current_plan()
                };
                if link.running() {
                    self.set_plan(ctx, plan);
                } else {
                    self.request_start(plan);
                }
            }
            Action::Proxy | Action::Tun | Action::Dns => {
                let mut start = self.current_plan();
                match action {
                    Action::Proxy => start.system_proxy = !start.system_proxy,
                    Action::Tun => start.tun = !start.tun,
                    _ => start.system_dns = !start.system_dns,
                }
                if action == Action::Dns
                    && start.system_dns
                    && validation::system_dns(&self.store.settings.dns).is_err()
                {
                    self.show_window(ctx);
                    self.go(Page::Settings);
                    self.settings.tab = settings::Section::Dns;
                    self.report(Issue::SystemDns);
                    return;
                }
                self.set_plan(ctx, start);
            }
            _ => {
                self.show_window(ctx);
                match action {
                    Action::Server => self.show(Dialog::Server(Box::default())),
                    Action::Route => self.show(Dialog::Route(Box::default())),
                    Action::Exception => self.exception(None, None),
                    Action::Settings => self.go(Page::Settings),
                    _ => {}
                }
            }
        }
    }

    pub(super) fn config_dir(&self) -> Option<PathBuf> {
        self.prefs_path
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
    }

    pub(super) fn themes_dir(&self) -> Option<PathBuf> {
        self.config_dir().map(|dir| dir.join("themes"))
    }

    fn select_app_icon(&mut self, ctx: &Context, choice: AppIcon) {
        if self.applied_icon != choice {
            self.prefs.app_icon = choice;
            self.apply_app_icon(ctx);
            self.persist();
        }
    }

    pub(super) fn apply_app_icon(&mut self, ctx: &Context) {
        let png = app_icon::resolve_png(self.prefs.app_icon, self.custom_icon.as_deref(), None);
        self.logo_variant = active_logo_variant(ctx, &self.prefs);
        let rgba = platform::logo_rgba(self.logo_variant, &png);
        self.logo
            .set(logo_image(&rgba), egui::TextureOptions::LINEAR);
        platform::set_window_icon(ctx, &rgba);
        self.shell.set_logo(&rgba);
        self.applied_icon = self.prefs.app_icon;
    }

    pub(super) fn install_custom_icon(&mut self, ctx: &Context, png: Vec<u8>) {
        if let Some(dir) = self.config_dir() {
            if let Err(issue) = app_icon::save_custom_icon(&dir, &png) {
                self.report(issue);
                return;
            }
            self.theme_watcher.record_icon_saved(&dir);
        }
        self.custom_icon_thumb = Some(icon_texture(ctx, AppIcon::Custom.id(), &png));
        self.custom_icon = Some(png);
        self.prefs.app_icon = AppIcon::Custom;
        self.apply_app_icon(ctx);
        self.persist();
        self.flash(
            self.prefs
                .lang
                .t("Иконка приложения обновлена", "App icon updated"),
        );
    }

    pub(super) fn reset_custom_icon(&mut self, ctx: &Context) {
        if let Some(dir) = self.config_dir() {
            if let Err(issue) = app_icon::delete_custom_icon(&dir) {
                self.report(issue);
                return;
            }
            self.theme_watcher.record_icon_saved(&dir);
        }
        self.custom_icon = None;
        self.custom_icon_thumb = None;
        self.prefs.app_icon = AppIcon::MobiusVortex;
        self.apply_app_icon(ctx);
        self.persist();
        self.flash(self.prefs.lang.t(
            "Восстановлена иконка по умолчанию",
            "App icon reset to default",
        ));
    }

    pub(super) fn apply_theme_now(&mut self, ctx: &Context) {
        self.settings.theme_editor.accent = None;
        self.settings.theme_editor.previous_runtime = None;
        self.custom_rev = self.custom_rev.wrapping_add(1);
        let (light, dark, forced_dark) =
            themes::resolve_theme_pair(&self.prefs, &self.custom_themes);
        let runtime = ThemeRuntime::from_parts(
            light,
            dark,
            forced_dark,
            self.prefs.density,
            self.prefs.corner_style,
            self.prefs.font_scale,
        );
        tokens::install_runtime(ctx, self.prefs.theme, runtime, self.prefs.reduce_motion);
        self.sync_window_theme(ctx, forced_dark);
        self.applied = StyleKey::from_prefs(&self.prefs, self.custom_rev);
        self.set_title(ctx);
    }

    fn sync_logo(&mut self, ctx: &Context) {
        let next = active_logo_variant(ctx, &self.prefs);
        if let Some(rgba) = platform::changed_logo(self.logo_variant, next, |v| {
            platform::logo_rgba(
                v,
                &app_icon::resolve_png(self.prefs.app_icon, self.custom_icon.as_deref(), None),
            )
        }) {
            self.logo_variant = next;
            self.logo
                .set(logo_image(&rgba), egui::TextureOptions::LINEAR);
            platform::set_window_icon(ctx, &rgba);
            self.shell.set_logo(&rgba);
        }
    }

    fn hot_reload_themes(&mut self, ctx: &Context) {
        if self.prefs_path.is_none() || self.preview.is_some() {
            return;
        }
        if ctx.input(|i| i.viewport().minimized == Some(true)) {
            return;
        }
        let themes_dir = self.themes_dir();
        let update =
            self.theme_watcher
                .poll(ctx, self.prefs_path.as_deref(), themes_dir.as_deref());
        let mut changed = false;
        if update.themes_changed {
            self.custom_themes = themes::load_custom_themes(themes_dir.as_deref());
            changed = true;
        }
        if update.prefs_changed
            && let Ok(disk) = Preferences::load(self.prefs_path.as_deref())
        {
            self.prefs.app_icon = disk.app_icon;
            self.prefs.theme = disk.theme;
            self.prefs.theme_preset = disk.theme_preset;
            self.prefs.accent_override = disk.accent_override;
            self.prefs.density = disk.density;
            self.prefs.font_scale = disk.font_scale;
            self.prefs.corner_style = disk.corner_style;
            self.prefs.compact_sidebar = disk.compact_sidebar;
            self.prefs.show_speed_graph = disk.show_speed_graph;
            self.prefs.lang = disk.lang;
            self.prefs.reduce_motion = disk.reduce_motion;
            self.prefs.auto_check_updates = disk.auto_check_updates;
            self.prefs.beta_updates = disk.beta_updates;
            self.prefs.skipped_update = disk.skipped_update;
            changed = true;
        }
        if update.icon_changed {
            self.custom_icon = app_icon::load_custom_icon(self.config_dir().as_deref());
            self.custom_icon_thumb = self
                .custom_icon
                .as_deref()
                .map(|png| icon_texture(ctx, AppIcon::Custom.id(), png));
        }
        if self.applied_icon != self.prefs.app_icon
            || (update.icon_changed && self.prefs.app_icon == AppIcon::Custom)
        {
            self.apply_app_icon(ctx);
        }
        if changed {
            themes::sync_appearance_base(&mut self.prefs, &self.custom_themes);
            self.apply_theme_now(ctx);
        }
    }

    fn sync_shell(&mut self, ctx: &Context) {
        let style = StyleKey::from_prefs(&self.prefs, self.custom_rev);
        if style != self.applied {
            self.apply_theme_now(ctx);
        }
        let link = &self.store.link;
        if !self.shell.available() {
            return;
        }
        self.shell.sync(MenuState {
            lang: self.prefs.lang,
            demo: self.backend.demo(),
            phase: link.phase,
        });
    }

    fn pump(&mut self, ctx: &Context) {
        if let Some(client) = self.client.as_mut()
            && self.store.pump(client)
        {
            ctx.request_repaint();
        }
        while let Some(effect) = self.store.effects.pop_front() {
            match effect {
                Effect::End => {
                    match self.restart.take() {
                        Some(Restart::Core) => {
                            self.flush_window();
                            self.store.link.phase = Phase::Offline;
                            self.reconnect(ctx);
                            return;
                        }
                        Some(Restart::App) => {
                            self.persist();
                            let args: Vec<_> = std::env::args_os().skip(1).collect();
                            if !self.can_relaunch || !platform::relaunch_self(&args) {
                                self.store.link.phase = Phase::Offline;
                                self.reconnect(ctx);
                                self.flash(self.prefs.lang.t(
                                    "Не удалось перезапустить Vaelis",
                                    "Could not restart Vaelis",
                                ));
                                return;
                            }
                        }
                        None => {}
                    }
                    self.exiting = true;
                    ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, Window::Close);
                    self.root_wake.request_root();
                }
                Effect::Failed(id, purpose, issue) => {
                    if self.activity.traffic.request == Some(id) {
                        self.activity.traffic.request = None;
                    }
                    if self.routing.request.is_some_and(|(token, _)| token == id) {
                        self.routing.failed = true;
                        self.routing.request = None;
                    }
                    if purpose == Purpose::Capture {
                        self.capturing = None;
                    }
                    if matches!(purpose, Purpose::Coverage(_)) {
                        self.coverage_failed(id, issue);
                    }
                    if let Purpose::CheckUpdate(manual) = purpose
                        && self.update.check_req.is_some_and(|(req, _)| req == id)
                    {
                        self.update.check_req = None;
                        if manual {
                            self.update.error = Some(issue);
                        } else {
                            self.update.next_auto = Some(Instant::now() + Duration::from_secs(300));
                        }
                    }
                    if purpose == Purpose::DownloadUpdate && self.update.download_req == Some(id) {
                        self.update.download_req = None;
                        self.update.error = Some(issue);
                    }
                    if self.waiting == Some(id) {
                        self.waiting = None;
                        self.dialog_issue = Some(issue);
                        self.store.issue = None;
                    }
                }
                Effect::Reply(id, purpose, reply) => self.reply(ctx, id, purpose, reply),
                Effect::Event(event) => self.event(event),
                Effect::Changed => self.invalidate_route(),
            }
        }
        self.send_speed_cancel();
        if self.store.link.phase == Phase::Offline {
            if !self.quit_requested {
                self.restart = None;
            }
            self.client = None;
            self.activity.traffic.request = None;
            self.waiting = None;
            self.pause_question = None;
            self.update.check_req = None;
            self.update.check_job = None;
            self.update.download_req = None;
            self.update.download_job = None;
            if self.hidden.get() {
                self.show_window(ctx);
            }
        }
        if let Some(remaining) = self.store.deadline() {
            ctx.request_repaint_after(remaining);
        }
    }
    fn reply(&mut self, ctx: &Context, id: u64, purpose: Purpose, reply: Reply) {
        let l = self.prefs.lang;
        if let Purpose::LoadRoute(route_id) = purpose
            && let Reply::Route(route) = reply
        {
            self.route_ready(id, route_id, route);
            return;
        }
        if purpose == Purpose::Migration
            && let Reply::Migration(status) = reply
        {
            self.settings.migration = status;
            return;
        }
        if purpose == Purpose::History {
            if let Err(issue) = self.activity.traffic.accept(id, reply) {
                self.report(issue);
            }
            return;
        }
        if purpose == Purpose::AssetChoices
            && let Reply::RuleSets(sets) = reply
        {
            self.settings.assets = Some(sets);
            return;
        }
        if let Purpose::Coverage(route_id) = purpose
            && let Reply::Route(route) = reply
        {
            self.coverage_ready(id, route_id, &route);
            return;
        }
        if let (Purpose::CheckUpdate(manual), Reply::Job(job)) = (purpose, &reply) {
            if self.update.check_req.is_some_and(|(req, _)| req == id) {
                self.update.check_req = None;
                self.update.check_job = Some((*job, manual));
            }
            return;
        }
        if let (Purpose::DownloadUpdate, Reply::Job(job)) = (purpose, &reply) {
            if self.update.download_req == Some(id) {
                self.update.download_req = None;
                self.update.download_job = Some(*job);
            }
            return;
        }
        if self.waiting != Some(id) {
            return;
        }
        self.waiting = None;
        match (purpose, reply) {
            (Purpose::Selection, reply) => self.selector_result(reply),
            (Purpose::Archive, reply) => self.archive_result(ctx, reply),
            (Purpose::RuleSets, reply) => self.assets_result(reply),
            (Purpose::BindRoute(id), Reply::Route(route)) => self.save_binding(id, route),
            (Purpose::Backups, Reply::Backups(list)) => self.show(Dialog::Backups(list)),
            (Purpose::Backup, Reply::Backup(copy)) => {
                if let Some(Dialog::Backups(list)) = &mut self.dialog {
                    list.insert(0, copy);
                }
                self.flash(l.t("Копия создана", "Backup created"));
            }
            (Purpose::Restore, Reply::Backup(undo)) => self.after_restore(undo),
            (Purpose::OtpList, Reply::OtpList(entries)) => self.show(Dialog::OtpList(entries)),
            (Purpose::OtpCode(_), Reply::Code(code)) => {
                self.show(Dialog::OtpCode(credentials::Code::new(code)))
            }
            (Purpose::OtpMutation, Reply::Ok | Reply::Id(_) | Reply::Ids(_)) => self.otp_list(),
            (Purpose::Keys, Reply::Keys(keys)) => self.show(Dialog::Keys(keys, false)),
            (Purpose::SaveSettings, Reply::Ok) => {
                self.settings.draft = None;
                self.dismiss();
                self.flash(l.t("Настройки сохранены", "Settings saved"));
            }
            (Purpose::PreviewRoute, Reply::Route(route)) => self.route_preview(route),
            (Purpose::PreviewSource(remote), Reply::Sources(sources)) => {
                self.source_preview(sources, remote)
            }
            (Purpose::Explain, Reply::Decision(result)) => {
                if let Some(Dialog::Inspect(form)) = &mut self.dialog {
                    form.result = Some(result);
                }
            }
            (Purpose::SaveRoute, Reply::Id(id)) => {
                self.routing.selected = Some(id);
                self.invalidate_route();
                self.dismiss();
                self.flash(l.t("Маршрут сохранён", "Route saved"));
            }
            (Purpose::AddSource, Reply::Id(route_id)) => self.remote_saved(route_id),
            (Purpose::EditProfile(id, duplicate), Reply::Profile(mut profile)) => {
                let group = self.store.profile(id).map(|p| p.group).unwrap_or_default();
                if duplicate {
                    profile.name.push_str(l.t(" (копия)", " (copy)"));
                }
                self.show(Dialog::Profile(Box::new(
                    crate::forms::ProfileForm::from_profile(
                        (!duplicate).then_some(id),
                        group,
                        profile,
                    ),
                )));
            }
            (Purpose::EditGroup(id), Reply::Group(group)) => {
                self.show(Dialog::Group(Box::new(crate::forms::GroupForm {
                    id: Some(id),
                    group,
                    ..Default::default()
                })));
            }
            (Purpose::ArchiveGroup(id), Reply::Group(mut group)) => {
                group.archived = !group.archived;
                self.submit(
                    Op::SaveGroup {
                        id: Some(id),
                        group,
                    },
                    Purpose::SaveGroup,
                );
            }
            (Purpose::Preview, Reply::Preview(rows)) => {
                if let Some(Dialog::Import(form)) = &mut self.dialog {
                    form.preview = Some(rows);
                }
            }
            (Purpose::ExportProfile | Purpose::ExportRoute(_), Reply::Export(text)) => {
                self.export_ready(ctx, text)
            }
            (Purpose::SaveSubscription, Reply::Id(group_id)) => {
                self.store.queue(Op::Refresh { group_id }, Purpose::Refresh);
                self.dismiss();
                self.flash(l.t("Подписка сохранена", "Subscription saved"));
            }
            (Purpose::Prune, Reply::Changes(changes)) => {
                self.dismiss();
                self.flash(format!(
                    "{}  {}",
                    l.t("Удалено", "Removed"),
                    changes.removed.len()
                ));
            }
            (Purpose::SaveProfile, Reply::Changes(changes)) => {
                self.dismiss();
                self.flash(format!(
                    "{}  {}",
                    l.t("Добавлено", "Added"),
                    changes.added.len()
                ));
            }
            (Purpose::SaveGroup | Purpose::SaveProfile, Reply::Id(_))
            | (Purpose::Mutate, Reply::Ok) => {
                self.dismiss();
                self.flash(l.t("Сохранено", "Saved"));
            }
            _ => self.dialog_issue = Some(Issue::Protocol),
        }
    }

    pub(super) fn check_updates(&mut self, manual: bool) {
        if self.update.checking() || self.update.downloading() || !self.store.link.ready() {
            return;
        }
        self.update.error = None;
        self.update.next_auto = Some(Instant::now() + Duration::from_secs(3600));
        let req_id = self.store.queue(
            Op::CheckUpdate {
                prerelease: self.prefs.beta_updates,
                prefer_installer: crate::updater::detect_installed_mode(),
            },
            Purpose::CheckUpdate(manual),
        );
        self.update.check_req = Some((req_id, manual));
    }

    pub(super) fn download_update(&mut self) {
        if self.update.downloading() || !self.store.link.ready() {
            return;
        }
        if let Some(pkg) = self.update.ready.clone() {
            self.show(Dialog::Confirm(Confirm::InstallUpdate(Box::new(pkg))));
            return;
        }
        self.update.error = None;
        let req_id = self.store.queue(
            Op::DownloadUpdate {
                prerelease: self.prefs.beta_updates,
                prefer_installer: crate::updater::detect_installed_mode(),
            },
            Purpose::DownloadUpdate,
        );
        self.update.download_req = Some(req_id);
    }

    pub(super) fn apply_downloaded_update(&mut self, pkg: &dto::UpdatePackage) {
        match crate::updater::launch_verified_update(
            Path::new(&pkg.path),
            &pkg.sha256,
            pkg.is_installer,
        ) {
            Ok(()) => {
                self.dismiss();
                self.store.shutdown();
            }
            Err(issue) => {
                self.update.error = Some(issue);
                self.report(issue);
            }
        }
    }

    pub(super) fn request_elevation(&mut self, ctx: &Context) {
        let l = self.prefs.lang;
        if self.backend.demo() {
            return;
        }
        let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
        self.flush_window();
        if platform::relaunch_elevated(&args) {
            self.prefs.prefer_admin = true;
            self.persist();
            self.close(ctx);
        } else {
            self.flash(l.t(
                "Права администратора не предоставлены",
                "Administrator access was not granted",
            ));
        }
    }

    fn maybe_auto_elevate(&mut self, ctx: &Context) {
        if self.auto_elevate_checked || self.elevated_attempt || self.backend.demo() {
            return;
        }
        if !self.store.ready_settings || self.store.capabilities.privileged {
            if self.store.ready_settings {
                self.auto_elevate_checked = true;
            }
            return;
        }
        self.auto_elevate_checked = true;
        if self.prefs.prefer_admin && cfg!(windows) {
            self.request_elevation(ctx);
        }
    }

    fn maybe_auto_check_updates(&mut self) {
        if self.backend.demo()
            || self.preview.is_some()
            || !self.prefs.auto_check_updates
            || !self.store.link.ready()
            || self.update.checking()
            || self.update.downloading()
        {
            return;
        }
        if let Some(when) = self.update.next_auto
            && Instant::now() >= when
        {
            self.check_updates(false);
        }
    }

    fn event(&mut self, event: Event) {
        let l = self.prefs.lang;
        match event {
            Event::Capture(capture) => self.accept_capture(capture),
            Event::Update { info, .. } => {
                let manual = self.update.check_job.is_some_and(|(_, m)| m);
                if manual
                    && info.available
                    && self.prefs.skipped_update.as_deref() == Some(info.latest_version.as_str())
                {
                    self.prefs.skipped_update = None;
                    self.persist();
                }
                if self
                    .update
                    .ready
                    .as_ref()
                    .is_some_and(|p| p.version != info.latest_version)
                {
                    self.update.ready = None;
                }
                let available = info.available;
                let latest = info.latest_version.clone();
                self.update.info = Some(info);
                self.update.error = None;
                if manual {
                    if available {
                        self.flash(format!(
                            "{} v{latest}",
                            l.t("Доступно обновление Vaelis", "Vaelis update available")
                        ));
                    } else {
                        self.flash(l.t(
                            "Установлена актуальная версия Vaelis",
                            "Vaelis is up to date",
                        ));
                    }
                }
            }
            Event::UpdateReady { package, .. } => {
                self.update.ready = Some(package.clone());
                self.update.error = None;
                self.show(Dialog::Confirm(Confirm::InstallUpdate(Box::new(package))));
            }
            Event::Log {
                at,
                level,
                message,
                code,
            } => {
                if matches!(message, WireLog::Capture) && code == Some(dto::Error::Timeout) {
                    self.capturing = None;
                }
                let level = match level {
                    WireLevel::Info => Level::Info,
                    WireLevel::Warn => Level::Warn,
                    WireLevel::Error => Level::Error,
                };
                let msg = l.log(message);
                let message = code
                    .map(|e| format!("{msg}. {}", l.error(Issue::from_operation(e))))
                    .unwrap_or_else(|| msg.into());
                self.log.push(Entry {
                    time: at,
                    level,
                    message,
                });
            }
            Event::Finished {
                job_id,
                error,
                changes,
                ..
            } => {
                if self.update.check_job.is_some_and(|(id, _)| id == job_id) {
                    let manual = self.update.check_job.take().is_some_and(|(_, m)| m);
                    if let Some(err) = error {
                        if manual {
                            self.update.error = Some(Issue::from_operation(err));
                        } else {
                            // Retry transient silent errors after 5 minutes while window is open.
                            self.update.next_auto = Some(Instant::now() + Duration::from_secs(300));
                        }
                    }
                    return;
                }
                if self.update.download_job == Some(job_id) {
                    self.update.download_job = None;
                    if let Some(err) = error {
                        self.update.error = Some(Issue::from_operation(err));
                    }
                    return;
                }
                self.asset_finished(job_id, error);
                if error.is_none() {
                    if let Some(changes) = changes
                        && !changes.removed.is_empty()
                    {
                        self.flash(format!(
                            "{} {}",
                            l.t("Удалено профилей", "Profiles removed"),
                            changes.removed.len()
                        ));
                    } else {
                        self.flash(l.t("Готово", "Done"));
                    }
                }
            }
            _ => {}
        }
    }
    fn observe(&mut self, ctx: &Context) {
        if self.hidden.get()
            || ctx.input(|i| i.viewport().minimized == Some(true))
            || self.store.link.phase != Phase::Online
        {
            return;
        }
        let traffic = self.page == Page::Home;
        let connections = self.page == Page::Activity && self.activity.live_connections();
        if !traffic && !connections {
            return;
        }
        let now = Instant::now();
        if self.next_tick <= now {
            self.store.observe(traffic, connections);
            self.next_tick = now + Duration::from_secs(1);
        }
        ctx.request_repaint_after(self.next_tick.saturating_duration_since(now));
    }
    fn persist(&mut self) {
        if let Err(issue) = self.try_persist() {
            self.store.issue = Some(issue);
        }
    }

    fn try_persist(&mut self) -> Checked<()> {
        if self.store.already_running || (!self.backend.demo() && !self.store.handshake_complete) {
            return Ok(());
        }
        if let Some(path) = &self.prefs_path {
            if self.store.catalog_version > 0 {
                self.prefs.selected = self
                    .store
                    .link
                    .current()
                    .filter(|_| self.prefs.remember_selection);
                self.prefs.route = self
                    .store
                    .link
                    .desired
                    .route_id
                    .filter(|_| self.prefs.remember_selection);
                self.prefs.favorites.clone_from(&self.store.favorites);
            }
            self.prefs.save(path)?;
            #[cfg(test)]
            {
                self.prefs_writes += 1;
            }
            if let Some(tracker) = &mut self.geometry {
                tracker.saved(self.prefs.window);
            }
            self.theme_watcher.record_prefs_saved(path);
        }
        Ok(())
    }
}

impl App {
    fn hide_to_tray(&mut self, ctx: &Context) {
        self.cancel_theme_editor(ctx);
        self.flush_window();
        self.tray_popup.close();
        egui::Popup::close_all(ctx);
        self.hidden.set(true);
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, Window::Visible(false));
    }

    fn frame(&mut self, ctx: &Context) {
        if self.exiting {
            return;
        }
        if self.store.already_running {
            self.owner_banner(ctx);
            return;
        }
        if !self.hidden.get() {
            self.track_window(ctx);
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            self.cancel_theme_editor(ctx);
            ctx.send_viewport_cmd(Window::CancelClose);
            // Hide to tray only on an interactive close of a visible window.
            // A close sent while already hidden (e.g. installer/Restart Manager)
            // initiates a real shutdown so the core can restore network state.
            if self.prefs.close_to_tray
                && !self.hidden.get()
                && !self.quit_requested
                && self.shell.available()
                && self.store.link.phase != Phase::Closing
            {
                self.hide_to_tray(ctx);
            } else {
                self.close(ctx);
            }
        }
        while let Some(event) = self.shell.poll_event() {
            match event {
                TrayEvent::Action(action) => {
                    self.tray_popup.close();
                    self.action(ctx, action);
                }
                TrayEvent::Popup(anchor) => {
                    self.tray_popup.toggle(anchor);
                }
            }
        }
        self.pump(ctx);
        if self.exiting {
            return;
        }
        if self.store.already_running {
            self.startup = None;
            self.auto_elevate_checked = true;
            self.tray_popup.close();
            self.owner_banner(ctx);
            return;
        }
        if let Some((tun, proxy, dns)) = self.store.last_confirmed_modes.take()
            && self.prefs.remember_selection
        {
            self.prefs.tun = tun;
            self.prefs.system_proxy = proxy;
            self.prefs.system_dns = dns;
            self.persist();
        }
        self.apply_saved_modes();
        self.file_events(ctx);
        self.send_speed_cancel();
        if self.hidden.get() {
            self.mask_secrets();
            self.cancel_theme_editor(ctx);
        }
        self.sync_shell(ctx);
        self.observe(ctx);
        if !self.hidden.get() {
            self.maybe_auto_elevate(ctx);
        }
        if let Some(id) = take_startup(&mut self.startup, &self.store)
            && self.prefs.auto_connect_on_start
            && self.prefs.remember_selection
        {
            let needs_admin = (self.prefs.tun && !self.store.capabilities.privileged)
                || (self.prefs.system_dns
                    && (!self.store.capabilities.system_dns
                        || !self.store.capabilities.privileged
                        || validation::system_dns(&self.store.settings.dns).is_err()));
            if needs_admin {
                self.flash(self.prefs.lang.t(
                    "Автоподключение пропущено: сохранённый режим требует прав администратора или настройки DNS.",
                    "Auto-connect skipped: saved mode requires admin access or DNS setup.",
                ));
            } else {
                self.action(ctx, Action::Profile(id));
            }
        }
        self.clipboard.tick(ctx);
        if !self.hidden.get() {
            self.hot_reload_themes(ctx);
            self.maybe_auto_check_updates();
            self.sync_logo(ctx);
            if !self.quit_requested {
                if (self.settings.theme_editor.theme.is_some()
                    || self.settings.theme_editor.accent.is_some())
                    && ctx.input_mut(|input| {
                        input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
                    })
                {
                    self.cancel_theme_editor(ctx);
                }
                self.shortcuts(ctx);
            }
            self.window(ctx);
            if self.page != Page::Settings || self.settings.tab != settings::Section::Appearance {
                self.cancel_theme_editor(ctx);
            }
            self.modal(ctx);
            self.toast(ctx);
        }
        self.show_tray_popup(ctx);
        if let Some(mut preview) = self.preview.take() {
            preview.step(self, ctx);
            self.preview = Some(preview);
        }
        if self.store.has_outgoing() {
            ctx.request_repaint();
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.frame(ctx);
    }
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if !self.store.already_running {
            self.persist();
        }
    }
}
