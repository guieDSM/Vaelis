//! Built-in studio application icons (Möbius Vortex default + 4 selectable
//! variants) and bounded, symlink-safe custom user icon storage.
use crate::{
    files::{is_reparse, open_regular_nofollow},
    i18n::Lang,
    preferences::atomic_write,
    validation::{Checked, Issue},
};
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    fs,
    io::{Cursor, Read},
    path::{Path, PathBuf},
};

pub const DEFAULT_PNG: &[u8] = include_bytes!("../assets/vaelis.png");
const OBSIDIAN_VEIL_PNG: &[u8] = include_bytes!("../assets/icons/obsidian-veil.png");
const HIDDEN_ALCOVE_PNG: &[u8] = include_bytes!("../assets/icons/hidden-alcove.png");
const TITANIUM_SHUTTER_PNG: &[u8] = include_bytes!("../assets/icons/titanium-shutter.png");
const OBSIDIAN_WEAVE_PNG: &[u8] = include_bytes!("../assets/icons/obsidian-weave.png");

pub const CUSTOM_ICON_FILE: &str = "app-icon.png";
pub const MAX_SOURCE_ICON_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_STORED_ICON_BYTES: usize = 2 * 1024 * 1024;
pub(crate) const TRAY_ICON_SIDE: u32 = 32;
const NORMALIZED_ICON_SIDE: u32 = 256;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AppIcon {
    #[default]
    MobiusVortex,
    ObsidianVeil,
    HiddenAlcove,
    TitaniumShutter,
    ObsidianWeave,
    Custom,
}

pub const BUILTIN_ICONS: [AppIcon; 5] = [
    AppIcon::MobiusVortex,
    AppIcon::ObsidianVeil,
    AppIcon::HiddenAlcove,
    AppIcon::TitaniumShutter,
    AppIcon::ObsidianWeave,
];

impl AppIcon {
    pub const fn id(self) -> &'static str {
        match self {
            Self::MobiusVortex => "mobius-vortex",
            Self::ObsidianVeil => "obsidian-veil",
            Self::HiddenAlcove => "hidden-alcove",
            Self::TitaniumShutter => "titanium-shutter",
            Self::ObsidianWeave => "obsidian-weave",
            Self::Custom => "custom",
        }
    }

    pub const fn label(self, l: Lang) -> &'static str {
        match self {
            Self::MobiusVortex => l.t("Мёбиус", "Möbius Vortex"),
            Self::ObsidianVeil => l.t("Вуаль", "Obsidian Veil"),
            Self::HiddenAlcove => l.t("Арка", "Hidden Alcove"),
            Self::TitaniumShutter => l.t("Затвор", "Titanium Shutter"),
            Self::ObsidianWeave => l.t("Плетение", "Obsidian Weave"),
            Self::Custom => l.t("Своя иконка", "Custom icon"),
        }
    }

    pub const fn is_default(self) -> bool {
        matches!(self, Self::MobiusVortex)
    }

    pub const fn builtin_png(self) -> Option<&'static [u8]> {
        match self {
            Self::MobiusVortex => Some(DEFAULT_PNG),
            Self::ObsidianVeil => Some(OBSIDIAN_VEIL_PNG),
            Self::HiddenAlcove => Some(HIDDEN_ALCOVE_PNG),
            Self::TitaniumShutter => Some(TITANIUM_SHUTTER_PNG),
            Self::ObsidianWeave => Some(OBSIDIAN_WEAVE_PNG),
            Self::Custom => None,
        }
    }
}

pub fn custom_icon_path(config_dir: &Path) -> PathBuf {
    config_dir.join(CUSTOM_ICON_FILE)
}

/// Decodes a user-selected PNG/JPEG with strict dimension/memory limits,
/// center-crops to square, resizes to 256×256 RGBA, and re-encodes as PNG.
pub fn normalize_custom_icon(raw: &[u8]) -> Checked<Vec<u8>> {
    if raw.is_empty() || raw.len() > MAX_SOURCE_ICON_BYTES {
        return Err(if raw.is_empty() {
            Issue::File
        } else {
            Issue::TooLarge
        });
    }
    let mut reader = image::ImageReader::new(Cursor::new(raw))
        .with_guessed_format()
        .map_err(|_| Issue::File)?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().map_err(|_| Issue::File)?;
    let (w, h) = (img.width(), img.height());
    if w < 16 || h < 16 {
        return Err(Issue::File);
    }
    let square = if w == h {
        img
    } else {
        let side = w.min(h);
        let x = (w - side) / 2;
        let y = (h - side) / 2;
        img.crop_imm(x, y, side, side)
    };
    let resized = square
        .resize_exact(
            NORMALIZED_ICON_SIDE,
            NORMALIZED_ICON_SIDE,
            image::imageops::FilterType::Lanczos3,
        )
        .to_rgba8();
    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(resized)
        .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(|_| Issue::File)?;
    if out.len() > MAX_STORED_ICON_BYTES {
        return Err(Issue::TooLarge);
    }
    Ok(out)
}

pub fn save_custom_icon(config_dir: &Path, png_bytes: &[u8]) -> Checked<PathBuf> {
    if png_bytes.is_empty() || png_bytes.len() > MAX_STORED_ICON_BYTES {
        return Err(Issue::TooLarge);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true).mode(0o700);
        builder.create(config_dir).map_err(|_| Issue::Storage)?;
    }
    #[cfg(not(unix))]
    fs::create_dir_all(config_dir).map_err(|_| Issue::Storage)?;
    let meta = fs::symlink_metadata(config_dir).map_err(|_| Issue::Storage)?;
    if is_reparse(&meta) || !meta.is_dir() {
        return Err(Issue::Storage);
    }
    let target = custom_icon_path(config_dir);
    atomic_write(&target, png_bytes).map_err(|_| Issue::Storage)?;
    Ok(target)
}

pub fn load_custom_icon(config_dir: Option<&Path>) -> Option<Vec<u8>> {
    let path = custom_icon_path(config_dir?);
    let pre = fs::symlink_metadata(&path).ok()?;
    if is_reparse(&pre) || !pre.is_file() || pre.len() > MAX_STORED_ICON_BYTES as u64 {
        return None;
    }
    let file = open_regular_nofollow(&path).ok()?;
    let meta = file.metadata().ok()?;
    if is_reparse(&meta) || !meta.is_file() || meta.len() > MAX_STORED_ICON_BYTES as u64 {
        return None;
    }
    let mut raw = Vec::with_capacity(meta.len() as usize);
    file.take(MAX_STORED_ICON_BYTES as u64 + 1)
        .read_to_end(&mut raw)
        .ok()?;
    if raw.is_empty() || raw.len() > MAX_STORED_ICON_BYTES {
        return None;
    }
    let mut reader = image::ImageReader::new(Cursor::new(&raw))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(1024);
    limits.max_image_height = Some(1024);
    limits.max_alloc = Some(16 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().ok()?;
    Some(raw)
}

pub fn delete_custom_icon(config_dir: &Path) -> Checked<()> {
    let target = custom_icon_path(config_dir);
    let meta = match fs::symlink_metadata(&target) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err(Issue::Storage),
    };
    if is_reparse(&meta) || !meta.is_file() {
        return Err(Issue::File);
    }
    fs::remove_file(&target).map_err(|_| Issue::Storage)
}

pub fn resolve_png(
    choice: AppIcon,
    custom_bytes: Option<&[u8]>,
    config_dir: Option<&Path>,
) -> Cow<'static, [u8]> {
    if choice == AppIcon::Custom {
        if let Some(bytes) = custom_bytes {
            return Cow::Owned(bytes.to_vec());
        }
        if let Some(bytes) = load_custom_icon(config_dir) {
            return Cow::Owned(bytes);
        }
        return Cow::Borrowed(DEFAULT_PNG);
    }
    Cow::Borrowed(choice.builtin_png().unwrap_or(DEFAULT_PNG))
}

pub fn tray_rgba(png_bytes: &[u8], connected: bool) -> Option<Vec<u8>> {
    use image::imageops::FilterType;

    let pixels = image::load_from_memory(png_bytes)
        .ok()?
        .resize_exact(TRAY_ICON_SIDE, TRAY_ICON_SIDE, FilterType::Lanczos3)
        .into_rgba8();
    Some(tray_pixels(pixels, connected))
}
pub(crate) fn tray_pixels(mut pixels: image::RgbaImage, connected: bool) -> Vec<u8> {
    use image::{Pixel, Rgba};
    if connected {
        for (x, y, pixel) in pixels.enumerate_pixels_mut() {
            let distance = (x as f32 - 25.5).hypot(y as f32 - 25.5);
            for (radius, rgb) in [(5.8, [0x09, 0x09, 0x0b]), (4.2, [0x34, 0xd3, 0x99])] {
                let coverage = (radius + 0.5 - distance).clamp(0.0, 1.0);
                let [r, g, b] = rgb;
                pixel.blend(&Rgba([r, g, b, (coverage * 255.0).round() as u8]));
            }
        }
    }
    pixels.into_raw()
}

pub fn color_image(png_bytes: &[u8], side: u32) -> eframe::egui::ColorImage {
    let side_usize = side as usize;
    image::load_from_memory(png_bytes)
        .map(|img| {
            let rgba = img
                .resize_exact(side, side, image::imageops::FilterType::Lanczos3)
                .to_rgba8();
            eframe::egui::ColorImage::from_rgba_unmultiplied([side_usize, side_usize], &rgba)
        })
        .unwrap_or_else(|_| {
            eframe::egui::ColorImage::filled(
                [side_usize, side_usize],
                eframe::egui::Color32::TRANSPARENT,
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_icon_marks_connected_with_an_emerald_dot_and_dark_rim() {
        let offline = tray_rgba(DEFAULT_PNG, false).unwrap();
        let online = tray_rgba(DEFAULT_PNG, true).unwrap();
        assert_eq!(online.len(), (TRAY_ICON_SIDE * TRAY_ICON_SIDE * 4) as usize);
        assert_ne!(offline, online);
        assert_eq!(&offline[..4], &online[..4]);
        let center = ((25 * TRAY_ICON_SIDE + 25) * 4) as usize;
        let [r, g, b, a] = online[center..center + 4].try_into().unwrap();
        assert!(g > r && g > b);
        assert_eq!([r, g, b, a], [0x34, 0xd3, 0x99, 0xff]);
        let rim = ((25 * TRAY_ICON_SIDE + 31) * 4) as usize;
        assert_ne!(&online[rim..rim + 4], &offline[rim..rim + 4]);
        assert!(tray_rgba(b"invalid image", true).is_none());
    }

    #[test]
    fn all_five_builtin_icons_decode_cleanly_with_mobius_default() {
        assert_eq!(AppIcon::default(), AppIcon::MobiusVortex);
        assert!(AppIcon::MobiusVortex.is_default());
        for icon in BUILTIN_ICONS {
            let bytes = icon.builtin_png().expect("builtin icon bytes");
            let img = image::load_from_memory(bytes).expect("decode builtin png");
            assert_eq!(img.width(), img.height());
            assert!(img.width() >= 256);
            assert!(!icon.label(Lang::Ru).is_empty());
            assert!(!icon.label(Lang::En).is_empty());
        }
    }

    #[test]
    fn custom_icon_normalizes_crops_persists_and_falls_back_safely() {
        let dir = tempfile::tempdir().unwrap();
        // Missing custom icon falls back cleanly to default Möbius Vortex
        assert_eq!(
            resolve_png(AppIcon::Custom, None, Some(dir.path())).as_ref(),
            DEFAULT_PNG
        );

        // Non-square valid PNG is center-cropped and resized to 256×256
        let src = image::RgbaImage::from_pixel(120, 60, image::Rgba([20, 220, 150, 255]));
        let mut raw = Vec::new();
        image::DynamicImage::ImageRgba8(src)
            .write_to(&mut Cursor::new(&mut raw), image::ImageFormat::Png)
            .unwrap();
        let normalized = normalize_custom_icon(&raw).unwrap();
        let decoded = image::load_from_memory(&normalized).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (256, 256));

        save_custom_icon(dir.path(), &normalized).unwrap();
        let loaded = load_custom_icon(Some(dir.path())).unwrap();
        assert_eq!(loaded, normalized);

        delete_custom_icon(dir.path()).unwrap();
        assert!(load_custom_icon(Some(dir.path())).is_none());

        // Tiny (<16px) and corrupt images are rejected
        let tiny = image::RgbaImage::from_pixel(8, 8, image::Rgba([255, 255, 255, 255]));
        let mut tiny_raw = Vec::new();
        image::DynamicImage::ImageRgba8(tiny)
            .write_to(&mut Cursor::new(&mut tiny_raw), image::ImageFormat::Png)
            .unwrap();
        assert_eq!(normalize_custom_icon(&tiny_raw), Err(Issue::File));
        assert_eq!(normalize_custom_icon(b"not-an-image"), Err(Issue::File));
    }
}
