use super::*;
use crate::design::{
    icons::{self, Icon, IconStyle},
    themes::high_contrast_palette,
};

fn modal_shell(ctx: &Context, id: egui::Id) -> egui::Modal {
    let style = ctx.style();
    let rt = crate::design::themes::ThemeRuntime::get(ctx);
    let dark = style.visuals.dark_mode;
    let p = rt.active_palette(dark);
    let frame = egui::Frame::window(&style)
        .fill(p.panel)
        .stroke(Stroke::new(1_f32, p.outline))
        .shadow(egui::epaint::Shadow {
            offset: [0, 6],
            blur: 24,
            spread: 0,
            color: p.shadow,
        })
        .inner_margin(egui::Margin::symmetric(24, 22))
        .corner_radius(rt.dialog_radius);
    egui::Modal::new(id)
        .frame(frame)
        .backdrop_color(Color32::from_black_alpha(if dark { 150 } else { 96 }))
}

pub(super) enum Dialog {
    Server(Box<Picker>),
    Route(Box<Picker>),
    Confirm(Confirm),
    Fetch,
    Progress,
    Shortcuts,
    Answer(settings::Answer),
    Backups(Vec<dto::BackupInfo>),
    Archive(archive::Archive),
    RuleSets(Box<rule_sets::Assets>),
    Restore(backups::Restore),
    OtpList(Vec<dto::OtpInfo>),
    ChooseKeys(Vec<dto::OtpInfo>, BTreeSet<Id>),
    OtpCode(credentials::Code),
    OtpNew(Box<credentials::NewOtp>),
    Keys(dto::KeyPair, bool),
    RouteForm(Box<rule_editor::RouteForm>),
    Rule(Box<rule_editor::RuleForm>),
    Inspect(Box<rule_editor::Inspector>),
    Selector(Box<selector::Inspector>),
    Profile(Box<crate::forms::ProfileForm>),
    Group(Box<crate::forms::GroupForm>),
    Import(Box<transfer::Import>),
    Export(Box<transfer::Export>),
    Move(Vec<Id>, Id, bool),
    Test(Vec<Id>, dto::TestKind, String, Option<&'static str>),
    RouteImport(Box<route_import::RouteImport>),
    Exception(Box<exceptions::Exceptions>),
}

pub(super) enum Confirm {
    Quit,
    Restart(Start),
    DeleteProfiles(Vec<Id>),
    DeleteGroup(Id),
    Prune { id: Id, unavailable: bool },
    ResetTraffic(Id),
    ImportOtp(dto::Secret),
    DeleteRoute(Id),
    DeleteOtp(Id, String),
    DeleteRule(Id, usize, Box<dto::Rule>),
    InstallUpdate(Box<dto::UpdatePackage>),
}

pub(super) struct Picker {
    filter: Filter,
    index: ProfileIndex,
    focus: bool,
    cursor: Option<usize>,
    previous_focus: Option<egui::Id>,
}

impl Default for Picker {
    fn default() -> Self {
        Self {
            filter: Filter::default(),
            index: ProfileIndex::default(),
            focus: true,
            cursor: None,
            previous_focus: None,
        }
    }
}

impl App {
    pub(super) fn submit(&mut self, op: Op, purpose: Purpose) {
        if self.store.link.phase == Phase::Offline {
            self.dialog_issue = Some(Issue::Offline);
            return;
        }
        self.dialog_issue = None;
        if self.store.requires_pause(&op) {
            self.pause_question = Some((op, purpose));
            return;
        }
        self.waiting = Some(self.store.queue(op, purpose));
    }

    pub(super) fn fetch(&mut self, op: Op, purpose: Purpose) {
        self.show(Dialog::Fetch);
        self.submit(op, purpose);
    }
    pub(super) fn show(&mut self, dialog: Dialog) {
        self.pause_question = None;
        self.dialog_id += 1;
        self.dialog = Some(dialog);
        self.dialog_issue = None;
        self.waiting = None;
    }

    pub(super) fn dismiss(&mut self) {
        self.pause_question = None;
        self.end_capture();
        self.dialog_id += 1;
        self.dialog = None;
        self.dialog_issue = None;
        self.waiting = None;
    }

    pub(super) fn modal(&mut self, ctx: &Context) {
        if let Some(id) = self.catalog.restore_focus.take()
            && self.dialog.is_none()
        {
            ctx.memory_mut(|m| m.request_focus(id));
        }
        // Merge confirmed starts even when the catalog page is closed.
        self.sync_catalog_context();
        // Keep the previous editor and the outstanding request token intact.
        if self.quit_requested {
            let result = modal_shell(ctx, egui::Id::new("quit")).show(ctx, |ui| {
                ui.set_width((ctx.content_rect().width() - 80.).clamp(1., 410.));
                self.confirm(ui, &Confirm::Quit)
            });
            if result.inner || result.should_close() {
                self.quit_requested = false;
                if !result.inner && result.should_close() {
                    self.restart = None;
                }
            }
            return;
        }
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let l = self.prefs.lang;
        let key = self.dialog_id;
        if let Dialog::Server(picker) = &mut dialog
            && picker.focus
        {
            picker.previous_focus = ctx.memory(|m| m.focused());
        }
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let asking = self.pause_question.is_some();
        let width: f32 = match &dialog {
            Dialog::Confirm(_) => 410.,
            _ => 492.,
        };
        let compact = ctx.content_rect().height() < 600.;
        let vertical_margin = if matches!(dialog, Dialog::Exception(_)) {
            if compact { 36. } else { 64. }
        } else if compact {
            62.
        } else {
            100.
        };
        let limits = ctx.content_rect().size() - vec2(104., vertical_margin);
        let rt = crate::design::themes::ThemeRuntime::get(ctx);
        let id = egui::Id::new(("dialog", key));
        let area = egui::Modal::default_area(id)
            .default_size(vec2(width.min(limits.x) + 50., limits.y + 46.));
        let out = modal_shell(ctx, id).area(area).show(ctx, |ui| {
            let width = width.min(limits.x);
            ui.set_width(width);
            ui.set_max_height(limits.y);
            if compact {
                ui.spacing_mut().item_spacing.y = rt.item_gap[1] * 0.75;
            }
            let mut close = false;
            let busy = self.waiting.is_some();
            let pending = busy && !matches!(dialog, Dialog::Fetch);
            c::vertical_scroll()
                .id_salt(("body", key))
                .auto_shrink([false, true])
                .max_height(
                    (ui.available_height()
                        - if busy {
                            ui.spacing().interact_size.y + ui.spacing().item_spacing.y
                        } else {
                            0.
                        }
                        - if self.dialog_issue.is_some() {
                            2. * ui.text_style_height(&egui::TextStyle::Body)
                                + ui.spacing().item_spacing.y
                        } else {
                            0.
                        })
                    .max(80.),
                )
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add_enabled_ui(!pending, |ui| {
                        close = if asking {
                            self.confirm_pause(ui, &dialog)
                        } else {
                            self.dialog_body(ui, &mut dialog, busy)
                        };
                    });
                });
            if let Some(issue) = self.dialog_issue {
                let p = Palette::get(ui);
                ui.add_space(6.);
                egui::Frame::new()
                    .fill(p.panel)
                    .corner_radius(rt.radius)
                    .inner_margin(egui::Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            c::glyph(ui, Icon::Warning, 16., p.error);
                            ui.add(
                                egui::Label::new(RichText::new(l.error(issue)).color(p.error))
                                    .wrap(),
                            );
                        });
                    });
            }
            if busy {
                c::caption(ui, l.t("Ожидание ответа ядра…", "Waiting for core…"));
            }
            close
        });
        if self.dialog_id != key {
            return;
        }
        if asking && out.should_close() && !matches!(dialog, Dialog::Progress) {
            self.pause_question = None;
            self.dialog = Some(dialog);
        } else if (asking || self.pause_question.is_none())
            && (self.waiting.is_none() || matches!(dialog, Dialog::Fetch))
            && (out.inner || out.should_close())
        {
            if let Dialog::Server(picker) = &dialog
                && let Some(id) = picker.previous_focus
                && escape
            {
                self.catalog.restore_focus = Some(id);
                ctx.request_repaint();
            }
            self.dismiss();
        } else {
            self.dialog = Some(dialog);
        }
    }

    fn confirm_pause(&mut self, ui: &mut Ui, dialog: &Dialog) -> bool {
        let l = self.prefs.lang;
        c::section(
            ui,
            l.t("Сохранить и переподключиться?", "Save and reconnect?"),
        );
        c::secondary(ui, l.t(
            "Ядро остановит соединение, применит изменения и попробует подключиться снова. Если остановить соединение не удастся, данные останутся без изменений.",
            "The core will stop the connection, apply the edit and try to reconnect. If the stop fails, the edit will not be sent.",
        ));
        let save = l.t("Сохранить и переподключиться", "Save and reconnect");
        match dialog_buttons(ui, l, save, true, false) {
            Decision::Submit => {
                if let Some((op, purpose)) = self.pause_question.take() {
                    match self.store.pause_for_edit(op, purpose) {
                        Ok(token) => self.waiting = Some(token),
                        Err(issue) => self.dialog_issue = Some(issue),
                    }
                }
            }
            Decision::Cancel => {
                self.pause_question = None;
                return matches!(dialog, Dialog::Progress);
            }
            _ => {}
        }
        false
    }

    fn dialog_body(&mut self, ui: &mut Ui, dialog: &mut Dialog, busy: bool) -> bool {
        let l = self.prefs.lang;
        match dialog {
            Dialog::Shortcuts => self.shortcut_guide(ui),
            Dialog::Answer(form) => self.edit_answer(ui, form),
            Dialog::Backups(list) => self.backups(ui, list),
            Dialog::Restore(restore) => self.restore(ui, restore),
            Dialog::OtpList(entries) => self.otp_entries(ui, entries),
            Dialog::ChooseKeys(entries, selected) => self.choose_keys(ui, entries, selected),
            Dialog::OtpCode(code) => self.otp_code(ui, code),
            Dialog::OtpNew(form) => self.create_otp(ui, form),
            Dialog::Keys(keys, reveal) => self.show_keys(ui, keys, reveal),
            Dialog::Progress => {
                if busy {
                    false
                } else {
                    c::plain(ui, l.close(), None).clicked()
                }
            }
            Dialog::RouteForm(form) => self.route_editor(ui, form),
            Dialog::Rule(form) => self.rule_editor(ui, form),
            Dialog::Inspect(form) => self.inspect_editor(ui, form),
            Dialog::Confirm(action) => self.confirm(ui, action),
            Dialog::Server(picker) => self.picker(ui, picker, true),
            Dialog::Route(picker) => self.picker(ui, picker, false),
            Dialog::Fetch => dialog_header(ui, l, l.t("Загрузка", "Loading")),
            Dialog::Selector(form) => self.selector_inspector(ui, form),
            Dialog::Archive(form) => self.archive(ui, form),
            Dialog::RuleSets(form) => self.rule_sets(ui, form),
            Dialog::Profile(form) => self.profile_editor(ui, form),
            Dialog::Group(form) => self.group_editor(ui, form),
            Dialog::Import(form) => self.import_editor(ui, form),
            Dialog::Export(form) => self.export_editor(ui, form),
            Dialog::Move(ids, group, copy) => self.move_editor(ui, ids, group, *copy),
            Dialog::Test(ids, kind, url_input, url_error) => {
                if *kind == dto::TestKind::Tcp
                    && ids
                        .iter()
                        .any(|id| self.store.profile(*id).is_some_and(|p| !p.supports_tcp()))
                {
                    c::caption(ui, self.prefs.lang.t(
                        "TCP недоступен для профилей без отдельного адреса. Выберите URL для проверки всей группы.",
                        "TCP is unavailable for profiles without an individual endpoint. Choose URL to test the whole group.",
                    ));
                }
                self.test_editor(ui, ids, kind, url_input, url_error)
            }
            Dialog::RouteImport(form) => self.route_import_editor(ui, form),
            Dialog::Exception(form) => self.exception_editor(ui, form),
        }
    }

    fn confirm(&mut self, ui: &mut Ui, action: &Confirm) -> bool {
        let l = self.prefs.lang;
        let (title, body, label) = match action {
            Confirm::DeleteOtp(_, name) => (
                l.t("Удалить ключ OTP?", "Delete OTP key?"),
                name.clone(),
                l.delete(),
            ),
            Confirm::DeleteRoute(id) => (
                l.t("Удалить маршрут?", "Delete routing profile?"),
                self.store
                    .route(*id)
                    .map(|r| r.name.clone())
                    .unwrap_or_default(),
                l.delete(),
            ),
            Confirm::DeleteRule(_, _, rule) => (
                l.t("Удалить правило?", "Delete rule?"),
                routing::rule_text(l, rule).0,
                l.delete(),
            ),
            Confirm::Restart(_) => (
                l.t("Переподключиться?", "Reconnect?"),
                l.t(
                    "Текущее соединение прервётся.",
                    "The current connection will stop.",
                )
                .into(),
                l.t("Переподключить", "Reconnect"),
            ),
            Confirm::Quit => (
                match self.restart {
                    Some(Restart::Core) => l.t("Перезапустить ядро?", "Restart core?"),
                    Some(Restart::App) => l.t("Перезапустить Vaelis?", "Restart Vaelis?"),
                    None => l.t("Выйти из Vaelis?", "Quit Vaelis?"),
                },
                {
                    let mut text = Vec::new();
                    if self.store.link.running() && !self.backend.demo() {
                        text.push(l.t(
                            "Ядро остановит соединение и восстановит сетевые настройки.",
                            "The core will disconnect and restore network settings.",
                        ));
                    }
                    if self.unsaved() {
                        text.push(l.t("Несохранённые изменения будут потеряны. Нажмите «Отмена», чтобы вернуться к редактированию.","Unsaved edits will be lost. Choose Cancel to return to the editor."));
                    }
                    text.join(" ")
                },
                if self.restart.is_some() {
                    l.t("Перезапустить", "Restart")
                } else {
                    l.t("Выйти", "Quit")
                },
            ),
            Confirm::DeleteProfiles(ids) => (
                l.t("Удалить профили?", "Delete profiles?"),
                format!(
                    "{} {}. {}",
                    l.t("Выбрано", "Selected"),
                    ids.len(),
                    l.t("Отменить удаление нельзя.", "This cannot be undone.")
                ),
                l.delete(),
            ),
            Confirm::Prune { id, unavailable } => {
                let name = self
                    .store
                    .group(*id)
                    .map(|g| g.name.as_str())
                    .unwrap_or_default();
                let (title, reason) = if *unavailable {
                    (l.t("Удалить недоступные профили?", "Delete unavailable profiles?"),
                     l.t("Будут удалены профили с неудачной последней проверкой. Непроверенные останутся.", "Profiles that failed their latest test will be removed. Untested profiles will remain."))
                } else {
                    (
                        l.t("Удалить дубликаты?", "Delete duplicates?"),
                        l.t(
                            "Ядро оставит первый профиль в каждой группе совпадений.",
                            "The core will keep the first of each set of matching profiles.",
                        ),
                    )
                };
                (
                    title,
                    format!(
                        "«{name}». {reason} {}",
                        l.t("Удаление необратимо.", "This cannot be undone.")
                    ),
                    l.delete(),
                )
            }
            Confirm::DeleteGroup(id) => (
                l.t("Удалить группу?", "Delete group?"),
                self.store
                    .group(*id)
                    .map(|g| g.name.clone())
                    .unwrap_or_default(),
                l.delete(),
            ),
            Confirm::ResetTraffic(id) => (
                l.t("Сбросить счётчики трафика?", "Reset traffic counters?"),
                self.store
                    .profile(*id)
                    .map(|p| p.label(l).short_label)
                    .unwrap_or_default(),
                l.t("Сбросить", "Reset"),
            ),
            Confirm::ImportOtp(_) => (
                l.t("Импортировать ключи OTP?", "Import OTP keys?"),
                l.t(
                    "Ядро добавит все ключи из этого источника в хранилище.",
                    "The core will add all keys from this source to storage.",
                )
                .into(),
                l.add(),
            ),
            Confirm::InstallUpdate(pkg) => (
                l.t("Установить обновление?", "Install update?"),
                format!(
                    "Vaelis v{} ({}). {}",
                    pkg.version,
                    pkg.asset_name,
                    if pkg.is_installer {
                        l.t(
                            "Контрольная сумма SHA-256 подтверждена. Приложение закроется и запустит установщик.",
                            "SHA-256 checksum verified. Vaelis will close and launch the installer.",
                        )
                    } else {
                        l.t(
                            "Контрольная сумма SHA-256 подтверждена. Приложение закроется, обновит файлы на месте и запустится снова.",
                            "SHA-256 checksum verified. Vaelis will close, apply files in place, and relaunch.",
                        )
                    }
                ),
                l.t("Установить", "Install"),
            ),
        };
        c::section(ui, title);
        ui.add_space(8.);
        c::secondary(ui, body);
        if let Confirm::Restart(plan) = action
            && let Some(profile) = self.store.profile(plan.profile_id)
        {
            c::server_identity(
                ui,
                Palette::get(ui).panel,
                &profile.label(l),
                l,
                self.store.group(profile.group).map(|g| g.name.as_str()),
                c::server_high_contrast(&self.prefs.theme_preset),
            );
        }
        match dialog_buttons(
            ui,
            l,
            label,
            true,
            !matches!(
                action,
                Confirm::Restart(_) | Confirm::ImportOtp(_) | Confirm::InstallUpdate(_)
            ),
        ) {
            Decision::Submit => {
                match action {
                    Confirm::Quit => {
                        self.dismiss();
                        self.store.shutdown();
                    }
                    Confirm::DeleteOtp(id, _) => {
                        self.submit(Op::OtpDelete { id: *id }, Purpose::OtpMutation)
                    }
                    Confirm::DeleteRoute(id) => {
                        self.submit(Op::DeleteRoute { id: *id }, Purpose::Mutate)
                    }
                    Confirm::DeleteRule(id, n, rule) => self.remove_rule(*id, *n, rule),
                    Confirm::Restart(plan) => self.request_start(plan.clone()),
                    Confirm::DeleteProfiles(ids) => {
                        self.submit(Op::DeleteProfiles { ids: ids.clone() }, Purpose::Mutate)
                    }
                    Confirm::Prune { id, unavailable } => {
                        let group_id = *id;
                        let op = if *unavailable {
                            Op::RemoveUnavailable { group_id }
                        } else {
                            Op::Deduplicate { group_id }
                        };
                        self.submit(op, Purpose::Prune);
                    }
                    Confirm::DeleteGroup(id) => {
                        self.submit(Op::DeleteGroup { id: *id }, Purpose::Mutate)
                    }
                    Confirm::ResetTraffic(id) => {
                        self.submit(Op::ResetTraffic { profile_id: *id }, Purpose::Mutate)
                    }
                    Confirm::ImportOtp(data) => {
                        self.submit(credentials::import(data.clone()), Purpose::OtpMutation)
                    }
                    Confirm::InstallUpdate(pkg) => self.apply_downloaded_update(pkg.as_ref()),
                }
                true
            }
            Decision::Cancel => {
                if matches!(action, Confirm::Quit) {
                    self.restart = None;
                }
                true
            }
            _ => false,
        }
    }
    pub(super) fn quick_server(&mut self, ctx: &Context, id: Id, connect: bool) {
        if !self.store.link.ready()
            || !self
                .store
                .profile(id)
                .is_some_and(|p| self.store.group(p.group).is_some_and(|g| !g.archived))
        {
            return;
        }
        let plan = Start {
            profile_id: id,
            ..self.current_plan()
        };
        if !connect {
            self.store.link.selected = Some(id);
            self.store.link.desired.profile_id = id;
        } else if !self.store.link.running() {
            self.request_start(plan);
        } else if self.store.link.runtime.profile_id != Some(id) {
            self.set_plan(ctx, plan);
        }
    }

    fn picker(&mut self, ui: &mut Ui, picker: &mut Picker, server: bool) -> bool {
        let l = self.prefs.lang;
        let p = Palette::get(ui);
        let label = if server {
            Action::Server.label(l)
        } else {
            Action::Route.label(l)
        };
        let mut close = dialog_header(ui, l, label);
        let width = ui.available_width();

        let search = c::search(
            ui,
            l,
            &mut picker.filter.text,
            if server {
                l.t("Название, адрес или протокол", "Name, address or protocol")
            } else {
                l.name()
            },
            width,
            &mut picker.focus,
        );
        if search.changed() {
            picker.cursor = None;
        }
        self.catalog.refresh_groups(&self.store);
        let groups = &self.catalog.groups;
        let hc = c::server_high_contrast(&self.prefs.theme_preset);
        let rt = crate::design::themes::ThemeRuntime::get(ui.ctx());
        let row_height = if server {
            rt.server_height(hc)
        } else {
            rt.pair_height()
        };
        let route_indices = if server {
            if picker.index.update(
                &self.store.profiles,
                &picker.filter,
                groups,
                &self.catalog.archived_groups,
            ) {
                let context = self.catalog.filter.group.or(self.prefs.last_subscription);
                let recent = &self.store.recent_profile_ids;
                picker.index.rows.sort_by_key(|&i| {
                    let p = &self.store.profiles[i];
                    if p.favorite {
                        0
                    } else if recent.contains(&p.id) {
                        1
                    } else if Some(p.group) == context {
                        2
                    } else {
                        3
                    }
                });
                picker.cursor = None;
            }
            Vec::new()
        } else {
            let q = picker.filter.text.to_lowercase();
            self.store
                .routes
                .iter()
                .enumerate()
                .filter(|(_, route)| route.name.to_lowercase().contains(&q))
                .map(|(i, _)| i)
                .collect::<Vec<_>>()
        };
        let rows = if server {
            &picker.index.rows
        } else {
            &route_indices
        };
        let current = if server {
            self.store.link.current()
        } else {
            self.store.link.desired.route_id
        };
        let mut inspect = None;
        let mut connect = false;
        let mut choose = None;
        if rows.is_empty() {
            c::empty(
                ui,
                Icon::Search,
                l.t("Ничего не найдено", "No matches"),
                l.t("Измените запрос.", "Try a different search."),
            );
        } else {
            let step = ui.input(|i| {
                if i.key_pressed(egui::Key::ArrowDown) {
                    1
                } else if i.key_pressed(egui::Key::ArrowUp) {
                    -1
                } else {
                    0
                }
            });
            if step != 0 {
                picker.cursor = Some(
                    picker
                        .cursor
                        .map(|n| n.saturating_add_signed(step))
                        .unwrap_or(0)
                        .min(rows.len() - 1),
                );
            }
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter))
                && (search.has_focus() || search.lost_focus());
            let mut scroll = c::vertical_scroll()
                .id_salt("quick")
                .max_height(ui.available_height().clamp(row_height, 306.))
                .auto_shrink([false, true]);
            let stride = row_height + ui.spacing().item_spacing.y;
            if step != 0 {
                scroll = scroll.vertical_scroll_offset(
                    picker.cursor.unwrap_or_default().saturating_sub(2) as f32 * stride,
                );
            }
            if search.changed() {
                scroll = scroll.vertical_scroll_offset(0.);
            }
            if enter {
                connect = server;
                let i = rows[picker.cursor.unwrap_or_default().min(rows.len() - 1)];
                choose = Some(if server {
                    self.store.profiles[i].id
                } else {
                    self.store.routes[i].id
                });
            }
            scroll.show_rows(ui, row_height, rows.len(), |ui, range| {
                for n in range {
                    let i = rows[n];
                    if server {
                        let profile = &self.store.profiles[i];
                        let label = profile.label(l);
                        let group = groups.get(&profile.group).map(String::as_str);
                        let ping = l.latency(profile.latency, profile.unavailable);
                        let (rect, r) = ui.allocate_exact_size(
                            vec2(ui.available_width(), row_height),
                            Sense::click(),
                        );
                        let selected = current == Some(profile.id);
                        r.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::WidgetType::SelectableLabel,
                                true,
                                selected,
                                format!(
                                    "{} {} {ping}",
                                    label.short_label,
                                    group.unwrap_or_default()
                                ),
                            )
                        });
                        let bg = c::row_background(ui, &r, picker.cursor.unwrap_or_default() == n);
                        let ping_w = c::text_width(ui, &ping, body(rt.body_size)) + 8.;
                        let area = c::column(rect, 8., (rect.width() - ping_w - 18.).max(0.));
                        let mut identity = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(area)
                                .layout(egui::Layout::top_down(Align::Min)),
                        );
                        identity.set_clip_rect(ui.clip_rect().intersect(area));
                        c::server_identity(
                            &mut identity,
                            if bg == Color32::TRANSPARENT {
                                p.panel
                            } else {
                                bg
                            },
                            &label,
                            l,
                            group,
                            hc,
                        );
                        c::clipped(
                            ui,
                            c::column(rect, rect.width() - ping_w - 6., ping_w),
                            &ping,
                            body(rt.body_size),
                            p.subtle,
                            Align::RIGHT,
                        );
                        if r.clicked() {
                            inspect = Some((profile.id, profile.group));
                        }

                        continue;
                    }
                    let (id, name, description, value) = {
                        let route = &self.store.routes[i];
                        (
                            route.id,
                            route.name.as_str(),
                            format!("{}   {}", l.t("Правил", "Rules"), route.count),
                            if route.remote {
                                l.t("Подписка", "Remote").into()
                            } else {
                                String::new()
                            },
                        )
                    };
                    let (rect, r) = ui.allocate_exact_size(
                        vec2(ui.available_width(), row_height),
                        Sense::click(),
                    );
                    r.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            true,
                            current == Some(id),
                            format!("{name} {description} {value}"),
                        )
                    });
                    c::row_background(ui, &r, picker.cursor == Some(n));
                    if current == Some(id) {
                        icons::paint(
                            ui.painter(),
                            Rect::from_center_size(
                                pos2(rect.left() + 16., rect.center().y),
                                Vec2::splat(18. * rt.scale),
                            ),
                            Icon::Check,
                            IconStyle {
                                active: true,
                                high_contrast: high_contrast_palette(&p),
                                ..IconStyle::new(p.tint)
                            },
                        );
                    }
                    let mut text = rect.shrink2(vec2(33., 0.));
                    let value_width = (100. * rt.scale).min(rect.width() * 0.4);
                    text.max.x = rect.right() - value_width - 16.;
                    c::pair(ui, text, name, &description, false);
                    c::clipped(
                        ui,
                        c::column(rect, rect.width() - value_width - 12., value_width),
                        &value,
                        body(rt.body_size),
                        p.subtle,
                        Align::RIGHT,
                    );
                    let r = r.on_hover_text(format!("{name} · {description} {value}"));
                    if r.clicked() {
                        choose = Some(id);
                    }
                }
            });
        }
        if let Some((id, group)) = inspect {
            self.reveal_server(id, group);
            return true;
        }
        c::rule(ui);
        if server && let Some(&i) = rows.get(picker.cursor.unwrap_or_default()) {
            let id = self.store.profiles[i].id;
            ui.add_enabled_ui(self.store.link.ready(), |ui| {
                ui.horizontal_wrapped(|ui| {
                    if c::primary(ui, l.connect(), Some(Icon::Power)).clicked() {
                        choose = Some(id);
                        connect = true;
                    }
                    if c::quiet(ui, l.t("Только выбрать", "Select only")).clicked() {
                        choose = Some(id);
                    }
                });
            });
        }
        if c::quiet(
            ui,
            if server {
                l.t("Все профили", "All profiles")
            } else {
                l.t("Управлять маршрутами", "Manage routes")
            },
        )
        .clicked()
        {
            if server {
                self.catalog.filter = Filter::default();
                self.catalog.selection.clear();
            }
            self.go(if server { Page::Profiles } else { Page::Routes });
            close = true;
        }
        if let Some(id) = choose {
            if server {
                self.quick_server(ui.ctx(), id, connect);
            } else if Some(id) != current {
                let mut plan = self.current_plan();
                plan.route_id = Some(id);
                self.set_plan(ui.ctx(), plan);
            }
            close = true;
        }
        close
    }
}

pub(super) fn dialog_header(ui: &mut Ui, l: Lang, title: &str) -> bool {
    let close = c::line(ui, 32., |ui| {
        c::section(ui, title);
        c::trailing(ui, |ui| c::tool(ui, Icon::Close, l.close()).clicked())
    });
    ui.add_space(8.);
    close
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Decision {
    None,
    Cancel,
    Submit,
}

pub(super) fn dialog_buttons(
    ui: &mut Ui,
    l: Lang,
    label: &str,
    enabled: bool,
    danger: bool,
) -> Decision {
    ui.add_space(20.);
    c::line(ui, 32., |ui| {
        c::trailing(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 10.;
            let mut action = Decision::None;
            ui.add_enabled_ui(enabled, |ui| {
                if c::button(
                    ui,
                    label,
                    None,
                    if danger {
                        c::Kind::Danger
                    } else {
                        c::Kind::Primary
                    },
                )
                .clicked()
                {
                    action = Decision::Submit;
                }
            });
            if c::plain(ui, l.cancel(), None).clicked() {
                action = Decision::Cancel;
            }
            action
        })
    })
}
