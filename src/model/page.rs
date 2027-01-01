// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! A page: its shapes and lines, paper, layers, comments and what it can look up and route.

use super::*;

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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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
    /// Show a legend of the link types and color rules used on the page.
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
    /// Guide lines pulled out of the rulers (shapes snap to them; shown on screen only).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ruler_guides: Vec<crate::rulerguides::RulerGuide>,
}

/// A spreadsheet linked to shape data: rows are matched to shapes by a key column.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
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
            ruler_guides: Vec::new(),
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

    /// The spot a fraction `t` of the way along line `conn`'s route, and which way the line runs there. A line joined to a line joined to a line... is followed
    /// a few steps only, so a ring of lines joined to each other cannot loop forever (past that the spot is the page corner).
    pub fn line_spot(&self, conn: u64, t: f32) -> (Pos2, Vec2) {
        thread_local! {
            static DEPTH: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
        }
        let Some(host) = self.connector(conn) else { return (Pos2::ZERO, Vec2::X) };
        if DEPTH.with(|d| d.get()) >= 4 {
            return (Pos2::ZERO, Vec2::X);
        }
        DEPTH.with(|d| d.set(d.get() + 1));
        let path = self.connector_path_alone(host);
        DEPTH.with(|d| d.set(d.get() - 1));
        let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.5 };
        let p = polyline_at(&path, t);
        let (a, b) = (polyline_at(&path, (t - 0.002).max(0.0)), polyline_at(&path, (t + 0.002).min(1.0)));
        let d = b - a;
        (p, if d.length() > 1e-4 { d.normalized() } else { Vec2::X })
    }

    /// Every shape under a point, the topmost first.
    pub fn shapes_at(&self, p: Pos2) -> Vec<u64> {
        self.shapes.iter().rev().filter(|s| !self.layer_blocked(s.layer) && s.contains(p)).map(|s| s.id).collect()
    }

    /// Resolve the endpoint positions and outward directions of a connector.
    pub fn connector_ends(&self, c: &Connector) -> ((Pos2, Vec2), (Pos2, Vec2)) {
        // A junction on another line costs that line's whole route to find, so each end that is one is worked out once here (not once per use below).
        let spot_of = |e: &End| match *e {
            End::Line { conn, t } => Some(self.line_spot(conn, t)),
            _ => None,
        };
        let (spot_from, spot_to) = (spot_of(&c.from), spot_of(&c.to));
        let spot = |e: &End| if std::ptr::eq(e, &c.from) { spot_from } else { spot_to }.unwrap_or((Pos2::ZERO, Vec2::X));
        let other_hint = |e: &End| -> Pos2 {
            match *e {
                End::Free(p) => p,
                End::Point { shape, idx } => self
                    .shape(shape)
                    .and_then(|s| s.connection_points().get(idx).copied().or(Some(s.center)))
                    .unwrap_or(Pos2::ZERO),
                End::Shape { shape } => self.shape(shape).map(|s| s.center).unwrap_or(Pos2::ZERO),
                End::Edge { shape, fx, fy } => self.shape(shape).map(|s| s.edge_point(fx, fy)).unwrap_or(Pos2::ZERO),
                End::Line { .. } => spot(e).0,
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
                // A junction on another line: the line leaves it square on, on the side facing the other end.
                End::Line { .. } => {
                    let (p, tangent) = spot(e);
                    let n = vec2(-tangent.y, tangent.x);
                    let n = if n.dot(toward - p) >= 0.0 { n } else { -n };
                    (p, if n.x.abs() > n.y.abs() { vec2(n.x.signum(), 0.0) } else { vec2(0.0, n.y.signum()) })
                }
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

    /// Paths of the visible connectors, with a hop wherever a horizontal run crosses another line's vertical run (Visio's default "line jumps"): the
    /// horizontal line goes over, whichever of the two was drawn first.
    pub fn connector_paths(&self) -> Vec<(u64, Vec<Pos2>)> {
        let plain: Vec<(u64, Vec<Pos2>)> = self.connectors.iter().filter(|c| !self.layer_hidden(c.layer)).map(|c| (c.id, self.connector_path(c))).collect();
        self.with_line_jumps(plain)
    }

    /// The routes given, with the hops put in (none if this page has line jumps turned off).
    fn with_line_jumps(&self, plain: Vec<(u64, Vec<Pos2>)>) -> Vec<(u64, Vec<Pos2>)> {
        if self.no_line_jumps {
            return plain;
        }
        let all: Vec<Vec<Pos2>> = plain.iter().map(|(_, p)| p.clone()).collect();
        plain.into_iter().enumerate().map(|(i, (id, p))| (id, with_jumps_except(&p, &all, Some(i), 5.0))).collect()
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
            End::Line { .. } => None,
        };
        let mut plain: Vec<(u64, Vec<Pos2>)> = Vec::new();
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
            plain.push((c.id, self.connector_path(c)));
        }
        self.with_line_jumps(plain)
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
            .filter(|s| !s.kind.is_container() && s.kind != ShapeKind::Text && !s.over_lines && !self.layer_hidden(s.layer))
            .map(|s| s.bounds())
            .collect();
        if !crate::routing::blocked(&simple, &obstacles) {
            return simple;
        }
        crate::routing::route_around(a, da, b, db, &obstacles).unwrap_or(simple)
    }
}
