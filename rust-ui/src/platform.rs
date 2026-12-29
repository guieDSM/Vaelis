//! Native shell integration. Menu callbacks only wake the UI thread.
use crate::{
    design::themes::BaseMode,
    i18n::Lang,
    model::Id,
    state::{Phase, Store},
    validation::{Checked, Issue},
};
use eframe::egui;

pub const LOGO: &[u8] = crate::app_icon::DEFAULT_PNG;
pub(crate) const LOGO_SIZE: u32 = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LogoVariant {
    Light,
    Dark,
    MonoLight,
    MonoDark,
    HighContrastLight,
    HighContrastDark,
}

pub(crate) fn logo_variant(
    preset_id: &str,
    base_mode: BaseMode,
    high_contrast: bool,
) -> LogoVariant {
    use LogoVariant::*;
    match (preset_id, base_mode, high_contrast) {
        ("high-contrast-light", _, _) => HighContrastLight,
        ("high-contrast-dark", _, _) => HighContrastDark,
        (_, BaseMode::Light, true) => HighContrastLight,
        (_, BaseMode::Dark, true) => HighContrastDark,
        ("alabaster-mono", _, _) => MonoLight,
        ("obsidian-mono", _, _) => MonoDark,
        (_, BaseMode::Light, false) => Light,
        (_, BaseMode::Dark, false) => Dark,
    }
}

pub(crate) fn changed_logo(
    current: LogoVariant,
    next: LogoVariant,
    render: impl FnOnce(LogoVariant) -> image::RgbaImage,
) -> Option<image::RgbaImage> {
    (current != next).then(|| render(next))
}

pub(crate) fn logo_rgba(_variant: LogoVariant, png: &[u8]) -> image::RgbaImage {
    // Render the chosen studio icon (or custom user image) directly with its
    // native squircle silhouette and colors—no synthetic plate, border, or wash.
    match image::load_from_memory(png) {
        Ok(source) => source
            .resize_exact(LOGO_SIZE, LOGO_SIZE, image::imageops::FilterType::Lanczos3)
            .into_rgba8(),
        Err(_) => image::RgbaImage::new(LOGO_SIZE, LOGO_SIZE),
    }
}

pub(crate) fn relaunch_self(args: &[std::ffi::OsString]) -> bool {
    !cfg!(test)
        && std::env::current_exe()
            .and_then(|exe| std::process::Command::new(exe).args(args).spawn())
            .is_ok()
}

#[cfg(windows)]
pub(crate) fn relaunch_elevated(args: &[std::ffi::OsString]) -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let ps_quote = |value: &str| format!("'{}'", value.replace('\'', "''"));
    let ps_arg = |value: &str| {
        if value.is_empty() || value.chars().any(|c| c.is_whitespace() || c == '"') {
            ps_quote(&format!("\"{}\"", value.replace('"', "\\\"")))
        } else {
            ps_quote(value)
        }
    };
    let exe_arg = ps_quote(&exe.to_string_lossy());
    let mut forwarded = Vec::with_capacity(args.len() + 1);
    for arg in args {
        if arg != "--elevated-attempt" {
            forwarded.push(ps_arg(&arg.to_string_lossy()));
        }
    }
    forwarded.push(ps_quote("--elevated-attempt"));
    let script = format!(
        "try {{ Start-Process -FilePath {exe_arg} -ArgumentList @({}) -Verb RunAs -ErrorAction Stop; exit 0 }} catch {{ exit 1 }}",
        forwarded.join(", ")
    );
    std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .is_ok_and(|status| status.success())
}

#[cfg(windows)]
pub(crate) fn is_elevated() -> Option<bool> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = std::process::Command::new("whoami.exe")
        .args(["/groups", "/fo", "csv", "/nh"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_elevation_groups(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(not(windows))]
pub(crate) fn is_elevated() -> Option<bool> {
    None
}

pub(crate) fn open_directory(path: &std::path::Path) -> bool {
    if cfg!(test) || !path.is_absolute() {
        return false;
    }
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if !meta.is_dir() || crate::files::is_reparse(&meta) {
        return false;
    }
    let opener = if cfg!(windows) {
        "explorer.exe"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(opener).arg(path).spawn().is_ok()
}

#[cfg(any(windows, test))]
pub(crate) fn parse_elevation_groups(csv: &str) -> Option<bool> {
    let mut saw_low_or_medium = false;
    for line in csv.lines() {
        if line.contains("\"S-1-16-12288\"") || line.contains("\"S-1-16-16384\"") {
            return Some(true);
        }
        if line.contains("\"S-1-16-8192\"") || line.contains("\"S-1-16-4096\"") {
            saw_low_or_medium = true;
        }
    }
    saw_low_or_medium.then_some(false)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn should_auto_elevate(
    is_windows: bool,
    prefer_admin: bool,
    elevated_attempt: bool,
    demo: bool,
    no_tray: bool,
    no_save: bool,
    has_preview: bool,
    already_elevated: Option<bool>,
) -> bool {
    is_windows
        && prefer_admin
        && !elevated_attempt
        && !demo
        && !no_tray
        && !no_save
        && !has_preview
        && already_elevated == Some(false)
}

#[cfg(not(windows))]
pub(crate) fn relaunch_elevated(_args: &[std::ffi::OsString]) -> bool {
    false
}

pub(crate) fn set_window_icon(ctx: &egui::Context, logo: &image::RgbaImage) {
    ctx.send_viewport_cmd_to(
        egui::ViewportId::ROOT,
        egui::ViewportCommand::Icon(Some(std::sync::Arc::new(egui::IconData {
            rgba: logo.as_raw().clone(),
            width: logo.width(),
            height: logo.height(),
        }))),
    );
}

pub(crate) fn viewport_system_theme(
    forced_dark: Option<bool>,
    system_high_contrast: bool,
) -> egui::SystemTheme {
    match (forced_dark, system_high_contrast) {
        (_, true) | (None, false) => egui::SystemTheme::SystemDefault,
        (Some(false), false) => egui::SystemTheme::Light,
        (Some(true), false) => egui::SystemTheme::Dark,
    }
}

pub(crate) fn sync_viewport_theme(
    ctx: &egui::Context,
    applied: &mut Option<egui::SystemTheme>,
    theme: egui::SystemTheme,
) {
    if *applied != Some(theme) {
        *applied = Some(theme);
        ctx.send_viewport_cmd_to(
            egui::ViewportId::ROOT,
            egui::ViewportCommand::SetTheme(theme),
        );
    }
}

#[cfg(windows)]
type WakeSender = std::sync::Arc<dyn Fn(eframe::UserEvent) + Send + Sync>;

#[derive(Clone)]
pub(crate) struct RootWake {
    ctx: egui::Context,
    #[cfg(windows)]
    sender: Option<WakeSender>,
    #[cfg(windows)]
    pending: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl RootWake {
    #[cfg(any(not(windows), test))]
    pub(crate) fn fallback(ctx: &egui::Context) -> Self {
        Self {
            ctx: ctx.clone(),
            #[cfg(windows)]
            sender: None,
            #[cfg(windows)]
            pending: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    #[cfg(windows)]
    pub(crate) fn with_proxy(
        ctx: &egui::Context,
        proxy: winit::event_loop::EventLoopProxy<eframe::UserEvent>,
        pending: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) -> Self {
        Self::with_sender(
            ctx,
            std::sync::Arc::new(move |event| {
                let _ = proxy.send_event(event);
            }),
            pending,
        )
    }

    #[cfg(windows)]
    pub(crate) fn with_sender(
        ctx: &egui::Context,
        sender: WakeSender,
        pending: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) -> Self {
        Self {
            ctx: ctx.clone(),
            sender: Some(sender),
            pending,
        }
    }

    pub(crate) fn request_root(&self) {
        #[cfg(windows)]
        if let Some(sender) = &self.sender {
            self.pending
                .store(true, std::sync::atomic::Ordering::Release);
            let pass = self.ctx.cumulative_pass_nr_for(egui::ViewportId::ROOT);
            sender(eframe::UserEvent::RequestRepaint {
                viewport_id: egui::ViewportId::ROOT,
                when: std::time::Instant::now(),
                cumulative_pass_nr: pass,
            });
            return;
        }
        self.ctx.request_repaint_of(egui::ViewportId::ROOT);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Show,
    Toggle,
    Server,
    Profile(Id),
    Route,
    Exception,
    Proxy,
    Tun,
    Dns,
    Settings,
    Quit,
}
pub const SHORTCUTS: [(&str, Action); 5] = [
    ("Ctrl+Alt+T", Action::Show),
    ("Ctrl+Alt+C", Action::Toggle),
    ("Ctrl+Alt+S", Action::Server),
    ("Ctrl+Alt+R", Action::Route),
    ("Ctrl+Alt+E", Action::Exception),
];

impl Action {
    pub fn label(self, l: Lang) -> &'static str {
        match self {
            Self::Show => l.t("Открыть Vaelis", "Open Vaelis"),
            Self::Toggle => l.t("Подключить или отключить", "Connect or disconnect"),
            Self::Server | Self::Profile(_) => l.t("Выбрать сервер", "Choose server"),
            Self::Route => l.t("Выбрать маршрут", "Choose route"),
            Self::Exception => l.exception(),
            Self::Proxy => l.proxy(),
            Self::Tun => "TUN",
            Self::Dns => l.system_dns(),
            Self::Settings => l.settings(),
            Self::Quit => l.t("Выйти", "Quit"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TrayAnchor {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub click_x: f64,
    pub click_y: f64,
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) enum TrayEvent {
    Action(Action),
    Popup(TrayAnchor),
}

#[cfg_attr(not(test), allow(dead_code))]
fn tray_text(value: &str) -> String {
    value
        .chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(
                    c,
                    '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
                        | '\u{2060}'..='\u{206f}' | '\u{feff}'
                )
        })
        .take(48)
        .collect::<String>()
        .trim()
        .replace('&', "&&")
}

pub(crate) fn tray_profile(store: &Store, id: Id) -> Option<&crate::model::Profile> {
    store
        .profile(id)
        .filter(|p| p.id == id && store.group(p.group).is_some_and(|g| !g.archived))
}

pub(crate) fn sections(
    mut favorites: impl Iterator<Item = Id>,
    mut recent: impl Iterator<Item = Id>,
    valid: impl Fn(Id) -> bool,
) -> [Vec<Id>; 2] {
    let mut seen = std::collections::BTreeSet::new();
    let mut take = |ids: &mut dyn Iterator<Item = Id>| {
        ids.filter(|id| valid(*id) && seen.insert(*id))
            .take(5)
            .collect()
    };
    [take(&mut favorites), take(&mut recent)]
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn tooltip(lang: Lang, phase: Phase, demo: bool) -> String {
    let mut text = "Vaelis".to_owned();
    if demo {
        text.push_str(" · ");
        text.push_str(lang.demo());
    }
    format!("{text} · {}", lang.phase(phase))
}

#[derive(PartialEq, Eq)]
pub struct MenuState {
    pub lang: Lang,
    pub demo: bool,
    pub phase: Phase,
}

#[cfg(windows)]
pub use desktop::Shell;

#[cfg(windows)]
pub(crate) mod event_loop;

#[cfg(windows)]
mod desktop {
    use super::*;
    use crate::app_icon::{TRAY_ICON_SIDE, tray_pixels};
    use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
    use std::sync::mpsc;
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    };

    pub struct Shell {
        tray: Option<TrayIcon>,
        logo: image::RgbaImage,
        connected: bool,
        last: Option<MenuState>,
        keys: Option<GlobalHotKeyManager>,
        bindings: Vec<(HotKey, Action)>,
        events: mpsc::Receiver<TrayEvent>,
    }

    fn tray_icon(logo: &image::RgbaImage, connected: bool) -> Option<Icon> {
        let pixels = image::imageops::resize(
            logo,
            TRAY_ICON_SIDE,
            TRAY_ICON_SIDE,
            image::imageops::FilterType::Lanczos3,
        );
        Icon::from_rgba(
            tray_pixels(pixels, connected),
            TRAY_ICON_SIDE,
            TRAY_ICON_SIDE,
        )
        .ok()
    }

    impl Shell {
        pub(crate) fn new(wake: &RootWake, no_tray: bool, logo: &image::RgbaImage) -> Self {
            let (tx, events) = mpsc::channel();
            let wake = wake.clone();
            let send = move |event: TrayEvent| {
                if tx.send(event).is_ok() {
                    wake.request_root();
                }
            };
            let post = send.clone();
            TrayIconEvent::set_event_handler(Some(move |event| match event {
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } => post(TrayEvent::Action(Action::Show)),
                TrayIconEvent::Click {
                    button: MouseButton::Right,
                    button_state: MouseButtonState::Up,
                    rect,
                    position,
                    ..
                } => post(TrayEvent::Popup(TrayAnchor {
                    x: rect.position.x,
                    y: rect.position.y,
                    width: rect.size.width as f64,
                    height: rect.size.height as f64,
                    click_x: position.x,
                    click_y: position.y,
                })),
                _ => {}
            }));
            let tray = if no_tray {
                None
            } else {
                tray_icon(logo, false).and_then(|icon| {
                    TrayIconBuilder::new()
                        .with_tooltip("Vaelis")
                        .with_icon(icon)
                        .with_menu_on_left_click(false)
                        .with_menu_on_right_click(false)
                        .build()
                        .ok()
                })
            };
            let bindings = SHORTCUTS
                .iter()
                .filter_map(|(key, a)| key.parse::<HotKey>().ok().map(|h| (h, *a)))
                .collect::<Vec<_>>();
            let actions = bindings.clone();
            GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
                if event.state == HotKeyState::Pressed
                    && let Some((_, action)) = actions.iter().find(|(key, _)| key.id() == event.id)
                {
                    send(TrayEvent::Action(*action));
                }
            }));
            Self {
                tray,
                logo: logo.clone(),
                connected: false,
                events,
                last: None,
                keys: None,
                bindings,
            }
        }
        pub fn available(&self) -> bool {
            self.tray.is_some()
        }
        pub fn set_logo(&mut self, logo: &image::RgbaImage) {
            self.logo.clone_from(logo);
            self.refresh_tray_icon();
        }
        fn refresh_tray_icon(&self) {
            if let Some(tray) = &self.tray
                && let Some(icon) = tray_icon(&self.logo, self.connected)
            {
                let _ = tray.set_icon(Some(icon));
            }
        }
        pub(crate) fn poll_event(&mut self) -> Option<TrayEvent> {
            self.events.try_recv().ok()
        }
        pub fn sync(&mut self, m: MenuState) {
            if self.last.as_ref() == Some(&m) {
                return;
            }
            let connected = m.phase == Phase::Online;
            if connected != self.connected {
                self.connected = connected;
                self.refresh_tray_icon();
            }
            if let Some(tray) = &self.tray {
                let _ = tray.set_tooltip(Some(tooltip(m.lang, m.phase, m.demo)));
                self.last = Some(m);
            }
        }
        pub fn keys(&mut self, enabled: bool) -> Checked<()> {
            if !enabled {
                if let Some(manager) = self.keys.take() {
                    for (key, _) in &self.bindings {
                        let _ = manager.unregister(*key);
                    }
                }
                return Ok(());
            }
            if self.keys.is_some() {
                return Ok(());
            }
            if self.bindings.len() != SHORTCUTS.len() {
                return Err(Issue::Shortcut);
            }
            let keys = GlobalHotKeyManager::new().map_err(|_| Issue::Shortcut)?;
            for (i, (key, _)) in self.bindings.iter().enumerate() {
                if keys.register(*key).is_err() {
                    for (old, _) in &self.bindings[..i] {
                        let _ = keys.unregister(*old);
                    }
                    return Err(Issue::Shortcut);
                }
            }
            self.keys = Some(keys);
            Ok(())
        }
    }
    impl Drop for Shell {
        fn drop(&mut self) {
            let _ = self.keys(false);
            TrayIconEvent::set_event_handler::<fn(TrayIconEvent)>(None);
            GlobalHotKeyEvent::set_event_handler::<fn(GlobalHotKeyEvent)>(None);
        }
    }
}

#[cfg(not(windows))]
pub struct Shell;
#[cfg(not(windows))]
impl Shell {
    pub(crate) fn new(_: &RootWake, _: bool, _: &image::RgbaImage) -> Self {
        Self
    }

    pub fn available(&self) -> bool {
        false
    }
    pub(crate) fn poll_event(&mut self) -> Option<TrayEvent> {
        None
    }
    pub fn sync(&mut self, _: MenuState) {}
    pub fn set_logo(&self, _: &image::RgbaImage) {}
    pub fn keys(&mut self, enabled: bool) -> Checked<()> {
        if enabled {
            Err(Issue::Unsupported)
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use LogoVariant::*;

    #[test]
    fn builtin_logo_variants() {
        let cases = [
            ("apple-light", Light),
            ("apple-dark", Dark),
            ("midnight-oled", Dark),
            ("graphite", Dark),
            ("nord-frost", Dark),
            ("warm-paper", Light),
            ("catppuccin-mocha", Dark),
            ("emerald-night", Dark),
            ("rose-pine", Dark),
            ("solarized-light", Light),
            ("high-contrast-light", HighContrastLight),
            ("high-contrast-dark", HighContrastDark),
            ("obsidian-mono", MonoDark),
            ("alabaster-mono", MonoLight),
        ];
        assert_eq!(cases.len(), crate::design::themes::BUILTIN_THEMES.len());
        for (id, expected) in cases {
            let theme = crate::design::themes::builtin_theme(id).expect("built-in theme");
            assert_eq!(
                logo_variant(id, theme.base, theme.high_contrast),
                expected,
                "{id}"
            );
        }
    }

    #[test]
    fn rgba_preserves_studio_artwork_without_border_or_tint() {
        let original = image::load_from_memory(LOGO)
            .expect("decode default logo")
            .resize_exact(LOGO_SIZE, LOGO_SIZE, image::imageops::FilterType::Lanczos3)
            .into_rgba8();
        for variant in [
            Light,
            Dark,
            MonoLight,
            MonoDark,
            HighContrastLight,
            HighContrastDark,
        ] {
            let image = logo_rgba(variant, LOGO);
            assert_eq!(image.dimensions(), (LOGO_SIZE, LOGO_SIZE));
            assert_eq!(image.as_raw().len(), (LOGO_SIZE * LOGO_SIZE * 4) as usize);
            assert_eq!(image, original);
            assert_eq!(image.get_pixel(0, 0).0[3], 0);
        }
    }

    #[test]
    fn studio_icons_stay_distinct() {
        let icons = crate::app_icon::BUILTIN_ICONS
            .map(|choice| logo_rgba(MonoDark, choice.builtin_png().unwrap()));
        for (i, icon) in icons.iter().enumerate() {
            assert!(!icons[..i].contains(icon));
        }
    }

    #[test]
    fn unchanged_variant_skips_rendering() {
        let calls = std::cell::Cell::new(0);
        let render = |variant| {
            calls.set(calls.get() + 1);
            logo_rgba(variant, LOGO)
        };
        assert!(changed_logo(Light, Light, render).is_none());
        assert_eq!(calls.get(), 0);
        assert!(changed_logo(Light, MonoDark, render).is_some());
        assert!(changed_logo(MonoDark, MonoDark, render).is_none());
        assert_eq!(calls.get(), 1);
    }
}

#[cfg(test)]
mod tray_tests {
    use super::*;
    #[test]
    fn bounded_unique_sections_skip_invalid_ids() {
        let archived = 2;
        assert_eq!(
            sections(1..20, [2, 3, 7, 7, 8, 9, 10, 11, 12].into_iter(), |id| id
                != archived),
            [vec![1, 3, 4, 5, 6], vec![7, 8, 9, 10, 11]]
        );
    }
    #[test]
    fn stale_click_is_rejected() {
        assert!(tray_profile(&Store::default(), 42).is_none());
    }
    #[test]
    fn native_label_is_safe() {
        assert_eq!(tray_text("A&B\t\n\0\u{202e}\u{2067}C"), "A&&BC");
    }
    #[test]
    fn tooltip_contains_only_public_status() {
        let l = Lang::En;
        assert_eq!(
            tooltip(l, Phase::Online, false),
            format!("Vaelis · {}", l.phase(Phase::Online))
        );
        assert_eq!(
            tooltip(l, Phase::Idle, true),
            format!("Vaelis · {} · {}", l.demo(), l.phase(Phase::Idle))
        );
    }
    #[test]
    fn tray_wake_is_independent_of_egui_coalescing() {
        let ctx = egui::Context::default();
        ctx.request_repaint_of(egui::ViewportId::ROOT);
        #[cfg(windows)]
        {
            let (tx, rx) = std::sync::mpsc::channel();
            let pending = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let wake = RootWake::with_sender(
                &ctx,
                std::sync::Arc::new(move |event| {
                    let _ = tx.send(event);
                }),
                pending.clone(),
            );
            // Calling twice while repaint delay is already zero must emit both
            // UserEvent::RequestRepaint messages and arm the shared wake latch.
            wake.request_root();
            assert!(pending.load(std::sync::atomic::Ordering::Acquire));
            wake.request_root();
            for _ in 0..2 {
                let event = rx.try_recv().expect("root repaint event emitted");
                assert!(matches!(
                    event,
                    eframe::UserEvent::RequestRepaint { viewport_id, .. }
                        if viewport_id == egui::ViewportId::ROOT
                ));
            }
            let mut hidden_wake = event_loop::HiddenWake::default();
            hidden_wake.on_window_event_end(1_u32, false, true, false);
            hidden_wake
                .note_external_wake(pending.swap(false, std::sync::atomic::Ordering::AcqRel));
            assert_eq!(
                hidden_wake.take_synthetic_redraw(true, false, std::time::Instant::now()),
                Some(1)
            );
        }
        #[cfg(not(windows))]
        {
            let wake = RootWake::fallback(&ctx);
            wake.request_root();
        }
    }
    #[test]
    fn elevation_parser_and_guard_handle_all_cases() {
        let medium = "\"BUILTIN\\Administrators\",\"Alias\",\"S-1-5-32-544\",\"Group used for deny only\"\n\"Mandatory Label\\Medium\",\"Label\",\"S-1-16-8192\",\"\"";
        let high = "\"BUILTIN\\Administrators\",\"Alias\",\"S-1-5-32-544\",\"Enabled group\"\n\"Mandatory Label\\High\",\"Label\",\"S-1-16-12288\",\"\"";
        let system = "\"Mandatory Label\\System\",\"Label\",\"S-1-16-16384\",\"\"";
        assert_eq!(parse_elevation_groups(medium), Some(false));
        assert_eq!(parse_elevation_groups(high), Some(true));
        assert_eq!(parse_elevation_groups(system), Some(true));
        assert_eq!(parse_elevation_groups("unexpected output"), None);

        assert!(should_auto_elevate(
            true,
            true,
            false,
            false,
            false,
            false,
            false,
            Some(false)
        ));
        assert!(!should_auto_elevate(
            false,
            true,
            false,
            false,
            false,
            false,
            false,
            Some(false)
        ));
        assert!(!should_auto_elevate(
            true,
            false,
            false,
            false,
            false,
            false,
            false,
            Some(false)
        ));
        assert!(!should_auto_elevate(
            true,
            true,
            true,
            false,
            false,
            false,
            false,
            Some(false)
        ));
        assert!(!should_auto_elevate(
            true,
            true,
            false,
            true,
            false,
            false,
            false,
            Some(false)
        ));
        assert!(!should_auto_elevate(
            true,
            true,
            false,
            false,
            true,
            false,
            false,
            Some(false)
        ));
        assert!(!should_auto_elevate(
            true,
            true,
            false,
            false,
            false,
            true,
            false,
            Some(false)
        ));
        assert!(!should_auto_elevate(
            true,
            true,
            false,
            false,
            false,
            false,
            true,
            Some(false)
        ));
        assert!(!should_auto_elevate(
            true,
            true,
            false,
            false,
            false,
            false,
            false,
            Some(true)
        ));
        assert!(!should_auto_elevate(
            true, true, false, false, false, false, false, None
        ));
    }
}
