//! Native egui passes without a GPU, saved preferences, global shortcuts or
//! real clipboard access. Hit targets are found in rendered text, not pixels.
use super::*;
use egui::{Event as Input, Key, Modifiers, Pos2};

struct WindowTest {
    ctx: Context,
    app: App,
    size: egui::Vec2,
    time: f64,
    viewport_focused: Option<bool>,
}

impl WindowTest {
    fn new(backend: &str) -> Self {
        let ctx = Context::default();
        let options =
            Options::parse([backend, "--no-save", "--no-tray", "--lang", "en"].map(Into::into))
                .unwrap();
        let app = App::new(
            &ctx,
            options,
            Rc::new(Cell::new(false)),
            platform::RootWake::fallback(&ctx),
        );
        let mut window = Self {
            ctx,
            app,
            size: layout::INITIAL.into(),
            time: 0.,
            viewport_focused: None,
        };
        window.until(|app| {
            app.store.catalog_version > 0 && app.store.ready_settings && !app.store.loading()
        });
        window.frame(vec![]);
        window
    }

    fn frame(&mut self, events: Vec<Input>) -> egui::FullOutput {
        self.time += 0.05;
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            modifiers: events
                .iter()
                .find_map(|e| match e {
                    Input::Key { modifiers, .. } => Some(*modifiers),
                    _ => None,
                })
                .unwrap_or_default(),
            events,
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .focused = self.viewport_focused;
        self.ctx.run(input, |ctx| self.app.frame(ctx))
    }

    fn until(&mut self, ready: impl Fn(&App) -> bool) {
        let end = Instant::now() + Duration::from_secs(6);
        while !ready(&self.app) {
            assert!(
                Instant::now() < end,
                "timeout at {:?}, issue {:?}, dialog {:?}",
                self.app.store.link.phase,
                self.app.store.issue,
                self.app.dialog_issue
            );
            self.frame(vec![]);
            std::thread::yield_now();
        }
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        let key_event = |pressed| Input::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        };
        self.frame(vec![key_event(true)]);
        self.frame(vec![key_event(false)]);
    }

    #[track_caller]
    fn text(&mut self, label: &str) -> Pos2 {
        self.frame(vec![]);
        let output = self.frame(vec![]);
        let visible = Rect::from_min_size(Pos2::ZERO, self.size);
        output
            .shapes
            .iter()
            .rev()
            .find_map(|item| {
                if let egui::Shape::Text(t) = &item.shape
                    && t.galley.text() == label
                {
                    let rect = Rect::from_min_size(t.pos, t.galley.size());
                    let point = rect.center();
                    if visible.contains(point) && item.clip_rect.contains(point) {
                        return Some(point);
                    }
                }
                None
            })
            .unwrap_or_else(|| panic!("missing visible label {label} at {:?}", self.size))
    }

    #[track_caller]
    fn click(&mut self, label: &str) {
        let pos = self.text(label);
        self.click_at(pos);
    }

    #[track_caller]
    fn click_switch(&mut self, label: &str) {
        let label_pos = self.text(label);
        let output = self.frame(vec![]);
        let knob = output
            .shapes
            .iter()
            .rev()
            .find_map(|item| {
                if let egui::Shape::Rect(r) = &item.shape
                    && (r.rect.width() - 38.).abs() < 0.5
                    && (r.rect.height() - 22.).abs() < 0.5
                    && (r.rect.center().y - label_pos.y).abs() < 16.
                {
                    Some(r.rect.center())
                } else {
                    None
                }
            })
            .unwrap_or_else(|| panic!("missing switch knob for {label}"));
        self.click_at(knob);
    }

    #[track_caller]
    fn click_id(&mut self, id: egui::Id) {
        self.frame(vec![]);
        let _ = self.frame(vec![]);
        let rect = self
            .ctx
            .read_response(id)
            .unwrap_or_else(|| panic!("missing widget response for {id:?}"))
            .rect;
        self.click_at(rect.center());
    }

    fn click_at(&mut self, pos: Pos2) {
        let mouse = |pressed| Input::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Input::PointerMoved(pos)]);
        self.frame(vec![mouse(true)]);
        self.frame(vec![mouse(false)]);
        self.frame(vec![Input::PointerGone]);
    }
}

#[test]
fn appearance_icon_picker_switches_builtins_installs_and_removes_custom() {
    let mut w = WindowTest::new("--mock");
    let dir = tempfile::tempdir().unwrap();
    let prefs_path = dir.path().join("ui.json");
    let custom_path = app_icon::custom_icon_path(dir.path());
    w.app.prefs_path = Some(prefs_path.clone());
    w.app.go(Page::Settings);
    w.app.settings.tab = settings::Section::Appearance;
    w.app.settings.scroll_to_app_icon = true;
    w.text("App icon");

    for choice in BUILTIN_ICONS
        .into_iter()
        .skip(1)
        .chain([AppIcon::MobiusVortex])
    {
        w.click(choice.label(Lang::En));
        assert_eq!(w.app.prefs.app_icon, choice);
        assert_eq!(w.app.applied_icon, choice);
        assert_eq!(
            Preferences::load(Some(&prefs_path)).unwrap().app_icon,
            choice
        );
    }

    let source = dir.path().join("source.png");
    image::RgbImage::from_pixel(32, 24, image::Rgb([25, 110, 200]))
        .save(&source)
        .unwrap();
    w.app
        .file(&w.ctx, FileJob::Read(Some(source), Destination::AppIcon));
    w.until(|app| app.applied_icon == AppIcon::Custom);
    assert_eq!(w.app.prefs.app_icon, AppIcon::Custom);
    assert_eq!(
        Preferences::load(Some(&prefs_path)).unwrap().app_icon,
        AppIcon::Custom
    );
    assert_eq!(w.app.custom_icon_thumb.as_ref().unwrap().size(), [96, 96]);
    assert_eq!(
        w.app.custom_icon,
        app_icon::load_custom_icon(Some(dir.path()))
    );
    assert!(custom_path.is_file());

    w.click("Default");
    assert_eq!(w.app.applied_icon, AppIcon::MobiusVortex);
    assert!(custom_path.is_file());
    w.click("Custom icon");
    assert_eq!(w.app.applied_icon, AppIcon::Custom);
    w.click("Remove custom");
    assert_eq!(w.app.prefs.app_icon, AppIcon::MobiusVortex);
    assert_eq!(w.app.applied_icon, AppIcon::MobiusVortex);
    assert_eq!(
        Preferences::load(Some(&prefs_path)).unwrap().app_icon,
        AppIcon::MobiusVortex
    );
    assert!(w.app.custom_icon.is_none());
    assert!(w.app.custom_icon_thumb.is_none());
    assert!(!custom_path.exists());
}

#[test]
fn app_icon_hot_reload_reads_custom_bytes_and_updates_the_viewport() {
    let mut w = WindowTest::new("--mock");
    let custom = app_icon::normalize_custom_icon(app_icon::DEFAULT_PNG).unwrap();
    w.app.install_custom_icon(&w.ctx, custom.clone());
    assert!(w.app.config_dir().is_none());
    assert_eq!(w.app.custom_icon.as_deref(), Some(custom.as_slice()));
    w.app.reset_custom_icon(&w.ctx);

    let dir = tempfile::tempdir().unwrap();
    let prefs_path = dir.path().join("ui.json");
    w.app.prefs_path = Some(prefs_path.clone());
    app_icon::save_custom_icon(dir.path(), &custom).unwrap();
    Preferences {
        app_icon: AppIcon::Custom,
        ..Preferences::default()
    }
    .save(&prefs_path)
    .unwrap();
    let mut input = egui::RawInput::default();
    input
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .focused = Some(true);
    let output = w.ctx.run(input, |ctx| w.app.hot_reload_themes(ctx));
    assert_eq!(w.app.applied_icon, AppIcon::Custom);
    assert_eq!(w.app.custom_icon, Some(custom));
    assert!(w.app.custom_icon_thumb.is_some());
    assert!(
        output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .iter()
            .any(|cmd| {
                matches!(cmd, Window::Icon(Some(icon)) if icon.width == 256 && icon.height == 256)
            })
    );
}

#[test]
fn custom_icon_file_reloads_on_show_without_changing_preferences() {
    let mut w = WindowTest::new("--mock");
    let dir = tempfile::tempdir().unwrap();
    let prefs_path = dir.path().join("ui.json");
    w.app.prefs_path = Some(prefs_path.clone());
    let original = AppIcon::HiddenAlcove.builtin_png().unwrap();
    let replacement = AppIcon::ObsidianVeil.builtin_png().unwrap();
    w.app.install_custom_icon(&w.ctx, original.to_vec());
    w.frame(vec![]);

    w.app.hidden.set(true);
    app_icon::save_custom_icon(dir.path(), replacement).unwrap();
    w.viewport_focused = Some(true);
    w.frame(vec![]);
    assert_eq!(w.app.custom_icon.as_deref(), Some(original));

    w.app.hidden.set(false);
    let output = w.frame(vec![]);
    let expected =
        platform::logo_rgba(active_logo_variant(&w.ctx, &w.app.prefs), replacement).into_raw();
    assert!(
        output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .iter()
            .any(|cmd| matches!(cmd, Window::Icon(Some(icon)) if icon.rgba == expected))
    );
    assert_eq!(w.app.custom_icon.as_deref(), Some(replacement));
    assert_eq!(w.app.custom_icon_thumb.as_ref().unwrap().size(), [96, 96]);
    assert_eq!(
        Preferences::load(Some(&prefs_path)).unwrap().app_icon,
        AppIcon::Custom
    );

    w.viewport_focused = Some(false);
    w.frame(vec![]);
    app_icon::delete_custom_icon(dir.path()).unwrap();
    w.viewport_focused = Some(true);
    let output = w.frame(vec![]);
    let default = platform::logo_rgba(
        active_logo_variant(&w.ctx, &w.app.prefs),
        app_icon::DEFAULT_PNG,
    )
    .into_raw();
    assert!(
        output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .iter()
            .any(|cmd| matches!(cmd, Window::Icon(Some(icon)) if icon.rgba == default))
    );
    assert!(w.app.custom_icon.is_none());
    assert!(w.app.custom_icon_thumb.is_none());
    assert_eq!(w.app.applied_icon, AppIcon::Custom);
}

#[test]
fn app_icon_cards_and_custom_actions_fit_both_languages_and_window_widths() {
    let mut w = WindowTest::new("--mock");
    let custom = AppIcon::HiddenAlcove.builtin_png().unwrap();
    w.app.go(Page::Settings);
    w.app.settings.tab = settings::Section::Appearance;

    for l in [Lang::Ru, Lang::En] {
        w.app.prefs.lang = l;
        for size in [layout::INITIAL, layout::MIN] {
            w.size = size.into();
            w.app.install_custom_icon(&w.ctx, custom.to_vec());
            w.app.notice = None;
            w.app.settings.scroll_to_app_icon = true;
            w.frame(vec![]);
            let output = w.frame(vec![]);
            let visible = Rect::from_min_size(Pos2::ZERO, w.size);
            let badge = l.t("По умолч.", "Default");
            let choose = l.t("Выбрать файл…", "Choose image…");
            let remove = l.t("Удалить свою", "Remove custom");
            let default = l.t("По умолчанию", "Default");
            let mut labels: Vec<_> = BUILTIN_ICONS
                .into_iter()
                .map(|choice| choice.label(l))
                .collect();
            labels.extend([AppIcon::Custom.label(l), badge, choose, remove, default]);
            let mut rendered = Vec::new();
            for shape in output.shapes {
                if let egui::Shape::Text(t) = shape.shape
                    && labels.contains(&t.galley.text())
                {
                    let rect = Rect::from_min_size(t.pos, t.galley.size());
                    assert!(
                        !t.galley.elided
                            && visible
                                .intersect(shape.clip_rect)
                                .expand(1.)
                                .contains_rect(rect),
                        "clipped text {:?} at {size:?} in {l:?}",
                        t.galley.text()
                    );
                    assert!(
                        rendered
                            .iter()
                            .all(|(_, previous)| !rect.intersects(*previous)),
                        "overlapping text {:?} at {size:?} in {l:?}",
                        t.galley.text()
                    );
                    rendered.push((t.galley.text().to_owned(), rect));
                }
            }
            let mut actual: Vec<_> = rendered.iter().map(|(label, _)| label.as_str()).collect();
            actual.sort_unstable();
            labels.sort_unstable();
            assert_eq!(actual, labels, "missing labels at {size:?} in {l:?}");

            w.click(AppIcon::ObsidianVeil.label(l));
            assert_eq!(w.app.applied_icon, AppIcon::ObsidianVeil);
            w.click(AppIcon::Custom.label(l));
            assert_eq!(w.app.applied_icon, AppIcon::Custom);
            w.click(default);
            assert_eq!(w.app.applied_icon, AppIcon::MobiusVortex);
            w.click(remove);
            assert!(w.app.custom_icon.is_none());
        }
    }
}

#[test]
fn keyboard_navigation_and_picker_use_current_snapshot() {
    let mut w = WindowTest::new("--mock");
    w.key(Key::Num2, Modifiers::COMMAND);
    assert!(w.app.page == Page::Profiles);
    w.app.catalog.filter = Filter::default();
    w.key(Key::F, Modifiers::COMMAND);
    w.frame(vec![Input::Text("London".into())]);
    assert_eq!(w.app.catalog.index.rows.len(), 1);
    w.key(Key::Num1, Modifiers::COMMAND);
    w.key(Key::K, Modifiers::COMMAND);
    assert!(matches!(w.app.dialog, Some(Dialog::Server(_))));
    w.frame(vec![Input::Text("Stockholm".into())]);
    w.text("No matches");
    w.key(Key::Enter, Modifiers::NONE);
    assert!(matches!(w.app.dialog, Some(Dialog::Server(_))));
    w.key(Key::Escape, Modifiers::NONE);
    w.key(Key::K, Modifiers::COMMAND);
    w.frame(vec![Input::Text("London".into())]);
    w.click("Select only");
    assert!(w.app.dialog.is_none());
    assert_eq!(w.app.store.current().unwrap().name, "London");
    assert_eq!(w.app.store.link.phase, Phase::Idle);
    assert!(w.app.store.recent_profile_ids.is_empty());
    w.key(Key::K, Modifiers::COMMAND);
    w.frame(vec![Input::Text("London".into())]);
    w.key(Key::Enter, Modifiers::NONE);
    w.until(|a| a.store.link.phase == Phase::Online);
    assert_eq!(w.app.store.recent_profile_ids, [7]);
    w.text("Connected");
    w.key(Key::E, Modifiers::COMMAND);
    assert!(matches!(w.app.dialog, Some(Dialog::Exception(_))));
    w.key(Key::Num5, Modifiers::COMMAND);
    assert!(w.app.page == Page::Home);
    w.key(Key::Escape, Modifiers::NONE);
    assert!(w.app.dialog.is_none());
    w.click("Disconnect");
    w.until(|a| a.store.link.phase == Phase::Idle);
}

#[test]
fn compact_exception_keeps_confirmation_visible_and_can_cancel_restart() {
    let mut w = WindowTest::new("--mock");
    w.size = layout::MIN.into();
    w.app.prefs.lang = Lang::Ru;
    w.app.prefs.theme = Appearance::Dark;
    w.app.prefs.theme_preset = "apple-dark".into();
    w.app.toggle(&w.ctx);
    w.until(|a| a.store.link.phase == Phase::Online);
    w.app.exception(None, Some("music.example.net".into()));
    // The first layout queues the coverage check. Waiting before that
    // frame can click the disabled button while the reply is still in flight.
    w.frame(vec![]);
    w.until(|a| !a.store.pending(Purpose::Coverage(1)));
    w.click(Lang::Ru.add());
    assert!(w.app.pause_question.is_some());
    w.click("Отмена");
    assert!(w.app.pause_question.is_none());
    assert!(matches!(w.app.dialog, Some(Dialog::Exception(_))));
    assert_eq!(w.app.store.link.phase, Phase::Online);
    assert!(!w.app.store.pending(Purpose::Pause));
    w.click(Lang::Ru.add());
    w.click("Сохранить и переподключиться");
    w.until(|a| a.dialog.is_none() && a.store.link.phase == Phase::Online && !a.store.loading());
    assert!(w.app.store.issue.is_none());
}

#[test]
fn clean_start_and_failed_session_have_distinct_actions() {
    let mut w = WindowTest::new("--empty");
    w.click("Create manually");
    assert!(matches!(w.app.dialog, Some(Dialog::Profile(_))));
    w.key(Key::Escape, Modifiers::NONE);
    w.app.store.offline(Issue::Offline);
    w.text("Core unavailable");
    w.click("Retry");
    w.until(|a| a.store.catalog_version > 0 && a.store.link.phase == Phase::Idle);
    assert!(w.app.store.profiles.is_empty());
    w.click("Add subscription");
    assert!(matches!(w.app.dialog, Some(Dialog::Group(_))));
    w.app.dismiss();
    w.app.close(&w.ctx);
    w.until(|a| a.exiting);
}

#[test]
fn hiding_dismisses_codes_and_masks_unsaved_credentials() {
    let mut w = WindowTest::new("--mock");
    w.app.new_profile();
    let Some(Dialog::Profile(form)) = &mut w.app.dialog else {
        panic!()
    };
    form.reveal = true;
    form.server = "test.example.org".into();
    w.app.hidden.set(true);
    w.frame(vec![]);
    let Some(Dialog::Profile(form)) = &w.app.dialog else {
        panic!()
    };
    assert!(!form.reveal);
    assert_eq!(form.server, "test.example.org");
    w.app
        .show(Dialog::OtpCode(credentials::Code::new(dto::OtpCode {
            code: dto::Secret("000000".into()),
            remaining: Some(30),
        })));
    w.frame(vec![]);
    assert!(w.app.dialog.is_none());
    assert!(!w.app.store.pending(Purpose::Stats));
}

#[test]
fn selecting_all_after_catalog_shrinks_does_not_reuse_indexes() {
    let mut w = WindowTest::new("--mock");
    w.app.go(Page::Profiles);
    w.frame(vec![]);
    w.app.catalog.filter = Filter::default();
    w.frame(vec![]);
    assert!(w.app.catalog.index.rows.len() > 5);
    w.app.store.profiles = Default::default();
    w.key(Key::A, Modifiers::COMMAND);
    assert!(w.app.catalog.selection.is_empty());
}

#[test]
fn group_menu_uses_the_selected_id() {
    let mut w = WindowTest::new("--mock");
    w.app.go(Page::Profiles);
    w.size = vec2(1280., 820.);
    let _ = w.frame(vec![]);
    let output = w.frame(vec![]);
    let has_count = output.shapes.iter().any(|s| match &s.shape {
        egui::Shape::Text(t) => t.galley.text() == "9",
        _ => false,
    });
    assert!(has_count, "expected subscription count badge 9");
    w.click("monkvpn");
    assert_eq!(w.app.catalog.filter.group, Some(3));
    assert_eq!(w.app.catalog.index.rows.len(), 9);
    w.click("All");
    assert_eq!(w.app.catalog.index.rows.len(), 25);
}

#[test]
fn automatic_choice_and_pinned_server_round_trip() {
    let mut w = WindowTest::new("--mock");
    let mut profile = crate::forms::ProfileForm::new(2, dto::Protocol::Autoselector);
    profile.name = "Automatic north".into();
    if let Some(crate::forms::Composite::Selector(options)) = &mut profile.composite {
        options.name_filter = "^(Auto |Auto 2 |🇪🇺 🤖 AI)".into();
    }
    w.app.fetch(
        Op::SaveProfile {
            id: None,
            group_id: 1,
            profile: profile.build().unwrap(),
        },
        Purpose::SaveProfile,
    );
    w.until(|a| a.dialog.is_none() && a.store.profiles.len() == 27);
    let id = w
        .app
        .store
        .profiles
        .iter()
        .find(|p| p.name == "Automatic north")
        .unwrap()
        .id;
    let first = selector::profile_reference(Lang::En, &w.app.store, 1).0;
    let pinned = selector::profile_reference(Lang::En, &w.app.store, 2).0;
    w.app.store.link.selected = Some(id);
    w.click("Auto · members");
    w.until(|a| a.waiting.is_none());
    w.text(&first);
    w.key(Key::Escape, Modifiers::NONE);
    w.click("Connect");
    w.until(|a| a.store.link.phase == Phase::Online);
    w.click("Auto · members");
    w.until(|a| a.waiting.is_none());
    let pin_menu = w.text("Automatic");
    w.click_at(pin_menu);
    w.click(&pinned);
    w.click("Apply");
    w.until(|a| a.waiting.is_none());
    assert!(w.app.dialog_issue.is_none());
    w.key(Key::Escape, Modifiers::NONE);
    w.click("Auto · members");
    w.until(|a| a.waiting.is_none());
    w.text("33 ms   ·   Active");
    w.click("History");
    w.until(|a| a.waiting.is_none());
    w.text(&first);
    w.click("Live");
    w.until(|a| a.waiting.is_none());
    w.frame(vec![]);
    w.frame(vec![]);
    let apply = w.text("Apply");
    w.click_at(apply - egui::vec2(230., 0.));
    w.click("Automatic");
    w.click("Apply");
    w.until(|a| a.waiting.is_none());
    w.text("26 ms   ·   Active");
}

#[test]
fn cancelled_quit_preserves_the_profile_editor() {
    let mut w = WindowTest::new("--mock");
    w.app.new_profile();
    let Some(Dialog::Profile(form)) = &mut w.app.dialog else {
        panic!()
    };
    form.name = "Pending server".into();
    w.app.close(&w.ctx);
    w.click("Cancel");
    assert!(!w.app.quit_requested);
    let Some(Dialog::Profile(form)) = &w.app.dialog else {
        panic!()
    };
    assert_eq!(form.name, "Pending server");
    w.app.close(&w.ctx);
    w.click("Quit");
    w.until(|a| a.exiting);
}

#[test]
fn exception_dialog_allows_selected_candidates_with_empty_input() {
    let mut w = WindowTest::new("--mock");
    w.app.exception(None, None);
    w.frame(vec![]);
    w.until(|a| !a.store.pending(Purpose::Coverage(1)));
    let Some(Dialog::Exception(form)) = &mut w.app.dialog else {
        panic!()
    };
    form.seed_candidate_only("cdn.example.net");
    w.frame(vec![]);
    let capture = dto::Capture {
        site: "example.org".into(),
        events: vec![dto::CaptureIssue {
            host: "media.example.net".into(),
            reason: dto::Reason::NetworkError,
        }],
        observed: vec![],
        blocked: 0,
    };
    w.app.capturing = Some("example.org".into());
    w.app.accept_capture(capture);
    w.frame(vec![]);
    w.click("Add");
    assert!(w.app.dialog_issue.is_none());
    w.until(|a| a.dialog.is_none() && !a.store.loading());
}

#[test]
fn catalog_tests_exact_shown_and_selected_snapshots() {
    let mut w = WindowTest::new("--mock");
    w.app.go(Page::Profiles);
    w.frame(vec![]);
    let archived = w
        .app
        .store
        .profiles
        .iter()
        .find(|p| p.group == 4)
        .unwrap()
        .id;
    assert!(w.app.catalog.index.position(archived).is_none());
    w.app.catalog.filter = Filter::default();
    w.app.catalog.filter.text = "London".into();
    let out = w.frame(vec![]);
    let rendered: Vec<String> = out
        .shapes
        .iter()
        .filter_map(|item| match &item.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
            _ => None,
        })
        .collect();
    assert!(
        !rendered
            .iter()
            .any(|t| t.contains("Test shown") || t.contains("Проверить показанные")),
        "redundant bottom Test shown button should be removed"
    );
    w.click_id(egui::Id::new("more_tests"));
    assert!(matches!(&w.app.dialog, Some(Dialog::Test(ids, ..)) if ids == &[7]));
    w.app.dismiss();

    w.app.catalog.filter.text.clear();
    w.frame(vec![]);
    w.app.catalog.selection.extend([7, 9]);
    let out = w.frame(vec![]);
    assert!(!out.shapes.iter().any(|item| match &item.shape {
        egui::Shape::Text(t) => t.galley.text().contains("Test selected"),
        _ => false,
    }));

    w.app.catalog.filter.group = Some(4);
    w.frame(vec![]);
    assert!(w.app.catalog.index.position(archived).is_some());
    w.click_id(egui::Id::new("more_tests"));
    assert!(w.app.dialog.is_none());

    w.app.request_start(Start {
        profile_id: archived,
        ..w.app.current_plan()
    });
    w.until(|a| a.store.link.phase == Phase::Online);
    w.app.go(Page::Home);
    assert_eq!(w.app.store.link.current(), Some(archived));
    w.click("Disconnect");
    w.until(|a| a.store.link.phase == Phase::Idle);
    assert_ne!(w.app.store.link.current(), Some(archived));
}

#[test]
fn manual_import_defaults_to_local_group_from_subscription_view() {
    let mut w = WindowTest::new("--mock");
    w.app.catalog.filter.group = Some(2);
    w.app.import_profiles(None);
    assert!(matches!(&w.app.dialog, Some(Dialog::Import(form)) if form.group == Some(1)));
}

#[test]
fn repeated_enter_on_connected_catalog_row_keeps_network_online() {
    let mut w = WindowTest::new("--mock");
    w.app.toggle(&w.ctx);
    w.until(|a| a.store.link.phase == Phase::Online);
    let id = w.app.store.link.runtime.profile_id.unwrap();
    w.app.go(Page::Profiles);
    w.frame(vec![]);
    w.app.catalog.selection.insert(id);
    for _ in 0..2 {
        w.key(Key::Enter, Modifiers::NONE);
        assert_eq!(w.app.store.link.runtime.profile_id, Some(id));
        assert_eq!(w.app.store.link.phase, Phase::Online);
        assert!(!w.app.store.pending(Purpose::Pause));
    }
}

#[test]
fn reset_retains_feed_and_picker_confirmation_is_explicit() {
    let mut w = WindowTest::new("--mock");
    let mut f = Filter {
        group: Some(2),
        text: "fr".into(),
        favorites: true,
        hide_failed: true,
        ..Default::default()
    };
    f.clear_filters();
    assert_eq!(f.group, Some(2));
    assert!(f.text.is_empty() && !f.favorites && !f.hide_failed);
    w.app.quick_server(&w.ctx, 7, true);
    w.until(|a| a.store.link.phase == Phase::Online);
    w.app.quick_server(&w.ctx, 5, false);
    assert_eq!(w.app.store.link.runtime.profile_id, Some(7));
    assert_eq!(w.app.store.link.selected, Some(5));
    assert!(w.app.dialog.is_none());
    w.app.quick_server(&w.ctx, 5, true);
    assert!(
        matches!(&w.app.dialog,Some(Dialog::Confirm(Confirm::Restart(plan))) if plan.profile_id==5)
    );
    assert_eq!(w.app.store.link.runtime.profile_id, Some(7));
    assert_eq!(w.app.store.recent_profile_ids, [7]);
}

#[test]
fn narrow_catalog_and_escape_keep_search_context() {
    let mut w = WindowTest::new("--mock");
    w.app.go(Page::Profiles);
    w.app.catalog.filter = Filter {
        group: Some(2),
        ..Default::default()
    };
    w.size = vec2(1280., 800.);
    w.frame(vec![]);
    w.key(Key::F, Modifiers::COMMAND);
    w.frame(vec![Input::Text("fr".into())]);
    let focus = w.ctx.memory(|m| m.focused()).unwrap();
    w.size = vec2(710., 730.);
    w.frame(vec![]);
    w.frame(vec![]);
    assert_eq!(w.app.catalog.filter.group, Some(2));
    assert_eq!(w.app.catalog.filter.text, "fr");
    assert_eq!(w.ctx.memory(|m| m.focused()), Some(focus));
    w.key(Key::K, Modifiers::COMMAND);
    w.frame(vec![]);
    w.key(Key::Escape, Modifiers::NONE);
    w.frame(vec![]);
    assert!(w.app.dialog.is_none());
    assert_eq!(w.ctx.memory(|m| m.focused()), Some(focus));
}

#[test]
fn subscription_probe_recommends_without_starting() {
    use crate::core_client::{CoreClient, Frame, Request};

    struct ProbeClient(Client, std::cell::RefCell<Vec<dto::TestKind>>);
    impl CoreClient for ProbeClient {
        fn submit(&self, request: Request) -> Checked<()> {
            if let Op::Test { kind, url, .. } = &request.command {
                assert!(url.is_none());
                self.1.borrow_mut().push(*kind);
            }
            self.0.submit(request)
        }
        fn poll(&mut self) -> Checked<Option<Frame>> {
            self.0.poll()
        }
        async fn receive(&mut self) -> Checked<Frame> {
            self.0.receive().await
        }
    }

    for (mode, expected_kind) in [
        (crate::preferences::PingMode::Tcp, dto::TestKind::Tcp),
        (crate::preferences::PingMode::Url, dto::TestKind::Url),
    ] {
        let mut w = WindowTest::new("--mock");
        w.size = vec2(1280., 820.);
        w.app.prefs.ping_mode = mode;
        w.app.catalog.filter = Filter {
            group: Some(2),
            ..Default::default()
        };
        w.app.go(Page::Profiles);
        let selected = w.app.store.link.selected;
        let expected = w
            .app
            .store
            .profiles
            .iter()
            .filter(|p| p.group == 2 && p.protocol != "autoselector")
            .map(|p| p.id)
            .collect::<Vec<_>>();
        assert_eq!(w.app.store.best_now(2, dto::now()), None);
        let mut client = ProbeClient(
            w.app.client.take().unwrap(),
            std::cell::RefCell::new(Vec::new()),
        );
        w.click("Ping");
        w.app.store.pump(&mut client);
        assert_eq!(*client.1.borrow(), vec![expected_kind]);
        w.app.client = Some(client.0);
        assert!(w.app.dialog.is_none());
        assert!(w.app.page == Page::Profiles);
        w.until(|a| a.store.series.as_ref().is_some_and(|s| s.finished) && !a.store.loading());
        assert_eq!(w.app.store.test_results.len(), expected.len());
        let (id, ms) = w.app.store.best_now(2, dto::now()).unwrap();
        assert!(ms > 0);
        assert_eq!(w.app.store.test_results[&id].latency_ms, Some(ms));
        let p = w.app.store.profile(id).unwrap();
        assert_eq!(p.latency, Some(ms));
        assert!(p.latency_at > 0);
        let title = format!("Best now · {} · {} ms", p.label(Lang::En).short_label, ms);
        w.app.go(Page::Profiles);
        w.click("Best now");
        w.click(&title);
        assert_eq!(w.app.catalog.inspected, Some(id));
        assert_eq!(w.app.store.link.selected, selected);
        assert_eq!(w.app.store.link.phase, Phase::Idle);
    }
}

#[test]
fn startup_only_once_for_saved_active_server() {
    let mut w = WindowTest::new("--mock");
    let mut options = Options::parse([
        "--core".into(),
        std::env::current_exe().unwrap().into_os_string(),
    ])
    .unwrap();
    let mut prefs = Preferences {
        selected: Some(7),
        ..Default::default()
    };
    assert_eq!(startup_profile(&prefs, &options), None);
    prefs.auto_connect_on_start = true;
    assert_eq!(startup_profile(&prefs, &options), Some(7));
    options.no_save = true;
    assert_eq!(startup_profile(&prefs, &options), None);
    options.no_save = false;
    options.no_tray = true;
    assert_eq!(startup_profile(&prefs, &options), None);
    options.no_tray = false;
    options.preview = Some("preview".into());
    assert_eq!(startup_profile(&prefs, &options), None);
    let demo = Options::parse(["--mock".into()]).unwrap();
    assert_eq!(startup_profile(&prefs, &demo), None);
    let store = &mut w.app.store;
    store.link.selected = Some(7);
    let group = store.profile(7).unwrap().group;
    let i = store.groups.iter().position(|g| g.id == group).unwrap();
    store.groups[i].archived = true;
    assert_eq!(take_startup(&mut Some(7), store), None);
    store.groups[i].archived = false;
    store.link.runtime.recovery_pending = true;
    assert_eq!(take_startup(&mut Some(7), store), None);
    store.link.runtime.recovery_pending = false;
    store.link.runtime.profile_id = Some(7);
    assert_eq!(take_startup(&mut Some(7), store), None);
    store.link.runtime.profile_id = None;
    let mut pending = Some(7);
    store.ready_settings = false;
    assert_eq!(take_startup(&mut pending, store), None);
    store.ready_settings = true;
    assert_eq!(take_startup(&mut pending, store), Some(7));
    assert_eq!(take_startup(&mut pending, store), None);
}

#[test]
fn speed_test_compares_current_server_in_one_click() {
    let mut w = WindowTest::new("--mock");
    let id = w.app.store.link.current();
    w.click("Speed test");
    assert!(w.app.dialog.is_none());
    assert!(w.app.speed_ui.visible);
    w.until(|app| !app.store.speed.running && app.store.speed.vpn.is_some());
    assert_eq!(w.app.store.speed.profile_id, id);
    assert!(w.app.store.speed.include_direct);
    w.text("184.5 Mbps");
    w.text("141.2 Mbps");
    w.text("+36 ms");
    w.app.store.speed.vpn = None;
    w.click("Run again");
    w.until(|app| !app.store.speed.running && app.store.speed.vpn.is_some());
    w.app.prefs.lang = Lang::Ru;
    w.text("141.2 Мбит/с");
    w.text("+36 мс");
}

#[test]
fn inline_speedtest_layout_dismiss_and_cancel_behave_safely() {
    let mut w = WindowTest::new("--mock");
    w.size = vec2(1016., 1300.);
    let id = w.app.store.link.current().unwrap();
    w.app.start_speedtest(id, true);
    assert!(w.app.dialog.is_none());
    assert!(w.app.speed_ui.visible);
    let out = w.frame(vec![]);
    let top_of = |needle: &str| {
        out.shapes.iter().find_map(|item| match &item.shape {
            egui::Shape::Text(t) if t.galley.text().contains(needle) => {
                Some(item.shape.visual_bounding_rect().top())
            }
            _ => None,
        })
    };
    let exc_y = top_of("Add exception").expect("Add exception visible");
    let speed_y = top_of("Without VPN").expect("inline speedtest visible");
    let traffic_y = top_of("Quick access")
        .or_else(|| top_of("Traffic"))
        .expect("section below speedtest visible");
    assert!(exc_y < speed_y && speed_y < traffic_y);
    w.until(|app| !app.store.speed.running && app.store.speed.vpn.is_some());

    // Dismiss hides the card without cancelling an active comparison.
    w.app.store.speed.running = true;
    w.app.speed_ui.visible = false;
    assert!(w.app.store.speed.running);

    // Repeated click while running reveals the card without starting a second job.
    w.app.store.speed.running = true;
    w.app.store.speed.job = None;
    w.app.store.speed.profile_id = Some(id);
    w.app.store.link.selected = w
        .app
        .store
        .profiles
        .iter()
        .find(|p| p.id != id)
        .map(|p| p.id);
    let before = w.app.store.has_outgoing();
    w.app.start_speedtest(id, true);
    assert!(w.app.speed_ui.visible);
    assert_eq!(w.app.store.has_outgoing(), before);
    assert_eq!(w.app.store.speed.profile_id, Some(id));

    // Pending cancel survives hiding until job id arrives, then queues Cancel once.
    w.app.store.speed.running = true;
    w.app.store.speed.job = None;
    w.app.speed_ui.visible = true;
    w.click("Cancel");
    w.app.speed_ui.visible = false;
    w.app.send_speed_cancel();
    assert!(!w.app.store.has_outgoing());
    w.app.store.speed.job = Some(77);
    w.app.send_speed_cancel();
    assert!(w.app.store.has_outgoing());
    w.app.speed_ui.visible = true;

    // Compact window size & high-contrast theme render without panic or modal blocking.
    w.size = vec2(720., 520.);
    w.app.store.speed.running = false;
    w.app.prefs.theme_preset = "high-contrast-dark".into();
    w.app.apply_theme_now(&w.ctx);
    w.app.speed_ui.visible = true;
    let _ = w.frame(vec![]);
    assert!(w.app.dialog.is_none());
}

#[test]
fn mode_info_explains_tun_and_system_proxy_relationship() {
    let w = WindowTest::new("--mock");
    for lang in [Lang::Ru, Lang::En] {
        let _ = w.ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                home::mode_info(ui, Action::Tun, lang);
                home::mode_info(ui, Action::Proxy, lang);
            });
        });
    }
    let home_src = include_str!("home.rs");
    assert!(home_src.contains("Браузеры работают через VPN даже при выключенном системном прокси"));
    assert!(home_src.contains("Browsers use the VPN even when System Proxy is off"));
    assert!(home_src.contains("поэтому системный прокси обычно не нужен"));
    assert!(home_src.contains("so System Proxy is usually unnecessary"));
}

#[test]
fn hidden_root_stays_hidden_when_speedtest_runs() {
    let mut w = WindowTest::new("--mock");
    let id = w.app.store.link.current().unwrap();
    w.app.start_speedtest(id, true);
    w.app.hidden.set(true);
    w.until(|app| !app.store.speed.running && app.store.speed.vpn.is_some());
    assert!(w.app.hidden.get());
}

#[test]
fn live_ping_is_visible_before_catalog_refresh() {
    let mut w = WindowTest::new("--mock");
    w.size = vec2(1280., 820.);
    w.app.go(Page::Profiles);
    w.app.catalog.filter = Filter {
        text: "London".into(),
        ..Default::default()
    };
    w.app.store.series = Some(crate::state::Series {
        total: 2,
        job: 561,
        kind: dto::TestKind::Url,
        targets: [7, 9].into(),
        finished: false,
        cancelled: false,
        started: dto::now(),
    });
    let old = w.app.store.profile(7).unwrap().latency;
    w.app.store.test_results.insert(
        7,
        dto::TestResult {
            profile_id: 7,
            latency_ms: Some(432),
            ..Default::default()
        },
    );
    w.text("Testing… 1/2");
    w.text("432 ms");
    w.app.store.series.as_mut().unwrap().kind = dto::TestKind::Tcp;
    w.text("432 ms");
    assert_eq!(w.app.store.profile(7).unwrap().latency, old);
    w.click("Cancel");
    assert!(w.app.store.series.as_ref().unwrap().cancelled);
}

#[test]
fn notice_stays_on_one_line() {
    let mut w = WindowTest::new("--mock");
    let message = "Установлена актуальная версия Vaelis";
    for size in [vec2(1016., 704.), vec2(720., 520.)] {
        w.size = size;
        w.app.flash(message);
        w.text(message);
        let output = w.frame(vec![]);
        assert!(output.shapes.iter().any(|item| matches!(&item.shape, egui::Shape::Text(t)
            if t.galley.text() == message && t.galley.rows.len()==1 && t.galley.size().x>180. && t.galley.size().y+20.<52.)));
    }
}

#[test]
fn diagnostics_render_atlas_and_category_without_raw_emoji() {
    let mut w = WindowTest::new("--mock");
    w.size = vec2(1016., 704.);
    w.app.open_tests();
    let mut captions = Vec::new();
    for (profile, (name, code)) in std::sync::Arc::make_mut(&mut w.app.store.profiles)
        .iter_mut()
        .zip([
            ("🇪🇺 🤖 AI", "EU"),
            ("🇩🇪 ⚡️ ULTRA", "DE"),
            ("🇫🇷 ⚡️ ULTRA → [2]", "FR"),
            ("🤖 AI", ""),
        ])
    {
        profile.name = name.into();
        profile.country.clear();
        profile.host = format!("probe-{}.test", profile.id);
        captions.push(profile.endpoint());
        if !code.is_empty() {
            assert!(crate::design::flags::lookup(code).is_some());
        }
        w.app.store.test_results.insert(
            profile.id,
            dto::TestResult {
                profile_id: profile.id,
                latency_ms: Some(32),
                ..Default::default()
            },
        );
    }
    assert_eq!(captions.len(), 4);
    for density in Density::ALL {
        for scale in [85, 100, 130] {
            w.app.prefs.density = density;
            w.app.prefs.font_scale = scale;
            w.frame(vec![]);
            let output = w.frame(vec![]);
            let mut flags = 0;
            let mut ai = false;
            let mut endpoints = 0;
            for item in output.shapes {
                match item.shape {
                    egui::Shape::Mesh(mesh) if mesh.calc_bounds().size() == vec2(20., 14.) => {
                        flags += 1
                    }
                    egui::Shape::Text(ref t)
                        if t.galley.text() == egui_phosphor::regular::SPARKLE =>
                    {
                        ai = true
                    }
                    egui::Shape::Text(t) => {
                        let text = t.galley.text();
                        assert!(!text.contains(['🇪', '🇩', '🇫', '🤖', '⚡', '️']), "{text}");
                        if captions.iter().any(|s| s == text) {
                            endpoints += 1;
                            assert!(t.pos.y + t.galley.size().y <= item.clip_rect.bottom() + 1.);
                        }
                    }
                    _ => {}
                }
            }
            assert_eq!(endpoints, 4);
            assert_eq!(flags, 3);
            assert!(
                ai && crate::design::category_icons::icon_for_category(
                    crate::server_label::CategoryIcon::Ai
                ) == crate::design::icons::Icon::CategoryAi
            );
        }
    }
}

#[test]
fn application_menu_restarts_mock_core_without_exiting_or_spawning() {
    let mut w = WindowTest::new("--mock");
    assert!(!w.app.can_relaunch);
    w.click("Vaelis");
    w.click("Restart core");
    w.until(|app| app.store.link.ready() && app.restart.is_none() && app.store.ready_settings);
    assert!(!w.app.exiting);
}

#[test]
fn home_modes_and_dns_settings_have_separate_help() {
    let mut w = WindowTest::new("--mock");
    w.size = vec2(1016., 704.);
    for l in [Lang::En, Lang::Ru] {
        w.app.prefs.lang = l;
        w.app.go(Page::Home);
        w.text(l.proxy());
        w.text(l.t("Прокси", "Proxy"));
        let output = w.frame(vec![]);
        assert!(
            !output
                .shapes
                .iter()
                .any(|item| matches!(&item.shape,egui::Shape::Text(t)
            if t.galley.text()==l.system_dns() || t.galley.text().contains("127.0.0.1:")))
        );
        w.click_id(egui::Id::new("mode_info_proxy"));
        assert!(
            w.frame(vec![])
                .shapes
                .iter()
                .any(|item| matches!(&item.shape, egui::Shape::Text(t)
            if t.galley.text().contains(l.t("системный прокси", "Windows system proxy"))))
        );
        egui::Popup::close_all(&w.ctx);
        w.click_id(egui::Id::new("mode_info_tun"));
        assert!(
            w.frame(vec![])
                .shapes
                .iter()
                .any(|item| matches!(&item.shape,egui::Shape::Text(t)
            if t.galley.text().contains("Discord")))
        );
        egui::Popup::close_all(&w.ctx);
        w.app.go(Page::Settings);
        w.app.settings.tab = settings::Section::Dns;
        w.text(l.system_dns());
        w.click_id(egui::Id::new("mode_info_dns"));
        w.text(settings::dns_hint(l));
        egui::Popup::close_all(&w.ctx);
    }
}

#[test]
fn cancelling_restart_keeps_the_session_and_clears_the_request() {
    let mut w = WindowTest::new("--mock");
    w.app.restart = Some(Restart::Core);
    w.app.quit_requested = true;
    w.text("Restart core?");
    w.click("Cancel");
    assert!(w.app.restart.is_none() && !w.app.quit_requested && w.app.store.link.ready());
}

#[test]
fn advanced_test_dialog_stays_on_profiles() {
    let mut w = WindowTest::new("--mock");
    w.size = vec2(1280., 820.);
    w.app.catalog.filter = Filter {
        group: Some(2),
        ..Default::default()
    };
    w.app.go(Page::Profiles);
    let selected = w.app.store.link.selected;
    w.click_id(egui::Id::new("more_tests"));
    assert!(matches!(
        w.app.dialog,
        Some(Dialog::Test(_, dto::TestKind::Url, ..))
    ));
    w.click("Run test");
    assert!(w.app.dialog.is_none());
    assert!(w.app.page == Page::Profiles);
    assert_eq!(w.app.catalog.filter.group, Some(2));
    assert_eq!(w.app.store.link.selected, selected);
    w.until(|a| a.store.series.as_ref().is_some_and(|s| s.finished) && !a.store.loading());
    assert!(w.app.page == Page::Profiles);
    assert_eq!(w.app.store.link.phase, Phase::Idle);
}

#[test]
fn saved_modes_restore_respect_capabilities_and_keep_intent() {
    let mut w = WindowTest::new("--mock");
    w.app.prefs.remember_selection = true;
    w.app.prefs.tun = true;
    w.app.prefs.system_proxy = true;
    w.app.prefs.system_dns = false;
    w.app.modes_applied = false;
    w.app.store.capabilities.privileged = false;
    w.app.store.capabilities.system_proxy = true;
    w.app.store.settings.mixed_enabled = true;
    w.app.store.settings.mixed_auth = None;
    w.app.apply_saved_modes();
    assert!(!w.app.store.link.desired.tun);
    assert!(w.app.store.link.desired.system_proxy);
    // Saved intent remains intact so an elevated restart restores TUN.
    assert!(w.app.prefs.tun);
}

#[test]
fn tray_popup_does_not_reveal_hidden_root_with_pending_dialog() {
    let mut w = WindowTest::new("--mock");
    w.app.hidden.set(true);
    w.app.show(Dialog::Server(Box::default()));
    w.app.tray_popup.toggle(platform::TrayAnchor {
        x: 1600.0,
        y: 1040.0,
        width: 24.0,
        height: 40.0,
        click_x: 1612.0,
        click_y: 1060.0,
    });
    w.frame(vec![]);
    assert!(w.app.hidden.get());
    assert!(w.app.tray_popup.is_open());
}

#[test]
fn inline_speedtest_archived_profile_disables_rerun_and_keeps_results() {
    let mut w = WindowTest::new("--mock");
    w.size = vec2(1016., 1100.);
    let id = w.app.store.link.current().unwrap();
    w.app.start_speedtest(id, true);
    w.until(|app| {
        !app.store.speed.running && app.store.speed.vpn.is_some() && !app.store.loading()
    });
    w.frame(vec![]);
    let group_id = w.app.store.profile(id).unwrap().group;
    let idx = w
        .app
        .store
        .groups
        .iter()
        .position(|g| g.id == group_id)
        .unwrap();
    w.app.store.groups[idx].archived = true;
    let out = w.frame(vec![]);
    let rendered = out
        .shapes
        .iter()
        .filter_map(|item| match &item.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(rendered.contains("141.2 Mbps"));
    assert!(rendered.contains("Group is archived"));
    w.app.start_speedtest(id, true);
    assert!(!w.app.store.speed.running);
}

#[test]
fn close_to_tray_resets_popup_and_popup_reveal_uses_root_wake() {
    let mut w = WindowTest::new("--mock");
    let anchor = platform::TrayAnchor {
        x: 1600.0,
        y: 1040.0,
        width: 24.0,
        height: 40.0,
        click_x: 1612.0,
        click_y: 1060.0,
    };
    w.app.tray_popup.toggle(anchor);
    assert!(w.app.tray_popup.is_open());
    // Exercise the real hide_to_tray transition invoked by App::frame().
    w.app.hide_to_tray(&w.ctx);
    assert!(!w.app.tray_popup.is_open());
    assert!(w.app.hidden.get());
    // Hidden root popup passes through MeasuringHidden -> Visible cleanly.
    w.app.tray_popup.toggle(anchor);
    w.frame(vec![]);
    assert!(w.app.hidden.get());
    assert!(w.app.tray_popup.is_open());
    w.frame(vec![]);
    assert!(w.app.hidden.get());
}

#[test]
fn speedtest_timeout_short_sample_and_completion_toast_rules() {
    let mut w = WindowTest::new("--mock");
    w.size = vec2(1016., 1100.);
    let id = w.app.store.link.current().unwrap();
    w.app.start_speedtest(id, true);
    w.until(|app| {
        !app.store.speed.running && app.store.speed.vpn.is_some() && !app.store.loading()
    });
    // Generic "Done" toast is suppressed on speed comparison finish.
    assert!(w.app.notice.is_none());

    // Simulate screenshot-equivalent partial timeout (download failed, upload + ping succeeded).
    w.app.store.speed.direct = Some(dto::SpeedSample {
        phase: dto::SpeedPhase::Direct,
        download_bps: None,
        upload_bps: Some(49_600_000),
        latency_ms: Some(26),
        download_bytes: 0,
        upload_bytes: 1_048_576,
        elapsed_ms: 9_000,
        error: Some(dto::Error::Timeout),
    });
    w.app.store.speed.vpn = Some(dto::SpeedSample {
        phase: dto::SpeedPhase::Vpn,
        download_bps: Some(69_700_000),
        upload_bps: Some(6_100_000),
        latency_ms: Some(64),
        download_bytes: 10_485_760,
        upload_bytes: 1_048_576,
        elapsed_ms: 1_200,
        error: None,
    });
    for (lang, expected_err, forbidden) in [
        (
            Lang::Ru,
            "Скачивание · Сервер измерения не ответил вовремя.",
            "ядра",
        ),
        (
            Lang::En,
            "Download · The test server did not respond in time.",
            "core",
        ),
    ] {
        w.app.prefs.lang = lang;
        let out = w.frame(vec![]);
        let rendered = out
            .shapes
            .iter()
            .filter_map(|item| match &item.shape {
                egui::Shape::Text(t) => Some(t.galley.text()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(rendered.contains(expected_err), "missing {expected_err}");
        assert!(!rendered.contains(forbidden), "unexpected core copy");
    }

    // Short-sample fallback (<= 1 MiB) shows badge and omits mismatched % ratio.
    w.app.store.speed.direct = Some(dto::SpeedSample {
        phase: dto::SpeedPhase::Direct,
        download_bps: Some(22_400_000),
        upload_bps: Some(49_000_000),
        latency_ms: Some(25),
        download_bytes: 1_048_576,
        upload_bytes: 1_048_576,
        elapsed_ms: 400,
        error: None,
    });
    w.app.prefs.lang = Lang::En;
    let out = w.frame(vec![]);
    let rendered = out
        .shapes
        .iter()
        .filter_map(|item| match &item.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(rendered.contains("Short sample"));
    assert!(!rendered.contains("of direct speed"));
    assert!(rendered.contains("+39 ms"));

    // Unrelated successful operation retains normal toast reporting.
    w.app.event(Event::Finished {
        job_id: 999_999,
        changes: None,
        error: None,
    });
    assert!(w.app.notice.is_some());
}

#[test]
fn home_hero_optical_alignment_and_spacing_across_states() {
    for (viewport, lang, connect_first) in [
        (vec2(1016., 704.), Lang::Ru, false),
        (vec2(1016., 704.), Lang::Ru, true),
        (vec2(1016., 704.), Lang::En, false),
        (vec2(720., 520.), Lang::En, true),
    ] {
        let mut w = WindowTest::new("--mock");
        w.size = viewport;
        w.app.prefs.lang = lang;
        if connect_first {
            w.click(lang.t("Подключиться", "Connect"));
            w.until(|a| a.store.link.phase == Phase::Online);
        }
        w.frame(vec![]);
        let out = w.frame(vec![]);
        let orb_cy = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Circle(c) if (c.radius - 23.).abs() < 0.5 => Some(c.center.y),
                _ => None,
            })
            .expect("hero orb circle");
        let expected_title = w.app.prefs.lang.phase(w.app.store.link.phase);
        let title_cy = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == expected_title => {
                    let ink = t.galley.mesh_bounds;
                    Some(
                        t.pos.y
                            + if ink.is_finite() && ink.height() > 0. {
                                ink.center().y
                            } else {
                                t.galley.size().y * 0.5
                            },
                    )
                }
                _ => None,
            })
            .expect("hero title galley");
        assert!(
            (title_cy - orb_cy).abs() <= 1.5,
            "optical offset {} too large at {:?} ({expected_title})",
            (title_cy - orb_cy).abs(),
            viewport
        );
    }
}

#[test]
fn ping_mode_setting_persists_and_initializes_test_dialog() {
    let dir = tempfile::tempdir().unwrap();
    let prefs_path = dir.path().join("ui.json");
    let mut w = WindowTest::new("--mock");
    w.size = vec2(1016., 1280.);
    w.app.prefs_path = Some(prefs_path.clone());
    assert_eq!(w.app.prefs.ping_mode, crate::preferences::PingMode::Url);

    w.app.go(Page::Settings);
    w.app.settings.tab = settings::Section::General;
    w.click("TCP");
    assert_eq!(w.app.prefs.ping_mode, crate::preferences::PingMode::Tcp);
    let saved = Preferences::load(Some(&prefs_path)).unwrap();
    assert_eq!(saved.ping_mode, crate::preferences::PingMode::Tcp);

    w.app.go(Page::Profiles);
    w.app.catalog.filter.group = Some(2);
    w.click_id(egui::Id::new("more_tests"));
    assert!(matches!(
        w.app.dialog,
        Some(Dialog::Test(_, dto::TestKind::Tcp, ..))
    ));
    w.key(Key::Escape, Modifiers::NONE);

    w.app.go(Page::Settings);
    w.app.settings.tab = settings::Section::General;
    w.click("URL");
    assert_eq!(w.app.prefs.ping_mode, crate::preferences::PingMode::Url);
    let saved = Preferences::load(Some(&prefs_path)).unwrap();
    assert_eq!(saved.ping_mode, crate::preferences::PingMode::Url);

    w.app.go(Page::Profiles);
    w.app.catalog.filter.group = Some(2);
    w.click_id(egui::Id::new("more_tests"));
    assert!(matches!(
        w.app.dialog,
        Some(Dialog::Test(_, dto::TestKind::Url, ..))
    ));
}

#[test]
fn extension_onboarding_is_version_aware_collapsible_and_completes_on_capture() {
    let dir = tempfile::tempdir().unwrap();
    let prefs_path = dir.path().join("ui.json");
    let ext_dir = dir.path().join("chrome-route-capture");
    std::fs::create_dir_all(&ext_dir).unwrap();
    std::fs::write(ext_dir.join("popup.html"), "<html></html>").unwrap();
    std::fs::write(ext_dir.join("background.js"), "// worker").unwrap();
    std::fs::write(ext_dir.join("manifest.json"), r#"{"version":"0.3.6"}"#).unwrap();

    let mut w = WindowTest::new("--mock");
    w.size = vec2(1016., 960.);
    w.app.prefs_path = Some(prefs_path.clone());
    w.app.prefs.lang = Lang::En;
    w.app.routing.extension.candidates_override = Some(vec![ext_dir.clone()]);
    w.app.routing.extension.refresh();
    w.app.go(Page::Routes);

    // Unseen version auto-expands setup guide.
    w.text("Done, installed");

    // Manual collapse is session-local and does not persist acknowledgement.
    w.click_id(egui::Id::new("extension_guide_toggle"));
    w.frame(vec![]);
    assert_eq!(w.app.prefs.extension_setup_version, None);

    // Reopen and confirm installation -> persists version and collapses guide.
    w.click_id(egui::Id::new("extension_guide_toggle"));
    w.text("Done, installed");
    w.click_id(egui::Id::new("extension_guide_done"));
    w.frame(vec![]);
    assert_eq!(
        w.app.prefs.extension_setup_version.as_deref(),
        Some("0.3.6")
    );

    // Guide remains reopenable indefinitely after acknowledgement.
    w.click_id(egui::Id::new("extension_guide_toggle"));
    w.text("Done, installed");
    w.click_id(egui::Id::new("extension_guide_toggle"));

    // Bumping bundled extension version auto-expands the update flow.
    std::fs::write(ext_dir.join("manifest.json"), r#"{"version":"0.3.7"}"#).unwrap();
    w.app.routing.extension.refresh();
    w.text("Reloaded extension");

    // Receiving live browser capture acknowledges bundled version and clears capture state.
    w.app.capturing = Some("example.org".into());
    w.app.accept_capture(dto::Capture {
        site: "example.org".into(),
        events: vec![],
        observed: vec!["cdn.example.org".into()],
        blocked: 1,
    });
    assert!(w.app.capturing.is_none());
    assert_eq!(
        w.app.prefs.extension_setup_version.as_deref(),
        Some("0.3.7")
    );
}

#[test]
fn duplicate_is_read_only_until_retry() {
    let mut w = WindowTest::new("--mock");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ui.json");
    w.app.prefs_path = Some(path.clone());
    w.app.prefs.lang = Lang::Ru;
    w.app.store.offline(Issue::AlreadyRunning);
    w.text("Vaelis уже запущен");
    w.text("Закрыть это окно");
    assert!(!w.app.store.has_outgoing());
    w.app.persist();
    assert!(!path.exists());
    w.click("Повторить");
    w.until(|a| a.store.handshake_complete && a.store.ready_settings);
    assert!(!w.app.store.already_running);
}

#[test]
fn vpn_only_rerun_keeps_mode_and_upload_sample_indicator() {
    let mut w = WindowTest::new("--mock");
    w.size = vec2(1016., 1200.);
    let id = w.app.store.link.current().unwrap();
    w.app.start_speedtest(id, false);
    w.until(|a| !a.store.speed.running && a.store.speed.vpn.is_some());
    w.app.store.speed.vpn.as_mut().unwrap().upload_bytes = 256 * 1024;
    let out = w.frame(vec![]);
    let texts = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.text()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(!texts.contains(&"Without VPN"));
    assert_eq!(
        texts.iter().filter(|s| s.contains("Short sample")).count(),
        1
    );
    w.click("Run again");
    w.until(|a| !a.store.speed.running && a.store.speed.vpn.is_some());
    assert!(!w.app.store.speed.include_direct);
    assert!(w.app.store.speed.direct.is_none());
}

#[test]
fn composite_profile_switches_effective_ping_and_preserves_previous_measurement() {
    let mut w = WindowTest::new("--mock");
    w.size = vec2(1280., 850.);
    w.app.prefs.ping_mode = crate::preferences::PingMode::Tcp;
    let profiles = std::sync::Arc::make_mut(&mut w.app.store.profiles);
    let p = profiles.iter_mut().find(|p| p.id == 2).unwrap();
    p.name = "🇪🇺 Wi-Fi | Зарубежный | Авто".to_owned();
    p.protocol = "xrayconfig".into();
    p.latency = Some(179);
    w.app.go(Page::Profiles);
    w.app.catalog.filter.group = Some(2);
    w.text("URL");
    w.click_id(egui::Id::new("more_tests"));
    assert!(
        matches!(&w.app.dialog,Some(Dialog::Test(ids,dto::TestKind::Url,..)) if ids.contains(&2))
    );
    w.app.dismiss();
    w.click("Ping");
    w.until(|a| a.store.series.as_ref().is_some_and(|s| s.finished) && !a.store.loading());
    assert_eq!(
        w.app.store.series.as_ref().unwrap().kind,
        dto::TestKind::Url
    );
    assert_eq!(w.app.prefs.ping_mode, crate::preferences::PingMode::Tcp);
    // The mock catalog reload restored the ordinary profile and invalidated the previous series.
    w.app.store.series.as_mut().unwrap().targets.insert(2);
    let profiles = std::sync::Arc::make_mut(&mut w.app.store.profiles);
    let p = profiles.iter_mut().find(|p| p.id == 2).unwrap();
    p.latency = Some(179);
    for error in [
        dto::Error::Unsupported,
        dto::Error::EngineMissing,
        dto::Error::PermissionDenied,
    ] {
        w.app.store.test_results.insert(
            2,
            dto::TestResult {
                profile_id: 2,
                error: Some(error),
                ..Default::default()
            },
        );
        w.text("179 ms");
    }
}

#[test]
fn profile_actions_fit_navigation_and_subscription_sidebar() {
    let build_window = || {
        let mut w = WindowTest::new("--mock");
        w.app.go(Page::Profiles);
        let profiles = std::sync::Arc::make_mut(&mut w.app.store.profiles);
        let first = profiles.iter().find(|p| p.id == 2).unwrap().clone();
        for id in 1000..1080 {
            profiles.push(crate::model::Profile {
                id,
                name: "🇪🇺 Wi-Fi | Зарубежный | Самый быстрый".repeat(4),
                protocol: "xrayconfig".into(),
                ..first.clone()
            });
        }
        w.app.store.link.runtime.profile_id = Some(2);
        w.app.store.link.phase = Phase::Online;
        w.app.catalog.filter.group = Some(2);
        w
    };
    let mut w = build_window();
    for (width, height) in [
        (720., 520.),
        (880., 600.),
        (1016., 704.),
        (1280., 720.),
        (1440., 900.),
        (1920., 1080.),
    ] {
        w.size = vec2(width, height);
        for (lang, scale, density) in [
            (Lang::Ru, 130, Density::Comfortable),
            (Lang::Ru, 100, Density::Standard),
            (Lang::En, 85, Density::Compact),
        ] {
            for compact in [true, false] {
                for sources_w in [168, 380] {
                    w.app.prefs.lang = lang;
                    w.app.prefs.font_scale = scale;
                    w.app.prefs.density = density;
                    w.app.prefs.sources_width = sources_w;
                    w.app.prefs.compact_sidebar = compact;
                    w.frame(vec![]);
                    let out = w.frame(vec![]);
                    let rows = &w.app.catalog.visible_rows;
                    assert!(
                        !rows.is_empty() && rows.len() < 80,
                        "{width}, {scale}, {compact}, {sources_w}"
                    );
                    for [identity, latency, favorite, connect, more] in rows {
                        assert!(identity.left() >= 0. && identity.right() < latency.left());
                        assert!(
                            latency.right() < favorite.left() || latency.bottom() < favorite.top()
                        );
                        assert!(favorite.right() < connect.left() && connect.right() < more.left());
                        assert!(
                            more.right() <= width,
                            "{width} {scale} {compact} {sources_w} {more:?}"
                        );
                    }
                    let mut labels = 0;
                    for s in &out.shapes {
                        if let egui::Shape::Text(t) = &s.shape
                            && [lang.connect(), lang.disconnect()].contains(&t.galley.text())
                        {
                            let ink = t.galley.mesh_bounds.translate(t.pos.to_vec2());
                            if s.clip_rect.contains(ink.center()) {
                                assert!(!t.galley.elided);
                                assert!(
                                    ink.left() >= s.clip_rect.left() - 1.
                                        && ink.right() <= s.clip_rect.right() + 1.
                                );
                                assert!(
                                    rows.iter().any(|r| r[3].expand(1.).contains_rect(ink)),
                                    "{width}, {scale}, {compact}, {sources_w}, {ink:?}"
                                );
                                labels += 1;
                            }
                        }
                    }
                    assert!(
                        labels > 0,
                        "{width}, {scale}, {compact}, {sources_w}, {rows:?}"
                    );
                }
            }
        }
    }
    w.app.catalog.reveal = Some(1070);
    w.frame(vec![]);
    assert!(w.app.catalog.reveal.is_none());

    // Simulate environments without Windows Segoe UI (fallback proportional font + narrow width).
    let mut fallback_w = build_window();
    let existing = fallback_w.ctx.fonts(|f| f.definitions().clone());
    let mut fallback = egui::FontDefinitions::default();
    for (name, data) in existing.font_data {
        fallback.font_data.entry(name).or_insert(data);
    }
    let prop = fallback.families[&egui::FontFamily::Proportional].clone();
    fallback
        .families
        .insert(egui::FontFamily::Name("medium".into()), prop);
    for icon_family in [
        "vaelis-icons-regular",
        "vaelis-icons-bold",
        "vaelis-icons-fill",
    ] {
        if let Some(keys) = existing
            .families
            .get(&egui::FontFamily::Name(icon_family.into()))
        {
            fallback
                .families
                .insert(egui::FontFamily::Name(icon_family.into()), keys.clone());
        }
    }
    fallback_w.ctx.set_fonts(fallback);
    fallback_w.app.prefs.lang = Lang::Ru;
    fallback_w.app.prefs.font_scale = 130;
    fallback_w.app.prefs.density = Density::Comfortable;
    fallback_w.app.prefs.sources_width = 168;
    fallback_w.app.prefs.compact_sidebar = true;
    for (width, height) in [(720., 520.), (610., 520.)] {
        fallback_w.size = vec2(width, height);
        fallback_w.frame(vec![]);
        let out = fallback_w.frame(vec![]);
        let rows = &fallback_w.app.catalog.visible_rows;
        assert!(
            rows.first()
                .is_some_and(|r| r[3].bottom() <= height && r[4].right() <= width),
            "fallback layout clipped at {width}x{height}: {rows:?}"
        );
        let connect_visible = out.shapes.iter().any(|s| {
            if let egui::Shape::Text(t) = &s.shape
                && [Lang::Ru.connect(), Lang::Ru.disconnect()].contains(&t.galley.text())
            {
                let ink = t.galley.mesh_bounds.translate(t.pos.to_vec2());
                !t.galley.elided && s.clip_rect.contains(ink.center())
            } else {
                false
            }
        });
        assert!(
            connect_visible,
            "missing visible connect label at {width}x{height}: {rows:?}"
        );
    }
}

#[test]
fn accent_popup_accepts_pointer_apply_and_cancel() {
    let mut w = WindowTest::new("--mock");
    w.size = vec2(1280., 1800.);
    w.app.go(Page::Settings);
    w.app.settings.tab = settings::Section::Appearance;
    w.click("Choose color");
    w.text("Current");
    w.text("New");
    w.click("Cancel");
    assert!(w.app.settings.theme_editor.accent.is_none());
    assert!(w.app.prefs.accent_override.is_none());
    w.click("Choose color");
    w.click("Apply");
    assert!(w.app.settings.theme_editor.accent.is_none());
    assert!(w.app.prefs.accent_override.is_some());
    w.click("Reset");
    assert!(w.app.prefs.accent_override.is_none());
}

#[test]
fn subscription_refresh_keeps_count_and_selection() {
    let mut w = WindowTest::new("--mock");
    w.size = vec2(1440., 900.);
    w.app.prefs.sources_width = 270;
    w.app.go(Page::Profiles);
    w.app.catalog.filter.group = Some(2);
    let name = w.text("monkvpn");
    let count = w.app.store.group(3).unwrap().count.to_string();
    let locate = |out: &egui::FullOutput, needle: &str| {
        out.shapes
            .iter()
            .find_map(|s| {
                if let egui::Shape::Text(t) = &s.shape
                    && t.galley.text() == needle
                {
                    let ink = t.galley.mesh_bounds.translate(t.pos.to_vec2());
                    if (ink.center().y - name.y).abs() <= 18.
                        && ink.left() > name.x
                        && ink.right() < name.x + 235.
                    {
                        return Some(ink);
                    }
                }
                None
            })
            .unwrap_or_else(|| panic!("Missing {needle} near {name:?}"))
    };
    let out = w.frame(vec![]);
    let count_ink = locate(&out, &count);
    let refresh = locate(&out, egui_phosphor::regular::ARROWS_CLOCKWISE);
    assert!(count_ink.right() < refresh.left());
    let hover = w.frame(vec![Input::PointerMoved(refresh.center())]);
    assert_eq!(locate(&hover, &count), count_ink);
    w.click_at(refresh.center());
    assert_eq!(w.app.catalog.filter.group, Some(2));
}

#[test]
fn hidden_scrollbar_keeps_mouse_wheel_scrolling_working() {
    for size in [vec2(880., 600.), vec2(1440., 900.)] {
        let mut w = WindowTest::new("--mock");
        w.size = size;
        w.app.go(Page::Profiles);
        let profiles = std::sync::Arc::make_mut(&mut w.app.store.profiles);
        let base = profiles.iter().find(|p| p.id == 2).unwrap().clone();
        for id in 1000..1080 {
            profiles.push(crate::model::Profile {
                id,
                name: format!("Node {id}"),
                ..base.clone()
            });
        }
        w.app.store.link.runtime.profile_id = Some(2);
        w.app.store.link.phase = Phase::Online;
        w.app.catalog.filter.group = Some(2);
        w.app.prefs.lang = Lang::Ru;
        w.app.prefs.compact_sidebar = true;
        w.app.prefs.sources_width = 380;
        w.app.prefs.density = Density::Comfortable;
        w.app.prefs.font_scale = 130;
        for _ in 0..3 {
            w.frame(vec![]);
        }
        let first_top = w.app.catalog.visible_rows.first().expect("initial rows")[0].top();
        let hover = pos2(size.x - 120., size.y - 120.);
        for _ in 0..6 {
            w.frame(vec![
                Input::PointerMoved(hover),
                Input::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0., -180.),
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        let scrolled_top = w.app.catalog.visible_rows.first().expect("scrolled rows")[0].top();
        assert!(
            scrolled_top != first_top || w.app.catalog.visible_rows.len() > 2,
            "expected scroll offset change at {size:?}: before={first_top}, after={scrolled_top}"
        );
    }
}

#[test]
fn parse_server_label_recognizes_expanded_countries_and_guards_ambiguous_words() {
    use crate::design::flags::lookup_flag;
    use crate::server_label::parse_server_label;

    for (raw, expected) in [
        ("Hong Kong", "HK"),
        ("UAE", "AE"),
        ("Moldova", "MD"),
        ("Brazil", "BR"),
        ("Kazakhstan", "KZ"),
        ("Lithuania", "LT"),
        ("Egypt", "EG"),
        ("South Korea", "KR"),
        ("🇭🇰 Hong Kong", "HK"),
        ("🇦🇪 Dubai", "AE"),
        ("🇲🇩 Chisinau", "MD"),
        ("🇧🇷 Sao Paulo", "BR"),
        ("Гонконг", "HK"),
        ("ОАЭ", "AE"),
        ("Молдова", "MD"),
        ("Бразилия", "BR"),
        ("LT-01", "LT"),
        ("KZ-01", "KZ"),
        ("EG-01", "EG"),
        ("🇱🇹 Vilnius", "LT"),
        ("🇰🇿 Almaty", "KZ"),
        ("🇪🇬 Cairo", "EG"),
    ] {
        let label = parse_server_label(raw, Lang::En);
        let code = label
            .declared_country
            .and_then(lookup_flag)
            .and_then(|t| t.code);
        assert_eq!(
            code,
            Some(expected),
            "expected {expected} for {raw:?}, got {label:?}"
        );
    }

    for (raw, rejected) in [("Node AT Night", "AT"), ("Relay BY Fast", "BY")] {
        let label = parse_server_label(raw, Lang::En);
        let code = label
            .declared_country
            .and_then(lookup_flag)
            .and_then(|t| t.code);
        assert_ne!(code, Some(rejected), "false positive {rejected} on {raw:?}");
    }
}

#[test]
fn source_header_controls_wrap_inside_viewport_across_scales_and_sizes() {
    use crate::preferences::PingMode;

    let mut w = WindowTest::new("--mock");
    w.app.go(Page::Profiles);
    w.app.catalog.filter.group = Some(2);
    for (mode, expected) in [
        (PingMode::Url, dto::TestKind::Url),
        (PingMode::Tcp, dto::TestKind::Tcp),
    ] {
        w.app.prefs.ping_mode = mode;
        for lang in [Lang::En, Lang::Ru] {
            w.app.prefs.lang = lang;
            for scale in [100, 120, 130] {
                w.app.prefs.font_scale = scale;
                w.app.apply_theme_now(&w.ctx);
                for size in [
                    vec2(1016., 1280.),
                    layout::INITIAL.into(),
                    layout::MIN.into(),
                    vec2(610., 520.),
                ] {
                    w.size = size;
                    w.frame(vec![]);
                    let _ = w.frame(vec![]);
                    let visible = Rect::from_min_size(Pos2::ZERO, w.size);
                    let rect = w
                        .ctx
                        .read_response(egui::Id::new("more_tests"))
                        .expect("more_tests widget response")
                        .rect;
                    assert!(
                        visible.contains_rect(rect),
                        "more_tests rect {rect:?} clipped outside {visible:?} for {mode:?} {lang:?} scale={scale}"
                    );
                    w.click_id(egui::Id::new("more_tests"));
                    assert!(
                        matches!(w.app.dialog, Some(Dialog::Test(_, kind, ..)) if kind == expected),
                        "failed to open {expected:?} Test dialog for {lang:?} scale={scale} at {size:?}"
                    );
                    w.app.dismiss();
                }
            }
        }
    }
}

#[test]
fn group_allows_auto_hwid_with_empty_device_id_and_routes_expose_file_import() {
    let mut w = WindowTest::new("--mock");
    w.size = vec2(1280., 860.);
    w.app.go(Page::Groups);
    w.click("New group");
    let Some(Dialog::Group(form)) = &mut w.app.dialog else {
        panic!("expected group dialog");
    };
    form.group.name = "AutoHWID".into();
    form.group.subscription = Some(dto::Secret("https://sub.example.test/list".into()));
    form.refresh_after_save = false;
    form.advanced = true;
    w.text("Send HWID");
    w.click_switch("Send HWID");
    w.text("Auto (this device's HWID)");
    w.click("Save");
    w.until(|a| a.dialog.is_none() && !a.store.loading());
    assert!(w.app.dialog_issue.is_none());

    w.app.go(Page::Routes);
    w.text("From file…");
    w.click("New route");
    w.text("Import from file…");
    let Some(Dialog::RouteForm(form)) = &mut w.app.dialog else {
        panic!("expected route form");
    };
    form.route.name = "Unsaved Draft".into();
    w.app.file_origin = w.app.dialog_id;
    w.app.report(Issue::Cancelled);
    w.app
        .accept_input(dto::Secret(String::new()), files::Destination::Route);
    assert!(matches!(
        &w.app.dialog,
        Some(Dialog::RouteForm(form)) if form.route.name == "Unsaved Draft"
    ));
    w.app.accept_input(
        dto::Secret(r#"{"name":"Imported Route","rules":[]}"#.into()),
        files::Destination::Route,
    );
    assert!(matches!(&w.app.dialog, Some(Dialog::RouteImport(_))));
}
