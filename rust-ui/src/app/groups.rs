use super::*;
use crate::{
    core_client::dto::{Group, Secret},
    design::{
        icons::{self, Icon, IconStyle},
        themes::{ThemeRuntime, high_contrast_palette},
    },
    forms::GroupForm,
};

#[derive(Clone, Copy)]
enum GroupAction {
    Open,
    Edit,
    Archive,
    Refresh,
    Prune(bool),
    Delete,
    Up,
    Down,
}

impl App {
    pub(super) fn new_group(&mut self, subscription: Option<Secret>) {
        let name = subscription
            .as_ref()
            .and_then(|s| url::Url::parse(&s.0).ok())
            .and_then(|url| url.host_str().map(str::to_owned))
            .unwrap_or_default();
        let auto_refresh = subscription.is_some();
        let group = Group {
            name,
            subscription,
            ..Default::default()
        };
        self.show(Dialog::Group(Box::new(GroupForm {
            group,
            refresh_after_save: auto_refresh,
            ..Default::default()
        })));
    }
    pub(super) fn group_keys(&mut self, ctx: &Context) {
        let key = |k| ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, k));
        if key(egui::Key::F) {
            self.catalog.group_focus = true;
            return;
        }
        if ctx.wants_keyboard_input() {
            return;
        }
        if key(egui::Key::N) {
            self.new_group(None);
        }
        if key(egui::Key::U) {
            self.refresh_subscriptions(ctx);
        }
    }
    pub(super) fn refresh_subscriptions(&mut self, ctx: &Context) {
        let key = egui::Id::new("subscription_refresh_queue");
        if !self.store.link.ready()
            || !self.store.jobs.is_empty()
            || self.store.pending(Purpose::Refresh)
            || ctx
                .data(|data| data.get_temp::<std::collections::VecDeque<dto::Id>>(key))
                .is_some_and(|queue| !queue.is_empty())
        {
            return;
        }
        let queue: std::collections::VecDeque<_> = self
            .store
            .groups
            .iter()
            .filter(|g| g.subscribed && !g.archived)
            .map(|g| g.id)
            .collect();
        ctx.data_mut(|data| data.insert_temp(key, queue));
    }

    pub(super) fn drain_refresh_queue(&mut self, ctx: &Context) -> usize {
        let ready = self.store.link.ready();
        let key = egui::Id::new("subscription_refresh_queue");
        let mut queue = ctx.data_mut(|data| {
            data.get_temp::<std::collections::VecDeque<dto::Id>>(key)
                .unwrap_or_default()
        });
        if ready && self.store.jobs.is_empty() && !self.store.pending(Purpose::Refresh) {
            queue.retain(|id| {
                self.store
                    .group(*id)
                    .is_some_and(|g| g.subscribed && !g.archived)
            });
            if let Some(group_id) = queue.pop_front() {
                self.store.queue(Op::Refresh { group_id }, Purpose::Refresh);
            }
        }
        let queued = queue.len();
        ctx.data_mut(|data| data.insert_temp(key, queue));
        queued
    }

    pub(super) fn groups(&mut self, ui: &mut Ui) {
        let p = Palette::get(ui);
        let l = self.prefs.lang;
        let ready = self.store.link.ready();
        let queued = self.drain_refresh_queue(ui.ctx());
        let can_refresh = ready
            && queued == 0
            && self.store.jobs.is_empty()
            && !self.store.pending(Purpose::Refresh)
            && self
                .store
                .groups
                .iter()
                .any(|g| g.subscribed && !g.archived);
        c::line(ui, 40., |ui| {
            c::title(ui, Page::Groups.name(l));
            c::trailing(ui, |ui| {
                ui.add_enabled_ui(ready, |ui| {
                    if c::primary(ui, l.add(), Some(Icon::Plus)).clicked() {
                        self.new_group(Some(Secret::default()));
                    }
                    if c::plain(ui, l.t("Новая группа", "New group"), Some(Icon::FolderAdd))
                        .clicked()
                    {
                        self.new_group(None);
                    }
                });
                ui.add_enabled_ui(can_refresh, |ui| {
                    if c::tool(
                        ui,
                        Icon::Refresh,
                        l.t("Обновить подписки", "Refresh subscriptions"),
                    )
                    .clicked()
                    {
                        self.refresh_subscriptions(ui.ctx());
                    }
                });
            });
        });
        if queued > 0 {
            ui.label(format!(
                "{} {queued}",
                l.t("В очереди на обновление", "Queued for refresh")
            ));
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        }
        if self.store.pending(Purpose::Refresh) {
            ui.label(l.t(
                "Запросы обновления в очереди или ожидают ответа",
                "Refresh requests queued or awaiting a reply",
            ));
        }
        if !self.store.jobs.is_empty() {
            ui.label(format!(
                "{} {}",
                l.t("Активных фоновых задач", "Active background jobs"),
                self.store.jobs.len()
            ));
        }
        ui.add_space(9.);
        c::line(ui, 36., |ui| {
            let width = ui.available_width();
            c::search(
                ui,
                l,
                &mut self.catalog.group_search,
                l.t("Поиск по группам", "Search groups"),
                (width * 0.55).min(380.),
                &mut self.catalog.group_focus,
            );
            c::trailing(ui, |ui| {
                c::choice(
                    ui,
                    &mut self.catalog.archived,
                    true,
                    l.t("Архив", "Archive"),
                );
                c::choice(
                    ui,
                    &mut self.catalog.archived,
                    false,
                    l.t("Активные", "Active"),
                );
            });
        });
        ui.add_space(8.);
        let q = self.catalog.group_search.to_lowercase();
        let groups = self
            .store
            .groups
            .iter()
            .filter(|g| g.archived == self.catalog.archived && g.name.to_lowercase().contains(&q))
            .collect::<Vec<_>>();
        if groups.is_empty() {
            c::empty(
                ui,
                Icon::Folder,
                l.t("Групп нет", "No groups"),
                if self.catalog.archived {
                    l.t(
                        "Здесь появятся группы, которые вы перенесёте в архив.",
                        "Groups you archive will appear here.",
                    )
                } else {
                    l.t(
                        "Измените запрос или создайте группу.",
                        "Change your search or add a group.",
                    )
                },
            );
            return;
        }
        let mut command = None;
        let now = dto::now();
        let rt = ThemeRuntime::get(ui.ctx());
        let height = (rt.pair_height() + rt.caption_size * 1.6).ceil().max(72.);
        c::vertical_scroll()
            .auto_shrink([false, false])
            .id_salt("groups")
            .show_rows(ui, height, groups.len(), |ui, range| {
                for n in range {
                    let g = groups[n];
                    ui.push_id(g.id, |ui| {
                        c::line(ui, height, |ui| {
                            let w = (ui.available_width() - c::tools_width(ui, 3)).max(0.);
                            let (rect, r) = ui.allocate_exact_size(vec2(w, height), Sense::click());
                            let selected = self.catalog.filter.group == Some(g.id);
                            c::row_background(ui, &r, selected);
                            r.widget_info(|| {
                                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &g.name)
                            });
                            let rt = ThemeRuntime::get(ui.ctx());
                            let hc = high_contrast_palette(&p);
                            let symbol = if g.subscribed {
                                Icon::Subscription
                            } else {
                                Icon::Folder
                            };
                            icons::paint(
                                ui.painter(),
                                Rect::from_center_size(
                                    pos2(rect.left() + 17., rect.center().y),
                                    Vec2::splat(21. * rt.scale),
                                ),
                                symbol,
                                IconStyle {
                                    active: g.subscribed,
                                    high_contrast: hc,
                                    ..IconStyle::new(if g.subscribed { p.tint } else { p.subtle })
                                },
                            );
                            let (quota, expiry) = quota_summary(g, now, l);
                            let mut heading = g.name.clone();
                            if let Some(expiry) = expiry {
                                heading = format!("{expiry} · {heading}");
                            }
                            let details = if g.subscribed {
                                format!(
                                    "{} · {}",
                                    l.profiles(g.count as usize),
                                    age(now, g.last_update, l)
                                )
                            } else {
                                l.t(
                                    "Локальная группа · не перезаписывается при обновлении",
                                    "Local group · preserved during refresh",
                                )
                                .into()
                            };
                            let column = c::column(rect, 40., (w - 48.).max(0.));
                            let pair = if quota.is_some() {
                                column.translate(vec2(0., -10. * rt.scale))
                            } else {
                                column
                            };
                            let mut cut = c::pair(ui, pair, &heading, &details, selected);
                            let mut tooltip = format!("{heading}\n{details}");
                            if let Some(quota) = quota {
                                cut |= c::clipped(
                                    ui,
                                    column.translate(vec2(0., 20. * rt.scale)),
                                    &quota,
                                    body(rt.caption_size),
                                    p.subtle,
                                    Align::LEFT,
                                );
                                tooltip.push_str(&format!("\n{quota}"));
                            }
                            if r.clicked() {
                                command = Some((g.id, GroupAction::Open));
                            }
                            if cut {
                                r.on_hover_text(tooltip);
                            }
                            if g.subscribed {
                                ui.add_enabled_ui(can_refresh && !g.archived, |ui| {
                                    if c::tool(
                                        ui,
                                        Icon::Refresh,
                                        l.t("Обновить эту подписку", "Refresh this subscription"),
                                    )
                                    .clicked()
                                    {
                                        command = Some((g.id, GroupAction::Refresh));
                                    }
                                });
                            } else {
                                ui.add_space(rt.control + ui.spacing().item_spacing.x);
                            }
                            if c::tool(ui, Icon::Edit, l.edit()).clicked() {
                                command = Some((g.id, GroupAction::Edit));
                            }
                            let more = c::tool(ui, Icon::More, l.t("Действия", "Actions"));
                            egui::Popup::menu(&more).show(|ui| {
                                for (a, label) in [
                                    (GroupAction::Open, l.t("Открыть", "Open")),
                                    (GroupAction::Up, l.t("Переместить выше", "Move up")),
                                    (GroupAction::Down, l.t("Переместить ниже", "Move down")),
                                    (
                                        GroupAction::Prune(false),
                                        l.t("Удалить дубликаты…", "Delete duplicates…"),
                                    ),
                                    (
                                        GroupAction::Prune(true),
                                        l.t("Удалить недоступные…", "Delete unavailable…"),
                                    ),
                                    (
                                        GroupAction::Archive,
                                        if g.archived {
                                            l.t("Извлечь из архива", "Unarchive")
                                        } else {
                                            l.t("В архив", "Archive")
                                        },
                                    ),
                                    (GroupAction::Delete, l.delete()),
                                ] {
                                    if ui.button(label).clicked() {
                                        command = Some((g.id, a));
                                        ui.close();
                                    }
                                }
                            });
                        });
                    });
                }
            });
        if let Some((id, action)) = command {
            match action {
                GroupAction::Open => {
                    self.catalog.filter = Filter {
                        group: Some(id),
                        ..Default::default()
                    };
                    self.catalog.selection.clear();
                    self.go(Page::Profiles);
                }
                GroupAction::Refresh => {
                    self.store
                        .queue(Op::Refresh { group_id: id }, Purpose::Refresh);
                }
                GroupAction::Edit => self.fetch(Op::GetGroup { id }, Purpose::EditGroup(id)),
                GroupAction::Archive => self.fetch(Op::GetGroup { id }, Purpose::ArchiveGroup(id)),
                GroupAction::Prune(unavailable) => {
                    self.show(Dialog::Confirm(Confirm::Prune { id, unavailable }));
                }
                GroupAction::Delete => {
                    if self.store.groups.len() <= 1 {
                        self.report(Issue::Conflict);
                    } else if self.store.group(id).is_some_and(|g| g.count > 0) {
                        self.report(Issue::GroupNotEmpty);
                    } else {
                        self.show(Dialog::Confirm(Confirm::DeleteGroup(id)));
                    }
                }
                GroupAction::Up | GroupAction::Down => {
                    let mut order = self.store.groups.iter().map(|g| g.id).collect::<Vec<_>>();
                    if let Some(old) = order.iter().position(|k| *k == id) {
                        let new = if matches!(action, GroupAction::Up) {
                            old.saturating_sub(1)
                        } else {
                            (old + 1).min(order.len() - 1)
                        };
                        if new != old {
                            order.swap(old, new);
                            self.store
                                .queue(Op::OrderGroups { ids: order }, Purpose::Mutate);
                        }
                    }
                }
            }
        }
    }
}

fn quota_summary(g: &dto::GroupInfo, now: i64, l: Lang) -> (Option<String>, Option<String>) {
    if !g.subscribed {
        return (None, None);
    }
    let quota = &g.quota;
    let limit = quota.total.filter(|&total| total > 0);
    let used = match (quota.upload, quota.download) {
        (Some(upload), Some(download)) => Some(upload.saturating_add(download)),
        _ => None,
    };
    let usage = match (used, limit) {
        (Some(used), Some(total)) if used > total => {
            let excess = l.gib(used.saturating_sub(total));
            match l {
                Lang::Ru => format!("Перерасход {excess}"),
                Lang::En => format!("Over quota by {excess}"),
            }
        }
        (Some(used), Some(total)) => {
            let remaining = l.gib(total.saturating_sub(used));
            let total = l.gib(total);
            match l {
                Lang::Ru => format!("Осталось {remaining} из {total}"),
                Lang::En => format!("{remaining} of {total} remaining"),
            }
        }
        (Some(used), None) => format!("{} {}", l.t("Расход", "Used"), l.gib(used)),
        (None, _) => match quota.upload.or(quota.download) {
            Some(partial) => format!("{} ≥ {}", l.t("Расход", "Used"), l.gib(partial)),
            None => l.t("Расход не передан", "Usage unavailable").into(),
        },
    };
    let limit_note = match (used, limit) {
        (_, None) => l.t("Лимит не передан", "Limit unavailable").into(),
        (None, Some(total)) => format!("{} {}", l.t("Лимит", "Limit"), l.gib(total)),
        _ => String::new(),
    };
    let usage = if limit_note.is_empty() {
        usage
    } else {
        format!("{usage} · {limit_note}")
    };
    let expiry = match quota
        .expires_at
        .filter(|&at| at > 0)
        .map(|at| at.saturating_sub(now))
    {
        None => l.t("Срок не передан", "Expiry unavailable").into(),
        Some(..=0) => l.t("Срок истёк", "Expired").into(),
        Some(1..86400) => l.t("Менее суток", "Less than a day").into(),
        Some(seconds) => l.days_left(seconds / 86400),
    };
    (Some(usage), Some(expiry))
}

fn age(now: i64, updated: i64, l: Lang) -> String {
    if updated <= 0 {
        return l.t("Ещё не обновлялась", "Never updated").into();
    }
    let elapsed = now.saturating_sub(updated);
    let (n, unit) = match elapsed {
        ..60 => return l.t("Только что", "Just now").into(),
        60..3600 => (elapsed / 60, l.t("мин", "min")),
        3600..86400 => (elapsed / 3600, l.t("ч", "h")),
        _ => (elapsed / 86400, l.t("дн.", "d")),
    };
    format!("{n} {unit} {}", l.t("назад", "ago"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1 << 30;

    fn group(quota: dto::Quota) -> dto::GroupInfo {
        dto::GroupInfo {
            id: 1,
            name: "Test".into(),
            archived: false,
            subscribed: true,
            last_update: 0,
            count: 0,
            quota,
        }
    }

    #[test]
    fn quota_summary_usage() {
        let mut g = group(dto::Quota {
            upload: Some(GIB),
            download: Some(2 * GIB),
            total: Some(5 * GIB),
            expires_at: None,
        });
        assert_eq!(
            quota_summary(&g, 0, Lang::Ru).0.as_deref(),
            Some("Осталось 2,00 ГиБ из 5,00 ГиБ")
        );
        g.quota.total = Some(2 * GIB);
        assert_eq!(
            quota_summary(&g, 0, Lang::En).0.as_deref(),
            Some("Over quota by 1.00 GiB")
        );
        g.quota.upload = None;
        assert_eq!(
            quota_summary(&g, 0, Lang::Ru).0.as_deref(),
            Some("Расход ≥ 2,00 ГиБ · Лимит 2,00 ГиБ")
        );
        g.quota.total = Some(0);
        assert_eq!(
            quota_summary(&g, 0, Lang::En).0.as_deref(),
            Some("Used ≥ 2.00 GiB · Limit unavailable")
        );
        g.quota.total = None;
        g.quota.download = None;
        assert_eq!(
            quota_summary(&g, 0, Lang::En).0.as_deref(),
            Some("Usage unavailable · Limit unavailable")
        );
        g.quota.upload = Some(u64::MAX);
        g.quota.download = Some(1);
        g.quota.total = Some(u64::MAX);
        assert!(
            quota_summary(&g, 0, Lang::En)
                .0
                .is_some_and(|s| s.starts_with("0.00 GiB"))
        );
    }

    #[test]
    fn quota_summary_expiry_and_local_group() {
        let mut g = group(dto::Quota::default());
        let now = 100;
        for (expiry, ru, en) in [
            (None, "Срок не передан", "Expiry unavailable"),
            (Some(now - 1), "Срок истёк", "Expired"),
            (Some(now), "Срок истёк", "Expired"),
            (Some(now + 6 * 3600), "Менее суток", "Less than a day"),
            (Some(now + 86400), "Остался 1 день", "1 day left"),
            (Some(now + 11 * 86400), "Осталось 11 дней", "11 days left"),
            (Some(now + 23 * 86400), "Осталось 23 дня", "23 days left"),
        ] {
            g.quota.expires_at = expiry;
            assert_eq!(quota_summary(&g, now, Lang::Ru).1.as_deref(), Some(ru));
            assert_eq!(quota_summary(&g, now, Lang::En).1.as_deref(), Some(en));
        }
        g.subscribed = false;
        assert_eq!(quota_summary(&g, now, Lang::Ru), (None, None));
    }
}
