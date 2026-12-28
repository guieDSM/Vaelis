use super::*;
use crate::model::Rate;

impl App {
    pub(super) fn home(&mut self, ui: &mut Ui) {
        let height = ui.available_height();
        let l = self.prefs.lang;
        let p = Palette::get(ui);
        let link = &self.store.link;
        let running = link.running();
        let phase = link.phase;
        let recovery = link.runtime.recovery_pending;
        let unavailable = recovery || phase == Phase::Offline;
        let short = height < 577.;
        let ready = link.ready() && !link.runtime.recovery_pending;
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
        let subtitle = match phase {
            _ if recovery => l
                .t(
                    "Восстановите параметры сети перед подключением",
                    "Restore network settings before connecting",
                )
                .into(),
            Phase::Online => link
                .runtime
                .started_at
                .map(|t| i18n::duration(dto::now().saturating_sub(t)))
                .unwrap_or_default(),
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
        ScrollArea::vertical()
            .id_salt("home")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let bottom = ui.cursor().top() + height;
                if short {
                    ui.spacing_mut().item_spacing.y = 3.;
                }
                c::line(ui, if short { 54. } else { 64. }, |ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(46., 52.), Sense::hover());
                    let (fg, bg, symbol) = match phase {
                        _ if recovery => (p.warning, p.panel, icon::WARNING_CIRCLE),
                        Phase::Online => (p.positive, p.positive_bg, icon::CHECK_CIRCLE),
                        Phase::Offline => (p.error, p.panel, icon::WARNING_CIRCLE),
                        Phase::Idle => (p.subtle, p.panel, icon::POWER),
                        _ => (p.tint, p.selected, icon::ARROWS_CLOCKWISE),
                    };
                    ui.painter().circle_filled(rect.center(), 23., bg);
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        symbol,
                        icon_font(26.),
                        fg,
                    );
                    ui.add_space(6.);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.;
                        c::title(
                            ui,
                            if recovery && phase != Phase::Recovering {
                                l.t("Сеть не восстановлена", "Network recovery pending")
                            } else {
                                l.phase(phase)
                            },
                        );
                        if !subtitle.is_empty() {
                            c::secondary(ui, &subtitle);
                        }
                    });
                    c::trailing(ui, |ui| {
                        if phase == Phase::Offline {
                            if c::primary(ui, l.t("Повторить", "Retry"), icon::ARROWS_CLOCKWISE)
                                .clicked()
                            {
                                self.reconnect(ui.ctx());
                            }
                        } else if recovery {
                            ui.add_enabled_ui(phase != Phase::Recovering, |ui| {
                                if c::primary(
                                    ui,
                                    l.t("Восстановить сеть", "Restore network"),
                                    icon::ARROWS_CLOCKWISE,
                                )
                                .clicked()
                                {
                                    self.store.recover();
                                    self.store.issue = None;
                                }
                            });
                        } else {
                            ui.add_enabled_ui(ready, |ui| {
                                let r = if !ready {
                                    c::plain(ui, l.phase(phase), icon::POWER)
                                } else if running {
                                    c::plain(ui, l.t("Отключиться", "Disconnect"), icon::POWER)
                                } else if !has_profile && phase == Phase::Idle {
                                    c::primary(ui, l.t("Импорт", "Import"), icon::PLUS)
                                } else {
                                    c::primary(ui, l.t("Подключиться", "Connect"), icon::POWER)
                                };
                                if r.clicked() {
                                    self.toggle(ui.ctx());
                                }
                            });
                        }
                    });
                });
                ui.add_space(if short { 5. } else { 12. });
                if unavailable {
                    if let Some(issue) = self.store.issue
                        && !matches!(issue, Issue::Recovery | Issue::Offline)
                    {
                        c::secondary(ui, l.error(issue));
                    }
                    c::rule(ui);
                    if c::plain(ui, l.t("Открыть журнал", "Open log"), icon::SCROLL).clicked()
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
                    c::surface(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.;
                        if let Some((label, _, group)) = &server {
                            c::section(
                                ui,
                                if phase == Phase::Online {
                                    l.t("Подключён", "Connected")
                                } else {
                                    l.t("План", "Plan")
                                },
                            );
                            c::server_identity(
                                ui,
                                label,
                                l,
                                group.as_deref(),
                                c::server_high_contrast(&self.prefs.theme_preset),
                            );
                        }
                        ui.horizontal_wrapped(|ui| {
                            if c::plain(ui, l.t("Сменить сервер", "Change server"), "").clicked()
                            {
                                if has_profile {
                                    self.show(Dialog::Server(Box::default()));
                                } else {
                                    self.go(Page::Profiles);
                                }
                            }
                            if let Some(id) = speed_id
                                && c::plain(ui, l.t("Спидтест", "Speed test"), icon::PULSE)
                                    .clicked()
                            {
                                self.start_speedtest(id, true);
                            }
                            if let Some((_, latency, _)) = &server {
                                c::caption(ui, latency);
                            }
                        });
                        if let Some(address) = &exit {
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
                        c::rule(ui);
                        if c::action_row(ui, icon::GIT_BRANCH, l.route(), &route).clicked() {
                            self.show(Dialog::Route(Box::default()));
                        }
                    });
                    ui.add_space(if short { 4. } else { 9. });
                    let modes = self.current_plan();
                    let caps = &self.store.capabilities;
                    let rows = [
                        (
                            Action::Proxy,
                            icon::DESKTOP,
                            modes.system_proxy,
                            caps.system_proxy && self.store.settings.mixed_enabled,
                            l.t(
                                "Прокси Windows для совместимых приложений. При включённом TUN обычно не нужен",
                                "Windows proxy for supported apps. Usually unnecessary when TUN is on",
                            ),
                        ),
                        (
                            Action::Tun,
                            icon::NETWORK,
                            modes.tun,
                            caps.privileged,
                            l.t(
                                "Весь интернет-трафик компьютера, включая браузеры",
                                "All computer internet traffic, including browsers",
                            ),
                        ),
                    ];
                    c::surface(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 1.;
                        for (i, (action, symbol, mut on, enabled, hint)) in
                            rows.into_iter().enumerate()
                        {
                            if i > 0 {
                                c::rule(ui);
                            }
                            c::line(ui, if short { 33. } else { 40. }, |ui| {
                                ui.add_space(4.);
                                c::glyph(ui, symbol, 19., p.subtle);
                                ui.add_space(2.);
                                ui.label(RichText::new(action.label(l)).size(size::LABEL))
                                    .on_hover_text(hint);
                                mode_info(ui, action, l);
                                c::trailing(ui, |ui| {
                                    ui.add_enabled_ui(enabled, |ui| {
                                        if c::toggle(ui, action.label(l), &mut on)
                                            .on_hover_text(hint)
                                            .changed()
                                        {
                                            self.action(ui.ctx(), action);
                                        }
                                    });
                                    if enabled && ready {
                                        c::caption(
                                            ui,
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
                                            },
                                        );
                                    } else if !enabled {
                                        if action == Action::Tun
                                            && !self.backend.demo()
                                            && cfg!(windows)
                                            && c::plain(
                                                ui,
                                                l.t(
                                                    "Запустить от администратора",
                                                    "Relaunch as administrator",
                                                ),
                                                icon::SHIELD_CHECK,
                                            )
                                            .clicked()
                                        {
                                            self.request_elevation(ui.ctx());
                                        }
                                        c::caption(
                                            ui,
                                            if action == Action::Tun {
                                                l.t(
                                                    "Нужны права администратора",
                                                    "Requires administrator access",
                                                )
                                            } else if action == Action::Proxy
                                                && !self.store.settings.mixed_enabled
                                            {
                                                l.t(
                                                    "Включите локальный прокси",
                                                    "Enable local proxy",
                                                )
                                            } else {
                                                l.t("Недоступно", "Unavailable")
                                            },
                                        );
                                    }
                                });
                            });
                        }
                    });
                    c::line(ui, 34., |ui| {
                        if c::button(ui, l.exception(), icon::PLUS, c::Kind::Quiet).clicked() {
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
                        ui.add_space(if short { 4. } else { 8. });
                        self.speedtest_card(ui);
                    }
                });
                if !short {
                    ui.add_space(8.);
                }
                if phase == Phase::Idle && !self.store.rates.iter().any(|r| r.down > 0 || r.up > 0)
                {
                    self.quick_access(ui);
                } else {
                    self.traffic(ui, bottom);
                }
            });
    }

    fn quick_access(&mut self, ui: &mut Ui) {
        let l = self.prefs.lang;
        let mut target = None;
        c::section(ui, l.t("Быстрый доступ", "Quick access"));
        c::surface(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if c::plain(ui, l.t("Все серверы", "All servers"), icon::NETWORK).clicked()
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
                    if c::plain(ui, &title, icon::RSS).clicked() {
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
                    if c::plain(ui, &profile.label(l).short_label, icon::STAR).clicked() {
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
            if c::primary(ui, l.t("Добавить подписку", "Add subscription"), icon::RSS).clicked()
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
                icon::CLIPBOARD_TEXT,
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
                icon::FOLDER_OPEN,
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
                icon::PENCIL_SIMPLE,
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
                    icon::ARROW_DOWN,
                    p.down,
                    latest.down,
                    totals.down,
                ),
                (
                    l.t("Отдача", "Upload"),
                    icon::ARROW_UP,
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
            let height = (bottom - ui.cursor().top() - 5.).clamp(70., 240.);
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
            "By default, TUN routes all internet traffic from your computer through the VPN, including browsers, games, Discord, Telegram and apps without proxy settings. Browsers use the VPN even when System Proxy is off. You can configure exceptions for individual websites and apps. Administrator access is required."),
        Action::Proxy => l.t(
            "Vaelis настраивает системный прокси Windows для браузеров и приложений, которые используют эти настройки. При включённом TUN браузеры уже работают через VPN, поэтому системный прокси обычно не нужен. При выключенном TUN приложения, игнорирующие настройки прокси Windows, могут подключаться напрямую.",
            "Vaelis configures the Windows system proxy for browsers and apps that follow these settings. When TUN is on, browsers already use the VPN, so System Proxy is usually unnecessary. When TUN is off, apps that ignore Windows proxy settings may connect directly."),
        Action::Dns => settings::dns_hint(l),
        _ => return,
    };
    let button = c::tool(ui, icon::INFO, l.t("Как это работает", "How it works"));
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

#[cfg(test)]
mod tests {
    #[test]
    fn home_masks_profile_exit() {
        assert_eq!(super::mask_exit("203.0.113.35"), "203.0.×.×");
        assert_eq!(super::mask_exit("2001:db8::1"), "2001:…");
        assert_eq!(super::mask_exit("unknown"), "•••");
    }
}
