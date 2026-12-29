use super::*;
use crate::design::{
    icons::{self, Icon, IconStyle},
    themes::{ThemeRuntime, high_contrast_palette},
};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Page {
    Home,
    Profiles,
    Groups,
    Routes,
    Activity,
    Settings,
}

impl Page {
    const PAGES: [Page; 6] = [
        Self::Home,
        Self::Profiles,
        Self::Groups,
        Self::Routes,
        Self::Activity,
        Self::Settings,
    ];
    pub(super) fn name(self, l: Lang) -> &'static str {
        match self {
            Self::Home => l.t("Подключение", "Connection"),
            Self::Profiles => l.t("Профили", "Profiles"),
            Self::Groups => l.t("Подписки", "Subscriptions"),
            Self::Routes => l.t("Маршрутизация", "Routing"),
            Self::Activity => l.t("Диагностика", "Diagnostics"),
            Self::Settings => l.settings(),
        }
    }

    fn symbol(self) -> Icon {
        match self {
            Self::Home => Icon::Home,
            Self::Profiles => Icon::Profiles,
            Self::Groups => Icon::Subscription,
            Self::Routes => Icon::Route,
            Self::Activity => Icon::Activity,
            Self::Settings => Icon::Settings,
        }
    }
}

impl App {
    pub(super) fn go(&mut self, page: Page) {
        self.page = page;
        self.next_tick = Instant::now();
    }

    pub(super) fn shortcuts(&mut self, ctx: &Context) {
        use egui::{Key, Modifiers};
        if self.dialog.is_some()
            || self.store.link.phase == Phase::Closing
            || egui::Popup::is_any_open(ctx)
        {
            return;
        }
        let key = |mods, key| ctx.input_mut(|i| i.consume_key(mods, key));
        for (page, digit) in Page::PAGES.into_iter().zip([
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
        ]) {
            if key(Modifiers::COMMAND, digit) {
                self.go(page);
            }
        }
        if key(Modifiers::COMMAND, Key::Comma) {
            self.go(Page::Settings);
        }
        if key(Modifiers::COMMAND, Key::K) {
            self.action(ctx, Action::Server);
        }
        if key(Modifiers::COMMAND, Key::E) {
            self.action(ctx, Action::Exception);
        }
        if !ctx.wants_keyboard_input()
            && let Some(text) = ctx.input(|i| {
                i.events.iter().find_map(|e| {
                    if let egui::Event::Paste(t) = e {
                        Some(t.clone())
                    } else {
                        None
                    }
                })
            })
        {
            self.accept_input(dto::Secret(text), Destination::Auto);
            return;
        }
        match self.page {
            Page::Profiles => self.catalog_keys(ctx),
            Page::Groups => self.group_keys(ctx),
            Page::Activity if key(Modifiers::COMMAND, Key::F) => self.activity.focus = true,
            Page::Routes if key(Modifiers::COMMAND, Key::F) => self.routing.focus = true,
            Page::Settings if key(Modifiers::COMMAND, Key::S) => self.save_settings(),
            Page::Routes if !ctx.wants_keyboard_input() && key(Modifiers::COMMAND, Key::N) => {
                self.show(Dialog::RouteForm(Box::default()))
            }
            Page::Home if !ctx.wants_keyboard_input() && key(Modifiers::COMMAND, Key::N) => {
                self.new_profile()
            }
            _ => {}
        }
        if ctx.wants_keyboard_input() {
            return;
        }
        if self.page == Page::Home && key(Modifiers::NONE, Key::Enter) {
            self.toggle(ctx);
        }
    }
    fn nav_item(&mut self, ui: &mut Ui, page: Page, compact: bool) {
        let p = Palette::get(ui);
        let rt = ThemeRuntime::get(ui.ctx());
        let hc = high_contrast_palette(&p);
        let current = self.page == page;
        let label = page.name(self.prefs.lang);
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 38.), Sense::click());
        r.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                ui.is_enabled(),
                current,
                label,
            )
        });
        c::row_background(ui, &r, current);
        let x = if compact {
            rect.center().x
        } else {
            rect.left() + 20.
        };
        let color = if current { p.tint } else { p.text };
        icons::paint(
            ui.painter(),
            Rect::from_center_size(pos2(x, rect.center().y), Vec2::splat(20. * rt.scale)),
            page.symbol(),
            IconStyle {
                active: current,
                high_contrast: hc,
                ..IconStyle::new(if current { p.tint } else { p.subtle })
            },
        );
        if !compact {
            let font = if current {
                medium(rt.label_size)
            } else {
                body(rt.label_size)
            };
            let left = x + 10. * rt.scale + 10.;
            let cut = c::clipped(
                ui,
                Rect::from_min_max(pos2(left, rect.top()), rect.right_bottom() - vec2(4., 0.)),
                label,
                font,
                color,
                Align::LEFT,
            );
            if cut {
                r.clone().on_hover_text(label);
            }
        }
        if r.clicked() {
            self.go(page);
        }
        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
        if compact {
            r.on_hover_text(label);
        }
    }
    pub(super) fn application_controls(&mut self, ui: &mut Ui, menu: bool) {
        let l = self.prefs.lang;
        let ready = self.store.link.ready() || self.store.link.phase == Phase::Offline;
        let mut selected = None;
        for (target, label) in [
            (Restart::Core, l.t("Перезапустить ядро", "Restart core")),
            (Restart::App, l.t("Перезапустить Vaelis", "Restart Vaelis")),
        ] {
            let enabled = ready && (target == Restart::Core || self.can_relaunch);
            if ui
                .add_enabled_ui(enabled, |ui| c::quiet(ui, label))
                .inner
                .clicked()
            {
                selected = Some(target);
            }
        }
        if menu {
            c::rule(ui);
            if c::quiet(ui, l.settings()).clicked() {
                ui.close();
                self.go(Page::Settings);
            }
        }
        if c::quiet(ui, l.t("Выйти", "Quit")).clicked() || selected.is_some() {
            if menu {
                ui.close();
            }
            if self.store.link.phase != Phase::Closing {
                self.restart = selected;
                self.close(ui.ctx());
            }
        }
    }

    fn rail(&mut self, ui: &mut Ui, compact: bool) {
        let rt = ThemeRuntime::get(ui.ctx());
        let p = Palette::get(ui);
        let l = self.prefs.lang;
        ui.spacing_mut().item_spacing.y = 3.;
        let (top, brand) = ui.allocate_exact_size(vec2(ui.available_width(), 40.), Sense::click());
        let brand = brand.on_hover_cursor(egui::CursorIcon::PointingHand);
        if brand.hovered() {
            ui.painter().rect_filled(top, 8., p.hovered);
        }
        egui::Popup::menu(&brand).show(|ui| self.application_controls(ui, true));
        let logo = pos2(
            if compact {
                top.center().x
            } else {
                top.left() + 20.
            },
            top.center().y,
        );
        ui.painter().image(
            self.logo.id(),
            Rect::from_center_size(logo, vec2(32., 32.)),
            Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
            Color32::WHITE,
        );
        if !compact {
            ui.painter().text(
                logo + vec2(24., 0.),
                Align2::LEFT_CENTER,
                "Vaelis",
                medium(18.),
                p.text,
            );
        }
        if !compact {
            icons::paint(
                ui.painter(),
                Rect::from_center_size(
                    top.right_center() - vec2(14., 0.),
                    Vec2::splat(14. * ThemeRuntime::get(ui.ctx()).scale),
                ),
                Icon::ChevronDown,
                IconStyle {
                    high_contrast: high_contrast_palette(&p),
                    ..IconStyle::new(p.subtle)
                },
            );
        }
        ui.add_space(18.);
        for page in Page::PAGES.into_iter().take(5) {
            self.nav_item(ui, page, compact);
        }
        ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
            self.nav_item(ui, Page::Settings, compact);
            ui.add_space(7.);
            c::rule(ui);
            ui.add_space(7.);
            if self.backend.demo() {
                let (rect, r) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 28.), Sense::hover());
                let label = l.t("Демо", "Demo");
                let size = c::badge_size(ui, label, rt.scale);
                if size.x > rect.width() {
                    icons::paint(
                        ui.painter(),
                        Rect::from_center_size(rect.center(), Vec2::splat(18. * rt.scale)),
                        Icon::Info,
                        IconStyle::on_surface(&p, p.subtle, p.rail, high_contrast_palette(&p)),
                    );
                } else {
                    let x = if compact { rect.center().x } else { rect.left() + size.x / 2. + 4. };
                    let badge = Rect::from_center_size(pos2(x, rect.center().y), size);
                    ui.painter().rect_filled(badge, 6., p.field);
                    ui.painter().text(
                        badge.center(),
                        Align2::CENTER_CENTER,
                        label,
                        medium(10.5 * rt.scale),
                        p.text,
                    );
                }
                r.on_hover_text(l.t(
                    "Демо-режим · сеть не меняется",
                    "Demo mode · Network settings are unchanged",
                ));
            } else if self.store.link.phase != Phase::Loading {
                let online = self.store.link.phase == Phase::Online;
                let (rect, r) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 28.), Sense::hover());
                let x = if compact {
                    rect.center().x
                } else {
                    rect.left() + 20.
                };
                ui.painter().circle_filled(
                    pos2(x, rect.center().y),
                    4.,
                    if online { p.positive } else { p.subtle },
                );
                let mut area = rect;
                area.min.x = x + 14.;
                if !compact {
                    c::clipped(
                        ui,
                        area,
                        l.phase(self.store.link.phase),
                        body(rt.body_size),
                        p.subtle,
                        Align::LEFT,
                    );
                }
                r.on_hover_text(l.phase(self.store.link.phase));
            }
            if !self.store.link.runtime.recovery_pending {
                ui.add_space(6.);
                let ready = self.store.link.ready();
                let plan = self.current_plan();
                let privileged = self.store.capabilities.privileged;
                let can_proxy =
                    ready && self.store.capabilities.system_proxy && self.store.settings.mixed_enabled;
                let demo = self.backend.demo();
                let hc = high_contrast_palette(&p);
                let quick_mode = |ui: &mut Ui,
                                  symbol: Icon,
                                  label: &str,
                                  active: bool,
                                  needs_admin: bool|
                 -> bool {
                    let (rect, r) = ui.allocate_exact_size(
                        vec2(ui.available_width(), 30.),
                        Sense::click(),
                    );
                    let rt = ThemeRuntime::get(ui.ctx());
                    let bg = if active {
                        p.selected
                    } else if r.hovered() {
                        p.hovered
                    } else {
                        Color32::TRANSPARENT
                    };
                    ui.painter().rect_filled(rect, rt.radius, bg);
                    let x = if compact {
                        rect.center().x
                    } else {
                        rect.left() + 18.
                    };
                    let fg = if active {
                        p.tint
                    } else if needs_admin {
                        p.warning
                    } else {
                        p.subtle
                    };
                    icons::paint(
                        ui.painter(),
                        Rect::from_center_size(
                            pos2(x, rect.center().y),
                            Vec2::splat(16. * rt.scale),
                        ),
                        symbol,
                        IconStyle {
                            active,
                            high_contrast: hc,
                            ..IconStyle::new(fg)
                        },
                    );
                    if !compact {
                        let status = if needs_admin {
                            l.t("Админ", "Admin")
                        } else if active {
                            l.t("Вкл", "On")
                        } else {
                            l.t("Выкл", "Off")
                        };
                        let reserve = [l.t("Админ", "Admin"), l.t("Вкл", "On"), l.t("Выкл", "Off")]
                            .iter()
                            .map(|s| c::text_width(ui, s, medium(11. * rt.scale)))
                            .fold(0., f32::max) + 14.;
                        let text_rect = Rect::from_min_max(
                            pos2(x + 18., rect.top()),
                            pos2(rect.right()-reserve,rect.bottom()),
                        );
                        c::clipped(
                            ui,
                            text_rect,
                            label,
                            body(rt.caption_size),
                            if active { p.tint } else { p.text },
                            Align::LEFT,
                        );
                        ui.painter().text(
                            pos2(rect.right() - 8., rect.center().y),
                            Align2::RIGHT_CENTER,
                            status,
                            medium(11.*rt.scale),
                            if active {
                                p.tint
                            } else if needs_admin {
                                p.warning
                            } else {
                                p.subtle
                            },
                        );
                    }
                    let tip = if needs_admin {
                        l.t(
                            "TUN требует прав администратора — нажмите, чтобы перезапустить от имени администратора",
                            "TUN requires administrator access — click to relaunch as administrator",
                        )
                    } else if active {
                        l.t("Нажмите, чтобы выключить", "Click to disable")
                    } else {
                        l.t("Нажмите, чтобы включить", "Click to enable")
                    };
                    r.on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(format!(
                            "{} · {tip}",
                            if symbol == Icon::Proxy {
                                l.proxy()
                            } else {
                                label
                            }
                        ))
                        .clicked()
                };
                if ui
                    .add_enabled_ui(ready, |ui| {
                        quick_mode(
                            ui,
                            Icon::Tunnel,
                            "TUN",
                            plan.tun && privileged,
                            !privileged && !demo,
                        )
                    })
                    .inner
                {
                    if !privileged && !demo {
                        self.request_elevation(ui.ctx());
                    } else {
                        self.action(ui.ctx(), Action::Tun);
                    }
                }
                if ui
                    .add_enabled_ui(can_proxy, |ui| {
                        quick_mode(
                            ui,
                            Icon::Proxy,
                            l.t("Прокси", "Proxy"),
                            plan.system_proxy,
                            false,
                        )
                    })
                    .inner
                {
                    self.action(ui.ctx(), Action::Proxy);
                }
            }
        });
    }
    pub(super) fn window(&mut self, ctx: &Context) {
        let compact = self.prefs.compact_sidebar || ctx.content_rect().width() < layout::COMPACT;
        let rt = crate::design::themes::ThemeRuntime::get(ctx);
        let p = rt.active_palette(ctx.style().visuals.dark_mode);
        let sidebar = if compact {
            layout::RAIL
        } else {
            layout::SIDEBAR
        };
        let margin = if compact { rt.compact_outer } else { rt.outer };
        egui::SidePanel::left("sections")
            .exact_width(sidebar)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(p.rail)
                    .inner_margin(egui::Margin::symmetric(if compact { 10 } else { 14 }, 20)),
            )
            .show(ctx, |ui| self.rail(ui, compact));
        let max_content = if self.page == Page::Profiles {
            1220.
        } else {
            layout::MAX_CONTENT
        };
        let pad = (((ctx.available_rect().width() - max_content) / 2.).floor()).max(margin as f32);
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(p.canvas)
                    .inner_margin(egui::Margin::symmetric(
                        margin,
                        if ctx.content_rect().height() < 600. {
                            16
                        } else {
                            26
                        },
                    )),
            )
            .show(ctx, |ui| {
                let mut content = ui.max_rect();
                if pad > margin as f32 {
                    content = content.shrink2(vec2(pad - margin as f32, 0.));
                }
                ui.scope_builder(
                    egui::UiBuilder::new().max_rect(content).id_salt(self.page),
                    |ui| {
                        ui.set_width(content.width());
                        self.banner(ui);
                        self.update_banner(ui);
                        ui.add_enabled_ui(self.store.link.phase != Phase::Closing, |ui| match self
                            .page
                        {
                            Page::Home => self.home(ui),
                            Page::Profiles => self.profiles(ui),
                            Page::Groups => self.groups(ui),
                            Page::Activity => self.activity_view(ui),
                            Page::Routes => self.routes(ui),
                            Page::Settings => self.settings_page(ui),
                        });
                    },
                );
            });
    }
    fn banner(&mut self, ui: &mut Ui) {
        let l = self.prefs.lang;
        let recovery = self.store.link.runtime.recovery_pending;
        if self.page == Page::Home && (recovery || self.store.link.phase == Phase::Offline) {
            return;
        }
        let Some(issue) = (if recovery {
            Some(Issue::Recovery)
        } else {
            self.store.issue
        }) else {
            return;
        };
        let p = Palette::get(ui);
        let offline = self.store.link.phase == Phase::Offline;
        let frame = egui::Frame::new()
            .fill(p.panel)
            .corner_radius(crate::design::themes::ThemeRuntime::get(ui.ctx()).group_radius)
            .inner_margin(10);
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                c::glyph(
                    ui,
                    Icon::Warning,
                    20.,
                    if recovery { p.warning } else { p.error },
                );
                let button_w = if recovery {
                    c::button_width(ui, l.t("Восстановить", "Restore"), false)
                } else if offline {
                    c::button_width(ui, l.t("Повторить", "Retry"), true)
                } else {
                    ThemeRuntime::get(ui.ctx()).control
                };
                let remaining = ui.available_width() - button_w - ui.spacing().item_spacing.x;
                let width = if remaining < 180. {
                    ui.available_width()
                } else {
                    remaining
                };
                ui.add_sized([width, 30.], egui::Label::new(l.error(issue)).wrap());
                ui.scope(|ui| {
                    if recovery {
                        if c::plain(ui, l.t("Восстановить", "Restore"), None).clicked()
                        {
                            self.store.recover();
                            self.store.issue = None;
                        }
                    } else if offline {
                        if c::plain(ui, l.t("Повторить", "Retry"), Some(Icon::Refresh)).clicked()
                        {
                            self.reconnect(ui.ctx());
                        }
                    } else if c::tool(ui, Icon::Close, l.close()).clicked() {
                        self.store.issue = None;
                    }
                });
            });
        });
        ui.add_space(6.);
    }
    fn update_banner(&mut self, ui: &mut Ui) {
        if self.backend.demo() || self.preview.is_some() {
            return;
        }
        let Some(info) = self.update.info.clone().filter(|i| i.available) else {
            return;
        };
        if self.prefs.skipped_update.as_deref() == Some(info.latest_version.as_str()) {
            return;
        }
        let l = self.prefs.lang;
        let p = Palette::get(ui);
        let downloading = self.update.downloading();
        let frame = egui::Frame::new()
            .fill(p.selected)
            .corner_radius(crate::design::themes::ThemeRuntime::get(ui.ctx()).group_radius)
            .stroke(Stroke::new(1_f32, p.line))
            .inner_margin(10);
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                c::glyph(ui, Icon::Update, 20., p.tint);
                let label = if downloading {
                    format!(
                        "{} v{}…",
                        l.t("Загрузка обновления Vaelis", "Downloading Vaelis"),
                        info.latest_version
                    )
                } else {
                    format!(
                        "{} v{}",
                        l.t("Доступно обновление Vaelis", "Vaelis update available"),
                        info.latest_version
                    )
                };
                ui.label(RichText::new(label).color(p.text));
                ui.horizontal_wrapped(|ui| {
                    if c::quiet(ui, l.t("Пропустить", "Skip")).clicked() {
                        self.prefs.skipped_update = Some(info.latest_version.clone());
                        self.persist();
                    }
                    if c::plain(ui, "GitHub", Some(Icon::External)).clicked() {
                        crate::updater::open_release_page(&info.release_url);
                    }
                    if info.has_sha256 {
                        ui.add_enabled_ui(!downloading && self.store.link.ready(), |ui| {
                            if c::primary(
                                ui,
                                if self.update.ready.is_some() {
                                    l.t("Установить", "Install")
                                } else {
                                    l.t("Обновить", "Update")
                                },
                                Some(Icon::Download),
                            )
                            .clicked()
                            {
                                self.download_update();
                            }
                        });
                    }
                });
            });
        });
        ui.add_space(6.);
    }
    pub(super) fn toast(&mut self, ctx: &Context) {
        if let Some((text, until)) = &self.notice {
            let remaining = until.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                self.notice = None;
                return;
            }
            ctx.request_repaint_after(remaining);
            let max_w = (ctx.content_rect().width() - 48.).clamp(220., 520.);
            egui::Area::new(egui::Id::new("notice"))
                .order(egui::Order::Tooltip)
                .anchor(Align2::CENTER_BOTTOM, vec2(0., -18.))
                .interactable(false)
                .show(ctx, |ui| {
                    let p = Palette::get(ui);
                    egui::Frame::new()
                        .fill(p.panel)
                        .stroke(Stroke::new(1_f32, p.outline))
                        .shadow(egui::epaint::Shadow {
                            offset: [0, 3],
                            blur: 12,
                            spread: 0,
                            color: p.shadow,
                        })
                        .corner_radius(10)
                        .inner_margin(egui::Margin::symmetric(14, 9))
                        .show(ui, |ui| {
                            ui.set_max_width(max_w);
                            let font = medium(size::BODY);
                            let fits = ui
                                .painter()
                                .layout_no_wrap(text.clone(), font.clone(), p.text)
                                .size()
                                .x
                                <= max_w;
                            let label =
                                egui::Label::new(RichText::new(text).font(font).color(p.text));
                            ui.add(if fits { label.extend() } else { label.wrap() });
                        });
                });
        }
    }
}
