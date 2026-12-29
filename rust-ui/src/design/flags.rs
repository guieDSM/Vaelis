//! Embedded, full-color place flags.
use std::{
    io::Cursor,
    sync::{Arc, OnceLock},
};

use eframe::egui::{self, Color32, Rect, Response, Sense, TextureHandle, Ui, pos2, vec2};

use super::tokens::Palette;
use crate::{i18n::Lang, server_label::FlagCode};

const PNG: &[u8] = include_bytes!("../../assets/flags/atlas.png");
const WIDTH: u32 = 264;
const HEIGHT: u32 = 416;
const COLUMNS: u32 = 6;
const CODES: [&str; 73] = [
    "EU", "FR", "DE", "NL", "PL", "GB", "NG", "RU", "ES", "CH", "AL", "US", "JP", "SG", "TR", "FI",
    "SE", "CA", "IN", "NO", "IT", "HK", "AE", "MD", "BR", "KZ", "LT", "EG", "LV", "EE", "BY", "UA",
    "GE", "AM", "AZ", "UZ", "AT", "BE", "BG", "CZ", "DK", "GR", "HU", "IE", "IL", "PT", "RO", "RS",
    "SK", "SI", "HR", "LU", "IS", "CY", "MT", "KR", "TW", "AU", "NZ", "TH", "VN", "ID", "MY", "PH",
    "MX", "AR", "CL", "CO", "ZA", "SA", "QA", "PK", "BD",
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlagTile {
    /// Canonical uppercase code, or None for the neutral tile.
    pub code: Option<&'static str>,
    pub uv: Rect,
}

fn tile(index: usize, code: Option<&'static str>) -> FlagTile {
    let index = index as u32;
    let x = (index % COLUMNS * 44 + 2) as f32;
    let y = (index / COLUMNS * 32 + 2) as f32;
    FlagTile {
        code,
        uv: Rect::from_min_max(
            pos2(x / WIDTH as f32, y / HEIGHT as f32),
            pos2((x + 40.) / WIDTH as f32, (y + 28.) / HEIGHT as f32),
        ),
    }
}

/// Looks up an ISO alpha-2 code or EU, ignoring ASCII case.
pub fn lookup(code: &str) -> Option<FlagTile> {
    CODES.iter().enumerate().find_map(|(index, &canonical)| {
        canonical
            .eq_ignore_ascii_case(code)
            .then(|| tile(index, Some(canonical)))
    })
}

pub fn lookup_flag(code: FlagCode) -> Option<FlagTile> {
    lookup(code.as_str())
}

/// Neutral artwork for callers that explicitly want an unlabeled placeholder.
pub fn neutral_tile() -> FlagTile {
    tile(CODES.len(), None)
}

fn decode_atlas(bytes: &[u8]) -> Option<egui::ColorImage> {
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(WIDTH);
    limits.max_image_height = Some(HEIGHT);
    limits.max_alloc = Some(2 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().ok()?;
    if image.width() != WIDTH || image.height() != HEIGHT {
        return None;
    }
    let rgba = image.into_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [WIDTH as usize, HEIGHT as usize],
        rgba.as_raw(),
    ))
}

fn atlas_texture(ctx: &egui::Context) -> Option<TextureHandle> {
    type Atlas = Arc<OnceLock<Option<TextureHandle>>>;
    let atlas = ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<Atlas>(egui::Id::new("design.flags.atlas"))
            .clone()
    });
    atlas
        .get_or_init(|| {
            let image = decode_atlas(PNG)?;
            Some(ctx.load_texture("design.flags.atlas", image, egui::TextureOptions::LINEAR))
        })
        .clone()
}

fn fallback_badge(code: &str) -> String {
    if code.len() == 2 && code.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        format!("[{}]", code.to_ascii_uppercase())
    } else {
        "[??]".to_owned()
    }
}

/// Pass the active theme's high_contrast setting as show_code.
pub fn draw_flag(ui: &mut Ui, code: FlagCode, lang: Lang, show_code: bool) -> Response {
    draw_flag_code(ui, code.as_str(), code.name(lang), show_code)
}

/// When show_code is true, the code and supplied localized name are visible.
pub fn draw_flag_code(ui: &mut Ui, code: &str, name: &str, show_code: bool) -> Response {
    ui.horizontal(|ui| {
        let Some(tile) = lookup(code) else {
            ui.label(fallback_badge(code));
            if show_code && !name.is_empty() {
                ui.label(name);
            }
            return;
        };

        let (rect, response) = ui.allocate_exact_size(vec2(20., 14.), Sense::hover());
        let canonical = tile.code.unwrap_or(code);
        let label = format!("{canonical} {name}");
        if ui.is_rect_visible(rect) {
            if let Some(texture) = atlas_texture(ui.ctx()) {
                ui.painter()
                    .image(texture.id(), rect, tile.uv, Color32::WHITE);
                ui.painter().rect_stroke(
                    rect,
                    0.,
                    egui::Stroke::new(0.75_f32, Palette::get(ui).outline),
                    egui::StrokeKind::Inside,
                );
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Image, ui.is_enabled(), &label)
                });
                response.on_hover_text(&label);
            } else {
                ui.label(fallback_badge(code));
                if show_code && !name.is_empty() {
                    ui.label(name);
                }
                return;
            }
        }
        if show_code {
            ui.label(label);
        }
    })
    .response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server_label::parse_server_label;

    #[test]
    fn all_places_have_disjoint_tiles() {
        let mut tiles = vec![neutral_tile().uv];
        // PLACES is private. Exercise every code in CODES through the public label parser.
        for code in CODES {
            let emoji: String = code
                .bytes()
                .filter_map(|byte| char::from_u32(0x1f1e6 + u32::from(byte - b'A')))
                .collect();
            let label = parse_server_label(&emoji, Lang::En);
            let flag = label
                .declared_country
                .or(label.declared_region)
                .expect(code);
            let tile = lookup_flag(flag).expect(code);
            assert_eq!(tile.code, Some(code));
            assert_eq!(lookup(&code.to_ascii_lowercase()), Some(tile));
            assert!(tile.uv.min.x >= 0. && tile.uv.min.y >= 0.);
            assert!(tile.uv.max.x <= 1. && tile.uv.max.y <= 1.);
            assert!(tiles.iter().all(|uv| !uv.intersects(tile.uv)), "{code}");
            tiles.push(tile.uv);
        }
        assert_eq!(tiles.len(), CODES.len() + 1);
    }

    #[test]
    fn embedded_atlas_decodes_within_budget() {
        assert!(PNG.len() < 512 * 1024);
        let image = decode_atlas(PNG).expect("embedded PNG");
        assert_eq!(image.size, [WIDTH as usize, HEIGHT as usize]);
        assert_eq!(image.pixels.len() * 4, (WIDTH * HEIGHT * 4) as usize);
        assert!(decode_atlas(&PNG[..PNG.len() / 2]).is_none());
    }

    #[test]
    fn unknown_code_uses_badge() {
        assert!(lookup("ZZ").is_none());
        assert_eq!(fallback_badge("ZZ"), "[ZZ]");
    }
}
