use super::*;
use crate::{core_client::dto::Secret, routes::strip_scheme};
use std::collections::VecDeque;

#[derive(Default)]
pub(super) struct RouteImport {
    data: Secret,
    preview: Option<RouteSource>,
    pub reveal: bool,
    automatic: bool,
    created: Vec<(Id, String)>,
}

enum RouteSource {
    File(Box<dto::Route>),
    Remote(VecDeque<dto::Route>),
}

fn source_host(route: &dto::Route) -> String {
    route
        .remote_url
        .as_ref()
        .and_then(|value| url::Url::parse(&value.0).ok())
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_default()
}

impl App {
    pub(super) fn route_preview(&mut self, route: Box<dto::Route>) {
        if let Some(Dialog::RouteImport(form)) = &mut self.dialog {
            form.preview = Some(RouteSource::File(route));
        }
    }
    pub(super) fn source_preview(
        &mut self,
        sources: Vec<crate::core_client::Source>,
        remote: bool,
    ) {
        if sources.is_empty() || sources.len() > 32 || sources.iter().any(|s| s.route != remote) {
            self.dialog_issue = Some(Issue::InvalidRoute);
            return;
        }
        if remote {
            let routes = sources
                .into_iter()
                .map(|s| dto::Route {
                    name: s.name,
                    remote_url: Some(s.url),
                    ..Default::default()
                })
                .collect();
            if let Some(Dialog::RouteImport(form)) = &mut self.dialog {
                form.preview = Some(RouteSource::Remote(routes));
            }
        } else if let Some(source) = sources.into_iter().next() {
            self.new_group(Some(source.url));
            if let Some(Dialog::Group(form)) = &mut self.dialog {
                form.group.name = source.name;
            }
        }
    }
    pub(super) fn import_route(&mut self, data: Option<Secret>) {
        if let Some(Dialog::RouteImport(form)) = &mut self.dialog {
            form.data = data.unwrap_or_default();
            form.preview = None;
            form.created.clear();
            self.dialog_issue = None;
        } else {
            self.show(Dialog::RouteImport(Box::new(RouteImport {
                data: data.unwrap_or_default(),
                ..Default::default()
            })));
        }
    }
    pub(super) fn remote_saved(&mut self, id: Id) {
        self.store.queue(Op::RefreshRoute { id }, Purpose::Refresh);
        if let Some(Dialog::RouteImport(form)) = &mut self.dialog
            && let Some(RouteSource::Remote(routes)) = &mut form.preview
        {
            if let Some(saved) = routes.pop_front() {
                form.created.push((id, source_host(&saved)));
            }
            if let Some(next) = routes.front() {
                let mut route = next.clone();
                route.auto_update = form.automatic;
                self.submit(
                    Op::SaveRoute {
                        id: None,
                        route: Box::new(route),
                    },
                    Purpose::AddSource,
                );
            }
        }
    }

    pub(super) fn route_import_editor(&mut self, ui: &mut Ui, form: &mut RouteImport) -> bool {
        let l = self.prefs.lang;
        if dialog_header(ui, l, l.t("Импорт маршрутов", "Import routes")) {
            return true;
        }
        if let Some(RouteSource::Remote(routes)) = &form.preview
            && !form.created.is_empty()
        {
            let ready = form
                .created
                .iter()
                .filter(|(id, _)| {
                    self.store
                        .route(*id)
                        .is_some_and(|route| route.last_update > 0)
                })
                .count();
            let pending = self.store.pending(Purpose::Refresh) || !self.store.jobs.is_empty();
            c::secondary(
                ui,
                format!(
                    "{} · {}/{}",
                    l.t("Маршрутов создано", "Routes created"),
                    form.created.len(),
                    form.created.len() + routes.len(),
                ),
            );
            c::secondary(ui, format!("{} · {ready}", l.t("Готово", "Ready")));
            if pending && ready < form.created.len() {
                c::caption(ui, l.t("Идёт загрузка правил", "Downloading rules"));
            } else if ready < form.created.len() {
                c::caption(
                    ui,
                    l.t(
                        "Для остальных маршрутов загрузка ещё не подтверждена.",
                        "Download is still unconfirmed for the remaining routes.",
                    ),
                );
            }
            let hosts = form
                .created
                .iter()
                .map(|(_, host)| host.as_str())
                .filter(|host| !host.is_empty())
                .collect::<std::collections::BTreeSet<_>>();
            if !hosts.is_empty() {
                c::caption(
                    ui,
                    format!(
                        "{} · {}",
                        l.t("Источники", "Sources"),
                        hosts.into_iter().collect::<Vec<_>>().join(", ")
                    ),
                );
            }
            if routes.is_empty() {
                return c::plain(ui, l.close(), None).clicked();
            }
        }
        match &mut form.preview {
            None => {
                let label =
                    c::field_label(ui, l.t("Ссылка, JSON или base64", "Link, JSON or base64"));
                if form.data.0.len() <= 8192 {
                    ui.add(
                        egui::TextEdit::multiline(&mut form.data.0)
                            .password(!form.reveal)
                            .desired_width(ui.available_width())
                            .desired_rows(4)
                            .margin(egui::Margin::same(8))
                            .char_limit(dto::MAX_DOCUMENT),
                    )
                    .labelled_by(label.id);
                } else {
                    c::secondary(ui, l.bytes(form.data.0.len() as u64));
                }
                c::line(ui, 32., |ui| {
                    if c::plain(
                        ui,
                        l.t("Из буфера", "Paste"),
                        Some(crate::design::icons::Icon::Clipboard),
                    )
                    .clicked()
                    {
                        match self.clipboard.read() {
                            Ok(text) => form.data = text,
                            Err(e) => self.dialog_issue = Some(e),
                        }
                    }
                    if c::plain(
                        ui,
                        l.t("Открыть файл", "Open file"),
                        Some(crate::design::icons::Icon::FolderOpen),
                    )
                    .clicked()
                    {
                        self.file(ui.ctx(), FileJob::Read(None, Destination::Route));
                    }
                    if form.data.0.len() <= 8192 {
                        c::checkbox(ui, &mut form.reveal, l.t("Показать", "Show"));
                    }
                });
            }
            Some(RouteSource::File(doc)) => {
                c::section(ui, &doc.name);
                c::secondary(
                    ui,
                    l.t(
                        "Источник: документ · Маршрутов: 1",
                        "Source: document · Routes: 1",
                    ),
                );
                if doc.rule_set.iter().any(|set| set.file.is_empty()) {
                    c::caption(ui,l.t(
                        "Перед подключением назначьте локальные файлы SRS в параметрах маршрута. Источники не загружаются автоматически.",
                        "Assign local SRS files in the routing profile before connecting. Imported sources are never fetched automatically."
                    ));
                }
                c::secondary(
                    ui,
                    format!(
                        "{}  {}   ·   {}",
                        l.t("Правил", "Rules"),
                        doc.rules.len(),
                        if doc.raw {
                            l.t("Исходный JSON", "Raw JSON").to_owned()
                        } else {
                            super::routing::target_name(l, &self.store, doc.default_outbound)
                        }
                    ),
                );
                c::caption(
                    ui,
                    l.t(
                        "Будет создан отдельный профиль маршрутизации.",
                        "This creates a separate routing profile.",
                    ),
                );
            }
            Some(RouteSource::Remote(routes)) => {
                c::secondary(
                    ui,
                    format!(
                        "{} · {}",
                        l.t("Маршрутов к созданию", "Routes to create"),
                        routes.len()
                    ),
                );
                c::secondary(ui,l.t("Ядро загрузит правила с указанных сайтов. Проверьте источники перед добавлением.","The core will download rules from these sites. Check the sources before adding them."));
                for route in routes {
                    let host = source_host(route);
                    ui.label(format!("{}   ·   {host}", route.name));
                }
                c::switch_line(
                    ui,
                    l.t("Обновлять автоматически", "Automatic refresh"),
                    &mut form.automatic,
                );
            }
        }
        if form.preview.is_some() && c::quiet(ui, l.t("Изменить данные", "Edit source")).clicked()
        {
            form.preview = None;
            form.created.clear();
            self.dialog_issue = None;
        }
        let label = match &form.preview {
            None => l.t("Проверить", "Preview"),
            Some(RouteSource::File(_)) => l.t("Создать маршрут", "Create route"),
            Some(RouteSource::Remote(_)) => l.t("Создать и загрузить", "Create and download"),
        };
        match dialog_buttons(ui, l, label, !form.data.0.trim().is_empty(), false) {
            Decision::Cancel => true,
            Decision::Submit => {
                match &form.preview {
                    None => {
                        let text = form.data.0.trim();
                        let is_http = strip_scheme(text, "https://").is_some()
                            || strip_scheme(text, "http://").is_some();
                        if strip_scheme(text, "throne://remoteroute/").is_some()
                            || (is_http && text.len() <= dto::MAX_DOCUMENT / 4 * 3)
                        {
                            let data = if is_http {
                                Secret(format!(
                                    "throne://remoteroute/{}",
                                    dto::encode64(text.as_bytes())
                                ))
                            } else {
                                Secret(text.to_owned())
                            };
                            self.submit(Op::PreviewSource { data }, Purpose::PreviewSource(true));
                        } else {
                            self.submit(
                                Op::PreviewRoute {
                                    data: form.data.clone(),
                                },
                                Purpose::PreviewRoute,
                            );
                        }
                    }
                    Some(RouteSource::File(_)) => self.submit(
                        Op::ImportRoute {
                            data: form.data.clone(),
                        },
                        Purpose::SaveRoute,
                    ),
                    Some(RouteSource::Remote(routes)) => {
                        if let Some(first) = routes.front() {
                            let mut route = first.clone();
                            route.auto_update = form.automatic;
                            self.submit(
                                Op::SaveRoute {
                                    id: None,
                                    route: Box::new(route),
                                },
                                Purpose::AddSource,
                            );
                        }
                    }
                }
                false
            }
            _ => false,
        }
    }
}
