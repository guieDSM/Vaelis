//! Custom theme-matched popup rendered next to the Windows system tray icon.
use super::*;
use crate::{
    design::{
        category_icons, flags,
        icons::{self, Icon, IconStyle},
        themes::high_contrast_palette,
    },
    model::Profile,
    platform::TrayAnchor,
    server_label::CategoryIcon,
    state::Phase,
};
use eframe::egui::{
    self, Align, Color32, Context, CornerRadius, Frame, Key, Layout, Margin, Pos2, RichText, Sense,
    Stroke, StrokeKind, Ui, Vec2, ViewportBuilder, ViewportClass, ViewportCommand, ViewportId,
    pos2, vec2,
};
use std::time::{Duration, Instant};

const POPUP_WIDTH: f32 = 336.0;
const MIN_HEIGHT: f32 = 248.0;
const MAX_HEIGHT: f32 = 640.0;
const EDGE_MARGIN: f32 = 8.0;
const TOGGLE_DEBOUNCE: Duration = Duration::from_millis(200);

#[derive(Clone, Copy, PartialEq, Eq)]
enum TrayCommand {
    Action(Action),
    RestartCore,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PopupStage {
    Closed,
    MeasuringHidden,
    Visible,
}

pub(super) struct TrayPopup {
    anchor: Option<TrayAnchor>,
    stage: PopupStage,
    opened_at: Instant,
    revealed_at: Option<Instant>,
    saw_focus: bool,
    focused_once: bool,
    focus_requested: bool,
    size: Vec2,
}

impl Default for TrayPopup {
    fn default() -> Self {
        Self {
            anchor: None,
            stage: PopupStage::Closed,
            opened_at: Instant::now(),
            revealed_at: None,
            saw_focus: false,
            focused_once: false,
            focus_requested: false,
            size: vec2(POPUP_WIDTH, 396.0),
        }
    }
}

impl TrayPopup {
    #[cfg(test)]
    pub(super) fn is_open(&self) -> bool {
        self.stage != PopupStage::Closed && self.anchor.is_some()
    }

    pub(super) fn close(&mut self) {
        self.anchor = None;
        self.stage = PopupStage::Closed;
        self.revealed_at = None;
        self.saw_focus = false;
        self.focused_once = false;
        self.focus_requested = false;
    }

    pub(super) fn toggle(&mut self, anchor: TrayAnchor) {
        let now = Instant::now();
        if self.stage != PopupStage::Closed {
            if now.saturating_duration_since(self.opened_at) >= TOGGLE_DEBOUNCE {
                self.close();
            }
            return;
        }
        self.anchor = Some(anchor);
        self.stage = PopupStage::MeasuringHidden;
        self.opened_at = now;
        self.revealed_at = None;
        self.saw_focus = false;
        self.focused_once = false;
        self.focus_requested = false;
    }

    #[cfg(test)]
    fn open_at(&mut self, anchor: TrayAnchor) {
        let now = Instant::now();
        self.anchor = Some(anchor);
        self.stage = PopupStage::MeasuringHidden;
        self.opened_at = now;
        self.revealed_at = None;
        self.saw_focus = false;
        self.focused_once = false;
        self.focus_requested = false;
    }
}

/// Converts physical tray icon coordinates into egui logical points so the
/// popup opens adjacent to the tray icon across DPI scales, zoom factors,
/// taskbar edges (bottom/top), and multi-monitor layouts.
pub(super) fn popup_position(
    anchor: TrayAnchor,
    size: Vec2,
    pixels_per_point: f32,
    monitor_size: Option<Vec2>,
) -> Pos2 {
    let ppp = if pixels_per_point.is_finite() && pixels_per_point > 0.0 {
        pixels_per_point
    } else {
        1.0
    };
    let (ax, ay, aw, ah) = if anchor.width > 0.0 && anchor.height > 0.0 {
        (
            anchor.x as f32 / ppp,
            anchor.y as f32 / ppp,
            anchor.width as f32 / ppp,
            anchor.height as f32 / ppp,
        )
    } else {
        (
            anchor.click_x as f32 / ppp,
            anchor.click_y as f32 / ppp,
            0.0,
            0.0,
        )
    };
    let center_x = ax + aw * 0.5;
    let mut x = center_x - size.x * 0.5;
    let mut y = if ay >= size.y + EDGE_MARGIN + 24.0 {
        ay - size.y - EDGE_MARGIN
    } else {
        ay + ah + EDGE_MARGIN
    };

    if let Some(monitor) = monitor_size
        && monitor.x > size.x + EDGE_MARGIN * 2.0
        && monitor.y > size.y + EDGE_MARGIN * 2.0
        && center_x >= 0.0
        && center_x <= monitor.x
        && ay >= 0.0
        && ay <= monitor.y
    {
        x = x.clamp(EDGE_MARGIN, monitor.x - size.x - EDGE_MARGIN);
        y = y.clamp(EDGE_MARGIN, monitor.y - size.y - EDGE_MARGIN);
    }
    pos2(x.round(), y.round())
}

fn viewport_id() -> ViewportId {
    ViewportId::from_hash_of("vaelis-tray-popup")
}

fn status_meta(
    phase: Phase,
    recovery_pending: bool,
    lang: Lang,
    p: Palette,
) -> (&'static str, Color32) {
    if recovery_pending {
        return (lang.t("Восстановление", "Recovering"), p.warning);
    }
    match phase {
        Phase::Online => (lang.phase(Phase::Online), p.positive),
        Phase::Connecting
        | Phase::Disconnecting
        | Phase::Recovering
        | Phase::Loading
        | Phase::Closing => (lang.phase(phase), p.warning),
        Phase::Offline => (lang.phase(Phase::Offline), p.error),
        Phase::Idle => (lang.phase(Phase::Idle), p.subtle),
    }
}

fn draw_badge_icon(
    ui: &mut Ui,
    surface: Color32,
    profile: &Profile,
    lang: Lang,
    high_contrast: bool,
) {
    let label = profile.label(lang);
    let flag = label.declared_country.or(label.declared_region);
    if let Some(code) = flag {
        flags::draw_flag(ui, code, lang, high_contrast);
    } else {
        category_icons::draw_category_icon(
            ui,
            label.category_icon.unwrap_or(CategoryIcon::Globe),
            lang,
            surface,
        );
    }
}

fn draw_mode_tile(
    ui: &mut Ui,
    width: f32,
    glyph: Icon,
    label: &str,
    active: bool,
    enabled: bool,
    tooltip: Option<&str>,
) -> bool {
    let p = Palette::get(ui);
    let rt = ThemeRuntime::get(ui.ctx());
    let label_h = ui
        .painter()
        .layout_no_wrap(label.into(), medium(rt.caption_size - 0.5), p.text)
        .size()
        .y
        .ceil();
    let height = (label_h + 16. * rt.scale + 18.).max(52.);
    let (rect, resp) = ui.allocate_exact_size(
        vec2(width, height),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let fill = if active && enabled {
        if resp.is_pointer_button_down_on() {
            p.primary.linear_multiply(0.88)
        } else {
            p.primary
        }
    } else if !enabled {
        p.field.linear_multiply(0.55)
    } else if resp.is_pointer_button_down_on() {
        p.pressed
    } else if resp.hovered() {
        p.hovered
    } else {
        p.field
    };
    let stroke = if active && enabled {
        Stroke::NONE
    } else {
        Stroke::new(1_f32, p.line)
    };
    let fg = if active && enabled {
        p.on_primary
    } else if enabled {
        p.text
    } else {
        p.subtle.linear_multiply(0.75)
    };
    if ui.is_rect_visible(rect) {
        ui.painter()
            .rect(rect, rt.radius, fill, stroke, StrokeKind::Inside);
        if resp.has_focus() {
            ui.painter().rect_stroke(
                rect,
                rt.radius,
                Stroke::new(layout::FOCUS, p.primary),
                StrokeKind::Outside,
            );
        }
        icons::paint(
            ui.painter(),
            Rect::from_center_size(
                pos2(rect.center().x, rect.top() + 8. + 8. * rt.scale),
                Vec2::splat(16.0 * rt.scale),
            ),
            glyph,
            IconStyle {
                active: active && enabled,
                high_contrast: high_contrast_palette(&p),
                ..IconStyle::new(fg)
            },
        );
        ui.painter().text(
            pos2(rect.center().x, rect.bottom() - 6. - label_h / 2.),
            Align2::CENTER_CENTER,
            label,
            medium(rt.caption_size - 0.5),
            fg,
        );
    }
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, enabled, active, label)
    });
    let clicked = enabled && resp.clicked();
    if let Some(hint) = tooltip {
        resp.on_hover_text(hint);
    }
    clicked
}

fn draw_profile_row(
    ui: &mut Ui,
    profile: &Profile,
    group_name: &str,
    active: bool,
    enabled: bool,
    lang: Lang,
    high_contrast: bool,
) -> bool {
    let p = Palette::get(ui);
    let rt = ThemeRuntime::get(ui.ctx());
    let parsed = profile.label(lang);
    let width = ui.available_width();
    let height = rt.pair_height();
    let (rect, resp) = ui.allocate_exact_size(
        vec2(width, height),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let bg = if active {
        p.selected
    } else if resp.is_pointer_button_down_on() && enabled {
        p.pressed
    } else if resp.hovered() && enabled {
        p.hovered
    } else {
        Color32::TRANSPARENT
    };
    if ui.is_rect_visible(rect) {
        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, rt.radius, bg);
        }
        if resp.has_focus() {
            ui.painter().rect_stroke(
                rect,
                rt.radius,
                Stroke::new(layout::FOCUS, p.primary),
                StrokeKind::Inside,
            );
        }
        let inner = rect.shrink2(vec2(8.0, 4.0));
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::left_to_right(Align::Center)),
        );
        child.spacing_mut().item_spacing = vec2(8.0, 0.0);
        draw_badge_icon(
            &mut child,
            if bg == Color32::TRANSPARENT {
                p.panel
            } else {
                bg
            },
            profile,
            lang,
            high_contrast,
        );
        let ping = profile
            .latency
            .map(|ms| lang.latency(Some(ms), false))
            .unwrap_or_default();
        let ping_width = c::text_width(ui, &ping, body(rt.caption_size));
        let end = inner.right() - if active { 20. * rt.scale } else { 0. };
        let text_w = (end - child.cursor().left() - ping_width - 8.).max(0.);
        c::clipped(
            ui,
            Rect::from_min_max(
                pos2(end - ping_width, inner.top()),
                pos2(end, inner.bottom()),
            ),
            &ping,
            body(rt.caption_size),
            p.subtle,
            Align::RIGHT,
        );
        child.allocate_ui_with_layout(
            vec2(text_w, inner.height()),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add(
                    egui::Label::new(
                        RichText::new(&parsed.short_label)
                            .font(medium(rt.body_size - 0.5))
                            .color(if active || enabled { p.text } else { p.subtle }),
                    )
                    .truncate(),
                );
                if !group_name.is_empty() {
                    ui.add(
                        egui::Label::new(
                            RichText::new(group_name)
                                .size(rt.caption_size - 1.0)
                                .color(p.subtle),
                        )
                        .truncate(),
                    );
                }
            },
        );
        if active {
            icons::paint(
                ui.painter(),
                Rect::from_center_size(
                    pos2(rect.right() - 12.0, rect.center().y),
                    Vec2::splat(14.0 * rt.scale),
                ),
                Icon::Check,
                IconStyle {
                    active: true,
                    ..IconStyle::new(p.positive)
                },
            );
        }
    }
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            enabled,
            format!("{} {group_name}", parsed.short_label),
        )
    });
    enabled && resp.clicked()
}

fn draw_utility_icon(ui: &mut Ui, glyph: Icon, hint: &str, enabled: bool, danger: bool) -> bool {
    let p = Palette::get(ui);
    let rt = ThemeRuntime::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(
        vec2(30.0, 30.0),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if ui.is_rect_visible(rect) {
        let hovered = enabled && resp.hovered();
        let fill = if !enabled {
            p.field.linear_multiply(0.55)
        } else if hovered && danger {
            p.danger.linear_multiply(0.18)
        } else if hovered {
            p.hovered
        } else {
            p.field
        };
        let stroke = if hovered && danger {
            p.danger.linear_multiply(0.6)
        } else {
            p.line
        };
        ui.painter().rect(
            rect,
            rt.radius,
            fill,
            Stroke::new(1_f32, stroke),
            StrokeKind::Inside,
        );
        let color = if !enabled {
            p.subtle.linear_multiply(0.5)
        } else if danger && hovered {
            p.danger
        } else {
            p.text
        };
        icons::paint(
            ui.painter(),
            Rect::from_center_size(rect.center(), Vec2::splat(15.0 * rt.scale)),
            glyph,
            IconStyle {
                high_contrast: high_contrast_palette(&p),
                ..IconStyle::new(color)
            },
        );
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, hint));
    let clicked = enabled && resp.clicked();
    resp.on_hover_text(hint);
    clicked
}

fn render_body(
    ui: &mut Ui,
    app: &App,
    p: Palette,
    rt: ThemeRuntime,
    high_contrast: bool,
) -> Option<TrayCommand> {
    let l = app.prefs.lang;
    let link = &app.store.link;
    let cap = &app.store.capabilities;
    let blocked = app.dialog.is_some() || app.quit_requested;
    let ready = !blocked
        && !link.runtime.recovery_pending
        && matches!(link.phase, Phase::Idle | Phase::Online);
    let running = link.phase == Phase::Online;
    let mut command = None;

    // Keep the status pill intact when it needs a second line.
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.add(egui::Image::from_texture(&app.logo).fit_to_exact_size(vec2(22.0, 22.0)));
        ui.label(
            RichText::new(WINDOW_BRAND)
                .font(medium(rt.section_size - 1.0))
                .color(p.text),
        );
        if app.backend.demo() {
            Frame::new()
                .fill(p.field)
                .stroke(Stroke::new(1_f32, p.line))
                .inner_margin(Margin::symmetric(6, 2))
                .corner_radius(CornerRadius::same(6))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(l.demo())
                            .size(rt.caption_size - 1.5)
                            .color(p.subtle),
                    );
                });
        }
        let (status_text, status_color) =
            status_meta(link.phase, link.runtime.recovery_pending, l, p);
        let status_w = c::text_width(ui, status_text, medium(rt.caption_size - 1.)) + 32.;
        ui.allocate_ui_with_layout(
            vec2(status_w, rt.control),
            Layout::right_to_left(Align::Center),
            |ui| {
                Frame::new()
                    .fill(p.field)
                    .stroke(Stroke::new(1_f32, p.line))
                    .inner_margin(Margin::symmetric(8, 3))
                    .corner_radius(CornerRadius::same(10))
                    .show(ui, |ui| {
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let (dot_rect, _) =
                                ui.allocate_exact_size(vec2(7.0, 7.0), Sense::hover());
                            ui.painter()
                                .circle_filled(dot_rect.center(), 3.5, status_color);
                            ui.label(
                                RichText::new(status_text)
                                    .font(medium(rt.caption_size - 1.0))
                                    .color(p.text),
                            );
                        });
                    });
            },
        );
    });

    ui.add_space(10.0);

    // Primary connection card.
    Frame::new()
        .fill(p.canvas)
        .stroke(Stroke::new(1_f32, p.line))
        .inner_margin(Margin::same(12))
        .corner_radius(rt.group_radius)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let current = link.current().and_then(|id| app.store.profile(id));
            if let Some(profile) = current {
                let parsed = profile.label(l);
                let group_name = app
                    .store
                    .group(profile.group)
                    .map(|g| g.name.as_str())
                    .unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    draw_badge_icon(ui, p.canvas, profile, l, high_contrast);
                    let ping_w = profile
                        .latency
                        .filter(|&v| v > 0)
                        .map(|ms| {
                            c::text_width(
                                ui,
                                &l.latency(Some(ms), false),
                                medium(rt.caption_size - 0.5),
                            ) + ui.spacing().item_spacing.x
                                + 2.
                        })
                        .unwrap_or_default();
                    let text_w = (ui.available_width() - ping_w).max(0.);
                    ui.allocate_ui_with_layout(
                        vec2(text_w, rt.pair_height()),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(text_w);
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&parsed.short_label)
                                        .font(medium(rt.body_size))
                                        .color(p.text),
                                )
                                .truncate(),
                            );
                            if !group_name.is_empty() {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(group_name)
                                            .size(rt.caption_size - 0.5)
                                            .color(p.subtle),
                                    )
                                    .truncate(),
                                );
                            }
                        },
                    );
                    if let Some(ms) = profile.latency.filter(|&v| v > 0) {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{ms} {}", l.t("мс", "ms")))
                                    .font(medium(rt.caption_size - 0.5))
                                    .color(if ms < 120 { p.positive } else { p.subtle }),
                            );
                        });
                    }
                });
            } else {
                ui.label(
                    RichText::new(l.t("Сервер не выбран", "No server selected"))
                        .size(rt.body_size)
                        .color(p.subtle),
                );
            }
            ui.add_space(10.0);
            let btn_enabled = ready || link.phase == Phase::Offline;
            let (btn_label, btn_fill, btn_fg, btn_stroke) = if link.phase == Phase::Offline {
                (
                    l.t("Переподключиться", "Reconnect"),
                    p.primary,
                    p.on_primary,
                    Stroke::NONE,
                )
            } else if running {
                (
                    l.disconnect(),
                    p.danger.linear_multiply(0.14),
                    p.danger,
                    Stroke::new(1_f32, p.danger.linear_multiply(0.45)),
                )
            } else if current.is_some() {
                (l.connect(), p.primary, p.on_primary, Stroke::NONE)
            } else {
                (
                    l.t("Выбрать сервер", "Choose server"),
                    p.primary,
                    p.on_primary,
                    Stroke::NONE,
                )
            };
            let (btn_rect, btn_resp) = ui.allocate_exact_size(
                vec2(ui.available_width(), 34.0),
                if btn_enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            if ui.is_rect_visible(btn_rect) {
                let fill = if !btn_enabled {
                    p.field
                } else if btn_resp.is_pointer_button_down_on() {
                    btn_fill.linear_multiply(0.86)
                } else if btn_resp.hovered() {
                    btn_fill.linear_multiply(0.93)
                } else {
                    btn_fill
                };
                ui.painter()
                    .rect(btn_rect, rt.radius, fill, btn_stroke, StrokeKind::Inside);
                if btn_resp.has_focus() {
                    ui.painter().rect_stroke(
                        btn_rect,
                        rt.radius,
                        Stroke::new(layout::FOCUS, p.primary),
                        StrokeKind::Outside,
                    );
                }
                ui.painter().text(
                    btn_rect.center(),
                    Align2::CENTER_CENTER,
                    btn_label,
                    medium(rt.body_size),
                    if btn_enabled { btn_fg } else { p.subtle },
                );
            }
            btn_resp.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, btn_enabled, btn_label)
            });
            if btn_enabled && btn_resp.clicked() {
                command = Some(TrayCommand::Action(
                    if current.is_some() || running || link.phase == Phase::Offline {
                        Action::Toggle
                    } else {
                        Action::Server
                    },
                ));
            }
        });

    ui.add_space(10.0);

    // Quick mode toggles: Proxy · TUN · DNS.
    let gap = 6.0;
    let tile_w = ((ui.available_width() - gap * 2.0) / 3.0).floor().max(64.0);
    let can_proxy = ready && cap.system_proxy && app.store.settings.mixed_enabled;
    let can_tun = ready && cap.privileged;
    let can_dns = ready && cap.system_dns;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        if draw_mode_tile(
            ui,
            tile_w,
            Icon::Proxy,
            l.t("Прокси", "Proxy"),
            link.desired.system_proxy,
            can_proxy,
            (!can_proxy && ready).then_some(l.t(
                "Включите локальный прокси в настройках",
                "Enable local proxy in Settings",
            )),
        ) {
            command = Some(TrayCommand::Action(Action::Proxy));
        }
        if draw_mode_tile(
            ui,
            tile_w,
            if cap.privileged {
                Icon::Tunnel
            } else {
                Icon::Shield
            },
            "TUN",
            link.desired.tun,
            can_tun,
            (!cap.privileged).then_some(l.t(
                "Нужны права администратора — откройте Vaelis",
                "Administrator rights required — open Vaelis",
            )),
        ) {
            command = Some(TrayCommand::Action(Action::Tun));
        }
        if draw_mode_tile(
            ui,
            tile_w,
            Icon::Dns,
            "DNS",
            link.desired.system_dns,
            can_dns,
            (!cap.system_dns).then_some(l.t(
                "Настройте системный DNS в параметрах",
                "Configure System DNS in Settings",
            )),
        ) {
            command = Some(TrayCommand::Action(Action::Dns));
        }
    });

    // Favorites & Recent server sections (up to 5 unique non-archived each).
    let lists = platform::sections(
        app.store.favorites.iter().copied(),
        app.store.recent_profile_ids.iter().copied(),
        |id| platform::tray_profile(&app.store, id).is_some(),
    );
    if lists.iter().any(|items| !items.is_empty()) {
        ui.add_space(10.0);
        c::rule(ui);
        ui.add_space(6.0);
        c::vertical_scroll()
            .id_salt("tray-popup-profiles")
            .max_height(176.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (title, ids) in [
                    (l.t("ИЗБРАННОЕ", "FAVORITES"), &lists[0]),
                    (l.t("НЕДАВНИЕ", "RECENT"), &lists[1]),
                ] {
                    if ids.is_empty() {
                        continue;
                    }
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(title)
                            .font(medium(rt.caption_size - 2.0))
                            .color(p.subtle),
                    );
                    for &id in ids {
                        let Some(profile) = platform::tray_profile(&app.store, id) else {
                            continue;
                        };
                        let group_name = app
                            .store
                            .group(profile.group)
                            .map(|g| g.name.as_str())
                            .unwrap_or_default();
                        let active = link.running() && link.runtime.profile_id == Some(id);
                        if draw_profile_row(
                            ui,
                            profile,
                            group_name,
                            active,
                            ready && !active,
                            l,
                            high_contrast,
                        ) {
                            command = Some(TrayCommand::Action(Action::Profile(id)));
                        }
                    }
                    ui.add_space(4.0);
                }
            });
    }

    ui.add_space(6.0);
    c::rule(ui);
    ui.add_space(6.0);

    // Quick navigation / shortcut buttons (rendered with Phosphor font so icons never become tofu).
    let (search_rect, search_resp) = ui.allocate_exact_size(
        vec2(ui.available_width(), 30.0),
        if ready {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if ui.is_rect_visible(search_rect) {
        let hc = high_contrast_palette(&p);
        if ready && search_resp.hovered() {
            ui.painter().rect_filled(search_rect, rt.radius, p.hovered);
        }
        let fg = if ready { p.text } else { p.subtle };
        icons::paint(
            ui.painter(),
            Rect::from_center_size(
                pos2(search_rect.left() + 17.0, search_rect.center().y),
                Vec2::splat(14.0 * rt.scale),
            ),
            Icon::Search,
            IconStyle {
                high_contrast: hc,
                ..IconStyle::new(p.subtle)
            },
        );
        ui.painter().text(
            pos2(search_rect.left() + 30.0, search_rect.center().y),
            Align2::LEFT_CENTER,
            l.t("Сменить сервер…", "Switch server…"),
            body(rt.body_size - 0.5),
            fg,
        );
        icons::paint(
            ui.painter(),
            Rect::from_center_size(
                pos2(search_rect.right() - 16.0, search_rect.center().y),
                Vec2::splat(13.0 * rt.scale),
            ),
            Icon::ChevronRight,
            IconStyle {
                high_contrast: hc,
                ..IconStyle::new(p.subtle)
            },
        );
    }
    search_resp.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            ready,
            l.t("Сменить сервер…", "Switch server…"),
        )
    });
    if ready && search_resp.clicked() {
        command = Some(TrayCommand::Action(Action::Server));
    }
    ui.add_space(4.0);
    let half_w = ((ui.available_width() - 6.0) * 0.5).floor().max(80.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (glyph, label, action) in [
            (Icon::Route, l.t("Маршрут", "Route"), Action::Route),
            (
                Icon::Plus,
                l.t("Исключение", "Exception"),
                Action::Exception,
            ),
        ] {
            let (rect, resp) = ui.allocate_exact_size(
                vec2(half_w, 30.0),
                if ready {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            if ui.is_rect_visible(rect) {
                let fill = if !ready {
                    p.field.linear_multiply(0.6)
                } else if resp.is_pointer_button_down_on() {
                    p.pressed
                } else if resp.hovered() {
                    p.hovered
                } else {
                    p.field
                };
                ui.painter().rect(
                    rect,
                    rt.radius,
                    fill,
                    Stroke::new(1_f32, p.line),
                    StrokeKind::Inside,
                );
                let fg = if ready { p.text } else { p.subtle };
                let inner = rect.shrink2(vec2(8.0, 0.0));
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(inner)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                child.spacing_mut().item_spacing.x = 6.0;
                child.centered_and_justified(|ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        c::glyph(ui, glyph, 13.5, fg);
                        ui.add(
                            egui::Label::new(
                                RichText::new(label)
                                    .font(medium(rt.caption_size - 0.5))
                                    .color(fg),
                            )
                            .truncate(),
                        );
                    });
                });
            }
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ready, label));
            if ready && resp.clicked() {
                command = Some(TrayCommand::Action(action));
            }
        }
    });

    command
}

fn render_footer(
    ui: &mut Ui,
    app: &App,
    p: Palette,
    rt: ThemeRuntime,
    blocked: bool,
) -> Option<TrayCommand> {
    let l = app.prefs.lang;
    let link = &app.store.link;
    let ready = !blocked && link.ready();
    let mut command = None;

    ui.add_space(6.0);
    c::rule(ui);
    ui.add_space(6.0);

    // Footer bar: Open Vaelis + Settings + Restart core + Quit (always pinned at bottom).
    let footer_w = ui.available_width();
    ui.allocate_ui_with_layout(
        vec2(footer_w, 30.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_width(footer_w);
            ui.spacing_mut().item_spacing.x = 4.0;
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(l.t("Открыть Vaelis", "Open Vaelis"))
                            .font(medium(rt.body_size - 0.5))
                            .color(p.text),
                    )
                    .frame(false)
                    .min_size(vec2(0.0, 30.0)),
                )
                .clicked()
            {
                command = Some(TrayCommand::Action(Action::Show));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(2.0);
                ui.spacing_mut().item_spacing.x = 4.0;
                if draw_utility_icon(
                    ui,
                    Icon::Quit,
                    l.t("Выйти", "Quit"),
                    link.phase != Phase::Closing,
                    true,
                ) {
                    command = Some(TrayCommand::Action(Action::Quit));
                }
                if draw_utility_icon(
                    ui,
                    Icon::Refresh,
                    l.t("Перезапустить ядро", "Restart core"),
                    ready || (!blocked && link.phase == Phase::Offline),
                    false,
                ) {
                    command = Some(TrayCommand::RestartCore);
                }
                if draw_utility_icon(ui, Icon::Settings, l.settings(), true, false) {
                    command = Some(TrayCommand::Action(Action::Settings));
                }
            });
        },
    );

    command
}

fn render_popup_panels(
    popup_ctx: &Context,
    app: &App,
    p: Palette,
    rt: ThemeRuntime,
    high_contrast: bool,
) -> (Option<TrayCommand>, f32) {
    let blocked = app.dialog.is_some() || app.quit_requested;
    let mut body_cmd = None;
    let mut footer_cmd = None;
    let inner = egui::CentralPanel::default()
        .frame(
            Frame::new()
                .fill(p.panel)
                .stroke(Stroke::new(1_f32, p.outline))
                .inner_margin(Margin::same(12))
                .corner_radius(CornerRadius::ZERO),
        )
        .show(popup_ctx, |ui| {
            let footer_h = egui::TopBottomPanel::bottom("tray-popup-footer")
                .show_separator_line(false)
                .frame(Frame::NONE)
                .show_inside(ui, |ui| {
                    let start = ui.cursor().top();
                    footer_cmd = render_footer(ui, app, p, rt, blocked);
                    ui.min_rect().bottom() - start
                })
                .inner;
            let body_h = egui::CentralPanel::default()
                .frame(Frame::NONE)
                .show_inside(ui, |ui| {
                    ui.set_clip_rect(ui.available_rect_before_wrap());
                    ui.set_width(ui.available_width());
                    let start = ui.cursor().top();
                    body_cmd = render_body(ui, app, p, rt, high_contrast);
                    ui.min_rect().bottom() - start
                })
                .inner;
            body_h + footer_h + 24.0
        })
        .inner;
    (body_cmd.or(footer_cmd), inner)
}

impl App {
    pub(super) fn show_tray_popup(&mut self, ctx: &Context) {
        if self.exiting {
            self.tray_popup.close();
            return;
        }
        let Some(anchor) = self.tray_popup.anchor else {
            return;
        };
        if self.tray_popup.stage == PopupStage::Closed {
            return;
        }
        let p = Palette::from_ctx(ctx);
        let rt = ThemeRuntime::get(ctx);
        let high_contrast =
            themes::builtin_theme(&self.prefs.theme_preset).is_some_and(|t| t.high_contrast);
        let monitor_size = ctx.input(|i| i.viewport().monitor_size);
        let ppp = ctx.pixels_per_point();
        let initial_size = self.tray_popup.size;
        let position = popup_position(anchor, initial_size, ppp, monitor_size);
        let measuring = self.tray_popup.stage == PopupStage::MeasuringHidden;
        // Keep `active` constant across MeasuringHidden -> Visible so egui never
        // destroys and recreates the native child viewport between frames.
        let builder = ViewportBuilder::default()
            .with_title(WINDOW_BRAND)
            .with_decorations(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_always_on_top()
            .with_drag_and_drop(false)
            .with_minimize_button(false)
            .with_maximize_button(false)
            .with_close_button(false)
            .with_visible(!measuring)
            .with_active(false)
            .with_inner_size(initial_size)
            .with_position(position);
        let mut cmd: Option<TrayCommand> = None;
        let max_height = monitor_size.map_or(MAX_HEIGHT, |m| {
            (m.y / ppp - 48.0).clamp(MIN_HEIGHT, MAX_HEIGHT)
        });
        let mut measured_height = initial_size.y;
        let mut popup_focused = None;
        let mut escape = false;
        let mut close_req = false;
        let request_focus = !measuring && !self.tray_popup.focus_requested;
        ctx.show_viewport_immediate(viewport_id(), builder, |popup_ctx, class| {
            if matches!(class, ViewportClass::Embedded) {
                return;
            }
            if request_focus {
                popup_ctx.send_viewport_cmd(ViewportCommand::Focus);
            }
            popup_focused = popup_ctx.input(|i| i.viewport().focused);
            escape = popup_ctx.input(|i| i.key_pressed(Key::Escape));
            close_req = popup_ctx.input(|i| i.viewport().close_requested());
            let (next_cmd, inner) = render_popup_panels(popup_ctx, self, p, rt, high_contrast);
            cmd = next_cmd;
            measured_height = inner.clamp(MIN_HEIGHT, max_height);
        });
        if (measured_height - self.tray_popup.size.y).abs() > 2.0 {
            self.tray_popup.size = vec2(POPUP_WIDTH, measured_height);
        }
        if measuring {
            self.tray_popup.stage = PopupStage::Visible;
            self.tray_popup.revealed_at = None;
            self.root_wake.request_root();
            return;
        }
        if request_focus {
            self.tray_popup.focus_requested = true;
            self.tray_popup.revealed_at = Some(Instant::now());
        }
        if popup_focused == Some(true) {
            self.tray_popup.saw_focus = true;
            self.tray_popup.focused_once = true;
        }
        let revealed_at = self.tray_popup.revealed_at.unwrap_or_else(Instant::now);
        let elapsed = Instant::now().saturating_duration_since(revealed_at);
        let lost_focus = (self.tray_popup.saw_focus && popup_focused == Some(false))
            || (!self.tray_popup.focused_once
                && popup_focused == Some(false)
                && elapsed >= Duration::from_millis(600));
        if escape || close_req || lost_focus {
            self.tray_popup.close();
            self.root_wake.request_root();
            return;
        }
        if !self.tray_popup.focused_once && elapsed < Duration::from_millis(600) {
            // Re-request on every unfocused pass so intervening immediate
            // repaints or coalescing cannot swallow the 600 ms fallback check.
            let wait = Duration::from_millis(620).saturating_sub(elapsed);
            ctx.request_repaint_after(wait);
        }
        let Some(cmd) = cmd else {
            return;
        };
        match cmd {
            TrayCommand::RestartCore => {
                self.tray_popup.close();
                self.show_window(ctx);
                if self.store.link.phase != Phase::Closing {
                    self.restart = Some(Restart::Core);
                    self.close(ctx);
                }
            }
            TrayCommand::Action(action) => {
                let keep_open = matches!(
                    action,
                    Action::Proxy | Action::Tun | Action::Dns | Action::Toggle
                ) && !self.store.link.running()
                    && self.store.link.phase != Phase::Offline;
                if !keep_open {
                    self.tray_popup.close();
                    self.root_wake.request_root();
                }
                self.action(ctx, action);
                if self.dialog.is_some() || self.quit_requested {
                    self.tray_popup.close();
                    self.root_wake.request_root();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn anchor(x: f64, y: f64, w: f64, h: f64) -> TrayAnchor {
        TrayAnchor {
            x,
            y,
            width: w,
            height: h,
            click_x: x + w * 0.5,
            click_y: y + h * 0.5,
        }
    }

    #[test]
    fn popup_position_anchors_above_bottom_taskbar_and_clamps() {
        let size = vec2(312.0, 400.0);
        // 1920x1080 @ 100%, tray icon near bottom-right corner.
        let pos = popup_position(
            anchor(1760.0, 1040.0, 24.0, 40.0),
            size,
            1.0,
            Some(vec2(1920.0, 1080.0)),
        );
        assert_eq!(pos.x, 1920.0 - 312.0 - EDGE_MARGIN);
        assert_eq!(pos.y, 1040.0 - 400.0 - EDGE_MARGIN);
    }

    #[test]
    fn popup_position_flips_below_top_taskbar_and_scales_with_dpi() {
        let size = vec2(312.0, 400.0);
        // 150% Windows scaling: physical 2400x60 -> logical 1600x40.
        let pos = popup_position(
            anchor(2100.0, 0.0, 36.0, 60.0),
            size,
            1.5,
            Some(vec2(1706.0, 960.0)),
        );
        assert_eq!(pos.y, 40.0 + EDGE_MARGIN);
        assert!(pos.x >= EDGE_MARGIN && pos.x + size.x <= 1706.0 - EDGE_MARGIN);
    }

    #[test]
    fn popup_position_handles_secondary_monitor_coordinates() {
        let size = vec2(312.0, 400.0);
        let pos = popup_position(
            anchor(-200.0, 1040.0, 24.0, 40.0),
            size,
            1.0,
            Some(vec2(1920.0, 1080.0)),
        );
        assert!(pos.x < 0.0);
        assert_eq!(pos.y, 1040.0 - 400.0 - EDGE_MARGIN);
    }

    #[test]
    fn toggle_opens_and_closes_after_debounce() {
        let mut popup = TrayPopup::default();
        assert!(!popup.is_open());
        popup.toggle(anchor(100.0, 100.0, 24.0, 24.0));
        assert!(popup.is_open());
        // Immediate second click inside debounce window keeps it open.
        popup.toggle(anchor(100.0, 100.0, 24.0, 24.0));
        assert!(popup.is_open());
        popup.opened_at = Instant::now() - Duration::from_millis(300);
        popup.toggle(anchor(100.0, 100.0, 24.0, 24.0));
        assert!(!popup.is_open());
    }

    #[test]
    fn render_body_shows_modes_sections_and_footer_across_themes() {
        let ctx = Context::default();
        let options = Options::parse(["--mock", "--no-save", "--no-tray"].map(Into::into)).unwrap();
        let mut app = App::new(
            &ctx,
            options,
            Rc::new(Cell::new(false)),
            platform::RootWake::fallback(&ctx),
        );
        let end = Instant::now() + Duration::from_secs(6);
        while app.store.catalog_version == 0 || !app.store.ready_settings || app.store.loading() {
            assert!(Instant::now() < end);
            app.pump(&ctx);
            std::thread::yield_now();
        }
        app.store.favorites.insert(7);
        app.tray_popup.open_at(anchor(1600.0, 1040.0, 24.0, 40.0));
        let mut text = String::new();
        for preset in ["obsidian-mono", "warm-paper", "high-contrast-light"] {
            app.prefs.theme_preset = preset.into();
            app.apply_theme_now(&ctx);
            let p = Palette::from_ctx(&ctx);
            let rt = ThemeRuntime::get(&ctx);
            let out = ctx.run(Default::default(), |ctx| {
                let _ = render_popup_panels(ctx, &app, p, rt, preset.starts_with("high-contrast"));
            });
            text = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some(t.galley.job.text.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n");
            assert!(text.contains("Vaelis"), "{preset}");
            assert!(text.contains("TUN"), "{preset}");
            assert!(text.contains("DNS"), "{preset}");
        }
        assert!(text.contains("Открыть Vaelis") || text.contains("Open Vaelis"));
    }

    #[test]
    fn tray_rect_fallback_uses_click_position() {
        let pos = popup_position(
            TrayAnchor {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
                click_x: 1000.0,
                click_y: 900.0,
            },
            vec2(312.0, 400.0),
            1.0,
            Some(vec2(1920.0, 1080.0)),
        );
        assert_eq!(pos.x, (1000.0 - 156.0_f32).round());
        assert_eq!(pos.y, 900.0 - 400.0 - EDGE_MARGIN);
    }

    #[test]
    fn tray_popup_keeps_quit_and_restart_footer_visible_when_height_clamped() {
        let ctx = Context::default();
        let options = Options::parse(["--mock", "--no-save", "--no-tray"].map(Into::into)).unwrap();
        let mut app = App::new(
            &ctx,
            options,
            Rc::new(Cell::new(false)),
            platform::RootWake::fallback(&ctx),
        );
        let end = Instant::now() + Duration::from_secs(6);
        while app.store.catalog_version == 0 || !app.store.ready_settings || app.store.loading() {
            assert!(Instant::now() < end);
            app.pump(&ctx);
            std::thread::yield_now();
        }
        let ids: Vec<Id> = app
            .store
            .profiles
            .iter()
            .filter(|p| p.protocol != "autoselector")
            .take(6)
            .map(|p| p.id)
            .collect();
        for id in &ids {
            app.store.favorites.insert(*id);
        }
        app.store.recent_profile_ids = ids;
        app.prefs.font_scale = 130;
        app.apply_theme_now(&ctx);
        let p = Palette::from_ctx(&ctx);
        let rt = ThemeRuntime::get(&ctx);
        let clamped_h = 490.0_f32;
        let out = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    Pos2::ZERO,
                    vec2(POPUP_WIDTH, clamped_h),
                )),
                ..Default::default()
            },
            |ctx| {
                let _ = render_popup_panels(ctx, &app, p, rt, false);
            },
        );
        let open_item = out.shapes.iter().find_map(|item| {
            if let egui::Shape::Text(t) = &item.shape
                && (t.galley.text() == "Открыть Vaelis" || t.galley.text() == "Open Vaelis")
            {
                Some((
                    t.pos,
                    Rect::from_min_size(t.pos, t.galley.size()),
                    item.clip_rect,
                ))
            } else {
                None
            }
        });
        let (pos, rect, clip) = open_item.expect("footer Open Vaelis button must be rendered");
        assert!(rect.bottom() <= clamped_h + 1.0 && clip.bottom() >= rect.center().y);
        assert!(pos.y >= clamped_h - 60.0);
        // Restart core and Quit framed icon pills sit on the same footer band at the right edge.
        let right_pills = out
            .shapes
            .iter()
            .filter(|item| {
                matches!(&item.shape, egui::Shape::Rect(r)
                    if (r.rect.width() - 30.0).abs() < 1.0
                        && (r.rect.height() - 30.0).abs() < 1.0
                        && r.rect.left() > POPUP_WIDTH * 0.5
                        && r.rect.center().y >= clamped_h - 56.0
                        && r.rect.bottom() <= clamped_h)
            })
            .count();
        assert!(
            right_pills >= 3,
            "expected Settings, Restart core, and Quit buttons visible in clamped footer, found {right_pills}"
        );
    }
}
