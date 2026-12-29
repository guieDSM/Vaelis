use super::*;
use crate::{
    design::{
        icons::{self, Icon, IconStyle},
        themes::high_contrast_palette,
    },
    forms::ProfileForm,
    preferences::{PingMode, Scope},
    search::Sort,
};
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Catalog {
    #[cfg(test)]
    action_rects: Option<[Rect; 4]>,
    #[cfg(test)]
    pub(super) visible_rows: Vec<[Rect; 5]>,
    pub filter: Filter,
    pub index: ProfileIndex,
    pub focus: bool,
    pub(super) restore_focus: Option<egui::Id>,
    pub selection: BTreeSet<Id>,
    anchor: Option<usize>,
    pub(super) inspected: Option<Id>,
    pub(super) reveal: Option<Id>,
    header_height: f32,
    reset_scroll: bool,
    best: Option<(u64, u64, Id, u32)>,
    recommendation_key: Option<(u64, u64, Id)>,
    candidate: Option<(Id, u32)>,

    composite_targets: bool,
    initialized: bool,
    version: u64,
    groups_version: Option<u64>,
    pub archived_groups: BTreeSet<Id>,
    pub groups: crate::model::GroupNames,
    pub group_search: String,
    pub group_focus: bool,
    pub archived: bool,
}

#[derive(Clone, Copy)]
enum ItemAction {
    Inspect,
    Choose,
    Connect,
    Edit,
    Duplicate,
    Move,
    Copy,
    Export,
    Delete,
    Favorite,
    Test,
    Reset,
    Up,
    Down,
}

impl Catalog {
    pub fn refresh_groups(&mut self, store: &crate::state::Store) {
        if self.groups_version != Some(store.catalog_version) {
            self.groups = crate::model::group_names(&store.groups);
            self.archived_groups = store
                .groups
                .iter()
                .filter(|g| g.archived)
                .map(|g| g.id)
                .collect();
            self.groups_version = Some(store.catalog_version);
        }
    }

    fn refresh(&mut self, source: &Arc<Vec<crate::model::Profile>>, changed: bool) {
        if self
            .index
            .update(source, &self.filter, &self.groups, &self.archived_groups)
        {
            // Resolve once per filtered snapshot, not on every repaint of a large subscription.
            self.composite_targets = self.index.rows.iter().any(|&i| {
                let profile = &source[i];
                profile.protocol != "autoselector"
                    && !self.archived_groups.contains(&profile.group)
                    && !profile.supports_tcp()
            });
            self.anchor = None;
            if changed {
                self.selection.clear();
            }
            self.selection
                .retain(|id| self.index.position(*id).is_some());
        }
    }
    fn select(
        &mut self,
        id: Id,
        row: usize,
        profiles: &[crate::model::Profile],
        modifiers: egui::Modifiers,
    ) {
        if modifiers.shift
            && let Some(first) = self.anchor
        {
            if !modifiers.command {
                self.selection.clear();
            }
            let range =
                first.min(row)..=first.max(row).min(self.index.rows.len().saturating_sub(1));
            for i in range {
                self.selection.insert(profiles[self.index.rows[i]].id);
            }
            return;
        }
        self.anchor = Some(row);
        if modifiers.command {
            if !self.selection.insert(id) {
                self.selection.remove(&id);
            }
        } else {
            self.selection.clear();
            self.selection.insert(id);
        }
    }
}

fn summary(g: &dto::GroupInfo, l: Lang) -> String {
    let q = &g.quota;
    let mut parts = Vec::new();
    if g.subscribed {
        if let (Some(up), Some(down), Some(total)) =
            (q.upload, q.download, q.total.filter(|v| *v > 0))
        {
            parts.push(format!(
                "{} / {}",
                l.gib(total.saturating_sub(up.saturating_add(down))),
                l.gib(total)
            ));
        }
        // Treat `expires_at <= 0` (sent by some panels for unlimited plans) as no expiry.
        if let Some(at) = q.expires_at.filter(|&at| at > 0) {
            let left = at.saturating_sub(dto::now());
            parts.push(if left <= 0 {
                l.t("Истёк", "Expired").to_owned()
            } else {
                format!("{} {}", 1 + (left - 1) / 86400, l.t("дн.", "d"))
            });
        }
    }
    parts.join(" · ")
}

impl Filter {
    fn scope(&self) -> Scope {
        if let Some(id) = self.group {
            Scope::Group(id)
        } else if self.recent.is_some() {
            Scope::Recent
        } else if self.favorites {
            Scope::Favorites
        } else {
            Scope::All
        }
    }
    fn change_scope(&mut self, scope: Scope, recent: &[Id]) {
        self.group = if let Scope::Group(id) = scope {
            Some(id)
        } else {
            None
        };
        self.recent = (scope == Scope::Recent).then(|| recent.to_vec());
        self.favorites = scope == Scope::Favorites;
    }
    pub(super) fn clear_filters(&mut self) {
        let scope = self.scope();
        let recent = self.recent.take().unwrap_or_default();
        *self = Self::default();
        self.change_scope(scope, &recent);
    }
}

impl App {
    pub(super) fn sync_catalog_context(&mut self) {
        if self.store.catalog_version == 0 {
            return;
        }
        let first = !self.catalog.initialized;
        if first {
            self.catalog.initialized = true;
            for id in &self.prefs.recent_profile_ids {
                if !self.store.recent_profile_ids.contains(id) {
                    self.store.recent_profile_ids.push(*id)
                }
            }
            self.store
                .recent_profile_ids
                .truncate(crate::preferences::MAX_RECENT);
        }
        if first || self.catalog.version != self.store.catalog_version {
            let missing = self
                .catalog
                .filter
                .group
                .is_some_and(|id| self.store.group(id).is_none());
            if missing || (first && self.catalog.filter == Filter::default()) {
                let scope = self
                    .prefs
                    .last_scope
                    .filter(|s| match s {
                        Scope::Group(id) => self.store.group(*id).is_some_and(|g| !g.archived),
                        _ => true,
                    })
                    .unwrap_or_else(|| {
                        self.store
                            .current()
                            .and_then(|p| self.store.group(p.group))
                            .filter(|g| !g.archived)
                            .or_else(|| {
                                self.store
                                    .groups
                                    .iter()
                                    .find(|g| g.subscribed && !g.archived)
                            })
                            .or_else(|| self.store.groups.iter().find(|g| !g.archived))
                            .map_or(Scope::All, |g| Scope::Group(g.id))
                    });
                self.catalog
                    .filter
                    .change_scope(scope, &self.store.recent_profile_ids);
            }
            let mut ids = std::mem::take(&mut self.store.recent_profile_ids);
            ids.retain(|id| self.store.profile(*id).is_some());
            self.store.recent_profile_ids = ids;
            self.catalog.version = self.store.catalog_version;
        }
        if self.prefs.remember_selection {
            if self.prefs.recent_profile_ids != self.store.recent_profile_ids {
                self.prefs
                    .recent_profile_ids
                    .clone_from(&self.store.recent_profile_ids);
            }
            if !self
                .catalog
                .filter
                .group
                .is_some_and(|id| self.store.group(id).is_some_and(|g| g.archived))
            {
                self.prefs.last_scope = Some(self.catalog.filter.scope());
                if let Some(g) = self
                    .catalog
                    .filter
                    .group
                    .and_then(|id| self.store.group(id))
                    .filter(|g| g.subscribed)
                {
                    self.prefs.last_subscription = Some(g.id);
                }
            }
        } else {
            self.prefs.last_scope = None;
            self.prefs.last_subscription = None;
            self.prefs.recent_profile_ids.clear();
        }
        if let Some(ids) = &mut self.catalog.filter.recent
            && *ids != self.store.recent_profile_ids
        {
            ids.clone_from(&self.store.recent_profile_ids);
        }
        self.catalog.filter.active = self.store.link.runtime.profile_id;
    }

    pub(super) fn reveal_server(&mut self, id: Id, group: Id) {
        self.catalog.filter = Filter {
            group: Some(group),
            ..Default::default()
        };
        self.catalog.inspected = Some(id);
        self.catalog.reveal = Some(id);
        self.catalog.selection.clear();
        self.go(Page::Profiles);
    }

    fn sources(&mut self, ui: &mut Ui) -> (bool, bool) {
        let l = self.prefs.lang;
        let p = Palette::get(ui);
        let rt = crate::design::themes::ThemeRuntime::get(ui.ctx());
        let queued = self.drain_refresh_queue(ui.ctx());
        let ready = self.store.link.ready();
        let can_refresh = ready
            && queued == 0
            && self.store.jobs.is_empty()
            && !self.store.pending(Purpose::Refresh);
        let mut scope = self.catalog.filter.scope();
        let mut refresh_group: Option<Id> = None;
        let mut refresh_all = false;

        let total_active: u32 = self
            .store
            .groups
            .iter()
            .filter(|g| !g.archived)
            .map(|g| g.count)
            .sum();
        let fav_count = self
            .store
            .profiles
            .iter()
            .filter(|pr| pr.favorite && !self.catalog.archived_groups.contains(&pr.group))
            .count();
        let recent_count = self
            .store
            .recent_profile_ids
            .iter()
            .filter(|id| {
                self.store
                    .profile(**id)
                    .is_some_and(|pr| !self.catalog.archived_groups.contains(&pr.group))
            })
            .count();
        let subs: Vec<_> = self
            .store
            .groups
            .iter()
            .filter(|g| g.subscribed && (!g.archived || scope == Scope::Group(g.id)))
            .map(|g| (g.id, g.name.clone(), g.count, summary(g, l), g.archived))
            .collect();
        let locals: Vec<_> = self
            .store
            .groups
            .iter()
            .filter(|g| !g.subscribed && (!g.archived || scope == Scope::Group(g.id)))
            .map(|g| (g.id, g.name.clone(), g.count, g.archived))
            .collect();

        let avail = ui.available_width();
        let min_list = (440. * rt.scale.max(1.)).min(avail);
        let wide = avail >= 720. && (avail - min_list) >= 180.;
        if wide {
            let max_panel = (avail - min_list).clamp(180., 380.);
            let default_w = (self.prefs.sources_width as f32).clamp(168., max_panel);
            let panel = egui::SidePanel::left("profile_sources")
                .resizable(true)
                .default_width(default_w)
                .width_range(168.0..=max_panel)
                .show_separator_line(false)
                .frame(
                    egui::Frame::new()
                        .fill(p.canvas)
                        .inner_margin(egui::Margin {
                            left: 0,
                            right: 12,
                            top: 0,
                            bottom: 0,
                        }),
                )
                .show_inside(ui, |ui| {
                    let row_radius = rt.radius;
                    c::vertical_scroll()
                        .id_salt("sources")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.;
                            let hc = high_contrast_palette(&p);
                            let quick_row = |ui: &mut Ui,
                                             symbol: Icon,
                                             label: &str,
                                             count: usize,
                                             active: bool|
                             -> bool {
                                let (rect, r) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), 34.),
                                    Sense::click(),
                                );
                                r.widget_info(|| {
                                    egui::WidgetInfo::selected(
                                        egui::WidgetType::SelectableLabel,
                                        true,
                                        active,
                                        label,
                                    )
                                });
                                c::row_background(ui, &r, active);
                                icons::paint(
                                    ui.painter(),
                                    Rect::from_center_size(
                                        pos2(rect.left() + 18., rect.center().y),
                                        Vec2::splat(16. * rt.scale),
                                    ),
                                    symbol,
                                    IconStyle {
                                        active,
                                        high_contrast: hc,
                                        ..IconStyle::new(if active { p.tint } else { p.subtle })
                                    },
                                );
                                let count_galley = ui.painter().layout_no_wrap(
                                    count.to_string(),
                                    body(rt.caption_size),
                                    p.subtle,
                                );
                                let count_w = count_galley.size().x + 6.;
                                let text_rect = Rect::from_min_max(
                                    pos2(rect.left() + 34., rect.top()),
                                    pos2(rect.right() - 10. - count_w, rect.bottom()),
                                );
                                c::clipped(
                                    ui,
                                    text_rect,
                                    label,
                                    if active {
                                        medium(rt.body_size)
                                    } else {
                                        body(rt.body_size)
                                    },
                                    if active { p.tint } else { p.text },
                                    Align::LEFT,
                                );
                                ui.painter().galley(
                                    pos2(
                                        rect.right() - 10. - count_galley.size().x,
                                        rect.center().y - count_galley.size().y * 0.5,
                                    ),
                                    count_galley,
                                    p.subtle,
                                );
                                r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
                            };
                            for (value, symbol, label, count) in [
                                (
                                    Scope::All,
                                    Icon::Profiles,
                                    l.t("Все", "All"),
                                    total_active as usize,
                                ),
                                (
                                    Scope::Favorites,
                                    Icon::Star,
                                    l.t("Избранное", "Favorites"),
                                    fav_count,
                                ),
                                (
                                    Scope::Recent,
                                    Icon::Clock,
                                    l.t("Недавние", "Recent"),
                                    recent_count,
                                ),
                            ] {
                                if quick_row(ui, symbol, label, count, scope == value) {
                                    scope = value;
                                }
                            }
                            ui.add_space(6.);
                            c::rule(ui);
                            ui.add_space(6.);
                            c::line(ui, 26., |ui| {
                                ui.add_space(8.);
                                c::caption(ui, l.t("Подписки", "Subscriptions"));
                                c::trailing(ui, |ui| {
                                    if !subs.is_empty() {
                                        let has_active_sub = subs.iter().any(|s| !s.4);
                                        ui.add_enabled_ui(can_refresh && has_active_sub, |ui| {
                                            if c::tool(
                                                ui,
                                                Icon::Refresh,
                                                l.t(
                                                    "Обновить все подписки",
                                                    "Refresh all subscriptions",
                                                ),
                                            )
                                            .clicked()
                                            {
                                                refresh_all = true;
                                            }
                                        });
                                    }
                                });
                            });
                            ui.add_space(2.);
                            for (gid, name, count, quota, archived) in &subs {
                                let value = Scope::Group(*gid);
                                let active = scope == value;
                                let height = if quota.is_empty() {
                                    rt.control.max(38.)
                                } else {
                                    rt.pair_height().max(52.)
                                };
                                let refresh_side = (24. * rt.scale).ceil().max(24.);
                                let available = ui.available_width();
                                let (_, rect) = ui.allocate_space(vec2(available, height));
                                let refresh_rect = Rect::from_center_size(
                                    pos2(rect.right() - refresh_side / 2. - 3., rect.center().y),
                                    Vec2::splat(refresh_side),
                                );
                                let mut select_rect = rect;
                                if !archived {
                                    select_rect.max.x = refresh_rect.left();
                                }
                                let r = ui.interact(
                                    select_rect,
                                    ui.id().with(("source", gid)),
                                    Sense::click(),
                                );
                                r.widget_info(|| {
                                    egui::WidgetInfo::selected(
                                        egui::WidgetType::SelectableLabel,
                                        true,
                                        active,
                                        name,
                                    )
                                });
                                let hovered = ui.rect_contains_pointer(rect);
                                let show_refresh = !*archived;
                                let pointer_on_refresh =
                                    show_refresh && ui.rect_contains_pointer(refresh_rect);
                                let bg = if r.is_pointer_button_down_on() && !pointer_on_refresh {
                                    p.pressed
                                } else if active {
                                    p.selected
                                } else if hovered {
                                    p.hovered
                                } else {
                                    Color32::TRANSPARENT
                                };
                                ui.painter().rect_filled(rect, row_radius, bg);
                                c::focus(ui, &r, row_radius);
                                let surface = if bg == Color32::TRANSPARENT {
                                    p.canvas
                                } else {
                                    bg
                                };
                                let caption =
                                    IconStyle::on_surface(&p, p.subtle, surface, hc).foreground;
                                let side = (rt.caption_size * 1.6).ceil().max(24.);
                                let badge = Rect::from_center_size(
                                    pos2(rect.left() + side / 2. + 5., rect.center().y),
                                    Vec2::splat(side),
                                );
                                ui.painter().rect_filled(
                                    badge,
                                    6,
                                    if active { p.panel } else { p.field },
                                );
                                ui.painter().rect_stroke(
                                    badge,
                                    6,
                                    Stroke::new(1_f32, p.line),
                                    egui::StrokeKind::Inside,
                                );
                                let initial: String =
                                    name.chars().next().unwrap_or('•').to_uppercase().collect();
                                ui.painter().with_clip_rect(badge).text(
                                    badge.center(),
                                    Align2::CENTER_CENTER,
                                    initial,
                                    medium(rt.caption_size),
                                    if active { p.tint } else { p.text },
                                );
                                let right_reserve =
                                    if show_refresh { refresh_side + 7. } else { 6. };
                                let count_galley = ui.painter().layout_no_wrap(
                                    count.to_string(),
                                    body(rt.caption_size),
                                    caption,
                                );
                                let count_w = count_galley.size().x + 6.;
                                let text_left = badge.right() + 6.;
                                let text_right =
                                    (rect.right() - right_reserve - count_w).max(text_left);
                                let count_y = if quota.is_empty() {
                                    rect.center().y
                                } else {
                                    rect.top() + height * 0.28
                                };
                                ui.painter().galley(
                                    pos2(
                                        rect.right() - right_reserve - count_galley.size().x,
                                        count_y - count_galley.size().y / 2.,
                                    ),
                                    count_galley,
                                    caption,
                                );
                                if quota.is_empty() {
                                    let area = Rect::from_min_max(
                                        pos2(text_left, rect.top()),
                                        pos2(text_right, rect.bottom()),
                                    );
                                    c::clipped(
                                        ui,
                                        area,
                                        name,
                                        if active {
                                            medium(rt.body_size)
                                        } else {
                                            body(rt.body_size)
                                        },
                                        if active { p.tint } else { p.text },
                                        Align::LEFT,
                                    );
                                } else {
                                    let top_area = Rect::from_min_max(
                                        pos2(text_left, rect.top() + 5.),
                                        pos2(text_right, rect.center().y + 1.),
                                    );
                                    let bot_area = Rect::from_min_max(
                                        pos2(text_left, rect.center().y - 1.),
                                        pos2(rect.right() - right_reserve, rect.bottom() - 4.),
                                    );
                                    c::clipped(
                                        ui,
                                        top_area,
                                        name,
                                        medium(rt.body_size),
                                        if active { p.tint } else { p.text },
                                        Align::LEFT,
                                    );
                                    c::clipped(
                                        ui,
                                        bot_area,
                                        if c::text_width(ui, quota, body(rt.caption_size))
                                            > bot_area.width()
                                        {
                                            quota.rsplit(" · ").next().unwrap_or(quota)
                                        } else {
                                            quota
                                        },
                                        body(rt.caption_size),
                                        caption,
                                        Align::LEFT,
                                    );
                                }
                                if show_refresh {
                                    let icon_color = if !can_refresh {
                                        p.line
                                    } else if pointer_on_refresh {
                                        p.tint
                                    } else {
                                        p.subtle
                                    };
                                    if pointer_on_refresh {
                                        ui.painter().rect_filled(refresh_rect, 6, p.panel);
                                    }
                                    icons::paint(
                                        ui.painter(),
                                        Rect::from_center_size(
                                            refresh_rect.center(),
                                            Vec2::splat(14. * rt.scale),
                                        ),
                                        Icon::Refresh,
                                        IconStyle {
                                            high_contrast: hc,
                                            ..IconStyle::new(icon_color)
                                        },
                                    );
                                    let refresh = ui.interact(
                                        refresh_rect,
                                        ui.id().with(("refresh", gid)),
                                        Sense::click(),
                                    );
                                    let hint = l.t("Обновить подписку", "Refresh subscription");
                                    refresh.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::WidgetType::Button,
                                            can_refresh,
                                            hint,
                                        )
                                    });
                                    c::focus(ui, &refresh, 6);
                                    if refresh.on_hover_text(hint).clicked() && can_refresh {
                                        refresh_group = Some(*gid);
                                    }
                                }
                                let mut tip = format!("{name} · {count}");
                                if !quota.is_empty() {
                                    tip.push_str(&format!("\n{quota}"));
                                }
                                if let Some(g) = self.store.group(*gid) {
                                    for (title, at) in [
                                        (l.t("Обновлено", "Updated"), g.last_update),
                                        (
                                            l.t("Истекает", "Expires"),
                                            g.quota.expires_at.unwrap_or_default(),
                                        ),
                                    ] {
                                        if at > 0
                                            && let Ok(t) =
                                                time::OffsetDateTime::from_unix_timestamp(at)
                                        {
                                            tip.push_str(&format!(
                                                "\n{title} · {} {:02}:{:02} UTC",
                                                t.date(),
                                                t.hour(),
                                                t.minute()
                                            ));
                                        }
                                    }
                                }
                                if r.on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .on_hover_text(tip)
                                    .clicked()
                                {
                                    scope = value;
                                }
                            }
                            if !locals.is_empty() {
                                ui.add_space(6.);
                                c::line(ui, 24., |ui| {
                                    ui.add_space(8.);
                                    c::caption(ui, l.t("Локальные", "Local"));
                                });
                                ui.add_space(2.);
                                for (gid, name, count, _archived) in &locals {
                                    if quick_row(
                                        ui,
                                        Icon::Folder,
                                        name,
                                        *count as usize,
                                        scope == Scope::Group(*gid),
                                    ) {
                                        scope = Scope::Group(*gid);
                                    }
                                }
                            }
                        });
                });
            let sep_x = panel.response.rect.right();
            ui.painter().vline(
                sep_x,
                panel.response.rect.y_range(),
                Stroke::new(1_f32, p.line),
            );
            let measured = panel.response.rect.width().round().clamp(168., 380.) as u16;
            if measured != self.prefs.sources_width && ui.input(|i| !i.pointer.any_down()) {
                self.prefs.sources_width = measured;
                self.persist();
            }
        } else {
            let mut flat = vec![
                (Scope::All, l.t("Все", "All").to_owned()),
                (Scope::Favorites, l.t("Избранное", "Favorites").to_owned()),
                (Scope::Recent, l.t("Недавние", "Recent").to_owned()),
            ];
            for (gid, name, count, _, _) in &subs {
                flat.push((Scope::Group(*gid), format!("{name} · {count}")));
            }
            for (gid, name, count, _) in &locals {
                flat.push((Scope::Group(*gid), format!("{name} · {count}")));
            }
            let choices: Vec<_> = flat.iter().map(|(v, t)| (*v, t.as_str())).collect();
            c::combo(
                ui,
                "group_scope",
                &mut scope,
                &choices,
                ui.available_width(),
            );
        }
        if refresh_all {
            self.refresh_subscriptions(ui.ctx());
        } else if let Some(group_id) = refresh_group {
            self.store.queue(Op::Refresh { group_id }, Purpose::Refresh);
        }
        if scope == self.catalog.filter.scope() {
            return (false, wide);
        }
        self.catalog
            .filter
            .change_scope(scope, &self.store.recent_profile_ids);
        self.catalog.inspected = None;
        self.catalog.best = None;
        (true, wide)
    }

    fn source_header(&mut self, ui: &mut Ui, show_group_name: bool) {
        let l = self.prefs.lang;
        let sub = self
            .catalog
            .filter
            .group
            .and_then(|id| self.store.group(id))
            .filter(|g| g.subscribed && !g.archived)
            .map(|g| (g.id, g.name.clone(), summary(g, l)));
        let sub_id = sub.as_ref().map(|(id, _, _)| *id);
        ui.horizontal_wrapped(|ui| {
            if let Some((id, name, quota)) = sub {
                if show_group_name {
                    c::section(ui, &name);
                }
                if !quota.is_empty() {
                    c::secondary(ui, quota);
                }
                if c::quiet(ui, l.t("Управлять", "Manage")).clicked() {
                    self.catalog.archived = false;
                    self.catalog.group_search = name;
                    self.go(Page::Groups);
                }
                if ui
                    .add_enabled(
                        self.store.link.ready()
                            && self.store.jobs.is_empty()
                            && !self.store.pending(Purpose::Refresh),
                        egui::Button::new(l.t("Обновить", "Refresh")),
                    )
                    .clicked()
                {
                    self.store
                        .queue(Op::Refresh { group_id: id }, Purpose::Refresh);
                }
            }
            if let Some(s) = self.store.series.as_ref().filter(|s| !s.finished) {
                let job_id = s.job;
                ui.spinner();
                ui.label(format!(
                    "{} {}/{}",
                    l.t("Проверка…", "Testing…"),
                    self.store.test_results.len(),
                    s.total
                ));
                if ui
                    .add_enabled(!s.cancelled, egui::Button::new(l.t("Остановить", "Cancel")))
                    .clicked()
                {
                    self.store.queue(Op::Cancel { job_id }, Purpose::Cancel);
                }
            } else {
                let eligible = |p: &&crate::model::Profile| {
                    p.protocol != "autoselector" && !self.store.is_archived(p)
                };
                let mut shown = self
                    .catalog
                    .index
                    .rows
                    .iter()
                    .map(|&i| &self.store.profiles[i])
                    .filter(eligible)
                    .peekable();
                let enabled = self.store.link.ready()
                    && self.store.jobs.is_empty()
                    && !self.store.pending(Purpose::Test)
                    && shown.peek().is_some();
                let composite = self.catalog.composite_targets;
                let default_kind = effective_ping(self.prefs.ping_mode, composite);
                let ping_tip = if composite {
                    l.t(
                        "Для составных конфигураций задержка измеряется через VPN до контрольного сайта.",
                        "For composite configurations, latency is measured through the VPN to a test website.",
                    )
                } else if default_kind == dto::TestKind::Tcp {
                    l.t(
                        "TCP-проверка времени подключения к каждому серверу",
                        "TCP connection time to each server",
                    )
                } else {
                    l.t(
                        "URL-проверка доступности сайта через каждый сервер",
                        "URL website latency test through each server",
                    )
                };
                let ping = ui
                    .add_enabled_ui(enabled, |ui| {
                        c::plain(ui, l.t("Пинг", "Ping"), Some(Icon::Latency))
                            .on_hover_text(ping_tip)
                            .clicked()
                    })
                    .inner;
                let mode_tag = if default_kind == dto::TestKind::Tcp {
                    "TCP"
                } else {
                    "URL"
                };
                let p = Palette::get(ui);
                Frame::new()
                    .fill(p.field)
                    .stroke(Stroke::new(1_f32, p.line))
                    .corner_radius(6)
                    .inner_margin(Margin::symmetric(6, 2))
                    .show(ui, |ui| {
                        c::caption(ui, mode_tag);
                    })
                    .response
                    .on_hover_text(ping_tip);
                let advanced = ui
                    .add_enabled_ui(enabled, |ui| {
                        c::tool_with_id(
                            ui,
                            egui::Id::new("more_tests"),
                            Icon::More,
                            l.t("Другие проверки", "More tests"),
                        )
                        .clicked()
                    })
                    .inner;
                if ping || advanced {
                    let ids = shown.map(|p| p.id).collect();
                    if ping {
                        self.store.queue(
                            Op::Test {
                                ids,
                                kind: default_kind,
                                url: None,
                            },
                            Purpose::Test,
                        );
                    } else {
                        self.show(Dialog::Test(ids, default_kind, String::new(), None));
                    }
                }
            }
        });
        if let Some(id) = sub_id {
            let now = dto::now();
            let series = self.store.series.as_ref().filter(|s| {
                s.finished
                    && !s.cancelled
                    && !self.store.pending(Purpose::Test)
                    && (0..=crate::state::FRESH_SECONDS).contains(&now.saturating_sub(s.started))
            });
            let key = series.map(|s| (s.job, self.store.catalog_version, id));
            if key != self.catalog.recommendation_key {
                self.catalog.recommendation_key = key;
                self.catalog.candidate = key.and_then(|_| self.store.best_now(id, now));
                self.catalog.best = None;
            }
            if let Some((job, version, pid, ms)) = self.catalog.best
                && version == self.store.catalog_version
                && series.is_some_and(|s| s.job == job)
                && let Some(p) = self.store.profile(pid).filter(|p| p.group == id)
            {
                let title = format!(
                    "{} · {} · {}",
                    l.t("Лучший сейчас", "Best now"),
                    p.label(l).short_label,
                    l.latency(Some(ms), false)
                );
                if c::quiet(ui, &title).clicked() {
                    self.reveal_server(pid, id);
                }
            } else if let Some((pid, ms)) = self.catalog.candidate
                && let Some(s) = series
                && c::quiet(ui, l.t("Лучший сейчас", "Best now")).clicked()
            {
                self.catalog.best = Some((s.job, self.store.catalog_version, pid, ms));
            }
        }
        if let Some(active) = self
            .store
            .link
            .runtime
            .profile_id
            .and_then(|id| self.store.profile(id))
            && self
                .catalog
                .filter
                .group
                .is_some_and(|id| id != active.group)
        {
            let (pid, g, name) = (active.id, active.group, active.label(l).short_label);
            ui.horizontal_wrapped(|ui| {
                c::secondary(ui, format!("{}: {name}", l.t("Подключён", "Connected")));
                if c::quiet(ui, l.t("Показать", "Show")).clicked() {
                    self.reveal_server(pid, g);
                }
            });
        }
    }

    pub(super) fn default_group(&self) -> Option<Id> {
        self.catalog
            .filter
            .group
            .filter(|id| self.store.group(*id).is_some())
            .or_else(|| {
                self.store
                    .groups
                    .iter()
                    .find(|g| !g.archived && !g.subscribed)
                    .or(self.store.groups.first())
                    .map(|g| g.id)
            })
    }
    pub(super) fn new_profile(&mut self) {
        if let Some(group) = self.default_group() {
            self.show(Dialog::Profile(Box::new(ProfileForm::new(
                group,
                dto::Protocol::Socks,
            ))));
        } else {
            self.new_group(None);
        }
    }
    pub(super) fn catalog_keys(&mut self, ctx: &Context) {
        use egui::{Key, Modifiers};
        // The IPC pump can replace the entire catalog immediately before
        // shortcuts run. Never apply a row index from the previous snapshot.
        self.catalog.refresh_groups(&self.store);
        self.catalog.refresh(&self.store.profiles, false);
        let key = |mods, k| ctx.input_mut(|i| i.consume_key(mods, k));
        if key(Modifiers::COMMAND, Key::F) {
            self.catalog.focus = true;
            return;
        }
        if ctx.wants_keyboard_input() {
            return;
        }
        if key(Modifiers::COMMAND, Key::N) {
            self.new_profile();
            return;
        }
        if key(Modifiers::COMMAND, Key::A) {
            self.catalog.selection = self
                .catalog
                .index
                .rows
                .iter()
                .map(|&i| self.store.profiles[i].id)
                .collect();
        }
        if key(Modifiers::NONE, Key::Escape) {
            self.catalog.selection.clear();
            self.catalog.inspected = None;
            return;
        }
        if self.catalog.selection.is_empty() {
            return;
        }
        if key(Modifiers::NONE, Key::Enter) && self.catalog.selection.len() == 1 {
            self.catalog.inspected = self.catalog.selection.first().copied();
            return;
        }
        for (mods, k, action) in [
            (Modifiers::NONE, Key::Delete, ItemAction::Delete),
            (Modifiers::NONE, Key::F2, ItemAction::Edit),
            (Modifiers::COMMAND, Key::D, ItemAction::Duplicate),
        ] {
            if key(mods, k) && (self.catalog.selection.len() == 1 || k == Key::Delete) {
                let ids = self.catalog.selection.iter().copied().collect();
                self.profile_action(ctx, action, ids);
                return;
            }
        }
    }

    pub(super) fn profiles(&mut self, ui: &mut Ui) {
        let l = self.prefs.lang;
        let p = Palette::get(ui);
        let ready = self.store.link.ready();
        let source = self.store.profiles.clone();
        #[cfg(test)]
        self.catalog.visible_rows.clear();
        self.sync_catalog_context();
        let (mut filter_changed, wide_sources) = self.sources(ui);
        let right_margin = if wide_sources { 18 } else { 0 };
        egui::Frame::new()
            .inner_margin(egui::Margin {
                left: right_margin,
                right: 0,
                top: 0,
                bottom: 0,
            })
            .show(ui, |ui| {
                let viewport = ui.available_rect_before_wrap().intersect(ui.clip_rect());
                ui.set_width(viewport.width().floor());
                let rt = ThemeRuntime::get(ui.ctx());
                let compact_h = viewport.height() < 560.;
                if compact_h {
                    ui.spacing_mut().item_spacing.y = rt.item_gap[1].min(4.);
                }
                let actions_width = c::button_width(ui, l.add(), true)
                    + c::button_width(ui, l.import(), true)
                    + ui.spacing().item_spacing.x;
                ui.horizontal_wrapped(|ui| {
                    c::title(ui, Page::Profiles.name(l));
                    let space = ui.available_width() - actions_width - ui.spacing().item_spacing.x;
                    if space > 0. {
                        ui.add_space(space);
                    }
                    ui.add_enabled_ui(ready, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if c::primary(ui, l.add(), Some(Icon::Plus)).clicked() {
                                self.new_profile();
                            }
                            if c::plain(ui, l.import(), Some(Icon::Import)).clicked() {
                                self.import_profiles(None);
                            }
                        });
                    });
                });
                ui.add_space(if compact_h { 2. } else { 9. });

                self.catalog.refresh_groups(&self.store);
                self.catalog.filter.active = self.store.link.runtime.profile_id;
                self.catalog.refresh(&source, filter_changed);
                ui.push_id("catalog_controls", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let filter = &mut self.catalog.filter;
                        let width = viewport.width().floor();
                        let sorts = &[
                            (Sort::Original, l.t("По порядку", "Original")),
                            (Sort::Country, l.t("По стране", "Country")),
                            (Sort::Name, l.t("По имени", "Name")),
                            (Sort::Latency, l.t("По задержке", "Latency")),
                            (Sort::Traffic, l.t("По трафику", "Traffic")),
                        ];
                        let sort_width = sorts
                            .iter()
                            .map(|(_, text)| c::text_width(ui, text, body(rt.body_size)))
                            .fold(0., f32::max)
                            + ui.spacing().icon_width
                            + 2. * ui.spacing().button_padding.x
                            + 12.;
                        let remaining =
                            width - sort_width - rt.control - 2. * ui.spacing().item_spacing.x;
                        let search_width = if remaining < 100. * rt.scale {
                            width
                        } else {
                            remaining
                        };
                        filter_changed |= c::search(
                            ui,
                            l,
                            &mut filter.text,
                            l.t("Поиск по профилям", "Search profiles"),
                            search_width,
                            &mut self.catalog.focus,
                        )
                        .on_hover_text(l.t(
                            "Название, адрес, протокол, страна или port:443",
                            "Name, address, protocol, country or port:443",
                        ))
                        .changed();
                        filter_changed |= c::combo(ui, "sort", &mut filter.sort, sorts, sort_width);
                        let favorite =
                            c::favorite_star(ui, filter.favorites, &self.prefs.theme_preset);
                        let label = l.t("Только избранные", "Favorites only");
                        favorite.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::WidgetType::Checkbox,
                                true,
                                filter.favorites,
                                label,
                            )
                        });
                        if favorite.on_hover_text(label).clicked() {
                            filter.favorites = !filter.favorites;
                            filter_changed = true;
                        }
                    });
                });
                let hc = c::server_high_contrast(&self.prefs.theme_preset);
                if filter_changed {
                    self.catalog.refresh(&source, true);
                }
                ui.add_space(if compact_h { 2. } else { 4. });
                let initial_count = self.catalog.index.rows.len();
                if initial_count == 0 && self.store.loading() {
                    c::secondary(ui, l.t("Загрузка профилей…", "Loading profiles…"));
                    return;
                }
                let mut action = None;
                if initial_count > 0
                    && let Some(id) = self.catalog.inspected
                {
                    if let Some(row) = self.store.profile(id) {
                        let active = self.store.link.runtime.profile_id == Some(id);
                        let mut close = false;
                        let mut details = |ui: &mut Ui| {
                            let label = row.label(l);
                            ui.horizontal_wrapped(|ui| {
                                c::section(ui, l.t("Сведения о сервере", "Server details"));
                                close = c::tool(
                                    ui,
                                    Icon::Close,
                                    l.t("Закрыть сведения", "Close details"),
                                )
                                .clicked();
                            });
                            c::vertical_scroll()
                                .id_salt("server_details")
                                .show(ui, |ui| {
                                    c::server_identity(
                                        ui,
                                        p.canvas,
                                        &label,
                                        l,
                                        self.catalog.groups.get(&row.group).map(String::as_str),
                                        hc,
                                    );
                                    ui.label(l.t("Исходное имя", "Original name"));
                                    ui.label(&label.raw_safe);
                                    if self.store.link.selected == Some(id) {
                                        c::caption(
                                            ui,
                                            l.t("Выбран для запуска", "Selected for start"),
                                        );
                                    }
                                    if active {
                                        c::caption(ui, l.t("Подключён", "Connected"));
                                    }
                                    let endpoint = row.endpoint();
                                    if endpoint.is_empty() {
                                        ui.label(row.protocol.to_uppercase());
                                    } else {
                                        ui.label(format!(
                                            "{} · {endpoint}",
                                            row.protocol.to_uppercase()
                                        ));
                                    }
                                    ui.label(format!(
                                        "{} · {}",
                                        l.t("Трафик", "Traffic"),
                                        l.bytes(row.traffic)
                                    ));
                                    ui.label(l.latency(row.latency, row.unavailable));
                                    if (row.latency.is_some() || row.unavailable)
                                        && !self.store.series.as_ref().is_some_and(|s| {
                                            matches!(
                                                s.kind,
                                                dto::TestKind::Tcp | dto::TestKind::Url
                                            ) && self.store.test_results.get(&id).is_some_and(|r| {
                                                r.error.is_none() && r.latency_ms == row.latency
                                            })
                                        })
                                    {
                                        c::caption(
                                            ui,
                                            l.t(
                                                "Предыдущий замер · тип неизвестен",
                                                "Previous measurement · type unknown",
                                            ),
                                        );
                                    }
                                    if row.latency_at > 0
                                        && let Ok(t) = time::OffsetDateTime::from_unix_timestamp(
                                            row.latency_at,
                                        )
                                    {
                                        let age = dto::now().saturating_sub(row.latency_at);
                                        let freshness =
                                            if (0..=crate::state::FRESH_SECONDS).contains(&age) {
                                                l.t("Свежий", "Fresh")
                                            } else {
                                                l.t("Устарел", "Stale")
                                            };
                                        ui.label(format!(
                                            "{} {:02}:{:02}:{:02} UTC · {freshness}",
                                            t.date(),
                                            t.hour(),
                                            t.minute(),
                                            t.second()
                                        ));
                                    } else {
                                        ui.label(l.t(
                                            "Время проверки недоступно",
                                            "Test time unavailable",
                                        ));
                                    }
                                    if let Some(s) = self
                                        .store
                                        .series
                                        .as_ref()
                                        .filter(|s| s.targets.contains(&id))
                                    {
                                        let kind = match s.kind {
                                            dto::TestKind::Tcp => "TCP",
                                            dto::TestKind::Url => "URL",
                                            dto::TestKind::Download => l.t("Загрузка", "Download"),
                                            dto::TestKind::Upload => l.t("Отдача", "Upload"),
                                            dto::TestKind::ExitIp => "IP",
                                        };
                                        let status = if s.cancelled {
                                            l.t("Отменено", "Cancelled")
                                        } else if !s.finished {
                                            l.t("Проверяется", "Testing")
                                        } else if let Some(error) =
                                            self.store.test_results.get(&id).and_then(|r| r.error)
                                        {
                                            l.error(Issue::from_operation(error))
                                        } else if !self
                                            .store
                                            .test_results
                                            .get(&id)
                                            .is_some_and(|r| r.error.is_none())
                                        {
                                            l.t("Нет ответа", "No response")
                                        } else {
                                            l.t("Готово", "Done")
                                        };
                                        ui.label(format!("{kind} · {status}"));
                                    } else {
                                        ui.label(l.t(
                                            "В этом сеансе не проверялся",
                                            "Not tested this session",
                                        ));
                                    }
                                    if let Some(ip) = self
                                        .store
                                        .test_results
                                        .get(&id)
                                        .filter(|r| r.error.is_none())
                                        .and_then(|r| r.exit_ip.as_deref())
                                        .or(row.exit_ip.as_deref())
                                        .and_then(|v| v.parse::<std::net::IpAddr>().ok())
                                    {
                                        let mask = match ip {
                                            std::net::IpAddr::V4(v) => {
                                                format!("{}.•••.•••.•••", v.octets()[0])
                                            }
                                            std::net::IpAddr::V6(v) => {
                                                format!("{:x}:••••:…", v.segments()[0])
                                            }
                                        };
                                        ui.label(format!(
                                            "{} · {mask}",
                                            l.t("IP выхода при проверке", "Exit IP during test")
                                        ));
                                    }
                                    for (label, bps) in
                                        [("↓", row.download_bps), ("↑", row.upload_bps)]
                                    {
                                        if let Some(v) = bps {
                                            ui.label(format!(
                                                "{label} {}{}",
                                                l.bytes(v),
                                                l.t("/с", "/s")
                                            ));
                                        }
                                    }
                                    ui.add_enabled_ui(ready, |ui| {
                                        ui.horizontal_wrapped(|ui| {
                                            if c::plain(
                                                ui,
                                                l.t("Проверить", "Test"),
                                                Some(Icon::Activity),
                                            )
                                            .clicked()
                                            {
                                                action = Some((ItemAction::Test, vec![id]));
                                            }
                                            if c::plain(
                                                ui,
                                                if active { l.disconnect() } else { l.connect() },
                                                None,
                                            )
                                            .clicked()
                                            {
                                                action = Some((ItemAction::Connect, vec![id]));
                                            }
                                            let more =
                                                c::tool(ui, Icon::More, l.t("Действия", "Actions"));
                                            egui::Popup::menu(&more).show(|ui| {
                                                if let Some(a) = item_menu(
                                                    ui,
                                                    l,
                                                    self.store.link.selected == Some(id),
                                                    active,
                                                    row.protocol == "autoselector",
                                                ) {
                                                    action = Some((a, vec![id]));
                                                }
                                            });
                                        })
                                    });
                                });
                        };
                        if ui.available_width() >= 860. {
                            egui::SidePanel::right("catalog_inspector")
                                .exact_width(305.)
                                .show_inside(ui, &mut details);
                        } else {
                            let height = (ui.available_height() * 0.43).max(85.);
                            egui::TopBottomPanel::bottom("catalog_inspector")
                                .exact_height(height)
                                .show_inside(ui, &mut details);
                        }
                        if close {
                            self.catalog.inspected = None;
                        }
                    } else {
                        self.catalog.inspected = None;
                    }
                }
                let viewport = viewport
                    .intersect(ui.available_rect_before_wrap())
                    .intersect(ui.clip_rect());
                let connect_w = c::text_width(ui, l.connect(), medium(rt.body_size))
                    .max(c::text_width(ui, l.disconnect(), medium(rt.body_size)))
                    + 24.;
                let unsupported = l.t("Недоступно", "Unsupported");
                let latency_w = [
                    l.latency(None, true),
                    l.latency(None, false),
                    l.latency(Some(9999), false),
                    unsupported.to_owned(),
                ]
                .iter()
                .map(|text| c::text_width(ui, text, body(rt.body_size)))
                .fold(0., f32::max)
                    + 8.;
                let metrics = RowMetrics {
                    control: rt.control.ceil(),
                    connect: connect_w,
                    latency: latency_w,
                    identity_height: rt.server_height(hc),
                    scale: rt.scale,
                };
                let row_height = metrics.height(viewport.width().floor());
                let footer_h = if self.catalog.selection.is_empty() {
                    rt.control
                } else {
                    2. * rt.control + ui.spacing().item_spacing.y
                };
                let max_h = if initial_count == 0 {
                    ui.available_height()
                } else {
                    (ui.available_height() - footer_h - 2. * rt.item_gap[1] - 3.).max(row_height)
                };
                let mut list = c::vertical_scroll()
                    .id_salt("catalog")
                    .auto_shrink([false, false])
                    .max_height(max_h);
                if filter_changed || std::mem::take(&mut self.catalog.reset_scroll) {
                    list = list.vertical_scroll_offset(0.);
                }
                if let Some(id) = self.catalog.reveal.take()
                    && let Some(n) = self
                        .catalog
                        .index
                        .rows
                        .iter()
                        .position(|&i| source[i].id == id)
                {
                    list = list
                        .vertical_scroll_offset(self.catalog.header_height + n as f32 * row_height);
                }
                list.show_viewport(ui, |ui, scroll_viewport| {
                    ui.set_width(viewport.width().floor());
                    if compact_h {
                        ui.spacing_mut().item_spacing.y = rt.item_gap[1].min(4.);
                    }
                    let content_top = ui.cursor().min.y;
                    self.source_header(ui, wide_sources || !compact_h);
                    let mut list_filter_changed = false;
                    ui.scope(|ui| {
                        ui.spacing_mut().interact_size.y = (rt.body_size + 10.).max(24.);
                        ui.horizontal_wrapped(|ui| {
                            let f = &mut self.catalog.filter;
                            let failed = self.catalog.index.failed;
                            let collapse = match l {
                                Lang::Ru => format!("Свернуть без ответа ({failed})"),
                                Lang::En => format!("Hide unresponsive ({failed})"),
                            };
                            if ui.checkbox(&mut f.hide_failed, collapse).changed() {
                                list_filter_changed = true;
                            }
                            if c::inline_quiet(ui, l.t("Сбросить фильтры", "Clear filters"))
                                .clicked()
                            {
                                f.clear_filters();
                                list_filter_changed = true;
                            }
                            if f.scope() != Scope::All
                                && c::inline_quiet(ui, l.t("Искать во всех", "Search all"))
                                    .clicked()
                            {
                                f.change_scope(Scope::All, &[]);
                                list_filter_changed = true;
                            }
                        });
                    });
                    if list_filter_changed {
                        self.catalog.reset_scroll = true;
                        self.catalog.refresh(&source, true);
                    }
                    ui.add_space(if compact_h { 2. } else { 4. });
                    let count = self.catalog.index.rows.len();
                    let rows_top = ui.cursor().min.y;
                    let header_h = (rows_top - content_top).max(0.);
                    self.catalog.header_height = header_h;
                    if count == 0 {
                        let empty = source.is_empty();
                        c::empty(
                            ui,
                            Icon::Profiles,
                            if empty {
                                l.t("Добавьте первый профиль", "Add your first profile")
                            } else {
                                l.t("Нет подходящих профилей", "No matching profiles")
                            },
                            if empty {
                                l.t(
                                    "Вставьте ссылку, откройте файл или создайте профиль вручную.",
                                    "Paste a link, open a file or create a profile manually.",
                                )
                            } else {
                                l.t(
                                    "Измените запрос или выберите другую группу.",
                                    "Change your search or choose another group.",
                                )
                            },
                        );
                        ui.vertical_centered(|ui| {
                            if empty
                                && c::plain(
                                    ui,
                                    l.t("Вставить из буфера", "Paste from clipboard"),
                                    Some(Icon::Clipboard),
                                )
                                .clicked()
                            {
                                self.paste(Destination::Auto);
                            }
                        });
                        return;
                    }
                    ui.set_height((header_h + count as f32 * row_height).max(0.));
                    let view_top = (scroll_viewport.min.y - header_h).max(0.);
                    let view_bottom = (scroll_viewport.max.y - header_h).max(0.);
                    let mut min_row = (view_top / row_height).floor() as usize;
                    let mut max_row = if view_bottom > 0. {
                        (view_bottom / row_height).ceil() as usize + 1
                    } else {
                        0
                    };
                    if max_row > count {
                        let diff = max_row.saturating_sub(min_row);
                        max_row = count;
                        min_row = count.saturating_sub(diff);
                    }
                    min_row = min_row.min(max_row);
                    let y_min = rows_top + min_row as f32 * row_height;
                    let y_max = rows_top + max_row as f32 * row_height;
                    let x_range = ui.available_rect_before_wrap().x_range();
                    let rect = Rect::from_x_y_ranges(x_range, y_min..=y_max);
                    ui.push_id("profile_rows", |ui| {
                        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                            ui.spacing_mut().item_spacing.y = 0.;
                            ui.skip_ahead_auto_ids(min_row);
                            for n in min_row..max_row {
                                let row = &source[self.catalog.index.rows[n]];
                                let id = row.id;
                                let selected = self.catalog.selection.contains(&id);
                                let current = self.store.link.selected == Some(id);
                                let active = self.store.link.runtime.profile_id == Some(id);
                                let group = self
                                    .catalog
                                    .filter
                                    .group
                                    .is_none()
                                    .then(|| {
                                        self.catalog.groups.get(&row.group).map(String::as_str)
                                    })
                                    .flatten();
                                let series = self.store.series.as_ref().filter(|s| {
                                    matches!(s.kind, dto::TestKind::Tcp | dto::TestKind::Url)
                                        && s.targets.contains(&id)
                                });
                                let result = series.and_then(|_| self.store.test_results.get(&id));
                                let previous = l.latency(row.latency, row.unavailable);
                                let (latency, tip) = match (series, result) {
                                    (Some(s), Some(r)) if r.error.is_none() => (
                                        l.latency(r.latency_ms, false),
                                        if s.kind == dto::TestKind::Tcp {
                                            "TCP"
                                        } else {
                                            "URL"
                                        }
                                        .to_owned(),
                                    ),
                                    (_, Some(r)) if r.error.is_some() => {
                                        let error = r
                                            .error
                                            .map(Issue::from_operation)
                                            .unwrap_or(Issue::Unsupported);
                                        let value = if matches!(
                                            error,
                                            Issue::Network | Issue::OperationTimeout
                                        ) {
                                            l.latency(None, true)
                                        } else if row.latency.is_some() {
                                            previous
                                        } else {
                                            unsupported.to_owned()
                                        };
                                        (
                                            value,
                                            format!(
                                                "{} · {}",
                                                l.t("Последняя проверка", "Last test"),
                                                l.error(error)
                                            ),
                                        )
                                    }
                                    (Some(s), None) if !s.finished => {
                                        ("…".into(), l.t("Проверяется", "Testing").to_owned())
                                    }
                                    _ => (
                                        previous,
                                        l.t(
                                            "Предыдущий замер · тип неизвестен",
                                            "Previous measurement · type unknown",
                                        )
                                        .to_owned(),
                                    ),
                                };
                                let label = row.label(l);
                                let inspect = ui
                                    .push_id(("profile", id), |ui| {
                                        let bounds = viewport.intersect(ui.clip_rect());
                                        let (_, mut row_rect) = ui.allocate_space(vec2(
                                            bounds.width().floor(),
                                            row_height,
                                        ));
                                        row_rect.min.x = bounds.left();
                                        row_rect.max.x = bounds.left() + bounds.width().floor();
                                        let slots = metrics.slots(row_rect);
                                        let area = slots.identity;
                                        let r = ui.interact(
                                            area,
                                            ui.id().with("identity"),
                                            Sense::click(),
                                        );
                                        let bg = c::row_background(
                                            ui,
                                            &r,
                                            selected || self.catalog.inspected == Some(id),
                                        );
                                        r.widget_info(|| {
                                            egui::WidgetInfo::selected(
                                                egui::WidgetType::SelectableLabel,
                                                true,
                                                selected,
                                                format!(
                                                    "{} {} {}",
                                                    label.short_label,
                                                    group.unwrap_or_default(),
                                                    latency
                                                ),
                                            )
                                        });
                                        let mut identity = ui.new_child(
                                            egui::UiBuilder::new()
                                                .max_rect(Rect::from_min_max(
                                                    pos2(area.left() + 8., area.top() + 1.),
                                                    pos2(
                                                        (area.right() - 4.).max(area.left() + 8.),
                                                        area.bottom() - 1.,
                                                    ),
                                                ))
                                                .layout(egui::Layout::left_to_right(Align::Center)),
                                        );
                                        identity.set_clip_rect(ui.clip_rect().intersect(area));
                                        c::server_identity(
                                            &mut identity,
                                            if bg == Color32::TRANSPARENT {
                                                p.canvas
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
                                            slots.latency,
                                            &latency,
                                            body(rt.body_size),
                                            if result.is_some_and(|r| r.error.is_none()) {
                                                p.text
                                            } else {
                                                p.subtle
                                            },
                                            Align::Center,
                                        );
                                        ui.interact(
                                            slots.latency,
                                            ui.id().with("latency"),
                                            Sense::hover(),
                                        )
                                        .on_hover_text(format!("{latency} · {tip}"));
                                        let inspect = r.clicked();
                                        r.context_menu(|ui| {
                                            if let Some(a) = item_menu(
                                                ui,
                                                l,
                                                current,
                                                active,
                                                row.protocol == "autoselector",
                                            ) {
                                                action = Some((a, vec![id]));
                                            }
                                        });

                                        let mut child = |rect| {
                                            ui.new_child(
                                                egui::UiBuilder::new()
                                                    .max_rect(rect)
                                                    .layout(Layout::left_to_right(Align::Center)),
                                            )
                                        };
                                        let fav_label = if row.favorite {
                                            l.t("Убрать из избранного", "Remove from favorites")
                                        } else {
                                            l.t("В избранное", "Add to favorites")
                                        };
                                        let inline_favorite =
                                            slots.favorite.left() >= row_rect.left() + 8.;
                                        if inline_favorite {
                                            let fav = c::favorite_star(
                                                &mut child(slots.favorite),
                                                row.favorite,
                                                &self.prefs.theme_preset,
                                            );
                                            fav.widget_info(|| {
                                                egui::WidgetInfo::selected(
                                                    egui::WidgetType::Checkbox,
                                                    true,
                                                    row.favorite,
                                                    fav_label,
                                                )
                                            });
                                            if fav.on_hover_text(fav_label).clicked() {
                                                action = Some((ItemAction::Favorite, vec![id]));
                                            }
                                        }
                                        let button_label =
                                            if active { l.disconnect() } else { l.connect() };
                                        let connect = child(slots.connect)
                                            .add_enabled_ui(ready, |ui| {
                                                c::button_sized(
                                                    ui,
                                                    button_label,
                                                    None,
                                                    c::Kind::Default,
                                                    slots.connect.size(),
                                                    12.,
                                                    rt.body_size,
                                                    0.,
                                                    0.,
                                                    None,
                                                    None,
                                                )
                                            })
                                            .inner;
                                        let more = c::tool(
                                            &mut child(slots.more),
                                            Icon::More,
                                            l.t("Ещё", "More"),
                                        );
                                        c::focus(ui, &connect, rt.radius);
                                        if connect.clicked() {
                                            action = Some((ItemAction::Connect, vec![id]));
                                        }
                                        #[cfg(test)]
                                        {
                                            self.catalog.visible_rows.push([
                                                r.rect,
                                                slots.latency,
                                                slots.favorite,
                                                connect.rect,
                                                more.rect,
                                            ]);
                                            self.catalog.action_rects = Some([
                                                r.rect,
                                                slots.favorite,
                                                connect.rect,
                                                more.rect,
                                            ]);
                                        }
                                        egui::Popup::menu(&more).show(|ui| {
                                            if !inline_favorite && ui.button(fav_label).clicked() {
                                                action = Some((ItemAction::Favorite, vec![id]));
                                                ui.close();
                                            }
                                            if let Some(a) = item_menu(
                                                ui,
                                                l,
                                                current,
                                                active,
                                                row.protocol == "autoselector",
                                            ) {
                                                action = Some((a, vec![id]));
                                            }
                                        });

                                        inspect
                                    })
                                    .inner;
                                if inspect {
                                    self.catalog
                                        .select(id, n, &source, ui.input(|i| i.modifiers));
                                    self.catalog.inspected = Some(id);
                                }
                            }
                        });
                    });
                });
                let count = self.catalog.index.rows.len();
                if initial_count == 0 {
                    return;
                }
                c::rule(ui);
                let selected = self.catalog.selection.len();
                let archived = self
                    .catalog
                    .filter
                    .group
                    .is_some_and(|g| self.catalog.archived_groups.contains(&g));
                let test_count = if archived {
                    0
                } else if selected == 0 {
                    count
                } else {
                    selected
                };
                let test_ids = |selection: &BTreeSet<Id>| {
                    self.catalog
                        .index
                        .rows
                        .iter()
                        .map(|&i| &source[i])
                        .filter(|p| {
                            !self.catalog.archived_groups.contains(&p.group)
                                && (selected == 0 || selection.contains(&p.id))
                        })
                        .map(|p| p.id)
                        .collect()
                };
                let test_label = format!(
                    "{} ({})",
                    if selected == 0 {
                        l.t("Проверить показанные", "Test shown")
                    } else {
                        l.t("Проверить выбранные", "Test selected")
                    },
                    test_count
                );
                let test = |ui: &mut Ui| {
                    ui.add_enabled_ui(ready && test_count > 0, |ui| {
                        c::plain(ui, &test_label, Some(Icon::Activity)).clicked()
                    })
                    .inner
                };
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.;
                    if selected == 0 {
                        c::secondary(ui, l.profiles(count));
                        let space = ui.available_width()
                            - c::button_width(ui, &test_label, true)
                            - ui.spacing().item_spacing.x;
                        if space > 0. {
                            ui.add_space(space);
                        }
                        if test(ui) {
                            action = Some((ItemAction::Test, test_ids(&self.catalog.selection)));
                        }
                    } else {
                        if c::tool(ui, Icon::Close, l.t("Снять выделение", "Clear selection"))
                            .clicked()
                        {
                            self.catalog.selection.clear();
                        }
                        c::secondary(ui, format!("{}  {selected}", l.t("Выбрано", "Selected")));
                        {
                            let mut do_action = |a| {
                                action =
                                    Some((a, self.catalog.selection.iter().copied().collect()));
                            };
                            if selected == 1
                                && let Some(id) = self.catalog.selection.first()
                            {
                                let active = self.store.link.runtime.profile_id == Some(*id);
                                if c::primary(
                                    ui,
                                    if active { l.disconnect() } else { l.connect() },
                                    Some(Icon::Power),
                                )
                                .clicked()
                                {
                                    do_action(ItemAction::Connect);
                                }
                                if c::tool(ui, Icon::Edit, l.edit()).clicked() {
                                    do_action(ItemAction::Edit);
                                }
                            }
                            if c::tool(ui, Icon::Trash, l.delete()).clicked() {
                                do_action(ItemAction::Delete);
                            }
                            if c::tool(ui, Icon::Share, l.export()).clicked() {
                                do_action(ItemAction::Export);
                            }
                            if c::tool(ui, Icon::Folder, l.t("Переместить", "Move")).clicked()
                            {
                                do_action(ItemAction::Move);
                            }
                            if c::tool(ui, Icon::Copy, l.t("Копировать в группу", "Copy to group"))
                                .clicked()
                            {
                                do_action(ItemAction::Copy);
                            }
                            if test(ui) {
                                action =
                                    Some((ItemAction::Test, test_ids(&self.catalog.selection)));
                            }
                        }
                    }
                });
                drop(source);
                if let Some((command, ids)) = action {
                    self.profile_action(ui.ctx(), command, ids);
                }
            });
    }

    fn profile_action(&mut self, ctx: &Context, action: ItemAction, ids: Vec<Id>) {
        if !self.store.link.ready() {
            self.report(Issue::Busy);
            return;
        }
        let Some(&id) = ids.first() else {
            return;
        };
        let active = self.store.link.runtime.profile_id;
        let current = self.store.link.selected == Some(id);
        let Some(profile) = self.store.profile(id) else {
            return;
        };
        let group = profile.group;
        match action {
            ItemAction::Connect if active == Some(id) => {
                if ctx.input(|input| input.key_pressed(egui::Key::Enter)) {
                    self.catalog.inspected = Some(id);
                } else {
                    self.toggle(ctx);
                }
            }
            ItemAction::Choose | ItemAction::Connect => {
                let plan = Start {
                    profile_id: id,
                    ..self.current_plan()
                };
                if matches!(action, ItemAction::Choose) {
                    self.quick_server(ctx, id, false);
                } else if active.is_some() {
                    self.set_plan(ctx, plan);
                } else {
                    self.request_start(plan);
                }
                if !current {
                    self.catalog.selection.clear();
                }
            }
            ItemAction::Edit | ItemAction::Duplicate => {
                if active == Some(id) && matches!(action, ItemAction::Edit) {
                    self.report(Issue::Active);
                    return;
                }
                self.fetch(
                    Op::GetProfile { id },
                    Purpose::EditProfile(id, matches!(action, ItemAction::Duplicate)),
                );
            }
            ItemAction::Inspect => self.show_selector(id),
            ItemAction::Favorite => {
                let favorite = match self.store.toggle_favorite(id) {
                    Ok(v) => v,
                    Err(e) => {
                        self.report(e);
                        return;
                    }
                };
                if let Some(i) = self.catalog.index.position(id) {
                    Arc::make_mut(&mut self.store.profiles)[i].favorite = favorite;
                }
            }
            ItemAction::Delete => {
                if active.is_some_and(|id| ids.contains(&id)) {
                    self.report(Issue::Active);
                    return;
                }
                self.show(Dialog::Confirm(Confirm::DeleteProfiles(ids)));
            }
            ItemAction::Reset => self.show(Dialog::Confirm(Confirm::ResetTraffic(id))),
            ItemAction::Move | ItemAction::Copy => {
                let dest = self
                    .store
                    .groups
                    .iter()
                    .find(|g| g.id != group)
                    .map(|g| g.id)
                    .unwrap_or(group);
                self.show(Dialog::Move(ids, dest, matches!(action, ItemAction::Copy)));
            }
            ItemAction::Export => self.export_profiles(ids),
            ItemAction::Test => {
                if ids.iter().any(|id| {
                    self.store
                        .profile(*id)
                        .is_none_or(|p| self.store.is_archived(p))
                }) {
                    return;
                }
                let composite = ids
                    .iter()
                    .any(|id| self.store.profile(*id).is_some_and(|p| !p.supports_tcp()));
                self.show(Dialog::Test(
                    ids,
                    effective_ping(self.prefs.ping_mode, composite),
                    String::new(),
                    None,
                ))
            }
            ItemAction::Up | ItemAction::Down => {
                let mut order: Vec<_> = self
                    .store
                    .profiles
                    .iter()
                    .filter(|p| p.group == group)
                    .map(|p| p.id)
                    .collect();
                if let Some(old) = order.iter().position(|k| *k == id) {
                    let new = if matches!(action, ItemAction::Up) {
                        old.saturating_sub(1)
                    } else {
                        (old + 1).min(order.len() - 1)
                    };
                    if new != old {
                        order.swap(old, new);
                        self.store.queue(
                            Op::OrderProfiles {
                                ids: order,
                                group_id: group,
                            },
                            Purpose::Mutate,
                        );
                    }
                }
            }
        }
    }
}

fn item_menu(
    ui: &mut Ui,
    l: Lang,
    current: bool,
    active: bool,
    selector: bool,
) -> Option<ItemAction> {
    ui.set_min_width(182.);
    let mut action = None;
    if selector
        && ui
            .button(l.t("Автовыбор сервера", "Server selection"))
            .clicked()
    {
        ui.close();
        return Some(ItemAction::Inspect);
    }
    for (item, text, enabled) in [
        (
            ItemAction::Connect,
            if active { l.disconnect() } else { l.connect() },
            true,
        ),
        (ItemAction::Choose, l.t("Выбрать", "Select"), !current),
        (ItemAction::Test, l.t("Проверить", "Test"), true),
        (ItemAction::Edit, l.edit(), !active),
        (
            ItemAction::Duplicate,
            l.t("Создать копию", "Duplicate"),
            true,
        ),
        (
            ItemAction::Copy,
            l.t("Копировать в группу", "Copy to group"),
            true,
        ),
        (
            ItemAction::Move,
            l.t("Переместить в группу", "Move to group"),
            true,
        ),
        (
            ItemAction::Up,
            l.t("Выше в группе", "Move up in group"),
            true,
        ),
        (
            ItemAction::Down,
            l.t("Ниже в группе", "Move down in group"),
            true,
        ),
        (ItemAction::Export, l.export(), true),
        (
            ItemAction::Reset,
            l.t("Сбросить трафик", "Reset traffic"),
            true,
        ),
        (ItemAction::Delete, l.delete(), !active),
    ] {
        if ui.add_enabled(enabled, egui::Button::new(text)).clicked() {
            action = Some(item);
            ui.close();
        }
    }
    action
}

fn effective_ping(mode: PingMode, composite: bool) -> dto::TestKind {
    if mode == PingMode::Url || composite {
        dto::TestKind::Url
    } else {
        dto::TestKind::Tcp
    }
}

struct RowMetrics {
    control: f32,
    connect: f32,
    latency: f32,
    identity_height: f32,
    scale: f32,
}
struct RowSlots {
    identity: Rect,
    latency: Rect,
    favorite: Rect,
    connect: Rect,
    more: Rect,
}
impl RowMetrics {
    fn stacked(&self, w: f32) -> bool {
        w - 16. - self.connect - self.latency - 2. * self.control - 4. * 4. < 96. * self.scale
    }
    fn height(&self, w: f32) -> f32 {
        self.identity_height
            + if self.stacked(w) {
                self.control + 6.
            } else {
                0.
            }
    }
    fn slots(&self, rect: Rect) -> RowSlots {
        let stacked = self.stacked(rect.width());
        let cy = if stacked {
            rect.bottom() - self.control / 2. - 3.
        } else {
            rect.center().y
        };
        let right = rect.right() - 8.;
        let slot = |x: f32, w: f32, y: f32, h: f32| {
            Rect::from_min_size(pos2(x - w, y - h / 2.), vec2(w, h))
        };
        let more = slot(right, self.control, cy, self.control);
        let connect = slot(more.left() - 4., self.connect, cy, self.control);
        let favorite = slot(connect.left() - 4., self.control, cy, self.control);
        let latency = slot(
            if stacked { right } else { favorite.left() - 4. },
            self.latency,
            rect.top() + self.identity_height / 2.,
            self.identity_height,
        );
        let identity = Rect::from_min_max(
            pos2(rect.left() + 8., rect.top()),
            pos2(latency.left() - 4., latency.bottom()),
        );
        RowSlots {
            identity,
            latency,
            favorite,
            connect,
            more,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_expiry_is_omitted_from_summary() {
        let g = dto::GroupInfo {
            id: 3,
            name: "Sub".into(),
            subscribed: true,
            archived: false,
            count: 6,
            last_update: 0,
            quota: dto::Quota {
                upload: Some(0),
                download: Some(1_000),
                total: Some(0),
                expires_at: Some(0),
            },
        };
        assert_eq!(summary(&g, Lang::Ru), "");
        assert_eq!(summary(&g, Lang::En), "");
    }

    #[test]
    fn compact_row_keeps_controls_visible_and_opens_details_without_disconnect() {
        let ctx = Context::default();
        let options =
            Options::parse(["--mock", "--no-save", "--no-tray", "--lang", "en"].map(Into::into))
                .unwrap();
        let mut app = App::new(
            &ctx,
            options,
            std::rc::Rc::new(std::cell::Cell::new(false)),
            platform::RootWake::fallback(&ctx),
        );
        app.store.profiles = Arc::new(vec![crate::model::Profile {
            id: 21,
            group: 2,
            name: "Monko France VIP".into(),
            protocol: "vless".into(),
            host: String::new(),
            port: 443,
            country: "DE".into(),
            latency: Some(33),
            unavailable: false,
            traffic: 560,
            favorite: false,
            ..Default::default()
        }]);
        app.store.link.phase = Phase::Online;
        app.store.link.runtime.profile_id = Some(21);
        use crate::design::{
            themes::{CornerStyle, Density, ThemeRuntime},
            tokens,
        };
        for density in [Density::Compact, Density::Standard, Density::Comfortable] {
            let rt = ThemeRuntime::from_parts(
                Palette::LIGHT,
                Palette::DARK,
                None,
                density,
                CornerStyle::Apple,
                130,
            );
            tokens::install_runtime(&ctx, tokens::Appearance::Light, rt, true);
            let viewport = Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(
                    720. - tokens::layout::RAIL - 2. * f32::from(rt.compact_outer),
                    520.,
                ),
            );
            app.catalog.action_rects = None;
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(viewport),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| app.profiles(ui));
                },
            );
            let rects = app.catalog.action_rects.expect("visible profile");
            assert!(rects.iter().all(|rect| viewport.contains_rect(*rect)));
            assert!(
                rects
                    .windows(2)
                    .all(|pair| pair[0].right() < pair[1].left())
            );
        }
        tokens::install_runtime(&ctx, tokens::Appearance::Light, Default::default(), false);
        // Reserve room for compact navigation and account for a 130% zoom.
        let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(720. / 1.3 - 64., 520. / 1.3));
        let run_frame = |app: &mut App, events| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| app.profiles(ui));
                },
            )
        };
        let _ = run_frame(&mut app, vec![]);
        let output = run_frame(&mut app, vec![]);
        let visible_text = |predicate: &dyn Fn(&str, egui::Pos2) -> bool| {
            output.shapes.iter().find_map(|shape| {
                let egui::Shape::Text(text) = &shape.shape else {
                    return None;
                };
                let point = text.pos + text.galley.size() / 2.;
                (predicate(text.galley.text(), point)
                    && shape.clip_rect.contains(point)
                    && screen.contains(point))
                .then_some(point)
            })
        };
        let row = visible_text(&|text, _| text.contains("Monko")).expect("clean name");
        let ping = visible_text(&|text, _| text == "33 ms").expect("ping");
        let favorite_rect = app.catalog.action_rects.expect("action rects")[1];
        let favorite = favorite_rect.center();
        assert!((favorite.y - ping.y).abs() < 5.);
        let connect = visible_text(&|text, _| text == "Disconnect").expect("connection button");
        assert!(row.x < ping.x && ping.x < connect.x);
        assert!(favorite.x < connect.x);
        let _ = run_frame(&mut app, vec![egui::Event::PointerMoved(row)]);
        for pressed in [true, false] {
            let _ = run_frame(
                &mut app,
                vec![
                    egui::Event::PointerMoved(row),
                    egui::Event::PointerButton {
                        pos: row,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        assert_eq!(app.catalog.inspected, Some(21));
        assert_eq!(app.store.link.phase, Phase::Online);
    }
}
