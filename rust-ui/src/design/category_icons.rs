//! Phosphor category icons with localized accessibility metadata.
use eframe::egui::{self, Response, Sense, Ui, Vec2};

use super::{
    icons::{self, Icon, IconStyle},
    themes::{ThemeRuntime, high_contrast_palette},
    tokens::{Palette, layout},
};
use crate::{i18n::Lang, server_label::CategoryIcon};

pub const fn icon_for_category(category: CategoryIcon) -> Icon {
    match category {
        CategoryIcon::Globe => Icon::CategoryGlobe,
        CategoryIcon::Bypass => Icon::CategoryBypass,
        CategoryIcon::Gaming => Icon::CategoryGaming,
        CategoryIcon::Video => Icon::CategoryVideo,
        CategoryIcon::Rocket => Icon::CategoryRocket,
        CategoryIcon::Bolt => Icon::CategoryBolt,
        CategoryIcon::Ai => Icon::CategoryAi,
    }
}

/// Renders the Phosphor icon for a server category with localized label metadata.
pub fn draw_category_icon(
    ui: &mut Ui,
    category: CategoryIcon,
    lang: Lang,
    surface: egui::Color32,
) -> Response {
    let name = icon_name(category, lang);
    let rt = ThemeRuntime::get(ui.ctx());
    let p = Palette::get(ui);
    let side = (layout::ICON * rt.scale).round();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
    if ui.is_rect_visible(rect) {
        let icon = icon_for_category(category);
        let style = IconStyle {
            secondary: p.tint,
            ..IconStyle::on_surface(&p, p.subtle, surface, high_contrast_palette(&p))
        };
        icons::paint(ui.painter(), rect, icon, style);
    }
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, ui.is_enabled(), name));
    response.on_hover_text(name)
}

fn icon_name(category: CategoryIcon, lang: Lang) -> &'static str {
    category.name(lang)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_category_has_a_distinct_vector_icon_and_a_name() {
        let mut seen = std::collections::HashSet::new();
        for category in [
            CategoryIcon::Globe,
            CategoryIcon::Bypass,
            CategoryIcon::Gaming,
            CategoryIcon::Video,
            CategoryIcon::Rocket,
            CategoryIcon::Bolt,
            CategoryIcon::Ai,
        ] {
            let icon = icon_for_category(category);
            assert!(seen.insert(icon.glyph()));
            assert!(!category.name(Lang::En).is_empty());
            assert!(!category.name(Lang::Ru).is_empty());
        }
    }
}
