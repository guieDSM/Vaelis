use super::*;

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

    fn symbol(self) -> &'static str {
        match self {
            Self::Home => icon::POWER,
            Self::Profiles => icon::STACK,
            Self::Groups => icon::RSS,
            Self::Routes => icon::GIT_BRANCH,
            Self::Activity => icon::PULSE,
            Self::Settings => icon::GEAR_SIX,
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
        ui.painter().text(
            pos2(x, rect.center().y),
            Align2::CENTER_CENTER,
            page.symbol(),
            icon_font(20.),
            if current { p.tint } else { p.subtle },
        );
        if !compact {
            let font = if current {
                medium(size::LABEL)
            } else {
                body(size::LABEL)
            };
            ui.painter().text(
                pos2(x + 20., rect.center().y),
                Align2::LEFT_CENTER,
                label,
                font,
                color,
            );
        }
        if r.clicked() {
            self.go(page);
        }
        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
        if compact {
            r.on_hover_text(label);
        }
    }
    fn rail(&mut self, ui: &mut Ui, compact: bool) {
        let p = Palette::get(ui);
        let l = self.prefs.lang;
        ui.spacing_mut().item_spacing.y = 3.;
        let (top, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.), Sense::hover());
        let logo = pos2(
            if compact {
                top.center().x
            } else {
                top.left() + 22.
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
                let badge = Rect::from_center_size(
                    pos2(
                        if compact {
                            rect.center().x
                        } else {
                            rect.left() + 30.
                        },
                        rect.center().y,
                    ),
                    vec2(48., 22.),
                );
                ui.painter().rect_filled(badge, 6., p.field);
                ui.painter().text(
                    badge.center(),
                    Align2::CENTER_CENTER,
                    l.t("Демо", "Demo"),
                    medium(12.),
                    p.text,
                );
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
                        body(size::BODY),
                        p.subtle,
                        Align::LEFT,
                    );
                }
                r.on_hover_text(l.phase(self.store.link.phase));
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
        let pad = (((ctx.available_rect().width() - layout::MAX_CONTENT) / 2.).floor())
            .max(margin as f32);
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
            c::line(ui, 34., |ui| {
                c::glyph(
                    ui,
                    icon::WARNING_CIRCLE,
                    20.,
                    if recovery { p.warning } else { p.error },
                );
                let space = if recovery || offline { 152. } else { 42. };
                ui.add_sized(
                    [ui.available_width() - space, 30.],
                    egui::Label::new(l.error(issue)).wrap(),
                );
                c::trailing(ui, |ui| {
                    if recovery {
                        if c::plain(ui, l.t("Восстановить", "Restore"), "").clicked() {
                            self.store.recover();
                            self.store.issue = None;
                        }
                    } else if offline {
                        if c::plain(ui, l.t("Повторить", "Retry"), icon::ARROWS_CLOCKWISE).clicked()
                        {
                            self.reconnect(ui.ctx());
                        }
                    } else if c::tool(ui, icon::X, l.close()).clicked() {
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
            c::line(ui, 34., |ui| {
                c::glyph(ui, icon::ARROW_CIRCLE_UP, 20., p.tint);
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
                c::trailing(ui, |ui| {
                    if c::quiet(ui, l.t("Пропустить", "Skip")).clicked() {
                        self.prefs.skipped_update = Some(info.latest_version.clone());
                        self.persist();
                    }
                    if c::plain(ui, "GitHub", icon::ARROW_SQUARE_OUT).clicked() {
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
                                icon::DOWNLOAD_SIMPLE,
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
            egui::Area::new(egui::Id::new("notice"))
                .order(egui::Order::Tooltip)
                .anchor(Align2::CENTER_BOTTOM, vec2(0., -18.))
                .interactable(false)
                .show(ctx, |ui| {
                    let p = Palette::get(ui);
                    egui::Frame::new()
                        .fill(p.text)
                        .corner_radius(10)
                        .inner_margin(egui::Margin::symmetric(16, 9))
                        .show(ui, |ui| {
                            ui.label(RichText::new(text).color(p.canvas));
                        });
                });
        }
    }
}
