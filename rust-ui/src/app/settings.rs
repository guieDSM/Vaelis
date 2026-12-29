//! Presentation preferences apply immediately. Engine preferences form one
//! checked snapshot across tabs and are never applied while typing.
use super::*;
use crate::{design::icons::Icon, model::Settings, preferences::PingMode};
mod answers;
mod appearance;
mod tls;
pub(super) use answers::Answer;
use answers::list as answers;

#[derive(Default, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Section {
    #[default]
    General,
    Appearance,
    Network,
    Dns,
    Tun,
    Security,
    Core,
    Mcp,
}

pub(super) struct Draft {
    original: Settings,
    value: Settings,
    bypass: String,
    original_bypass: String,
    reveal: bool,
}

impl Draft {
    fn new(settings: &Settings) -> Self {
        let bypass = settings.bypass.join("\n");
        Self {
            original: settings.clone(),
            value: settings.clone(),
            original_bypass: bypass.clone(),
            bypass,
            reveal: false,
        }
    }
    pub(super) fn changed(&self) -> bool {
        self.bypass != self.original_bypass || self.original != self.value
    }
    fn discard_section(&mut self, tab: Section) {
        let saved = &self.original;
        let s = &mut self.value;
        match tab {
            Section::Network => {
                s.mixed_enabled = saved.mixed_enabled;
                s.mixed_port = saved.mixed_port;
                s.mixed_auth.clone_from(&saved.mixed_auth);
                s.warp = saved.warp;
                s.adblock.clone_from(&saved.adblock);
                self.bypass.clone_from(&self.original_bypass);
                self.reveal = false;
            }
            Section::Dns => s.dns.clone_from(&saved.dns),
            Section::Tun => s.tun.clone_from(&saved.tun),
            Section::Security => {
                s.mozilla_certs = saved.mozilla_certs;
                s.tls.clone_from(&saved.tls);
            }
            Section::Core => {
                s.refresh_minutes = saved.refresh_minutes;
                s.route_refresh_minutes = saved.route_refresh_minutes;
                s.test_url.clone_from(&saved.test_url);
                s.test_timeout_ms = saved.test_timeout_ms;
                s.test_concurrency = saved.test_concurrency;
                s.ntp.clone_from(&saved.ntp);
                s.stats = saved.stats;
                s.retention_days = saved.retention_days;
            }
            _ => {}
        }
    }

    fn build(&self, system_dns: bool) -> Checked<Settings> {
        let mut value = self.value.clone();
        value.bypass = self
            .bypass
            .split(['\n', ';'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        validation::settings(&value)?;
        if system_dns {
            validation::system_dns(&value.dns)?;
        }
        Ok(value)
    }
}

#[derive(Default)]
pub(super) struct SettingsView {
    pub tab: Section,
    pub draft: Option<Draft>,
    pub migration: Option<dto::Migration>,
    pub assets: Option<Vec<dto::RuleSetInfo>>,
    pub requested_migration: bool,
    pub theme_editor: appearance::ThemeEditor,
    pub scroll_to_app_icon: bool,
}

fn header(ui: &mut Ui, title: &str) {
    ui.add_space(8.);
    c::section(ui, title);
    ui.add_space(2.);
}

pub(super) fn number<N: egui::emath::Numeric>(
    ui: &mut Ui,
    label: &str,
    value: &mut N,
    min: N,
    max: N,
    suffix: &str,
) {
    c::line(ui, 38., |ui| {
        let name = ui.label(label);
        c::trailing(ui, |ui| {
            ui.add_sized(
                [110., layout::CONTROL],
                egui::DragValue::new(value).range(min..=max).suffix(suffix),
            )
            .labelled_by(name.id);
        });
    });
}

fn options<T: Copy + PartialEq>(ui: &mut Ui, label: &str, value: &mut T, entries: &[(T, &str)]) {
    c::line(ui, 38., |ui| {
        ui.label(label);
        c::trailing(ui, |ui| {
            for &(v, name) in entries.iter().rev() {
                c::choice(ui, value, v, name);
            }
        });
    });
}

fn select<T: Copy + PartialEq>(ui: &mut Ui, label: &str, value: &mut T, entries: &[(T, &str)]) {
    c::line(ui, 38., |ui| {
        ui.label(label);
        c::trailing(ui, |ui| {
            c::combo(ui, label, value, entries, 225.);
        });
    });
}

fn status(ui: &mut Ui, label: &str, value: &str) {
    c::line(ui, 29., |ui| {
        ui.label(label);
        c::trailing(ui, |ui| {
            c::secondary(ui, value);
        });
    });
}

impl App {
    pub(super) fn settings_page(&mut self, ui: &mut Ui) {
        use Section::*;
        let l = self.prefs.lang;
        if self.store.ready_settings
            && self
                .settings
                .draft
                .as_ref()
                .is_none_or(|d| !d.changed() && d.original != self.store.settings)
        {
            self.settings.draft = Some(Draft::new(&self.store.settings));
        }
        if self.settings.tab == Section::Network
            && self.store.link.ready()
            && self.settings.assets.is_none()
            && !self.store.pending(Purpose::AssetChoices)
        {
            self.settings.assets = Some(vec![]);
            self.store.queue(Op::RuleSets {}, Purpose::AssetChoices);
        }
        let dirty = self.settings.draft.as_ref().is_some_and(Draft::changed);
        let conflict = self
            .settings
            .draft
            .as_ref()
            .is_some_and(|d| d.original != self.store.settings);
        c::line(ui, 40., |ui| {
            c::title(ui, l.settings());
            if dirty {
                c::trailing(ui, |ui| {
                    ui.add_enabled_ui(
                        self.store.link.ready() && !conflict && self.store.ready_settings,
                        |ui| {
                            if c::primary(ui, l.save(), None).clicked() {
                                self.save_settings();
                            }
                        },
                    );
                    if c::quiet(ui, l.t("Отменить всё", "Discard all")).clicked() {
                        self.settings.draft = Some(Draft::new(&self.store.settings));
                        self.store.issue = None;
                    }
                });
            }
        });
        ui.add_space(9.);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            ui.spacing_mut().item_spacing.y = 4.;
            for (tab, label) in [
                (General, l.t("Общие", "General")),
                (Appearance, l.t("Оформление", "Appearance")),
                (Network, l.t("Сеть", "Network")),
                (Dns, "DNS"),
                (Tun, "TUN"),
                (Security, l.t("Защита", "Security")),
                (Core, l.t("Ядро", "Core")),
                (Mcp, "MCP"),
            ] {
                c::choice(ui, &mut self.settings.tab, tab, label);
            }
        });
        if conflict && dirty {
            ui.colored_label(
                Palette::get(ui).warning,
                l.t(
                    "Настройки ядра изменились. Отмените правки, чтобы загрузить новую версию.",
                    "Core settings changed. Cancel your edits to reload the latest version.",
                ),
            );
        }
        ui.add_space(4.);
        ScrollArea::vertical()
            .id_salt(("prefs", self.settings.tab))
            .auto_shrink([false, false])
            .animated(!self.settings.scroll_to_app_icon)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let tab = self.settings.tab;
                match tab {
                    General => {
                        c::caption(ui, l.t("Настройки интерфейса применяются сразу.", "Interface preferences apply immediately."));
                    }
                    Appearance => {
                        c::caption(ui, l.t(
                            "Изменения видны сразу. Чтобы оставить правки в редакторе, нажмите «Сохранить тему».",
                            "Changes preview immediately. Click Save theme to keep your edits in the theme editor.",
                        ));
                    }
                    Mcp => {
                        c::caption(ui, l.t(
                            "Скопировать конфигурацию можно кнопкой «Копировать JSON». Выберите режим доступа, вставьте JSON во внешний MCP-клиент и перезапустите его. Права текущего сеанса не изменятся.",
                            "To copy configuration, select an access mode and click Copy JSON. Paste the JSON into your external MCP client and restart it. The current session keeps its permissions.",
                        ));
                        c::caption(ui, l.t(
                            "Если приложение и MCP-сервер используют одну базу, блокировка owner.lock может помешать запуску второго процесса.",
                            "If the app and MCP server share a database, owner.lock may prevent the second process from starting.",
                        ));
                    }
                    _ => {
                        c::caption(ui, l.t("Черновик ядра · «Сохранить» применит изменения во всех разделах.", "Core draft · Save applies changes across all sections."));
                        if tab != Core {
                            c::caption(ui, l.t("После сохранения может потребоваться переподключение.", "You may need to reconnect after saving."));
                        }
                        if dirty && !conflict && let Some(draft) = &mut self.settings.draft
                            && c::quiet(ui, l.t("Отменить изменения раздела", "Discard section changes")).clicked() {
                            draft.discard_section(tab);
                        }
                    }
                }
                if tab == Dns {
                    let mut enabled = self.current_plan().system_dns;
                    c::surface(ui, |ui| {
                        c::line(ui, 38., |ui| {
                            ui.label(l.system_dns());
                            home::mode_info(ui, Action::Dns, l);
                            c::trailing(ui, |ui| {
                                let available = self.store.ready_settings && self.store.link.ready()
                                    && !self.store.link.runtime.recovery_pending && self.store.capabilities.system_dns;
                                ui.add_enabled_ui(available, |ui| {
                                    if c::toggle(ui, l.system_dns(), &mut enabled).changed() {
                                        self.action(ui.ctx(), Action::Dns);
                                    }
                                });
                            });
                        });
                        c::caption(ui, l.t("Направлять DNS-запросы Windows через Vaelis. Переключатель действует сразу.", "Route Windows DNS queries through Vaelis. This switch applies immediately."));
                    });
                }
                match self.settings.tab {
                    General => self.general(ui),
                    Appearance => self.appearance_settings(ui),
                    Security => self.security(ui),
                    Core => self.core_settings(ui),
                    Mcp => self.mcp_settings(ui),
                    other => {
                        let Some(draft) = &mut self.settings.draft else {
                            c::secondary(
                                ui,
                                l.t("Ожидание настроек ядра…", "Waiting for core settings…"),
                            );
                            return;
                        };
                        let mut answer = None;
                        let mut elevate = false;
                        let show_elevate = !self.store.capabilities.privileged
                            && !self.backend.demo()
                            && cfg!(windows);
                        ui.add_enabled_ui(
                            self.store.ready_settings && self.store.link.ready(),
                            |ui| match other {
                                Network => network(
                                    ui,
                                    draft,
                                    l,
                                    &self.store,
                                    self.settings.assets.as_deref().unwrap_or_default(),
                                ),
                                Dns => {
                                    dns(ui, &mut draft.value.dns, l);
                                    answer = answers(ui, &mut draft.value.dns, l);
                                }
                                Tun => {
                                    if show_elevate {
                                        c::surface(ui, |ui| {
                                            c::line(ui, 36., |ui| {
                                                c::glyph(
                                                    ui,
                                                    Icon::ShieldCheck,
                                                    18.,
                                                    Palette::get(ui).warning,
                                                );
                                                ui.label(l.t(
                                                    "Для работы TUN нужны права администратора",
                                                    "TUN requires administrator access",
                                                ));
                                                c::trailing(ui, |ui| {
                                                    if c::primary(
                                                        ui,
                                                        l.t(
                                                            "Перезапустить от админа",
                                                            "Relaunch as admin",
                                                        ),
                                                        None,
                                                    )
                                                    .clicked()
                                                    {
                                                        elevate = true;
                                                    }
                                                });
                                            });
                                        });
                                        ui.add_space(6.);
                                    }
                                    tun(ui, &mut draft.value.tun, l);
                                }
                                _ => {}
                            },
                        );
                        if elevate {
                            self.request_elevation(ui.ctx());
                        }
                        if let Some(form) = answer {
                            self.show(Dialog::Answer(form));
                        }
                    }
                }
            });
    }

    pub(super) fn save_settings(&mut self) {
        let Some(draft) = &self.settings.draft else {
            return;
        };
        if !draft.changed() {
            return;
        }
        if self.store.settings != draft.original {
            self.report(Issue::Conflict);
            return;
        }
        match draft.build(self.store.link.desired.system_dns) {
            Ok(value) => {
                if self.store.link.running()
                    && let Err(e) = validation::listener(&value, &self.current_plan())
                {
                    self.settings.tab = Section::Network;
                    self.report(e);
                    return;
                }
                self.store.issue = None;
                self.show(Dialog::Progress);
                self.submit(
                    Op::SetSettings {
                        settings: Box::new(value),
                    },
                    Purpose::SaveSettings,
                );
            }
            Err(e) => {
                self.settings.tab = match e {
                    Issue::Dns | Issue::SystemDns | Issue::DnsAnswer => Section::Dns,
                    Issue::Address => Section::Tun,
                    Issue::Tls => Section::Security,
                    Issue::Bypass | Issue::ProxyAuth | Issue::NoListener => Section::Network,
                    _ => Section::Core,
                };
                self.report(e);
            }
        }
    }

    fn general(&mut self, ui: &mut Ui) {
        let l = self.prefs.lang;
        let old_auto_connect = self.prefs.auto_connect_on_start;
        let old_ping_mode = self.prefs.ping_mode;
        header(ui, l.t("Оформление", "Appearance"));
        let open_appearance = c::surface(ui, |ui| {
            let mut mode = self.prefs.theme;
            options(
                ui,
                l.t("Тема", "Theme"),
                &mut mode,
                &[
                    (Appearance::System, l.t("Системная", "System")),
                    (Appearance::Light, l.t("Светлая", "Light")),
                    (Appearance::Dark, l.t("Тёмная", "Dark")),
                ],
            );
            if mode != self.prefs.theme {
                self.prefs.theme = mode;
                self.prefs.theme_preset = mode.preset_id().into();
            }
            c::rule(ui);
            options(
                ui,
                l.t("Язык", "Language"),
                &mut self.prefs.lang,
                &[(Lang::Ru, "Русский"), (Lang::En, "English")],
            );
            c::rule(ui);
            c::switch_line(
                ui,
                l.t("Уменьшить движение", "Reduce motion"),
                &mut self.prefs.reduce_motion,
            );
            c::rule(ui);
            c::action_row(
                ui,
                Icon::Brush,
                l.t(
                    "Все 14 тем, акценты и редактор",
                    "All 14 themes, accents & editor",
                ),
                "",
            )
            .clicked()
        });
        if open_appearance {
            self.settings.tab = Section::Appearance;
        }
        header(ui, l.t("Окно и клавиатура", "Window and keyboard"));
        let shortcuts = c::surface(ui, |ui| {
            let shell_available = self.shell.available();
            ui.add_enabled_ui(shell_available, |ui| {
                c::switch_line(
                    ui,
                    l.t("При закрытии сворачивать в трей", "Close window to tray"),
                    &mut self.prefs.close_to_tray,
                );
            });
            if !shell_available {
                c::caption(
                    ui,
                    l.t(
                        "Значок трея недоступен. Закрытие окна завершит работу.",
                        "Tray unavailable. Closing the window quits the app.",
                    ),
                );
            }
            c::rule(ui);
            let before_remember = self.prefs.remember_selection;
            c::switch_line(
                ui,
                l.t(
                    "Запоминать сервер, маршрут и режимы подключения",
                    "Remember server, route, and connection modes",
                ),
                &mut self.prefs.remember_selection,
            );
            if self.prefs.remember_selection != before_remember && !self.prefs.remember_selection {
                self.prefs.auto_connect_on_start = false;
                self.prefs.selected = None;
                self.prefs.route = None;
                self.prefs.tun = false;
                self.prefs.system_proxy = false;
                self.prefs.system_dns = false;
            }
            if cfg!(windows) {
                c::rule(ui);
                c::switch_line(
                    ui,
                    l.t(
                        "Запрашивать права администратора при запуске (для TUN)",
                        "Request administrator access on startup (for TUN)",
                    ),
                    &mut self.prefs.prefer_admin,
                );
                c::caption(
                    ui,
                    l.t(
                        "Запрос UAC показывается до открытия окна. Без прав администратора доступен режим «Прокси», а TUN отключён.",
                        "Prompts UAC before the window opens. Without admin access, Proxy mode works while TUN stays disabled.",
                    ),
                );
            }
            c::rule(ui);
            ui.add_enabled_ui(self.prefs.remember_selection, |ui| {
                c::switch_line(
                    ui,
                    l.t(
                        "Автоматически подключаться к последнему серверу при запуске",
                        "Auto-connect last server on startup",
                    ),
                    &mut self.prefs.auto_connect_on_start,
                );
            });
            if !self.prefs.remember_selection {
                self.prefs.auto_connect_on_start = false;
                self.prefs.selected = None;
                self.prefs.route = None;
            }
            c::rule(ui);
            ui.add_enabled_ui(cfg!(windows), |ui| {
                if c::switch_line(
                    ui,
                    l.t("Глобальные сочетания", "Global shortcuts"),
                    &mut self.prefs.hotkeys,
                ) && let Err(issue) = self.shell.keys(self.prefs.hotkeys)
                {
                    self.prefs.hotkeys = false;
                    self.store.issue = Some(issue);
                }
            });
            c::rule(ui);
            c::action_row(
                ui,
                Icon::Keyboard,
                l.t("Сочетания клавиш", "Keyboard shortcuts"),
                "",
            )
            .clicked()
        });
        if shortcuts {
            self.show(Dialog::Shortcuts);
        }

        header(ui, l.t("Проверка серверов", "Server tests"));
        c::surface(ui, |ui| {
            options(
                ui,
                l.t("Метод пинга по умолчанию", "Default ping method"),
                &mut self.prefs.ping_mode,
                &[(PingMode::Tcp, "TCP"), (PingMode::Url, "URL")],
            );
            c::caption(
                ui,
                l.t(
                    "TCP измеряет время подключения к серверу. URL проверяет доступность сайта через профиль.",
                    "TCP measures the connection time to the server. URL tests a website through the profile.",
                ),
            );
        });

        header(ui, l.t("Обновления", "Updates"));
        let mut trigger_check = false;
        let mut trigger_download = false;
        let mut open_url: Option<String> = None;
        let mut persist_prefs = old_auto_connect != self.prefs.auto_connect_on_start
            || old_ping_mode != self.prefs.ping_mode;
        c::surface(ui, |ui| {
            let checking = self.update.checking();
            let downloading = self.update.downloading();
            let status_text = if downloading {
                l.t(
                    "Загрузка и проверка SHA-256…",
                    "Downloading & verifying SHA-256…",
                )
                .to_owned()
            } else if checking {
                l.t("Проверка обновлений…", "Checking for updates…")
                    .to_owned()
            } else if let Some(issue) = self.update.error {
                l.error(issue).to_owned()
            } else if let Some(info) = &self.update.info {
                if info.available {
                    format!(
                        "{} v{}",
                        l.t("Доступна версия", "Version available"),
                        info.latest_version
                    )
                } else {
                    l.t("Установлена актуальная версия", "Up to date")
                        .to_owned()
                }
            } else {
                l.t("Не проверялось", "Not checked yet").to_owned()
            };
            status(
                ui,
                &format!("Vaelis v{}", crate::updater::CURRENT_VERSION),
                &status_text,
            );
            c::rule(ui);
            if c::switch_line(
                ui,
                l.t(
                    "Автоматически проверять обновления",
                    "Check for updates automatically",
                ),
                &mut self.prefs.auto_check_updates,
            ) {
                persist_prefs = true;
            }
            c::rule(ui);
            if c::switch_line(
                ui,
                l.t(
                    "Предварительные версии (beta)",
                    "Pre-release versions (beta)",
                ),
                &mut self.prefs.beta_updates,
            ) {
                persist_prefs = true;
            }
            c::rule(ui);
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(!checking && !downloading && self.store.link.ready(), |ui| {
                    if c::plain(
                        ui,
                        l.t("Проверить обновления", "Check for updates"),
                        Some(Icon::Refresh),
                    )
                    .clicked()
                    {
                        trigger_check = true;
                    }
                });
                if let Some(info) = &self.update.info
                    && info.available
                    && info.has_sha256
                {
                    ui.add_enabled_ui(!downloading && self.store.link.ready(), |ui| {
                        if c::primary(
                            ui,
                            if self.update.ready.is_some() {
                                l.t("Установить", "Install")
                            } else {
                                l.t("Скачать и установить", "Download & install")
                            },
                            Some(Icon::Download),
                        )
                        .clicked()
                        {
                            trigger_download = true;
                        }
                    });
                }
                if c::quiet(ui, "GitHub Releases").clicked() {
                    open_url = Some(
                        self.update
                            .info
                            .as_ref()
                            .map(|i| i.release_url.clone())
                            .unwrap_or_else(|| crate::updater::RELEASES_URL.into()),
                    );
                }
            });
        });
        if persist_prefs {
            self.persist();
        }
        if trigger_check {
            self.check_updates(true);
        }
        if trigger_download {
            self.download_update();
        }
        if let Some(url) = open_url {
            crate::updater::open_release_page(&url);
        }

        header(ui, l.t("Приложение", "Application"));
        c::surface(ui, |ui| {
            ui.horizontal_wrapped(|ui| self.application_controls(ui, false));
        });
        if self.backend.demo() {
            ui.add_space(6.);
            c::caption(ui, l.demo_detail());
        }
    }

    pub(super) fn shortcut_guide(&self, ui: &mut Ui) -> bool {
        let l = self.prefs.lang;
        if dialog_header(ui, l, l.t("Сочетания клавиш", "Keyboard shortcuts")) {
            return true;
        }
        ui.spacing_mut().item_spacing.y = 2.;
        let id = ui.make_persistent_id("shortcut-filter");
        let mut query = ui.data_mut(|d| d.get_temp::<String>(id).unwrap_or_default());
        if c::input(
            ui,
            l.t("Поиск", "Search"),
            &mut query,
            l.t("Действие или сочетание", "Action or shortcut"),
        )
        .changed()
        {
            ui.data_mut(|d| d.insert_temp(id, query.clone()));
        }
        let query = query.trim().to_lowercase();
        let mut rows = Vec::new();
        let modifier = if cfg!(target_os = "macos") {
            "Cmd"
        } else {
            "Ctrl"
        };
        for (key, label) in [
            ("1…6", l.t("Перейти к разделу", "Switch section")),
            (",", l.settings()),
            ("K", Action::Server.label(l)),
            ("E", l.exception()),
            ("F", l.t("Поиск в разделе", "Search this section")),
            ("A", l.t("Выделить все профили", "Select all profiles")),
            ("D", l.t("Создать копию профиля", "Duplicate profile")),
            (
                "N",
                l.t(
                    "Создать профиль, группу или маршрут",
                    "New profile, group or route",
                ),
            ),
            ("V", l.t("Импорт из буфера", "Import from clipboard")),
            ("U", l.t("Обновить подписки", "Refresh subscriptions")),
            ("S", l.t("Сохранить настройки ядра", "Save core settings")),
        ] {
            rows.push((format!("{modifier}+{key}"), label, false));
        }
        rows.push((
            "Enter".into(),
            l.t("Подключиться или отключиться", "Connect or disconnect"),
            false,
        ));
        rows.push(("F2".into(), l.t("Изменить профиль", "Edit profile"), false));
        rows.push((
            "Delete".into(),
            l.t("Удалить выбранные профили", "Delete selected profiles"),
            false,
        ));
        if cfg!(windows) {
            for (key, action) in platform::SHORTCUTS {
                rows.push((key.into(), action.label(l), true));
            }
        }
        let mut group = None;
        for (i, (key, label, global)) in rows.iter().enumerate() {
            if !key.to_lowercase().contains(&query) && !label.to_lowercase().contains(&query) {
                continue;
            }
            if group != Some(*global) {
                c::field_label(
                    ui,
                    if *global {
                        l.t("Глобальные сочетания Windows", "Windows global shortcuts")
                    } else {
                        l.t("В окне", "In the window")
                    },
                );
                group = Some(*global);
            }
            status(ui, label, key);
            if let Some((_, other, _)) = rows
                .iter()
                .enumerate()
                .find(|(j, (k, _, _))| i != *j && shortcut_conflict(key, k))
                .map(|(_, row)| row)
            {
                ui.colored_label(
                    Palette::get(ui).warning,
                    format!(
                        "{} «{other}»",
                        l.t("Конфликт с действием", "Conflicts with")
                    ),
                );
            }
        }
        if group.is_none() {
            c::caption(ui, l.t("Ничего не найдено", "No matches"));
        }
        false
    }
}

fn shortcut_conflict(a: &str, b: &str) -> bool {
    fn canonical(key: &str) -> (Vec<String>, String) {
        let mut parts = key
            .split('+')
            .map(|s| s.trim().to_ascii_lowercase())
            .collect::<Vec<_>>();
        let key = parts.pop().unwrap_or_default();
        parts.sort_unstable();
        (parts, key)
    }
    let (ma, a) = canonical(a);
    let (mb, b) = canonical(b);
    let in_range = |key: &str| matches!(key, "1" | "2" | "3" | "4" | "5" | "6");
    ma == mb && (a == b || (a == "1…6" && in_range(&b)) || (b == "1…6" && in_range(&a)))
}

fn network(ui: &mut Ui, draft: &mut Draft, l: Lang, store: &Store, assets: &[dto::RuleSetInfo]) {
    header(ui, l.t("Локальный прокси", "Local proxy"));
    c::surface(ui, |ui| {
        let s = &mut draft.value;
        c::switch_line(ui, "HTTP / SOCKS    127.0.0.1", &mut s.mixed_enabled);
        if !s.mixed_enabled {
            c::caption(ui,l.t(
                "Для подключения потребуется TUN или локальный DNS. Системный прокси будет недоступен.",
                "Connections will require TUN or local DNS. System proxy will be unavailable.",
            ));
            return;
        }
        c::rule(ui);
        let mut auto = s.mixed_port == 0;
        if c::switch_line(
            ui,
            l.t("Выбирать порт автоматически", "Assign port automatically"),
            &mut auto,
        ) {
            s.mixed_port = if auto { 0 } else { 2080 };
        }
        if !auto {
            number(ui, l.t("Порт", "Port"), &mut s.mixed_port, 1, 65535, "");
        }
        c::rule(ui);
        let mut auth = s.mixed_auth.is_some();
        if c::switch_line(
            ui,
            l.t("Запрашивать логин и пароль", "Require authentication"),
            &mut auth,
        ) {
            s.mixed_auth = auth.then(|| dto::MixedAuth {
                username: Default::default(),
                password: Default::default(),
            });
            draft.reveal = false;
        }
        if let Some(auth) = &mut s.mixed_auth {
            ui.columns(2, |cols| {
                c::field(
                    &mut cols[0],
                    l.t("Логин", "Username"),
                    &mut auth.username.0,
                    "",
                    !draft.reveal,
                );
                c::field(
                    &mut cols[1],
                    l.t("Пароль", "Password"),
                    &mut auth.password.0,
                    "",
                    !draft.reveal,
                );
            });
            c::checkbox(
                ui,
                &mut draft.reveal,
                l.t("Показать данные доступа", "Show credentials"),
            );
        }
    });
    ui.add_space(6.);
    c::surface(ui, |ui| {
        let s = &mut draft.value;
        let mut choices = vec![(None, (l.t("Не выбран", "None").into(), String::new()))];
        choices.extend(
            store
                .profiles
                .iter()
                .filter(|p| p.protocol == "wireguard")
                .map(|p| {
                    (
                        Some(p.id),
                        super::selector::profile_reference(l, store, p.id),
                    )
                }),
        );
        if let Some(id) = s.warp
            && !choices.iter().any(|(value, _)| *value == Some(id))
        {
            let reference = if store.profile(id).is_some() {
                let (_, raw) = super::selector::profile_reference(l, store, id);
                (
                    format!(
                        "{} #{id}",
                        l.t(
                            "Недоступный профиль WireGuard",
                            "Unavailable WireGuard profile"
                        )
                    ),
                    raw,
                )
            } else {
                super::selector::profile_reference(l, store, id)
            };
            choices.push((Some(id), reference));
        }
        c::line(ui, 38., |ui| {
            ui.label(l.t("Профиль WARP", "WARP profile"));
            c::trailing(ui, |ui| {
                super::selector::reference_combo(ui, "warp", &mut s.warp, &choices, 225.);
            });
        });
        let mut filters = vec![(None, l.t("Выкл.", "Off"))];
        filters.extend(
            assets
                .iter()
                .map(|a| (Some(a.file.as_str()), a.file.as_str())),
        );
        if let Some(current) = s.adblock.as_deref()
            && !assets.iter().any(|set| set.file == current)
        {
            filters.push((Some(current), current));
        }
        let mut file = s.adblock.as_deref();
        select(
            ui,
            l.t("Блокировка рекламы", "Ad blocking"),
            &mut file,
            &filters,
        );
        if file != s.adblock.as_deref() {
            s.adblock = file.map(str::to_owned);
        }
        if assets.is_empty() {
            c::caption(
                ui,
                l.t(
                    "В разделе «Ядро» можно установить файл SRS.",
                    "Install an SRS file under Core.",
                ),
            );
        }
    });
    header(
        ui,
        l.t("Исключения системного прокси", "System proxy exclusions"),
    );
    c::multi(
        ui,
        l.t(
            "Адреса и маски по одному в строке",
            "One host or pattern per line",
        ),
        &mut draft.bypass,
        6,
    );
    c::caption(ui,l.t("Windows пропускает эти адреса до применения правил маршрутизации. Для локальных имён используйте <local>.",
        "Windows skips these hosts before routing rules apply. Use <local> for local names."));
}

pub(super) fn dns_hint(l: Lang) -> &'static str {
    l.t("Vaelis обрабатывает DNS-запросы Windows, чтобы правила по доменам работали и меньше запросов попадало к провайдеру. Обычно хватает TUN, но при утечках DNS или работе только через системный прокси включите эту настройку.",
"Vaelis handles Windows DNS lookups to apply domain rules and reduce DNS leaks to your provider. TUN usually covers this, so enable it if you use only the system proxy or notice DNS leaks.")
}

fn dns(ui: &mut Ui, dns: &mut dto::Dns, l: Lang) {
    use dto::DnsStrategy::*;
    header(ui, l.t("Серверы DNS", "DNS servers"));

    c::surface(ui, |ui| {
        c::input(
            ui,
            l.t("Для прямых подключений", "Direct connections"),
            &mut dns.direct,
            "local",
        );
        c::input(
            ui,
            l.t("Через прокси", "Proxied connections"),
            &mut dns.remote,
            "https://8.8.8.8/dns-query",
        );
        select(
            ui,
            l.t("Стратегия запросов", "Query strategy"),
            &mut dns.strategy,
            &[
                (Auto, l.t("Автоматически", "Automatic")),
                (PreferIpv4, l.t("Сначала IPv4", "Prefer IPv4")),
                (PreferIpv6, l.t("Сначала IPv6", "Prefer IPv6")),
                (Ipv4Only, l.t("Только IPv4", "IPv4 only")),
                (Ipv6Only, l.t("Только IPv6", "IPv6 only")),
            ],
        );
        select(
            ui,
            l.t("Сервер по умолчанию", "Default resolver"),
            &mut dns.final_server,
            &[
                (dto::DnsFinal::Direct, l.t("Прямой", "Direct")),
                (dto::DnsFinal::Remote, l.t("Через прокси", "Proxied")),
            ],
        );
        c::switch_line(
            ui,
            l.t("Учитывать правила маршрутизации", "Follow routing rules"),
            &mut dns.route_rules,
        );
        number(
            ui,
            l.t("Размер кэша, записей", "Cache entries"),
            &mut dns.cache_capacity,
            0,
            1_048_576,
            "",
        );
        c::switch_line(
            ui,
            l.t(
                "Сохранять записи после истечения TTL",
                "Keep cached records past TTL",
            ),
            &mut dns.disable_expire,
        );
    });
    header(ui, l.t("Обработка запросов", "Query handling"));
    c::surface(ui, |ui| {
        let mut enabled = dns.listen_port.is_some();
        if c::switch_line(
            ui,
            l.t(
                "Принимать локальные DNS-запросы",
                "Listen for local DNS requests",
            ),
            &mut enabled,
        ) {
            dns.listen_port = enabled.then_some(53);
        }
        if let Some(port) = &mut dns.listen_port {
            number(ui, l.t("Порт DNS", "DNS port"), port, 1, 65535, "");
        }
        c::caption(
            ui,
            l.t(
                "Для системного DNS нужны порт 53 и прямой сервер с IP-адресом вне loopback.",
                "System DNS requires port 53 and a direct server with a non-loopback IP address.",
            ),
        );
        c::rule(ui);
        c::switch_line(
            ui,
            l.t("Обратное сопоставление адресов", "Reverse address mapping"),
            &mut dns.reverse_mapping,
        );
        c::rule(ui);
        c::switch_line(ui, "FakeIP", &mut dns.fake_ip);
    });
}

fn tun(ui: &mut Ui, tun: &mut dto::Tun, l: Lang) {
    header(ui, l.t("Виртуальный интерфейс", "Virtual interface"));
    c::surface(ui, |ui| {
        c::input(
            ui,
            l.t("Адрес IPv4 с маской", "IPv4 address and prefix"),
            &mut tun.ipv4,
            "172.28.0.1/24",
        );
        let mut v6 = tun.ipv6.is_some();
        if c::switch_line(ui, "IPv6", &mut v6) {
            tun.ipv6 = v6.then(|| "fd00:1234::1/64".into());
        }
        if let Some(addr) = &mut tun.ipv6 {
            c::input(
                ui,
                l.t("Адрес IPv6 с маской", "IPv6 address and prefix"),
                addr,
                "fd00:1234::1/64",
            );
        }
        options(
            ui,
            l.t("Стек", "Stack"),
            &mut tun.stack,
            &[
                (dto::Stack::System, l.t("Системный", "System")),
                (dto::Stack::Gvisor, "gVisor"),
                (dto::Stack::Mixed, l.t("Смешанный", "Mixed")),
            ],
        );
        number(ui, "MTU", &mut tun.mtu, 1280, 9000, "");
    });
    header(ui, l.t("Правила TUN", "TUN routing"));
    c::surface(ui, |ui| {
        c::switch_line(
            ui,
            l.t("Строгая маршрутизация", "Strict routing"),
            &mut tun.strict,
        );
        c::rule(ui);
        c::switch_line(
            ui,
            l.t("Обходить частные сети", "Bypass private networks"),
            &mut tun.bypass_private,
        );
        c::rule(ui);
        c::switch_line(
            ui,
            l.t("Исключать прямые IP-маршруты", "Bypass direct IP routes"),
            &mut tun.bypass_direct,
        );
        if cfg!(target_os = "linux") {
            c::rule(ui);
            c::switch_line(
                ui,
                l.t("Автоперенаправление", "Auto redirect"),
                &mut tun.auto_redirect,
            );
        }
    });
    c::caption(ui,l.t("Для запуска TUN ядру нужны повышенные права и автоматический выбор сетевого интерфейса.",
        "TUN requires a privileged core and automatic interface detection."));
}

impl App {
    pub(super) fn mask_network_credentials(&mut self) {
        if let Some(draft) = &mut self.settings.draft {
            draft.reveal = false;
        }
    }
    fn security(&mut self, ui: &mut Ui) {
        let l = self.prefs.lang;
        let caps = &self.store.capabilities;
        header(
            ui,
            if self.backend.demo() {
                l.t("Доступ в деморежиме", "Simulated access")
            } else {
                l.t("Доступ к системе", "System access")
            },
        );
        c::surface(ui, |ui| {
            let unknown = l.t("Нет связи", "Unavailable");
            let available = self.store.link.ready();
            let yes = l.t("Да", "Yes");
            let no = l.t("Нет", "No");
            for (name, value) in [
                (
                    l.t("Защищённое хранилище", "Protected storage"),
                    caps.protected_storage,
                ),
                (
                    l.t("Повышенные права ядра", "Elevated core privileges"),
                    caps.privileged,
                ),
                (
                    l.t("Управление системным прокси", "System proxy control"),
                    caps.system_proxy,
                ),
                (
                    l.t("Управление системным DNS", "System DNS control"),
                    caps.system_dns,
                ),
            ] {
                status(
                    ui,
                    name,
                    if !available {
                        unknown
                    } else if value {
                        yes
                    } else {
                        no
                    },
                );
            }
        });
        if let Some(draft) = &mut self.settings.draft {
            header(ui, l.t("Сертификаты", "Certificates"));
            ui.add_enabled_ui(self.store.link.ready() && self.store.ready_settings, |ui| {
                c::surface(ui, |ui| {
                    c::switch_line(
                        ui,
                        l.t("Корневые сертификаты Mozilla", "Mozilla root certificates"),
                        &mut draft.value.mozilla_certs,
                    );
                    tls::controls(ui, l, &mut draft.value.tls);
                });
            });
        }
        header(ui, l.t("Ключи и буфер обмена", "Keys and clipboard"));
        c::surface(ui, |ui| {
            c::caption(
                ui,
                l.t(
                    "Настройка буфера применяется сразу.",
                    "Clipboard preferences apply immediately.",
                ),
            );
            c::switch_line(
                ui,
                l.t(
                    "Удалять скопированные ключи через 30 секунд",
                    "Clear copied secrets after 30 seconds",
                ),
                &mut self.prefs.clipboard_timeout,
            );
            c::caption(ui,l.t("Клиент очищает буфер, только если текст не изменился. Историей буфера управляет система.",
                "The app clears only unchanged text. The system manages clipboard history."));
            c::rule(ui);
            ui.add_enabled_ui(self.store.link.ready(), |ui| {
                if c::action_row(
                    ui,
                    Icon::Key,
                    l.t("Одноразовые пароли", "One-time passwords"),
                    "OTP",
                )
                .clicked()
                {
                    self.otp_list();
                }
                c::rule(ui);
                ui.add_enabled_ui(!self.backend.demo(), |ui| {
                    if c::action_row(
                        ui,
                        Icon::Lock,
                        l.t("Создать пару ключей", "Generate key pair"),
                        "WireGuard",
                    )
                    .clicked()
                    {
                        self.fetch(Op::WireguardKeys {}, Purpose::Keys);
                    }
                });
            });
        });
        if self.backend.demo() {
            c::caption(
                ui,
                l.t(
                    "В деморежиме используйте только вымышленные данные.",
                    "Use fictitious credentials in demo mode.",
                ),
            );
        }
    }

    fn core_settings(&mut self, ui: &mut Ui) {
        let l = self.prefs.lang;
        if !self.settings.requested_migration && self.store.link.ready() {
            self.settings.requested_migration = true;
            self.store.queue(Op::Migration {}, Purpose::Migration);
        }
        let cap = &self.store.capabilities;
        header(ui, l.t("Состояние ядра", "Core status"));
        c::surface(ui, |ui| {
            let mode = if self.backend.demo() {
                l.demo()
            } else {
                l.t("Локальный процесс", "Local process")
            };
            status(
                ui,
                l.t("Источник", "Source"),
                &format!("{mode}   ·   IPC v{}", crate::core_client::VERSION),
            );
            let engine = match (cap.sing_box, cap.xray) {
                (true, true) => "sing-box, Xray",
                (true, false) => "sing-box",
                (false, true) => "Xray",
                _ => l.t("Не найдены", "Not found"),
            };
            status(ui, l.t("Доступные движки", "Engines"), engine);
            if let Some(index) = cap.default_interface {
                status(
                    ui,
                    l.t("Индекс интерфейса", "Interface index"),
                    &index.to_string(),
                );
            }
            if let Some(m) = &self.settings.migration {
                status(
                    ui,
                    l.t("Перенесено профилей", "Migrated profiles"),
                    &m.profiles.to_string(),
                );
                status(
                    ui,
                    l.t("Требуют проверки", "Quarantined records"),
                    &m.quarantined.to_string(),
                );
            }
            if let Some(mem) = self.store.stats.core_memory_bytes {
                status(ui, l.t("Память ядра", "Core memory"), &l.bytes(mem));
            }
            if let Some(mem) = self.store.stats.memory_bytes {
                status(ui, l.t("Память движка", "Engine memory"), &l.bytes(mem));
            }
        });
        ui.add_space(6.);
        ui.add_enabled_ui(self.store.link.ready(), |ui| {
            c::surface(ui, |ui| {
                if c::action_row(
                    ui,
                    Icon::Archive,
                    l.t("Резервные копии", "Backups"),
                    l.t("Создание и восстановление", "Create and restore"),
                )
                .clicked()
                {
                    self.fetch(Op::Backups {}, Purpose::Backups);
                }
                c::rule(ui);
                if c::action_row(
                    ui,
                    Icon::Profiles,
                    l.t("Наборы правил", "Rule sets"),
                    l.t("Файлы SRS", "SRS files"),
                )
                .clicked()
                {
                    self.show_assets();
                }
                if self.settings.migration.is_some() {
                    c::rule(ui);
                    if c::action_row(
                        ui,
                        Icon::Files,
                        l.t("Архив переноса", "Migration archive"),
                        l.t("Исходные записи", "Original records"),
                    )
                    .clicked()
                    {
                        self.show_archive(0);
                    }
                }
            });
        });
        let Some(draft) = &mut self.settings.draft else {
            return;
        };
        let s = &mut draft.value;
        ui.add_enabled_ui(self.store.link.ready() && self.store.ready_settings, |ui| {
            header(ui, l.t("Подписки и проверки", "Subscriptions and tests"));
            c::surface(ui, |ui| {
                let mut refresh = s.refresh_minutes != 0;
                if c::switch_line(
                    ui,
                    l.t("Обновлять подписки по расписанию", "Scheduled refresh"),
                    &mut refresh,
                ) {
                    s.refresh_minutes = if refresh { 360 } else { 0 };
                }
                if refresh {
                    number(
                        ui,
                        l.t("Интервал обновления", "Refresh interval"),
                        &mut s.refresh_minutes,
                        30,
                        43200,
                        l.t(" мин", " min"),
                    );
                }
                let mut routes = s.route_refresh_minutes != 0;
                if c::switch_line(
                    ui,
                    l.t("Обновлять удалённые маршруты", "Refresh remote routes"),
                    &mut routes,
                ) {
                    s.route_refresh_minutes = if routes { 360 } else { 0 };
                }
                if routes {
                    number(
                        ui,
                        l.t("Интервал для маршрутов", "Route refresh interval"),
                        &mut s.route_refresh_minutes,
                        30,
                        43200,
                        l.t(" мин", " min"),
                    );
                }
                c::input(
                    ui,
                    l.t("URL для проверки", "Test URL"),
                    &mut s.test_url,
                    "https://",
                );
                number(
                    ui,
                    l.t("Время ожидания", "Timeout"),
                    &mut s.test_timeout_ms,
                    250,
                    60_000,
                    l.t(" мс", " ms"),
                );
                number(
                    ui,
                    l.t("Параллельные проверки", "Concurrent tests"),
                    &mut s.test_concurrency,
                    1,
                    16,
                    "",
                );
            });
            header(ui, l.t("Синхронизация времени", "Time synchronization"));
            c::surface(ui, |ui| {
                let mut enabled = s.ntp.is_some();
                if c::switch_line(ui, "NTP", &mut enabled) {
                    s.ntp = enabled.then(|| dto::Ntp {
                        server: String::new(),
                        port: 123,
                        interval_secs: 1800,
                        via_proxy: false,
                    });
                }
                if let Some(ntp) = &mut s.ntp {
                    c::input(
                        ui,
                        l.t("Сервер времени", "Time server"),
                        &mut ntp.server,
                        "time.example.org",
                    );
                    number(ui, l.t("Порт", "Port"), &mut ntp.port, 1, 65535, "");
                    number(
                        ui,
                        l.t("Интервал", "Interval"),
                        &mut ntp.interval_secs,
                        60,
                        86400,
                        l.t(" с", " s"),
                    );
                    c::switch_line(ui, l.t("Через прокси", "Via proxy"), &mut ntp.via_proxy);
                }
            });
            header(ui, l.t("Статистика и журнал", "Statistics and log"));
            c::surface(ui, |ui| {
                c::switch_line(
                    ui,
                    l.t("Собирать статистику трафика", "Collect traffic statistics"),
                    &mut s.stats,
                );
                number(
                    ui,
                    l.t("Хранить статистику, дней", "Retention in days"),
                    &mut s.retention_days,
                    1,
                    3650,
                    "",
                );
                c::caption(
                    ui,
                    l.t(
                        "Лимит строк применяется сразу.",
                        "The line limit applies immediately.",
                    ),
                );
                let old = self.prefs.log_limit;
                number(
                    ui,
                    l.t("Строк в журнале", "Log lines"),
                    &mut self.prefs.log_limit,
                    200,
                    10_000,
                    "",
                );
                if old != self.prefs.log_limit {
                    self.log.set_limit(self.prefs.log_limit);
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conflicts_include_global_keys_and_number_ranges() {
        assert!(shortcut_conflict("Ctrl+Alt+T", "alt + ctrl + t"));
        assert!(shortcut_conflict("Ctrl+3", "Ctrl+1…6"));
        assert!(!shortcut_conflict("Ctrl+7", "Ctrl+1…6"));
        assert!(!shortcut_conflict("Ctrl+S", "Ctrl+Alt+S"));
    }

    #[test]
    fn section_discard_preserves_other_edits() {
        let mut draft = Draft::new(&Settings::default());
        draft.bypass = "example.org".into();
        draft.value.dns.fake_ip = !draft.original.dns.fake_ip;
        draft.discard_section(Section::Network);
        assert_eq!(draft.bypass, draft.original_bypass);
        assert!(draft.changed());
        draft.discard_section(Section::Dns);
        assert!(!draft.changed());
    }

    #[test]
    fn draft_has_no_side_effects_before_commit() {
        let settings = Settings::default();
        let mut draft = Draft::new(&settings);
        assert!(!draft.changed());
        draft.bypass = "<local>; example.org\n*.example.net".into();
        assert!(draft.changed());
        assert_eq!(
            draft.build(false).unwrap().bypass,
            ["<local>", "example.org", "*.example.net"]
        );
        draft.bypass = "https://example.org/test?private".into();
        assert_eq!(draft.build(false), Err(Issue::Bypass));
        assert_eq!(settings, Settings::default());
    }
}
