//! Original Vaelis pictograms. The caller owns layout, interaction and animation timing.
#![forbid(unsafe_code)]

use eframe::egui::{
    self, Color32, Mesh, Pos2, Rect, Shape, Stroke, StrokeKind, epaint::CubicBezierShape, vec2,
};

use super::{
    themes::{best_on_color, contrast},
    tokens::Palette,
};
use crate::server_label::CategoryIcon;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Power,
    Connected,
    Connecting,
    Warning,
    Shield,
    ShieldCheck,
    CheckCircle,
    XCircle,

    Home,
    Profiles,
    Subscription,
    Route,
    Activity,
    Settings,

    Proxy,
    Tunnel,
    Network,
    Globe,
    Dns,
    Bypass,
    SwitchServer,
    AppWindow,
    Eye,
    List,

    SpeedGauge,
    Latency,
    Download,
    Upload,
    TrafficDown,
    TrafficUp,
    Chart,
    Timer,
    Clock,
    Log,

    Star,
    Folder,
    FolderOpen,
    FolderAdd,
    Archive,
    File,
    Files,
    FileAdd,
    FileDownload,
    Clipboard,
    Copy,
    Import,
    Share,
    Edit,
    Trash,
    Broom,
    Qr,

    CategoryGlobe,
    CategoryBypass,
    CategoryGaming,
    CategoryVideo,
    CategoryRocket,
    CategoryBolt,
    CategoryAi,

    Brush,
    Image,
    Keyboard,
    Key,
    Lock,
    Reset,
    Update,
    External,

    Info,
    Search,
    Clear,
    Close,
    Plus,
    Minus,
    Check,
    ChevronUp,
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    More,
    Refresh,
    Play,
    Pause,
    Stop,
    Quit,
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

type Point = (f32, f32);
const CENTER: Point = (12., 12.);

/// Fit the design grid to the shorter side of an already scaled rectangle.
pub fn paint(painter: &egui::Painter, rect: egui::Rect, icon: Icon, style: IconStyle) {
    if !painter.clip_rect().intersects(rect) || !rect.is_finite() || !rect.is_positive() {
        return;
    }
    let size = rect.width().min(rect.height());
    let scale = size / 24.;
    let c = Canvas {
        painter,
        center: rect.center(),
        scale,
        small: size < 16.,
        style,
        stroke: Stroke::new(0_f32, style.foreground),
    };
    let c = c.weight(if style.active { 2.1 } else { 1.9 });
    draw(c, icon);
}

#[derive(Clone, Copy)]
struct Canvas<'a> {
    painter: &'a egui::Painter,
    center: Pos2,
    scale: f32,
    small: bool,
    style: IconStyle,
    stroke: Stroke,
}

fn polar((x, y): Point, radius: f32, degrees: f32) -> Point {
    let (sin, cos) = degrees.to_radians().sin_cos();
    (x + radius * cos, y + radius * sin)
}

impl Canvas<'_> {
    fn point(self, (x, y): Point) -> Pos2 {
        self.center + vec2(x - 12., y - 12.) * self.scale
    }

    fn weight(mut self, width: f32) -> Self {
        let floor = if self.style.active { 1.45 } else { 1.35 };
        self.stroke.width = (width * self.scale).max(floor)
            + if self.style.high_contrast {
                0.2 * self.scale.max(0.75)
            } else {
                0.
            };
        self
    }

    fn accent(self) -> Self {
        let mut accent = self.weight(1.75);
        if !self.style.high_contrast {
            accent.stroke.color = self.style.secondary;
        }
        accent
    }

    fn tint(self) -> Color32 {
        if self.style.high_contrast {
            Color32::TRANSPARENT
        } else {
            self.style
                .secondary
                .gamma_multiply(if self.style.active { 0.22 } else { 0.13 })
        }
    }

    fn disc(self, p: Point, radius: f32) {
        self.painter.circle_filled(
            self.point(p),
            (radius * self.scale).max(self.stroke.width * 0.5),
            self.stroke.color,
        );
    }

    fn circle(self, p: Point, r: f32) {
        self.painter
            .circle_stroke(self.point(p), r * self.scale, self.stroke);
    }

    fn node(self, p: Point, r: f32) {
        if self.style.active || self.small {
            self.disc(p, r + 0.35);
        } else {
            self.circle(p, r);
        }
    }

    fn caps(self, start: Pos2, end: Pos2) {
        for p in [start, end] {
            self.painter
                .circle_filled(p, self.stroke.width * 0.5, self.stroke.color);
        }
    }

    fn line(self, a: Point, b: Point) {
        let (a, b) = (self.point(a), self.point(b));
        self.painter.line_segment([a, b], self.stroke);
        self.caps(a, b);
    }

    fn path(self, points: &[Point]) {
        self.caps(self.point(points[0]), self.point(points[points.len() - 1]));
        self.painter.add(Shape::line(
            points.iter().map(|&p| self.point(p)).collect(),
            self.stroke,
        ));
    }

    fn cubic(self, a: Point, b: Point, c: Point, d: Point) {
        let points = [a, b, c, d].map(|p| self.point(p));
        self.painter.add(CubicBezierShape::from_points_stroke(
            points,
            false,
            Color32::TRANSPARENT,
            self.stroke,
        ));
        self.caps(points[0], points[3]);
    }

    // Clockwise degrees in screen coordinates. Bound sampling independently of DPI.
    fn arc(self, center: Point, r: f32, start: f32, sweep: f32) {
        let steps = (sweep.abs() / 12.).ceil() as usize;
        let points: Vec<_> = (0..=steps)
            .map(|i| self.point(polar(center, r, start + sweep * i as f32 / steps as f32)))
            .collect();
        self.caps(points[0], points[steps]);
        self.painter.add(Shape::line(points, self.stroke));
    }

    fn rect(self, a: Point, b: Point, radius: f32, fill: Color32) {
        self.painter.rect(
            Rect::from_two_pos(self.point(a), self.point(b)),
            radius * self.scale,
            fill,
            self.stroke,
            StrokeKind::Middle,
        );
    }

    fn outline(self, a: Point, b: Point, radius: f32) {
        self.rect(a, b, radius, Color32::TRANSPARENT);
    }

    fn solid(self, a: Point, b: Point, radius: f32) {
        self.painter.rect_filled(
            Rect::from_two_pos(self.point(a), self.point(b)),
            radius * self.scale,
            self.stroke.color,
        );
    }

    fn mesh(self, points: &[Point], triangles: &[[u32; 3]], fill: Color32) {
        if fill == Color32::TRANSPARENT {
            return;
        }
        let mut mesh = Mesh::default();
        for &p in points {
            mesh.colored_vertex(self.point(p), fill);
        }
        for &[a, b, c] in triangles {
            mesh.add_triangle(a, b, c);
        }
        self.painter.add(Shape::mesh(mesh));
    }
}

fn draw(c: Canvas<'_>, icon: Icon) {
    use Icon::*;
    let accent = c.accent();
    match icon {
        Power | Home => {
            c.arc((12., 13.), 8.5, -57.5, 295.);
            c.line((12., 3.), (12., 12.));
            if icon == Home {
                accent.cubic((20.5, 13.), (19., 19.), (11., 20.), (8., 15.));
                if c.style.active {
                    c.disc((8., 15.), 1.8);
                }
            } else if !c.small {
                accent.cubic((13., 21.4), (16., 21.), (18., 19.), (18.5, 16.));
            }
        }
        Connected | Shield | ShieldCheck => {
            if icon == Connected || (icon == ShieldCheck && c.style.active) {
                c.mesh(
                    &[
                        (4., 7.),
                        (12., 3.),
                        (20., 7.),
                        (18., 16.),
                        (12., 21.),
                        (6., 16.),
                    ],
                    &[[0, 1, 2], [0, 2, 3], [0, 3, 5], [5, 3, 4]],
                    c.tint(),
                );
            }
            if icon == Connected {
                c.cubic((4., 8.), (6., 5.), (13., 2.), (19.5, 5.));
                c.cubic((19.5, 5.), (21., 11.), (18., 17.5), (12., 21.));
                accent.cubic((20., 14.), (19., 17.), (15., 20.), (12., 21.));
                c.cubic((12., 21.), (5., 17.5), (3., 12.), (4., 6.));
                if !c.small {
                    accent.cubic((4., 6.), (7., 3.), (12., 2.), (16., 4.));
                }
            } else {
                c.cubic((4., 6.), (7., 5.5), (9., 4.5), (12., 3.));
                c.cubic((12., 3.), (15., 4.5), (17., 5.5), (20., 6.));
                c.cubic((20., 6.), (20., 14.), (18., 18.), (12., 21.));
                c.cubic((12., 21.), (6., 18.), (4., 14.), (4., 6.));
            }
            if icon != Shield {
                c.weight(2.25)
                    .path(&[(7.5, 12.), (10.7, 15.2), (16.8, 8.8)]);
            }
        }
        Connecting => {
            let phase = if c.style.anim_phase.is_finite() {
                c.style.anim_phase.fract() * 360.
            } else {
                0.
            };
            c.arc(CENTER, 9., phase - 75., 162.);
            accent.arc(CENTER, 7., phase + 117., 116.);
            c.disc(polar(CENTER, 9., phase + 87.), 1.8);
        }
        Warning => {
            c.arc(CENTER, 9., -31., 334.);
            c.line((12., 7.), (12., 12.7));
            c.disc((12., 16.8), 1.25);
        }
        CheckCircle | XCircle | Clear | Info => {
            let radius = if icon == Clear { 8. } else { 9. };
            if c.style.active && !c.style.high_contrast {
                c.painter
                    .circle_filled(c.center, radius * c.scale, c.tint());
            }
            c.circle(CENTER, radius);
            match icon {
                Info => {
                    c.disc((12., 8.), 1.2);
                    c.line((12., 12.), (12., 16.5));
                }
                CheckCircle => c.path(&[(7.5, 12.), (10.7, 15.2), (16.8, 9.)]),
                _ => cross(c, if icon == Clear { 2.6 } else { 3.5 }),
            }
        }
        Profiles => {
            if !c.small {
                accent.path(&[(8., 5.), (9., 3.8), (19., 3.8), (21.5, 5.8), (21.5, 11.)]);
            }
            accent.path(&[(5., 8.), (6.5, 6.8), (17., 6.8), (19., 8.5), (19., 14.)]);
            c.rect((2.5, 10.), (17.5, 19.5), 3., c.tint());
            c.disc((6.5, 14.8), 1.35);
            if !c.small {
                accent.line((11., 14.8), (14., 14.8));
            }
        }
        Subscription => {
            c.disc((5.5, 18.5), 2.3);
            c.cubic((4., 4.), (12., 3.), (21., 11.), (20., 20.));
            accent.cubic((4., 10.), (9., 9.), (15., 14.), (14., 20.));
            if c.style.active {
                c.weight(3.)
                    .cubic((12., 6.), (16., 8.), (19., 12.), (19.7, 16.));
            }
        }
        Route => {
            c.cubic((12., 18.), (12., 10.), (5., 14.), (5., 7.));
            c.cubic((12., 18.), (12., 10.), (19., 14.), (19., 7.));
            c.node((5., 5.), 2.);
            c.node((19., 5.), 2.);
            c.node((12., 20.), 2.);
        }
        Activity => {
            c.path(&[
                (3., 13.),
                (8., 13.),
                (11., 6.),
                (14., 18.),
                (17., 11.),
                (18., 11.),
            ]);
            c.node((20., 11.), 2.);
        }
        Settings => {
            let mut rim = Vec::with_capacity(48);
            for i in 0..6 {
                for (angle, r) in [
                    (-23., 7.9),
                    (-15., 8.2),
                    (-11., 9.8),
                    (-7., 10.),
                    (7., 10.),
                    (11., 9.8),
                    (15., 8.2),
                    (23., 7.9),
                ] {
                    rim.push(c.point(polar(CENTER, r, i as f32 * 60. + angle)));
                }
            }
            c.painter.add(Shape::closed_line(rim, c.stroke));
            c.circle(CENTER, 3.5);
            if !c.small {
                accent.arc(CENTER, 5.7, 145., 95.);
            }
            if c.style.active {
                c.disc(CENTER, 1.3);
            }
        }
        Proxy => {
            c.rect((3., 4.), (21., 17.), 3., c.tint());
            c.line((12., 17.), (12., 20.5));
            c.line((8., 20.5), (15., 20.5));
            accent.line((15., 12.), (19., 17.5));
            c.disc((20., 19.), 2.);
        }
        Tunnel => {
            for center in [(8., 13.5), (16., 10.5)] {
                let radii = vec2(5., 8.) * c.scale;
                if c.style.active && c.tint() != Color32::TRANSPARENT {
                    c.painter
                        .add(Shape::ellipse_filled(c.point(center), radii, c.tint()));
                }
                c.painter
                    .add(Shape::ellipse_stroke(c.point(center), radii, c.stroke));
            }
            accent.cubic((7., 5.7), (10., 5.), (13., 2.5), (16., 2.5));
            accent.cubic((8., 21.5), (11., 21.5), (13., 19.), (17., 18.3));
        }
        Network => {
            c.cubic((10., 6.), (7., 7.), (5., 10.), (5., 14.5));
            c.cubic((14., 6.), (17., 7.), (19., 10.), (19., 14.5));
            accent.cubic((7.5, 18.), (10., 19.5), (14., 19.5), (16.5, 18.));
            for p in [(12., 5.), (5., 17.), (19., 17.)] {
                c.node(p, 2.5);
            }
        }
        Globe | Dns | CategoryGlobe => {
            let (x, y, r) = if icon == Dns {
                (10.5, 10.5, 7.8)
            } else {
                (12., 12., 9.)
            };
            if icon == Dns {
                c.arc((x, y), r, 68., 316.);
            } else {
                c.circle((x, y), r);
            }
            if icon == CategoryGlobe {
                accent.cubic((3., 16.), (7., 15.), (15., 11.), (19., 6.));
                c.disc((19., 6.), 2.2);
                if !c.small {
                    accent.cubic((8., 4.), (14., 5.), (18., 14.), (16., 20.));
                }
            } else {
                for sign in [-1., 1.] {
                    let side = x + sign * r * 0.56;
                    accent.cubic(
                        (x, y - r),
                        (side, y - r * 0.6),
                        (side, y + r * 0.6),
                        (x, y + r),
                    );
                }
                if !c.small || icon == Globe {
                    c.cubic((x - r, y), (x - 4., y + 1.), (x + 4., y + 1.), (x + r, y));
                }
                if icon == Dns {
                    c.cubic((14., 14.), (14., 16.), (15., 18.), (16.5, 18.));
                    c.node((19., 18.), 2.5);
                }
            }
        }
        Bypass | CategoryBypass => {
            if icon == CategoryBypass {
                c.circle((13., 15.5), 3.);
                c.cubic((3., 20.), (4., 7.), (10., 7.), (20., 7.));
                c.path(&[(16., 3.), (20.5, 7.), (16., 11.)]);
            } else {
                c.solid((9., 13.), (15., 19.), 2.);
                c.cubic((3., 18.), (4., 8.), (11., 4.), (20., 8.));
                c.path(&[(18., 3.), (20.5, 8.), (15., 10.)]);
            }
        }
        SwitchServer => {
            c.cubic((3., 10.), (5., 6.), (9., 6.5), (20., 6.5));
            c.path(&[(16.5, 3.), (20., 6.5), (16.5, 10.)]);
            accent.cubic((21., 14.), (19., 18.), (15., 17.5), (4., 17.5));
            accent.path(&[(7.5, 14.), (4., 17.5), (7.5, 21.)]);
        }
        AppWindow => {
            c.outline((2.5, 4.), (21.5, 20.), 3.);
            c.line((3., 10.), (21., 10.));
            if !c.small {
                c.disc((6., 7.), 1.);
            }
        }
        Eye => {
            c.cubic((2., 12.), (7., 3.), (17., 3.), (22., 12.));
            c.cubic((2., 12.), (7., 21.), (17., 21.), (22., 12.));
            c.node(CENTER, 3.);
        }
        List => {
            for (y, end) in [(5., 20.), (12., 17.), (19., 19.)] {
                c.disc((4., y), 1.45);
                c.line((9., y), (end, y));
            }
        }
        SpeedGauge => {
            c.arc((12., 14.), 9., 150., 240.);
            accent.weight(3.).arc((12., 14.), 9., 315., 52.);
            c.line((12., 14.), (17.5, 8.));
            c.disc((12., 14.), 2.);
        }
        Latency => {
            c.disc((5., 12.), 2.);
            c.arc((5., 12.), 8., -54., 108.);
            accent.arc((5., 12.), 15., -38., 76.);
            if !c.small {
                c.path(&[(6., 17.), (4., 19.), (8., 20.)]);
            }
        }
        Download | Upload | TrafficDown | TrafficUp | ArrowDown | ArrowUp | ArrowLeft => {
            let up = matches!(icon, Upload | TrafficUp | ArrowUp);
            let baseline = matches!(icon, Download | Upload);
            let offset = if baseline { -2. } else { 0. };
            let transform = |x: f32, y: f32| {
                if icon == ArrowLeft {
                    (24. - y, x)
                } else if up {
                    (x, 24. - y - offset)
                } else {
                    (x, y + offset)
                }
            };
            c.line(transform(12., 5.), transform(12., 19.));
            c.path(&[
                transform(6.5, 13.5),
                transform(12., 19.),
                transform(17.5, 13.5),
            ]);
            if baseline {
                accent.line(transform(5., 23.), transform(19., 23.));
            }
        }
        Chart => {
            for (x, y) in [(4., 13.), (10., 9.), (16., 4.)] {
                c.solid((x, y), (x + 3.5, 20.), 1.5);
            }
            c.line((3., 20.), (21., 20.));
        }
        Timer => {
            c.circle((12., 14.), 7.5);
            c.line((9., 2.5), (15., 2.5));
            c.line((12., 2.5), (12., 6.));
            if !c.small {
                c.line((18., 8.), (20., 6.));
            }
            c.line((12., 14.), (15., 11.));
        }
        Clock => {
            c.circle(CENTER, 9.);
            c.path(&[(12., 6.5), CENTER, (16., 14.5)]);
        }
        Log => {
            c.path(&[
                (4., 16.),
                (4., 6.),
                (6., 3.),
                (16., 3.),
                (18., 5.),
                (18., 16.),
            ]);
            c.cubic((4., 16.), (4., 22.), (9., 22.), (10., 16.));
            c.line((10., 16.), (21., 16.));
            c.cubic((21., 16.), (21., 19.), (20., 20.5), (17., 20.5));
            c.line((7., 20.5), (17., 20.5));
            c.line((8., 8.), (14., 8.));
            if !c.small {
                accent.line((8., 12.), (12., 12.));
            }
        }

        Star => {
            let points: [_; 10] = std::array::from_fn(|i| {
                polar(
                    CENTER,
                    if i % 2 == 0 { 9.3 } else { 4.8 },
                    -90. + i as f32 * 36.,
                )
            });
            if c.style.active {
                // Five tips and a triangulated inner pentagon share the outline vertices.
                c.mesh(
                    &points,
                    &[
                        [9, 0, 1],
                        [1, 2, 3],
                        [3, 4, 5],
                        [5, 6, 7],
                        [7, 8, 9],
                        [1, 3, 5],
                        [1, 5, 7],
                        [1, 7, 9],
                    ],
                    c.stroke.color,
                );
            }
            rounded_polygon(c, &points);
        }
        Folder | FolderOpen | FolderAdd => {
            c.path(&[
                (2.5, 17.),
                (2.5, 6.),
                (4.5, 4.),
                (9., 4.),
                (12., 7.),
                (19., 7.),
                (21., 9.),
            ]);
            if icon == FolderOpen {
                c.path(&[
                    (2.5, 17.),
                    (4., 20.),
                    (18., 20.),
                    (20., 18.5),
                    (22., 11.),
                    (7., 11.),
                    (4., 19.),
                ]);
            } else {
                c.path(&[(2.5, 17.), (4.5, 20.), (19., 20.), (21., 18.), (21., 9.)]);
                if icon == FolderAdd {
                    plus(c, (15., 13.5), 3.);
                }
            }
        }
        Archive => {
            c.rect((2.5, 4.), (21.5, 9.), 1.5, c.tint());
            c.path(&[
                (4., 9.),
                (5., 18.),
                (7., 20.),
                (17., 20.),
                (19., 18.),
                (20., 9.),
            ]);
            c.line((10., 13.), (14., 13.));
        }
        File | FileAdd | FileDownload | Files => {
            let offset = if icon == Files { 3. } else { 0. };
            if icon == Files {
                accent.path(&[(3., 17.), (3., 4.), (5., 2.), (13., 2.)]);
            }
            let left = 5. + offset;
            let top = 2.5 + offset;
            let right = 19. + offset * 0.5;
            c.path(&[
                (left, 19.),
                (left, top + 2.),
                (left + 2., top),
                (right - 6., top),
                (right, top + 6.),
                (right, 19.),
                (right - 2., 21.5),
                (left + 2., 21.5),
                (left, 19.),
            ]);
            if !c.small {
                accent.path(&[(right - 6., top), (right - 6., top + 6.), (right, top + 6.)]);
            }
            if icon == FileAdd {
                plus(c, (12., 14.5), 3.);
            }
            if icon == FileDownload {
                c.line((12., 11.), (12., 17.5));
                c.path(&[(9., 14.5), (12., 17.5), (15., 14.5)]);
            }
        }
        Clipboard => {
            c.path(&[
                (8., 5.),
                (6., 5.),
                (4., 7.),
                (4., 19.),
                (6., 21.),
                (18., 21.),
                (20., 19.),
                (20., 7.),
                (18., 5.),
                (16., 5.),
            ]);
            c.outline((8., 2.5), (16., 7.), 1.8);
            c.line((8., 11.5), (16., 11.5));
            if !c.small {
                accent.line((8., 16.), (13., 16.));
            }
        }
        Copy => {
            accent.path(&[
                (4., 16.),
                (2.5, 14.),
                (2.5, 5.),
                (5., 2.5),
                (14., 2.5),
                (16., 4.5),
            ]);
            c.rect((7.5, 7.5), (21., 21.), 3., c.tint());
        }
        Import => {
            c.path(&[
                (3., 14.),
                (3., 18.),
                (5., 20.),
                (19., 20.),
                (21., 18.),
                (21., 14.),
            ]);
            c.line((12., 3.), (12., 15.));
            c.path(&[(7., 10.), (12., 15.), (17., 10.)]);
        }
        Share | External => {
            c.path(&[
                (10., 5.),
                (6., 5.),
                (3.5, 7.5),
                (3.5, 18.),
                (6., 20.5),
                (17., 20.5),
                (19.5, 18.),
                (19.5, 14.),
            ]);
            if icon == Share {
                c.cubic((9., 15.), (10., 9.), (15., 7.), (21., 7.));
                c.path(&[(17., 3.), (21., 7.), (17., 11.)]);
            } else {
                c.line((10., 14.), (21., 3.));
                c.path(&[(14., 3.), (21., 3.), (21., 10.)]);
            }
        }
        Edit => {
            rounded_polygon(
                c,
                &[(3., 20.), (5., 14.), (18., 4.5), (21.5, 9.5), (8.5, 19.)],
            );
            if !c.small {
                accent.line((5., 14.), (8.5, 19.));
                c.line((15., 7.), (18.5, 11.5));
            }
        }
        Trash => {
            c.line((3., 6.), (21., 6.));
            c.path(&[(8., 6.), (9., 3.), (15., 3.), (16., 6.)]);
            c.path(&[
                (5., 6.),
                (6., 19.),
                (8., 21.),
                (16., 21.),
                (18., 19.),
                (19., 6.),
            ]);
            if !c.small {
                for x in [10., 14.] {
                    accent.line((x, 10.), (x, 17.));
                }
            }
        }
        Broom => {
            c.line((13., 11.), (20.5, 3.));
            c.path(&[(7., 11.), (11., 9.), (15., 13.), (13., 20.)]);
            c.cubic((7., 11.), (7., 15.), (5., 16.), (2.5, 17.));
            c.cubic((2.5, 17.), (5., 20.), (9., 21.), (13., 20.));
            if !c.small {
                accent.line((7., 19.), (9., 16.));
            }
        }
        Qr => {
            for (x, y) in [(3., 3.), (14., 3.), (3., 14.)] {
                c.outline((x, y), (x + 7., y + 7.), 1.6);
                if !c.small {
                    c.disc((x + 3.5, y + 3.5), 1.);
                }
            }
            c.path(&[(14., 14.), (17., 14.), (17., 18.), (21., 18.), (21., 21.)]);
            c.disc((14., 21.), 1.3);
            if !c.small {
                c.disc((21., 14.), 1.);
            }
        }
        CategoryGaming => {
            c.cubic((3., 10.), (4., 4.), (8., 6.), (12., 6.));
            c.cubic((12., 6.), (16., 6.), (20., 4.), (21., 10.));
            c.cubic((3., 10.), (0., 21.), (4., 21.), (9., 15.5));
            c.cubic((21., 10.), (24., 21.), (20., 21.), (15., 15.5));
            c.line((9., 15.5), (15., 15.5));
            plus(accent, (7.5, 10.8), 1.9);
            c.disc((15., 11.8), 1.1);
            if !c.small {
                c.disc((18., 9.5), 1.1);
            }
        }
        CategoryVideo => {
            c.rect((2.5, 4.5), (21.5, 19.5), 4., c.tint());
            play(c, [(10., 8.5), (16., 12.), (10., 15.5)]);
        }
        CategoryRocket => {
            c.cubic((6., 13.), (8., 7.), (14., 3.), (21., 3.));
            c.cubic((21., 3.), (21., 10.), (17., 16.), (11., 18.));
            c.line((6., 13.), (11., 18.));
            c.path(&[(9., 8.), (6., 8.), (2.5, 12.), (6., 13.)]);
            c.path(&[(16., 15.), (16., 18.), (12., 21.5), (11., 18.)]);
            c.node((15., 9.), 2.);
            if !c.small {
                accent.cubic((7., 17.), (6., 19.), (5., 20.), (3., 20.5));
            }
        }
        CategoryBolt => {
            let bolt = [
                (14., 2.5),
                (4., 14.),
                (11., 14.),
                (10., 21.5),
                (20., 10.),
                (13., 10.),
            ];
            c.mesh(
                &bolt,
                &[[0, 1, 5], [1, 2, 5], [2, 4, 5], [2, 3, 4]],
                c.stroke.color,
            );
            rounded_polygon(c.weight(1.4), &bolt);
        }
        CategoryAi => {
            let spark = [
                (12., 6.),
                (13.7, 10.3),
                (18., 12.),
                (13.7, 13.7),
                (12., 18.),
                (10.3, 13.7),
                (6., 12.),
                (10.3, 10.3),
            ];
            c.mesh(
                &spark,
                &[
                    [7, 0, 1],
                    [1, 2, 3],
                    [3, 4, 5],
                    [5, 6, 7],
                    [7, 1, 3],
                    [7, 3, 5],
                ],
                c.stroke.color,
            );
            for start in [-90., 30., 150.] {
                accent.arc(CENTER, 9., start + 15., 90.);
                c.disc(polar(CENTER, 9., start), 1.75);
            }
        }
        Brush => {
            c.cubic((8., 12.), (12., 7.), (19., 2.), (21., 3.));
            c.cubic((21., 3.), (22., 5.), (17., 12.), (12., 16.));
            c.line((8., 12.), (12., 16.));
            c.cubic((8., 12.), (3., 12.), (6., 18.), (2.5, 20.));
            c.cubic((2.5, 20.), (6., 22.), (12., 21.), (12., 16.));
        }
        Image => {
            c.outline((3., 4.), (21., 20.), 3.);
            c.path(&[(4., 18.), (9., 13.), (12., 16.), (17., 10.), (21., 14.)]);
            if !c.small {
                c.disc((8., 9.), 1.6);
            }
        }
        Keyboard => {
            c.outline((2., 5.), (22., 19.), 3.);
            for x in [6., 10., 14., 18.] {
                c.disc((x, 9.), 1.);
                if !c.small {
                    c.disc((x, 12.), 1.);
                }
            }
            c.line((8., 15.5), (16., 15.5));
        }
        Key => {
            c.circle((15.5, 8.5), 5.5);
            c.path(&[(11.5, 12.5), (3., 21.), (7., 21.), (7., 18.), (10., 18.)]);
            if !c.small {
                c.disc((17., 7.), 1.25);
            }
        }
        Lock => {
            c.arc((12., 8.), 5., 180., 180.);
            c.line((7., 8.), (7., 10.));
            c.line((17., 8.), (17., 10.));
            c.rect((4., 10.), (20., 21.), 3., c.tint());
            c.line((12., 14.5), (12., 17.));
        }
        Reset => {
            c.arc(CENTER, 8.5, 155., -310.);
            c.path(&[(4., 3.), (4., 8.5), (9.5, 8.5)]);
        }
        Update => {
            c.arc(CENTER, 9., -60., 300.);
            c.line((12., 16.), (12., 6.));
            c.path(&[(8., 10.), (12., 6.), (16., 10.)]);
        }
        Search => {
            c.circle((10., 10.), 6.5);
            c.line((14.6, 14.6), (20., 20.));
        }
        Close => cross(c, 6.),
        Plus => plus(c, CENTER, 7.),
        Minus => c.line((5., 12.), (19., 12.)),
        Check => {
            c.path(&[(4., 12.), (9.5, 17.5), (20., 7.)]);
            if !c.small {
                c.weight(2.25).line((9.5, 17.5), (20., 7.));
            }
        }
        ChevronUp | ChevronDown | ChevronLeft | ChevronRight => {
            let points = [(6., 9.), (12., 15.), (18., 9.)].map(|(x, y)| match icon {
                ChevronUp => (x, 24. - y),
                ChevronLeft => (24. - y, x),
                ChevronRight => (y, x),
                _ => (x, y),
            });
            c.path(&points);
        }
        More => {
            for x in [5., 12., 19.] {
                c.disc((x, 12.), 1.7);
            }
        }
        Refresh => {
            c.arc(CENTER, 8.5, 197., 139.);
            c.path(&[(20., 3.), (20., 8.5), (14.5, 8.5)]);
            accent.arc(CENTER, 8.5, 17., 139.);
            accent.path(&[(4., 21.), (4., 15.5), (9.5, 15.5)]);
        }
        Play => play(c, [(6.5, 4.), (20., 12.), (6.5, 20.)]),
        Pause => {
            c.solid((5., 4.), (10., 20.), 1.5);
            c.solid((14., 4.), (19., 20.), 1.5);
        }
        Stop => c.solid((4., 4.), (20., 20.), 3.),
        Quit => {
            c.path(&[
                (11., 3.),
                (6., 3.),
                (3.5, 5.5),
                (3.5, 18.5),
                (6., 21.),
                (11., 21.),
            ]);
            c.line((10., 12.), (21., 12.));
            c.path(&[(16., 7.), (21., 12.), (16., 17.)]);
        }
    }
}

fn plus(c: Canvas<'_>, (x, y): Point, r: f32) {
    c.line((x - r, y), (x + r, y));
    c.line((x, y - r), (x, y + r));
}

fn cross(c: Canvas<'_>, r: f32) {
    c.line((12. - r, 12. - r), (12. + r, 12. + r));
    c.line((12. - r, 12. + r), (12. + r, 12. - r));
}

// Independent round-ended edges avoid protruding miters at acute corners.
fn rounded_polygon(c: Canvas<'_>, points: &[Point]) {
    let mut previous = points[points.len() - 1];
    for &p in points {
        let end = c.point(p);
        c.painter.line_segment([c.point(previous), end], c.stroke);
        c.painter
            .circle_filled(end, c.stroke.width * 0.5, c.stroke.color);
        previous = p;
    }
}

fn play(c: Canvas<'_>, points: [Point; 3]) {
    c.painter.add(Shape::convex_polygon(
        points.map(|p| c.point(p)).to_vec(),
        c.stroke.color,
        Stroke::NONE,
    ));
    rounded_polygon(c.weight(1.4), &points);
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{
        Context, LayerId,
        epaint::{ClippedShape, Primitive},
        pos2,
    };

    const ALL: &[Icon] = &[
        Icon::Power,
        Icon::Connected,
        Icon::Connecting,
        Icon::Warning,
        Icon::Shield,
        Icon::ShieldCheck,
        Icon::CheckCircle,
        Icon::XCircle,
        Icon::Home,
        Icon::Profiles,
        Icon::Subscription,
        Icon::Route,
        Icon::Activity,
        Icon::Settings,
        Icon::Proxy,
        Icon::Tunnel,
        Icon::Network,
        Icon::Globe,
        Icon::Dns,
        Icon::Bypass,
        Icon::SwitchServer,
        Icon::AppWindow,
        Icon::Eye,
        Icon::List,
        Icon::SpeedGauge,
        Icon::Latency,
        Icon::Download,
        Icon::Upload,
        Icon::TrafficDown,
        Icon::TrafficUp,
        Icon::Chart,
        Icon::Timer,
        Icon::Clock,
        Icon::Log,
        Icon::Star,
        Icon::Folder,
        Icon::FolderOpen,
        Icon::FolderAdd,
        Icon::Archive,
        Icon::File,
        Icon::Files,
        Icon::FileAdd,
        Icon::FileDownload,
        Icon::Clipboard,
        Icon::Copy,
        Icon::Import,
        Icon::Share,
        Icon::Edit,
        Icon::Trash,
        Icon::Broom,
        Icon::Qr,
        Icon::CategoryGlobe,
        Icon::CategoryBypass,
        Icon::CategoryGaming,
        Icon::CategoryVideo,
        Icon::CategoryRocket,
        Icon::CategoryBolt,
        Icon::CategoryAi,
        Icon::Brush,
        Icon::Image,
        Icon::Keyboard,
        Icon::Key,
        Icon::Lock,
        Icon::Reset,
        Icon::Update,
        Icon::External,
        Icon::Info,
        Icon::Search,
        Icon::Clear,
        Icon::Close,
        Icon::Plus,
        Icon::Minus,
        Icon::Check,
        Icon::ChevronUp,
        Icon::ChevronDown,
        Icon::ChevronLeft,
        Icon::ChevronRight,
        Icon::ArrowUp,
        Icon::ArrowDown,
        Icon::ArrowLeft,
        Icon::More,
        Icon::Refresh,
        Icon::Play,
        Icon::Pause,
        Icon::Stop,
        Icon::Quit,
    ];

    fn shapes(
        ctx: &Context,
        icon: Icon,
        rect: Rect,
        style: IconStyle,
        clip: Rect,
    ) -> Vec<ClippedShape> {
        ctx.run(Default::default(), |ctx| {
            let painter = ctx
                .layer_painter(LayerId::background())
                .with_clip_rect(clip);
            paint(&painter, rect, icon, style);
        })
        .shapes
    }

    fn square(side: f32) -> Rect {
        Rect::from_center_size(pos2(40., 40.), vec2(side, side))
    }

    fn render(ctx: &Context, icon: Icon, side: f32, style: IconStyle) -> Vec<Shape> {
        let rect = square(side);
        let shapes = shapes(ctx, icon, rect, style, Rect::EVERYTHING);
        assert!(!shapes.is_empty(), "{icon:?} at {side}");
        // Allow the stroke and egui's antialias fringe, including subpixel snapping.
        let stroke_pad = (side * 1.5 / 24.).max(1.) + 1.;
        let bounds = rect.expand(stroke_pad);
        for s in &shapes {
            let extent = s.shape.visual_bounding_rect();
            assert!(
                extent.is_finite() && bounds.contains_rect(extent),
                "{icon:?} at {side}: {extent:?}"
            );
            assert!(!matches!(s.shape, Shape::Text(_) | Shape::Noop));
        }
        let primitives = ctx.tessellate(shapes.clone(), ctx.pixels_per_point());
        assert!(!primitives.is_empty(), "{icon:?} at {side}");
        for primitive in primitives {
            let Primitive::Mesh(mesh) = primitive.primitive else {
                panic!("expected mesh for {icon:?}")
            };
            assert!(mesh.is_valid() && !mesh.indices.is_empty());
            assert!(mesh.vertices.iter().any(|v| v.color.a() > 0));
            for v in mesh.vertices {
                assert!(
                    v.pos.is_finite() && v.uv.is_finite() && bounds.contains(v.pos),
                    "{icon:?} at {side}: {v:?} outside {bounds:?}"
                );
            }
        }
        shapes.into_iter().map(|s| s.shape).collect()
    }

    #[test]
    fn every_icon_tessellates_inside_its_bounds() {
        let ctx = Context::default();
        for &icon in ALL {
            for side in [10., 14., 16., 18., 22., 24., 28., 36.] {
                for (active, high_contrast) in
                    [(false, false), (true, false), (false, true), (true, true)]
                {
                    render(
                        &ctx,
                        icon,
                        side,
                        IconStyle {
                            active,
                            high_contrast,
                            anim_phase: 0.37,
                            ..Default::default()
                        },
                    );
                }
            }
        }
    }

    #[test]
    fn category_silhouettes_are_distinct() {
        let ctx = Context::default();
        for side in [12., 16., 24.] {
            let mut seen = Vec::new();
            for category in [
                CategoryIcon::Globe,
                CategoryIcon::Bypass,
                CategoryIcon::Gaming,
                CategoryIcon::Video,
                CategoryIcon::Rocket,
                CategoryIcon::Bolt,
                CategoryIcon::Ai,
            ] {
                let shapes = render(&ctx, category.into(), side, IconStyle::default());
                assert!(!seen.contains(&shapes), "{category:?} at {side}");
                seen.push(shapes);
            }
        }
    }

    #[test]
    fn favorite_adds_an_opaque_triangulated_fill() {
        let ctx = Context::default();
        for high_contrast in [false, true] {
            let style = IconStyle {
                high_contrast,
                ..Default::default()
            };
            let outline = render(&ctx, Icon::Star, 18., style);
            let filled = render(
                &ctx,
                Icon::Star,
                18.,
                IconStyle {
                    active: true,
                    ..style
                },
            );
            assert!(!outline.iter().any(|s| matches!(s, Shape::Mesh(_))));
            assert!(filled.iter().any(|s| matches!(s,Shape::Mesh(m) if m.vertices.iter().all(|v| v.color == style.foreground))));
        }
    }

    #[test]
    fn high_contrast_removes_tint_and_strengthens_the_outline() {
        let ctx = Context::default();
        let style = IconStyle {
            secondary: Palette::LIGHT.tint,
            ..Default::default()
        };
        let frame = |style| {
            render(&ctx, Icon::CategoryVideo, 24., style)
                .into_iter()
                .find_map(|s| match s {
                    Shape::Rect(r) => Some(r),
                    _ => None,
                })
                .unwrap()
        };
        let normal = frame(style);
        let active = frame(IconStyle {
            active: true,
            ..style
        });
        let high = frame(IconStyle {
            high_contrast: true,
            ..style
        });
        assert!(normal.fill.a() > 0 && active.fill.a() > normal.fill.a());
        assert_eq!(high.fill, Color32::TRANSPARENT);
        assert!(high.stroke.width > normal.stroke.width);
        assert_eq!(high.stroke.color, style.foreground);
    }

    #[test]
    fn surface_contrast_uses_semantic_color_then_text_then_a_legible_fallback() {
        for p in [Palette::LIGHT, Palette::DARK] {
            assert_eq!(
                IconStyle::on_surface(&p, p.tint, p.selected, false).foreground,
                p.tint
            );
            assert_eq!(
                IconStyle::on_surface(&p, p.canvas, p.canvas, false).foreground,
                p.text
            );
            let style = IconStyle::on_surface(&p, p.text, p.text, true);
            assert!(style.high_contrast && contrast(style.foreground, p.text) >= 7.);
        }
    }

    #[test]
    fn culling_and_centered_square_fit() {
        let ctx = Context::default();
        let style = IconStyle::default();
        let rect = square(18.);
        let away = rect.translate(vec2(70., 0.));
        assert!(shapes(&ctx, Icon::Power, rect, style, away).is_empty());
        let wide = rect.expand2(vec2(8., 0.));
        let clip = rect.translate(vec2(5., 0.));
        let visible = shapes(&ctx, Icon::Power, rect, style, clip);
        assert!(!visible.is_empty());
        assert_eq!(visible, shapes(&ctx, Icon::Power, wide, style, clip));
    }

    #[test]
    fn transition_phase_is_periodic_and_optional() {
        let ctx = Context::default();
        let orbit = |anim_phase| {
            render(
                &ctx,
                Icon::Connecting,
                28.,
                IconStyle {
                    anim_phase,
                    ..Default::default()
                },
            )
        };
        assert_ne!(orbit(0.), orbit(0.25));
        assert_eq!(orbit(0.25), orbit(1.25));
        assert_eq!(orbit(0.), orbit(f32::NAN));
    }
}
