//! Appearance gallery, customization controls, live custom theme editor
//! with WCAG 2.1 contrast indicators, and Agents / MCP configuration panel.
use super::*;
use crate::design::{
    icons::{self, Icon, IconStyle},
    themes::{
        self, ACCENT_SWATCHES, BUILTIN_THEMES, BaseMode, CUSTOM_PREFIX, CornerStyle,
        CustomThemeFile, Density, SYSTEM_PRESET, ThemeColors, ThemeRuntime, high_contrast_palette,
    },
};
use std::{io::Read, path::Path};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(in crate::app) enum McpAccessMode {
    ReadOnly,
    #[default]
    Themes,
    Full,
}

impl McpAccessMode {
    pub const fn cli_value(self) -> &'static str {
        match self {
            Self::ReadOnly => "read-only",
            Self::Themes => "themes",
            Self::Full => "full",
        }
    }

    pub const fn label(self, l: Lang) -> &'static str {
        match self {
            Self::ReadOnly => l.t("Только чтение", "Read-only"),
            Self::Themes => l.t("Диагностика и темы", "Diagnostics & themes"),
            Self::Full => l.t("Полный доступ", "Full access"),
        }
    }

    pub const fn summary(self, l: Lang) -> &'static str {
        match self {
            Self::ReadOnly => l.t(
                "Только чтение диагностики, правил маршрутизации и статистики.",
                "Read-only access to diagnostics, routing explanations, and statistics.",
            ),
            Self::Themes => l.t(
                "Диагностика и настройка оформления приложения.",
                "Diagnostics and app appearance settings.",
            ),
            Self::Full => l.t(
                "Полный доступ: диагностика, темы, настройки ядра, исключения и подключение.",
                "Full access: diagnostics, themes, core settings, exceptions, and connection control.",
            ),
        }
    }
}

pub(in crate::app) struct AccentDraft {
    current: Color32,
    hsva: egui::ecolor::Hsva,
    hex: String,
    error: Option<Issue>,
}

impl AccentDraft {
    fn new(current: Color32) -> Self {
        Self {
            current,
            hsva: current.into(),
            hex: themes::format_hex_color(current),
            error: None,
        }
    }

    fn set_hex(&mut self, hex: String) -> bool {
        self.hex = hex;
        let Some(color) = themes::parse_hex_color(self.hex.trim()) else {
            return false;
        };
        let mut next = egui::ecolor::Hsva::from(color);
        if next.s == 0. || next.v == 0. {
            next.h = self.hsva.h;
        }
        self.hsva = next;
        self.error = None;
        true
    }
}

fn accent_circles(ui: &mut Ui, l: Lang, current: Color32) -> Option<String> {
    let p = Palette::get(ui);
    let mut choice = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(5., 4.);
        for (hex, ru, en) in ACCENT_SWATCHES {
            let Some(color) = themes::parse_hex_color(hex) else {
                continue;
            };
            let (rect, r) = ui.allocate_exact_size(Vec2::splat(26.), Sense::click());
            ui.painter().circle_filled(rect.center(), 9., color);
            let selected = color == current;
            if selected || r.hovered() || r.has_focus() {
                ui.painter().circle_stroke(
                    rect.center(),
                    12.,
                    Stroke::new(1.5_f32, if selected { p.text } else { p.outline }),
                );
            }
            r.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::RadioButton,
                    true,
                    selected,
                    l.t(ru, en),
                )
            });
            if r.on_hover_text(l.t(ru, en)).clicked() {
                choice = Some(hex.to_owned());
            }
        }
    });
    choice
}

fn hex_width(ui: &Ui) -> f32 {
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let sample = ["#FFFFFF", "#5b53c4", "#WWWWWW"]
        .into_iter()
        .map(|s| c::text_width(ui, s, font.clone()))
        .fold(0.0_f32, f32::max);
    sample + ui.spacing().button_padding.x * 2. + 24.
}

#[derive(Default)]
pub(in crate::app) struct ThemeEditor {
    pub theme: Option<CustomThemeFile>,
    pub(in crate::app) previous_runtime: Option<(tokens::Appearance, ThemeRuntime, bool)>,
    pub editing_existing: bool,
    pub(in crate::app) accent: Option<AccentDraft>,
    pub mcp_mode: McpAccessMode,
    pub color_inputs: std::collections::BTreeMap<&'static str, String>,
    pub error: Option<String>,
}

impl ThemeEditor {
    pub fn open_from(&mut self, theme: CustomThemeFile, existing: bool) {
        self.color_inputs.clear();
        let p = theme.palette();
        for (key, c) in key_colors(p) {
            self.color_inputs.insert(key, themes::format_hex_color(c));
        }
        self.theme = Some(theme);
        self.editing_existing = existing;
        self.error = None;
    }
}

fn key_colors(p: Palette) -> [(&'static str, Color32); 13] {
    [
        ("canvas", p.canvas),
        ("rail", p.rail),
        ("panel", p.panel),
        ("field", p.field),
        ("text", p.text),
        ("subtle", p.subtle),
        ("primary", p.primary),
        ("tint", p.tint),
        ("positive", p.positive),
        ("warning", p.warning),
        ("error", p.error),
        ("line", p.line),
        ("outline", p.outline),
    ]
}

fn set_color_field(colors: &mut ThemeColors, key: &str, hex: String) {
    let slot = match key {
        "canvas" => &mut colors.canvas,
        "rail" => &mut colors.rail,
        "panel" => &mut colors.panel,
        "field" => &mut colors.field,
        "text" => &mut colors.text,
        "subtle" => &mut colors.subtle,
        "primary" => &mut colors.primary,
        "tint" => &mut colors.tint,
        "positive" => &mut colors.positive,
        "warning" => &mut colors.warning,
        "error" => &mut colors.error,
        "line" => &mut colors.line,
        "outline" => &mut colors.outline,
        _ => return,
    };
    *slot = Some(hex);
}

fn color_label(l: Lang, key: &str) -> &'static str {
    match key {
        "canvas" => l.t("Фон окна", "Canvas"),
        "rail" => l.t("Боковая панель", "Sidebar"),
        "panel" => l.t("Карточки", "Panel"),
        "field" => l.t("Поля ввода", "Field"),
        "text" => l.t("Основной текст", "Primary text"),
        "subtle" => l.t("Вторичный текст", "Secondary text"),
        "primary" => l.t("Основная кнопка", "Primary button"),
        "tint" => l.t("Акцент и ссылки", "Accent & links"),
        "positive" => l.t("Успех / онлайн", "Positive"),
        "warning" => l.t("Предупреждение", "Warning"),
        "error" => l.t("Ошибка", "Error"),
        "line" => l.t("Разделители", "Divider"),
        "outline" => l.t("Контур", "Outline"),
        _ => "",
    }
}

fn gallery_card(ui: &mut Ui, size: egui::Vec2, name: &str, active: bool) -> (Rect, egui::Response) {
    let rt = ThemeRuntime::get(ui.ctx());
    let cur = Palette::get(ui);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    r.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, active, name)
    });
    let border = if active {
        Stroke::new(2.0_f32, cur.tint)
    } else if r.hovered() {
        Stroke::new(1.5_f32, cur.outline)
    } else {
        Stroke::new(1.0_f32, cur.line)
    };
    let bg = if active {
        cur.selected
    } else if r.hovered() {
        cur.hovered
    } else {
        cur.field
    };
    let painter = ui.painter();
    painter.rect_filled(rect, rt.group_radius, bg);
    painter.rect_stroke(rect, rt.group_radius, border, egui::StrokeKind::Inside);
    (rect, r.on_hover_cursor(egui::CursorIcon::PointingHand))
}

fn gallery_check(painter: &egui::Painter, center: egui::Pos2, p: Palette) {
    painter.circle_filled(center, 7., p.primary);
    icons::paint(
        painter,
        Rect::from_center_size(center, Vec2::splat(10.)),
        Icon::Check,
        IconStyle {
            active: true,
            high_contrast: high_contrast_palette(&p),
            ..IconStyle::new(p.on_primary)
        },
    );
}

fn theme_card(
    ui: &mut Ui,
    width: f32,
    name: &str,
    badge: Option<&str>,
    palette: Palette,
    active: bool,
) -> egui::Response {
    let rt = ThemeRuntime::get(ui.ctx());
    let cur = Palette::get(ui);
    let size = badge
        .map(|tag| c::badge_size(ui, tag, rt.scale))
        .unwrap_or_default();
    let stack = badge.is_some() && width - size.x - 26. < 72. * rt.scale;
    let title_height = ui
        .painter()
        .layout_no_wrap(name.into(), medium(rt.caption_size), cur.text)
        .size()
        .y
        .ceil()
        + 4.;
    let footer = if stack {
        title_height + size.y + 4.
    } else {
        title_height.max(size.y)
    };
    let (rect, r) = gallery_card(ui, vec2(width, (70. + footer).max(96.)), name, active);
    let painter = ui.painter();

    // Mini window preview swatch inside the card.
    let preview = Rect::from_min_max(
        rect.min + vec2(8., 8.),
        pos2(rect.right() - 8., rect.top() + 58.),
    );
    let inner_r = rt.radius.min(6);
    painter.rect_filled(preview, inner_r, palette.canvas);
    let rail = Rect::from_min_max(
        preview.min,
        pos2(preview.left() + preview.width() * 0.25, preview.bottom()),
    );
    painter.rect_filled(
        rail,
        egui::CornerRadius {
            nw: inner_r,
            sw: inner_r,
            ne: 0,
            se: 0,
        },
        palette.rail,
    );
    // Sidebar lines
    for i in 0..3 {
        let y = rail.top() + 10. + i as f32 * 9.;
        painter.rect_filled(
            Rect::from_min_size(pos2(rail.left() + 6., y), vec2(rail.width() - 12., 4.)),
            2,
            if i == 0 {
                palette.tint
            } else {
                palette.outline
            },
        );
    }
    // Panel card & primary pill & positive dot
    let panel = Rect::from_min_max(
        pos2(rail.right() + 7., preview.top() + 8.),
        pos2(preview.right() - 7., preview.bottom() - 8.),
    );
    painter.rect_filled(panel, 4, palette.panel);
    painter.rect_filled(
        Rect::from_min_size(
            pos2(panel.left() + 6., panel.top() + 6.),
            vec2(panel.width() * 0.55, 5.),
        ),
        2,
        palette.text,
    );
    painter.rect_filled(
        Rect::from_min_size(
            pos2(panel.left() + 6., panel.top() + 16.),
            vec2(panel.width() * 0.38, 4.),
        ),
        2,
        palette.subtle,
    );
    painter.circle_filled(
        pos2(panel.right() - 9., panel.top() + 9.),
        3.5,
        palette.positive,
    );
    let pill = Rect::from_min_size(
        pos2(panel.left() + 6., panel.bottom() - 12.),
        vec2(panel.width() * 0.44, 7.),
    );
    painter.rect_filled(pill, 3, palette.primary);
    painter.rect_stroke(
        preview,
        inner_r,
        Stroke::new(1_f32, palette.line),
        egui::StrokeKind::Inside,
    );

    if active {
        gallery_check(
            painter,
            pos2(preview.right() - 10., preview.bottom() - 10.),
            cur,
        );
    }

    let top = preview.bottom() + 5.;
    let bottom = rect.bottom() - 6.;
    let badge_center = pos2(
        rect.right() - 8. - size.x / 2.,
        if stack {
            bottom - size.y / 2.
        } else {
            (top + bottom) / 2.
        },
    );
    let tag_rect = Rect::from_center_size(badge_center, size);
    let label_rect = Rect::from_min_max(
        pos2(rect.left() + 10., top),
        pos2(
            if badge.is_some() && !stack {
                tag_rect.left() - 8.
            } else {
                rect.right() - 10.
            },
            if stack { tag_rect.top() - 4. } else { bottom },
        ),
    );
    let cut = c::clipped(
        ui,
        label_rect,
        name,
        medium(rt.caption_size),
        if active { cur.tint } else { cur.text },
        Align::LEFT,
    );
    if let Some(tag) = badge {
        painter.rect_filled(tag_rect, 4, cur.positive_bg);
        painter.text(
            tag_rect.center(),
            Align2::CENTER_CENTER,
            tag,
            medium(10.5 * rt.scale),
            cur.positive,
        );
    }
    if cut { r.on_hover_text(name) } else { r }
}

fn app_icon_card(
    ui: &mut Ui,
    width: f32,
    choice: AppIcon,
    thumb: Option<egui::TextureId>,
    l: Lang,
    active: bool,
) -> egui::Response {
    let rt = ThemeRuntime::get(ui.ctx());
    let p = Palette::get(ui);
    let title_h = (rt.caption_size * 1.5).ceil();
    let badge_size = c::badge_size(ui, l.t("По умолч.", "Default"), rt.scale);
    let (rect, response) = gallery_card(
        ui,
        vec2(width, 66. + title_h + badge_size.y),
        choice.label(l),
        active,
    );
    let painter = ui.painter();
    let preview = Rect::from_center_size(pos2(rect.center().x, rect.top() + 32.), vec2(44., 44.));
    if let Some(thumb) = thumb {
        painter.image(
            thumb,
            preview,
            Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
            Color32::WHITE,
        );
    } else {
        painter.rect_filled(preview, rt.radius, p.panel);
        painter.rect_stroke(
            preview,
            rt.radius,
            Stroke::new(1_f32, p.outline),
            egui::StrokeKind::Inside,
        );
        icons::paint(
            painter,
            Rect::from_center_size(preview.center(), Vec2::splat(22.)),
            Icon::Image,
            IconStyle {
                high_contrast: high_contrast_palette(&p),
                ..IconStyle::new(p.tint)
            },
        );
    }
    if active {
        gallery_check(painter, rect.right_top() + vec2(-12., 12.), p);
    }

    let label_rect = Rect::from_min_max(
        pos2(rect.left() + 5., preview.bottom() + 3.),
        pos2(rect.right() - 5., preview.bottom() + 3. + title_h),
    );
    let clipped = c::clipped(
        ui,
        label_rect,
        choice.label(l),
        medium(rt.caption_size),
        if active { p.tint } else { p.text },
        Align::Center,
    );
    if choice.is_default() {
        let badge = painter.layout_no_wrap(
            l.t("По умолч.", "Default").into(),
            medium(10.5 * rt.scale),
            p.subtle,
        );
        let badge_rect = Rect::from_center_size(
            pos2(rect.center().x, rect.bottom() - 4. - badge_size.y / 2.),
            badge_size,
        );
        painter.rect_filled(badge_rect, 4, p.panel);
        painter.galley(badge_rect.center() - badge.size() / 2., badge, p.subtle);
    }
    if clipped {
        response.on_hover_text(choice.label(l))
    } else {
        response
    }
}

fn contrast_badge(ui: &mut Ui, label: &str, ratio: f64) {
    let p = Palette::get(ui);
    let (grade, fg, bg) = if ratio >= 7.0 {
        ("AAA", p.positive, p.positive_bg)
    } else if ratio >= 4.5 {
        ("AA", p.tint, p.selected)
    } else {
        ("LOW", p.error, p.panel)
    };
    egui::Frame::new()
        .fill(bg)
        .corner_radius(6)
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.label(
                RichText::new(format!("{label}: {ratio:.1}:1 ({grade})"))
                    .size(11.5 * ThemeRuntime::get(ui.ctx()).scale)
                    .color(fg),
            );
        });
}

// Capture the file that will actually be replaced, which can differ from the
// in-memory theme between watcher polls.
fn theme_file_backup(dir: &Path, path: &Path) -> Checked<Option<Vec<u8>>> {
    match std::fs::symlink_metadata(dir) {
        Ok(meta) if meta.is_dir() && !files::is_reparse(&meta) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        _ => return Err(Issue::Storage),
    }
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() && !files::is_reparse(&meta) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        _ => return Err(Issue::Storage),
    }
    let file = files::open_regular_nofollow(path).map_err(|_| Issue::Storage)?;
    let meta = file.metadata().map_err(|_| Issue::Storage)?;
    if !meta.is_file() || files::is_reparse(&meta) || meta.len() > themes::MAX_THEME_BYTES {
        return Err(Issue::Storage);
    }
    let mut bytes = Vec::new();
    file.take(themes::MAX_THEME_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Issue::Storage)?;
    if bytes.len() as u64 > themes::MAX_THEME_BYTES {
        return Err(Issue::Storage);
    }
    Ok(Some(bytes))
}

impl App {
    fn app_icon_settings(&mut self, ui: &mut Ui) {
        let l = self.prefs.lang;
        let section = ui.scope(|ui| {
            header(ui, l.t("Иконка приложения", "App icon"));
            c::surface(ui, |ui| {
                let gap = 8.;
                ui.spacing_mut().item_spacing = vec2(gap, gap);
                let minimum = c::badge_size(
                    ui,
                    l.t("По умолч.", "Default"),
                    ThemeRuntime::get(ui.ctx()).scale,
                )
                .x + 14.;
                let cols =
                    (((ui.available_width() + gap) / (minimum + gap)).floor() as usize).clamp(1, 3);
                let width = ((ui.available_width() + gap) / cols as f32 - gap).floor();
                let active = if self.applied_icon == AppIcon::Custom && self.custom_icon.is_none() {
                    AppIcon::MobiusVortex
                } else {
                    self.applied_icon
                };
                let mut cards = BUILTIN_ICONS
                    .into_iter()
                    .zip(self.icon_thumbs.each_ref().map(|thumb| Some(thumb.id())))
                    .chain([(
                        AppIcon::Custom,
                        self.custom_icon_thumb.as_ref().map(egui::TextureHandle::id),
                    )]);
                let mut selected = None;
                for _ in 0..6usize.div_ceil(cols) {
                    ui.horizontal(|ui| {
                        for (choice, thumb) in cards.by_ref().take(cols) {
                            if app_icon_card(ui, width, choice, thumb, l, choice == active)
                                .clicked()
                            {
                                selected = Some(choice);
                            }
                        }
                    });
                }
                if let Some(choice) = selected {
                    if choice == AppIcon::Custom && self.custom_icon.is_none() {
                        self.file(ui.ctx(), FileJob::Read(None, Destination::AppIcon));
                    } else {
                        self.select_app_icon(ui.ctx(), choice);
                    }
                }

                ui.horizontal_wrapped(|ui| {
                    if c::plain(
                        ui,
                        l.t("Выбрать файл…", "Choose image…"),
                        Some(Icon::FileAdd),
                    )
                    .clicked()
                    {
                        self.file(ui.ctx(), FileJob::Read(None, Destination::AppIcon));
                    }
                    if self.custom_icon.is_some()
                        && c::plain(ui, l.t("Удалить свою", "Remove custom"), Some(Icon::Trash))
                            .clicked()
                    {
                        self.reset_custom_icon(ui.ctx());
                    }
                    if !self.prefs.app_icon.is_default()
                        && c::plain(ui, l.t("По умолчанию", "Default"), Some(Icon::Reset)).clicked()
                    {
                        self.select_app_icon(ui.ctx(), AppIcon::MobiusVortex);
                    }
                });
                c::caption(
                    ui,
                    l.t(
                        "PNG или JPG. Обрезка и масштабирование до 256×256.",
                        "PNG or JPG. Cropped and resized to 256×256.",
                    ),
                );
            });
        });
        if std::mem::take(&mut self.settings.scroll_to_app_icon) {
            section.response.scroll_to_me(Some(Align::Center));
        }
    }

    pub(super) fn appearance_settings(&mut self, ui: &mut Ui) {
        let l = self.prefs.lang;
        let rt = ThemeRuntime::get(ui.ctx());
        let is_dark = ui.visuals().dark_mode;

        header(ui, l.t("Темы оформления", "Themes"));
        let avail = ui.available_width();
        let gap = 10.;
        let minimum = (156. * rt.scale).max(150.);
        let cols = (((avail + gap) / (minimum + gap)).floor() as usize).clamp(1, 3);
        let card_w = ((avail + gap) / cols as f32 - gap).floor();

        // System card + 14 curated built-in themes.
        let mut selected_preset: Option<String> = None;
        let system_palette = if is_dark {
            Palette::DARK
        } else {
            Palette::LIGHT
        };
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        let mut cards: Vec<(String, String, Option<&'static str>, Palette)> =
            Vec::with_capacity(1 + BUILTIN_THEMES.len() + self.custom_themes.len());
        cards.push((
            SYSTEM_PRESET.into(),
            l.t("Системная", "System").into(),
            Some(if is_dark {
                l.t("ТЁМНАЯ", "DARK")
            } else {
                l.t("СВЕТЛАЯ", "LIGHT")
            }),
            system_palette,
        ));
        for t in &BUILTIN_THEMES {
            cards.push((
                t.id.into(),
                t.name(l).into(),
                t.high_contrast.then_some("AAA"),
                t.palette,
            ));
        }
        for ct in &self.custom_themes {
            cards.push((
                ct.preset_key(),
                ct.display_name(l).into(),
                Some("JSON"),
                ct.palette(),
            ));
        }
        for row in cards.chunks(cols) {
            ui.horizontal(|ui| {
                for (id, name, badge, pal) in row {
                    let active = self.prefs.theme_preset == *id;
                    if theme_card(ui, card_w, name, *badge, *pal, active).clicked() {
                        selected_preset = Some(id.clone());
                    }
                }
            });
        }
        if let Some(preset) = selected_preset {
            self.cancel_theme_editor(ui.ctx());
            let previous = self.prefs.clone();
            self.prefs.theme_preset = preset;
            themes::sync_appearance_base(&mut self.prefs, &self.custom_themes);
            self.save_appearance(ui.ctx(), previous);
        }

        ui.spacing_mut().item_spacing = vec2(rt.item_gap[0], rt.item_gap[1]);
        self.app_icon_settings(ui);
        header(ui, l.t("Кастомизация", "Customization"));
        c::surface(ui, |ui| {
            self.accent_picker(ui);
            c::rule(ui);
            let mut density = self.prefs.density;
            options(
                ui,
                l.t("Плотность", "Density"),
                &mut density,
                &[
                    (Density::Compact, Density::Compact.label(l)),
                    (Density::Standard, Density::Standard.label(l)),
                    (Density::Comfortable, Density::Comfortable.label(l)),
                ],
            );
            if density != self.prefs.density {
                let previous = self.prefs.clone();
                self.prefs.density = density;
                self.save_appearance(ui.ctx(), previous);
            }
            c::rule(ui);
            let mut scale = self.prefs.font_scale;
            ui.horizontal_wrapped(|ui| {
                ui.label(l.t("Масштаб шрифта", "Font scale"));

                ui.add(egui::Slider::new(&mut scale, 85..=130).suffix("%"));
                for preset in [120u16, 110, 100, 90] {
                    c::choice(ui, &mut scale, preset, &format!("{preset}%"));
                }
            });
            if scale != self.prefs.font_scale {
                let previous = self.prefs.clone();
                self.prefs.font_scale = scale;
                self.save_appearance(ui.ctx(), previous);
            }
            c::rule(ui);
            let mut corners = self.prefs.corner_style;
            options(
                ui,
                l.t("Скругление углов", "Corner style"),
                &mut corners,
                &[
                    (CornerStyle::Sharp, CornerStyle::Sharp.label(l)),
                    (CornerStyle::Apple, CornerStyle::Apple.label(l)),
                    (CornerStyle::Soft, CornerStyle::Soft.label(l)),
                ],
            );
            if corners != self.prefs.corner_style {
                let previous = self.prefs.clone();
                self.prefs.corner_style = corners;
                self.save_appearance(ui.ctx(), previous);
            }
            c::rule(ui);
            let mut compact_sidebar = self.prefs.compact_sidebar;
            if c::switch_line(
                ui,
                l.t("Узкая боковая панель", "Compact sidebar"),
                &mut compact_sidebar,
            ) {
                let previous = self.prefs.clone();
                self.prefs.compact_sidebar = compact_sidebar;
                self.save_appearance(ui.ctx(), previous);
            }
            c::rule(ui);
            let mut show_speed_graph = self.prefs.show_speed_graph;
            if c::switch_line(
                ui,
                l.t("График скорости на главной", "Show speed graph on Home"),
                &mut show_speed_graph,
            ) {
                let previous = self.prefs.clone();
                self.prefs.show_speed_graph = show_speed_graph;
                self.save_appearance(ui.ctx(), previous);
            }
            c::rule(ui);
            let mut reduce_motion = self.prefs.reduce_motion;
            if c::switch_line(
                ui,
                l.t("Уменьшить движение", "Reduce motion"),
                &mut reduce_motion,
            ) {
                let previous = self.prefs.clone();
                self.prefs.reduce_motion = reduce_motion;
                self.save_appearance(ui.ctx(), previous);
            }
        });

        header(ui, l.t("Пользовательские темы", "Custom themes"));
        c::surface(ui, |ui| {
            let active_custom = self
                .prefs
                .theme_preset
                .strip_prefix(CUSTOM_PREFIX)
                .and_then(|id| self.custom_themes.iter().find(|t| t.id == id))
                .cloned();
            ui.horizontal_wrapped(|ui| {
                if c::primary(
                    ui,
                    l.t("Создать копию и настроить", "Duplicate & customize"),
                    Some(Icon::Brush),
                )
                .clicked()
                {
                    self.cancel_theme_editor(ui.ctx());
                    let is_dark = ui.ctx().style().visuals.dark_mode;
                    let active_pal = ThemeRuntime::get(ui.ctx()).active_palette(is_dark);
                    let base = if is_dark {
                        BaseMode::Dark
                    } else {
                        BaseMode::Light
                    };
                    let new_id = themes::next_custom_id("my-theme", &self.custom_themes);
                    let draft = CustomThemeFile::from_palette(
                        new_id,
                        "My Theme".into(),
                        Some("Моя тема".into()),
                        base,
                        active_pal,
                        &self.prefs,
                    );
                    self.settings.theme_editor.open_from(draft, false);
                }
                if let Some(ct) = active_custom.clone() {
                    if c::plain(ui, l.edit(), Some(Icon::Edit)).clicked() {
                        self.cancel_theme_editor(ui.ctx());
                        self.settings.theme_editor.open_from(ct.clone(), true);
                    }
                    if c::plain(
                        ui,
                        l.t("Экспорт JSON", "Export JSON"),
                        Some(Icon::FileDownload),
                    )
                    .clicked()
                        && let Ok(json) = ct.to_json_pretty()
                    {
                        self.file(
                            ui.ctx(),
                            FileJob::Save {
                                data: dto::Secret(json),
                                filename: "custom-theme.json",
                            },
                        );
                    }
                    if c::button(ui, l.delete(), Some(Icon::Trash), c::Kind::Destructive).clicked()
                    {
                        self.delete_theme(ui.ctx(), &ct);
                    }
                }
                if c::plain(ui, l.t("Импорт JSON", "Import JSON"), Some(Icon::FileAdd)).clicked()
                {
                    self.file(ui.ctx(), FileJob::Read(None, Destination::Theme));
                }
                if let Some(dir) = self.themes_dir()
                    && c::plain(
                        ui,
                        l.t("Открыть папку", "Open folder"),
                        Some(Icon::FolderOpen),
                    )
                    .clicked()
                {
                    let _ = std::fs::create_dir_all(&dir);
                    if !crate::platform::open_directory(&dir) {
                        self.report(Issue::File);
                    }
                }
            });
            if let Some(dir) = self.themes_dir() {
                c::caption(ui, dir.to_string_lossy().into_owned());
            } else {
                c::caption(
                    ui,
                    l.t(
                        "С параметром --no-save изменения действуют до закрытия приложения.",
                        "With --no-save, changes apply until you close the app.",
                    ),
                );
            }
        });

        self.render_theme_editor(ui);
    }

    fn render_theme_editor(&mut self, ui: &mut Ui) {
        let l = self.prefs.lang;
        let Some(mut draft) = self.settings.theme_editor.theme.take() else {
            return;
        };
        let mut keep_open = true;
        let mut live_changed = false;
        let mut save_clicked = false;

        ui.add_space(8.);
        c::section(ui, l.t("Редактор темы", "Theme editor"));
        c::surface(ui, |ui| {
            ui.columns(2, |cols| {
                if !self.settings.theme_editor.editing_existing {
                    c::input(
                        &mut cols[0],
                        "ID (a-z, 0-9, -, _)",
                        &mut draft.id,
                        "my-theme",
                    );
                } else {
                    c::field_label(&mut cols[0], "ID");
                    c::secondary(&mut cols[0], &draft.id);
                }
                let mut base = draft.base;
                options(
                    &mut cols[1],
                    l.t("База", "Base"),
                    &mut base,
                    &[
                        (BaseMode::Light, l.t("Светлая", "Light")),
                        (BaseMode::Dark, l.t("Тёмная", "Dark")),
                    ],
                );
                if base != draft.base {
                    draft.base = base;
                    live_changed = true;
                }
            });
            ui.columns(2, |cols| {
                c::input(
                    &mut cols[0],
                    l.t("Название (EN)", "Name (EN)"),
                    &mut draft.name,
                    "My Theme",
                );
                let mut ru = draft.name_ru.clone().unwrap_or_default();
                c::input(
                    &mut cols[1],
                    l.t("Название (RU)", "Name (RU)"),
                    &mut ru,
                    "Моя тема",
                );
                draft.name_ru = (!ru.trim().is_empty()).then_some(ru);
            });

            c::rule(ui);
            let preview_p = draft.palette();
            ui.horizontal_wrapped(|ui| {
                contrast_badge(
                    ui,
                    l.t("Текст/фон", "Text/bg"),
                    themes::contrast(preview_p.text, preview_p.canvas),
                );
                contrast_badge(
                    ui,
                    l.t("Вторич./панель", "Subtle/panel"),
                    themes::contrast(preview_p.subtle, preview_p.panel),
                );
                contrast_badge(
                    ui,
                    l.t("Кнопка", "Button"),
                    themes::contrast(preview_p.on_primary, preview_p.primary),
                );
                contrast_badge(
                    ui,
                    l.t("Мин. WCAG", "Min WCAG"),
                    themes::min_text_contrast(&preview_p),
                );
            });
            c::rule(ui);

            let keys = key_colors(preview_p);
            let columns = if ui.available_width()
                >= 2. * (hex_width(ui) + 165. * ThemeRuntime::get(ui.ctx()).scale)
            {
                2
            } else {
                1
            };
            for pair in keys.chunks(columns) {
                ui.columns(columns, |cols| {
                    for (col, (key, cur_color)) in cols.iter_mut().zip(pair.iter()) {
                        col.horizontal(|ui| {
                            let mut rgb = [cur_color.r(), cur_color.g(), cur_color.b()];
                            if ui.color_edit_button_srgb(&mut rgb).changed() {
                                let hex = themes::format_hex_color(Color32::from_rgb(
                                    rgb[0], rgb[1], rgb[2],
                                ));
                                set_color_field(&mut draft.colors, key, hex.clone());
                                self.settings.theme_editor.color_inputs.insert(key, hex);
                                live_changed = true;
                            }
                            let entry = self
                                .settings
                                .theme_editor
                                .color_inputs
                                .entry(key)
                                .or_insert_with(|| themes::format_hex_color(*cur_color));
                            let resp = ui.add(
                                egui::TextEdit::singleline(entry)
                                    .font(egui::TextStyle::Monospace)
                                    .desired_width(hex_width(ui))
                                    .char_limit(7),
                            );
                            if resp.changed() && themes::parse_hex_color(entry.trim()).is_some() {
                                set_color_field(
                                    &mut draft.colors,
                                    key,
                                    entry.trim().to_ascii_lowercase(),
                                );
                                live_changed = true;
                            }
                            ui.label(color_label(l, key));
                        });
                    }
                });
            }

            c::rule(ui);
            c::line(ui, 36., |ui| {
                c::trailing(ui, |ui| {
                    if c::primary(ui, l.t("Сохранить тему", "Save theme"), Some(Icon::Check))
                        .clicked()
                    {
                        save_clicked = true;
                    }
                    if c::quiet(ui, l.cancel()).clicked() {
                        keep_open = false;
                    }
                });
            });
        });

        if !keep_open {
            self.cancel_theme_editor(ui.ctx());
        } else {
            if live_changed && !save_clicked {
                self.preview_theme(ui.ctx(), &draft);
            }
            self.settings.theme_editor.theme = Some(draft);
            if save_clicked {
                self.save_theme_draft(ui.ctx());
            }
        }
    }

    fn open_accent(&mut self, ctx: &Context) {
        self.cancel_theme_editor(ctx);
        let current = ThemeRuntime::get(ctx)
            .active_palette(ctx.style().visuals.dark_mode)
            .primary;
        self.settings.theme_editor.accent = Some(AccentDraft::new(current));
    }

    fn preview_accent(&mut self, ctx: &Context) {
        let Some(draft) = self.settings.theme_editor.accent.as_ref() else {
            return;
        };
        let mut prefs = self.prefs.clone();
        prefs.accent_override = Some(themes::format_hex_color(draft.hsva.into()));
        let (light, dark, forced) = themes::resolve_theme_pair(&prefs, &self.custom_themes);
        self.settings.theme_editor.previous_runtime.get_or_insert((
            prefs.theme,
            ThemeRuntime::get(ctx),
            prefs.reduce_motion,
        ));
        let rt = ThemeRuntime::from_parts(
            light,
            dark,
            forced,
            prefs.density,
            prefs.corner_style,
            prefs.font_scale,
        );
        tokens::install_runtime(ctx, prefs.theme, rt, prefs.reduce_motion);
    }

    fn commit_accent(&mut self, ctx: &Context, reset: bool) {
        let value = if reset {
            None
        } else {
            let Some(color) = self
                .settings
                .theme_editor
                .accent
                .as_ref()
                .and_then(|d| themes::parse_hex_color(d.hex.trim()))
            else {
                return;
            };
            Some(themes::format_hex_color(color))
        };
        let previous = self.prefs.clone();
        self.prefs.accent_override = value;
        if !self.save_appearance(ctx, previous)
            && let Some(draft) = self.settings.theme_editor.accent.as_mut()
        {
            draft.error = self.store.issue.or(Some(Issue::Storage));
        }
    }

    fn accent_picker(&mut self, ui: &mut Ui) {
        use egui::color_picker::{Alpha, color_picker_hsva_2d};
        let l = self.prefs.lang;
        let p = Palette::get(ui);
        let mut reset = false;
        let anchor = ui
            .horizontal_wrapped(|ui| {
                ui.label(l.t("Акцентный цвет", "Accent color"));
                let label = l.t("Выбрать цвет", "Choose color");
                let (rect, swatch) = ui.allocate_exact_size(Vec2::splat(34.), Sense::click());
                ui.painter().rect_filled(rect, 7, p.primary);
                c::focus(ui, &swatch, 7);
                swatch.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label)
                });
                let button = c::plain(ui, label, None);
                if self.prefs.accent_override.is_some() {
                    reset = c::quiet(ui, l.t("Сброс", "Reset")).clicked();
                }
                swatch.union(button)
            })
            .inner;
        let preset = accent_circles(ui, l, p.primary);
        if reset {
            self.commit_accent(ui.ctx(), true);
            return;
        }
        if anchor.clicked() || preset.is_some() {
            if self.settings.theme_editor.accent.is_none() {
                self.open_accent(ui.ctx());
            } else if anchor.clicked() {
                self.cancel_theme_editor(ui.ctx());
                return;
            }
        }
        let Some(draft) = self.settings.theme_editor.accent.as_mut() else {
            return;
        };
        let mut open = true;
        let mut cancel = false;
        let mut apply = false;
        let mut changed = preset.clone().is_some_and(|hex| draft.set_hex(hex));
        let height = ui.ctx().content_rect().height() - 32.;
        egui::Popup::from_response(&anchor)
            .open_bool(&mut open)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .width(310.)
            .show(|ui| {
                ui.set_width(292.);
                ui.set_max_height(height);
                c::vertical_scroll()
                    .id_salt("accent_scroll")
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 5.;
                        ui.horizontal_wrapped(|ui| {
                            for (title, color) in [
                                (l.t("Текущий", "Current"), draft.current),
                                (l.t("Новый", "New"), draft.hsva.into()),
                            ] {
                                let rect = ui.allocate_space(Vec2::splat(30.)).1;
                                ui.painter().rect_filled(rect, 5, color);
                                ui.label(title);
                            }
                        });
                        ui.spacing_mut().slider_width = 260.;
                        if color_picker_hsva_2d(ui, &mut draft.hsva, Alpha::Opaque) {
                            draft.hex = themes::format_hex_color(draft.hsva.into());
                            draft.error = None;
                            changed = true;
                        }
                        if let Some(hex) = accent_circles(ui, l, draft.hsva.into()) {
                            changed |= draft.set_hex(hex);
                        }
                        ui.horizontal_wrapped(|ui| {
                            ui.label("HEX");
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut draft.hex)
                                        .font(egui::TextStyle::Monospace)
                                        .desired_width(hex_width(ui))
                                        .char_limit(7),
                                )
                                .changed()
                            {
                                changed |= draft.set_hex(draft.hex.clone());
                            }
                            reset = c::quiet(ui, l.t("Сброс", "Reset")).clicked();
                        });
                        let valid = themes::parse_hex_color(draft.hex.trim()).is_some();
                        if !valid {
                            ui.colored_label(
                                p.error,
                                l.t("Введите цвет в формате #RRGGBB.", "Use #RRGGBB format."),
                            );
                        }
                        if let Some(issue) = draft.error {
                            ui.colored_label(p.error, l.error(issue));
                        }
                        ui.horizontal_wrapped(|ui| {
                            cancel = c::plain(ui, l.cancel(), None).clicked();
                            apply = ui
                                .add_enabled_ui(valid, |ui| {
                                    c::primary(ui, l.t("Применить", "Apply"), None)
                                })
                                .inner
                                .clicked();
                        });
                    });
            });
        if cancel || (!open && preset.is_none()) {
            self.cancel_theme_editor(ui.ctx());
        } else if apply || reset {
            self.commit_accent(ui.ctx(), reset);
        } else if changed {
            self.preview_accent(ui.ctx());
        }
    }

    fn preview_theme(&mut self, ctx: &Context, draft: &CustomThemeFile) {
        let snapshot = (
            self.prefs.theme,
            ThemeRuntime::get(ctx),
            self.prefs.reduce_motion,
        );
        self.settings
            .theme_editor
            .previous_runtime
            .get_or_insert(snapshot);
        let palette = draft.palette();
        let runtime = ThemeRuntime::from_parts(
            palette,
            palette,
            Some(draft.base.is_dark()),
            draft.density.unwrap_or(self.prefs.density),
            draft.corner_style.unwrap_or(self.prefs.corner_style),
            draft.font_scale.unwrap_or(self.prefs.font_scale),
        );
        tokens::install_runtime(
            ctx,
            draft.base.appearance(),
            runtime,
            self.prefs.reduce_motion,
        );
    }

    fn rollback_theme_preview(&mut self, ctx: &Context) {
        if let Some((appearance, runtime, reduce_motion)) =
            self.settings.theme_editor.previous_runtime.take()
        {
            tokens::install_runtime(ctx, appearance, runtime, reduce_motion);
        }
    }

    pub(in crate::app) fn cancel_theme_editor(&mut self, ctx: &Context) {
        self.rollback_theme_preview(ctx);
        self.settings.theme_editor.accent = None;
        self.settings.theme_editor.theme = None;
    }

    fn theme_status(&mut self, saved: &str) {
        self.flash(if self.prefs_path.is_some() {
            saved
        } else {
            self.prefs.lang.t("Только до выхода", "Until exit only")
        });
    }

    fn save_appearance(&mut self, ctx: &Context, previous: Preferences) -> bool {
        if let Err(issue) = self.try_persist() {
            self.prefs = previous;
            self.rollback_theme_preview(ctx);
            self.report(issue);
            return false;
        }
        self.apply_theme_now(ctx);
        if self.prefs_path.is_none() {
            self.theme_status("");
        }
        true
    }

    fn save_theme_draft(&mut self, ctx: &Context) {
        let Some(draft) = self.settings.theme_editor.theme.take() else {
            return;
        };
        match self.save_theme(ctx, &draft) {
            Ok(()) => self.theme_status(self.prefs.lang.t("Тема сохранена", "Theme saved")),
            Err(issue) => {
                self.settings.theme_editor.theme = Some(draft);
                self.rollback_theme_preview(ctx);
                self.report(issue);
            }
        }
    }

    fn delete_theme(&mut self, ctx: &Context, theme: &CustomThemeFile) {
        let removed = self
            .themes_dir()
            .map(|dir| {
                let path = dir.join(format!("{}.json", theme.id));
                let backup = theme_file_backup(&dir, &path)?.ok_or(Issue::Missing)?;
                themes::delete_custom_theme(&dir, &theme.id)?;
                Ok((dir, path, backup))
            })
            .transpose();
        let removed = match removed {
            Ok(removed) => removed,
            Err(issue) => {
                self.rollback_theme_preview(ctx);
                self.report(issue);
                return;
            }
        };
        let previous = self.prefs.clone();
        self.prefs.theme_preset = theme.base.appearance().preset_id().into();
        themes::sync_appearance_base(&mut self.prefs, &self.custom_themes);
        if !self.save_appearance(ctx, previous) {
            if let Some((dir, path, backup)) = removed {
                if let Err(issue) = crate::preferences::atomic_write(&path, &backup) {
                    self.report(issue);
                }
                self.theme_watcher.record_themes_saved(&dir);
            }
            return;
        }
        self.custom_themes.retain(|t| t.id != theme.id);
        self.settings.theme_editor.theme = None;
        if let Some((dir, _, _)) = removed {
            self.theme_watcher.record_themes_saved(&dir);
        }
    }

    fn save_theme(&mut self, ctx: &Context, theme: &CustomThemeFile) -> Checked<()> {
        theme.validate()?;
        let _ = theme.to_json_pretty()?;
        let existing = self.custom_themes.iter().position(|t| t.id == theme.id);
        if existing.is_none() && self.custom_themes.len() >= themes::MAX_CUSTOM_THEMES {
            return Err(Issue::Storage);
        }
        let written = if let Some(dir) = self.themes_dir() {
            let path = dir.join(format!("{}.json", theme.id));
            let backup = theme_file_backup(&dir, &path)?;
            themes::save_custom_theme(&dir, theme)?;
            Some((dir, path, backup))
        } else {
            None
        };

        let previous = self.prefs.clone();
        self.prefs.theme_preset = theme.preset_key();
        self.prefs.theme = theme.base.appearance();
        if let Err(issue) = self.try_persist() {
            self.prefs = previous;
            if let Some((dir, path, backup)) = &written {
                let restored = match backup {
                    Some(bytes) => crate::preferences::atomic_write(path, bytes),
                    None => themes::delete_custom_theme(dir, &theme.id),
                };
                self.theme_watcher.record_themes_saved(dir);
                restored?;
            }
            return Err(issue);
        }

        if let Some(index) = existing {
            self.custom_themes[index] = theme.clone();
        } else {
            self.custom_themes.push(theme.clone());
        }
        if let Some((dir, _, _)) = &written {
            self.theme_watcher.record_themes_saved(dir);
        }
        self.apply_theme_now(ctx);
        Ok(())
    }

    pub(in crate::app) fn import_theme_json(&mut self, ctx: &Context, data: dto::Secret) {
        let l = self.prefs.lang;
        match CustomThemeFile::parse_json(data.0.as_bytes())
            .and_then(|theme| self.save_theme(ctx, &theme))
        {
            Ok(()) => self.theme_status(l.t("Тема импортирована", "Theme imported")),
            Err(issue) => {
                self.rollback_theme_preview(ctx);
                self.report(issue);
            }
        }
    }

    fn resolve_mcp_binary(&self) -> (PathBuf, bool) {
        let exe_name = if cfg!(windows) {
            "vaelis-mcp.exe"
        } else {
            "vaelis-mcp"
        };
        let mut candidates = Vec::new();
        if let Backend::Process { executable, .. } = &self.backend
            && let Some(dir) = executable.parent()
        {
            candidates.push(dir.join(exe_name));
        }
        if let Ok(self_exe) = std::env::current_exe()
            && let Some(dir) = self_exe.parent()
        {
            candidates.push(dir.join(exe_name));
        }
        for path in &candidates {
            if path.is_file() {
                return (path.clone(), true);
            }
        }
        let fallback = candidates
            .into_iter()
            .next()
            .unwrap_or_else(|| PathBuf::from(exe_name));
        (fallback, false)
    }

    fn mcp_display_paths(&self) -> (String, Option<bool>, String, Option<PathBuf>) {
        let demo_preview = self.preview.is_some() || self.backend.demo();
        let open_dir = self
            .themes_dir()
            .or_else(|| Options::default_config_dir().map(|d| d.join("themes")));
        if demo_preview {
            let (mcp_cmd, themes_display) = if cfg!(windows) {
                (
                    r"C:\Program Files\Vaelis\vaelis-mcp.exe".to_owned(),
                    r"%LOCALAPPDATA%\Vaelis-UI\themes".to_owned(),
                )
            } else {
                (
                    "/usr/local/bin/vaelis-mcp".to_owned(),
                    "~/.config/Vaelis-UI/themes".to_owned(),
                )
            };
            return (mcp_cmd, None, themes_display, open_dir);
        }
        let (mcp_path, found) = self.resolve_mcp_binary();
        let themes_display = open_dir
            .as_ref()
            .map(|d| d.to_string_lossy().into_owned())
            .unwrap_or_default();
        (
            mcp_path.to_string_lossy().into_owned(),
            Some(found),
            themes_display,
            open_dir,
        )
    }

    fn mcp_config_json(&self, mcp_command: &str, mode: McpAccessMode) -> String {
        let mut args = vec!["--mode".to_owned(), mode.cli_value().to_owned()];
        if let Backend::Process {
            data_dir: Some(dir),
            ..
        } = &self.backend
        {
            args.push("--data-dir".to_owned());
            args.push(dir.to_string_lossy().into_owned());
        }
        if args.len() == 2 {
            format!(
                "{{\n  \"mcpServers\": {{\n    \"vaelis\": {{\n      \"command\": {},\n      \"args\": [\"--mode\", {}]\n    }}\n  }}\n}}",
                serde_json::to_string(mcp_command).unwrap_or_default(),
                serde_json::to_string(&args[1]).unwrap_or_default(),
            )
        } else {
            serde_json::to_string_pretty(&serde_json::json!({
                "mcpServers": {
                    "vaelis": {
                        "command": mcp_command,
                        "args": args,
                    }
                }
            }))
            .unwrap_or_default()
        }
    }

    pub(super) fn mcp_settings(&mut self, ui: &mut Ui) {
        let l = self.prefs.lang;
        let (mcp_cmd, found, themes_display, open_themes_dir) = self.mcp_display_paths();
        let p = Palette::get(ui);

        header(ui, l.t("Агенты и MCP", "Agents & MCP"));
        c::surface(ui, |ui| {
            c::secondary(
                ui,
                l.t(
                    "Подключите ИИ-агента (BB, Claude Code, Codex, Antigravity, Cursor) к vaelis-mcp для диагностики, разбора правил и живого обновления тем.",
                    "Connect an AI agent (BB, Claude Code, Codex, Antigravity, Cursor) to vaelis-mcp for diagnostics, routing explanations, and live theme updates.",
                ),
            );
            c::rule(ui);
            c::line(ui, 26., |ui| {
                ui.label(l.t("Сервер MCP", "MCP server"));
                c::trailing(ui, |ui| {
                    let (color, text) = match found {
                        Some(true) => (p.positive, l.t("Найден", "Found")),
                        Some(false) => (p.warning, l.t("Не найден", "Not found")),
                        None => (p.subtle, l.t("Пример пути", "Sample path")),
                    };
                    ui.colored_label(color, text);
                });
            });
            c::caption(ui, mcp_cmd.clone());
            if !themes_display.is_empty() {
                c::rule(ui);
                c::line(ui, 26., |ui| {
                    ui.label(l.t("Папка тем", "Themes folder"));
                    c::trailing(ui, |ui| {
                        if let Some(dir) = &open_themes_dir
                            && c::quiet(ui, l.t("Открыть", "Open")).clicked()
                        {
                            let _ = std::fs::create_dir_all(dir);
                            if !crate::platform::open_directory(dir) {
                                self.report(Issue::File);
                            }
                        }
                    });
                });
                c::caption(ui, themes_display);
            }
        });

        header(ui, l.t("Конфигурация MCP", "MCP configuration"));
        c::surface(ui, |ui| {
            let mut mode = self.settings.theme_editor.mcp_mode;
            c::line(ui, 32., |ui| {
                ui.label(l.t("Режим доступа", "Access mode"));
                c::trailing(ui, |ui| {
                    for &(v, name) in [
                        (McpAccessMode::ReadOnly, McpAccessMode::ReadOnly.label(l)),
                        (McpAccessMode::Themes, McpAccessMode::Themes.label(l)),
                        (McpAccessMode::Full, McpAccessMode::Full.label(l)),
                    ]
                    .iter()
                    .rev()
                    {
                        c::choice(ui, &mut mode, v, name);
                    }
                });
            });
            self.settings.theme_editor.mcp_mode = mode;
            c::caption(ui, mode.summary(l));
            c::rule(ui);
            let json = self.mcp_config_json(&mcp_cmd, mode);
            c::line(ui, 32., |ui| {
                ui.label(l.t("Конфиг JSON для ИИ-клиента", "JSON config for AI client"));
                c::trailing(ui, |ui| {
                    if c::primary(
                        ui,
                        l.t("Скопировать конфигурацию", "Copy configuration"),
                        Some(Icon::Copy),
                    )
                    .on_hover_text(l.t("Копировать MCP-конфиг JSON", "Copy MCP config JSON"))
                    .clicked()
                    {
                        self.copy(&json, false);
                    }
                });
            });
            egui::Frame::new()
                .fill(p.field)
                .stroke(Stroke::new(1_f32, p.line))
                .corner_radius(ThemeRuntime::get(ui.ctx()).radius)
                .inner_margin(egui::Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(
                        egui::Label::new(RichText::new(&json).monospace().size(11.5))
                            .wrap()
                            .selectable(true),
                    );
                });
            c::caption(
                ui,
                l.t(
                    "Пока окно видно, приложение отслеживает изменения ui.json, themes/<id>.json и app-icon.png.",
                    "The app watches ui.json, themes/<id>.json, and app-icon.png while the window is visible.",
                ),
            );
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor() -> (Context, App, Color32) {
        let ctx = Context::default();
        let options =
            Options::parse(["--empty", "--no-save", "--no-tray", "--lang", "en"].map(Into::into))
                .unwrap();
        let mut app = App::new(
            &ctx,
            options,
            Rc::new(Cell::new(false)),
            platform::RootWake::fallback(&ctx),
        );
        app.page = Page::Settings;
        app.settings.tab = Section::Appearance;
        let before = ThemeRuntime::get(&ctx).light.canvas;
        let mut palette = Palette::DARK;
        palette.canvas = Color32::from_rgb(12, 34, 56);
        let draft = CustomThemeFile::from_palette(
            "test-preview".into(),
            "Test preview".into(),
            None,
            BaseMode::Dark,
            palette,
            &app.prefs,
        );
        app.preview_theme(&ctx, &draft);
        app.settings.theme_editor.open_from(draft, false);
        assert_ne!(ThemeRuntime::get(&ctx).light.canvas, before);
        (ctx, app, before)
    }

    #[test]
    fn accent_preview_is_transactional() {
        let (ctx, mut app, _) = editor();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ui.json");
        app.prefs_path = Some(path.clone());
        app.open_accent(&ctx);
        let original = ThemeRuntime::get(&ctx).light.primary;
        let rev = app.custom_rev;
        for i in 0..100 {
            let draft = app.settings.theme_editor.accent.as_mut().unwrap();
            assert!(draft.set_hex(format!("#00{i:02x}ff")));
            app.preview_accent(&ctx);
        }
        assert_eq!(app.prefs_writes, 0);
        assert_eq!(app.custom_rev, rev);
        assert_eq!(app.prefs.accent_override, None);
        assert!(!path.exists());
        let preview = ThemeRuntime::get(&ctx).light.primary;
        assert_ne!(preview, original);
        let draft = app.settings.theme_editor.accent.as_mut().unwrap();
        assert!(!draft.set_hex("#0".into()));
        let hue = draft.hsva.h;
        assert!(draft.set_hex("#aaaaaa".into()));
        assert_eq!(draft.hsva.h, hue);
        assert_eq!(preview, ThemeRuntime::get(&ctx).light.primary);
        app.commit_accent(&ctx, false);
        assert_eq!(app.prefs_writes, 1);
        assert_eq!(
            Preferences::load(Some(&path))
                .unwrap()
                .accent_override
                .as_deref(),
            Some("#aaaaaa")
        );
        app.open_accent(&ctx);
        app.commit_accent(&ctx, true);
        assert_eq!(app.prefs_writes, 2);
        assert_eq!(ThemeRuntime::get(&ctx).light.primary, original);
        assert!(app.settings.theme_editor.accent.is_none());
        app.prefs_path = Some(dir.path().to_owned());
        app.open_accent(&ctx);
        app.settings
            .theme_editor
            .accent
            .as_mut()
            .unwrap()
            .set_hex("#000000".into());
        app.preview_accent(&ctx);
        app.commit_accent(&ctx, false);
        assert!(
            app.settings
                .theme_editor
                .accent
                .as_ref()
                .unwrap()
                .error
                .is_some()
        );
        assert_eq!(app.prefs.accent_override, None);
        assert_eq!(ThemeRuntime::get(&ctx).light.primary, original);
        app.prefs_path = None;
        app.commit_accent(&ctx, false);
        assert_eq!(app.prefs.accent_override.as_deref(), Some("#000000"));
        assert_eq!(app.prefs_writes, 2);
    }

    #[test]
    fn accent_picker_escape_and_external_changes_discard_preview() {
        let (ctx, mut app, _) = editor();
        app.open_accent(&ctx);
        let original = ThemeRuntime::get(&ctx).light.primary;
        app.settings
            .theme_editor
            .accent
            .as_mut()
            .unwrap()
            .set_hex("#ffffff".into());
        app.preview_accent(&ctx);
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.accent_picker(ui));
        });
        assert!(app.settings.theme_editor.accent.is_some());
        let input = egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.frame(ctx));
        assert_eq!(ThemeRuntime::get(&ctx).light.primary, original);
        assert!(app.settings.theme_editor.accent.is_none());
        app.open_accent(&ctx);
        app.preview_accent(&ctx);
        app.prefs.accent_override = Some("#123456".into());
        app.apply_theme_now(&ctx);
        assert_eq!(
            ThemeRuntime::get(&ctx).light.primary,
            Color32::from_rgb(18, 52, 86)
        );
        assert!(app.settings.theme_editor.accent.is_none());
        app.open_accent(&ctx);
        app.settings.tab = Section::General;
        let _ = ctx.run(Default::default(), |ctx| app.frame(ctx));
        assert!(app.settings.theme_editor.accent.is_none());
    }

    #[test]
    fn gallery_badges_fit_with_full_ink_and_clear_titles() {
        let ctx = Context::default();
        tokens::install_fonts(&ctx);
        for scale in [85, 100, 130] {
            let rt = ThemeRuntime::from_parts(
                Palette::LIGHT,
                Palette::DARK,
                None,
                Density::Comfortable,
                CornerStyle::Apple,
                scale,
            );
            tokens::install_runtime(&ctx, tokens::Appearance::Light, rt, true);
            for tag in ["ТЁМНАЯ", "СВЕТЛАЯ", "AAA", "JSON", "DARK", "LIGHT"] {
                for width in [140., 220., 340.] {
                    let mut card = Rect::NOTHING;
                    let out = ctx.run(Default::default(), |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            card = theme_card(
                                ui,
                                width,
                                "Системная тема",
                                Some(tag),
                                Palette::LIGHT,
                                false,
                            )
                            .rect;
                        });
                    });
                    let badge = out
                        .shapes
                        .iter()
                        .find_map(|s| match &s.shape {
                            egui::Shape::Rect(r) if r.fill == Palette::LIGHT.positive_bg => {
                                Some(r.rect)
                            }
                            _ => None,
                        })
                        .unwrap();
                    assert!(card.contains_rect(badge));
                    let mut seen = false;
                    for s in &out.shapes {
                        if let egui::Shape::Text(t) = &s.shape {
                            let ink = t.galley.mesh_bounds.translate(t.pos.to_vec2());
                            if t.galley.text() == tag {
                                seen = true;
                                assert!(badge.contains_rect(ink));
                            } else {
                                assert!(!badge.intersects(ink));
                            }
                        }
                    }
                    assert!(seen);
                }
            }
        }
    }

    fn assert_rolled_back(ctx: &Context, app: &App, before: Color32) {
        assert_eq!(ThemeRuntime::get(ctx).light.canvas, before);
        assert!(app.settings.theme_editor.previous_runtime.is_none());
    }

    #[test]
    fn appearance_write_failure_keeps_draft_for_retry() {
        for (block_theme_file, existing_file) in [(true, false), (false, false), (false, true)] {
            let (ctx, mut app, before) = editor();
            let temp = tempfile::tempdir().unwrap();
            let prefs_path = temp.path().join("ui.json");
            let theme_path = temp.path().join("themes/test-preview.json");
            let blocker = if block_theme_file {
                &theme_path
            } else {
                &prefs_path
            };
            std::fs::create_dir_all(blocker).unwrap();
            let original_file = b"previous file contents";
            if existing_file {
                std::fs::create_dir(temp.path().join("themes")).unwrap();
                std::fs::write(&theme_path, original_file).unwrap();
            }
            app.prefs_path = Some(prefs_path.clone());
            let previous = app.prefs.clone();
            app.save_theme_draft(&ctx);
            assert_eq!(app.store.issue, Some(Issue::Storage));
            assert!(app.notice.is_none());
            assert_eq!(app.prefs, previous);
            assert!(app.custom_themes.is_empty());
            assert_eq!(
                app.settings.theme_editor.theme.as_ref().unwrap().id,
                "test-preview"
            );
            assert_rolled_back(&ctx, &app, before);
            if existing_file {
                assert_eq!(
                    std::fs::read(&theme_path).unwrap(),
                    original_file.as_slice()
                );
            } else if !block_theme_file {
                assert!(!theme_path.exists());
            }
            std::fs::remove_dir(blocker).unwrap();
            app.save_theme_draft(&ctx);
            assert!(prefs_path.is_file());
            assert!(theme_path.is_file());
            assert!(app.settings.theme_editor.theme.is_none());
        }
    }

    #[test]
    fn appearance_cancel_restores_preview() {
        let (ctx, mut app, before) = editor();
        app.cancel_theme_editor(&ctx);
        assert_rolled_back(&ctx, &app, before);
        assert!(app.settings.theme_editor.theme.is_none());
    }

    #[test]
    fn appearance_exit_paths_restore_preview() {
        for action in ["navigation", "esc", "window"] {
            let (ctx, mut app, before) = editor();
            let mut input = egui::RawInput::default();
            match action {
                "esc" => input.events.push(egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }),
                "window" => input
                    .viewports
                    .entry(egui::ViewportId::ROOT)
                    .or_default()
                    .events
                    .push(egui::ViewportEvent::Close),
                _ => app.page = Page::Home,
            }
            let _ = ctx.run(input, |ctx| app.frame(ctx));
            assert_rolled_back(&ctx, &app, before);
            assert!(app.settings.theme_editor.theme.is_none());
        }
    }

    #[test]
    fn appearance_no_save_reports_temporary_status() {
        for (lang, status) in [
            (Lang::En, "Until exit only"),
            (Lang::Ru, "Только до выхода"),
        ] {
            let (ctx, mut app, before) = editor();
            app.prefs.lang = lang;
            app.save_theme_draft(&ctx);
            assert_eq!(
                app.notice.as_ref().map(|(text, _)| text.as_str()),
                Some(status)
            );
            assert_ne!(ThemeRuntime::get(&ctx).light.canvas, before);
            assert!(app.settings.theme_editor.theme.is_none());
        }
    }

    #[test]
    fn hex_input_width_fits_sample_hex_without_clipping() {
        let ctx = Context::default();
        tokens::install_fonts(&ctx);
        for scale in [85, 100, 130] {
            let rt = ThemeRuntime::from_parts(
                Palette::LIGHT,
                Palette::DARK,
                None,
                Density::Standard,
                CornerStyle::Apple,
                scale,
            );
            tokens::install_runtime(&ctx, tokens::Appearance::Dark, rt, false);
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let font = egui::TextStyle::Monospace.resolve(ui.style());
                    let text_w = c::text_width(ui, "#5b53c4", font);
                    let min_required = text_w + ui.spacing().button_padding.x * 2. + 16.;
                    assert!(
                        hex_width(ui) >= min_required,
                        "hex_width {} < required {} at scale {scale}",
                        hex_width(ui),
                        min_required
                    );
                });
            });
        }
    }
}
