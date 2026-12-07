//! Document model: pages, shapes, connectors and their geometry (in page units, 96 per inch).

use eframe::egui::{Color32, Pos2, Rect, Vec2, pos2, vec2};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

pub const PX_PER_INCH: f32 = 96.0;
/// Width of a swimlane's title band.
pub const SWIMLANE_HEADER: f32 = 36.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ShapeKind {
    Rectangle,
    RoundedRect,
    Square,
    Ellipse,
    Circle,
    Triangle,
    RightTriangle,
    Diamond,
    Pentagon,
    Hexagon,
    Octagon,
    Star,
    Cross,
    Parallelogram,
    Trapezoid,
    // Flowchart
    Process,
    Decision,
    Terminator,
    Data,
    Document,
    MultiDocument,
    PredefinedProcess,
    ManualInput,
    Preparation,
    Database,
    OnPageRef,
    OffPageRef,
    Delay,
    Display,
    // Arrows
    ArrowRight,
    ArrowLeft,
    ArrowUp,
    ArrowDown,
    ArrowLeftRight,
    Chevron,
    Pentagon5Arrow,
    // Org chart / misc
    Person,
    Position,
    Container,
    // Cross-functional flowchart lane (title band on the left)
    Swimlane,
    Note,
    Callout,
    Cloud,
    // Network
    Switch,
    Router,
    Server,
    Monitor,
    Firewall,
    // Text block
    Text,
    // Imported outline/picture (Visio shapes, vendor icons)
    Custom,
}

impl ShapeKind {
    pub fn label(self) -> &'static str {
        use ShapeKind::*;
        match self {
            Rectangle => "Rectangle",
            RoundedRect => "Rounded rectangle",
            Square => "Square",
            Ellipse => "Ellipse",
            Circle => "Circle",
            Triangle => "Triangle",
            RightTriangle => "Right triangle",
            Diamond => "Diamond",
            Pentagon => "Pentagon",
            Hexagon => "Hexagon",
            Octagon => "Octagon",
            Star => "Star",
            Cross => "Cross",
            Parallelogram => "Parallelogram",
            Trapezoid => "Trapezoid",
            Process => "Process",
            Decision => "Decision",
            Terminator => "Start/End",
            Data => "Data",
            Document => "Document",
            MultiDocument => "Multiple documents",
            PredefinedProcess => "Subprocess",
            ManualInput => "Manual input",
            Preparation => "Preparation",
            Database => "Database",
            OnPageRef => "On-page reference",
            OffPageRef => "Off-page reference",
            Delay => "Delay",
            Display => "Display",
            ArrowRight => "Right arrow",
            ArrowLeft => "Left arrow",
            ArrowUp => "Up arrow",
            ArrowDown => "Down arrow",
            ArrowLeftRight => "Double arrow",
            Chevron => "Chevron",
            Pentagon5Arrow => "Block arrow",
            Person => "Person",
            Position => "Position",
            Container => "Container",
            Swimlane => "Swimlane",
            Note => "Note",
            Callout => "Callout",
            Cloud => "Cloud",
            Switch => "Switch",
            Router => "Router",
            Server => "Server",
            Monitor => "Workstation",
            Firewall => "Firewall",
            Text => "Text",
            Custom => "Custom shape",
        }
    }

    /// Default size when dropped, in page units.
    pub fn default_size(self) -> Vec2 {
        use ShapeKind::*;
        match self {
            Square | Circle | Star | Cross | Octagon | Pentagon | Hexagon => vec2(84.0, 84.0),
            OnPageRef => vec2(42.0, 42.0),
            OffPageRef => vec2(48.0, 54.0),
            Decision | Diamond => vec2(120.0, 84.0),
            ArrowUp | ArrowDown => vec2(60.0, 96.0),
            Person => vec2(60.0, 84.0),
            Position => vec2(150.0, 66.0),
            Container => vec2(288.0, 192.0),
            Swimlane => vec2(864.0, 144.0),
            Note => vec2(108.0, 96.0),
            Switch => vec2(96.0, 48.0),
            Router => vec2(78.0, 60.0),
            Server => vec2(60.0, 96.0),
            Monitor => vec2(84.0, 72.0),
            Firewall => vec2(84.0, 72.0),
            Text => vec2(120.0, 30.0),
            Custom => vec2(72.0, 72.0),
            Database => vec2(84.0, 96.0),
            _ => vec2(132.0, 72.0),
        }
    }

    pub fn default_text(self) -> String {
        use ShapeKind::*;
        match self {
            Decision => "Decision".into(),
            Terminator => "Start".into(),
            Process => "Process".into(),
            Position => "Name\nTitle".into(),
            Container => "Container".into(),
            Swimlane => "Lane".into(),
            Note => "Note".into(),
            Text => "Text".into(),
            _ => String::new(),
        }
    }

    /// Where the label sits: inside (default) or below the shape (for icons).
    pub fn label_below(self) -> bool {
        matches!(
            self,
            ShapeKind::Person | ShapeKind::Server | ShapeKind::Monitor | ShapeKind::Firewall | ShapeKind::Switch | ShapeKind::Router
        )
    }

    /// Container labels sit in a header band at the top.
    /// Shapes that hold other shapes (moving them carries their contents).
    pub fn is_container(self) -> bool {
        matches!(self, ShapeKind::Container | ShapeKind::Swimlane)
    }

    pub fn label_top(self) -> bool {
        matches!(self, ShapeKind::Container)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LinePattern {
    #[default]
    Solid,
    Dash,
    Dot,
    LongDash,
    DashDot,
}

impl LinePattern {
    pub const ALL: [LinePattern; 5] = [LinePattern::Solid, LinePattern::Dash, LinePattern::Dot, LinePattern::LongDash, LinePattern::DashDot];

    pub fn label(self) -> &'static str {
        match self {
            LinePattern::Solid => "Solid",
            LinePattern::Dash => "Dash",
            LinePattern::Dot => "Dot",
            LinePattern::LongDash => "Long dash",
            LinePattern::DashDot => "Dash-dot",
        }
    }

    /// Alternating dash and gap lengths, in line widths (dash, gap, dash, gap...), or None for a solid line.
    pub fn lengths(self) -> Option<&'static [f32]> {
        match self {
            LinePattern::Solid => None,
            LinePattern::Dash => Some(&[5.0, 3.0]),
            LinePattern::Dot => Some(&[1.0, 2.0]),
            LinePattern::LongDash => Some(&[10.0, 4.0]),
            LinePattern::DashDot => Some(&[6.0, 3.0, 1.0, 3.0]),
        }
    }

    /// The dash lengths and the gap lengths for a line `w` wide, as two lists.
    pub fn dashes_and_gaps(self, w: f32) -> Option<(Vec<f32>, Vec<f32>)> {
        let l = self.lengths()?;
        Some((l.iter().step_by(2).map(|x| x * w).collect(), l.iter().skip(1).step_by(2).map(|x| x * w).collect()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum HAlign {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Style {
    pub fill: Color32,
    pub line: Color32,
    pub line_width: f32,
    pub pattern: LinePattern,
    pub text_color: Color32,
    pub font_size: f32,
    pub bold: bool,
    pub italic: bool,
    pub align: HAlign,
    pub shadow: bool,
    pub no_fill: bool,
    pub no_line: bool,
    /// Second colour of a gradient fill (the fill colour is the first); None is a plain fill.
    #[serde(default)]
    pub fill2: Option<Color32>,
    /// Gradient runs top to bottom (otherwise left to right).
    #[serde(default = "gradient_down")]
    pub grad_vertical: bool,
    /// How far the shadow falls: 0 small, 1 medium, 2 large.
    #[serde(default)]
    pub shadow_size: u8,
    /// Hatch pattern over the fill (0 none; see `FILL_PATTERNS`). Its ink is `fill2`, or the line colour.
    #[serde(default)]
    pub fill_pattern: u8,
    /// Which font (see `fonts::CATALOGUE`); 0 is the default.
    #[serde(default)]
    pub font: u8,
    /// Effects (0 none, 1 small, 2 medium, 3 large): a halo, a faded edge, a raised edge, a block behind.
    #[serde(default)]
    pub glow: u8,
    #[serde(default)]
    pub soft_edge: u8,
    #[serde(default)]
    pub bevel: u8,
    #[serde(default)]
    pub depth: u8,
    /// A faint upside-down copy under the shape.
    #[serde(default)]
    pub reflection: bool,
}

pub const FILL_PATTERNS: [&str; 8] = ["Solid", "Horizontal lines", "Vertical lines", "Diagonal lines /", "Diagonal lines \\", "Cross-hatch", "Grid", "Dots"];

fn gradient_down() -> bool {
    true
}

impl Style {
    /// How far a shadow is offset, in page pixels.
    pub fn shadow_offset(&self) -> f32 {
        [4.0, 8.0, 12.0][self.shadow_size.min(2) as usize]
    }
}

impl Default for Style {
    fn default() -> Self {
        Style {
            fill: Color32::from_rgb(0x5B, 0x9B, 0xD5),
            line: Color32::from_rgb(0x41, 0x71, 0x9C),
            line_width: 1.0,
            pattern: LinePattern::Solid,
            text_color: Color32::WHITE,
            font_size: 12.0,
            bold: false,
            italic: false,
            align: HAlign::Center,
            shadow: false,
            no_fill: false,
            no_line: false,
            fill2: None,
            grad_vertical: true,
            shadow_size: 0,
            fill_pattern: 0,
            font: 0,
            glow: 0,
            soft_edge: 0,
            bevel: 0,
            depth: 0,
            reflection: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Shape {
    pub id: u64,
    pub kind: ShapeKind,
    /// Center position on the page.
    pub center: Pos2,
    pub size: Vec2,
    /// Rotation in degrees, clockwise.
    pub angle: f32,
    pub text: String,
    pub style: Style,
    #[serde(default)]
    pub group: Option<u64>,
    #[serde(default)]
    pub flip_x: bool,
    #[serde(default)]
    pub flip_y: bool,
    /// Outline paths for imported shapes, in coordinates normalised to -0.5..0.5 (y down).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<GeomPath>,
    /// Pictures placed inside the shape, also normalised.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<ImagePart>,
    /// Put the label underneath the shape (icons).
    #[serde(default)]
    pub text_below: bool,
    /// Shape data: custom fields such as IP address or serial number.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub data: Vec<DataField>,
    /// Layer this shape belongs to (see `Page::layers`).
    #[serde(default)]
    pub layer: Option<u32>,
    /// Opens the page with this name when the shape is clicked (a Visio hyperlink to a page).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_link: Option<String>,
    /// A web page, SSH session or mail address the shape opens (a Visio hyperlink).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_url: Option<String>,
    /// Further web, SSH or mail addresses of the shape (a shape may have several hyperlinks, as in Visio); each passes the same check as `link_url`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more_links: Vec<String>,
    /// The named style this shape was given (see `Document::named_styles`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style_name: Option<String>,
    /// What can't be changed: position, size, text.
    #[serde(default, skip_serializing_if = "Lock::is_none")]
    pub lock: Lock,
    /// Extra attach points of your own, as fractions of the size from the shape's middle
    /// (so they move, turn and resize with the shape).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub custom_points: Vec<Pos2>,
    /// A name for each of those points (a port such as "Gi1/0/1"), in the same order; it may be shorter than the
    /// points, and a missing or empty name means the point has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub custom_point_names: Vec<String>,
    /// Rich text: how each character of `text` differs from the shape's style, one entry per character. Empty (or the
    /// wrong length, after the text was changed elsewhere) means the label is plain.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rich: Vec<CharStyle>,
    /// A bullet in front of every line of the label.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bullets: bool,
    /// Which bullet: 0 a dot, 1 a dash, 2 a chevron, 3 a star (see `richtext::BULLETS`).
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub bullet_style: u8,
    /// A number (1. 2. 3.) in front of every line of the label (instead of bullets).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub numbered: bool,
    /// How far the label is moved in from the left, in steps of 14 pixels.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub indent: u8,
    /// Space between lines as a multiple of normal (0 means normal).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub line_spacing: f32,
    /// ShapeSheet formulas by cell name ("Width", "Fill", "Data.Free"...): worked out again whenever anything they use changes.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub formulas: std::collections::BTreeMap<String, String>,
    /// Resizing keeps the width-to-height proportions.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_ratio: bool,
    /// The shape grows and shrinks to fit its label.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub autosize: bool,
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

fn is_zero_u8(v: &u8) -> bool {
    *v == 0
}

/// How one character of a label differs from the shape's own text style (rich text).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CharStyle {
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
    #[serde(default)]
    pub underline: bool,
    #[serde(default)]
    pub strike: bool,
    /// Typewriter lettering.
    #[serde(default)]
    pub mono: bool,
    #[serde(default)]
    pub color: Option<Color32>,
    /// Font size in points, instead of the shape's.
    #[serde(default)]
    pub size: Option<f32>,
    /// Raised (1) or lowered (-1) and smaller: superscript and subscript.
    #[serde(default)]
    pub script: i8,
}

impl CharStyle {
    pub fn is_plain(&self) -> bool {
        *self == CharStyle::default()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Lock {
    #[serde(default)]
    pub pos: bool,
    #[serde(default)]
    pub size: bool,
    #[serde(default)]
    pub text: bool,
}

impl Lock {
    pub fn is_none(&self) -> bool {
        !(self.pos || self.size || self.text)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DataField {
    pub label: String,
    pub value: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Layer {
    pub id: u32,
    pub name: String,
    pub visible: bool,
    pub locked: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Comment {
    pub id: u64,
    /// Where the marker sits on the page.
    pub pos: Pos2,
    pub text: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub resolved: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GeomPath {
    pub pts: Vec<Pos2>,
    pub closed: bool,
    pub fill: bool,
    pub line: bool,
    /// Own colours for parts of a flattened group; None uses the shape's style.
    #[serde(default)]
    pub fill_color: Option<Color32>,
    #[serde(default)]
    pub line_color: Option<Color32>,
    #[serde(default)]
    pub line_width: Option<f32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImagePart {
    /// Key into `Document::images`.
    pub key: String,
    /// min x, min y, max x, max y, normalised.
    pub rect: [f32; 4],
}

/// What to call a device in messages and lists: its Hostname field, else the first line of its text, else its kind.
pub fn name_of(s: &Shape) -> String {
    s.data
        .iter()
        .find(|d| d.label.eq_ignore_ascii_case("hostname") && !d.value.trim().is_empty())
        .map(|d| d.value.trim().to_string())
        .or_else(|| Some(s.text.lines().next().unwrap_or("").trim().to_string()).filter(|t| !t.is_empty()))
        .unwrap_or_else(|| s.kind.label().to_string())
}

impl Shape {
    pub fn new(id: u64, kind: ShapeKind, center: Pos2) -> Self {
        let mut style = Style::default();
        match kind {
            ShapeKind::Text => {
                style.no_fill = true;
                style.no_line = true;
                style.text_color = Color32::from_gray(30);
            }
            ShapeKind::Swimlane => {
                style.fill = Color32::from_rgb(0xFA, 0xFB, 0xFD);
                style.line = Color32::from_rgb(0x9A, 0xA8, 0xBA);
                style.text_color = Color32::from_rgb(0x2F, 0x4F, 0x75);
                style.font_size = 13.0;
                style.bold = true;
            }
            ShapeKind::Container => {
                style.fill = Color32::from_rgb(0xF3, 0xF6, 0xFA);
                style.line = Color32::from_rgb(0x8E, 0xA9, 0xC9);
                style.text_color = Color32::from_rgb(0x2F, 0x4F, 0x75);
            }
            ShapeKind::Note => {
                style.fill = Color32::from_rgb(0xFF, 0xF2, 0x9E);
                style.line = Color32::from_rgb(0xC9, 0xB0, 0x3A);
                style.text_color = Color32::from_gray(40);
            }
            k if k.label_below() => {
                style.text_color = Color32::from_gray(30);
            }
            _ => {}
        }
        Shape {
            id,
            kind,
            center,
            size: kind.default_size(),
            angle: 0.0,
            text: kind.default_text(),
            style,
            group: None,
            flip_x: false,
            flip_y: false,
            paths: Vec::new(),
            images: Vec::new(),
            text_below: false,
            data: Vec::new(),
            layer: None,
            page_link: None,
            link_url: None,
            more_links: Vec::new(),
            style_name: None,
            custom_points: Vec::new(),
            custom_point_names: Vec::new(),
            rich: Vec::new(),
            bullets: false,
            bullet_style: 0,
            numbered: false,
            indent: 0,
            line_spacing: 0.0,
            formulas: Default::default(),
            keep_ratio: false,
            autosize: false,
            lock: Lock::default(),
        }
    }

    pub fn label_below(&self) -> bool {
        self.kind.label_below() || self.text_below
    }

    pub fn local_rect(&self) -> Rect {
        Rect::from_center_size(Pos2::ZERO, self.size)
    }

    fn rot(&self) -> (f32, f32) {
        let a = self.angle.to_radians();
        (a.sin(), a.cos())
    }

    /// Local (unrotated, centered) -> page coordinates.
    pub fn to_page(&self, p: Pos2) -> Pos2 {
        let (s, c) = self.rot();
        let x = if self.flip_x { -p.x } else { p.x };
        let y = if self.flip_y { -p.y } else { p.y };
        pos2(self.center.x + x * c - y * s, self.center.y + x * s + y * c)
    }

    /// Page -> local coordinates.
    pub fn to_local(&self, p: Pos2) -> Pos2 {
        let (s, c) = self.rot();
        let d = p - self.center;
        let x = d.x * c + d.y * s;
        let y = -d.x * s + d.y * c;
        pos2(
            if self.flip_x { -x } else { x },
            if self.flip_y { -y } else { y },
        )
    }

    /// Axis-aligned bounds on the page.
    pub fn bounds(&self) -> Rect {
        let r = self.local_rect();
        let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()];
        let mut b = Rect::NOTHING;
        for p in pts {
            b.extend_with(self.to_page(p));
        }
        b
    }

    pub fn contains(&self, p: Pos2) -> bool {
        let l = self.to_local(p);
        let r = self.local_rect().expand(3.0);
        if !r.contains(l) {
            return false;
        }
        match self.kind {
            ShapeKind::Ellipse | ShapeKind::Circle | ShapeKind::OnPageRef => {
                let rx = self.size.x / 2.0 + 3.0;
                let ry = self.size.y / 2.0 + 3.0;
                (l.x / rx).powi(2) + (l.y / ry).powi(2) <= 1.0
            }
            // Containers are only grabbed by their border/header so shapes inside stay clickable.
            ShapeKind::Container => {
                let inner = Rect::from_min_max(
                    pos2(r.min.x + 10.0, r.min.y + 30.0),
                    pos2(r.max.x - 10.0, r.max.y - 10.0),
                );
                !inner.contains(l)
            }
            ShapeKind::Swimlane => {
                let inner = Rect::from_min_max(pos2(r.min.x + SWIMLANE_HEADER + 4.0, r.min.y + 6.0), pos2(r.max.x - 6.0, r.max.y - 6.0));
                !inner.contains(l)
            }
            _ => true,
        }
    }

    /// Connection points in local coordinates.
    pub fn local_connection_points(&self) -> Vec<Pos2> {
        let r = self.local_rect();
        let c = r.center();
        let mut v = vec![
            pos2(c.x, r.min.y),
            pos2(r.max.x, c.y),
            pos2(c.x, r.max.y),
            pos2(r.min.x, c.y),
        ];
        if self.kind == ShapeKind::Triangle {
            v[1] = pos2(r.max.x - r.width() / 4.0, c.y);
            v[3] = pos2(r.min.x + r.width() / 4.0, c.y);
        }
        // Your own points come after the four sides.
        v.extend(self.custom_points.iter().take(crate::limits::MAX_CUSTOM_POINTS).filter(|p| p.x.is_finite() && p.y.is_finite()).map(|p| pos2(c.x + p.x * self.size.x, c.y + p.y * self.size.y)));
        v
    }

    /// The name of connection point `idx` (counting the four sides first), if it is one of your own and has one.
    pub fn point_name(&self, idx: usize) -> Option<&str> {
        idx.checked_sub(4).and_then(|i| self.custom_point_names.get(i)).map(|n| n.as_str()).filter(|n| !n.trim().is_empty())
    }

    /// The fractions (from the middle) of a page position, kept inside the shape.
    pub fn point_fractions(&self, p: Pos2) -> Pos2 {
        let l = self.to_local(p);
        let (w, h) = (self.size.x.max(1.0), self.size.y.max(1.0));
        pos2((l.x / w).clamp(-0.5, 0.5), (l.y / h).clamp(-0.5, 0.5))
    }

    /// Index (in `connection_points`) of the custom point nearest `p` within `tol`, if any.
    pub fn custom_point_near(&self, p: Pos2, tol: f32) -> Option<usize> {
        let pts = self.connection_points();
        (4..pts.len()).filter(|i| pts[*i].distance(p) <= tol).min_by(|a, b| pts[*a].distance(p).total_cmp(&pts[*b].distance(p)))
    }

    pub fn connection_points(&self) -> Vec<Pos2> {
        self.local_connection_points()
            .into_iter()
            .map(|p| self.to_page(p))
            .collect()
    }

    /// Page position of an outline spot given as fractions of the size from the centre.
    pub fn edge_point(&self, fx: f32, fy: f32) -> Pos2 {
        self.to_page(pos2(fx * self.size.x, fy * self.size.y))
    }

    /// Outward direction (page space) at an outline spot: the side of the box it sits on.
    pub fn edge_dir(&self, fx: f32, fy: f32) -> Vec2 {
        let local = if fx.abs() >= fy.abs() { vec2(fx.signum(), 0.0) } else { vec2(0.0, fy.signum()) };
        let local = if local == Vec2::ZERO { vec2(0.0, -1.0) } else { local };
        let p0 = self.to_page(Pos2::ZERO);
        (self.to_page(local.to_pos2()) - p0).normalized()
    }

    /// The point on this shape's outline closest to `p` (page space): where it is, how far
    /// away, and the (fx, fy) fractions that glue to it.
    pub fn nearest_edge(&self, p: Pos2) -> (Pos2, f32, f32, f32) {
        let l = self.to_local(p);
        let (outline, _) = self.outline();
        let mut best = (f32::MAX, l);
        for (i, a) in outline.iter().enumerate() {
            let b = outline[(i + 1) % outline.len()];
            let ab = b - *a;
            let len2 = ab.length_sq();
            let t = if len2 > 0.0 { ((l - *a).dot(ab) / len2).clamp(0.0, 1.0) } else { 0.0 };
            let q = *a + ab * t;
            let d = q.distance(l);
            if d < best.0 {
                best = (d, q);
            }
        }
        let (d, q) = best;
        let (w, h) = (self.size.x.max(1.0), self.size.y.max(1.0));
        (self.to_page(q), d, q.x / w, q.y / h)
    }

    /// Outward direction (page space) of connection point i.
    pub fn connection_dir(&self, i: usize) -> Vec2 {
        let local = match i {
            0 => vec2(0.0, -1.0),
            1 => vec2(1.0, 0.0),
            2 => vec2(0.0, 1.0),
            3 => vec2(-1.0, 0.0),
            // A point of your own leaves along the side it is nearest to.
            n => match self.custom_points.get(n - 4) {
                Some(p) if p.x.abs() >= p.y.abs() => vec2(if p.x >= 0.0 { 1.0 } else { -1.0 }, 0.0),
                Some(p) => vec2(0.0, if p.y >= 0.0 { 1.0 } else { -1.0 }),
                None => vec2(0.0, -1.0),
            },
        };
        let p0 = self.to_page(Pos2::ZERO);
        let p1 = self.to_page(local.to_pos2());
        (p1 - p0).normalized()
    }

    /// Outline polygons in local coordinates. The first is the main outline;
    /// extra ones are decoration lines (drawn as open polylines).
    pub fn outline(&self) -> (Vec<Pos2>, Vec<Vec<Pos2>>) {
        outline_for(self.kind, self.size)
    }
}

fn ellipse_pts(c: Pos2, rx: f32, ry: f32, a0: f32, a1: f32, n: usize) -> Vec<Pos2> {
    (0..=n)
        .map(|i| {
            let t = a0 + (a1 - a0) * i as f32 / n as f32;
            pos2(c.x + rx * t.cos(), c.y + ry * t.sin())
        })
        .collect()
}

fn regular(n: usize, w: f32, h: f32, start: f32) -> Vec<Pos2> {
    (0..n)
        .map(|i| {
            let t = start + TAU * i as f32 / n as f32;
            pos2(w / 2.0 * t.cos(), h / 2.0 * t.sin())
        })
        .collect()
}

fn rounded_rect(r: Rect, rad: f32) -> Vec<Pos2> {
    let rad = rad.min(r.width() / 2.0).min(r.height() / 2.0);
    let mut v = Vec::new();
    v.extend(ellipse_pts(pos2(r.max.x - rad, r.min.y + rad), rad, rad, -PI / 2.0, 0.0, 6));
    v.extend(ellipse_pts(pos2(r.max.x - rad, r.max.y - rad), rad, rad, 0.0, PI / 2.0, 6));
    v.extend(ellipse_pts(pos2(r.min.x + rad, r.max.y - rad), rad, rad, PI / 2.0, PI, 6));
    v.extend(ellipse_pts(pos2(r.min.x + rad, r.min.y + rad), rad, rad, PI, 1.5 * PI, 6));
    v
}

pub fn outline_for(kind: ShapeKind, size: Vec2) -> (Vec<Pos2>, Vec<Vec<Pos2>>) {
    use ShapeKind::*;
    let r = Rect::from_center_size(Pos2::ZERO, size);
    let (w, h) = (size.x, size.y);
    let (l, t, rr, b) = (r.min.x, r.min.y, r.max.x, r.max.y);
    let rect = vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()];
    let mut deco: Vec<Vec<Pos2>> = Vec::new();
    let main = match kind {
        Rectangle | Square | Process | Text | Position | Custom => rect,
        Container => {
            deco.push(vec![pos2(l, t + 26.0), pos2(rr, t + 26.0)]);
            rect
        }
        Swimlane => {
            deco.push(vec![pos2(l + SWIMLANE_HEADER, t), pos2(l + SWIMLANE_HEADER, b)]);
            rect
        }
        RoundedRect => rounded_rect(r, 12.0),
        Ellipse | Circle | OnPageRef => {
            let mut v = ellipse_pts(Pos2::ZERO, w / 2.0, h / 2.0, 0.0, TAU, 48);
            v.pop();
            v
        }
        Triangle => vec![pos2(0.0, t), pos2(rr, b), pos2(l, b)],
        RightTriangle => vec![pos2(l, t), pos2(rr, b), pos2(l, b)],
        Diamond | Decision => vec![pos2(0.0, t), pos2(rr, 0.0), pos2(0.0, b), pos2(l, 0.0)],
        Pentagon => regular(5, w, h, -PI / 2.0),
        Hexagon => regular(6, w, h, 0.0),
        Octagon => regular(8, w, h, PI / 8.0),
        Star => (0..10)
            .map(|i| {
                let t = -PI / 2.0 + TAU * i as f32 / 10.0;
                let k = if i % 2 == 0 { 0.5 } else { 0.2 };
                pos2(w * k * t.cos(), h * k * t.sin() + h * 0.05)
            })
            .collect(),
        Cross => {
            let (ax, ay) = (w / 6.0, h / 6.0);
            vec![
                pos2(-ax, t),
                pos2(ax, t),
                pos2(ax, -ay),
                pos2(rr, -ay),
                pos2(rr, ay),
                pos2(ax, ay),
                pos2(ax, b),
                pos2(-ax, b),
                pos2(-ax, ay),
                pos2(l, ay),
                pos2(l, -ay),
                pos2(-ax, -ay),
            ]
        }
        Parallelogram | Data => {
            let o = w * 0.15;
            vec![pos2(l + o, t), pos2(rr, t), pos2(rr - o, b), pos2(l, b)]
        }
        Trapezoid => {
            let o = w * 0.18;
            vec![pos2(l + o, t), pos2(rr - o, t), pos2(rr, b), pos2(l, b)]
        }
        Terminator => {
            let rad = h / 2.0;
            let mut v = ellipse_pts(pos2(rr - rad, 0.0), rad, rad, -PI / 2.0, PI / 2.0, 16);
            v.extend(ellipse_pts(pos2(l + rad, 0.0), rad, rad, PI / 2.0, 1.5 * PI, 16));
            v
        }
        Document | MultiDocument => {
            let wave = h * 0.1;
            let mut v = vec![pos2(l, t), pos2(rr, t)];
            for i in 0..=24 {
                let f = i as f32 / 24.0;
                let x = rr - f * w;
                let y = b - wave - wave * (f * TAU).sin();
                v.push(pos2(x, y));
            }
            if kind == MultiDocument {
                deco.push(vec![pos2(l + 6.0, t - 6.0), pos2(rr + 6.0, t - 6.0), pos2(rr + 6.0, b - 2.0 * wave)]);
                deco.push(vec![pos2(l + 12.0, t - 12.0), pos2(rr + 12.0, t - 12.0), pos2(rr + 12.0, b - 2.5 * wave)]);
            }
            v
        }
        PredefinedProcess => {
            let o = w * 0.1;
            deco.push(vec![pos2(l + o, t), pos2(l + o, b)]);
            deco.push(vec![pos2(rr - o, t), pos2(rr - o, b)]);
            rect
        }
        ManualInput => vec![pos2(l, t + h * 0.25), pos2(rr, t), pos2(rr, b), pos2(l, b)],
        Preparation => {
            let o = w * 0.15;
            vec![pos2(l + o, t), pos2(rr - o, t), pos2(rr, 0.0), pos2(rr - o, b), pos2(l + o, b), pos2(l, 0.0)]
        }
        Database => {
            let ry = h * 0.12;
            let mut v = ellipse_pts(pos2(0.0, t + ry), w / 2.0, ry, PI, TAU, 20);
            v.extend(ellipse_pts(pos2(0.0, b - ry), w / 2.0, ry, 0.0, PI, 20));
            deco.push(ellipse_pts(pos2(0.0, t + ry), w / 2.0, ry, 0.0, PI, 20));
            v
        }
        OffPageRef => vec![pos2(l, t), pos2(rr, t), pos2(rr, b - h * 0.3), pos2(0.0, b), pos2(l, b - h * 0.3)],
        Delay => {
            let rad = h / 2.0;
            let mut v = vec![pos2(l, t)];
            v.extend(ellipse_pts(pos2(rr - rad, 0.0), rad, rad, -PI / 2.0, PI / 2.0, 20));
            v.push(pos2(l, b));
            v
        }
        Display => {
            let rad = h / 2.0;
            let mut v = vec![pos2(l, 0.0), pos2(l + w * 0.18, t)];
            v.extend(ellipse_pts(pos2(rr - rad * 0.6, 0.0), rad * 0.6, rad, -PI / 2.0, PI / 2.0, 20));
            v.push(pos2(l + w * 0.18, b));
            v
        }
        ArrowRight | ArrowLeft | ArrowUp | ArrowDown => {
            // Build a right arrow in a w x h box, then rotate for other directions.
            let (aw, ah) = if matches!(kind, ArrowUp | ArrowDown) { (h, w) } else { (w, h) };
            let head = (aw * 0.4).min(ah);
            let shaft = ah * 0.25;
            let al = -aw / 2.0;
            let ar = aw / 2.0;
            let base = vec![
                pos2(al, -shaft),
                pos2(ar - head, -shaft),
                pos2(ar - head, -ah / 2.0),
                pos2(ar, 0.0),
                pos2(ar - head, ah / 2.0),
                pos2(ar - head, shaft),
                pos2(al, shaft),
            ];
            base.into_iter()
                .map(|p| match kind {
                    ArrowLeft => pos2(-p.x, p.y),
                    ArrowDown => pos2(-p.y, p.x),
                    ArrowUp => pos2(p.y, -p.x),
                    _ => p,
                })
                .collect()
        }
        ArrowLeftRight => {
            let head = (w * 0.25).min(h);
            let shaft = h * 0.25;
            vec![
                pos2(l, 0.0),
                pos2(l + head, t),
                pos2(l + head, -shaft),
                pos2(rr - head, -shaft),
                pos2(rr - head, t),
                pos2(rr, 0.0),
                pos2(rr - head, b),
                pos2(rr - head, shaft),
                pos2(l + head, shaft),
                pos2(l + head, b),
            ]
        }
        Chevron => {
            let o = (w * 0.3).min(h * 0.6);
            vec![pos2(l, t), pos2(rr - o, t), pos2(rr, 0.0), pos2(rr - o, b), pos2(l, b), pos2(l + o, 0.0)]
        }
        Pentagon5Arrow => {
            let o = (w * 0.3).min(h * 0.6);
            vec![pos2(l, t), pos2(rr - o, t), pos2(rr, 0.0), pos2(rr - o, b), pos2(l, b)]
        }
        Person => {
            // Head circle as decoration; body as main outline.
            let head_r = w.min(h) * 0.22;
            let hc = pos2(0.0, t + head_r);
            let mut head = ellipse_pts(hc, head_r, head_r, 0.0, TAU, 28);
            head.pop();
            deco.push(head);
            let bt = t + head_r * 2.0 + 3.0;
            let mut v = ellipse_pts(pos2(0.0, bt + w * 0.4), w / 2.0, w * 0.4, PI, TAU, 20);
            v.push(pos2(rr, b));
            v.push(pos2(l, b));
            v
        }
        Note => {
            let f = w.min(h) * 0.18;
            deco.push(vec![pos2(rr - f, b), pos2(rr - f, b - f), pos2(rr, b - f)]);
            vec![pos2(l, t), pos2(rr, t), pos2(rr, b - f), pos2(rr - f, b), pos2(l, b)]
        }
        Callout => {
            let bh = h * 0.75;
            vec![
                pos2(l, t),
                pos2(rr, t),
                pos2(rr, t + bh),
                pos2(l + w * 0.4, t + bh),
                pos2(l + w * 0.2, b),
                pos2(l + w * 0.25, t + bh),
                pos2(l, t + bh),
            ]
        }
        Cloud => {
            let bumps = [
                (pos2(-0.25, 0.15), 0.28, 0.32),
                (pos2(-0.33, -0.05), 0.18, 0.25),
                (pos2(-0.12, -0.22), 0.22, 0.28),
                (pos2(0.15, -0.2), 0.22, 0.3),
                (pos2(0.33, 0.0), 0.18, 0.28),
                (pos2(0.22, 0.2), 0.25, 0.28),
            ];
            // Sample a union outline by marching rays from the center.
            (0..72)
                .map(|i| {
                    let a = TAU * i as f32 / 72.0;
                    let d = vec2(a.cos(), a.sin());
                    let mut best = 0.0f32;
                    for (c, rx, ry) in bumps {
                        // Solve |c + t d| in ellipse (rx, ry) for largest t.
                        let (cx, cy) = (c.x, c.y);
                        let aa = (d.x / rx).powi(2) + (d.y / ry).powi(2);
                        let bb = 2.0 * (cx * d.x / rx / rx + cy * d.y / ry / ry);
                        let cc = (cx / rx).powi(2) + (cy / ry).powi(2) - 1.0;
                        let disc = bb * bb - 4.0 * aa * cc;
                        if disc >= 0.0 {
                            let tt = (-bb + disc.sqrt()) / (2.0 * aa);
                            best = best.max(tt);
                        }
                    }
                    let best = best.min(0.5);
                    pos2(d.x * best * w, d.y * best * h)
                })
                .collect()
        }
        Switch => {
            // Generic switch: a flat box with traffic arrows running both ways.
            let arrow = |y: f32, right: bool, deco: &mut Vec<Vec<Pos2>>| {
                let (x0, x1) = (l + w * 0.2, rr - w * 0.2);
                let ah = h * 0.12;
                if right {
                    deco.push(vec![pos2(x0, y), pos2(x1, y)]);
                    deco.push(vec![pos2(x1 - ah * 1.3, y - ah), pos2(x1, y), pos2(x1 - ah * 1.3, y + ah)]);
                } else {
                    deco.push(vec![pos2(x1, y), pos2(x0, y)]);
                    deco.push(vec![pos2(x0 + ah * 1.3, y - ah), pos2(x0, y), pos2(x0 + ah * 1.3, y + ah)]);
                }
            };
            arrow(-h * 0.2, true, &mut deco);
            arrow(h * 0.2, false, &mut deco);
            rounded_rect(r, 5.0)
        }
        Router => {
            // Generic router: a round body with arrows in and out on both axes.
            let a = h * 0.1;
            let (cx, cy) = (w * 0.3, h * 0.3);
            deco.push(vec![pos2(-cx, 0.0), pos2(cx, 0.0)]);
            deco.push(vec![pos2(cx - a * 1.3, -a), pos2(cx, 0.0), pos2(cx - a * 1.3, a)]);
            deco.push(vec![pos2(-cx + a * 1.3, -a), pos2(-cx, 0.0), pos2(-cx + a * 1.3, a)]);
            deco.push(vec![pos2(0.0, -cy), pos2(0.0, cy)]);
            deco.push(vec![pos2(-a, -cy + a * 1.3), pos2(0.0, -cy), pos2(a, -cy + a * 1.3)]);
            deco.push(vec![pos2(-a, cy - a * 1.3), pos2(0.0, cy), pos2(a, cy - a * 1.3)]);
            let mut v = ellipse_pts(Pos2::ZERO, w / 2.0, h / 2.0, 0.0, TAU, 48);
            v.pop();
            v
        }
        Server => {
            for i in 1..4 {
                let y = t + h * i as f32 / 4.0;
                deco.push(vec![pos2(l, y), pos2(rr, y)]);
            }
            for i in 0..4 {
                let y = t + h * (i as f32 + 0.5) / 4.0;
                deco.push(vec![pos2(l + w * 0.15, y), pos2(l + w * 0.45, y)]);
            }
            rounded_rect(r, 4.0)
        }
        Monitor => {
            let sh = h * 0.72;
            deco.push(vec![pos2(-w * 0.08, t + sh), pos2(-w * 0.12, b - 6.0), pos2(w * 0.12, b - 6.0), pos2(w * 0.08, t + sh)]);
            deco.push(vec![pos2(-w * 0.25, b), pos2(w * 0.25, b)]);
            deco.push(vec![pos2(l + 6.0, t + 6.0), pos2(rr - 6.0, t + 6.0), pos2(rr - 6.0, t + sh - 6.0), pos2(l + 6.0, t + sh - 6.0), pos2(l + 6.0, t + 6.0)]);
            vec![pos2(l, t), pos2(rr, t), pos2(rr, t + sh), pos2(l, t + sh)]
        }
        Firewall => {
            let rows = 4;
            for i in 1..rows {
                let y = t + h * i as f32 / rows as f32;
                deco.push(vec![pos2(l, y), pos2(rr, y)]);
            }
            for i in 0..rows {
                let y0 = t + h * i as f32 / rows as f32;
                let y1 = t + h * (i + 1) as f32 / rows as f32;
                let off = if i % 2 == 0 { 0.0 } else { w / 6.0 };
                let mut x = l + off + w / 3.0;
                while x < rr - 1.0 {
                    deco.push(vec![pos2(x, y0), pos2(x, y1)]);
                    x += w / 3.0;
                }
            }
            rect
        }
    };
    (main, deco)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum End {
    Free(Pos2),
    /// Glued to a specific connection point.
    Point { shape: u64, idx: usize },
    /// Glued to the shape as a whole; picks the nearest side each time (dynamic glue).
    Shape { shape: u64 },
    /// Glued to any spot on the shape's outline. (fx, fy) is that spot as a fraction of the
    /// shape's width and height measured from its centre, so it follows moves, turns and resizes.
    Edge { shape: u64, fx: f32, fy: f32 },
}

impl End {
    /// The shape this end is glued to, if any.
    pub fn glued_shape(&self) -> Option<u64> {
        match *self {
            End::Point { shape, .. } | End::Shape { shape } | End::Edge { shape, .. } => Some(shape),
            End::Free(_) => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Routing {
    #[default]
    RightAngle,
    Straight,
    Curved,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ArrowHead {
    None,
    #[default]
    Filled,
    Open,
    Diamond,
    Dot,
    Bar,
    /// UML generalisation: a hollow triangle.
    Triangle,
    /// UML aggregation: a hollow diamond.
    DiamondOpen,
    /// Entity-relationship: many (crow's foot).
    CrowMany,
    /// Entity-relationship: exactly one (two bars).
    CrowOne,
    /// Entity-relationship: zero or many.
    CrowZeroMany,
    /// Entity-relationship: zero or one.
    CrowZeroOne,
}

impl ArrowHead {
    pub const ALL: [ArrowHead; 12] = [ArrowHead::None, ArrowHead::Filled, ArrowHead::Open, ArrowHead::Diamond, ArrowHead::Dot, ArrowHead::Bar, ArrowHead::Triangle, ArrowHead::DiamondOpen, ArrowHead::CrowMany, ArrowHead::CrowOne, ArrowHead::CrowZeroMany, ArrowHead::CrowZeroOne];

    /// Heads drawn as an outline over the line (the line stops at their base).
    pub fn is_hollow(self) -> bool {
        matches!(self, ArrowHead::Triangle | ArrowHead::DiamondOpen)
    }
    pub fn label(self) -> &'static str {
        match self {
            ArrowHead::None => "None",
            ArrowHead::Filled => "Filled arrow",
            ArrowHead::Open => "Open arrow",
            ArrowHead::Diamond => "Diamond",
            ArrowHead::Dot => "Dot",
            ArrowHead::Bar => "Bar (T)",
            ArrowHead::Triangle => "Hollow triangle (inheritance)",
            ArrowHead::DiamondOpen => "Hollow diamond (aggregation)",
            ArrowHead::CrowMany => "Many (crow's foot)",
            ArrowHead::CrowOne => "Exactly one",
            ArrowHead::CrowZeroMany => "Zero or many",
            ArrowHead::CrowZeroOne => "Zero or one",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Connector {
    pub id: u64,
    pub from: End,
    pub to: End,
    pub routing: Routing,
    pub start_arrow: ArrowHead,
    pub end_arrow: ArrowHead,
    pub text: String,
    pub style: Style,
    #[serde(default)]
    pub layer: Option<u32>,
    /// Port names shown at each end, e.g. "Gi1/0/1" and "Te1/1/1".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub start_label: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub end_label: String,
    /// Link data: speed, VLAN, cable ID, circuit ID...
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub data: Vec<DataField>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_type: Option<LinkType>,
    /// Runs alongside another connector (a dual uplink): this one's path is that connector's
    /// path moved sideways by the given distance, so the two always stay together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parallel: Option<(u64, f32)>,
    /// With `parallel`: the links share the lead's route and only split apart at one end. `true` means
    /// the split is at this connector's end, `false` at its start; the number above is how far
    /// this link's last stretch is moved from the lead's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_end: Option<bool>,
    /// Bends are drawn with rounded corners (a line with bends only; the route itself is unchanged).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rounded: bool,
    /// How big the arrowheads are: 0 small, 1 medium (the usual), 2 large, 3 extra large (see `ARROW_SCALES`).
    #[serde(default = "medium_arrow", skip_serializing_if = "is_medium_arrow")]
    pub arrow_size: u8,
    /// A dimension line: its label is its own length in the page's drawing scale.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dimension: bool,
    /// The line's own route: its bends, in page coordinates. Empty means the automatic route.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waypoints: Vec<Pos2>,
    /// After a reshape snapped a very small step straight: (the route as snapped, the route as dragged), so
    /// "Undo line snap" can bring the step back. Only valid while the route is still the snapped one; not saved.
    #[serde(skip)]
    pub snap_undo: Option<(Vec<Pos2>, Vec<Pos2>)>,
}

/// Standard network link styles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LinkType {
    Fibre,
    Copper,
    Trunk,
    Access,
    Wan,
    Vpn,
}

impl LinkType {
    pub const ALL: [LinkType; 6] = [LinkType::Fibre, LinkType::Copper, LinkType::Trunk, LinkType::Access, LinkType::Wan, LinkType::Vpn];
    pub fn label(self) -> &'static str {
        match self {
            LinkType::Fibre => "Fibre",
            LinkType::Copper => "Copper",
            LinkType::Trunk => "Trunk",
            LinkType::Access => "Access",
            LinkType::Wan => "WAN",
            LinkType::Vpn => "VPN",
        }
    }
    /// (colour, width in pt, pattern)
    pub fn look(self) -> (Color32, f32, LinePattern) {
        match self {
            LinkType::Fibre => (Color32::from_rgb(0xF2, 0x8C, 0x28), 2.0, LinePattern::Solid),
            LinkType::Copper => (Color32::from_rgb(0x2F, 0x6F, 0xD6), 1.5, LinePattern::Solid),
            LinkType::Trunk => (Color32::from_rgb(0x1E, 0x7B, 0x3A), 3.0, LinePattern::Solid),
            LinkType::Access => (Color32::from_gray(110), 1.0, LinePattern::Solid),
            LinkType::Wan => (Color32::from_rgb(0x7E, 0x3F, 0xB5), 2.0, LinePattern::Dash),
            LinkType::Vpn => (Color32::from_rgb(0xC0, 0x39, 0x2B), 1.5, LinePattern::Dot),
        }
    }
}

/// Colour shapes whose data field matches a value (e.g. Status = Down -> red).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColorRule {
    pub field: String,
    pub equals: String,
    pub color: Color32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TitleBlock {
    pub title: String,
    pub site: String,
    pub author: String,
    pub revision: String,
    /// Updated automatically each time the drawing is saved.
    pub date: String,
}

/// How much bigger or smaller each arrowhead size draws than the usual one.
pub const ARROW_SCALES: [f32; 4] = [0.65, 1.0, 1.5, 2.1];
pub const ARROW_SIZE_NAMES: [&str; 4] = ["Small", "Medium", "Large", "Extra large"];
/// Visio's own arrow size numbers for the same four (its BeginArrowSize and EndArrowSize cells run 0 to 6; 2 is its medium).
pub const VISIO_ARROW_SIZES: [u8; 4] = [1, 2, 4, 6];

fn medium_arrow() -> u8 {
    1
}

fn is_medium_arrow(n: &u8) -> bool {
    *n == 1
}

impl Connector {
    /// The size factor of this line's arrowheads (a damaged size counts as medium).
    pub fn arrow_scale(&self) -> f32 {
        ARROW_SCALES.get(self.arrow_size as usize).copied().unwrap_or(1.0)
    }

    /// The nearest of the four sizes to a Visio arrow size number.
    pub fn arrow_size_from_visio(n: f32) -> u8 {
        if n <= 1.5 { 0 } else if n <= 2.5 { 1 } else if n <= 4.5 { 2 } else { 3 }
    }

    pub fn new(id: u64, from: End, to: End, routing: Routing) -> Self {
        let style = Style {
            line: Color32::from_rgb(0x44, 0x72, 0xC4),
            line_width: 1.5,
            text_color: Color32::from_gray(30),
            ..Style::default()
        };
        Connector {
            id,
            from,
            to,
            routing,
            start_arrow: ArrowHead::None,
            end_arrow: ArrowHead::Filled,
            text: String::new(),
            style,
            layer: None,
            start_label: String::new(),
            end_label: String::new(),
            data: Vec::new(),
            link_type: None,
            parallel: None,
            bundle_end: None,
            waypoints: Vec::new(),
            snap_undo: None,
            dimension: false,
            rounded: false,
            arrow_size: 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaperSize {
    Letter,
    Legal,
    Tabloid,
    A4,
    A3,
}

impl PaperSize {
    pub const ALL: [PaperSize; 5] = [PaperSize::Letter, PaperSize::Legal, PaperSize::Tabloid, PaperSize::A4, PaperSize::A3];
    pub fn label(self) -> &'static str {
        match self {
            PaperSize::Letter => "Letter (8.5\" x 11\")",
            PaperSize::Legal => "Legal (8.5\" x 14\")",
            PaperSize::Tabloid => "Tabloid (11\" x 17\")",
            PaperSize::A4 => "A4 (210 x 297 mm)",
            PaperSize::A3 => "A3 (297 x 420 mm)",
        }
    }
    /// Portrait size in inches.
    pub fn inches(self) -> Vec2 {
        match self {
            PaperSize::Letter => vec2(8.5, 11.0),
            PaperSize::Legal => vec2(8.5, 14.0),
            PaperSize::Tabloid => vec2(11.0, 17.0),
            PaperSize::A4 => vec2(8.27, 11.69),
            PaperSize::A3 => vec2(11.69, 16.54),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Page {
    pub name: String,
    pub shapes: Vec<Shape>,
    pub connectors: Vec<Connector>,
    pub paper: PaperSize,
    pub landscape: bool,
    pub background: Color32,
    /// Exact page size from an imported file; None means use the paper size.
    #[serde(default)]
    pub custom_size: Option<Vec2>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<Layer>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub comments: Vec<Comment>,
    /// Turn off the little hops where connectors cross.
    #[serde(default)]
    pub no_line_jumps: bool,
    /// Shape data fields shown on the diagram under each shape ("data graphics").
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub data_graphics: Vec<String>,
    /// Named spots and zooms on this page (View > Overview).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub view_marks: Vec<crate::viewmarks::ViewMark>,
    /// Turn off routing right-angle connectors around shapes in the way.
    #[serde(default)]
    pub no_smart_routing: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub color_rules: Vec<ColorRule>,
    /// Bars, icons and badges drawn on shapes from their data.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub data_visuals: Vec<crate::datavisuals::DataVisual>,
    /// Rules Check Diagram tests the page against.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<crate::validate::Rule>,
    /// Show a legend of the link types and colour rules used on the page.
    #[serde(default)]
    pub show_legend: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_block: Option<TitleBlock>,
    /// Text printed at the top and bottom of the page.
    #[serde(default, skip_serializing_if = "crate::fields::HeaderFooter::is_empty")]
    pub header_footer: crate::fields::HeaderFooter,
    /// What one inch of the printed page stands for (floor plans, dimension lines).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<crate::scale::DrawingScale>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<crate::pagetheme::ThemeChoice>,
    /// Set on pages made by Generate View (VLAN or IP view); they are replaced when generated again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated: Option<crate::vlanview::GeneratedView>,
    /// This page is a background page: other pages can show it underneath their own content.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_background: bool,
    /// The background page (by name) this page shows underneath its own content.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_page: Option<String>,
    /// Big pale text slanting across the page behind everything ("DRAFT", "CONFIDENTIAL"); empty for none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub watermark: String,
    /// The kind of network this page shows (see `resilience::Design`), as its short name; empty means not chosen.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub design: String,
}

/// A spreadsheet linked to shape data: rows are matched to shapes by a key column.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DataLink {
    pub path: String,
    pub key_column: String,
    /// Shape data field compared with the key column ("" means the shape's text).
    pub match_field: String,
    /// For a database file: which table.
    #[serde(default)]
    pub table: String,
    /// Add a new shape for every row that matches no shape yet.
    #[serde(default)]
    pub add_missing: bool,
}

impl Page {
    pub fn new(name: String) -> Self {
        Page {
            name,
            shapes: Vec::new(),
            connectors: Vec::new(),
            paper: PaperSize::Letter,
            landscape: true,
            background: Color32::WHITE,
            custom_size: None,
            layers: Vec::new(),
            comments: Vec::new(),
            no_line_jumps: false,
            data_graphics: Vec::new(),
            view_marks: Vec::new(),
            no_smart_routing: false,
            color_rules: Vec::new(),
            data_visuals: Vec::new(),
            rules: Vec::new(),
            show_legend: false,
            title_block: None,
            header_footer: Default::default(),
            scale: None,
            theme: None,
            generated: None,
            is_background: false,
            background_page: None,
            watermark: String::new(),
            design: String::new(),
        }
    }

    pub fn size(&self) -> Vec2 {
        if let Some(s) = self.custom_size {
            return s;
        }
        let i = self.paper.inches();
        let i = if self.landscape { vec2(i.y, i.x) } else { i };
        i * PX_PER_INCH
    }

    pub fn shape(&self, id: u64) -> Option<&Shape> {
        self.shapes.iter().find(|s| s.id == id)
    }

    pub fn shape_mut(&mut self, id: u64) -> Option<&mut Shape> {
        self.shapes.iter_mut().find(|s| s.id == id)
    }

    pub fn connector(&self, id: u64) -> Option<&Connector> {
        self.connectors.iter().find(|c| c.id == id)
    }

    /// Topmost shape under p.
    pub fn hit_shape(&self, p: Pos2) -> Option<u64> {
        self.shapes.iter().rev().find(|s| !self.layer_blocked(s.layer) && s.contains(p)).map(|s| s.id)
    }

    /// Resolve the endpoint positions and outward directions of a connector.
    pub fn connector_ends(&self, c: &Connector) -> ((Pos2, Vec2), (Pos2, Vec2)) {
        let other_hint = |e: &End| -> Pos2 {
            match *e {
                End::Free(p) => p,
                End::Point { shape, idx } => self
                    .shape(shape)
                    .and_then(|s| s.connection_points().get(idx).copied().or(Some(s.center)))
                    .unwrap_or(Pos2::ZERO),
                End::Shape { shape } => self.shape(shape).map(|s| s.center).unwrap_or(Pos2::ZERO),
                End::Edge { shape, fx, fy } => self.shape(shape).map(|s| s.edge_point(fx, fy)).unwrap_or(Pos2::ZERO),
            }
        };
        let resolve = |e: &End, toward: Pos2| -> (Pos2, Vec2) {
            match *e {
                End::Free(p) => {
                    let d = toward - p;
                    let d = if d.x.abs() > d.y.abs() {
                        vec2(d.x.signum(), 0.0)
                    } else {
                        vec2(0.0, d.y.signum())
                    };
                    (p, d)
                }
                End::Point { shape, idx } => match self.shape(shape) {
                    Some(s) => (s.connection_points().get(idx).copied().unwrap_or(s.center), s.connection_dir(idx)),
                    None => (Pos2::ZERO, Vec2::X),
                },
                End::Edge { shape, fx, fy } => match self.shape(shape) {
                    Some(s) => (s.edge_point(fx, fy), s.edge_dir(fx, fy)),
                    None => (Pos2::ZERO, Vec2::X),
                },
                End::Shape { shape } => match self.shape(shape) {
                    Some(s) => {
                        let pts = s.connection_points();
                        let mut best = 0;
                        let mut bd = f32::MAX;
                        for (i, p) in pts.iter().enumerate() {
                            // Prefer the side facing the other end.
                            let dir = s.connection_dir(i);
                            let to = toward - *p;
                            let facing = if to.dot(dir) > 0.0 { 0.0 } else { 10_000.0 };
                            let d = p.distance(toward) + facing;
                            if d < bd {
                                bd = d;
                                best = i;
                            }
                        }
                        (pts[best], s.connection_dir(best))
                    }
                    None => (Pos2::ZERO, Vec2::X),
                },
            }
        };
        // With bends of its own, a line leaves each shape by the side that faces its nearest bend.
        let (first, last) = (c.waypoints.first().copied(), c.waypoints.last().copied());
        let b_hint = other_hint(&c.to);
        let a = resolve(&c.from, first.unwrap_or(b_hint));
        let b = resolve(&c.to, last.unwrap_or(a.0));
        let a = resolve(&c.from, first.unwrap_or(b.0));
        (a, b)
    }

    /// Paths of the visible connectors, with hops where a later connector's horizontal
    /// run crosses an earlier connector's vertical run (Visio's default "line jumps").
    pub fn connector_paths(&self) -> Vec<(u64, Vec<Pos2>)> {
        let mut done: Vec<Vec<Pos2>> = Vec::new();
        let mut out = Vec::new();
        for c in self.connectors.iter().filter(|c| !self.layer_hidden(c.layer)) {
            let path = self.connector_path(c);
            let jumped = if self.no_line_jumps { path.clone() } else { with_jumps(&path, &done, 5.0) };
            done.push(path);
            out.push((c.id, jumped));
        }
        out
    }

    /// `connector_paths` for the lines that can be seen in `clip` (page coordinates) only: a line is judged by the shapes it joins and its bends, with
    /// a wide margin for a detour, so a drawing with thousands of lines routes only the few on screen each frame. A line is never routed that is
    /// nowhere near the screen, and jump-overs are only worked out between lines that are.
    pub fn connector_paths_in(&self, clip: Rect) -> Vec<(u64, Vec<Pos2>)> {
        const MARGIN: f32 = 400.0;
        // Each shape is looked up once here, not once per line (finding a shape by number walks the whole list).
        let bounds: std::collections::HashMap<u64, Rect> = self.shapes.iter().map(|s| (s.id, s.bounds())).collect();
        let end_rect = |e: &End| match e {
            End::Free(p) => Some(Rect::from_min_max(*p, *p)),
            End::Point { shape, .. } | End::Shape { shape } | End::Edge { shape, .. } => bounds.get(shape).copied(),
        };
        let mut done: Vec<Vec<Pos2>> = Vec::new();
        let mut out = Vec::new();
        for c in self.connectors.iter().filter(|c| !self.layer_hidden(c.layer)) {
            // A line whose end cannot be found is drawn (the route code knows what to do with it).
            if let (Some(a), Some(b)) = (end_rect(&c.from), end_rect(&c.to)) {
                let mut near = a.union(b);
                for w in &c.waypoints {
                    near = near.union(Rect::from_min_max(*w, *w));
                }
                if !clip.intersects(near.expand(MARGIN)) {
                    continue;
                }
            }
            let path = self.connector_path(c);
            let jumped = if self.no_line_jumps { path.clone() } else { with_jumps(&path, &done, 5.0) };
            done.push(path);
            out.push((c.id, jumped));
        }
        out
    }

    /// Polyline for a connector in page coordinates.
    pub fn connector_path(&self, c: &Connector) -> Vec<Pos2> {
        // A parallel connector is its lead's route, moved sideways.
        if let Some((lead, gap)) = c.parallel
            && let Some(l) = self.connector(lead).filter(|l| l.parallel.is_none() && l.id != c.id) {
                let lead_path = self.connector_path(l);
                let ((a, _), (b, _)) = self.connector_ends(c);
                if let Some(at_end) = c.bundle_end {
                    // Same route as the lead (one shared line), splitting only on the last stretch into the device.
                    let mut p = split_last_stretch(&lead_path, gap, at_end);
                    let n = p.len();
                    if n >= 2 {
                        let (i, own) = if at_end { (n - 1, b) } else { (0, a) };
                        if p[i].distance(own) < 14.0 {
                            p[i] = own;
                        }
                        return p;
                    }
                }
                if let Some(mut p) = offset_path(&lead_path, gap, a) {
                    // Land exactly on this link's own attach points (the shape's outline may not be straight).
                    let n = p.len();
                    if p[0].distance(a) < 14.0 && p[n - 1].distance(b) < 14.0 {
                        p[0] = a;
                        p[n - 1] = b;
                    }
                    return p;
                }
            }
        self.connector_path_alone(c)
    }

    pub(crate) fn connector_path_alone(&self, c: &Connector) -> Vec<Pos2> {
        let ((a, da), (b, db)) = self.connector_ends(c);
        if !c.waypoints.is_empty() {
            return crate::reshape::custom_route(c.routing, a, da, b, db, &c.waypoints);
        }
        let simple = route(c.routing, a, da, b, db);
        if c.routing != Routing::RightAngle || self.no_smart_routing {
            return simple;
        }
        // Shapes a connector shouldn't cut through (not containers, lanes or plain text).
        let obstacles: Vec<Rect> = self
            .shapes
            .iter()
            .filter(|s| !s.kind.is_container() && s.kind != ShapeKind::Text && !self.layer_hidden(s.layer))
            .map(|s| s.bounds())
            .collect();
        if !crate::routing::blocked(&simple, &obstacles) {
            return simple;
        }
        crate::routing::route_around(a, da, b, db, &obstacles).unwrap_or(simple)
    }
}

/// The route with its last straight stretch (the drop into the device at one end) moved sideways by
/// `delta`, so the horizontal runs before it stay on the same line and the paths separate only at the end.
pub fn split_last_stretch(path: &[Pos2], delta: f32, at_end: bool) -> Vec<Pos2> {
    let mut pts: Vec<Pos2> = if at_end { path.to_vec() } else { path.iter().rev().copied().collect() };
    pts.dedup_by(|a, b| a.distance(*b) < 0.01);
    let n = pts.len();
    if n >= 2 {
        let d = (pts[n - 1] - pts[n - 2]).normalized();
        // Where the final straight stretch starts.
        let mut m = n - 2;
        while m > 0 {
            let e = (pts[m] - pts[m - 1]).normalized();
            if (e.x * d.y - e.y * d.x).abs() < 0.01 {
                m -= 1;
            } else {
                break;
            }
        }
        let shift = if d.y.abs() > d.x.abs() { vec2(delta, 0.0) } else { vec2(0.0, delta) };
        for p in &mut pts[m..] {
            *p += shift;
        }
    }
    if at_end { pts } else { pts.into_iter().rev().collect() }
}

/// A polyline moved sideways by `gap`, to whichever side puts its start closest to `near`.
/// Corners are mitred, so a right-angle route keeps its shape.
pub fn offset_path(path: &[Pos2], gap: f32, near: Pos2) -> Option<Vec<Pos2>> {
    let pts: Vec<Pos2> = path.iter().copied().fold(Vec::new(), |mut v, p| {
        if v.last().is_none_or(|l: &Pos2| l.distance(p) > 0.01) {
            v.push(p);
        }
        v
    });
    if pts.len() < 2 {
        return None;
    }
    let normals: Vec<Vec2> = pts.windows(2).map(|w| {
        let d = (w[1] - w[0]).normalized();
        vec2(d.y, -d.x)
    }).collect();
    let shifted = |g: f32| -> Vec<Pos2> {
        (0..pts.len())
            .map(|i| {
                if i == 0 {
                    pts[0] + normals[0] * g
                } else if i == pts.len() - 1 {
                    pts[i] + normals[i - 1] * g
                } else {
                    let (n1, n2) = (normals[i - 1], normals[i]);
                    let k = (1.0 + n1.dot(n2)).max(0.35);
                    pts[i] + (n1 + n2) * (g / k)
                }
            })
            .collect()
    };
    let (up, down) = (shifted(gap), shifted(-gap));
    Some(if up[0].distance(near) <= down[0].distance(near) { up } else { down })
}

pub fn route(routing: Routing, a: Pos2, da: Vec2, b: Pos2, db: Vec2) -> Vec<Pos2> {
    match routing {
        Routing::Straight => vec![a, b],
        Routing::Curved => {
            let dist = a.distance(b).max(40.0) * 0.4;
            let c1 = a + da * dist;
            let c2 = b + db * dist;
            (0..=32)
                .map(|i| {
                    let t = i as f32 / 32.0;
                    let u = 1.0 - t;
                    let p = a.to_vec2() * u * u * u
                        + c1.to_vec2() * 3.0 * u * u * t
                        + c2.to_vec2() * 3.0 * u * t * t
                        + b.to_vec2() * t * t * t;
                    p.to_pos2()
                })
                .collect()
        }
        Routing::RightAngle => {
            let stub = 18.0;
            let a1 = a + da * stub;
            let b1 = b + db * stub;
            let mut pts = vec![a, a1];
            let horiz_a = da.x.abs() > da.y.abs();
            let horiz_b = db.x.abs() > db.y.abs();
            if horiz_a && horiz_b {
                let mx = (a1.x + b1.x) / 2.0;
                let forward = (b1.x - a1.x) * da.x >= 0.0 && (a1.x - b1.x) * db.x >= 0.0;
                if forward || da.x == db.x {
                    let x = if da.x == db.x {
                        if da.x > 0.0 { a1.x.max(b1.x) } else { a1.x.min(b1.x) }
                    } else {
                        mx
                    };
                    pts.push(pos2(x, a1.y));
                    pts.push(pos2(x, b1.y));
                } else {
                    let my = (a1.y + b1.y) / 2.0;
                    pts.push(pos2(a1.x, my));
                    pts.push(pos2(b1.x, my));
                }
            } else if !horiz_a && !horiz_b {
                let my = (a1.y + b1.y) / 2.0;
                let forward = (b1.y - a1.y) * da.y >= 0.0 && (a1.y - b1.y) * db.y >= 0.0;
                if forward || da.y == db.y {
                    let y = if da.y == db.y {
                        if da.y > 0.0 { a1.y.max(b1.y) } else { a1.y.min(b1.y) }
                    } else {
                        my
                    };
                    pts.push(pos2(a1.x, y));
                    pts.push(pos2(b1.x, y));
                } else {
                    let mx = (a1.x + b1.x) / 2.0;
                    pts.push(pos2(mx, a1.y));
                    pts.push(pos2(mx, b1.y));
                }
            } else if horiz_a {
                pts.push(pos2(b1.x, a1.y));
            } else {
                pts.push(pos2(a1.x, b1.y));
            }
            pts.push(b1);
            pts.push(b);
            simplify(pts)
        }
    }
}

fn simplify(pts: Vec<Pos2>) -> Vec<Pos2> {
    let mut out: Vec<Pos2> = Vec::with_capacity(pts.len());
    for p in pts {
        if let Some(last) = out.last()
            && last.distance(p) < 0.5 {
                continue;
            }
        if out.len() >= 2 {
            let a = out[out.len() - 2];
            let b = out[out.len() - 1];
            let cross = (b - a).x * (p - b).y - (b - a).y * (p - b).x;
            if cross.abs() < 0.01 && (b - a).dot(p - b) >= 0.0 {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

pub fn dist_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_sq();
    if len2 < 1e-6 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

pub fn dist_to_polyline(p: Pos2, pts: &[Pos2]) -> f32 {
    pts.windows(2)
        .map(|w| dist_to_segment(p, w[0], w[1]))
        .fold(f32::MAX, f32::min)
}

/// Midpoint along a polyline by length.
pub fn polyline_mid(pts: &[Pos2]) -> Pos2 {
    let total: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut acc = 0.0;
    for w in pts.windows(2) {
        let d = w[0].distance(w[1]);
        if acc + d >= total / 2.0 && d > 0.0 {
            let t = (total / 2.0 - acc) / d;
            return w[0] + (w[1] - w[0]) * t;
        }
        acc += d;
    }
    pts.first().copied().unwrap_or(Pos2::ZERO)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Document {
    pub pages: Vec<Page>,
    pub next_id: u64,
    /// Embedded pictures (base64 file bytes) used by shapes.
    #[serde(default)]
    pub images: std::collections::BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_link: Option<DataLink>,
    /// Looks saved under a name (Home > Shape Styles > Named Styles).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub named_styles: Vec<NamedStyle>,
    /// How the {bates} field numbers the pages (Insert > Header & Footer).
    #[serde(default, skip_serializing_if = "crate::fields::Bates::is_default")]
    pub bates: crate::fields::Bates,
    /// Title, author, company, keywords and description (File > Properties); kept in the .vsdx where Windows and the Finder show them.
    #[serde(default, skip_serializing_if = "DocInfo::is_empty")]
    pub info: DocInfo,
}

/// The document properties a file carries.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DocInfo {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub company: String,
    #[serde(default)]
    pub keywords: String,
    #[serde(default)]
    pub description: String,
}

impl DocInfo {
    pub fn is_empty(&self) -> bool {
        *self == DocInfo::default()
    }

    /// Longest any one property is kept.
    pub const MAX_CHARS: usize = 500;

    /// The properties with control characters taken out and each cut to a sensible length.
    pub fn cleaned(&self) -> DocInfo {
        let c = |s: &str| s.chars().filter(|ch| !ch.is_control() || *ch == '\n').take(Self::MAX_CHARS).collect::<String>().trim().to_string();
        DocInfo { title: c(&self.title), author: c(&self.author), company: c(&self.company), keywords: c(&self.keywords), description: c(&self.description) }
    }
}

/// A look (fill, line, text) kept under a name, so one click applies it and one change restyles everything that uses it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NamedStyle {
    pub name: String,
    pub style: Style,
}

impl Document {
    /// Take out the pictures no shape uses any more (a picture that was deleted from the page stays in the table so that Undo can bring it back). Done on
    /// the copy that is written to a file, so a saved drawing never carries a picture the person removed. Returns how many were taken out.
    pub fn prune_unused_images(&mut self) -> usize {
        let used: std::collections::HashSet<&String> = self.pages.iter().flat_map(|p| p.shapes.iter()).flat_map(|s| s.images.iter().map(|i| &i.key)).collect();
        let gone: Vec<String> = self.images.keys().filter(|k| !used.contains(k)).cloned().collect();
        for k in &gone {
            self.images.remove(k);
        }
        gone.len()
    }

    pub fn blank() -> Self {
        Document {
            pages: vec![Page::new("Page-1".into())],
            next_id: 1,
            images: Default::default(),
            data_link: None,
            named_styles: Vec::new(),
            bates: Default::default(),
            info: Default::default(),
        }
    }

    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// A small starter flowchart so the canvas isn't empty on first launch.
    pub fn sample() -> Self {
        let mut d = Document::blank();
        let add = |d: &mut Document, kind: ShapeKind, x: f32, y: f32, text: &str| -> u64 {
            let id = d.alloc_id();
            let mut s = Shape::new(id, kind, pos2(x, y));
            s.text = text.into();
            d.pages[0].shapes.push(s);
            id
        };
        let start = add(&mut d, ShapeKind::Terminator, 216.0, 144.0, "Start");
        let req = add(&mut d, ShapeKind::Process, 216.0, 264.0, "Receive request");
        let ok = add(&mut d, ShapeKind::Decision, 216.0, 396.0, "Approved?");
        let done = add(&mut d, ShapeKind::Process, 216.0, 540.0, "Fulfil order");
        let end = add(&mut d, ShapeKind::Terminator, 216.0, 660.0, "End");
        let rev = add(&mut d, ShapeKind::Document, 456.0, 396.0, "Send revision");
        let db = add(&mut d, ShapeKind::Database, 456.0, 540.0, "Orders");
        let note = add(&mut d, ShapeKind::Note, 720.0, 168.0, "Drag shapes from\nthe left panel\nonto the page");
        let _ = note;
        // A tiny org chart to the right.
        let boss = add(&mut d, ShapeKind::Position, 816.0, 360.0, "Alex Morgan\nManager");
        let a = add(&mut d, ShapeKind::Position, 720.0, 492.0, "Sam Lee\nLead");
        let b = add(&mut d, ShapeKind::Position, 912.0, 492.0, "Jo Park\nAnalyst");
        for id in [boss, a, b] {
            if let Some(s) = d.pages[0].shape_mut(id) {
                s.size = vec2(156.0, 60.0);
                s.style.fill = Color32::from_rgb(0xED, 0x7D, 0x31);
                s.style.line = Color32::from_rgb(0xAE, 0x5A, 0x21);
            }
        }
        let link = |d: &mut Document, f: u64, fi: usize, t: u64, ti: usize, text: &str| {
            let id = d.alloc_id();
            let mut c = Connector::new(
                id,
                End::Point { shape: f, idx: fi },
                End::Point { shape: t, idx: ti },
                Routing::RightAngle,
            );
            c.text = text.into();
            d.pages[0].connectors.push(c);
        };
        link(&mut d, start, 2, req, 0, "");
        link(&mut d, req, 2, ok, 0, "");
        link(&mut d, ok, 2, done, 0, "Yes");
        link(&mut d, ok, 1, rev, 3, "No");
        link(&mut d, rev, 0, req, 1, "");
        link(&mut d, done, 2, end, 0, "");
        link(&mut d, done, 1, db, 3, "");
        link(&mut d, boss, 2, a, 0, "");
        link(&mut d, boss, 2, b, 0, "");
        for c in d.pages[0].connectors.iter_mut().rev().take(2) {
            c.end_arrow = ArrowHead::None;
            c.style.line = Color32::from_gray(110);
        }
        d
    }
}

/// Insert semicircular hops on the horizontal runs of `path` wherever they cross a vertical
/// run of one of `others`.
pub fn with_jumps(path: &[Pos2], others: &[Vec<Pos2>], r: f32) -> Vec<Pos2> {
    if path.len() < 2 || others.is_empty() {
        return path.to_vec();
    }
    let mut out = vec![path[0]];
    for w in path.windows(2) {
        let (a, b) = (w[0], w[1]);
        if (a.y - b.y).abs() > 0.5 || (a.x - b.x).abs() < 4.0 * r {
            out.push(b);
            continue;
        }
        let dir = (b.x - a.x).signum();
        let (lo, hi) = (a.x.min(b.x) + 2.0 * r, a.x.max(b.x) - 2.0 * r);
        let mut xs: Vec<f32> = Vec::new();
        for o in others {
            for s in o.windows(2) {
                let (p, q) = (s[0], s[1]);
                if (p.x - q.x).abs() > 0.5 {
                    continue;
                }
                let (y0, y1) = (p.y.min(q.y), p.y.max(q.y));
                if p.x > lo && p.x < hi && a.y > y0 + 1.0 && a.y < y1 - 1.0 && !xs.iter().any(|x| (x - p.x).abs() < 2.0 * r) {
                    xs.push(p.x);
                }
            }
        }
        xs.sort_by(|x, y| ((x - a.x) * dir).total_cmp(&((y - a.x) * dir)));
        for x in xs {
            for i in 0..=8 {
                let t = std::f32::consts::PI * i as f32 / 8.0;
                out.push(pos2(x - dir * r * t.cos(), a.y - r * t.sin()));
            }
        }
        out.push(b);
    }
    out
}

#[cfg(test)]
mod jump_tests {
    use super::*;

    #[test]
    fn horizontal_run_hops_over_vertical_line() {
        let h = vec![pos2(0.0, 50.0), pos2(200.0, 50.0)];
        let v = vec![pos2(100.0, 0.0), pos2(100.0, 100.0)];
        let j = with_jumps(&h, std::slice::from_ref(&v), 5.0);
        assert!(j.len() > 2);
        let top = j.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        assert!((top - 45.0).abs() < 0.01, "hop rises by the radius");
        assert_eq!(*j.last().unwrap(), pos2(200.0, 50.0));
        // No crossing, no hop.
        assert_eq!(with_jumps(&h, &[vec![pos2(300.0, 0.0), pos2(300.0, 100.0)]], 5.0), h);
    }
}

#[cfg(test)]
mod arrow_size_tests {
    use super::*;

    #[test]
    fn arrowhead_sizes_scale_and_come_back_from_visio_and_drawio_files() {
        let mut c = Connector::new(1, End::Free(eframe::egui::pos2(0.0, 0.0)), End::Free(eframe::egui::pos2(100.0, 0.0)), Routing::Straight);
        assert_eq!((c.arrow_size, c.arrow_scale()), (1, 1.0));
        assert!(!serde_json::to_string(&c).unwrap().contains("arrow_size"), "the usual size is not written");
        c.arrow_size = 3;
        assert!(c.arrow_scale() > 2.0);
        c.arrow_size = 99;
        assert_eq!(c.arrow_scale(), 1.0, "a damaged size counts as medium");
        for (n, size) in [(0.0, 0), (1.0, 0), (2.0, 1), (3.0, 2), (4.0, 2), (5.0, 3), (6.0, 3)] {
            assert_eq!(Connector::arrow_size_from_visio(n), size, "{n}");
        }
        // Each size round-trips through the Visio numbers.
        for (i, v) in VISIO_ARROW_SIZES.iter().enumerate() {
            assert_eq!(Connector::arrow_size_from_visio(*v as f32), i as u8);
        }
    }

    #[test]
    fn a_big_arrowhead_reaches_every_output_and_comes_back() {
        let mut doc = Document::blank();
        let (a, b) = (doc.alloc_id(), doc.alloc_id());
        for (id, x) in [(a, 200.0), (b, 500.0)] {
            doc.pages[0].shapes.push(Shape::new(id, ShapeKind::Rectangle, eframe::egui::pos2(x, 300.0)));
        }
        let cid = doc.alloc_id();
        let mut c = Connector::new(cid, End::Shape { shape: a }, End::Shape { shape: b }, Routing::Straight);
        c.arrow_size = 3;
        doc.pages[0].connectors.push(c);
        // The picture export draws the head bigger (markers 2.1 times the usual 10 by 8).
        let svg = crate::export::page_to_svg(&doc.pages[0], &doc.images);
        assert!(svg.contains("markerWidth=\"21\""), "{svg}");
        // A Visio file carries Visio's own size (6 is its biggest) and reads back as extra large.
        let path = std::env::temp_dir().join("ds_arrow_size.vsdx");
        crate::vsdx_write::write(&doc, &path).unwrap();
        let back = crate::vsdx_read::read(&path).unwrap().doc;
        assert_eq!(back.pages[0].connectors[0].arrow_size, 3);
        // draw.io carries it as a size in pixels.
        let xml = crate::drawio_write::to_xml(&doc);
        assert!(xml.contains("endSize=13"), "{xml}");
        let again = crate::drawio::read_text(&xml).unwrap();
        assert_eq!(again.pages[0].connectors[0].arrow_size, 3);
        // The PDF draws without trouble at this size.
        crate::pdf::write(&doc, &std::env::temp_dir().join("ds_arrow_size.pdf")).unwrap();
        // A medium arrow writes nothing extra to draw.io.
        doc.pages[0].connectors[0].arrow_size = 1;
        assert!(!crate::drawio_write::to_xml(&doc).contains("endSize"));
    }
}

