//! Phosphor pictograms. The caller owns layout, interaction and animation timing.
#![forbid(unsafe_code)]

use eframe::egui::{self, Color32, FontFamily, FontId, Rect, epaint::TextShape};

use super::{
    themes::{best_on_color, contrast},
    tokens::Palette,
};
use crate::server_label::CategoryIcon;
use egui::emath::GuiRounding;

macro_rules! pictograms {
    ($($icon:ident => $symbol:ident),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Icon { $($icon),+ }
        impl Icon {
            #[cfg(test)]
            const ALL: [Self; 86] = [$(Self::$icon),+];
            pub(super) fn glyph(self) -> &'static str {
                // All three weights use the same code points.
                match self { $(Self::$icon => egui_phosphor::regular::$symbol),+ }
            }
        }
    };
}

pictograms! {
    Power => POWER,
    Connected => CHECK_CIRCLE,
    Connecting => SPINNER_GAP,
    Warning => WARNING,
    Shield => SHIELD,
    ShieldCheck => SHIELD_CHECK,
    CheckCircle => CHECK_CIRCLE,
    XCircle => X_CIRCLE,
    Home => HOUSE,
    Profiles => STACK,
    Subscription => RSS,
    Route => GIT_BRANCH,
    Activity => PULSE,
    Settings => GEAR,
    Proxy => MONITOR,
    Tunnel => NETWORK,
    Network => GRAPH,
    Globe => GLOBE_SIMPLE,
    Dns => DATABASE,
    Bypass => PATH,
    SwitchServer => ARROWS_LEFT_RIGHT,
    AppWindow => APP_WINDOW,
    Eye => EYE,
    List => LIST,
    SpeedGauge => GAUGE,
    Latency => CELL_SIGNAL_FULL,
    Download => DOWNLOAD_SIMPLE,
    Upload => UPLOAD_SIMPLE,
    TrafficDown => ARROW_DOWN_LEFT,
    TrafficUp => ARROW_UP_RIGHT,
    Chart => CHART_LINE,
    Timer => TIMER,
    Clock => CLOCK,
    Log => SCROLL,
    Star => STAR,
    Folder => FOLDER,
    FolderOpen => FOLDER_OPEN,
    FolderAdd => FOLDER_PLUS,
    Archive => ARCHIVE,
    File => FILE,
    Files => FILES,
    FileAdd => FILE_PLUS,
    FileDownload => FILE_ARROW_DOWN,
    Clipboard => CLIPBOARD,
    Copy => COPY,
    Import => ARROW_SQUARE_IN,
    Share => SHARE_NETWORK,
    Edit => PENCIL_SIMPLE,
    Trash => TRASH,
    Broom => BROOM,
    Qr => QR_CODE,
    CategoryGlobe => GLOBE,
    CategoryBypass => SIGNPOST,
    CategoryGaming => GAME_CONTROLLER,
    CategoryVideo => VIDEO_CAMERA,
    CategoryRocket => ROCKET_LAUNCH,
    CategoryBolt => LIGHTNING,
    CategoryAi => SPARKLE,
    Brush => PAINT_BRUSH,
    Image => IMAGE,
    Keyboard => KEYBOARD,
    Key => KEY,
    Lock => LOCK_KEY,
    Reset => ARROW_COUNTER_CLOCKWISE,
    Update => CLOUD_ARROW_DOWN,
    External => ARROW_SQUARE_OUT,
    Info => INFO,
    Search => MAGNIFYING_GLASS,
    Clear => ERASER,
    Close => X,
    Plus => PLUS,
    Minus => MINUS,
    Check => CHECK,
    ChevronUp => CARET_UP,
    ChevronDown => CARET_DOWN,
    ChevronLeft => CARET_LEFT,
    ChevronRight => CARET_RIGHT,
    ArrowUp => ARROW_UP,
    ArrowDown => ARROW_DOWN,
    ArrowLeft => ARROW_LEFT,
    More => DOTS_THREE,
    Refresh => ARROWS_CLOCKWISE,
    Play => PLAY,
    Pause => PAUSE,
    Stop => STOP,
    Quit => SIGN_OUT,
}

impl From<CategoryIcon> for Icon {
    fn from(category: CategoryIcon) -> Self {
        match category {
            CategoryIcon::Globe => Self::CategoryGlobe,
            CategoryIcon::Bypass => Self::CategoryBypass,
            CategoryIcon::Gaming => Self::CategoryGaming,
            CategoryIcon::Video => Self::CategoryVideo,
            CategoryIcon::Rocket => Self::CategoryRocket,
            CategoryIcon::Bolt => Self::CategoryBolt,
            CategoryIcon::Ai => Self::CategoryAi,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IconStyle {
    pub foreground: Color32,
    pub secondary: Color32,
    pub active: bool,
    pub high_contrast: bool,
    /// Turns, with zero for reduced motion. Only Connecting uses this value.
    pub anim_phase: f32,
}

impl IconStyle {
    pub const fn new(foreground: Color32) -> Self {
        Self {
            foreground,
            secondary: foreground,
            active: false,
            high_contrast: false,
            anim_phase: 0.,
        }
    }

    /// Resolve a semantic color against the actual opaque surface after accent overrides.
    pub fn on_surface(
        p: &Palette,
        preferred: Color32,
        surface: Color32,
        high_contrast: bool,
    ) -> Self {
        let minimum = if high_contrast { 7. } else { 4.5 };
        let foreground = [preferred, p.text, best_on_color(surface)]
            .into_iter()
            .find(|&color| contrast(color, surface) >= minimum)
            .unwrap_or_else(|| {
                if contrast(Color32::WHITE, surface) > contrast(Color32::BLACK, surface) {
                    Color32::WHITE
                } else {
                    Color32::BLACK
                }
            });
        Self {
            high_contrast,
            ..Self::new(foreground)
        }
    }
}

impl Default for IconStyle {
    fn default() -> Self {
        Self::new(Palette::LIGHT.text)
    }
}

pub(super) const REGULAR: &str = "vaelis-icons-regular";
pub(super) const BOLD: &str = "vaelis-icons-bold";
pub(super) const FILL: &str = "vaelis-icons-fill";

fn weight(icon: Icon, style: IconStyle) -> &'static str {
    if icon == Icon::Star && style.active {
        FILL
    } else if style.high_contrast {
        BOLD
    } else {
        REGULAR
    }
}

pub fn paint(painter: &egui::Painter, rect: Rect, icon: Icon, style: IconStyle) {
    if !rect.is_finite() || !rect.is_positive() || !painter.clip_rect().intersects(rect) {
        return;
    }
    let side = rect.width().min(rect.height());
    let family = FontFamily::Name(weight(icon, style).into());
    let mut font = FontId::new(side * 1.15, family);
    let color = style.foreground;
    if !painter
        .ctx()
        .fonts(|f| f.definitions().families.contains_key(&font.family))
    {
        // Standalone widgets may be painted before application fonts are installed.
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "?",
            FontId::proportional(side * 0.8),
            color,
        );
        return;
    }
    let mut galley = painter.layout_no_wrap(icon.glyph().into(), font.clone(), color);
    let size = galley.mesh_bounds.size().max_elem();
    if size > side * 0.94 {
        font.size *= side * 0.91 / size;
        galley = painter.layout_no_wrap(icon.glyph().into(), font, color);
    }
    let ink = galley.mesh_bounds;
    if !ink.is_finite() || !ink.is_positive() {
        return;
    }
    let offset = ink.center().to_vec2();
    if icon == Icon::Connecting {
        // Rotate around a fixed origin so epaint rounds the pivot only once.
        let g = std::sync::Arc::make_mut(&mut galley);
        for row in &mut g.rows {
            row.pos -= offset;
        }
        g.mesh_bounds = ink.translate(-offset);
        g.rect = g.rect.translate(-offset);
        let phase = if style.anim_phase.is_finite() {
            style.anim_phase.rem_euclid(1.)
        } else {
            0.
        };
        painter.add(
            TextShape::new(rect.center(), galley, color).with_angle(phase * std::f32::consts::TAU),
        );
    } else {
        painter.galley(
            (rect.center() - offset).round_to_pixels(painter.pixels_per_point()),
            galley,
            color,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Shape, Vec2, pos2};
    #[test]
    fn coverage_and_optical_bounds() {
        for dpi in [1., 1.25, 1.5, 2.] {
            let ctx = Context::default();
            crate::design::tokens::install_fonts(&ctx);
            ctx.set_pixels_per_point(dpi);
            let out = ctx.run(Default::default(), |ctx| {
                let painter = ctx.debug_painter();
                ctx.fonts_mut(|f| {
                    for name in [REGULAR, BOLD, FILL] {
                        let font = FontId::new(16., FontFamily::Name(name.into()));
                        assert_eq!(f.definitions().families[&font.family], [name]);
                        for icon in Icon::ALL {
                            assert!(f.has_glyphs(&font, icon.glyph()), "{name} {icon:?}");
                        }
                    }
                    for family in [FontFamily::Monospace, FontFamily::Proportional] {
                        assert!(
                            !f.definitions().families[&family]
                                .iter()
                                .any(|key| key.starts_with("vaelis-icons"))
                        );
                    }
                });
                for side in [10., 14., 16., 18., 22., 24., 28., 36.] {
                    for icon in Icon::ALL {
                        for high_contrast in [false, true] {
                            paint(
                                &painter,
                                Rect::from_center_size(pos2(80., 80.), Vec2::splat(side)),
                                icon,
                                IconStyle {
                                    high_contrast,
                                    ..Default::default()
                                },
                            );
                        }
                    }
                }
            });
            assert_eq!(out.pixels_per_point, dpi);
            assert_eq!(out.shapes.len(), 86 * 8 * 2);
            for (i, s) in out.shapes.iter().enumerate() {
                let Shape::Text(t) = &s.shape else { panic!() };
                let side = [10., 14., 16., 18., 22., 24., 28., 36.][i / 172];
                let expected = if i % 2 == 0 { REGULAR } else { BOLD };
                assert_eq!(
                    t.galley.job.sections[0].format.font_id.family,
                    FontFamily::Name(expected.into())
                );
                let ink = t.galley.mesh_bounds.translate(t.pos.to_vec2());
                assert!(ink.is_positive() && (ink.center() - pos2(80., 80.)).length() * dpi <= 1.);
                assert!(
                    ink.size().max_elem() <= side + 2. / dpi,
                    "{ink:?} {dpi} {side}"
                );
            }
            assert!(!ctx.tessellate(out.shapes, out.pixels_per_point).is_empty());
        }
    }

    #[test]
    fn spinner_pivot_and_bare_context() {
        let ctx = Context::default();
        let rect = Rect::from_center_size(pos2(50., 50.), Vec2::splat(22.));
        let out = ctx.run(Default::default(), |ctx| {
            for r in [rect, Rect::NOTHING, Rect::EVERYTHING, Rect::ZERO] {
                paint(&ctx.debug_painter(), r, Icon::Star, IconStyle::default());
            }
        });
        assert_eq!(out.shapes.len(), 1);
        crate::design::tokens::install_fonts(&ctx);
        let out = ctx.run(Default::default(), |ctx| {
            for anim_phase in [0., 0.25, -0.75, 1., f32::NAN] {
                paint(
                    &ctx.debug_painter(),
                    rect,
                    Icon::Connecting,
                    IconStyle {
                        anim_phase,
                        ..Default::default()
                    },
                );
            }
        });
        assert_eq!(out.shapes.len(), 5);
        for (s, phase) in out.shapes.iter().zip([0., 0.25, 0.25, 0., 0.]) {
            let Shape::Text(t) = &s.shape else { panic!() };
            assert_eq!(t.angle, phase * std::f32::consts::TAU);
            assert_eq!(t.pos, rect.center());
            assert!(t.galley.mesh_bounds.center().to_vec2().length() < 0.01);
            let meshes = ctx.tessellate(vec![s.clone()], out.pixels_per_point);
            let egui::epaint::Primitive::Mesh(mesh) = &meshes[0].primitive else {
                panic!()
            };
            assert!(
                (mesh.calc_bounds().center() - rect.center()).length() * out.pixels_per_point <= 1.
            );
        }
    }
}
