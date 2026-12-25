//! Native shell integration. Menu callbacks only wake the UI thread.
use crate::{
    i18n::Lang,
    state::Phase,
    validation::{Checked, Issue},
};
use eframe::egui;

pub const LOGO: &[u8] = crate::app_icon::DEFAULT_PNG;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Show,
    Toggle,
    Server,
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
            Self::Server => l.t("Выбрать сервер", "Choose server"),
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct MenuState {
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
    use crate::app_icon::{TRAY_ICON_SIDE, tray_rgba};
    use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
    use std::sync::{Arc, mpsc};
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
        menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    };

    pub struct Shell {
        tray: Option<TrayIcon>,
        icon_png: Vec<u8>,
        connected: bool,
        last: Option<MenuState>,
        keys: Option<GlobalHotKeyManager>,
        bindings: Vec<(HotKey, Action)>,
        events: mpsc::Receiver<Action>,
    }

    fn menu(m: MenuState) -> Option<Menu> {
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
            &item("server", Action::Server, ready),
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

    fn tray_icon(png: &[u8], connected: bool) -> Option<Icon> {
        let pixels = tray_rgba(png, connected).or_else(|| tray_rgba(LOGO, connected))?;
        Icon::from_rgba(pixels, TRAY_ICON_SIDE, TRAY_ICON_SIDE).ok()
    }

    impl Shell {
        pub fn new(ctx: &egui::Context, no_tray: bool, icon_png: &[u8]) -> Self {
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
                tray_icon(icon_png, false).and_then(|icon| {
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
                icon_png: icon_png.to_vec(),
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
        pub fn set_icon(&mut self, icon_png: &[u8]) {
            self.icon_png.clear();
            self.icon_png.extend_from_slice(icon_png);
            self.refresh_tray_icon();
        }
        fn refresh_tray_icon(&self) {
            if let Some(tray) = &self.tray
                && let Some(icon) = tray_icon(&self.icon_png, self.connected)
            {
                let _ = tray.set_icon(Some(icon));
            }
        }
        pub fn poll(&mut self) -> Option<Action> {
            let event = self.events.try_recv().ok()?;
            // Windows toggles the native checkmark before the core confirms it.
            self.last = None;
            Some(event)
        }
        pub fn sync(&mut self, m: MenuState) {
            if self.last == Some(m) {
                return;
            }
            self.last = Some(m);
            let connected = m.phase == Phase::Online;
            if connected != self.connected {
                self.connected = connected;
                self.refresh_tray_icon();
            }
            if let Some(tray) = &self.tray
                && let Some(menu) = menu(m)
            {
                tray.set_menu(Some(Box::new(menu)));
                let prefix = if m.demo {
                    format!("Vaelis · {}", m.lang.demo())
                } else {
                    "Vaelis".into()
                };
                let _ = tray.set_tooltip(Some(format!("{prefix} · {}", m.lang.phase(m.phase))));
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
    pub fn new(_: &egui::Context, _: bool, _: &[u8]) -> Self {
        Self
    }
    pub fn set_icon(&mut self, _: &[u8]) {}
    pub fn available(&self) -> bool {
        false
    }
    pub fn poll(&mut self) -> Option<Action> {
        None
    }
    pub fn sync(&mut self, _: MenuState) {}
    pub fn keys(&mut self, enabled: bool) -> Checked<()> {
        if enabled {
            Err(Issue::Unsupported)
        } else {
            Ok(())
        }
    }
}
