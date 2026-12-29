//! Browsing never switches a live route. Keep a single route body and only
//! build/filter rule keys when the snapshot or the query changes.
pub(super) mod extension;
use super::rule_editor::{Inspector, RouteForm, RuleForm};
use super::*;
use crate::{
    design::icons::Icon,
    routes::{self, Target},
};

#[derive(Default)]
pub(super) struct Routing {
    pub selected: Option<Id>,
    pub focus: bool,
    pub request: Option<(u64, Id)>,
    pub failed: bool,
    pub(in crate::app) extension: extension::ExtensionState,
    query: String,
    only_quick: bool,
    keys: Vec<String>,
    rows: Vec<usize>,
}

impl Routing {
    fn filter(&mut self, route: &dto::Route) {
        let q = self.query.trim().to_lowercase();
        self.rows = self
            .keys
            .iter()
            .enumerate()
            .filter_map(|(i, key)| {
                (key.contains(&q)
                    && (!self.only_quick || Target::managed(&route.rules[i]).is_some()))
                .then_some(i)
            })
            .collect();
    }
}

enum Command {
    Create,
    Edit,
    Clone,
    Activate,
    Delete,
    Refresh,
    Export,
    Exception,
    Application,
    Capture,
    Inspect,
    Rule(Option<usize>),
    Remove(usize),
    Up(usize),
    Down(usize),
    Retry,
}

impl App {
    pub(super) fn invalidate_route(&mut self) {
        self.route_view = None;
        self.routing.keys.clear();
        self.routing.rows.clear();
        self.routing.request = None;
        self.routing.failed = false;
    }

    pub(super) fn route_ready(&mut self, token: u64, id: Id, mut route: Box<dto::Route>) {
        if self.routing.request != Some((token, id)) || self.routing.selected != Some(id) {
            return;
        }
        self.routing.request = None;
        // Keep the subscription URL out of the viewer. Updating local
        // SRS bindings re-reads the typed route before sending it back.
        route.remote_url = None;
        self.routing.keys = route
            .rules
            .iter()
            .map(|rule| routes::compact_rule(rule).to_string().to_lowercase())
            .collect();
        self.routing.filter(&route);
        self.route_view = Some((id, route));
    }

    fn ensure_route(&mut self) {
        if self
            .routing
            .selected
            .is_none_or(|id| self.store.route(id).is_none())
        {
            self.routing.selected = self
                .store
                .link
                .desired
                .route_id
                .filter(|id| self.store.route(*id).is_some())
                .or_else(|| self.store.routes.first().map(|r| r.id));
            self.invalidate_route();
        }
        if self.store.link.ready()
            && let Some(id) = self.routing.selected
            && self.route_view.is_none()
            && self.routing.request.is_none()
            && !self.routing.failed
        {
            self.routing.request = Some((
                self.store
                    .queue(Op::GetRoute { id }, Purpose::LoadRoute(id)),
                id,
            ));
        }
    }

    pub(super) fn capture_status(&self) -> &'static str {
        let l = self.prefs.lang;
        if self.store.pending(Purpose::Capture) {
            l.t("Переключение захвата…", "Switching capture…")
        } else if self.capturing.is_some() {
            l.t("Приём доменов включён", "Receiving domains")
        } else {
            l.t("Приём доменов выключен", "Domain capture off")
        }
    }

    pub(super) fn routes(&mut self, ui: &mut Ui) {
        self.ensure_route();
        let p = Palette::get(ui);
        let l = self.prefs.lang;
        let ready = self.store.link.ready();
        let mut command = None;
        c::line(ui, 40., |ui| {
            c::title(ui, Page::Routes.name(l));
            c::trailing(ui, |ui| {
                ui.add_enabled_ui(ready, |ui| {
                    ui.add_enabled_ui(!self.store.routes.is_empty(), |ui| {
                        if c::primary(ui, l.exception(), Some(Icon::Plus)).clicked() {
                            command = Some(Command::Exception);
                        }
                    });
                    let exchange = c::plain(
                        ui,
                        l.t("Обмен маршрутами", "Route import / export"),
                        Some(Icon::Import),
                    );
                    egui::Popup::menu(&exchange).show(|ui| {
                        if ui
                            .button(l.t("Импортировать как новый маршрут", "Import as a new route"))
                            .clicked()
                        {
                            self.import_route(None);
                            ui.close();
                        }
                        if ui
                            .add_enabled(
                                self.routing.selected.is_some(),
                                egui::Button::new(l.t(
                                    "Экспортировать выбранный маршрут",
                                    "Export selected route",
                                )),
                            )
                            .clicked()
                        {
                            command = Some(Command::Export);
                            ui.close();
                        }
                    });
                });
            });
        });
        ui.add_space(10.);
        let Some(id) = self.routing.selected else {
            c::empty(
                ui,
                Icon::Route,
                l.t("Нет маршрутов", "No routing profiles"),
                l.t(
                    "Импортируйте правила или создайте маршрут.",
                    "Import rules or create a routing profile.",
                ),
            );
            ui.vertical_centered(|ui| {
                ui.horizontal_wrapped(|ui| {
                    if c::plain(ui, l.t("Новый маршрут", "New route"), Some(Icon::Plus)).clicked()
                    {
                        self.show(Dialog::RouteForm(Box::default()));
                    }
                    if c::plain(ui, l.t("Из файла…", "From file…"), Some(Icon::FolderOpen))
                        .clicked()
                    {
                        self.file(ui.ctx(), FileJob::Read(None, Destination::Route));
                    }
                });
            });
            return;
        };
        let info = self.store.route(id);
        let remote = info.is_some_and(|r| r.remote);
        let active = self.store.link.desired.route_id == Some(id);
        let current = self.store.link.runtime.route_id == Some(id);
        let locked = remote || self.route_locked(id);
        ui.add_enabled_ui(ready && !locked, |ui| {
            ui.horizontal_wrapped(|ui| {
                if c::plain(
                    ui,
                    l.t("Добавить приложение / игру…", "Add app / game…"),
                    Some(Icon::Plus),
                )
                .clicked()
                {
                    command = Some(Command::Application);
                }
                if c::plain(
                    ui,
                    l.t("Добавить сайт / домен…", "Add site / domain…"),
                    Some(Icon::Plus),
                )
                .clicked()
                {
                    command = Some(Command::Exception);
                }
                c::caption(ui, l.t("Напрямую (без VPN)", "Direct (bypass VPN)"));
            });
        });
        c::line(ui, 36., |ui| {
            let import = l.t("Импортировать домены…", "Import captured domains…");
            if ui
                .add_enabled(ready && !locked, egui::Button::new(import))
                .clicked()
            {
                command = Some(Command::Capture);
            }
            c::caption(ui, self.capture_status());
        });
        self.extension_onboarding(ui, ui.available_height() < 577., true);
        let mut selected = Some(id);
        c::surface(ui, |ui| {
            c::caption(
                ui,
                if locked {
                    l.t("Просматриваемый маршрут", "Route in view")
                } else {
                    l.t("Редактируемый маршрут", "Route being edited")
                },
            );
            c::line(ui, 43., |ui| {
                let options = self
                    .store
                    .routes
                    .iter()
                    .map(|route| (Some(route.id), route.name.as_str()))
                    .collect::<Vec<_>>();
                c::combo(
                    ui,
                    "route",
                    &mut selected,
                    &options,
                    (ui.available_width() * 0.40).clamp(180., 322.),
                );
                if current || active {
                    c::glyph(ui, Icon::CheckCircle, 17., p.positive);
                    c::secondary(
                        ui,
                        if current {
                            l.t("Активен", "Active")
                        } else {
                            l.t("Для подключения", "Selected")
                        },
                    );
                }
                if !active && c::quiet(ui, l.t("Применить", "Use route")).clicked() {
                    command = Some(Command::Activate);
                }
                c::trailing(ui, |ui| {
                    let more = c::tool(ui, Icon::More, l.t("Действия", "Actions"));
                    egui::Popup::menu(&more).show(|ui| {
                        if ui.button(l.t("Создать копию", "Duplicate")).clicked() {
                            command = Some(Command::Clone);
                            ui.close();
                        }
                        if remote
                            && ui
                                .add_enabled(!current, egui::Button::new(l.refresh()))
                                .clicked()
                        {
                            command = Some(Command::Refresh);
                            ui.close();
                        }
                        if ui
                            .add_enabled(
                                !current && self.store.routes.len() > 1,
                                egui::Button::new(l.delete()),
                            )
                            .clicked()
                        {
                            command = Some(Command::Delete);
                            ui.close();
                        }
                    });
                    if c::tool(
                        ui,
                        if locked { Icon::Eye } else { Icon::Edit },
                        if locked {
                            l.t("Просмотреть", "View")
                        } else {
                            l.edit()
                        },
                    )
                    .clicked()
                    {
                        command = Some(Command::Edit);
                    }
                });
            });
            ui.horizontal_wrapped(|ui| {
                if c::plain(ui, l.t("Новый маршрут", "New route"), Some(Icon::Plus)).clicked()
                {
                    command = Some(Command::Create);
                }
                if c::plain(ui, l.t("Из файла…", "From file…"), Some(Icon::FolderOpen)).clicked()
                {
                    self.file(ui.ctx(), FileJob::Read(None, Destination::Route));
                }
            });
            if let Some((_, route)) = &self.route_view {
                c::line(ui, 24., |ui| {
                    let (outbound, raw) = target_reference(l, &self.store, route.default_outbound);
                    c::caption(
                        ui,
                        format!("{}  ·  {outbound}", l.t("По умолчанию", "Default")),
                    )
                    .on_hover_text(raw);
                    c::trailing(ui, |ui| {
                        if locked {
                            c::caption(
                                ui,
                                if remote {
                                    l.t("Подписка · только чтение", "Remote · read only")
                                } else {
                                    l.t("Только чтение", "Read only")
                                },
                            );
                        } else if route.raw {
                            c::caption(ui, l.t("Исходный JSON", "Raw JSON"));
                        }
                    });
                });
            }
        });
        if selected != Some(id) {
            self.routing.selected = selected;
            self.routing.query.clear();
            self.routing.only_quick = false;
            self.invalidate_route();
            ui.ctx().request_repaint();
            return;
        }
        if let Some(running) = self
            .store
            .link
            .runtime
            .route_id
            .and_then(|id| self.store.route(id))
        {
            c::caption(
                ui,
                format!(
                    "{} · {}",
                    l.t("Активный маршрут", "Active route"),
                    running.name
                ),
            );
        }
        if current && !locked {
            c::caption(
                ui,
                l.t(
                    "Изменения выбранного маршрута требуют перезапуска подключения.",
                    "Editing this route requires reconnecting.",
                ),
            );
        }
        ui.add_space(10.);
        if let Some((_, route)) = &self.route_view {
            let mut changed = false;
            c::line(ui, 36., |ui| {
                let a = &mut self.routing;
                changed |= c::choice(
                    ui,
                    &mut a.only_quick,
                    false,
                    l.t("Все правила", "All rules"),
                );
                changed |= c::choice(ui, &mut a.only_quick, true, l.t("Исключения", "Exceptions"));
                let w = ui.available_width().max(80.);
                changed |= c::search(
                    ui,
                    l,
                    &mut a.query,
                    l.t("Поиск правил", "Search rules"),
                    w,
                    &mut a.focus,
                )
                .changed();
            });
            ui.horizontal_wrapped(|ui| {
                let a = &self.routing;
                ui.add_enabled_ui(!locked, |ui| {
                    let label = if a.only_quick {
                        l.t("Добавить исключение", "Add exception")
                    } else {
                        l.t("Добавить правило", "Add rule")
                    };
                    if c::plain(ui, label, Some(Icon::Plus)).clicked() {
                        command = Some(if a.only_quick {
                            Command::Exception
                        } else {
                            Command::Rule(None)
                        });
                    }
                });
                if c::quiet(ui, l.t("Проверить", "Inspect")).clicked() {
                    command = Some(Command::Inspect);
                }
            });
            if changed {
                self.routing.filter(route);
            }
            ui.add_space(4.);
            let rt = ThemeRuntime::get(ui.ctx());
            let height = rt.pair_height();
            let number_w = c::text_width(ui, &route.rules.len().to_string(), body(rt.caption_size))
                .max(20.)
                + 12.;
            let result_w = c::text_width(ui, l.t("Заблокировать", "Block"), body(rt.body_size))
                .max(110. * rt.scale)
                + 16.;
            let (head, _) =
                ui.allocate_exact_size(vec2(ui.available_width() - 6., 24.), Sense::hover());
            for (rect, text) in rule_columns(head, rt.control, number_w, result_w)
                .into_iter()
                .zip(["№", l.t("Условие", "Condition"), l.t("Действие", "Action")])
            {
                c::clipped(ui, rect, text, body(size::CAPTION), p.subtle, Align::LEFT);
            }
            c::rule(ui);
            let count = self.routing.rows.len();
            if count == 0 {
                c::empty(
                    ui,
                    Icon::List,
                    l.t("Правил нет", "No rules"),
                    if self.routing.query.is_empty() {
                        l.t(
                            "Для остальных запросов используется выход по умолчанию.",
                            "Other requests use the default outbound.",
                        )
                    } else {
                        l.t("Попробуйте другой запрос.", "Try a different search.")
                    },
                );
            } else {
                let mut scroll = c::vertical_scroll()
                    .id_salt(("rules", id))
                    .auto_shrink([false, false]);
                if changed {
                    scroll = scroll.vertical_scroll_offset(0.);
                }
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.;
                    scroll.show_rows(ui, height, count, |ui, range| {
                        for i in range {
                            let n = self.routing.rows[i];
                            let rule = &route.rules[n];
                            let (title, detail) = rule_text(l, rule);
                            let (action, raw) = outcome(l, &self.store, rule.action, rule.outbound);
                            ui.push_id(("rule", n), |ui| {
                                ui.spacing_mut().item_spacing.x = 0.;
                                c::line(ui, height, |ui| {
                                    let w = ui.available_width() - 6.;
                                    let (area, r) = ui.allocate_exact_size(
                                        vec2(w - rt.control, height),
                                        Sense::click(),
                                    );
                                    c::row_background(ui, &r, false);
                                    r.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::WidgetType::Button,
                                            true,
                                            format!("{}  {title}  {detail}  {action}", n + 1),
                                        )
                                    });
                                    let [number, condition, result] = rule_columns(
                                        Rect::from_min_size(area.min, vec2(w, area.height())),
                                        rt.control,
                                        number_w,
                                        result_w,
                                    );
                                    c::clipped(
                                        ui,
                                        number,
                                        &(n + 1).to_string(),
                                        body(size::CAPTION),
                                        p.subtle,
                                        Align::LEFT,
                                    );
                                    let mut cut = c::pair(ui, condition, &title, &detail, false);
                                    cut |= c::clipped(
                                        ui,
                                        result,
                                        &action,
                                        body(rt.body_size),
                                        p.text,
                                        Align::LEFT,
                                    );
                                    if r.clicked() {
                                        command = Some(Command::Rule(Some(n)));
                                    }
                                    if cut || !raw.is_empty() {
                                        r.on_hover_text(format!(
                                            "{title}\n{detail}\n{action}\n{raw}"
                                        ));
                                    }
                                    let more = c::tool(ui, Icon::More, l.t("Действия", "Actions"));
                                    egui::Popup::menu(&more).show(|ui| {
                                        for (label, enabled, action) in [
                                            (
                                                if locked {
                                                    l.t("Просмотреть", "View")
                                                } else {
                                                    l.edit()
                                                },
                                                true,
                                                Command::Rule(Some(n)),
                                            ),
                                            (
                                                l.t("Переместить выше", "Move up"),
                                                !locked && n > 0,
                                                Command::Up(n),
                                            ),
                                            (
                                                l.t("Переместить ниже", "Move down"),
                                                !locked && n + 1 < route.rules.len(),
                                                Command::Down(n),
                                            ),
                                            (l.delete(), !locked, Command::Remove(n)),
                                        ] {
                                            if ui
                                                .add_enabled(enabled, egui::Button::new(label))
                                                .clicked()
                                            {
                                                command = Some(action);
                                                ui.close();
                                            }
                                        }
                                    });
                                });
                            });
                        }
                    });
                });
            }
        } else if self.routing.failed {
            if c::plain(ui, l.t("Повторить", "Retry"), Some(Icon::Refresh)).clicked() {
                command = Some(Command::Retry);
            }
        } else {
            c::secondary(ui, l.t("Загрузка правил…", "Loading rules…"));
        }
        if let Some(action) = command
            && ready
        {
            self.route_action(ui.ctx(), id, action, locked);
        }
    }

    fn route_action(&mut self, ctx: &Context, id: Id, cmd: Command, locked: bool) {
        match cmd {
            Command::Create => self.show(Dialog::RouteForm(Box::default())),
            Command::Activate => self.set_plan(
                ctx,
                Start {
                    route_id: Some(id),
                    ..self.current_plan()
                },
            ),
            Command::Export => self.export_route(id),
            Command::Exception => self.exception(Some(id), None),
            Command::Application => self.quick_exception(id, true, false),
            Command::Capture => self.quick_exception(id, false, true),
            Command::Delete => self.show(Dialog::Confirm(Confirm::DeleteRoute(id))),
            Command::Refresh => {
                self.store.queue(Op::RefreshRoute { id }, Purpose::Refresh);
            }
            Command::Retry => self.invalidate_route(),
            Command::Inspect => self.show(Dialog::Inspect(Box::new(Inspector::new(id)))),
            _ => {
                let Some((_, route)) = &self.route_view else {
                    return;
                };
                match cmd {
                    Command::Edit | Command::Clone => {
                        let mut form = RouteForm::new(id, route, locked);
                        if matches!(cmd, Command::Clone) {
                            form.duplicate(self.prefs.lang);
                        }
                        self.show(Dialog::RouteForm(Box::new(form)));
                    }
                    Command::Rule(index) => {
                        let rule = index.map(|n| &route.rules[n]);
                        self.show(Dialog::Rule(Box::new(RuleForm::new(
                            id, index, rule, locked,
                        ))));
                    }
                    Command::Remove(index) => {
                        self.show(Dialog::Confirm(Confirm::DeleteRule(
                            id,
                            index,
                            Box::new(route.rules[index].clone()),
                        )));
                    }
                    Command::Up(n) | Command::Down(n) if !locked => {
                        let to = if matches!(cmd, Command::Up(_)) {
                            n - 1
                        } else {
                            n + 1
                        };
                        let mut route = route.clone();
                        route.rules.swap(n, to);
                        self.show(Dialog::Progress);
                        self.submit(
                            Op::SaveRoute {
                                id: Some(id),
                                route,
                            },
                            Purpose::SaveRoute,
                        );
                    }
                    _ => {}
                }
            }
        }
    }
}

fn rule_columns(rect: Rect, control: f32, number: f32, outcome: f32) -> [Rect; 3] {
    let width = outcome.min(rect.width() * 0.38);
    let result = rect.width() - control - width - 8.;
    [
        c::column(rect, 5., number - 6.),
        c::column(rect, number + 5., result - number - 12.),
        c::column(rect, result, width),
    ]
}

pub(super) fn rule_text(l: Lang, rule: &dto::Rule) -> (String, String) {
    if let Some(t) = Target::managed(rule) {
        let description = match t {
            Target::Domain(_) => l.t("Точный домен", "Exact host"),
            Target::Suffix(_) => l.t("Домен и поддомены", "Domain and subdomains"),
            Target::Network(_) => l.t("IP или подсеть", "IP or network"),
            Target::App(_) => l.t("Приложение", "Application"),
            Target::Process(_) => l.t("Процесс", "Process"),
        };
        return (t.value(), description.into());
    }
    let compact = routes::compact_rule(rule);
    let name = routes::label(&compact);
    let mut detail = Vec::new();
    for (key, label) in [
        ("domain", l.t("Точный домен", "Exact host")),
        (
            "domain_suffix",
            l.t("Домен и поддомены", "Domain and subdomains"),
        ),
        ("domain_keyword", l.t("Часть имени", "Host contains")),
        ("domain_regex", l.t("Шаблон домена", "Host pattern")),
        ("ip_cidr", l.t("IP или подсеть", "IP or network")),
        ("process_name", l.t("Процесс", "Process")),
        ("process_path", l.t("Приложение", "Application")),
        ("process_path_regex", l.t("Шаблон пути", "Path pattern")),
        ("network", l.t("Сеть", "Network")),
        ("protocol", l.t("Протокол", "Protocol")),
        ("port", l.t("Порт", "Port")),
        ("rule_set", l.t("Набор правил", "Rule set")),
    ] {
        if let Some(values) = compact[key].as_array() {
            let item = values
                .first()
                .map(|s| {
                    s.as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| s.to_string())
                })
                .unwrap_or_default();
            let mut line = label.to_owned();
            if item != name && !item.is_empty() {
                line.push_str(&format!("  {item}"));
            }
            if values.len() > 1 {
                line.push_str(&format!(" +{}", values.len() - 1));
            }
            detail.push(line);
        }
    }
    if detail.is_empty() {
        detail.push(l.t("Составное правило", "Advanced rule").to_owned());
    }
    (name.into(), detail.join("   ·   "))
}

pub(super) fn outcome(
    l: Lang,
    store: &Store,
    action: dto::Action,
    target: Option<dto::Target>,
) -> (String, String) {
    use dto::Action::*;
    let text = match action {
        Route => {
            if let Some(target) = target {
                return target_reference(l, store, target);
            }
            l.t("По умолчанию", "Default")
        }
        Reject => l.outbound("block"),
        HijackDns => l.outbound("hijack-dns"),
        Bypass => l.t("Обход", "Bypass"),
        RouteOptions => l.t("Параметры", "Options"),
        Sniff => l.t("Определить протокол", "Detect protocol"),
        Resolve => l.t("Запрос DNS", "DNS lookup"),
    };
    (text.into(), String::new())
}

pub(super) fn target_name(l: Lang, store: &Store, target: dto::Target) -> String {
    if let dto::Target::Profile(id) = target {
        return super::selector::profile_reference(l, store, id).0;
    }
    l.outbound(&target.tag()).to_owned()
}

pub(super) fn target_reference(l: Lang, store: &Store, target: dto::Target) -> (String, String) {
    if let dto::Target::Profile(id) = target {
        return super::selector::profile_reference(l, store, id);
    }
    let name = match target {
        dto::Target::DIRECT => l.t("Напрямую (без VPN)", "Direct (bypass VPN)").to_owned(),
        dto::Target::PROXY => l.t("Через VPN", "Via VPN").to_owned(),
        _ => l.outbound(&target.tag()).to_owned(),
    };
    (name, String::new())
}
