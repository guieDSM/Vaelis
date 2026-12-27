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

pub(crate) fn logo_rgba(variant: LogoVariant, png: &[u8]) -> image::RgbaImage {
    use LogoVariant::*;
    let colors: [[u8; 3]; 4] = match variant {
        Light => [
            [249, 246, 235],
            [151, 145, 128],
            [20, 72, 38],
            [60, 113, 56],
        ],
        Dark => [
            [28, 35, 32],
            [97, 122, 106],
            [115, 181, 111],
            [196, 238, 158],
        ],
        MonoLight => [[244; 3], [145; 3], [25; 3], [90; 3]],
        MonoDark => [[32; 3], [122; 3], [168; 3], [240; 3]],
        HighContrastLight => [[255; 3], [0; 3], [0; 3], [48; 3]],
        HighContrastDark => [[0; 3], [255; 3], [215; 3], [255; 3]],
    };
    let [background, border, shadow, highlight] = colors;
    let inset = 20;
    let mark_size = LOGO_SIZE - 2 * inset;
    let mark = image::load_from_memory(png).ok().map(|source| {
        source
            .resize_exact(mark_size, mark_size, image::imageops::FilterType::Lanczos3)
            .into_rgba8()
    });
    image::RgbaImage::from_fn(LOGO_SIZE, LOGO_SIZE, |x, y| {
        // Rounded plate and outline are shared by all three surfaces.
        let edge = |coord: u32| 42_u32.saturating_sub(coord.min(LOGO_SIZE - 1 - coord));
        let distance = edge(x).pow(2) + edge(y).pow(2);
        if distance > 42_u32.pow(2) {
            return image::Rgba([0; 4]);
        }
        let fill = if distance > 35_u32.pow(2) {
            border
        } else {
            background
        };
        let mut rgb = fill;
        if let Some(mark) = &mark
            && let Some(pixel) =
                mark.get_pixel_checked(x.wrapping_sub(inset), y.wrapping_sub(inset))
        {
            let [r, g, b, alpha] = pixel.0.map(u32::from);
            let luma = (54 * r + 183 * g + 19 * b) / 256;
            let tone = luma.saturating_sub(65).min(115);
            rgb = std::array::from_fn(|channel| {
                let ink = if matches!(variant, Light | Dark) {
                    [r, g, b][channel]
                } else {
                    (u32::from(shadow[channel]) * (115 - tone)
                        + u32::from(highlight[channel]) * tone)
                        / 115
                };
                ((ink * alpha + u32::from(fill[channel]) * (255 - alpha)) / 255) as u8
            });
        }
        image::Rgba([rgb[0], rgb[1], rgb[2], 255])
    })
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

fn sections(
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

#[derive(PartialEq, Eq)]
pub(crate) struct TrayProfileItem {
    id: Id,
    label: String,
    active: bool,
}

type TrayItems = std::sync::Arc<[Vec<TrayProfileItem>; 2]>;

#[derive(Default)]
pub(crate) struct TrayCache {
    key: Option<(Lang, u64, bool, Option<Id>)>,
    favorites: std::collections::BTreeSet<Id>,
    recent: Vec<Id>,
    items: TrayItems,
}

impl TrayCache {
    pub(crate) fn snapshot(&mut self, store: &Store, lang: Lang) -> TrayItems {
        let key = Some((
            lang,
            store.catalog_version,
            store.loading(),
            store
                .link
                .runtime
                .profile_id
                .filter(|_| store.link.running()),
        ));
        if self.key != key
            || self.favorites != store.favorites
            || self.recent != store.recent_profile_ids
        {
            self.items = std::sync::Arc::new(tray_profiles(store, lang));
            self.key = key;
            self.favorites.clone_from(&store.favorites);
            self.recent.clone_from(&store.recent_profile_ids);
        }
        self.items.clone()
    }
}

fn tray_profiles(store: &Store, lang: Lang) -> [Vec<TrayProfileItem>; 2] {
    sections(
        store.favorites.iter().copied(),
        store.recent_profile_ids.iter().copied(),
        |id| tray_profile(store, id).is_some(),
    )
    .map(|ids| {
        ids.into_iter()
            .filter_map(|id| {
                let p = tray_profile(store, id)?;
                let group = store.group(p.group)?;
                let parsed = p.label(lang);
                let code = parsed
                    .declared_country
                    .map(|c| c.as_str())
                    .unwrap_or_default();
                let name = parsed.city.as_deref().unwrap_or(&parsed.short_label);
                let label = tray_text(
                    &[code, name, &group.name]
                        .into_iter()
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join(" · "),
                );
                Some(TrayProfileItem {
                    id,
                    label: if label.is_empty() {
                        format!("#{id}")
                    } else {
                        label
                    },
                    active: store.link.running() && store.link.runtime.profile_id == Some(id),
                })
            })
            .collect()
    })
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
    pub(crate) profiles: TrayItems,
    pub lang: Lang,
    pub demo: bool,
    pub phase: Phase,
    pub recovery_pending: bool,
    pub has_profile: bool,
    pub proxy: bool,
    pub tun: bool,
    pub dns: bool,
    pub can_proxy: bool,
    pub can_tun: bool,
    pub can_dns: bool,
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
    use std::sync::{Arc, mpsc};
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
        menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    };

    pub struct Shell {
        tray: Option<TrayIcon>,
        logo: image::RgbaImage,
        connected: bool,
        last: Option<MenuState>,
        keys: Option<GlobalHotKeyManager>,
        bindings: Vec<(HotKey, Action)>,
        events: mpsc::Receiver<Action>,
    }

    fn menu(m: &MenuState) -> Option<Menu> {
        let l = m.lang;
        let ready = !m.recovery_pending && matches!(m.phase, Phase::Idle | Phase::Online);
        let running = m.phase == Phase::Online;
        let menu = Menu::new();
        let item = |id, a: Action, enabled| MenuItem::with_id(id, a.label(l), enabled, None);
        let check =
            |id, a: Action, enabled, on| CheckMenuItem::with_id(id, a.label(l), enabled, on, None);
        let sep = PredefinedMenuItem::separator;
        menu.append_items(&[
            &item("show", Action::Show, true),
            &MenuItem::with_id(
                "status",
                if m.demo {
                    format!("{} · {}", l.demo(), l.phase(m.phase))
                } else {
                    l.phase(m.phase).to_owned()
                },
                false,
                None,
            ),
            &sep(),
            &MenuItem::with_id(
                "toggle",
                if running { l.disconnect() } else { l.connect() },
                ready && (running || m.has_profile),
                None,
            ),
        ])
        .ok()?;
        for (title, items) in [l.t("Избранное", "Favorites"), l.t("Недавние", "Recent")]
            .into_iter()
            .zip(m.profiles.iter())
        {
            if items.is_empty() {
                continue;
            }
            menu.append(&sep()).ok()?;
            menu.append(&MenuItem::new(title, false, None)).ok()?;
            for profile in items {
                let mark = if profile.active { "✓ " } else { "" };
                menu.append(&MenuItem::with_id(
                    format!("profile:{}", profile.id),
                    format!("{mark}{}", profile.label),
                    ready && !profile.active,
                    None,
                ))
                .ok()?;
            }
        }
        menu.append_items(&[
            &sep(),
            &MenuItem::with_id(
                "server",
                l.t("Сменить сервер…", "Switch server…"),
                ready,
                None,
            ),
            &item("route", Action::Route, ready),
            &item("exception", Action::Exception, ready),
            &sep(),
            &check("proxy", Action::Proxy, ready && m.can_proxy, m.proxy),
            &check("tun", Action::Tun, ready && m.can_tun, m.tun),
            &check("dns", Action::Dns, ready && m.can_dns, m.dns),
            &sep(),
            &item("settings", Action::Settings, true),
            &item("quit", Action::Quit, m.phase != Phase::Closing),
        ])
        .ok()?;
        Some(menu)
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
        pub fn new(ctx: &egui::Context, no_tray: bool, logo: &image::RgbaImage) -> Self {
            let (tx, events) = mpsc::channel();
            let ctx = ctx.clone();
            let send = move |action: Action| {
                if tx.send(action).is_ok() {
                    ctx.request_repaint();
                }
            };
            let post = send.clone();
            MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
                let action = match event.id.0.as_str() {
                    "show" => Action::Show,
                    "toggle" => Action::Toggle,
                    "server" => Action::Server,
                    "route" => Action::Route,
                    "exception" => Action::Exception,
                    "proxy" => Action::Proxy,
                    "tun" => Action::Tun,
                    "dns" => Action::Dns,
                    "settings" => Action::Settings,
                    "quit" => Action::Quit,
                    key if key.starts_with("profile:") => {
                        let Ok(id) = key[8..].parse() else { return };
                        Action::Profile(id)
                    }
                    _ => return,
                };
                post(action);
            })));
            let post = send.clone();
            TrayIconEvent::set_event_handler(Some(move |event| {
                if matches!(
                    event,
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    }
                ) {
                    post(Action::Show);
                }
            }));
            let tray = if no_tray {
                None
            } else {
                tray_icon(logo, false).and_then(|icon| {
                    TrayIconBuilder::new()
                        .with_tooltip("Vaelis")
                        .with_icon(icon)
                        .with_menu_on_left_click(false)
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
                    send(*action);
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
        pub fn poll(&mut self) -> Option<Action> {
            let event = self.events.try_recv().ok()?;
            // Windows toggles the native checkmark before the core confirms it.
            if matches!(event, Action::Proxy | Action::Tun | Action::Dns) {
                self.last = None;
            }
            Some(event)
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
            if let Some(tray) = &self.tray
                && let Some(menu) = menu(&m)
            {
                tray.set_menu(Some(Box::new(menu)));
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
            MenuEvent::set_event_handler(None);
            TrayIconEvent::set_event_handler::<fn(TrayIconEvent)>(None);
            GlobalHotKeyEvent::set_event_handler::<fn(GlobalHotKeyEvent)>(None);
        }
    }
}

#[cfg(not(windows))]
pub struct Shell;
#[cfg(not(windows))]
impl Shell {
    pub fn new(_: &egui::Context, _: bool, _: &image::RgbaImage) -> Self {
        Self
    }

    pub fn available(&self) -> bool {
        false
    }
    pub fn poll(&mut self) -> Option<Action> {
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
    fn rgba_is_deterministic_and_monochrome_where_required() {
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
            assert_eq!(image, logo_rgba(variant, LOGO));
            assert_eq!(image.get_pixel(0, 0).0, [0; 4]);
            let plate = image.get_pixel(128, 12);
            assert!(image.enumerate_pixels().any(|(x, y, pixel)| {
                (64..192).contains(&x) && (64..192).contains(&y) && pixel != plate
            }));
            assert_eq!(
                image.pixels().all(|pixel| {
                    let [r, g, b, _] = pixel.0;
                    r == g && g == b
                }),
                !matches!(variant, Light | Dark)
            );
        }
    }

    #[test]
    fn monochrome_keeps_each_selected_studio_icon_distinct() {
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
}
