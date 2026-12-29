//! Snapshots belong to the core's private data directory. The client sees
//! timestamps and sizes only. Restore never runs as a side effect of a click
//! on a backup and never stops a running connection.
use super::*;
use crate::design::icons::Icon;
use dto::{BackupInfo, BackupPart};

pub(super) struct Restore {
    at: i64,
    bytes: u64,
    parts: Vec<BackupPart>,
}

pub(super) fn date(at: i64) -> String {
    time::OffsetDateTime::from_unix_timestamp(at)
        .map(|t| {
            format!(
                "{:02}.{:02}.{}   {:02}:{:02}:{:02} UTC",
                t.day(),
                u8::from(t.month()),
                t.year(),
                t.hour(),
                t.minute(),
                t.second()
            )
        })
        .unwrap_or_else(|_| at.to_string())
}

impl App {
    fn storage_ready(&self, ui: &mut Ui) -> bool {
        let l = self.prefs.lang;
        if self.store.link.phase != Phase::Idle || !self.store.jobs.is_empty() {
            c::secondary(
                ui,
                l.t(
                    "Отключитесь и дождитесь завершения задач ядра.",
                    "Disconnect and wait for core jobs to finish.",
                ),
            );
            return false;
        }
        if self
            .settings
            .draft
            .as_ref()
            .is_some_and(settings::Draft::changed)
        {
            c::secondary(
                ui,
                l.t(
                    "Сначала сохраните или отмените изменения в настройках.",
                    "Save or cancel your settings changes first.",
                ),
            );
            return false;
        }
        true
    }

    pub(super) fn backups(&mut self, ui: &mut Ui, list: &[BackupInfo]) -> bool {
        let l = self.prefs.lang;
        if dialog_header(ui, l, l.t("Резервные копии", "Backups")) {
            return true;
        }
        c::secondary(
            ui,
            if self.backend.demo() {
                l.t(
                    "Демокопии хранятся в памяти до выхода из приложения.",
                    "Demo backups are kept in memory until the app quits.",
                )
            } else {
                l.t(
                    "Ядро хранит копии локально. При восстановлении можно выбрать разделы.",
                    "The core keeps backups locally. You can choose which sections to restore.",
                )
            },
        );
        let ready = self.storage_ready(ui);
        ui.add_enabled_ui(ready, |ui| {
            ui.add_space(6.);
            if c::primary(ui, l.t("Создать копию", "Create backup"), Some(Icon::Plus)).clicked()
            {
                self.submit(Op::Backup {}, Purpose::Backup);
            }
            ui.add_space(8.);
            if !list.is_empty() {
                c::rule(ui);
            }
            ScrollArea::vertical()
                .max_height(296.)
                .id_salt("copies")
                .show_rows(ui, 40., list.len(), |ui, range| {
                    for i in range {
                        let info = &list[i];
                        let size = if self.backend.demo() {
                            l.demo().into()
                        } else {
                            l.bytes(info.bytes)
                        };
                        if c::action_row(ui, Icon::Archive, &date(info.at), &size).clicked() {
                            self.show(Dialog::Restore(Restore {
                                at: info.at,
                                bytes: info.bytes,
                                parts: vec![],
                            }));
                        }
                    }
                });
        });
        false
    }

    pub(super) fn restore(&mut self, ui: &mut Ui, form: &mut Restore) -> bool {
        let l = self.prefs.lang;
        if dialog_header(ui, l, l.t("Восстановить из копии?", "Restore from backup?"))
        {
            return true;
        }
        c::secondary(
            ui,
            format!("{} ? {}", l.t("Дата копии", "Backup date"), date(form.at)),
        );
        if !self.backend.demo() {
            c::secondary(
                ui,
                format!(
                    "{} ? {}",
                    l.t("Размер всей копии", "Total backup size"),
                    l.bytes(form.bytes)
                ),
            );
        }
        let mut selected_names = Vec::new();
        ui.add_space(6.);
        for (part, name) in [
            (
                BackupPart::Profiles,
                l.t("Профили и группы", "Profiles and groups"),
            ),
            (BackupPart::Routes, Page::Routes.name(l)),
            (BackupPart::Settings, l.t("Настройки ядра", "Core settings")),
            (
                BackupPart::Traffic,
                l.t("Статистика трафика", "Traffic history"),
            ),
            (BackupPart::Otp, l.t("Ключи OTP", "OTP keys")),
        ] {
            let mut selected = form.parts.contains(&part);
            if c::checkbox(ui, &mut selected, name).changed() {
                form.parts.retain(|p| *p != part);
                if selected {
                    form.parts.push(part);
                }
            }
            if selected {
                selected_names.push(name);
            }
        }
        ui.add_space(6.);
        if selected_names.is_empty() {
            c::secondary(
                ui,
                l.t(
                    "Выберите разделы для замены.",
                    "Select sections to replace.",
                ),
            );
        } else {
            c::secondary(
                ui,
                format!(
                    "{} ({}/{}) ? {}",
                    l.t("Будут заменены целиком", "Will be replaced in full"),
                    selected_names.len(),
                    BackupPart::ALL.len(),
                    selected_names.join(", "),
                ),
            );
        }
        c::secondary(ui, l.t(
            "Перед восстановлением ядро автоматически создаст резервную копию текущих данных для отката.",
            "Before restoring, the core automatically backs up the current data for rollback.",
        ));
        let ready = self.storage_ready(ui);
        match dialog_buttons(
            ui,
            l,
            l.t("Восстановить", "Restore"),
            ready && !form.parts.is_empty(),
            true,
        ) {
            Decision::Submit => self.submit(
                Op::Restore {
                    at: form.at,
                    parts: form.parts.clone(),
                },
                Purpose::Restore,
            ),
            Decision::Cancel => self.fetch(Op::Backups {}, Purpose::Backups),
            _ => {}
        }
        false
    }

    pub(super) fn after_restore(&mut self, undo: BackupInfo) {
        self.settings.draft = None;
        self.activity = activity::Activity::default();
        self.catalog = catalog::Catalog::default();
        self.store.test_results.clear();
        self.routing = routing::Routing::default();
        self.route_view = None;
        self.dismiss();
        self.flash(format!(
            "{}  {}",
            self.prefs.lang.t(
                "Данные восстановлены. Предыдущая версия",
                "Restored. Previous version"
            ),
            date(undo.at)
        ));
    }
}
