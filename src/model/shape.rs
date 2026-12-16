//! The shape itself: its look, label, data, links, rich text, locks, layers and comments, and what it can answer about its own geometry.

use super::*;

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
    /// Outline paths for imported shapes, in coordinates normalized to -0.5..0.5 (y down).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<GeomPath>,
    /// Pictures placed inside the shape, also normalized.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<ImagePart>,
    /// Put the label underneath the shape (icons).
    #[serde(default)]
    pub text_below: bool,
    /// A second, outer group: a stack of switches (one group) grouped with its expansion module keeps its own group and also belongs to this one. Ungroup takes
    /// the outer one off first. (Visio files hold one level of groups, so a saved .vsdx keeps the inner group and not this.)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outer_group: Option<u64>,
    /// Where along the line an oval round a port channel sits, as a fraction of the line's length (None: the middle); slid with the pointer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_at: Option<f32>,
    /// The oval round a port channel: the number of the line the bundle is made on (it goes when the bundle does).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_of: Option<u64>,
    /// Drawn in front of the lines (an oval ringing a bundle of lines); the usual is behind them, so a line is never hidden by a shape.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub over_lines: bool,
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

pub(super) fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

pub(super) fn is_zero_u8(v: &u8) -> bool {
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
    /// Own colors for parts of a flattened group; None uses the shape's style.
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
    /// min x, min y, max x, max y, normalized.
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
            over_lines: false,
            outer_group: None,
            bundle_at: None,
            bundle_of: None,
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

    /// Page position of an outline spot given as fractions of the size from the center.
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
            // A point of your own leaves along the side it is really nearest to (measured on the page, so a port on a long, thin
            // device leaves through the near top or bottom edge instead of running sideways along the whole length).
            n => match self.custom_points.get(n - 4) {
                Some(p) => {
                    let (w, h) = (self.size.x.abs().max(1.0), self.size.y.abs().max(1.0));
                    let sides = [
                        ((0.5 + p.y) * h, vec2(0.0, -1.0)),
                        ((0.5 - p.x) * w, vec2(1.0, 0.0)),
                        ((0.5 - p.y) * h, vec2(0.0, 1.0)),
                        ((0.5 + p.x) * w, vec2(-1.0, 0.0)),
                    ];
                    sides.iter().filter(|(d, _)| d.is_finite()).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, v)| *v).unwrap_or(vec2(0.0, -1.0))
                }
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
