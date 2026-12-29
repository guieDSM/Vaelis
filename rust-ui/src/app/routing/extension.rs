//! Native Chrome extension bundle discovery, version-aware onboarding, and
//! browser instruction controls shared between Routing and Add Exception.
use super::*;
use crate::{
    design::{icons::Icon, themes::ThemeRuntime},
    files::{is_reparse, open_regular_nofollow},
    platform,
};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
const FALLBACK_VERSION_TEXT: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ExtensionVersion(pub(crate) [u16; 4]);

impl ExtensionVersion {
    pub(crate) fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        let mut parts = [0_u16; 4];
        let mut count = 0usize;
        for segment in trimmed.split('.') {
            if count >= 4 || segment.is_empty() || !segment.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            parts[count] = segment.parse::<u16>().ok()?;
            count += 1;
        }
        (count > 0).then_some(Self(parts))
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) enum Browser {
    #[default]
    Chrome,
    Edge,
    Brave,
    Yandex,
}

impl Browser {
    const ALL: [Self; 4] = [Self::Chrome, Self::Edge, Self::Brave, Self::Yandex];

    fn label(self, l: Lang) -> &'static str {
        match self {
            Self::Chrome => "Chrome",
            Self::Edge => "Edge",
            Self::Brave => "Brave",
            Self::Yandex => l.t("Яндекс", "Yandex"),
        }
    }

    pub(super) const fn url(self) -> &'static str {
        match self {
            Self::Chrome => "chrome://extensions",
            Self::Edge => "edge://extensions",
            Self::Brave => "brave://extensions",
            Self::Yandex => "browser://extensions",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ExtensionBundle {
    pub directory: PathBuf,
    pub version: ExtensionVersion,
    pub version_text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OnboardingMode {
    InstallExpanded,
    UpdateExpanded,
    Collapsed,
}

pub(crate) fn onboarding_mode(
    saved: Option<&str>,
    bundled: Option<ExtensionVersion>,
) -> OnboardingMode {
    let parsed_saved = saved.and_then(ExtensionVersion::parse);
    match (parsed_saved, bundled) {
        (None, _) => OnboardingMode::InstallExpanded,
        (Some(s), Some(b)) if b > s => OnboardingMode::UpdateExpanded,
        (Some(_), _) => OnboardingMode::Collapsed,
    }
}

pub(crate) fn inspect_extension_dir(dir: &Path) -> Result<ExtensionBundle, Issue> {
    if !dir.is_absolute() {
        return Err(Issue::File);
    }
    let dir_meta = fs::symlink_metadata(dir).map_err(|_| Issue::File)?;
    if !dir_meta.is_dir() || is_reparse(&dir_meta) {
        return Err(Issue::File);
    }
    for required in ["manifest.json", "popup.html", "background.js"] {
        let path = dir.join(required);
        let meta = fs::symlink_metadata(&path).map_err(|_| Issue::File)?;
        if !meta.is_file() || is_reparse(&meta) {
            return Err(Issue::File);
        }
    }
    let manifest_path = dir.join("manifest.json");
    let file = open_regular_nofollow(&manifest_path).map_err(|_| Issue::File)?;
    let meta = file.metadata().map_err(|_| Issue::File)?;
    if !meta.is_file() || is_reparse(&meta) || meta.len() > MAX_MANIFEST_BYTES {
        return Err(Issue::File);
    }
    let mut bytes = Vec::new();
    file.take(MAX_MANIFEST_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Issue::File)?;
    if bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(Issue::File);
    }
    let parsed: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| Issue::File)?;
    let version_text = parsed["version"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or(Issue::File)?
        .to_owned();
    let version = ExtensionVersion::parse(&version_text).ok_or(Issue::File)?;
    Ok(ExtensionBundle {
        directory: dir.to_path_buf(),
        version,
        version_text,
    })
}

pub(crate) fn discover_extension_in(candidates: &[PathBuf]) -> Result<ExtensionBundle, Issue> {
    for dir in candidates {
        if let Ok(bundle) = inspect_extension_dir(dir) {
            return Ok(bundle);
        }
    }
    Err(Issue::File)
}

pub(crate) fn default_candidates() -> Vec<PathBuf> {
    let mut list = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        list.push(dir.join("tools").join("chrome-route-capture"));
    }
    #[cfg(debug_assertions)]
    if let Some(root) = Path::new(env!("CARGO_MANIFEST_DIR")).parent() {
        let dev = root.join("tools").join("chrome-route-capture");
        if !list.contains(&dev) {
            list.push(dev);
        }
    }
    list
}

#[derive(Default)]
pub(in crate::app) struct ExtensionState {
    pub(super) browser: Browser,
    pub(super) manual_expanded: Option<bool>,
    pub(super) show_full_steps_in_update: bool,
    bundle: Option<Result<ExtensionBundle, Issue>>,
    #[cfg(test)]
    pub(crate) candidates_override: Option<Vec<PathBuf>>,
}

impl ExtensionState {
    pub(in crate::app) fn refresh(&mut self) {
        let prev_ver = self
            .bundle
            .as_ref()
            .and_then(|r| r.as_ref().ok().map(|b| b.version));
        #[cfg(test)]
        let next = if let Some(candidates) = &self.candidates_override {
            discover_extension_in(candidates)
        } else {
            discover_extension_in(&default_candidates())
        };
        #[cfg(not(test))]
        let next = discover_extension_in(&default_candidates());
        let next_ver = next.as_ref().ok().map(|b| b.version);
        if next_ver.is_some() && next_ver != prev_ver {
            self.manual_expanded = None;
        }
        self.bundle = Some(next);
    }

    pub(super) fn bundle(&mut self) -> &Result<ExtensionBundle, Issue> {
        if self.bundle.is_none() {
            self.refresh();
        }
        match self.bundle.as_ref() {
            Some(result) => result,
            None => unreachable!(),
        }
    }

    pub(super) fn is_expanded(&mut self, saved_version: Option<&str>) -> (bool, OnboardingMode) {
        let bundled = self.bundle().as_ref().ok().map(|b| b.version);
        let default_mode = onboarding_mode(saved_version, bundled);
        let default_open = !matches!(default_mode, OnboardingMode::Collapsed);
        let open = self.manual_expanded.unwrap_or(default_open);
        (open, default_mode)
    }
}

impl App {
    pub(in crate::app) fn acknowledge_extension_setup(&mut self) {
        let (target_ver, target_text) = match self.routing.extension.bundle() {
            Ok(bundle) => (bundle.version, bundle.version_text.clone()),
            Err(_) => (
                ExtensionVersion::parse(FALLBACK_VERSION_TEXT)
                    .unwrap_or(ExtensionVersion([0, 3, 6, 0])),
                FALLBACK_VERSION_TEXT.to_owned(),
            ),
        };
        let keep_newer = self
            .prefs
            .extension_setup_version
            .as_deref()
            .and_then(ExtensionVersion::parse)
            .is_some_and(|saved| saved >= target_ver);
        if !keep_newer {
            self.prefs.extension_setup_version = Some(target_text);
            self.persist();
        }
        self.routing.extension.manual_expanded = None;
        self.routing.extension.show_full_steps_in_update = false;
    }

    pub(in crate::app) fn extension_onboarding(
        &mut self,
        ui: &mut Ui,
        compact: bool,
        auto_expand: bool,
    ) {
        let l = self.prefs.lang;
        let p = Palette::get(ui);
        let rt = ThemeRuntime::get(ui.ctx());
        let saved_version = self.prefs.extension_setup_version.clone();
        let (auto_open, default_mode) =
            self.routing.extension.is_expanded(saved_version.as_deref());
        let expanded = self
            .routing
            .extension
            .manual_expanded
            .unwrap_or(auto_expand && auto_open);
        let bundle = self.routing.extension.bundle().clone();
        let version_badge = bundle.as_ref().ok().map(|b| b.version_text.clone());

        let header_title = match default_mode {
            OnboardingMode::UpdateExpanded => {
                l.t("Обновить расширение браузера", "Update browser extension")
            }
            OnboardingMode::InstallExpanded | OnboardingMode::Collapsed => l.t(
                "Как установить / обновить расширение",
                "Extension setup guide",
            ),
        };

        let mut toggle_clicked = false;
        let mut copy_url: Option<&'static str> = None;
        let mut open_folder: Option<PathBuf> = None;
        let mut copy_path: Option<String> = None;
        let mut refresh_discovery = false;
        let mut open_releases = false;
        let mut mark_done = false;

        let mut draw_header = |ui: &mut Ui| {
            c::line(ui, if compact && !expanded { 24. } else { 30. }, |ui| {
                c::glyph(
                    ui,
                    Icon::Globe,
                    16.,
                    if expanded { p.tint } else { p.subtle },
                );
                let toggle = ui.add(
                    egui::Button::new(
                        RichText::new(header_title)
                            .font(medium(if compact && !expanded {
                                rt.caption_size
                            } else {
                                rt.body_size
                            }))
                            .color(p.text),
                    )
                    .frame(false),
                );
                if let Some(ver) = &version_badge {
                    Frame::new()
                        .fill(p.field)
                        .stroke(Stroke::new(1_f32, p.line))
                        .corner_radius(6)
                        .inner_margin(Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            c::caption(ui, ver);
                        });
                }
                c::trailing(ui, |ui| {
                    let chevron = c::tool_with_id(
                        ui,
                        egui::Id::new("extension_guide_toggle"),
                        if expanded {
                            Icon::ChevronUp
                        } else {
                            Icon::ChevronDown
                        },
                        header_title,
                    );
                    toggle_clicked = toggle.clicked() || chevron.clicked();
                });
            });
        };

        if compact && !expanded {
            draw_header(ui);
        } else {
            c::surface_with_margin(ui, Margin::symmetric(14, 10), |ui| {
                draw_header(ui);
                if expanded {
                    ui.add_space(6.);
                    c::rule(ui);
                    ui.add_space(8.);
                    let max_scroll = if compact {
                        (ui.available_height() * 0.45).clamp(150., 260.)
                    } else {
                        (ui.available_height() * 0.62).clamp(180., 380.)
                    };
                    ScrollArea::vertical()
                        .id_salt("extension_guide_body")
                        .max_height(max_scroll)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 6.;
                            match &bundle {
                            Err(_) => {
                                c::secondary(
                                    ui,
                                    l.t(
                                        "Папка расширения не найдена. Переустановите Vaelis или скачайте отдельное расширение.",
                                        "Extension folder not found. Reinstall Vaelis or download the standalone extension package.",
                                    ),
                                );
                                ui.horizontal_wrapped(|ui| {
                                    ui.add_enabled_ui(false, |ui| {
                                        let _ = c::plain(
                                            ui,
                                            l.t("Открыть папку", "Open extension folder"),
                                            Some(Icon::FolderOpen),
                                        );
                                        let _ = c::plain(
                                            ui,
                                            l.t("Копировать путь", "Copy path"),
                                            Some(Icon::Copy),
                                        );
                                    });
                                    if c::primary(
                                        ui,
                                        l.t("Скачать на GitHub", "Download on GitHub"),
                                        Some(Icon::External),
                                    )
                                    .clicked()
                                    {
                                        open_releases = true;
                                    }
                                    if c::quiet(ui, l.refresh()).clicked() {
                                        refresh_discovery = true;
                                    }
                                });
                            }
                            Ok(info) => {
                                let ext = &mut self.routing.extension;
                                let is_update =
                                    default_mode == OnboardingMode::UpdateExpanded;
                                // Step 1: Browser + extensions URL
                                c::field_label(
                                    ui,
                                    l.t(
                                        "1. Откройте страницу расширений в браузере",
                                        "1. Open your browser's extensions page",
                                    ),
                                );
                                ui.horizontal_wrapped(|ui| {
                                    for b in Browser::ALL {
                                        c::choice(ui, &mut ext.browser, b, b.label(l));
                                    }
                                    let url = ext.browser.url();
                                    if c::button_sized(
                                        ui,
                                        l.t("Копировать адрес", "Copy address"),
                                        Some(Icon::Copy),
                                        c::Kind::Default,
                                        Vec2::ZERO,
                                        10.,
                                        rt.caption_size,
                                        14.,
                                        6.,
                                        None,
                                        Some(egui::Id::new("extension_copy_url")),
                                    )
                                    .clicked()
                                    {
                                        copy_url = Some(url);
                                    }
                                    c::caption(ui, url);
                                });
                                c::caption(
                                    ui,
                                    l.t(
                                        "Вставьте скопированный адрес в адресную строку браузера. Если режим разработчика отключён политикой организации, обратитесь к администратору браузера.",
                                        "Paste the copied address into the browser's address bar. If Developer mode is restricted by a managed policy, contact your browser administrator.",
                                    ),
                                );

                                if is_update {
                                    c::field_label(
                                        ui,
                                        l.t(
                                            "2. Обновите распакованное расширение",
                                            "2. Reload the unpacked extension",
                                        ),
                                    );
                                    c::secondary(
                                        ui,
                                        l.t(
                                            "Включите «Режим разработчика», найдите карточку расширения Vaelis и нажмите кнопку обновления (⟳).",
                                            "Enable Developer mode, find the Vaelis extension card and click the reload button (⟳).",
                                        ),
                                    );
                                    if c::quiet(
                                        ui,
                                        if ext.show_full_steps_in_update {
                                            l.t(
                                                "Скрыть шаги первичной установки",
                                                "Hide initial setup steps",
                                            )
                                        } else {
                                            l.t(
                                                "Устанавливаю заново — показать полную инструкцию",
                                                "Installing fresh — show full setup steps",
                                            )
                                        },
                                    )
                                    .clicked()
                                    {
                                        ext.show_full_steps_in_update =
                                            !ext.show_full_steps_in_update;
                                    }
                                }

                                if !is_update || ext.show_full_steps_in_update {
                                    c::field_label(
                                        ui,
                                        l.t(
                                            "2. Включите режим разработчика и выберите папку",
                                            "2. Enable Developer mode and load folder",
                                        ),
                                    );
                                    c::secondary(
                                        ui,
                                        l.t(
                                            "Нажмите «Загрузить распакованное расширение» (Load unpacked) и укажите папку ниже:",
                                            "Click “Load unpacked” and choose the folder below:",
                                        ),
                                    );
                                    Frame::new()
                                        .fill(p.field)
                                        .stroke(Stroke::new(1_f32, p.line))
                                        .corner_radius(rt.radius)
                                        .inner_margin(Margin::symmetric(10, 6))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(info.directory.display().to_string())
                                                        .font(egui::FontId::monospace(
                                                            rt.caption_size,
                                                        ))
                                                        .color(p.text),
                                                )
                                                .wrap(),
                                            );
                                        });
                                    ui.horizontal_wrapped(|ui| {
                                        if c::button_sized(
                                            ui,
                                            l.t("Открыть папку", "Open extension folder"),
                                            Some(Icon::FolderOpen),
                                            c::Kind::Default,
                                            Vec2::ZERO,
                                            10.,
                                            rt.caption_size,
                                            15.,
                                            6.,
                                            None,
                                            Some(egui::Id::new("extension_open_folder")),
                                        )
                                        .clicked()
                                        {
                                            open_folder = Some(info.directory.clone());
                                        }
                                        if c::button_sized(
                                            ui,
                                            l.t("Копировать путь", "Copy path"),
                                            Some(Icon::Copy),
                                            c::Kind::Default,
                                            Vec2::ZERO,
                                            10.,
                                            rt.caption_size,
                                            15.,
                                            6.,
                                            None,
                                            Some(egui::Id::new("extension_copy_path")),
                                        )
                                        .clicked()
                                        {
                                            copy_path =
                                                Some(info.directory.display().to_string());
                                        }
                                    });
                                }

                                ui.add_space(4.);
                                c::line(ui, rt.control + 4., |ui| {
                                    c::trailing(ui, |ui| {
                                        let done_label = if is_update {
                                            l.t("Обновлено в браузере", "Reloaded extension")
                                        } else {
                                            l.t("Готово, установил", "Done, installed")
                                        };
                                        if c::button_sized(
                                            ui,
                                            done_label,
                                            Some(Icon::Check),
                                            c::Kind::Primary,
                                            Vec2::ZERO,
                                            12.,
                                            rt.body_size,
                                            16.,
                                            6.,
                                            None,
                                            Some(egui::Id::new("extension_guide_done")),
                                        )
                                        .clicked()
                                        {
                                            mark_done = true;
                                        }
                                    });
                                });
                            }
                        }
                    });
                }
            });
        }

        if toggle_clicked {
            self.routing.extension.manual_expanded = Some(!expanded);
            if !expanded {
                self.routing.extension.refresh();
            }
        }
        if refresh_discovery {
            self.routing.extension.refresh();
        }
        if open_releases {
            crate::updater::open_release_page(crate::updater::RELEASES_URL);
        }
        if let Some(url) = copy_url {
            ui.ctx().copy_text(url.into());
            self.flash(l.t("Адрес скопирован", "Address copied"));
        }
        if let Some(dir) = open_folder {
            self.routing.extension.refresh();
            if let Ok(latest) = self.routing.extension.bundle()
                && latest.directory == dir
                && platform::open_directory(&latest.directory)
            {
                // Native file explorer opened safely.
            } else {
                self.report(Issue::File);
            }
        }
        if let Some(path) = copy_path {
            ui.ctx().copy_text(path);
            self.flash(l.t("Путь скопирован", "Path copied"));
        }
        if mark_done {
            self.acknowledge_extension_setup();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_versions_follow_numeric_ordering() {
        let v030 = ExtensionVersion::parse("0.3.0").unwrap();
        let v036 = ExtensionVersion::parse("0.3.6").unwrap();
        let v0310 = ExtensionVersion::parse("0.3.10").unwrap();
        assert!(v030 < v036);
        assert!(v036 < v0310);
        assert_eq!(
            ExtensionVersion::parse("0.3"),
            ExtensionVersion::parse("0.3.0")
        );
        assert!(ExtensionVersion::parse("").is_none());
        assert!(ExtensionVersion::parse("1.2.3.4.5").is_none());
        assert!(ExtensionVersion::parse("0.3.x").is_none());
    }

    #[test]
    fn onboarding_matrix_respects_saved_and_bundled_versions() {
        let v036 = ExtensionVersion::parse("0.3.6");
        let v037 = ExtensionVersion::parse("0.3.7");
        assert_eq!(onboarding_mode(None, v036), OnboardingMode::InstallExpanded);
        assert_eq!(
            onboarding_mode(Some("0.3.0"), v036),
            OnboardingMode::UpdateExpanded
        );
        assert_eq!(
            onboarding_mode(Some("0.3.6"), v036),
            OnboardingMode::Collapsed
        );
        assert_eq!(
            onboarding_mode(Some("0.3.6"), v037),
            OnboardingMode::UpdateExpanded
        );
        assert_eq!(
            onboarding_mode(Some("0.4.0"), v036),
            OnboardingMode::Collapsed
        );
    }

    #[test]
    fn extension_discovery_validates_manifest_and_required_files() {
        let dir = tempfile::tempdir().unwrap();
        let ext = dir.path().join("chrome-route-capture");
        fs::create_dir_all(&ext).unwrap();
        fs::write(ext.join("popup.html"), "<html></html>").unwrap();
        fs::write(ext.join("background.js"), "// worker").unwrap();
        fs::write(ext.join("manifest.json"), r#"{"version":"0.3.6"}"#).unwrap();
        let found = inspect_extension_dir(&ext).unwrap();
        assert_eq!(found.version_text, "0.3.6");

        fs::remove_file(ext.join("popup.html")).unwrap();
        assert_eq!(inspect_extension_dir(&ext).unwrap_err(), Issue::File);

        let missing = dir.path().join("missing");
        assert_eq!(
            discover_extension_in(&[missing, ext.clone()]).unwrap_err(),
            Issue::File
        );
    }
}
