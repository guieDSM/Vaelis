//! Wave 0 category glyphs from the bundled Phosphor Regular font.
use eframe::egui::{self, Response, RichText, Ui};
use egui_phosphor::regular;

use super::tokens::{icon_font, layout};
use crate::{i18n::Lang, server_label::CategoryIcon};

pub const fn icon_glyph(icon: CategoryIcon) -> &'static str {
    match icon {
        CategoryIcon::Globe => regular::GLOBE,
        CategoryIcon::Bypass => regular::ARROW_BEND_UP_RIGHT,
        CategoryIcon::Gaming => regular::GAME_CONTROLLER,
        CategoryIcon::Video => regular::VIDEO_CAMERA,
        CategoryIcon::Rocket => regular::ROCKET_LAUNCH,
        CategoryIcon::Bolt => regular::LIGHTNING,
        CategoryIcon::Ai => regular::BRAIN,
    }
}

/// Uses the localized category name for accessibility and as a visible fallback.
pub fn draw_category_icon(ui: &mut Ui, icon: CategoryIcon, lang: Lang) -> Response {
    let name = icon.name(lang);
    let glyph = icon_glyph(icon);
    let font = icon_font(layout::ICON);
    let available = ui.fonts_mut(|fonts| {
        fonts.definitions().families.contains_key(&font.family) && fonts.has_glyphs(&font, glyph)
    });
    if !available {
        return ui.label(name);
    }
    let response = ui.label(RichText::new(glyph).font(font));
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, ui.is_enabled(), name));
    response.on_hover_text(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_category_has_a_distinct_glyph_and_a_name() {
        let mut glyphs = std::collections::HashSet::new();
        for icon in [
            CategoryIcon::Globe,
            CategoryIcon::Bypass,
            CategoryIcon::Gaming,
            CategoryIcon::Video,
            CategoryIcon::Rocket,
            CategoryIcon::Bolt,
            CategoryIcon::Ai,
        ] {
            let glyph = icon_glyph(icon);
            assert_eq!(glyph.chars().count(), 1);
            assert!(glyphs.insert(glyph));
            assert!(!icon.name(Lang::En).is_empty());
            assert!(!icon.name(Lang::Ru).is_empty());
        }
    }
}
