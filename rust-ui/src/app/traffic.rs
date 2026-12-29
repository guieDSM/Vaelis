//! Profile and application totals are independent views of the same bytes.
//! Retain a fixed end time while paging and drill into the same interval.
use super::*;
use dto::{Subject, TrafficRow, TrafficScope};

const PAGE: u16 = 128;

pub(super) struct Traffic {
    scope: TrafficScope,
    subject: Option<Subject>,
    days: u8,
    until: i64,
    offset: u32,
    updated_at: Option<i64>,
    has_more: bool,
    rows: Vec<TrafficRow>,
    history: Vec<dto::Bucket>,
    pub request: Option<u64>,
}

impl Default for Traffic {
    fn default() -> Self {
        Self {
            scope: TrafficScope::Profiles,
            subject: None,
            days: 1,
            until: dto::now(),
            offset: 0,
            updated_at: None,
            has_more: false,
            rows: vec![],
            history: vec![],
            request: None,
        }
    }
}

impl Traffic {
    fn from(&self) -> i64 {
        self.until - i64::from(self.days) * 86_400
    }

    fn load(&mut self, store: &mut Store, reset: bool) {
        if reset {
            self.until = dto::now();
            self.offset = 0;
        }
        self.updated_at = None;
        self.rows.clear();
        self.has_more = false;
        self.history.clear();
        self.request = None;
        if !store.link.ready() {
            return;
        }
        let until = self.until;
        let from = self.from();
        let command = match self.subject.clone() {
            Some(subject) => Op::History {
                subject,
                from,
                until,
            },
            None => Op::Traffic {
                scope: self.scope,
                from,
                until,
                offset: self.offset,
                limit: PAGE,
            },
        };
        self.request = Some(store.queue(command, Purpose::History));
    }

    pub fn accept(&mut self, id: u64, reply: Reply) -> Checked<()> {
        if self.request != Some(id) {
            return Ok(());
        }
        self.request = None;
        match reply {
            Reply::History(rows) if self.subject.is_some() => self.history = rows,
            Reply::Traffic(page) if self.subject.is_none() => {
                self.has_more = page.has_more;
                self.rows = page.rows;
            }
            _ => return Err(Issue::Protocol),
        }
        self.updated_at = Some(dto::now());
        Ok(())
    }
}

pub(super) fn utc_datetime(seconds: i64) -> String {
    time::OffsetDateTime::from_unix_timestamp(seconds)
        .map(|v| {
            format!(
                "{} {:02}:{:02}:{:02}",
                v.date(),
                v.hour(),
                v.minute(),
                v.second()
            )
        })
        .unwrap_or_else(|_| "—".into())
}

fn profile_name(id: Id, name: Option<&str>, l: Lang) -> String {
    name.filter(|name| !name.trim().is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{} #{id}", l.t("Удалённый профиль", "Deleted profile")))
}

fn subject_name(store: &Store, subject: &Subject, l: Lang) -> String {
    match subject {
        Subject::Profile(id) => profile_name(
            *id,
            store
                .profile(*id)
                .filter(|p| p.id == *id)
                .map(|p| p.label(l).short_label)
                .as_deref(),
            l,
        ),
        Subject::App(app) => app.rsplit(['\\', '/']).next().unwrap_or(app).to_owned(),
    }
}

impl App {
    pub(super) fn start_traffic(&mut self, subject: Option<Subject>) {
        let scope = if matches!(subject, Some(Subject::App(_))) {
            TrafficScope::Apps
        } else {
            TrafficScope::Profiles
        };
        self.activity.traffic = Traffic {
            subject,
            scope,
            ..Default::default()
        };
        self.activity.traffic.load(&mut self.store, true);
    }

    pub(super) fn traffic_view(&mut self, ui: &mut Ui) {
        let l = self.prefs.lang;
        let p = Palette::get(ui);
        let a = &mut self.activity.traffic;
        let mut reset = false;
        let mut back = false;
        c::line(ui, 36., |ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            if let Some(subject) = &a.subject {
                back = c::tool(
                    ui,
                    crate::design::icons::Icon::ArrowLeft,
                    l.t("К списку", "Back to list"),
                )
                .clicked();
                let name = subject_name(&self.store, subject, l);
                ui.add_sized(
                    [ui.available_width() - 310., 30.],
                    egui::Label::new(name).truncate(),
                );
            } else {
                reset |= c::choice(
                    ui,
                    &mut a.scope,
                    TrafficScope::Profiles,
                    Page::Profiles.name(l),
                );
                reset |= c::choice(
                    ui,
                    &mut a.scope,
                    TrafficScope::Apps,
                    l.t("Приложения", "Applications"),
                );
            }
            c::trailing(ui, |ui| {
                reset |= c::tool(ui, crate::design::icons::Icon::Refresh, l.refresh()).clicked();
                for (n, label) in [
                    (90, l.t("90 дн.", "90d")),
                    (30, l.t("30 дн.", "30d")),
                    (7, l.t("7 дн.", "7d")),
                    (1, l.t("24 ч", "24h")),
                ] {
                    reset |= c::choice(ui, &mut a.days, n, label);
                }
            });
        });
        if back {
            a.subject = None;
        }
        if reset || back {
            a.load(&mut self.store, reset);
            return;
        }
        c::secondary(
            ui,
            format!(
                "{} · {} – {} UTC",
                l.t("Период", "Period"),
                utc_datetime(a.from()),
                utc_datetime(a.until)
            ),
        );
        if let Some(updated) = a.updated_at {
            c::secondary(
                ui,
                format!(
                    "{} · {} UTC",
                    l.t("Обновлено", "Updated"),
                    utc_datetime(updated)
                ),
            );
        }
        c::secondary(ui, l.t(
            "История клиента за выбранный период. Сеанс учитывает трафик текущего подключения. Квоту учитывает провайдер.",
            "Client history covers the selected period. Session totals cover the current connection. The provider tracks its own quota.",
        ));
        c::secondary(
            ui,
            l.t(
                "↓ Приём · ↑ Отправка · байты (1 КБ = 1024 Б)",
                "↓ Download · ↑ Upload · bytes (1 KB = 1024 B)",
            ),
        );
        if a.request.is_some() {
            c::secondary(ui, l.t("Загрузка статистики…", "Loading traffic…"));
            return;
        }
        if a.subject.is_none() {
            let mut navigate = false;
            c::line(ui, 36., |ui| {
                c::caption(ui, l.t("По объёму трафика", "By traffic volume"));
                c::trailing(ui, |ui| {
                    if a.has_more || a.offset > 0 {
                        ui.add_enabled_ui(a.has_more, |ui| {
                            if c::tool(
                                ui,
                                crate::design::icons::Icon::ChevronRight,
                                l.t("Далее", "Next"),
                            )
                            .clicked()
                            {
                                a.offset += u32::from(PAGE);
                                navigate = true;
                            }
                        });
                        c::caption(ui, format!("{}", a.offset / u32::from(PAGE) + 1));
                        ui.add_enabled_ui(a.offset > 0, |ui| {
                            if c::tool(
                                ui,
                                crate::design::icons::Icon::ChevronLeft,
                                l.t("Назад", "Previous"),
                            )
                            .clicked()
                            {
                                a.offset = a.offset.saturating_sub(u32::from(PAGE));
                                navigate = true;
                            }
                        });
                    }
                    c::caption(ui, l.t("Приём и отправка", "Download and upload"));
                });
            });
            if navigate {
                a.load(&mut self.store, false);
                return;
            }
        }
        if a.history.is_empty() && a.rows.is_empty() {
            c::empty(
                ui,
                crate::design::icons::Icon::Chart,
                l.t("Нет данных за период", "No data for this period"),
                if self.store.settings.stats {
                    l.t(
                        "Выберите другой период или источник.",
                        "Choose another period or source.",
                    )
                } else {
                    l.t(
                        "Сбор статистики выключен в настройках ядра.",
                        "Traffic collection is off in Core settings.",
                    )
                },
            );
            return;
        }
        if a.subject.is_none() {
            c::rule(ui);
            let mut selected = None;
            c::vertical_scroll()
                .id_salt(("traffic", a.offset, a.scope == TrafficScope::Apps))
                .auto_shrink([false, false])
                .show_rows(ui, 40., a.rows.len(), |ui, range| {
                    for n in range {
                        let row = &a.rows[n];
                        let title = subject_name(&self.store, &row.subject, l);
                        let symbol = match row.subject {
                            Subject::App(_) => crate::design::icons::Icon::AppWindow,
                            _ => crate::design::icons::Icon::Globe,
                        };
                        let stats = format!(
                            "↓ {}     ↑ {}",
                            l.bytes(row.bytes.down),
                            l.bytes(row.bytes.up)
                        );
                        let r = c::action_row(ui, symbol, &title, &stats);
                        if r.clicked() {
                            selected = Some(row.subject.clone());
                        }
                        if let Subject::App(path) = &row.subject {
                            r.on_hover_text(path);
                        }
                    }
                });
            if let Some(subject) = selected {
                a.subject = Some(subject);
                a.load(&mut self.store, false);
            }
            return;
        }
        let mut totals = dto::Bytes::default();
        let mut max = 1;
        for bucket in &a.history {
            totals.add_bytes(bucket.bytes);
            max = max.max(bucket.bytes.up.saturating_add(bucket.bytes.down));
        }
        c::line(ui, 48., |ui| {
            c::section(
                ui,
                &format!("↓ {}    ↑ {}", l.bytes(totals.down), l.bytes(totals.up)),
            );
            c::trailing(ui, |ui| {
                c::caption(ui, "UTC");
            });
        });
        c::rule(ui);
        let rt = ThemeRuntime::get(ui.ctx());
        let height = (rt.body_size * 1.65).ceil().max(27.);
        let mono = FontId::monospace(13. * rt.scale);
        let time_w = c::text_width(ui, "00.00   00:00", mono.clone()) + 8.;
        c::vertical_scroll()
            .id_salt("history")
            .auto_shrink([false, false])
            .show_rows(ui, height, a.history.len(), |ui, range| {
                for n in range {
                    let b = &a.history[a.history.len() - 1 - n];
                    let (rect, r) = ui.allocate_exact_size(
                        vec2(ui.available_width() - 5., height),
                        Sense::hover(),
                    );
                    let time = time::OffsetDateTime::from_unix_timestamp(b.start)
                        .map(|v| {
                            format!(
                                "{:02}.{:02}   {:02}:{:02}",
                                v.day(),
                                u8::from(v.month()),
                                v.hour(),
                                v.minute()
                            )
                        })
                        .unwrap_or_default();
                    let value = format!("↓ {}    ↑ {}", l.bytes(b.bytes.down), l.bytes(b.bytes.up));
                    let value_w =
                        (c::text_width(ui, &value, body(rt.body_size)) + 6.).min(rect.width());
                    let time_w = time_w.min(rect.width() - value_w);
                    c::clipped(
                        ui,
                        c::column(rect, 0., time_w),
                        &time,
                        mono.clone(),
                        p.subtle,
                        Align::LEFT,
                    );
                    let chart =
                        c::column(rect, time_w, (rect.width() - time_w - value_w - 8.).max(0.));
                    let mut x = chart.left();
                    for (count, color) in [(b.bytes.down, p.down), (b.bytes.up, p.up)] {
                        let w = chart.width() * count as f32 / max as f32;
                        if w > 0. {
                            ui.painter().rect_filled(
                                Rect::from_min_size(pos2(x, rect.center().y - 4.), vec2(w, 8.)),
                                2,
                                color,
                            );
                        }
                        x += w;
                    }

                    c::clipped(
                        ui,
                        c::column(rect, rect.width() - value_w, value_w),
                        &value,
                        body(rt.body_size),
                        p.text,
                        Align::RIGHT,
                    );
                    r.on_hover_text(format!("{time} UTC   ·   {value}"));
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deleted_profiles_have_localized_id_labels() {
        assert_eq!(profile_name(42, None, Lang::Ru), "Удалённый профиль #42");
        assert_eq!(profile_name(42, Some(" "), Lang::En), "Deleted profile #42");
        assert_eq!(profile_name(42, Some("Work"), Lang::En), "Work");
    }

    #[test]
    fn selected_period_crosses_calendar_boundary_in_utc() {
        let traffic = Traffic {
            until: 86_401,
            days: 1,
            ..Default::default()
        };
        assert_eq!(utc_datetime(traffic.from()), "1970-01-01 00:00:01");
        assert_eq!(utc_datetime(traffic.until), "1970-01-02 00:00:01");
    }

    #[test]
    fn stale_summary_cannot_replace_new_subject() {
        let mut traffic = Traffic {
            request: Some(2),
            subject: Some(Subject::Profile(1)),
            ..Default::default()
        };
        traffic
            .accept(
                1,
                Reply::Traffic(dto::TrafficPage {
                    rows: vec![],
                    has_more: true,
                }),
            )
            .unwrap();
        assert_eq!(traffic.request, Some(2));
        assert!(!traffic.has_more);
        assert!(traffic.updated_at.is_none());
        traffic.accept(2, Reply::History(vec![])).unwrap();
        assert!(traffic.request.is_none());
        assert!(traffic.updated_at.is_some());
    }
}
