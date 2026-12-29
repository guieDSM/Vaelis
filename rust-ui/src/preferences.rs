//! Local presentation state. No URLs, form contents, credentials or logs.
use crate::{
    core_client::Backend,
    design::{
        themes::{self, CornerStyle, Density},
        tokens::{Appearance, layout},
    },
    files::{is_reparse, open_regular_nofollow},
    i18n::Lang,
    model::Id,
    validation::{Checked, Issue},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    env,
    ffi::OsString,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    All,
    Favorites,
    Recent,
    Group(Id),
}
pub const MAX_RECENT: usize = 24;
pub const PREFS_VERSION: u8 = 4;

fn default_legacy_prefs_version() -> u8 {
    0
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PingMode {
    Tcp,
    #[default]
    Url,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WindowGeometry {
    #[serde(deserialize_with = "read_size")]
    pub inner_size: Option<[u32; 2]>,
    pub maximized: bool,
}

// Consume the entire field even if one dimension is missing or malformed.
fn read_size<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<[u32; 2]>, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(d)?).ok())
}

fn read_window<'de, D: serde::Deserializer<'de>>(d: D) -> Result<WindowGeometry, D::Error> {
    let mut window: WindowGeometry =
        serde_json::from_value(serde_json::Value::deserialize(d)?).unwrap_or_default();
    window.sanitize();
    Ok(window)
}

impl WindowGeometry {
    pub fn sanitize(&mut self) {
        self.inner_size = self.inner_size.filter(|s| !s.contains(&0)).map(|mut size| {
            for (dim, min) in size.iter_mut().zip(layout::MIN) {
                *dim = (*dim).clamp(min as u32, 8192);
            }
            size
        });
    }

    pub fn restore_size(mut self) -> [f32; 2] {
        self.sanitize();
        self.inner_size
            .map_or(layout::INITIAL, |s| s.map(|n| n as f32))
    }
}

fn default_theme_preset() -> String {
    themes::SYSTEM_PRESET.into()
}
fn default_font_scale() -> u16 {
    100
}
fn default_true() -> bool {
    true
}
fn default_sources_width() -> u16 {
    228
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Preferences {
    #[serde(default = "default_legacy_prefs_version")]
    pub prefs_version: u8,
    pub lang: Lang,
    #[serde(default)]
    pub ping_mode: PingMode,
    #[serde(default, deserialize_with = "read_window")]
    pub window: WindowGeometry,
    #[serde(default)]
    pub extension_setup_version: Option<String>,
    pub theme: Appearance,
    #[serde(default = "default_theme_preset")]
    pub theme_preset: String,
    #[serde(default)]
    pub accent_override: Option<String>,
    #[serde(default)]
    pub density: Density,
    #[serde(default = "default_font_scale")]
    pub font_scale: u16,
    #[serde(default)]
    pub corner_style: CornerStyle,
    #[serde(default)]
    pub compact_sidebar: bool,
    #[serde(default = "default_sources_width")]
    pub sources_width: u16,
    #[serde(default = "default_true")]
    pub show_speed_graph: bool,
    #[serde(default)]
    pub app_icon: crate::app_icon::AppIcon,
    pub reduce_motion: bool,
    pub close_to_tray: bool,
    #[serde(default = "default_true")]
    pub prefer_admin: bool,
    pub hotkeys: bool,
    pub clipboard_timeout: bool,
    pub remember_selection: bool,
    #[serde(default)]
    pub auto_connect_on_start: bool,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default)]
    pub beta_updates: bool,
    #[serde(default)]
    pub skipped_update: Option<String>,
    pub selected: Option<Id>,
    pub route: Option<Id>,
    #[serde(default)]
    pub tun: bool,
    #[serde(default)]
    pub system_proxy: bool,
    #[serde(default)]
    pub system_dns: bool,
    pub last_scope: Option<Scope>,
    pub last_subscription: Option<Id>,
    pub recent_profile_ids: Vec<Id>,
    pub favorites: BTreeSet<Id>,
    pub log_limit: usize,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            prefs_version: PREFS_VERSION,
            lang: Lang::Ru,
            ping_mode: PingMode::default(),
            window: WindowGeometry::default(),
            extension_setup_version: None,
            theme: Appearance::System,
            theme_preset: themes::SYSTEM_PRESET.into(),
            accent_override: None,
            density: Density::Standard,
            font_scale: 100,
            corner_style: CornerStyle::Apple,
            compact_sidebar: false,
            sources_width: default_sources_width(),
            show_speed_graph: true,
            app_icon: crate::app_icon::AppIcon::default(),
            reduce_motion: false,
            close_to_tray: true,
            prefer_admin: true,
            hotkeys: false,
            clipboard_timeout: true,
            remember_selection: true,
            auto_connect_on_start: false,
            auto_check_updates: true,
            beta_updates: false,
            skipped_update: None,
            selected: None,
            route: None,
            tun: false,
            system_proxy: false,
            system_dns: false,
            last_scope: None,
            last_subscription: None,
            recent_profile_ids: Vec::new(),
            favorites: BTreeSet::new(),
            log_limit: 2000,
        }
    }
}

pub struct Options {
    pub backend: Backend,
    pub explicit_backend: bool,
    pub theme: Option<String>,
    pub lang: Option<Lang>,
    pub no_tray: bool,
    pub no_save: bool,
    pub elevated_attempt: bool,
    pub preview: Option<PathBuf>,
}
pub const USAGE: &str = "vaelis-ui [--mock | --empty | --core ABSOLUTE_PATH [--data-dir ABSOLUTE_DIR] [--engine-dir ABSOLUTE_DIR]] [--lang ru|en] [--theme system|light|dark|PRESET_ID|custom:ID] [--no-tray] [--no-save] [--preview-dir DIRECTORY]";

impl Options {
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Self, &'static str> {
        let mut args = args.into_iter();
        let mut backend = None;
        let mut theme = None;
        let mut lang = None;
        let mut no_tray = false;
        let mut no_save = false;
        let mut elevated_attempt = false;
        let mut preview = None;
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--core") if backend.is_none() => {
                    let path = PathBuf::from(args.next().ok_or(USAGE)?);
                    if !path.is_absolute() {
                        return Err(USAGE);
                    }
                    #[cfg(windows)]
                    if !path
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
                    {
                        return Err(USAGE);
                    }
                    backend = Some(Backend::Process {
                        executable: path,
                        data_dir: None,
                        engine_dir: None,
                    });
                }
                Some("--data-dir" | "--engine-dir") => {
                    let Some(Backend::Process {
                        data_dir,
                        engine_dir,
                        ..
                    }) = &mut backend
                    else {
                        return Err(USAGE);
                    };
                    let field = if arg == "--data-dir" {
                        data_dir
                    } else {
                        engine_dir
                    };
                    let dir = PathBuf::from(args.next().ok_or(USAGE)?);
                    if !dir.is_absolute() || field.is_some() {
                        return Err(USAGE);
                    }
                    *field = Some(dir);
                }
                Some("--mock" | "--empty") if backend.is_none() => {
                    backend = Some(Backend::Mock {
                        empty: arg == "--empty",
                    })
                }
                Some("--lang") => {
                    lang = Some(match args.next().as_deref().and_then(|a| a.to_str()) {
                        Some("ru") => Lang::Ru,
                        Some("en") => Lang::En,
                        _ => return Err(USAGE),
                    })
                }
                Some("--theme") => {
                    let raw = args.next().ok_or(USAGE)?;
                    let Some(preset) = raw.to_str().and_then(themes::normalize_cli_theme) else {
                        return Err(USAGE);
                    };
                    theme = Some(preset);
                }
                Some("--no-tray") => no_tray = true,
                Some("--no-save") => no_save = true,
                Some("--elevated-attempt") => elevated_attempt = true,
                Some("--preview-dir") => {
                    preview = Some(PathBuf::from(args.next().ok_or(USAGE)?));
                    no_tray = true;
                    no_save = true;
                }
                _ => return Err(USAGE),
            }
        }
        let explicit_backend = backend.is_some();
        let backend = backend.unwrap_or(Backend::Mock { empty: false });
        if preview.is_some() && !matches!(backend, Backend::Mock { empty: false }) {
            return Err(USAGE);
        }
        Ok(Self {
            backend,
            explicit_backend,
            theme,
            lang,
            no_tray,
            no_save,
            elevated_attempt,
            preview,
        })
    }

    /// When launched directly without `--core`/`--mock`/`--empty`/`--preview-dir`,
    /// automatically connect to a bundled `vaelis-core` binary beside the UI executable.
    pub fn resolve_bundled_core(&mut self) {
        if self.explicit_backend || self.preview.is_some() {
            return;
        }
        let Ok(exe) = env::current_exe() else {
            return;
        };
        let Some(dir) = exe.parent() else {
            return;
        };
        if let Some((core, engines)) = discover_core_beside(dir) {
            self.backend = Backend::Process {
                executable: core,
                data_dir: None,
                engine_dir: engines,
            };
        }
    }

    pub fn config_dir(&self) -> Option<PathBuf> {
        if self.no_save {
            return None;
        }
        Self::default_config_dir()
    }

    pub fn default_config_dir() -> Option<PathBuf> {
        let root = if cfg!(windows) {
            env::var_os("LOCALAPPDATA").map(PathBuf::from)
        } else if cfg!(target_os = "macos") {
            env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
        } else {
            env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        }?;
        if !root.is_absolute() {
            return None;
        }
        Some(root.join("Vaelis-UI"))
    }

    pub fn file(&self) -> Option<PathBuf> {
        if let Backend::Process {
            data_dir: Some(dir),
            ..
        } = &self.backend
        {
            use std::hash::{Hash, Hasher};
            let mut key = std::collections::hash_map::DefaultHasher::new();
            dir.hash(&mut key);
            return Some(
                self.config_dir()?
                    .join(format!("ui-{:016x}.json", key.finish())),
            );
        }
        Some(self.config_dir()?.join(if self.backend.demo() {
            "demo.json"
        } else {
            "ui.json"
        }))
    }

    pub(crate) fn owner_lock_held(&self) -> bool {
        let Backend::Process { data_dir, .. } = &self.backend else {
            return false;
        };
        let Some(base) = data_dir.clone().or_else(|| {
            let root = if cfg!(windows) {
                env::var_os("LOCALAPPDATA").map(PathBuf::from)
            } else {
                env::var_os("XDG_STATE_HOME")
                    .map(PathBuf::from)
                    .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
            }?;
            root.is_absolute().then(|| root.join("Vaelis"))
        }) else {
            return false;
        };
        let root = base.join("core-v1");
        let lock = root.join("owner.lock");
        if fs::symlink_metadata(&root)
            .ok()
            .is_none_or(|m| is_reparse(&m) || !m.is_dir())
            || fs::symlink_metadata(&lock)
                .ok()
                .is_none_or(|m| is_reparse(&m) || !m.is_file())
        {
            return false;
        }
        let Ok(file) = fs::OpenOptions::new().read(true).write(true).open(&lock) else {
            return false;
        };
        matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock))
    }
}

const MAX_PREFS_BYTES: u64 = 512 * 1024;
pub const MAX_FAVORITES: usize = 10_000;

fn discover_core_beside(dir: &Path) -> Option<(PathBuf, Option<PathBuf>)> {
    let name = if cfg!(windows) {
        "vaelis-core.exe"
    } else {
        "vaelis-core"
    };
    let core = dir.join(name);
    let meta = fs::symlink_metadata(&core).ok()?;
    if is_reparse(&meta) || !meta.is_file() {
        return None;
    }
    let engines = dir.join("engines");
    let engine_dir = fs::symlink_metadata(&engines)
        .ok()
        .filter(|m| !is_reparse(m) && m.is_dir())
        .map(|_| engines);
    Some((core, engine_dir))
}

impl Preferences {
    pub fn load(file: Option<&Path>) -> Checked<Self> {
        let Some(file) = file else {
            return Ok(Self::default());
        };
        let pre = match fs::symlink_metadata(file) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(_) => return Err(Issue::Storage),
        };
        if is_reparse(&pre) || !pre.is_file() || pre.len() > MAX_PREFS_BYTES {
            return Err(Issue::Storage);
        }
        let f = match open_regular_nofollow(file) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(_) => return Err(Issue::Storage),
        };
        let meta = f.metadata().map_err(|_| Issue::Storage)?;
        if is_reparse(&meta) || !meta.is_file() || meta.len() > MAX_PREFS_BYTES {
            return Err(Issue::Storage);
        }
        let mut raw = Vec::with_capacity(meta.len() as usize);
        f.take(MAX_PREFS_BYTES + 1)
            .read_to_end(&mut raw)
            .map_err(|_| Issue::Storage)?;
        if raw.len() as u64 > MAX_PREFS_BYTES {
            return Err(Issue::Storage);
        }
        let value = crate::core_client::dto::strict_json(&raw, MAX_PREFS_BYTES as usize)
            .map_err(|_| Issue::Storage)?;
        let Some(obj) = value.as_object() else {
            return Err(Issue::Storage);
        };
        let has_preset = obj.contains_key("theme_preset");
        let mut prefs: Self = serde_json::from_value(value).map_err(|_| Issue::Storage)?;
        if !has_preset {
            prefs.theme_preset = match prefs.theme {
                Appearance::System => themes::SYSTEM_PRESET.into(),
                Appearance::Light => "apple-light".into(),
                Appearance::Dark => "apple-dark".into(),
            };
        } else if !themes::valid_preset(&prefs.theme_preset) {
            return Err(Issue::Storage);
        }
        if let Some(hex) = &prefs.accent_override
            && themes::parse_hex_color(hex).is_none()
        {
            return Err(Issue::Storage);
        }
        if prefs.favorites.len() > MAX_FAVORITES || prefs.recent_profile_ids.len() > MAX_RECENT {
            return Err(Issue::Storage);
        }
        prefs.font_scale = prefs.font_scale.clamp(85, 130);
        prefs.sources_width = prefs.sources_width.clamp(168, 380);
        prefs.log_limit = prefs.log_limit.clamp(200, 10000);
        if !prefs.remember_selection {
            prefs.last_scope = None;
            prefs.last_subscription = None;
            prefs.recent_profile_ids.clear();
            prefs.selected = None;
            prefs.route = None;
            prefs.tun = false;
            prefs.system_proxy = false;
            prefs.system_dns = false;
        }
        if prefs.prefs_version < PREFS_VERSION {
            prefs.ping_mode = PingMode::Url;
            prefs.prefs_version = PREFS_VERSION;
        }
        Ok(prefs)
    }

    pub fn save(&self, file: &Path) -> Checked<()> {
        if self.favorites.len() > MAX_FAVORITES || self.recent_profile_ids.len() > MAX_RECENT {
            return Err(Issue::TooLarge);
        }
        let dir = file.parent().ok_or(Issue::File)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            let mut builder = fs::DirBuilder::new();
            builder.recursive(true).mode(0o700);
            builder.create(dir).map_err(|_| Issue::Storage)?;
        }
        #[cfg(not(unix))]
        fs::create_dir_all(dir).map_err(|_| Issue::Storage)?;
        let mut sanitized;
        let prefs = if self.remember_selection {
            self
        } else {
            sanitized = self.clone();
            sanitized.selected = None;
            sanitized.route = None;
            sanitized.tun = false;
            sanitized.system_proxy = false;
            sanitized.system_dns = false;
            sanitized.last_scope = None;
            sanitized.last_subscription = None;
            sanitized.recent_profile_ids.clear();
            &sanitized
        };
        let data = serde_json::to_vec_pretty(prefs).map_err(|_| Issue::Storage)?;
        if data.len() as u64 > MAX_PREFS_BYTES {
            return Err(Issue::TooLarge);
        }
        atomic_write(file, &data).map_err(|_| Issue::Storage)
    }
}

pub fn atomic_write(file: &Path, data: &[u8]) -> Checked<()> {
    let parent = file.parent().ok_or(Issue::File)?;
    let parent_meta = fs::symlink_metadata(parent).map_err(|_| Issue::File)?;
    if is_reparse(&parent_meta) || !parent_meta.is_dir() {
        return Err(Issue::File);
    }
    match fs::symlink_metadata(file) {
        Ok(meta) if is_reparse(&meta) || !meta.is_file() => return Err(Issue::File),
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(Issue::File),
    }
    let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(|_| Issue::File)?;
    tmp.write_all(data)
        .and_then(|()| tmp.as_file().sync_all())
        .map_err(|_| Issue::File)?;
    tmp.persist(file).map_err(|_| Issue::File)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn launch_modes_cannot_mix_demo_and_core() {
        let parse = |s: &str| Options::parse(s.split_whitespace().map(OsString::from));
        assert!(parse("").unwrap().backend.demo());
        assert!(parse("--core relative.exe").is_err());
        assert!(parse("--empty --mock").is_err());
        assert!(parse("--empty --preview-dir frames").is_err());
        let options = parse("--preview-dir frames").unwrap();
        assert!(options.no_tray && options.file().is_none());
        assert!(parse("--lang fr").is_err());
        assert_eq!(
            parse("--theme midnight-oled").unwrap().theme.as_deref(),
            Some("midnight-oled")
        );
        assert_eq!(
            parse("--theme dark").unwrap().theme.as_deref(),
            Some("apple-dark")
        );
        assert!(parse("--theme ../evil").is_err());
    }

    #[test]
    fn legacy_preferences_loads_with_theme_defaults() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["ui.json", "demo.json"] {
            let file = dir.path().join(name);
            fs::write(&file, r#"{"lang":"en","theme":"dark","log_limit":500}"#).unwrap();
            let loaded = Preferences::load(Some(&file)).unwrap();
            assert_eq!(loaded.last_scope, None);
            assert_eq!(loaded.prefs_version, PREFS_VERSION);
            assert_eq!(loaded.ping_mode, PingMode::Url);
            assert_eq!(loaded.window, WindowGeometry::default());
            assert_eq!(loaded.window.restore_size(), [1016., 704.]);
            assert_eq!(loaded.extension_setup_version, None);
            assert!(loaded.recent_profile_ids.is_empty());
            assert_eq!(loaded.theme, Appearance::Dark);
            assert_eq!(loaded.theme_preset, "apple-dark");
            assert_eq!(loaded.density, Density::Standard);
            assert_eq!(loaded.corner_style, CornerStyle::Apple);
            assert_eq!(loaded.font_scale, 100);
            assert!(loaded.show_speed_graph);
            assert!(!loaded.compact_sidebar);
            assert!(loaded.accent_override.is_none());
        }
    }

    #[test]
    fn legacy_tcp_ping_mode_migrates_once_to_url() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("ui.json");
        fs::write(&file, r#"{"lang":"ru","theme":"dark","ping_mode":"tcp"}"#).unwrap();
        let mut migrated = Preferences::load(Some(&file)).unwrap();
        assert_eq!(migrated.prefs_version, PREFS_VERSION);
        assert_eq!(migrated.ping_mode, PingMode::Url);
        migrated.ping_mode = PingMode::Tcp;
        migrated.save(&file).unwrap();
        let reloaded = Preferences::load(Some(&file)).unwrap();
        assert_eq!(reloaded.prefs_version, PREFS_VERSION);
        assert_eq!(reloaded.ping_mode, PingMode::Tcp);
    }

    #[test]
    fn ping_geometry_and_extension_version_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("ui.json");
        for (ping_mode, wire) in [(PingMode::Tcp, "tcp"), (PingMode::Url, "url")] {
            let prefs = Preferences {
                ping_mode,
                window: WindowGeometry {
                    inner_size: Some([1200, 800]),
                    maximized: true,
                },
                extension_setup_version: Some("0.3.6".into()),
                ..Default::default()
            };
            prefs.save(&file).unwrap();
            assert_eq!(serde_json::to_value(&prefs).unwrap()["ping_mode"], wire);
            assert_eq!(Preferences::load(Some(&file)).unwrap(), prefs);
        }
    }

    #[test]
    fn invalid_geometry_is_local_to_the_window() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("ui.json");
        for size in [
            "null",
            "[0,720]",
            "[-1,900]",
            "[800]",
            "[1.5,700]",
            "[800,9999999999]",
            "false",
        ] {
            fs::write(&file, format!(r#"{{"lang":"en","favorites":[42],"window":{{"maximized":true,"inner_size":{size}}}}}"#)).unwrap();
            let prefs = Preferences::load(Some(&file)).unwrap();
            assert_eq!(prefs.lang, Lang::En);
            assert!(prefs.favorites.contains(&42));
            assert!(prefs.window.maximized);
            assert_eq!(prefs.window.inner_size, None);
        }
        fs::write(&file, r#"{"lang":"en","window":"broken"}"#).unwrap();
        let prefs = Preferences::load(Some(&file)).unwrap();
        assert_eq!(prefs.lang, Lang::En);
        assert_eq!(prefs.window, WindowGeometry::default());
        let mut window = WindowGeometry {
            inner_size: Some([1, 99999]),
            maximized: false,
        };
        assert_eq!(window.restore_size(), [720., 8192.]);
        window.inner_size = Some([99999, 1]);
        window.sanitize();
        assert_eq!(window.inner_size, Some([8192, 520]));
    }

    #[test]
    fn legacy_defaults_and_round_trips_app_icon_choices() {
        use crate::app_icon::{AppIcon, BUILTIN_ICONS};

        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("ui.json");
        fs::write(&file, br#"{"lang":"en","theme":"dark"}"#).unwrap();
        let mut prefs = Preferences::load(Some(&file)).unwrap();
        assert_eq!(prefs.app_icon, AppIcon::MobiusVortex);

        for choice in BUILTIN_ICONS.into_iter().chain([AppIcon::Custom]) {
            prefs.app_icon = choice;
            prefs.save(&file).unwrap();
            let json: serde_json::Value =
                serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
            assert_eq!(json["app_icon"], choice.id());
            assert_eq!(Preferences::load(Some(&file)).unwrap(), prefs);
        }
    }

    #[test]
    fn data_directories_do_not_share_profile_ids() {
        let file = |dir: &str| {
            Options::parse(["--core", "C:/core.exe", "--data-dir", dir].map(Into::into))
                .unwrap()
                .file()
        };
        if cfg!(windows) {
            assert_ne!(file("C:/first"), file("C:/second"));
        }
    }
    #[test]
    fn favorite_limit_roundtrip() {
        let mut store = crate::state::Store::default();
        for i in 0..MAX_FAVORITES as Id {
            assert_eq!(store.toggle_favorite(i), Ok(true));
        }
        assert_eq!(store.toggle_favorite(Id::MAX), Err(Issue::TooLarge));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("demo.json");
        let mut p = Preferences {
            favorites: store.favorites,
            last_scope: Some(Scope::Recent),
            recent_profile_ids: vec![3, 2],
            ..Default::default()
        };
        p.save(&path).unwrap();
        assert_eq!(Preferences::load(Some(&path)).unwrap(), p);
        p.favorites.insert(Id::MAX);
        assert_eq!(p.save(&path), Err(Issue::TooLarge));
    }
    #[test]
    fn persists_only_local_state_and_honors_forget() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("ui.json");
        let mut prefs = Preferences {
            lang: Lang::En,
            selected: Some(56),
            ..Default::default()
        };
        prefs.save(&file).unwrap();
        assert_eq!(Preferences::load(Some(&file)).unwrap(), prefs);
        prefs.remember_selection = false;
        prefs.save(&file).unwrap();
        assert_eq!(Preferences::load(Some(&file)).unwrap().selected, None);
        fs::write(&file, b"bad").unwrap();
        assert_eq!(Preferences::load(Some(&file)).unwrap_err(), Issue::Storage);
        fs::write(&file, vec![b' '; (MAX_PREFS_BYTES + 1) as usize]).unwrap();
        assert_eq!(Preferences::load(Some(&file)).unwrap_err(), Issue::Storage);
        let too_many = (0..=MAX_FAVORITES as Id)
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(",");
        fs::write(&file, format!("{{\"favorites\":[{too_many}]}}")).unwrap();
        assert_eq!(Preferences::load(Some(&file)).unwrap_err(), Issue::Storage);
        assert_eq!(atomic_write(dir.path(), b"x"), Err(Issue::File));
    }

    #[test]
    fn bundled_core_discovery_finds_sibling_binary_and_engines() {
        let dir = tempfile::tempdir().unwrap();
        assert!(discover_core_beside(dir.path()).is_none());
        let name = if cfg!(windows) {
            "vaelis-core.exe"
        } else {
            "vaelis-core"
        };
        let core = dir.path().join(name);
        fs::write(&core, b"stub").unwrap();
        assert_eq!(discover_core_beside(dir.path()), Some((core.clone(), None)));
        let engines = dir.path().join("engines");
        fs::create_dir(&engines).unwrap();
        assert_eq!(
            discover_core_beside(dir.path()),
            Some((core, Some(engines)))
        );
    }

    #[test]
    fn prefer_admin_defaults_true_and_respects_explicit_false() {
        assert!(Preferences::default().prefer_admin);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("ui.json");
        fs::write(&file, b"{}").unwrap();
        assert!(Preferences::load(Some(&file)).unwrap().prefer_admin);
        fs::write(&file, br#"{"prefer_admin":false}"#).unwrap();
        assert!(!Preferences::load(Some(&file)).unwrap().prefer_admin);
    }

    #[test]
    fn mode_flags_default_round_trip_and_clear_when_not_remembering() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("modes.json");
        // Old v0.3.3 document without mode fields loads with defaults.
        fs::write(&file, br#"{"selected":7,"route":2}"#).unwrap();
        let legacy = Preferences::load(Some(&file)).unwrap();
        assert!(!legacy.tun && !legacy.system_proxy && !legacy.system_dns);
        assert_eq!(legacy.selected, Some(7));
        assert_eq!(legacy.route, Some(2));

        for bits in 0..8u8 {
            let p = Preferences {
                tun: bits & 1 != 0,
                system_proxy: bits & 2 != 0,
                system_dns: bits & 4 != 0,
                ..Default::default()
            };
            p.save(&file).unwrap();
            let loaded = Preferences::load(Some(&file)).unwrap();
            assert_eq!(
                (loaded.tun, loaded.system_proxy, loaded.system_dns),
                (p.tun, p.system_proxy, p.system_dns)
            );
        }

        let cleared = Preferences {
            remember_selection: false,
            tun: true,
            system_proxy: true,
            system_dns: true,
            selected: Some(7),
            route: Some(2),
            ..Default::default()
        };
        cleared.save(&file).unwrap();
        let loaded = Preferences::load(Some(&file)).unwrap();
        assert!(!loaded.tun && !loaded.system_proxy && !loaded.system_dns);
        assert_eq!(loaded.selected, None);
        assert_eq!(loaded.route, None);
    }

    #[test]
    fn owner_lock_held_detects_exclusive_core_lock_without_creating_files() {
        let dir = tempfile::tempdir().unwrap();
        let fake_core = dir.path().join("vaelis-core.exe");
        let opts = Options {
            backend: Backend::Process {
                executable: fake_core,
                data_dir: Some(dir.path().to_path_buf()),
                engine_dir: None,
            },
            explicit_backend: true,
            theme: None,
            lang: None,
            no_tray: false,
            no_save: false,
            elevated_attempt: false,
            preview: None,
        };
        assert!(!opts.owner_lock_held());
        let state = dir.path().join("core-v1");
        assert!(!state.exists());
        fs::create_dir(&state).unwrap();
        let lock_path = state.join("owner.lock");
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)
            .unwrap();
        file.lock().unwrap();
        assert!(opts.owner_lock_held());
        drop(file);
        assert!(!opts.owner_lock_held());
    }
}
