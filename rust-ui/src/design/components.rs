//! Reusable point-sized controls with Phosphor pictograms.
//! Custom painting uses the same interaction response for pointer, focus,
//! keyboard activation and accessibility metadata.
use super::{
    icons::{self, Icon, IconStyle},
    themes::{best_on_color, high_contrast_palette},
    tokens::*,
};
use eframe::egui::{self, *};

pub fn text_width(ui: &Ui, text: &str, font: FontId) -> f32 {
    ui.painter()
        .layout_no_wrap(text.into(), font, Color32::WHITE)
        .size()
        .x
        .ceil()
}

pub fn button_width(ui: &Ui, label: &str, icon: bool) -> f32 {
    let rt = super::themes::ThemeRuntime::get(ui.ctx());
    text_width(ui, label, medium(rt.body_size))
        + 24.
        + if icon {
            (layout::ICON * rt.scale).round() + 6. * rt.scale
        } else {
            0.
        }
}

pub fn tools_width(ui: &Ui, count: usize) -> f32 {
    let rt = super::themes::ThemeRuntime::get(ui.ctx());
    (rt.control + ui.spacing().item_spacing.x) * count as f32
}

pub fn badge_size(ui: &Ui, text: &str, scale: f32) -> Vec2 {
    let size = ui
        .painter()
        .layout_no_wrap(text.into(), medium(10.5 * scale), Color32::WHITE)
        .size();
    size.ceil() + vec2((6. * scale).round().max(6.), (2. * scale).round().max(2.)) * 2.
}

pub fn vertical_scroll() -> ScrollArea {
    ScrollArea::vertical()
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
}

pub fn title(ui: &mut Ui, text: &str) {
    let rt = super::themes::ThemeRuntime::get(ui.ctx());
    ui.label(RichText::new(text).font(medium(rt.title_size)));
}

pub fn section(ui: &mut Ui, text: &str) {
    let rt = super::themes::ThemeRuntime::get(ui.ctx());
    ui.label(RichText::new(text).font(medium(rt.section_size)));
}

pub fn secondary(ui: &mut Ui, text: impl Into<String>) -> Response {
    let rt = super::themes::ThemeRuntime::get(ui.ctx());
    ui.label(
        RichText::new(text)
            .size(rt.body_size)
            .color(Palette::get(ui).subtle),
    )
}

pub fn caption(ui: &mut Ui, text: impl Into<String>) -> Response {
    let rt = super::themes::ThemeRuntime::get(ui.ctx());
    ui.label(
        RichText::new(text)
            .size(rt.caption_size)
            .color(Palette::get(ui).subtle),
    )
}

pub fn rule(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1_f32, Palette::get(ui).line),
    );
}

pub fn line<R>(ui: &mut Ui, height: f32, content: impl FnOnce(&mut Ui) -> R) -> R {
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), height),
        Layout::left_to_right(Align::Center),
        content,
    )
    .inner
}

pub fn trailing<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
    ui.with_layout(Layout::right_to_left(Align::Center), content)
        .inner
}

/// Allocates a wrapping-safe horizontal slot inside `ui.horizontal_wrapped`.
pub fn wrapped_group<R>(
    ui: &mut Ui,
    enabled: bool,
    width: f32,
    height: f32,
    content: impl FnOnce(&mut Ui) -> R,
) -> R {
    let w = width.min(ui.available_size().x).max(0.);
    ui.allocate_ui_with_layout(
        vec2(w, height),
        Layout::left_to_right(Align::Center),
        |ui| {
            if !enabled {
                ui.disable();
            }
            content(ui)
        },
    )
    .inner
}

pub fn surface<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> R {
    surface_with_margin(ui, Margin::symmetric(16, 8), content)
}

pub fn surface_with_margin<R>(
    ui: &mut Ui,
    margin: Margin,
    content: impl FnOnce(&mut Ui) -> R,
) -> R {
    let rt = super::themes::ThemeRuntime::get(ui.ctx());
    Frame::new()
        .fill(Palette::get(ui).panel)
        .inner_margin(margin)
        .corner_radius(rt.group_radius)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui)
        })
        .inner
}

pub fn field_label(ui: &mut Ui, text: &str) -> Response {
    ui.label(RichText::new(text).font(medium(super::themes::ThemeRuntime::get(ui.ctx()).body_size)))
}

/// A compact menu that keeps its width even for user-supplied labels.
pub fn combo<T: Copy + PartialEq>(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    value: &mut T,
    entries: &[(T, &str)],
    width: f32,
) -> bool {
    let before = *value;
    let label = entries
        .iter()
        .find_map(|(k, l)| (*k == *value).then_some(*l))
        .unwrap_or_default();
    egui::ComboBox::from_id_salt(id)
        .width(width)
        .truncate()
        .selected_text(label)
        .show_ui(ui, |ui| {
            ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
            ui.set_width(width.clamp(175., 460.));
            // ComboBox already owns its scroll area. Reserve the extent of
            // all choices and lay out only the rows inside that viewport.
            let stride = layout::CONTROL + ui.spacing().item_spacing.y;
            let count = entries.len();
            let start = ui.cursor().top();
            let first = (((ui.clip_rect().top() - start) / stride).floor() as usize)
                .saturating_sub(1)
                .min(count);
            let end = (((ui.clip_rect().bottom() - start) / stride).ceil() as usize)
                .saturating_add(1)
                .min(count);
            ui.set_min_height((count as f32 * stride - ui.spacing().item_spacing.y).max(0.));
            ui.add_space(first as f32 * stride);
            ui.skip_ahead_auto_ids(first);
            for &(key, name) in &entries[first..end] {
                let item = ui.add_sized(
                    [ui.available_width(), layout::CONTROL],
                    Button::selectable(key == *value, name).truncate(),
                );
                if item.clicked() {
                    *value = key;
                    ui.close();
                }
                if name.chars().count() > 22 {
                    item.on_hover_text(name);
                }
            }
        });
    *value != before
}

pub fn pair(ui: &Ui, rect: Rect, title: &str, detail: &str, selected: bool) -> bool {
    let p = Palette::get(ui);
    let rt = super::themes::ThemeRuntime::get(ui.ctx());
    let offset = (rt.label_size + rt.caption_size) * 0.34;
    let cut = clipped(
        ui,
        rect.translate(vec2(0., -offset)),
        title,
        medium(rt.label_size),
        if selected { p.tint } else { p.text },
        Align::LEFT,
    );
    clipped(
        ui,
        rect.translate(vec2(0., offset)),
        detail,
        body(rt.caption_size),
        p.subtle,
        Align::LEFT,
    ) || cut
}

pub fn column(rect: Rect, start: f32, width: f32) -> Rect {
    Rect::from_min_size(
        pos2(rect.left() + start, rect.top()),
        vec2(width.max(0.), rect.height()),
    )
}

pub fn input(ui: &mut Ui, label: &str, value: &mut String, hint: &str) -> Response {
    field(ui, label, value, hint, false)
}

pub fn field(ui: &mut Ui, label: &str, value: &mut String, hint: &str, secret: bool) -> Response {
    let name = field_label(ui, label);
    ui.add(
        TextEdit::singleline(value)
            .password(secret)
            .hint_text(hint)
            .margin(Margin::symmetric(10, 7))
            .desired_width(ui.available_width()),
    )
    .labelled_by(name.id)
}

pub fn multi(ui: &mut Ui, label: &str, value: &mut String, rows: usize) -> Response {
    let name = field_label(ui, label);
    ui.add(
        TextEdit::multiline(value)
            .font(TextStyle::Monospace)
            .margin(Margin::symmetric(10, 8))
            .desired_rows(rows)
            .desired_width(ui.available_width()),
    )
    .labelled_by(name.id)
}

pub fn glyph(ui: &mut Ui, icon: Icon, pt: f32, color: Color32) -> Response {
    let p = Palette::get(ui);
    let rt = super::themes::ThemeRuntime::get(ui.ctx());
    glyph_styled(
        ui,
        icon,
        pt,
        IconStyle {
            high_contrast: high_contrast_palette(&p),
            ..IconStyle::new(color)
        },
        rt.scale,
    )
}

pub(crate) fn glyph_styled(
    ui: &mut Ui,
    icon: Icon,
    pt: f32,
    style: IconStyle,
    scale: f32,
) -> Response {
    let side = (pt * scale).round();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
    if ui.is_rect_visible(rect) {
        icons::paint(ui.painter(), rect, icon, style);
    }
    response
}

pub fn focus(ui: &Ui, r: &Response, radius: u8) {
    if r.has_focus() && !r.is_pointer_button_down_on() {
        ui.painter().rect_stroke(
            r.rect.expand(2.),
            radius,
            Stroke::new(layout::FOCUS, Palette::get(ui).tint),
            StrokeKind::Outside,
        );
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Primary,
    Default,
    Quiet,
    Destructive,
    Danger,
    Selected,
}

#[allow(clippy::too_many_arguments)]
pub fn button_sized(
    ui: &mut Ui,
    label: &str,
    symbol: Option<Icon>,
    kind: Kind,
    min_size: Vec2,
    pad_x: f32,
    font_pt: f32,
    icon_pt: f32,
    gap: f32,
    corner_radius: Option<u8>,
    explicit_id: Option<Id>,
) -> Response {
    let rt = super::themes::ThemeRuntime::get(ui.ctx());
    button_with_height(
        ui,
        label,
        symbol,
        kind,
        min_size,
        min_size.y.max(rt.control),
        pad_x,
        font_pt,
        icon_pt,
        gap,
        corner_radius,
        explicit_id,
    )
}

#[allow(clippy::too_many_arguments)]
fn button_with_height(
    ui: &mut Ui,
    label: &str,
    symbol: Option<Icon>,
    kind: Kind,
    min_size: Vec2,
    height: f32,
    pad_x: f32,
    font_pt: f32,
    icon_pt: f32,
    gap: f32,
    corner_radius: Option<u8>,
    explicit_id: Option<Id>,
) -> Response {
    let is_icon = label.is_empty();
    let p = Palette::get(ui);
    let rt = super::themes::ThemeRuntime::get(ui.ctx());
    let hc = high_contrast_palette(&p);
    let radius = corner_radius.unwrap_or(rt.radius);
    let galley = ui
        .painter()
        .layout_no_wrap(label.into(), medium(font_pt), p.text);
    let icon_gap = if symbol.is_none() || is_icon {
        0.
    } else {
        gap * rt.scale
    };
    let icon_width = if symbol.is_none() {
        0.
    } else {
        (icon_pt * rt.scale).round()
    };
    let raw_width = if is_icon {
        height
    } else {
        galley.size().x.ceil() + pad_x * 2. + icon_width + icon_gap
    };
    let width = raw_width.max(min_size.x);
    let (rect, r) = if let Some(id) = explicit_id {
        let (_, rect) = ui.allocate_space(vec2(width, height));
        let r = ui.interact(rect, id, Sense::click());
        (rect, r)
    } else {
        ui.allocate_exact_size(vec2(width, height), Sense::click())
    };
    if !is_icon {
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), label));
    }
    let pressed = r.is_pointer_button_down_on();
    let hover = r.hovered();
    let (bg, fg) = match kind {
        Kind::Primary => (p.primary, p.on_primary),
        Kind::Danger => (p.danger, best_on_color(p.danger)),
        Kind::Default => (
            if pressed {
                p.pressed
            } else if hover {
                p.hovered
            } else {
                p.field
            },
            p.text,
        ),
        Kind::Selected => (p.selected, p.tint),
        Kind::Quiet | Kind::Destructive => (
            if pressed {
                p.pressed
            } else if hover {
                p.hovered
            } else {
                Color32::TRANSPARENT
            },
            if kind == Kind::Destructive {
                p.error
            } else if is_icon && !hover {
                p.subtle
            } else {
                p.tint
            },
        ),
    };
    let b = if pressed { rect.shrink(0.8) } else { rect };
    if bg != Color32::TRANSPARENT {
        let color = if matches!(kind, Kind::Primary | Kind::Danger) {
            bg.gamma_multiply(if pressed {
                0.76
            } else if hover {
                0.91
            } else {
                1.
            })
        } else {
            bg
        };
        ui.painter().rect_filled(b, radius, color);
    }
    if kind == Kind::Default {
        ui.painter()
            .rect_stroke(b, radius, Stroke::new(1_f32, p.outline), StrokeKind::Inside);
    } else if kind == Kind::Selected {
        ui.painter().rect_stroke(
            b,
            radius,
            Stroke::new(1_f32, p.outline.gamma_multiply(0.65)),
            StrokeKind::Inside,
        );
    }
    let x = rect.center().x - (galley.size().x + icon_width + icon_gap) / 2.;
    if let Some(icon) = symbol {
        let icon_rect = Rect::from_center_size(
            pos2(x + icon_width / 2., rect.center().y),
            Vec2::splat(icon_width),
        );
        icons::paint(
            ui.painter(),
            icon_rect,
            icon,
            IconStyle {
                high_contrast: hc,
                ..IconStyle::new(fg)
            },
        );
    }
    if !is_icon {
        let pos = pos2(
            x + icon_width + icon_gap,
            rect.center().y - galley.size().y / 2.,
        );
        ui.painter()
            .galley_with_override_text_color(pos, galley, fg);
    }
    focus(ui, &r, radius);
    r.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn button(ui: &mut Ui, label: &str, symbol: Option<Icon>, kind: Kind) -> Response {
    let rt = super::themes::ThemeRuntime::get(ui.ctx());
    let pad_x = if kind == Kind::Quiet { 8. } else { 12. };
    button_sized(
        ui,
        label,
        symbol,
        kind,
        Vec2::ZERO,
        pad_x,
        rt.body_size,
        layout::ICON,
        6.,
        None,
        None,
    )
}

pub fn hero_action(
    ui: &mut Ui,
    label: &str,
    symbol: Icon,
    primary_style: bool,
    compact: bool,
) -> Response {
    let rt = super::themes::ThemeRuntime::get(ui.ctx());
    let p = Palette::get(ui);
    let hc = high_contrast_palette(&p);
    let (min_w, h, pad_x, font_base, icon_base, gap, radius) = if compact {
        (156., 42., 16., 15., 20., 8., 11)
    } else {
        (176., 46., 20., 16., 21., 9., 13)
    };
    let width_min = (min_w * rt.scale.max(0.95)).round();
    let height = (h * rt.scale.max(0.95)).round();
    if primary_style {
        return button_sized(
            ui,
            label,
            Some(symbol),
            Kind::Primary,
            vec2(width_min, height),
            pad_x,
            font_base * rt.scale,
            icon_base,
            gap,
            Some(radius),
            None,
        );
    }
    // Confident filled secondary Disconnect button (no destructive red on ordinary state).
    let galley = ui
        .painter()
        .layout_no_wrap(label.into(), medium(font_base * rt.scale), p.text);
    let icon_w = (icon_base * rt.scale).round();
    let gap_scaled = gap * rt.scale;
    let total_w = (galley.size().x.ceil() + pad_x * 2. + icon_w + gap_scaled).max(width_min);
    let (rect, r) = ui.allocate_exact_size(vec2(total_w, height), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), label));
    let pressed = r.is_pointer_button_down_on();
    let hover = r.hovered();
    let bg = if pressed {
        p.pressed
    } else if hover {
        p.hovered
    } else {
        p.selected
    };
    let b = if pressed { rect.shrink(0.8) } else { rect };
    ui.painter().rect_filled(b, radius, bg);
    ui.painter().rect_stroke(
        b,
        radius,
        Stroke::new(1_f32, if hover { p.tint } else { p.outline }),
        StrokeKind::Inside,
    );
    let fg = p.text;
    let x = rect.center().x - (galley.size().x + icon_w + gap_scaled) / 2.;
    icons::paint(
        ui.painter(),
        Rect::from_center_size(pos2(x + icon_w / 2., rect.center().y), Vec2::splat(icon_w)),
        symbol,
        IconStyle {
            active: true,
            high_contrast: hc,
            ..IconStyle::new(fg)
        },
    );
    ui.painter().galley_with_override_text_color(
        pos2(
            x + icon_w + gap_scaled,
            rect.center().y - galley.size().y / 2.,
        ),
        galley,
        fg,
    );
    focus(ui, &r, radius);
    r.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn primary(ui: &mut Ui, label: &str, symbol: Option<Icon>) -> Response {
    button(ui, label, symbol, Kind::Primary)
}
pub fn plain(ui: &mut Ui, label: &str, symbol: Option<Icon>) -> Response {
    button(ui, label, symbol, Kind::Default)
}
pub fn quiet(ui: &mut Ui, label: &str) -> Response {
    button(ui, label, None, Kind::Quiet)
}
pub fn inline_quiet(ui: &mut Ui, label: &str) -> Response {
    let rt = super::themes::ThemeRuntime::get(ui.ctx());
    let height = (rt.body_size + 10.).max(24.);
    button_with_height(
        ui,
        label,
        None,
        Kind::Quiet,
        Vec2::ZERO,
        height,
        6.,
        rt.body_size,
        layout::ICON,
        6.,
        None,
        None,
    )
}
pub fn tool(ui: &mut Ui, symbol: Icon, label: &str) -> Response {
    let r = button(ui, "", Some(symbol), Kind::Quiet);
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), label));
    r.on_hover_text(label)
}

pub fn tool_with_id(ui: &mut Ui, id: Id, symbol: Icon, label: &str) -> Response {
    let rt = super::themes::ThemeRuntime::get(ui.ctx());
    let r = button_sized(
        ui,
        "",
        Some(symbol),
        Kind::Quiet,
        Vec2::ZERO,
        0.,
        rt.body_size,
        layout::ICON,
        0.,
        None,
        Some(id),
    );
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), label));
    r.on_hover_text(label)
}

pub fn search(
    ui: &mut Ui,
    lang: crate::i18n::Lang,
    value: &mut String,
    hint: &str,
    width: f32,
    wants_focus: &mut bool,
) -> Response {
    let p = Palette::get(ui);
    let id = ui.next_auto_id().with("search");
    let active = ui.memory(|m| m.has_focus(id));
    let stroke = if active {
        Stroke::new(1.5_f32, p.tint)
    } else {
        Stroke::new(1_f32, p.outline)
    };
    let rt = super::themes::ThemeRuntime::get(ui.ctx());
    let hc = high_contrast_palette(&p);
    Frame::new()
        .fill(p.field)
        .stroke(stroke)
        .inner_margin(Margin::symmetric(9, 0))
        .corner_radius(rt.radius)
        .show(ui, |ui| {
            ui.set_width((width - 21.).max(64.));
            line(ui, rt.control, |ui| {
                glyph(ui, Icon::Search, 17., p.subtle);
                let mut r = ui.add(
                    TextEdit::singleline(value)
                        .id(id)
                        .char_limit(1024)
                        .desired_width((ui.available_width() - 25.).max(32.))
                        .margin(Margin::ZERO)
                        .frame(false)
                        .hint_text(hint),
                );
                if std::mem::take(wants_focus) {
                    r.request_focus();
                }
                if !value.is_empty() {
                    let (crect, clear) = ui.allocate_exact_size(vec2(18., 18.), Sense::click());
                    if ui.is_rect_visible(crect) {
                        icons::paint(
                            ui.painter(),
                            Rect::from_center_size(crect.center(), Vec2::splat(16. * rt.scale)),
                            Icon::Clear,
                            IconStyle {
                                high_contrast: hc,
                                ..IconStyle::new(if clear.hovered() { p.text } else { p.subtle })
                            },
                        );
                    }
                    let clear = clear.on_hover_cursor(CursorIcon::PointingHand);
                    clear.widget_info(|| {
                        WidgetInfo::labeled(
                            WidgetType::Button,
                            ui.is_enabled(),
                            lang.t("Очистить поиск", "Clear search"),
                        )
                    });
                    if clear.clicked() {
                        value.clear();
                        r.request_focus();
                        r.mark_changed();
                    }
                }
                r
            })
        })
        .inner
}

pub fn toggle(ui: &mut Ui, label: &str, on: &mut bool) -> Response {
    let p = Palette::get(ui);
    let (rect, mut r) = ui.allocate_exact_size(vec2(40., 30.), Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    r.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), *on, label));
    let time = ui.style().animation_time;
    let t = if time > 0. && !r.clicked_by(PointerButton::Secondary) {
        ui.ctx()
            .animate_bool_with_time(r.id.with("knob"), *on, time)
    } else {
        f32::from(*on)
    };
    let rail = Rect::from_center_size(rect.center(), vec2(38., 22.));
    let fill = p.track.lerp_to_gamma(p.primary, t);
    ui.painter().rect_filled(rail, 11, fill);
    let center = pos2(rail.left() + 11. + 16. * t, rail.center().y);
    ui.painter()
        .circle_filled(center + vec2(0., 1.), 9., p.shadow);
    let knob_on = if super::themes::contrast(p.knob, p.primary) < 2.0 {
        p.on_primary
    } else {
        p.knob
    };
    let knob = p.knob.lerp_to_gamma(knob_on, t);
    ui.painter().circle_filled(
        center,
        if r.is_pointer_button_down_on() {
            8.
        } else {
            9.
        },
        knob,
    );
    if r.hovered() {
        ui.painter().rect_stroke(
            rail,
            11,
            Stroke::new(1_f32, p.subtle.gamma_multiply(0.4)),
            StrokeKind::Inside,
        );
    }
    focus(ui, &r, 11);
    r.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn checkbox(ui: &mut Ui, checked: &mut bool, text: impl Into<WidgetText>) -> Response {
    let p = Palette::get(ui);
    let enabled = ui.is_enabled();
    let label = text.into();
    let max_text = (ui.available_width() - 26.).max(40.);
    let galley = label.into_galley(ui, Some(TextWrapMode::Wrap), max_text, TextStyle::Body);
    let size = vec2(24. + galley.size().x, galley.size().y.max(22.));
    let (rect, mut r) = ui.allocate_exact_size(size, Sense::click());
    if r.clicked() {
        *checked = !*checked;
        r.mark_changed();
    }
    r.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, enabled, *checked, galley.text()));
    let alpha = if enabled { 1.0 } else { 0.45 };
    let box_rect = Rect::from_center_size(pos2(rect.left() + 8., rect.center().y), vec2(16., 16.));
    let radius = CornerRadius::same(4);
    let pressed = r.is_pointer_button_down_on();
    if *checked {
        let fill = if pressed {
            p.primary.gamma_multiply(0.82 * alpha)
        } else {
            p.primary.gamma_multiply(alpha)
        };
        ui.painter().rect_filled(box_rect, radius, fill);
        let mark = [
            pos2(box_rect.left() + 3.8, box_rect.center().y + 0.3),
            pos2(box_rect.left() + 6.7, box_rect.bottom() - 4.3),
            pos2(box_rect.right() - 3.6, box_rect.top() + 4.4),
        ];
        ui.painter().add(Shape::line(
            mark.to_vec(),
            Stroke::new(1.8_f32, p.on_primary.gamma_multiply(alpha)),
        ));
    } else {
        let fill = if pressed {
            p.pressed
        } else if r.hovered() && enabled {
            p.hovered
        } else {
            p.field
        };
        let border = if r.hovered() && enabled {
            p.tint
        } else {
            p.outline
        };
        ui.painter()
            .rect_filled(box_rect, radius, fill.gamma_multiply(alpha));
        ui.painter().rect_stroke(
            box_rect,
            radius,
            Stroke::new(1_f32, border.gamma_multiply(alpha)),
            StrokeKind::Inside,
        );
    }
    let text_pos = pos2(rect.left() + 24., rect.center().y - galley.size().y / 2.);
    let text_color = if enabled { p.text } else { p.subtle };
    ui.painter()
        .galley(text_pos, galley, text_color.gamma_multiply(alpha));
    if r.has_focus() && !pressed {
        ui.painter().rect_stroke(
            box_rect.expand(2.),
            6,
            Stroke::new(layout::FOCUS, p.tint),
            StrokeKind::Outside,
        );
    }
    r.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn caret_icon(ui: &mut Ui, openness: f32, response: &Response) {
    let p = Palette::get(ui);
    let rt = super::themes::ThemeRuntime::get(ui.ctx());
    let color = if response.hovered() { p.tint } else { p.subtle };
    let icon = if openness > 0.5 {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    icons::paint(
        ui.painter(),
        Rect::from_center_size(response.rect.center(), Vec2::splat(14. * rt.scale)),
        icon,
        IconStyle {
            high_contrast: high_contrast_palette(&p),
            ..IconStyle::new(color)
        },
    );
}

pub fn switch_line(ui: &mut Ui, label: &str, on: &mut bool) -> bool {
    line(ui, 34., |ui| {
        ui.label(label);
        trailing(ui, |ui| toggle(ui, label, on).changed())
    })
}

pub fn choice<T: Copy + PartialEq>(ui: &mut Ui, current: &mut T, value: T, label: &str) -> bool {
    let r = button(
        ui,
        label,
        None,
        if *current == value {
            Kind::Selected
        } else {
            Kind::Quiet
        },
    );
    if r.clicked() && *current != value {
        *current = value;
        true
    } else {
        false
    }
}

pub fn clipped(
    ui: &Ui,
    rect: Rect,
    text: &str,
    font: FontId,
    color: Color32,
    align: Align,
) -> bool {
    if rect.width() <= 0.0 {
        return true;
    }
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap.max_width = rect.width().floor();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.painter().layout_job(job);
    let cut = galley.elided;
    let origin = Align2([align, Align::Center])
        .align_size_within_rect(galley.size(), rect)
        .min;
    ui.painter()
        .with_clip_rect(ui.clip_rect().intersect(rect))
        .galley(origin, galley, color);
    cut
}

pub fn row_background(ui: &Ui, r: &Response, selected: bool) -> Color32 {
    let p = Palette::get(ui);
    let radius = super::themes::ThemeRuntime::get(ui.ctx()).radius;
    let bg = if r.is_pointer_button_down_on() {
        p.pressed
    } else if selected {
        p.selected
    } else if r.hovered() {
        p.hovered
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(r.rect, radius, bg);
    focus(ui, r, radius);
    bg
}

pub fn action_row(ui: &mut Ui, symbol: Icon, label: &str, value: &str) -> Response {
    let height = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
    action_row_sized(ui, symbol, label, value, height)
}

pub fn action_row_sized(
    ui: &mut Ui,
    symbol: Icon,
    label: &str,
    value: &str,
    height: f32,
) -> Response {
    let p = Palette::get(ui);
    let rt = super::themes::ThemeRuntime::get(ui.ctx());
    let hc = high_contrast_palette(&p);
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    row_background(ui, &r, false);
    r.widget_info(|| {
        WidgetInfo::labeled(
            WidgetType::Button,
            ui.is_enabled(),
            format!("{label} {value}"),
        )
    });
    let y = rect.center().y;
    icons::paint(
        ui.painter(),
        Rect::from_center_size(pos2(rect.left() + 14., y), Vec2::splat(19. * rt.scale)),
        symbol,
        IconStyle {
            high_contrast: hc,
            ..IconStyle::new(p.subtle)
        },
    );
    let label_size = rt.label_size;
    let width = (rect.width() - 74.).max(0.);
    let details = ui
        .painter()
        .layout_no_wrap(value.to_owned(), medium(label_size), p.text);
    let value_width = (details.size().x.ceil() + 1.).min(width * 0.60);
    let label_cut = clipped(
        ui,
        column(rect, 34., width - value_width),
        label,
        body(label_size),
        p.text,
        Align::LEFT,
    );
    let cut = clipped(
        ui,
        column(rect, rect.width() - 28. - value_width, value_width),
        value,
        medium(label_size),
        p.text,
        Align::RIGHT,
    );
    icons::paint(
        ui.painter(),
        Rect::from_center_size(pos2(rect.right() - 9., y), Vec2::splat(14. * rt.scale)),
        Icon::ChevronRight,
        IconStyle {
            high_contrast: hc,
            ..IconStyle::new(p.subtle)
        },
    );
    let r = r.on_hover_cursor(CursorIcon::PointingHand);
    if cut || label_cut {
        r.on_hover_text(format!("{label}\n{value}"))
    } else {
        r
    }
}

pub fn empty(ui: &mut Ui, symbol: Icon, headline: &str, message: &str) {
    let p = Palette::get(ui);
    ui.vertical_centered(|ui| {
        ui.add_space(36.);
        glyph(ui, symbol, 36., p.subtle);
        ui.add_space(4.);
        section(ui, headline);
        secondary(ui, message);
        ui.add_space(12.);
    });
}

/// Prominent server identity layout tailored for the Home status card.
pub(crate) fn home_server_identity(
    ui: &mut Ui,
    label: &crate::server_label::ServerLabel,
    lang: crate::i18n::Lang,
    group: Option<&str>,
    high_contrast: bool,
) {
    use crate::server_label::CategoryIcon;
    let p = Palette::get(ui);
    let rt = super::themes::ThemeRuntime::get(ui.ctx());
    let conflict = if label.measured_conflict {
        Some(lang.t("Страна выхода не совпадает", "Exit country mismatch"))
    } else if label.conflict {
        Some(lang.t("Конфликт стран", "Conflicting countries"))
    } else {
        None
    };
    let mut inline_tags: Vec<String> = label.tags.iter().take(2).map(|t| t.text.clone()).collect();
    if label.tags.len() > 2 {
        inline_tags.push(format!("+{}", label.tags.len() - 2));
    }
    if let Some(multiplier) = &label.multiplier_text {
        inline_tags.push(multiplier.clone());
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.;
        if let Some(flag) = label
            .declared_country
            .or(label.declared_region)
            .or(label.measured_country)
        {
            if !high_contrast {
                super::flags::draw_flag_code(ui, flag.as_str(), flag.name(lang), false);
            }
        } else {
            let category = label.category_icon.unwrap_or(CategoryIcon::Globe);
            super::category_icons::draw_category_icon(ui, category, lang, p.panel);
        }
        ui.add(
            Label::new(
                RichText::new(&label.short_label)
                    .font(medium(18. * rt.scale))
                    .color(p.text),
            )
            .truncate(),
        )
        .on_hover_text(&label.raw_safe);
        if !inline_tags.is_empty() && ui.available_width() > 48. {
            let tag_text = inline_tags.join(" · ");
            ui.add(
                Label::new(
                    RichText::new(tag_text)
                        .size(rt.caption_size)
                        .color(p.subtle),
                )
                .truncate(),
            )
            .on_hover_text(&label.raw_safe);
        }
    });
    if high_contrast
        && let Some(flag) = label
            .declared_country
            .or(label.declared_region)
            .or(label.measured_country)
    {
        ui.add_space(4.);
        super::flags::draw_flag_code(ui, flag.as_str(), flag.name(lang), true);
    }
    if group.is_some() || conflict.is_some() {
        ui.add_space(4.);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.;
            if let Some(group) = group {
                ui.add(
                    Label::new(
                        RichText::new(group)
                            .size(rt.body_size - 0.5)
                            .color(p.subtle),
                    )
                    .truncate(),
                )
                .on_hover_text(group);
            }
            if let Some(conflict) = conflict {
                ui.add(
                    Label::new(
                        RichText::new(conflict)
                            .size(rt.caption_size)
                            .color(p.warning),
                    )
                    .truncate(),
                );
            }
        });
    }
}

/// Render the visual identity cleanly within the caller's row width:
/// line 1 holds flag/icon + short name + subtle inline tags;
/// line 2 renders only when a mixed-view group label, conflict, or HC flag label is needed.
pub(crate) fn server_identity(
    ui: &mut Ui,
    surface: Color32,
    label: &crate::server_label::ServerLabel,
    lang: crate::i18n::Lang,
    group: Option<&str>,
    high_contrast: bool,
) {
    use crate::server_label::CategoryIcon;
    let p = Palette::get(ui);
    let rt = super::themes::ThemeRuntime::get(ui.ctx());
    let width = ui.available_width();
    let conflict = if label.measured_conflict {
        Some(lang.t("Страна выхода не совпадает", "Exit country mismatch"))
    } else if label.conflict {
        Some(lang.t("Конфликт стран", "Conflicting countries"))
    } else {
        None
    };
    let has_subline = group.is_some() || conflict.is_some() || high_contrast;
    let mut inline_tags: Vec<String> = label.tags.iter().take(2).map(|t| t.text.clone()).collect();
    if label.tags.len() > 2 {
        inline_tags.push(format!("+{}", label.tags.len() - 2));
    }
    if let Some(multiplier) = &label.multiplier_text {
        inline_tags.push(multiplier.clone());
    }
    let row_h = if has_subline {
        rt.server_height(high_contrast) - 10.
    } else {
        rt.control
    };
    let render_line1 = |ui: &mut Ui| {
        ui.horizontal(|ui| {
            ui.set_max_width(width);
            ui.spacing_mut().item_spacing.x = 6.;
            if let Some(flag) = label
                .declared_country
                .or(label.declared_region)
                .or(label.measured_country)
            {
                if !high_contrast {
                    super::flags::draw_flag_code(ui, flag.as_str(), flag.name(lang), false);
                }
            } else {
                let category = label.category_icon.unwrap_or(CategoryIcon::Globe);
                super::category_icons::draw_category_icon(ui, category, lang, surface)
                    .on_hover_text(category.name(lang));
            }
            ui.add(
                Label::new(
                    RichText::new(&label.short_label)
                        .font(medium(rt.body_size))
                        .color(p.text),
                )
                .truncate(),
            )
            .on_hover_text(&label.raw_safe);
            if !inline_tags.is_empty() && ui.available_width() > 48. {
                let tag_text = inline_tags.join(" · ");
                let mut tip = label.raw_safe.clone();
                if label.tags.len() > 2 {
                    let extra = label
                        .tags
                        .iter()
                        .skip(2)
                        .map(|t| t.text.as_str())
                        .collect::<Vec<_>>()
                        .join(" · ");
                    tip = format!("{tip}\n{extra}");
                }
                ui.add(
                    Label::new(
                        RichText::new(tag_text)
                            .size(rt.caption_size)
                            .color(p.subtle),
                    )
                    .truncate(),
                )
                .on_hover_text(tip);
            }
        });
    };
    if !has_subline {
        ui.allocate_ui_with_layout(
            vec2(width, row_h),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.style_mut().interaction.selectable_labels = false;
                render_line1(ui);
            },
        );
        return;
    }
    ui.allocate_ui_with_layout(vec2(width, row_h), Layout::top_down(Align::Min), |ui| {
        ui.style_mut().interaction.selectable_labels = false;
        ui.spacing_mut().item_spacing.y = 2.;
        ui.spacing_mut().interact_size.y = rt.server_title_height();
        render_line1(ui);
        ui.spacing_mut().interact_size.y = (rt.caption_size * 1.4).ceil();
        if high_contrast
            && let Some(flag) = label
                .declared_country
                .or(label.declared_region)
                .or(label.measured_country)
        {
            super::flags::draw_flag_code(ui, flag.as_str(), flag.name(lang), true);
        }
        if group.is_some() || conflict.is_some() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.;
                if let Some(group) = group {
                    ui.add(
                        Label::new(RichText::new(group).size(rt.caption_size).color(p.subtle))
                            .truncate(),
                    )
                    .on_hover_text(group);
                }
                if let Some(conflict) = conflict {
                    ui.add(
                        Label::new(
                            RichText::new(conflict)
                                .size(rt.caption_size)
                                .color(p.warning),
                        )
                        .truncate(),
                    );
                }
            });
        }
    });
}

pub(crate) fn server_high_contrast(preset: &str) -> bool {
    super::themes::builtin_theme(preset).is_some_and(|theme| theme.high_contrast)
}

pub(crate) fn favorite_star(ui: &mut Ui, filled: bool, preset: &str) -> Response {
    let rt = super::themes::ThemeRuntime::get(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(rt.control), Sense::click());
    let p = Palette::get(ui);
    let hc = server_high_contrast(preset) || high_contrast_palette(&p);
    let color = if !filled {
        if response.hovered() { p.tint } else { p.subtle }
    } else if hc || preset.ends_with("-mono") {
        p.tint
    } else if ui.visuals().dark_mode {
        Color32::from_rgb(255, 195, 61)
    } else {
        Color32::from_rgb(187, 112, 0)
    };
    if ui.is_rect_visible(rect) {
        if filled && response.hovered() {
            ui.painter().rect_filled(rect, rt.radius, p.hovered);
        }
        icons::paint(
            ui.painter(),
            Rect::from_center_size(
                rect.center(),
                Vec2::splat((layout::ICON * rt.scale).round()),
            ),
            Icon::Star,
            IconStyle {
                active: filled,
                high_contrast: hc,
                ..IconStyle::new(color)
            },
        );
    }
    focus(ui, &response, rt.radius);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

#[test]
fn star_fill_and_group_bounds() {
    use super::{
        themes::{CornerStyle, Density, ThemeRuntime},
        tokens,
    };
    let ctx = Context::default();
    tokens::install_fonts(&ctx);
    let label = crate::model::Profile {
        name: "France".into(),
        ..Default::default()
    }
    .label(crate::i18n::Lang::En);
    for density in [Density::Compact, Density::Standard, Density::Comfortable] {
        for scale in [85, 100, 130] {
            let rt = ThemeRuntime::from_parts(
                Palette::LIGHT,
                Palette::DARK,
                None,
                density,
                CornerStyle::Apple,
                scale,
            );
            tokens::install_runtime(&ctx, tokens::Appearance::Light, rt, true);
            for filled in [false, true] {
                let out = ctx.run(Default::default(), |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        let rect = ui
                            .allocate_space(vec2(300., rt.server_height(false) - 2.))
                            .1;
                        let mut child = ui.new_child(
                            UiBuilder::new()
                                .max_rect(rect)
                                .layout(Layout::left_to_right(Align::Center)),
                        );
                        child.set_clip_rect(rect);
                        server_identity(
                            &mut child,
                            Palette::LIGHT.canvas,
                            &label,
                            crate::i18n::Lang::En,
                            Some("Subscription"),
                            false,
                        );
                        favorite_star(ui, filled, "obsidian-mono");
                    });
                });
                let star = out.shapes.iter().any(|s| {
                    matches!(&s.shape, Shape::Text(t) if t.galley.text()==Icon::Star.glyph() && t.galley.job.sections[0].format.font_id.family == FontFamily::Name(icons::FILL.into()))
                });
                assert_eq!(star, filled);
                let visible = out.shapes.iter().any(|s| {
                    let Shape::Text(g) = &s.shape else {
                        return false;
                    };
                    g.galley.text() == "Subscription"
                        && s.clip_rect
                            .contains_rect(Rect::from_min_size(g.pos, g.galley.size()))
                });
                assert!(visible, "{density:?} {scale}");
            }
        }
    }
}

#[test]
fn active_star_uses_filled_amber_or_semantic_tint() {
    use super::{themes::ThemeRuntime, tokens};
    let ctx = Context::default();
    tokens::install_fonts(&ctx);
    for (mode, amber, tint) in [
        (
            Appearance::Dark,
            Color32::from_rgb(255, 195, 61),
            Palette::DARK.tint,
        ),
        (
            Appearance::Light,
            Color32::from_rgb(187, 112, 0),
            Palette::LIGHT.tint,
        ),
    ] {
        tokens::install_runtime(&ctx, mode, ThemeRuntime::default(), true);
        for (preset, expected) in [
            ("system", amber),
            ("obsidian-mono", tint),
            ("high-contrast-dark", tint),
        ] {
            let out = ctx.run(Default::default(), |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    favorite_star(ui, true, preset);
                });
            });
            assert!(out.shapes.iter().any(|s|matches!(&s.shape,Shape::Text(t) if t.galley.text()==Icon::Star.glyph() && t.galley.job.sections[0].format.color==expected && t.galley.job.sections[0].format.font_id.family==FontFamily::Name(icons::FILL.into()))),"{preset} {mode:?}");
        }
    }
}
