use super::*;
use crate::{
    design::{
        icons::{self, Icon, IconStyle},
        themes::{ThemeRuntime, high_contrast_palette},
    },
    model::Rate,
};
use std::time::Duration;

struct HomeMetrics {
    compact: bool,
    hero_h: f32,
    card_gap: f32,
    card_padding_x: i8,
    server_padding_top: i8,
    server_padding_bottom: i8,
    heading_row_h: f32,
    heading_to_identity: f32,
    identity_to_actions: f32,
    action_h: f32,
    action_gap: f32,
    actions_to_divider: f32,
    divider_to_route: f32,
    route_h: f32,
    mode_padding_y: i8,
    mode_h: f32,
    mode_to_exception: f32,
    exception_h: f32,
    exception_to_speedtest: f32,
    speedtest_to_next: f32,
}

impl HomeMetrics {
    fn from_viewport(width: f32, height: f32, rt: ThemeRuntime) -> Self {
        let compact = height < 577. || width < 480.;
        if compact {
            Self {
                compact: true,
                hero_h: 58_f32.max(46. * rt.scale.max(0.95) + 8.),
                card_gap: 12.,
                card_padding_x: 16,
                server_padding_top: 14,
                server_padding_bottom: 8,
                heading_row_h: 18_f32.max(rt.label_size + 4.),
                heading_to_identity: 4.,
                identity_to_actions: 10.,
                action_h: 34_f32.max(rt.control),
                action_gap: 8.,
                actions_to_divider: 10.,
                divider_to_route: 6.,
                route_h: 36_f32.max(rt.control),
                mode_padding_y: 6,
                mode_h: 44_f32.max(rt.control),
                mode_to_exception: 6.,
                exception_h: 36_f32.max(rt.control),
                exception_to_speedtest: 12.,
                speedtest_to_next: 16.,
            }
        } else {
            Self {
                compact: false,
                hero_h: 68_f32.max(46. * rt.scale.max(0.95) + 12.),
                card_gap: 16.,
                card_padding_x: 20,
                server_padding_top: 18,
                server_padding_bottom: 10,
                heading_row_h: 20_f32.max(rt.label_size + 4.),
                heading_to_identity: 6.,
                identity_to_actions: 14.,
                action_h: 36_f32.max(rt.control),
                action_gap: 10.,
                actions_to_divider: 14.,
                divider_to_route: 8.,
                route_h: 40_f32.max(rt.control),
                mode_padding_y: 8,
                mode_h: 48_f32.max(rt.control),
                mode_to_exception: 8.,
                exception_h: 40_f32.max(rt.control),
                exception_to_speedtest: 16.,
                speedtest_to_next: 20.,
            }
        }
    }
}

#[derive(Clone, Copy)]
enum HeroAction {
    Reconnect,
    Recover,
    Toggle,
}

fn snap_px(ctx: &Context, value: f32) -> f32 {
    let ppp = ctx.pixels_per_point().max(1.);
    (value * ppp).round() / ppp
}

fn hero_text_origin_y(galley: &egui::Galley, center_y: f32) -> f32 {
    let ink = galley.mesh_bounds;
    if ink.is_finite() && ink.height() > 0. {
        center_y - ink.center().y
    } else {
        center_y - galley.size().y * 0.5
    }
}

fn block_ink_bounds(galley: &egui::Galley, y_offset: f32) -> Rect {
    let ink = galley.mesh_bounds;
    if ink.is_finite() && ink.height() > 0. {
        ink.translate(vec2(0., y_offset))
    } else {
        Rect::from_min_size(pos2(0., y_offset), galley.size())
    }
}

impl App {
    pub(super) fn home(&mut self, ui: &mut Ui) {
        let width = ui.available_width();
        let height = ui.available_height();
        let l = self.prefs.lang;
        let p = Palette::get(ui);
        let rt = ThemeRuntime::get(ui.ctx());
        let hc = high_contrast_palette(&p);
        let metrics = HomeMetrics::from_viewport(width, height, rt);
        let link = &self.store.link;
        let running = link.running();
        let phase = link.phase;
        let recovery = link.runtime.recovery_pending;
        let unavailable = recovery || phase == Phase::Offline;
        let ready = link.ready() && !recovery;
        let has_profile = link.current().is_some();
        let current = self.store.current();
        let speed_id = current.filter(|p| !self.store.is_archived(p)).map(|p| p.id);
        let selector = current
            .filter(|p| p.protocol == "autoselector")
            .map(|p| p.id);
        let server = current.map(|profile| {
            (
                profile.label(l),
                l.latency(profile.latency, profile.unavailable),
                profile.latency.is_some() && !profile.unavailable,
                self.store.group(profile.group).map(|g| g.name.clone()),
            )
        });
        let route = link
            .desired
            .route_id
            .and_then(|id| self.store.route(id))
            .map(|r| r.name.clone())
            .unwrap_or_else(|| l.t("По умолчанию", "Default").into());
        let exit = current
            .and_then(|profile| self.store.test_results.get(&profile.id))
            .filter(|result| result.error.is_none())
            .and_then(|result| result.exit_ip.as_deref())
            .map(mask_exit);
        c::vertical_scroll()
            .id_salt("home")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let bottom = ui.cursor().top() + height;
                self.home_hero(ui, &metrics, hc);
                ui.add_space(metrics.card_gap);
                if unavailable {
                    if let Some(issue) = self.store.issue
                        && !matches!(issue, Issue::Recovery | Issue::Offline)
                    {
                        c::secondary(ui, l.error(issue));
                        ui.add_space(8.);
                    }
                    c::rule(ui);
                    ui.add_space(8.);
                    if c::plain(ui, l.t("Открыть журнал", "Open log"), Some(Icon::Log)).clicked()
                    {
                        self.activity.tab = activity::Tab::Logs;
                        self.go(Page::Activity);
                    }
                    return;
                }
                if !has_profile && phase == Phase::Idle && self.store.catalog_version > 0 {
                    self.first_profile(ui);
                    return;
                }
                ui.add_enabled_ui(ready, |ui| {
                    c::surface_with_margin(
                        ui,
                        Margin {
                            left: metrics.card_padding_x,
                            right: metrics.card_padding_x,
                            top: metrics.server_padding_top,
                            bottom: metrics.server_padding_bottom,
                        },
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 0.;
                            let heading = if phase == Phase::Online {
                                l.t("Подключён", "Connected")
                            } else {
                                l.t("План", "Plan")
                            };
                            c::line(ui, metrics.heading_row_h, |ui| {
                                ui.label(
                                    RichText::new(heading)
                                        .font(medium(rt.label_size))
                                        .color(p.subtle),
                                );
                                if let Some((_, latency, has_ping, _)) = &server {
                                    c::trailing(ui, |ui| {
                                        let fg = if *has_ping { p.text } else { p.subtle };
                                        let frame_resp = Frame::new()
                                            .fill(p.field)
                                            .stroke(Stroke::new(1_f32, p.line))
                                            .corner_radius(8)
                                            .inner_margin(Margin::symmetric(10, 3))
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 5.;
                                                    c::glyph(ui, Icon::Latency, 13., fg);
                                                    ui.label(
                                                        RichText::new(latency)
                                                            .font(medium(rt.caption_size))
                                                            .color(fg),
                                                    );
                                                });
                                            })
                                            .response;
                                        frame_resp.widget_info(|| {
                                            egui::WidgetInfo::labeled(
                                                egui::WidgetType::Label,
                                                ui.is_enabled(),
                                                format!(
                                                    "{}: {latency}",
                                                    l.t("Задержка", "Latency")
                                                ),
                                            )
                                        });
                                    });
                                }
                            });
                            if let Some((label, _, _, group)) = &server {
                                ui.add_space(metrics.heading_to_identity);
                                ui.scope(|ui| {
                                    ui.spacing_mut().item_spacing.y = rt.item_gap[1];
                                    c::home_server_identity(ui, label, l, group.as_deref(), hc);
                                });
                            }
                            ui.add_space(metrics.identity_to_actions);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing =
                                    vec2(metrics.action_gap, metrics.action_gap);
                                if c::button_sized(
                                    ui,
                                    l.t("Сменить сервер", "Change server"),
                                    Some(Icon::SwitchServer),
                                    c::Kind::Default,
                                    vec2(0., metrics.action_h),
                                    13.,
                                    rt.body_size,
                                    16.,
                                    8.,
                                    Some(11),
                                    None,
                                )
                                .clicked()
                                {
                                    if has_profile {
                                        self.show(Dialog::Server(Box::default()));
                                    } else {
                                        self.go(Page::Profiles);
                                    }
                                }
                                if let Some(id) = speed_id
                                    && c::button_sized(
                                        ui,
                                        l.t("Спидтест", "Speed test"),
                                        Some(Icon::SpeedGauge),
                                        c::Kind::Default,
                                        vec2(0., metrics.action_h),
                                        13.,
                                        rt.body_size,
                                        16.,
                                        8.,
                                        Some(11),
                                        None,
                                    )
                                    .clicked()
                                {
                                    self.start_speedtest(id, true);
                                }
                            });
                            if let Some(address) = &exit {
                                ui.add_space(8.);
                                c::caption(
                                    ui,
                                    format!(
                                        "{} · {address}",
                                        l.t(
                                            "Выход · По последней проверке профиля",
                                            "Exit · Last profile check"
                                        )
                                    ),
                                );
                            }
                            ui.add_space(metrics.actions_to_divider);
                            c::rule(ui);
                            ui.add_space(metrics.divider_to_route);
                            if c::action_row_sized(
                                ui,
                                Icon::Route,
                                l.route(),
                                &route,
                                metrics.route_h,
                            )
                            .clicked()
                            {
                                self.show(Dialog::Route(Box::default()));
                            }
                        },
                    );
                    ui.add_space(metrics.card_gap);
                    let modes = self.current_plan();
                    let caps = &self.store.capabilities;
                    let rows = [
                        (
                            Action::Proxy,
                            Icon::Proxy,
                            modes.system_proxy,
                            caps.system_proxy && self.store.settings.mixed_enabled,
                            l.t(
                                "Прокси Windows для совместимых приложений. При включённом TUN обычно не нужен",
                                "Windows proxy for supported apps. Usually unnecessary when TUN is on",
                            ),
                        ),
                        (
                            Action::Tun,
                            Icon::Tunnel,
                            modes.tun,
                            caps.privileged,
                            l.t(
                                "Весь интернет-трафик компьютера, включая браузеры",
                                "All computer internet traffic, including browsers",
                            ),
                        ),
                    ];
                    c::surface_with_margin(
                        ui,
                        Margin::symmetric(metrics.card_padding_x, metrics.mode_padding_y),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 0.;
                            for (i, (action, symbol, mut on, enabled, hint)) in
                                rows.into_iter().enumerate()
                            {
                                if i > 0 {
                                    c::rule(ui);
                                }
                                let narrow = ui.available_width() < 470.;
                                let status_text = if enabled && ready {
                                    if running {
                                        if on {
                                            l.t(
                                                "Вкл. · смена с перезапуском",
                                                "On · restart to change",
                                            )
                                        } else {
                                            l.t(
                                                "Выкл. · смена с перезапуском",
                                                "Off · restart to change",
                                            )
                                        }
                                    } else if on {
                                        l.t("Включится при запуске", "On at startup")
                                    } else {
                                        l.t("Выкл. при запуске", "Off at startup")
                                    }
                                } else if action == Action::Tun {
                                    l.t(
                                        "Нужны права администратора",
                                        "Requires administrator access",
                                    )
                                } else if action == Action::Proxy
                                    && !self.store.settings.mixed_enabled
                                {
                                    l.t("Включите локальный прокси", "Enable local proxy")
                                } else {
                                    l.t("Недоступно", "Unavailable")
                                };
                                let needs_admin_btn = !enabled
                                    && action == Action::Tun
                                    && !self.backend.demo()
                                    && cfg!(windows);
                                let row_h = if narrow {
                                    metrics.mode_h.max(36. * rt.scale)
                                } else {
                                    metrics.mode_h
                                };
                                c::line(ui, row_h, |ui| {
                                    ui.spacing_mut().item_spacing.x = 0.;
                                    c::glyph_styled(
                                        ui,
                                        symbol,
                                        20.,
                                        IconStyle {
                                            active: enabled && on,
                                            high_contrast: hc,
                                            ..IconStyle::new(if enabled && on {
                                                p.tint
                                            } else {
                                                p.subtle
                                            })
                                        },
                                        rt.scale,
                                    );
                                    ui.add_space(10.);
                                    ui.label(RichText::new(action.label(l)).size(rt.label_size))
                                        .on_hover_text(hint);
                                    ui.add_space(4.);
                                    mode_info(ui, action, l);
                                    c::trailing(ui, |ui| {
                                        ui.spacing_mut().item_spacing.x = rt.item_gap[0];
                                        ui.add_enabled_ui(enabled, |ui| {
                                            if c::toggle(ui, action.label(l), &mut on)
                                                .on_hover_text(hint)
                                                .changed()
                                            {
                                                self.action(ui.ctx(), action);
                                            }
                                        });
                                        if !narrow {
                                            if needs_admin_btn
                                                && c::plain(
                                                    ui,
                                                    l.t(
                                                        "Запустить от администратора",
                                                        "Relaunch as administrator",
                                                    ),
                                                    Some(Icon::ShieldCheck),
                                                )
                                                .clicked()
                                            {
                                                self.request_elevation(ui.ctx());
                                            }
                                            c::caption(ui, status_text);
                                        }
                                    });
                                });
                                if narrow {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.add_space(30. * rt.scale);
                                        ui.spacing_mut().item_spacing = vec2(8., 4.);
                                        c::caption(ui, status_text);
                                        if needs_admin_btn
                                            && c::plain(
                                                ui,
                                                l.t(
                                                    "Запустить от администратора",
                                                    "Relaunch as administrator",
                                                ),
                                                Some(Icon::ShieldCheck),
                                            )
                                            .clicked()
                                        {
                                            self.request_elevation(ui.ctx());
                                        }
                                    });
                                    ui.add_space(6.);
                                }
                            }
                        },
                    );
                    ui.add_space(metrics.mode_to_exception);
                    c::line(ui, metrics.exception_h, |ui| {
                        if c::button_sized(
                            ui,
                            l.exception(),
                            Some(Icon::Plus),
                            c::Kind::Quiet,
                            vec2(0., metrics.exception_h),
                            12.,
                            rt.body_size,
                            16.,
                            8.,
                            None,
                            None,
                        )
                        .clicked()
                        {
                            self.action(ui.ctx(), Action::Exception);
                        }
                        if let Some(id) = selector {
                            c::trailing(ui, |ui| {
                                if c::quiet(ui, l.t("Автовыбор · участники", "Auto · members"))
                                    .clicked()
                                {
                                    self.show_selector(id);
                                }
                            });
                        }
                    });
                    if self.speed_ui.visible {
                        ui.add_space(metrics.exception_to_speedtest);
                        self.speedtest_card(ui);
                    }
                });
                ui.add_space(if self.speed_ui.visible {
                    metrics.speedtest_to_next
                } else {
                    metrics.card_gap
                });
                if phase == Phase::Idle && !self.store.rates.iter().any(|r| r.down > 0 || r.up > 0)
                {
                    self.quick_access(ui);
                } else {
                    self.traffic(ui, bottom);
                }
            });
    }

    fn home_hero(&mut self, ui: &mut Ui, metrics: &HomeMetrics, hc: bool) {
        let l = self.prefs.lang;
        let p = Palette::get(ui);
        let rt = ThemeRuntime::get(ui.ctx());
        let link = &self.store.link;
        let running = link.running();
        let phase = link.phase;
        let recovery = link.runtime.recovery_pending;
        let ready = link.ready() && !recovery;
        let has_profile = link.current().is_some();

        let (fg, bg, orb_icon, anim_phase) = match phase {
            _ if recovery => (p.warning, p.panel, Icon::Warning, 0.),
            Phase::Online => (p.positive, p.positive_bg, Icon::Connected, 0.),
            Phase::Offline => (p.error, p.panel, Icon::Warning, 0.),
            Phase::Idle => (p.subtle, p.panel, Icon::Power, 0.),
            _ => {
                let anim = if self.prefs.reduce_motion {
                    0.
                } else {
                    (ui.input(|i| i.time) * 0.9).fract() as f32
                };
                (p.tint, p.selected, Icon::Connecting, anim)
            }
        };

        let title = if recovery && phase != Phase::Recovering {
            l.t("Сеть не восстановлена", "Network recovery pending")
        } else {
            l.phase(phase)
        };
        let duration = if !recovery && phase == Phase::Online {
            link.runtime
                .started_at
                .map(|t| i18n::duration(dto::now().saturating_sub(t)))
        } else {
            None
        };
        let subtitle: String = match phase {
            _ if recovery => l
                .t(
                    "Восстановите параметры сети перед подключением",
                    "Restore network settings before connecting",
                )
                .into(),
            Phase::Idle if !has_profile => l
                .t(
                    "Добавьте профиль для первого подключения",
                    "Add a profile to connect",
                )
                .into(),
            Phase::Idle if !self.store.settings.mixed_enabled => l
                .t("Локальный прокси выключен", "Local proxy disabled")
                .into(),
            Phase::Offline => l
                .t("Состояние сети неизвестно", "Network status unknown")
                .into(),
            _ => String::new(),
        };

        let (btn_label, btn_icon, primary_style, btn_enabled, action_kind) =
            if phase == Phase::Offline {
                (
                    l.t("Повторить", "Retry"),
                    Icon::Refresh,
                    true,
                    true,
                    HeroAction::Reconnect,
                )
            } else if recovery {
                (
                    l.t("Восстановить сеть", "Restore network"),
                    Icon::Refresh,
                    true,
                    phase != Phase::Recovering,
                    HeroAction::Recover,
                )
            } else if !ready {
                (
                    l.phase(phase),
                    Icon::Connecting,
                    false,
                    false,
                    HeroAction::Toggle,
                )
            } else if running {
                (
                    l.t("Отключиться", "Disconnect"),
                    Icon::Power,
                    false,
                    true,
                    HeroAction::Toggle,
                )
            } else if !has_profile && phase == Phase::Idle {
                (
                    l.t("Импорт", "Import"),
                    Icon::Import,
                    true,
                    true,
                    HeroAction::Toggle,
                )
            } else {
                (
                    l.t("Подключиться", "Connect"),
                    Icon::Power,
                    true,
                    true,
                    HeroAction::Toggle,
                )
            };

        let (btn_min_w, btn_h, btn_pad_x, btn_font_base, btn_icon_base, btn_gap) =
            if metrics.compact {
                (156., 42., 16., 15., 20., 8.)
            } else {
                (176., 46., 20., 16., 21., 9.)
            };
        let btn_galley =
            ui.painter()
                .layout_no_wrap(btn_label.into(), medium(btn_font_base * rt.scale), p.text);
        let est_btn_w = (btn_galley.size().x.ceil()
            + btn_pad_x * 2.
            + (btn_icon_base * rt.scale).round()
            + btn_gap * rt.scale)
            .max((btn_min_w * rt.scale.max(0.95)).round());
        let avail_w = ui.available_width();
        let orb_d = 46.;
        let orb_gap = 14.;
        let stacked_button = avail_w < est_btn_w + orb_d + orb_gap + 120.;
        let text_budget = if stacked_button {
            (avail_w - orb_d - orb_gap).max(80.)
        } else {
            (avail_w - est_btn_w - orb_d - orb_gap - 14.).max(80.)
        };

        let title_font = medium(rt.title_size);
        let timer_font = egui::FontId::monospace(14.5 * rt.scale);
        let sub_font = body(rt.body_size);
        let single_title =
            ui.painter()
                .layout_no_wrap(title.to_owned(), title_font.clone(), p.text);
        let timer_reserve_w = ui
            .painter()
            .layout_no_wrap("00:00:00".into(), timer_font.clone(), p.subtle)
            .size()
            .x
            .ceil();
        let timer_galley = duration.as_ref().map(|dur| {
            ui.painter()
                .layout_no_wrap(dur.clone(), timer_font, p.subtle)
        });
        let single_inline_w = single_title.size().x
            + if timer_galley.is_some() {
                12. + timer_reserve_w
            } else {
                0.
            };
        let use_single_line = subtitle.is_empty() && single_inline_w <= text_budget;

        let line1 = if use_single_line {
            single_title
        } else {
            ui.painter()
                .layout(title.to_owned(), title_font, p.text, text_budget)
        };
        let line2_text = if !subtitle.is_empty() {
            Some(subtitle.as_str())
        } else if !use_single_line {
            duration.as_deref()
        } else {
            None
        };
        let line2 = line2_text.map(|txt| {
            ui.painter()
                .layout(txt.to_owned(), sub_font, p.subtle, text_budget)
        });

        let block_h = if use_single_line {
            line1.size().y.max(orb_d)
        } else if let Some(ref g2) = line2 {
            (line1.size().y + 3. + g2.size().y).max(orb_d)
        } else {
            line1.size().y.max(orb_d)
        };
        let row_h = metrics.hero_h.max(block_h + 6.).max(if stacked_button {
            0.
        } else {
            btn_h * rt.scale.max(0.95)
        });

        let mut clicked = false;
        let paint_status = |ui: &mut Ui, status_rect: Rect| {
            let cy = snap_px(ui.ctx(), status_rect.center().y);
            let orb_cx = snap_px(ui.ctx(), status_rect.left() + orb_d * 0.5);
            let orb_center = pos2(orb_cx, cy);
            if orb_icon == Icon::Connecting
                && !self.prefs.reduce_motion
                && ui.is_rect_visible(status_rect)
            {
                ui.ctx().request_repaint_after(Duration::from_millis(16));
            }
            ui.painter().circle_filled(orb_center, orb_d * 0.5, bg);
            icons::paint(
                ui.painter(),
                Rect::from_center_size(orb_center, Vec2::splat(26.)),
                orb_icon,
                IconStyle {
                    active: orb_icon == Icon::Connected,
                    high_contrast: hc,
                    anim_phase,
                    ..IconStyle::new(fg)
                },
            );
            let text_x = snap_px(ui.ctx(), orb_center.x + orb_d * 0.5 + orb_gap);
            if use_single_line {
                let title_y = snap_px(ui.ctx(), hero_text_origin_y(&line1, cy));
                let title_w = line1.size().x;
                ui.painter().galley(pos2(text_x, title_y), line1, p.text);
                if let Some(tg) = timer_galley {
                    let timer_y = snap_px(ui.ctx(), hero_text_origin_y(&tg, cy));
                    let timer_x = snap_px(ui.ctx(), text_x + title_w + 12.);
                    ui.painter().galley(pos2(timer_x, timer_y), tg, p.subtle);
                }
            } else if let Some(g2) = line2 {
                let l2_offset = line1.size().y + 3.;
                let union_ink =
                    block_ink_bounds(&line1, 0.).union(block_ink_bounds(&g2, l2_offset));
                let top_y = snap_px(ui.ctx(), cy - union_ink.center().y);
                let l2_y = snap_px(ui.ctx(), top_y + l2_offset);
                ui.painter().galley(pos2(text_x, top_y), line1, p.text);
                ui.painter().galley(pos2(text_x, l2_y), g2, p.subtle);
            } else {
                let title_y = snap_px(ui.ctx(), hero_text_origin_y(&line1, cy));
                ui.painter().galley(pos2(text_x, title_y), line1, p.text);
            }
        };

        if stacked_button {
            let (status_rect, _) = ui.allocate_exact_size(vec2(avail_w, row_h), Sense::hover());
            paint_status(ui, status_rect);
            ui.add_space(10.);
            clicked = ui
                .add_enabled_ui(btn_enabled, |ui| {
                    c::hero_action(ui, btn_label, btn_icon, primary_style, metrics.compact)
                })
                .inner
                .clicked();
        } else {
            ui.allocate_ui_with_layout(
                vec2(avail_w, row_h),
                Layout::left_to_right(Align::Center),
                |ui| {
                    let status_w = (avail_w - est_btn_w - 12.).max(orb_d + orb_gap + 40.);
                    let (status_rect, _) =
                        ui.allocate_exact_size(vec2(status_w, row_h), Sense::hover());
                    paint_status(ui, status_rect);
                    c::trailing(ui, |ui| {
                        clicked = ui
                            .add_enabled_ui(btn_enabled, |ui| {
                                c::hero_action(
                                    ui,
                                    btn_label,
                                    btn_icon,
                                    primary_style,
                                    metrics.compact,
                                )
                            })
                            .inner
                            .clicked();
                    });
                },
            );
        }

        if clicked {
            match action_kind {
                HeroAction::Reconnect => self.reconnect(ui.ctx()),
                HeroAction::Recover => {
                    self.store.recover();
                    self.store.issue = None;
                }
                HeroAction::Toggle => self.toggle(ui.ctx()),
            }
        }
    }

    fn quick_access(&mut self, ui: &mut Ui) {
        let l = self.prefs.lang;
        let mut target = None;
        c::section(ui, l.t("Быстрый доступ", "Quick access"));
        c::surface(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if c::plain(ui, l.t("Все серверы", "All servers"), Some(Icon::Profiles)).clicked()
                {
                    target = Some(crate::search::Filter::default());
                }
                for group in self
                    .store
                    .groups
                    .iter()
                    .filter(|g| g.subscribed && !g.archived)
                    .take(3)
                {
                    let title = format!("{} · {}", group.name, l.profiles(group.count as usize));
                    if c::plain(ui, &title, Some(Icon::Subscription)).clicked() {
                        target = Some(crate::search::Filter {
                            group: Some(group.id),
                            ..Default::default()
                        });
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                for profile in self
                    .store
                    .favorites
                    .iter()
                    .filter_map(|id| self.store.profile(*id))
                    .filter(|p| self.store.group(p.group).is_some_and(|g| !g.archived))
                    .take(3)
                {
                    if c::plain(ui, &profile.label(l).short_label, Some(Icon::Star)).clicked() {
                        target = Some(crate::search::Filter {
                            group: Some(profile.group),
                            favorites: true,
                            text: profile.label(l).short_label,
                            ..Default::default()
                        });
                    }
                }
            });
        });
        if let Some(filter) = target {
            self.catalog.filter = filter;
            self.catalog.selection.clear();
            self.go(Page::Profiles);
        }
    }

    fn first_profile(&mut self, ui: &mut Ui) {
        let l = self.prefs.lang;
        c::surface(ui, |ui| {
            if c::primary(
                ui,
                l.t("Добавить подписку", "Add subscription"),
                Some(Icon::Subscription),
            )
            .clicked()
            {
                self.new_group(Some(dto::Secret::default()));
            }
            c::secondary(
                ui,
                l.t(
                    "Не публикуйте ссылку подписки. Она может содержать ключ доступа.",
                    "Keep the subscription link private. It may contain an access key.",
                ),
            );
            c::rule(ui);
            if c::action_row(
                ui,
                Icon::Clipboard,
                l.t("Вставить из буфера", "Paste from clipboard"),
                l.t("Ссылка или конфигурация", "Link or configuration"),
            )
            .clicked()
            {
                self.paste(Destination::Auto);
            }
            c::rule(ui);
            if c::action_row(
                ui,
                Icon::FolderOpen,
                l.t("Открыть файл", "Open file"),
                l.t("Профили или QR-код", "Profiles or QR code"),
            )
            .clicked()
            {
                self.file(ui.ctx(), FileJob::Read(None, Destination::Auto));
            }
            c::rule(ui);
            if c::action_row(
                ui,
                Icon::Edit,
                l.t("Создать вручную", "Create manually"),
                l.t("Адрес и протокол", "Host and protocol"),
            )
            .clicked()
            {
                self.new_profile();
            }
        });
        ui.add_space(6.);
        c::secondary(
            ui,
            l.t(
                "Файл можно перетащить в окно. Перед добавлением вы увидите список профилей.",
                "You can also drop a file here. Review the list of profiles before adding them.",
            ),
        );
    }

    fn traffic(&self, ui: &mut Ui, bottom: f32) {
        let l = self.prefs.lang;
        let p = Palette::get(ui);
        let show = self.store.settings.stats;
        let running = self.store.link.running();
        c::line(ui, 28., |ui| {
            c::section(ui, l.t("Трафик", "Traffic"));
            c::trailing(ui, |ui| {
                if show {
                    c::caption(ui, l.t("Последняя минута", "Last minute"));
                }
            });
        });
        if !show {
            c::secondary(
                ui,
                l.t(
                    "Сбор статистики выключен в настройках ядра.",
                    "Traffic statistics are off in core settings.",
                ),
            );
            return;
        }
        let stale = self.store.stats_stale();
        let latest = if stale {
            Default::default()
        } else {
            self.store.rates.back().copied().unwrap_or_default()
        };
        if stale {
            c::caption(
                ui,
                l.t(
                    "Данные о трафике давно не обновлялись.",
                    "Traffic telemetry has not updated recently.",
                ),
            );
        }
        let totals = self.store.stats.totals;
        ui.columns(2, |columns| {
            for (ui, (label, symbol, color, rate, total)) in columns.iter_mut().zip([
                (
                    l.t("Приём", "Download"),
                    Icon::TrafficDown,
                    p.down,
                    latest.down,
                    totals.down,
                ),
                (
                    l.t("Отдача", "Upload"),
                    Icon::TrafficUp,
                    p.up,
                    latest.up,
                    totals.up,
                ),
            ]) {
                c::line(ui, 38., |ui| {
                    c::glyph(ui, symbol, 17., color);
                    c::secondary(ui, label);
                    ui.label(
                        RichText::new(l.speed(rate))
                            .font(medium(size::SECTION))
                            .color(color),
                    );
                    if ui.available_width() > 85. {
                        c::caption(ui, format!("{} {}", l.t("всего", "total"), l.bytes(total)))
                            .on_hover_text(l.t("Всего за сеанс", "Session total"));
                    }
                });
            }
        });
        if self.prefs.show_speed_graph {
            let height = (bottom - ui.cursor().top() - 5.).clamp(136., 240.);
            graph(ui, &self.store.rates, l, height, running);
        }
    }
}

/// A shared linear scale keeps the two directions comparable. Long breaks in
/// observation (e.g. time spent in the tray) are gaps, never interpolated.
fn graph(
    ui: &mut Ui,
    points: &std::collections::VecDeque<Rate>,
    l: Lang,
    height: f32,
    running: bool,
) {
    let p = Palette::get(ui);
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let plot = Rect::from_min_max(rect.min + vec2(1., 10.), rect.max - vec2(1., 21.));
    let painter = ui.painter();
    let last = points.back().map(|s| s.at).unwrap_or_default();
    let visible = points.iter().filter(|s| s.at > last - 60);
    let peak = visible
        .clone()
        .map(|s| s.down.max(s.up))
        .max()
        .unwrap_or_default()
        .max(1);
    let scale = peak as f32 * 1.1;
    let x = |t: i64| plot.right() - (last - t) as f32 * plot.width() / 59.;
    let y = |n: u64| plot.bottom() - plot.height() * n as f32 / scale;
    let tick = body(size::CAPTION);
    for i in 0..=4 {
        let y = plot.bottom() - i as f32 * plot.height() / 4.;
        painter.hline(
            plot.x_range(),
            y,
            Stroke::new(
                1_f32,
                if i == 0 {
                    p.line
                } else {
                    p.line.gamma_multiply(0.65)
                },
            ),
        );
    }
    for (v, align, text) in [
        (plot.left(), Align2::LEFT_BOTTOM, l.t("60 с", "60s")),
        (plot.center().x, Align2::CENTER_BOTTOM, l.t("30 с", "30s")),
        (plot.right(), Align2::RIGHT_BOTTOM, l.t("Сейчас", "Now")),
    ] {
        painter.text(pos2(v, rect.bottom()), align, text, tick.clone(), p.subtle);
    }
    if points.is_empty() {
        let msg = if running {
            l.t("Ожидание данных…", "Waiting for traffic…")
        } else {
            l.t("Нет активного подключения", "No active connection")
        };
        let galley = painter.layout_no_wrap(msg.into(), body(size::BODY), p.subtle);
        let text = Rect::from_center_size(plot.center(), galley.size());
        painter.rect_filled(text.expand2(vec2(12., 1.)), 2, p.canvas);
        painter.galley(text.min, galley, p.subtle);
        return;
    }
    let mut previous: Option<Rate> = None;
    for s in visible.clone() {
        if let Some(a) = previous
            && s.at - a.at <= 2
        {
            painter.line_segment(
                [pos2(x(a.at), y(a.down)), pos2(x(s.at), y(s.down))],
                Stroke::new(2_f32, p.down),
            );
            painter.extend(egui::Shape::dashed_line(
                &[pos2(x(a.at), y(a.up)), pos2(x(s.at), y(s.up))],
                Stroke::new(2_f32, p.up),
                4.,
                3.,
            ));
        }
        previous = Some(*s);
    }
    let hover = r.hover_pos().and_then(|mouse| {
        visible
            .min_by_key(|s| (x(s.at) - mouse.x).abs() as i32)
            .filter(|s| (x(s.at) - mouse.x).abs() <= plot.width() / 59.)
    });
    if let Some(point) = hover.or(points.back()) {
        let x = x(point.at).clamp(plot.left() + 3., plot.right() - 3.);
        if hover.is_some() {
            painter.vline(x, plot.y_range(), Stroke::new(1_f32, p.subtle));
        }
        for (n, color) in [(point.down, p.down), (point.up, p.up)] {
            painter.circle(pos2(x, y(n)), 3.5, color, Stroke::new(1_f32, p.canvas));
        }
    }
    if let Some(s) = hover {
        r.on_hover_text(format!(
            "{} UTC\n{}   {}\n{}   {}",
            i18n::timestamp(s.at),
            l.t("Приём", "Download"),
            l.speed(s.down),
            l.t("Отдача", "Upload"),
            l.speed(s.up)
        ));
    }
}

fn mask_exit(address: &str) -> String {
    match address.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(ip)) => format!("{}.{}.×.×", ip.octets()[0], ip.octets()[1]),
        Ok(std::net::IpAddr::V6(ip)) => format!("{:x}:…", ip.segments()[0]),
        Err(_) => "•••".into(),
    }
}

pub(super) fn mode_info(ui: &mut Ui, action: Action, l: Lang) {
    let description = match action {
        Action::Tun => l.t(
            "По умолчанию TUN направляет через VPN весь интернет-трафик компьютера, включая браузеры, игры, Discord, Telegram и приложения без настроек прокси. Браузеры работают через VPN даже при выключенном системном прокси. Для отдельных сайтов и приложений можно настроить исключения. Нужны права администратора.",
            "By default, TUN routes all internet traffic from your computer through the VPN, including browsers, games, Discord, Telegram and apps without proxy settings. Browsers use the VPN even when System Proxy is off. You can configure exceptions for individual websites and apps. Administrator access is required.",
        ),
        Action::Proxy => l.t(
            "Vaelis настраивает системный прокси Windows для браузеров и приложений, которые используют эти настройки. При включённом TUN браузеры уже работают через VPN, поэтому системный прокси обычно не нужен. При выключённом TUN приложения, игнорирующие настройки прокси Windows, могут подключаться напрямую.",
            "Vaelis configures the Windows system proxy for browsers and apps that follow these settings. When TUN is on, browsers already use the VPN, so System Proxy is usually unnecessary. When TUN is off, apps that ignore Windows proxy settings may connect directly.",
        ),
        Action::Dns => settings::dns_hint(l),
        _ => return,
    };
    let meta = format!(
        "{} · {}",
        action.label(l),
        l.t("Как это работает", "How it works")
    );
    let id = match action {
        Action::Proxy => egui::Id::new("mode_info_proxy"),
        Action::Tun => egui::Id::new("mode_info_tun"),
        Action::Dns => egui::Id::new("mode_info_dns"),
        _ => egui::Id::new("mode_info_other"),
    };
    let button = c::tool_with_id(ui, id, Icon::Info, &meta);
    let p = Palette::get(ui);
    egui::Popup::from_toggle_button_response(&button)
        .frame(
            egui::Frame::popup(ui.style())
                .fill(p.panel)
                .stroke(Stroke::new(1_f32, p.outline))
                .corner_radius(10)
                .inner_margin(16),
        )
        .show(|ui| {
            ui.set_width((ui.ctx().content_rect().width() - 64.).clamp(200., 340.));
            c::section(ui, action.label(l));
            ui.add_space(4.);
            ui.add(egui::Label::new(description).wrap());
        });
}

impl App {
    pub(super) fn owner_banner(&mut self, ctx: &Context) {
        let l = self.prefs.lang;
        let mut close = ctx.input(|i| i.viewport().close_requested());
        let mut retry = false;
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(24.);
            c::surface_with_margin(ui, Margin::same(20), |ui| {
                c::title(ui, l.t("Vaelis уже запущен", "Vaelis is already running"));
                ui.add_space(12.);
                c::secondary(ui, l.error(Issue::AlreadyRunning));
                ui.add_space(16.);
                ui.horizontal_wrapped(|ui| {
                    close |= c::primary(ui, l.t("Закрыть это окно", "Close this window"), None)
                        .clicked();
                    retry = c::plain(ui, l.t("Повторить", "Retry"), Some(Icon::Refresh)).clicked();
                });
            });
        });
        if close {
            self.exiting = true;
            ctx.send_viewport_cmd(Window::Close);
        } else if retry {
            self.reconnect(ctx);
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn home_masks_profile_exit() {
        assert_eq!(super::mask_exit("203.0.113.35"), "203.0.×.×");
        assert_eq!(super::mask_exit("2001:db8::1"), "2001:…");
        assert_eq!(super::mask_exit("unknown"), "•••");
    }

    #[test]
    fn home_traffic_graph_enforces_minimum_readable_height_under_tight_budget() {
        use super::egui::{CentralPanel, Context, Rect, pos2};
        use crate::model::Rate;

        let ctx = Context::default();
        let l = crate::i18n::Lang::En;
        let points = std::collections::VecDeque::from([
            Rate {
                at: 10,
                down: 12_000,
                up: 4_000,
            },
            Rate {
                at: 11,
                down: 24_000,
                up: 8_000,
            },
        ]);
        let mut graph_rect = Rect::NOTHING;
        let _ = ctx.run(Default::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                // Simulate a tight remaining vertical budget below Speedtest (only 60 pt available).
                let tight_bottom = ui.cursor().top() + 60.0;
                let height = (tight_bottom - ui.cursor().top() - 5.0).clamp(136.0, 240.0);
                let top = ui.cursor().top();
                super::graph(ui, &points, l, height, true);
                graph_rect = Rect::from_min_max(
                    pos2(0.0, top),
                    pos2(ui.available_width(), ui.cursor().top()),
                );
            });
        });
        assert!(
            graph_rect.height() >= 136.0,
            "expected traffic graph height >= 136, got {}",
            graph_rect.height()
        );
    }
}
