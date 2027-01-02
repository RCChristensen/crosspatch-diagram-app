// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Network documentation helpers: port labels and link data, link type styles with a legend,
//! color by data, cable/inventory reports and a title block.

use crate::app::*;
use crate::model::*;
use crate::render::View;
use eframe::egui::{self, Align2, Color32, FontId, Painter, Pos2, Rect, RichText, Stroke, Vec2, pos2, vec2};

pub const LINK_PRESETS: [&str; 9] = ["Speed", "VLAN", "Mode", "Native VLAN", "Allowed VLANs", "Access VLAN", "Cable ID", "Circuit ID", "Media"];

#[derive(Default)]
pub struct NetState {
    pub rules_open: bool,
    pub visuals_open: bool,
    pub ip_issues: Option<Vec<crate::ipcheck::Issue>>,
    pub topo: crate::topology::TopoState,
    /// The running-config builder (its own settings, kept apart from the neighbors builder).
    pub cfg: crate::topology::TopoState,
}

/// A point `dist` along the path from its start, and the direction there.
fn along(path: &[Pos2], dist: f32) -> (Pos2, Vec2) {
    let mut left = dist;
    for w in path.windows(2) {
        let d = w[0].distance(w[1]);
        if d > 1e-3 && left <= d {
            let dir = (w[1] - w[0]) / d;
            return (w[0] + dir * left, dir);
        }
        left -= d;
    }
    let n = path.len();
    let dir = if n >= 2 { (path[n - 1] - path[n - 2]).normalized() } else { Vec2::X };
    (path[n - 1], dir)
}

/// Where the start and end port labels sit (page coordinates): near each end, beside the line.
pub fn port_label_spots(path: &[Pos2]) -> (Pos2, Pos2) {
    let rev: Vec<Pos2> = path.iter().rev().copied().collect();
    let total: f32 = path.windows(2).map(|w| w[0].distance(w[1])).sum();
    let d = (total * 0.25).clamp(8.0, 30.0);
    let side = |(p, dir): (Pos2, Vec2)| p + vec2(-dir.y, dir.x) * 9.0 + dir * 0.0;
    (side(along(path, d)), side(along(&rev, d)))
}

/// A port name that has been slid along its line: `f` of the line's length from its own end (`from_end` for the end name), on the side of the line the
/// automatic spot `auto` is on.
fn slid_spot(path: &[Pos2], f: f32, auto: Pos2, from_end: bool, label: &str) -> Pos2 {
    let total: f32 = path.windows(2).map(|w| w[0].distance(w[1])).sum();
    if !f.is_finite() || total <= 1e-3 || path.len() < 2 {
        return auto;
    }
    let pts: Vec<Pos2> = if from_end { path.iter().rev().copied().collect() } else { path.to_vec() };
    let (p, dir) = along(&pts, f.clamp(0.0, 1.0) * total);
    let normal = vec2(-dir.y, dir.x);
    let side = if (auto - p).dot(normal) < 0.0 { -1.0 } else { 1.0 };
    let w = label.chars().count() as f32 * 5.5 + 8.0;
    p + normal * (9.0 + w * 0.5 * dir.y.abs()) * side
}

/// Which port name of this line is under `p` (`Some(true)`: the start's, `Some(false)`: the end's), judged by where the page draws them.
pub fn port_label_hit(page: &Page, c: &Connector, p: Pos2, zoom: f32) -> Option<bool> {
    if c.start_label.trim().is_empty() && c.end_label.trim().is_empty() {
        return None;
    }
    let (a, b) = *port_label_layout(page).get(&c.id)?;
    [(true, a, &c.start_label), (false, b, &c.end_label)].into_iter().find_map(|(start, spot, label)| {
        if label.trim().is_empty() {
            return None;
        }
        let r = Rect::from_center_size(spot, vec2(label.chars().count() as f32 * 5.5 + 8.0, 13.0)).expand(3.0 / zoom.max(0.01));
        r.contains(p).then_some(start)
    })
}

/// A device with at least this many links is a hub whose port labels are moved to the far ends.
const HUB_LINKS: usize = 5;
/// Distance of the lower device's own port label from the device, and the gap to the upstream label above it.
const STACK_NEAR: f32 = 16.0;
const STACK_GAP: f32 = 17.0;

/// Port label positions for every connector on the page, nudged so labels don't sit on
/// top of each other or on the device names under icons.
pub fn port_label_layout(page: &Page) -> std::collections::HashMap<u64, (Pos2, Pos2)> {
    port_label_layout_with(page, &page.connector_paths())
}

/// The busy devices: shapes with `HUB_LINKS` or more lines ending on them (a core). Their port names go next to the device at the other end.
fn hub_shapes(page: &Page) -> std::collections::HashSet<u64> {
    let mut degree: std::collections::HashMap<u64, usize> = std::collections::HashMap::new();
    for e in page.connectors.iter().flat_map(|c| [&c.from, &c.to]) {
        if let Some(s) = e.glued_shape() {
            *degree.entry(s).or_default() += 1;
        }
    }
    degree.into_iter().filter(|(_, n)| *n >= HUB_LINKS).map(|(s, _)| s).collect()
}

/// How wide a paired port name is drawn: its text, the padding and the arrow in front.
fn pair_name_width(label: &str) -> f32 {
    label.chars().count() as f32 * 5.5 + 8.0 + ARROW_W
}

/// `port_label_layout` for the lines whose paths are given (the screen draws each frame with the paths it has already worked out).
pub fn port_label_layout_with(page: &Page, paths: &[(u64, Vec<Pos2>)]) -> std::collections::HashMap<u64, (Pos2, Pos2)> {
    let mut taken: Vec<Rect> = page
        .shapes
        .iter()
        .filter(|s| s.label_below() && !s.text.trim().is_empty())
        .map(|s| {
            let b = s.bounds();
            Rect::from_min_max(pos2(b.min.x - 10.0, b.max.y), pos2(b.max.x + 10.0, b.max.y + 8.0 + s.style.font_size * 1.4 * s.text.lines().count() as f32))
        })
        .collect();
    // The shape data shown under a device (IP address...) is kept clear of port labels too.
    for s in &page.shapes {
        let lines = crate::datalink::data_lines(page, s);
        if lines.is_empty() {
            continue;
        }
        let (at, aw) = crate::datalink::data_anchor_in(page, s);
        let width = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as f32 * 5.6 + 12.0;
        let cx = at.x + aw / 2.0;
        taken.push(Rect::from_min_max(pos2(cx - width / 2.0, at.y - 3.0), pos2(cx + width / 2.0, at.y + lines.len() as f32 * 13.5 + 3.0)));
    }
    let mut out = std::collections::HashMap::new();
    // A device with many links (a core with dozens of switches) would get a crowd of labels
    // around it. Its port labels go next to the far device instead, stacked just above that
    // device's own port label: the lower label is the device's own port, the one above is the upstream port.
    let hubs = hub_shapes(page);
    let hub = |e: &End| e.glued_shape().is_some_and(|s| hubs.contains(&s));
    for (id, path) in paths.iter().map(|(id, p)| (*id, p.clone())) {
        let Some(c) = page.connector(id) else { continue };
        if path.len() < 2 {
            continue;
        }
        let total: f32 = path.windows(2).map(|w| w[0].distance(w[1])).sum();
        // A member of a side-by-side switch stack puts its port labels on the outer side of its line (away from the
        // middle of the stack), so they never sit between the members, over a name.
        let outer = |e: &End, at: Pos2| -> f32 {
            e.glued_shape().and_then(|s| page.shape(s)).and_then(|s| crate::datalink::stack_center_x(page, s)).map(|cx| if at.x < cx - 2.0 { -1.0 } else if at.x > cx + 2.0 { 1.0 } else { 0.0 }).unwrap_or(0.0)
        };
        let (outer_a, outer_b) = (outer(&c.from, path[0]), outer(&c.to, path[path.len() - 1]));
        let place = |taken: &mut Vec<Rect>, pts: &[Pos2], label: &str, fixed: Option<f32>, prefer: f32| -> Pos2 {
            let w = label.chars().count() as f32 * 5.5 + 8.0;
            let base = fixed.unwrap_or_else(|| (total * 0.25).clamp(8.0, 30.0));
            let cap = if fixed.is_some() { 0.95 } else { 0.7 };
            let mut first = None;
            for k in 0..8 {
                let d = (base + k as f32 * 16.0).min(total * cap);
                // `prefer` is the side of the page the label should be on (-1 left, +1 right, 0 no choice).
                let (p0, dir0) = along(pts, d);
                let plus_is_right = -dir0.y > 0.0;
                let order = if prefer == 0.0 || (prefer > 0.0) == plus_is_right { [1.0f32, -1.0] } else { [-1.0f32, 1.0] };
                for side in order {
                    let (p, dir) = (p0, dir0);
                    let spot = p + vec2(-dir.y, dir.x) * (9.0 + w * 0.5 * dir.y.abs()) * side;
                    let r = Rect::from_center_size(spot, vec2(w, 13.0));
                    first.get_or_insert((spot, r));
                    if label.trim().is_empty() || !taken.iter().any(|t| t.intersects(r)) {
                        if !label.trim().is_empty() {
                            taken.push(r);
                        }
                        return spot;
                    }
                }
            }
            let (spot, r) = first.unwrap();
            taken.push(r);
            spot
        };
        let rev: Vec<Pos2> = path.iter().rev().copied().collect();
        let (ya, yb) = (path[0].y, path[path.len() - 1].y);
        // Both labels go straight above the lower device, on the side away from where the line arrives.
        let taken_now = taken.clone();
        let stacked = |end: Pos2, prev: Pos2, center_x: Option<f32>, own: &str, upstream: &str| -> (Pos2, Pos2, Vec<Rect>) {
            // A link attached left of the device's middle puts its labels on the left, right of the middle on the right,
            // so two uplinks to the same switch never share a label spot.
            let side = match center_x {
                Some(cx) if end.x < cx - 2.0 => -1.0,
                Some(cx) if end.x > cx + 2.0 => 1.0,
                _ if prev.x > end.x + 1.0 => -1.0,
                _ => 1.0,
            };
            // The two port names of a link sit side by side as one pair, the device's own port nearer the device: on the device's left the upstream port is
            // on the left and its own on the right, on the device's right the other way round.
            let width = |label: &str| if label.trim().is_empty() { 0.0 } else { pair_name_width(label) };
            let (wu, wo) = (width(upstream), width(own));
            let x0 = if side < 0.0 { end.x - 7.0 - (wu + wo) } else { end.x + 7.0 };
            // Steps up the line until the spot is free (several links to one device stack their pairs).
            let mut y = end.y - STACK_NEAR;
            for _ in 0..8 {
                if !taken_now.iter().any(|t| t.intersects(Rect::from_min_size(pos2(x0, y - 6.5), vec2(wu + wo, 13.0)))) {
                    break;
                }
                y -= STACK_GAP;
            }
            let rect = (wu + wo > 0.0).then(|| Rect::from_min_size(pos2(x0, y - 6.5), vec2(wu + wo, 13.0)));
            let (up, own) = if side < 0.0 { (pos2(x0 + wu / 2.0, y), pos2(x0 + wu + wo / 2.0, y)) } else { (pos2(x0 + wo + wu / 2.0, y), pos2(x0 + wo / 2.0, y)) };
            (up, own, rect.into_iter().collect())
        };
        let n = path.len();
        let (a, b) = if hub(&c.from) && yb > ya + 20.0 {
            // The link runs down from a hub: the switch's own port label is lowest, the hub's port above it.
            let cx = c.to.glued_shape().and_then(|s| page.shape(s)).map(|s| crate::datalink::stack_center_x(page, s).unwrap_or(s.center.x));
            let (up, own, rects) = stacked(path[n - 1], path[n - 2], cx, &c.end_label, &c.start_label);
            taken.extend(rects);
            (up, own)
        } else if hub(&c.to) && ya > yb + 20.0 {
            let cx = c.from.glued_shape().and_then(|s| page.shape(s)).map(|s| crate::datalink::stack_center_x(page, s).unwrap_or(s.center.x));
            let (up, own, rects) = stacked(path[0], path[1], cx, &c.start_label, &c.end_label);
            taken.extend(rects);
            (own, up)
        } else {
            let a = place(&mut taken, &path, &c.start_label, None, outer_a);
            let b = place(&mut taken, &rev, &c.end_label, None, outer_b);
            (a, b)
        };
        // A port name the person has slid along the line stays where they put it.
        let a = c.start_label_at.filter(|_| !c.start_label.trim().is_empty()).map_or(a, |f| slid_spot(&path, f, a, false, &c.start_label));
        let b = c.end_label_at.filter(|_| !c.end_label.trim().is_empty()).map_or(b, |f| slid_spot(&path, f, b, true, &c.end_label));
        out.insert(id, (a, b));
    }
    out
}

/// A tinted box round the port names of one device that has two or more links to a busy device (a core), so that device's set of pairs reads as one group
/// and the next device's set as another. Each set takes the next color of a small palette.
pub struct LabelGroup {
    /// The device (or switch stack) the pairs belong to; only the tests read it.
    #[cfg_attr(not(test), allow(dead_code))]
    pub shape: u64,
    pub rect: Rect,
    pub fill: Color32,
    pub border: Color32,
}

/// Room inside a paired port name, in front of the text, for its arrow.
pub const ARROW_W: f32 = 10.0;

/// The links whose two port names are laid out as a pair next to a device (the device at the far end of a busy one): the link, the device the pair is
/// next to, and whether the link's start is the upstream end (the busy device's port; its arrow points up, the other one's down).
pub fn paired_links(page: &Page, spots: &std::collections::HashMap<u64, (Pos2, Pos2)>) -> Vec<(u64, u64, bool)> {
    let hubs = hub_shapes(page);
    let hub = |e: &End| e.glued_shape().is_some_and(|s| hubs.contains(&s));
    let mut out = Vec::new();
    for c in &page.connectors {
        let Some(&(a, b)) = spots.get(&c.id) else { continue };
        // Only names laid out as a pair (side by side in one row, next to the device) count; names placed along a line are left alone.
        if c.start_label.trim().is_empty() || c.end_label.trim().is_empty() || (a.y - b.y).abs() > 0.5 || a.distance(b) > 120.0 {
            continue;
        }
        let (far, start_up) = match (hub(&c.from), hub(&c.to)) {
            (true, false) => (c.to, true),
            (false, true) => (c.from, false),
            _ => continue,
        };
        if let Some(shape) = far.glued_shape() {
            out.push((c.id, shape, start_up));
        }
    }
    out
}

/// `paired_links` as a lookup: for each paired line, whether its start is the upstream end.
pub fn pair_ends(page: &Page, spots: &std::collections::HashMap<u64, (Pos2, Pos2)>) -> std::collections::HashMap<u64, bool> {
    paired_links(page, spots).into_iter().map(|(id, _, up)| (id, up)).collect()
}

/// One box on each side of the device the names are on (a device whose links attach on both sides gets two boxes of one color).
pub fn port_label_groups(page: &Page, spots: &std::collections::HashMap<u64, (Pos2, Pos2)>) -> Vec<LabelGroup> {
    // The boxes of each pair's port names (left and right of the device's middle), by device.
    let mut sets: std::collections::BTreeMap<u64, (usize, [Rect; 2])> = std::collections::BTreeMap::new();
    for (id, shape, _) in paired_links(page, spots) {
        let (Some(c), Some(&(a, b))) = (page.connector(id), spots.get(&id)) else { continue };
        // The pictures of one switch stack are one device: their links share one set of boxes, whichever picture a line ends on.
        let one = page.shape(shape);
        let middle = one.map_or(0.0, |s| crate::datalink::stack_center_x(page, s).unwrap_or(s.center.x));
        let shape = one.and_then(|s| s.group.filter(|_| s.data.iter().any(|d| d.label == "Stack" && !d.value.is_empty()))).unwrap_or(shape);
        let mut r = Rect::NOTHING;
        for (spot, label) in [(a, &c.start_label), (b, &c.end_label)] {
            r = r.union(Rect::from_center_size(spot, vec2(pair_name_width(label), 13.0)));
        }
        let e = sets.entry(shape).or_insert((0, [Rect::NOTHING; 2]));
        let side = usize::from(r.center().x >= middle);
        e.0 += 1;
        e.1[side] = e.1[side].union(r);
    }
    const PALETTE: [(u8, u8, u8); 6] = [(0x4C, 0x9A, 0xFF), (0xFF, 0x9F, 0x43), (0x3D, 0xBE, 0x8B), (0xC0, 0x6C, 0xE0), (0xE6, 0x5A, 0x8A), (0x2B, 0xB5, 0xC9)];
    let mut out = Vec::new();
    for (k, (shape, (_, sides))) in sets.into_iter().filter(|(_, (n, _))| *n >= 2).enumerate() {
        let (red, green, blue) = PALETTE[k % PALETTE.len()];
        for r in sides.into_iter().filter(|r| r.is_positive()) {
            out.push(LabelGroup { shape, rect: r.expand(3.0), fill: Color32::from_rgba_unmultiplied(red, green, blue, 45), border: Color32::from_rgba_unmultiplied(red, green, blue, 170) });
        }
    }
    out
}

/// The small arrow in front of a paired port name (page units, `at` is the middle of where it goes): up for the upstream port, down for the device's own.
pub fn arrow_points(at: Pos2, up: bool, scale: f32) -> [Pos2; 3] {
    let (w, tip, base) = (3.2 * scale, if up { -3.6 * scale } else { 3.6 * scale }, if up { 2.6 * scale } else { -2.6 * scale });
    [pos2(at.x, at.y + tip), pos2(at.x - w, at.y + base), pos2(at.x + w, at.y + base)]
}

/// The arrow of a paired port name drawn in box `r` (the arrow sits in the `ARROW_W` room at the box's left).
pub fn arrow_in(r: Rect, up: bool, scale: f32) -> [Pos2; 3] {
    arrow_points(pos2(r.min.x + (3.0 + ARROW_W / 2.0) * scale, r.center().y), up, scale)
}

pub fn draw_label_groups(painter: &Painter, view: &View, groups: &[LabelGroup]) {
    for g in groups {
        painter.rect(view.rect_to_screen(g.rect), 4.0 * view.zoom, g.fill, Stroke::new(1.0, g.border), egui::StrokeKind::Outside);
    }
}

/// The font size of a port name on screen and how much its padding is scaled. A loose name stays readable when zoomed out (at least 5 points);
/// the names of a pair sit shoulder to shoulder in a tinted box, so they shrink with the page like everything else, or they would run over each
/// other and hide the box.
pub(crate) fn port_label_scale(zoom: f32, paired: bool) -> (f32, f32) {
    if paired {
        (9.0 * zoom, zoom)
    } else {
        ((9.0 * zoom).max(5.0), 1.0)
    }
}

/// `pair`: when this line's two port names are a pair, whether its start is the upstream end (see `paired_links`).
pub fn draw_port_labels(painter: &Painter, view: &View, path: &[Pos2], c: &Connector, spots: Option<(Pos2, Pos2)>, pair: Option<bool>) {
    if path.len() < 2 || (c.start_label.is_empty() && c.end_label.is_empty()) {
        return;
    }
    let (a, b) = spots.unwrap_or_else(|| port_label_spots(path));
    let (size, pad) = port_label_scale(view.zoom, pair.is_some());
    for (spot, label, is_start) in [(a, &c.start_label, true), (b, &c.end_label, false)] {
        if label.trim().is_empty() {
            continue;
        }
        let g = painter.layout_no_wrap(label.clone(), FontId::proportional(size), Color32::from_gray(30));
        let extra = if pair.is_some() { ARROW_W * view.zoom } else { 0.0 };
        let r = Rect::from_center_size(view.to_screen(spot), g.size() + vec2(6.0 * pad + extra, 2.0 * pad));
        painter.rect(r, 2.0, c.label_box_color(), Stroke::new(1.0, c.style.line.gamma_multiply(0.6 * c.label_box.min(100) as f32 / 100.0)), egui::StrokeKind::Inside);
        painter.galley(r.min + vec2(3.0 * pad + extra, pad), g, Color32::from_gray(30));
        if let Some(start_up) = pair {
            let mark = arrow_in(r, is_start == start_up, view.zoom);
            painter.add(egui::Shape::convex_polygon(mark.to_vec(), Color32::from_gray(70), Stroke::NONE));
        }
    }
}

/// Fill color from the page's color rules (first matching rule wins).
pub fn rule_color(page: &Page, s: &Shape) -> Option<Color32> {
    page.color_rules.iter().find(|r| s.data.iter().any(|d| d.label == r.field && d.value.trim().eq_ignore_ascii_case(r.equals.trim()))).map(|r| r.color)
}

/// The shape as it should be drawn after color rules (pictures get a colored halo instead).
pub fn styled_for_rules(page: &Page, s: &Shape) -> Option<(Shape, Option<Color32>)> {
    let c = rule_color(page, s)?;
    let mut t = s.clone();
    if s.images.is_empty() {
        t.style.fill = c;
        t.style.no_fill = false;
        for p in &mut t.paths {
            if p.fill_color.is_some() {
                p.fill_color = Some(c);
            }
        }
        Some((t, None))
    } else {
        Some((t, Some(c)))
    }
}

pub fn draw_halo(painter: &Painter, view: &View, s: &Shape, c: Color32) {
    let r = view.rect_to_screen(s.bounds()).expand(4.0);
    painter.rect(r, 6.0, c.gamma_multiply(0.18), Stroke::new(2.5, c), egui::StrokeKind::Outside);
}

/// Legend entries: link types used on the page, then color rules.
pub enum LegendItem {
    Link(LinkType),
    Rule(ColorRule),
}

pub fn legend_items(page: &Page) -> Vec<LegendItem> {
    let mut out: Vec<LegendItem> = LinkType::ALL.iter().filter(|t| page.connectors.iter().any(|c| c.link_type == Some(**t))).map(|t| LegendItem::Link(*t)).collect();
    out.extend(page.color_rules.iter().cloned().map(LegendItem::Rule));
    out
}

const ROW: f32 = 18.0;

/// Legend box in the page's bottom-left corner (page coordinates).
pub fn legend_rect(page: &Page) -> Option<Rect> {
    if !page.show_legend {
        return None;
    }
    let n = legend_items(page).len();
    if n == 0 {
        return None;
    }
    let size = page.size();
    let h = 24.0 + n as f32 * ROW + 6.0;
    Some(Rect::from_min_size(pos2(24.0, size.y - 24.0 - h), vec2(190.0, h)))
}

pub fn draw_legend(painter: &Painter, view: &View, page: &Page) {
    let Some(r) = legend_rect(page) else { return };
    let z = view.zoom;
    let sr = view.rect_to_screen(r);
    painter.rect(sr, 3.0 * z, Color32::WHITE, Stroke::new(1.0, Color32::from_gray(150)), egui::StrokeKind::Inside);
    painter.text(sr.min + vec2(8.0, 6.0) * z, Align2::LEFT_TOP, "Legend", FontId::proportional(11.0 * z), Color32::from_gray(25));
    for (i, item) in legend_items(page).iter().enumerate() {
        let y = r.min.y + 24.0 + i as f32 * ROW + ROW / 2.0;
        let (a, b) = (view.to_screen(pos2(r.min.x + 10.0, y)), view.to_screen(pos2(r.min.x + 52.0, y)));
        let label = match item {
            LegendItem::Link(t) => {
                let (c, w, pat) = t.look();
                crate::render::stroke_path(painter, &[a, b], false, Stroke::new((w * z).max(1.0), c), pat);
                t.label().to_string()
            }
            LegendItem::Rule(rule) => {
                let sw = Rect::from_center_size(a + (b - a) / 2.0, vec2(20.0, 11.0) * z);
                painter.rect(sw, 2.0, rule.color, Stroke::new(1.0, Color32::from_gray(90)), egui::StrokeKind::Inside);
                format!("{} = {}", rule.field, rule.equals)
            }
        };
        painter.text(view.to_screen(pos2(r.min.x + 62.0, y)), Align2::LEFT_CENTER, label, FontId::proportional(10.0 * z), Color32::from_gray(35));
    }
}

/// Title block rows, top to bottom.
pub fn title_rows(tb: &TitleBlock, page: &Page) -> Vec<(&'static str, String)> {
    vec![
        ("Title", if tb.title.trim().is_empty() { page.name.clone() } else { tb.title.clone() }),
        ("Site", tb.site.clone()),
        ("Author", tb.author.clone()),
        ("Revision", tb.revision.clone()),
        ("Date", tb.date.clone()),
    ]
}

/// Title block in the page's bottom-right corner (page coordinates).
pub fn title_rect(page: &Page) -> Option<Rect> {
    page.title_block.as_ref()?;
    let size = page.size();
    let (w, h) = (300.0, 5.0 * 20.0);
    Some(Rect::from_min_size(pos2(size.x - 24.0 - w, size.y - 24.0 - h), vec2(w, h)))
}

pub fn draw_title_block(painter: &Painter, view: &View, page: &Page) {
    let (Some(tb), Some(r)) = (page.title_block.as_ref(), title_rect(page)) else { return };
    let z = view.zoom;
    let line = Stroke::new(1.0, Color32::from_gray(60));
    painter.rect(view.rect_to_screen(r), 0.0, Color32::WHITE, line, egui::StrokeKind::Inside);
    for (i, (k, v)) in title_rows(tb, page).iter().enumerate() {
        let y0 = r.min.y + i as f32 * 20.0;
        if i > 0 {
            painter.line_segment([view.to_screen(pos2(r.min.x, y0)), view.to_screen(pos2(r.max.x, y0))], Stroke::new(1.0, Color32::from_gray(170)));
        }
        let mid = y0 + 10.0;
        painter.text(view.to_screen(pos2(r.min.x + 8.0, mid)), Align2::LEFT_CENTER, *k, FontId::proportional(9.0 * z), Color32::from_gray(110));
        let big = if i == 0 { 12.0 } else { 10.5 };
        painter.text(view.to_screen(pos2(r.min.x + 78.0, mid)), Align2::LEFT_CENTER, v, FontId::proportional(big * z), Color32::from_gray(20));
    }
    painter.line_segment([view.to_screen(pos2(r.min.x + 70.0, r.min.y)), view.to_screen(pos2(r.min.x + 70.0, r.max.y))], Stroke::new(1.0, Color32::from_gray(170)));
}

/// Display name of a connector end: hostname, else the shape's label, else its type.
fn end_device(page: &Page, e: &End) -> String {
    let Some(id) = e.glued_shape() else { return String::new() };
    page.shape(id)
        .map(|s| {
            s.data
                .iter()
                .find(|d| d.label.eq_ignore_ascii_case("Hostname") && !d.value.trim().is_empty())
                .map(|d| d.value.clone())
                .unwrap_or_else(|| if s.text.trim().is_empty() { s.kind.label().to_string() } else { s.text.replace('\n', " ") })
        })
        .unwrap_or_default()
}

fn q(v: &str) -> String {
    format!("\"{}\"", v.replace('"', "\"\""))
}

impl App {
    pub fn set_link_type(&mut self, t: Option<LinkType>) {
        let ids = self.selected_conns();
        if ids.is_empty() {
            self.status = "Select one or more connectors first".into();
            return;
        }
        self.checkpoint();
        for c in self.cur_mut().connectors.iter_mut().filter(|c| ids.contains(&c.id)) {
            c.link_type = t;
            if let Some(t) = t {
                let (col, w, pat) = t.look();
                c.style.line = col;
                c.style.line_width = w;
                c.style.pattern = pat;
            }
        }
    }

    /// Right-click a line > Set link speed: the Speed field of every selected line (None removes it). This is the speed the link really
    /// runs at (the optic and cable in use), which the checks that use link speed read.
    pub fn set_link_speed(&mut self, speed: Option<&str>) {
        let ids = self.selected_conns();
        if ids.is_empty() {
            self.status = "Select one or more lines first".into();
            return;
        }
        self.checkpoint();
        for c in self.cur_mut().connectors.iter_mut().filter(|c| ids.contains(&c.id)) {
            c.data.retain(|d| !d.label.eq_ignore_ascii_case("speed"));
            if let Some(s) = speed {
                c.data.push(DataField { label: "Speed".into(), value: s.into() });
            }
        }
        self.status = match speed {
            Some(s) => format!("Set the speed of {} line{} to {s}", ids.len(), if ids.len() == 1 { "" } else { "s" }),
            None => format!("Removed the speed from {} line{}", ids.len(), if ids.len() == 1 { "" } else { "s" }),
        };
    }

    /// Port labels, link type and link data for the Format panel.
    pub fn link_ui(&mut self, ui: &mut egui::Ui, id: u64) {
        let Some(c) = self.cur().connector(id).cloned() else { return };
        let (mut a, mut b, mut data) = (c.start_label.clone(), c.end_label.clone(), c.data.clone());
        egui::Grid::new("ports").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            ui.label(&*crate::locale::t("Port at start")).on_hover_text(format!("Shown next to {}", end_device(self.cur(), &c.from)));
            ui.add(egui::TextEdit::singleline(&mut a).hint_text(&*crate::locale::t("e.g. Gi1/0/1")).desired_width(130.0));
            ui.end_row();
            ui.label(&*crate::locale::t("Port at end")).on_hover_text(format!("Shown next to {}", end_device(self.cur(), &c.to)));
            ui.add(egui::TextEdit::singleline(&mut b).hint_text(&*crate::locale::t("e.g. Te1/1/1")).desired_width(130.0));
            ui.end_row();
            ui.label(&*crate::locale::t("Link type"));
            let mut t = c.link_type;
            egui::ComboBox::from_id_salt("linktype").selected_text(&*crate::locale::t(t.map(|t| t.label()).unwrap_or("None"))).show_ui(ui, |ui| {
                ui.selectable_value(&mut t, None, &*crate::locale::t("None"));
                for lt in LinkType::ALL {
                    ui.selectable_value(&mut t, Some(lt), lt.label());
                }
            });
            if t != c.link_type {
                self.set_link_type(t);
            }
            ui.end_row();
        });
        ui.add_space(4.0);
        let mut remove = None;
        let (label_w, value_w) = crate::findlayers::data_box_widths(ui);
        for (i, d) in data.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.add(egui::TextEdit::singleline(&mut d.label).desired_width(label_w));
                ui.add(egui::TextEdit::singleline(&mut d.value).desired_width(value_w));
                if ui.small_button(SYM_CLOSE).clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            data.remove(i);
        }
        ui.menu_button(&*crate::locale::t("+ Add link field"), |ui| {
            for p in LINK_PRESETS {
                if !data.iter().any(|d| d.label == p) && ui.button(p).clicked() {
                    data.push(DataField { label: p.into(), value: String::new() });
                    ui.close();
                }
            }
        });
        if a != c.start_label || b != c.end_label || data != c.data {
            if !(ui.ctx().egui_wants_keyboard_input() && data.len() == c.data.len()) || self.undo.is_empty() {
                self.checkpoint();
            } else {
                self.mark_changed();
            }
            if let Some(cm) = self.cur_mut().connectors.iter_mut().find(|x| x.id == id) {
                cm.start_label = a;
                cm.end_label = b;
                cm.data = data;
            }
        }
    }

    /// Title block fields for the Format Page panel.
    pub fn title_block_ui(&mut self, ui: &mut egui::Ui) {
        let mut on = self.cur().title_block.is_some();
        if ui.checkbox(&mut on, &*crate::locale::t("Show title block")).changed() {
            self.toggle_title_block();
        }
        let Some(mut tb) = self.cur().title_block.clone() else { return };
        let before = tb.clone();
        egui::Grid::new("tb").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            for (label, v, hint) in [("Title", &mut tb.title, "page name"), ("Site", &mut tb.site, ""), ("Author", &mut tb.author, ""), ("Revision", &mut tb.revision, "")] {
                ui.label(&*crate::locale::t(label));
                ui.add(egui::TextEdit::singleline(v).hint_text(&*crate::locale::t(hint)).desired_width(150.0));
                ui.end_row();
            }
            ui.label(&*crate::locale::t("Date"));
            ui.label(RichText::new(format!("{}  (updates on save)", tb.date)).color(Color32::from_gray(110)));
            ui.end_row();
        });
        if tb != before {
            self.mark_changed();
            self.cur_mut().title_block = Some(tb);
        }
    }

    pub fn toggle_title_block(&mut self) {
        self.checkpoint();
        let author = String::new(); // never taken from the Mac account; the person types it in the title block
        let page = self.cur_mut();
        page.title_block = match page.title_block.take() {
            Some(_) => None,
            None => Some(TitleBlock { revision: "1".into(), author, date: crate::findlayers::today(), ..Default::default() }),
        };
    }

    /// Saving stamps today's date into every title block.
    pub fn stamp_title_blocks(&mut self) {
        let today = crate::findlayers::today();
        for p in &mut self.doc.pages {
            if let Some(tb) = p.title_block.as_mut() {
                tb.date = today.clone();
            }
        }
    }

    pub fn export_cable_report(&mut self) {
        let Some(path) = crate::dialog::FileDialog::new().add_filter("CSV spreadsheet", &["csv"]).set_file_name("Cable list.csv").save_file() else { return };
        let (out, n) = cable_csv(&self.doc);
        match std::fs::write(&path, out) {
            Ok(()) => self.status = format!("Exported {n} link(s) to the cable list"),
            Err(e) => self.status = format!("Couldn't export: {e}"),
        }
    }

    /// Network reports: the cabling as "device, port, should see device, port" for checking against live neighbors.
    pub fn export_expected_neighbors(&mut self) {
        let Some(path) = crate::dialog::FileDialog::new().add_filter("CSV spreadsheet", &["csv"]).set_file_name("Expected neighbors.csv").save_file() else { return };
        let (out, n) = expected_neighbors_csv(&self.doc);
        match std::fs::write(&path, out) {
            Ok(()) => self.status = format!("Exported {n} expected neighbor row(s)"),
            Err(e) => self.status = format!("Couldn't export: {e}"),
        }
    }

    pub fn export_inventory_report(&mut self) {
        let Some(path) = crate::dialog::FileDialog::new().add_filter("CSV spreadsheet", &["csv"]).set_file_name("Inventory.csv").save_file() else { return };
        let out = inventory_csv(&self.doc);
        match std::fs::write(&path, out) {
            Ok(()) => self.status = "Exported the inventory".into(),
            Err(e) => self.status = format!("Couldn't export: {e}"),
        }
    }

    pub fn rules_window(&mut self, ctx: &egui::Context) {
        if !self.net.rules_open {
            return;
        }
        let mut open = true;
        let labels = self.data_labels();
        let mut rules = self.cur().color_rules.clone();
        let before = rules.clone();
        crate::app::window("Color by Data").open(&mut open).resizable(false).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(&*crate::locale::t("Shapes whose data matches a rule are colored (pictures get a colored outline).")).size(11.0).color(Color32::from_gray(110)));
            ui.add_space(4.0);
            let mut remove = None;
            egui::Grid::new("rules").num_columns(5).spacing([6.0, 6.0]).show(ui, |ui| {
                for (i, r) in rules.iter_mut().enumerate() {
                    egui::ComboBox::from_id_salt(("rulefield", i)).selected_text(&r.field).width(110.0).show_ui(ui, |ui| {
                        for l in &labels {
                            ui.selectable_value(&mut r.field, l.clone(), l);
                        }
                    });
                    ui.label(&*crate::locale::t("="));
                    ui.add(egui::TextEdit::singleline(&mut r.equals).desired_width(90.0));
                    ui.color_edit_button_srgba(&mut r.color);
                    if ui.small_button(SYM_CLOSE).clicked() {
                        remove = Some(i);
                    }
                    ui.end_row();
                }
            });
            if let Some(i) = remove {
                rules.remove(i);
            }
            ui.horizontal(|ui| {
                if ui.add(crate::app::primary_button(&*crate::locale::t("+ Add rule"))).clicked() {
                    let field = labels.iter().find(|l| l.eq_ignore_ascii_case("Status")).or(labels.first()).cloned().unwrap_or_else(|| "Status".into());
                    rules.push(ColorRule { field, equals: "Down".into(), color: Color32::from_rgb(0xD9, 0x3B, 0x3B) });
                }
                if ui.add(crate::app::primary_button(&*crate::locale::t("Status presets"))).on_hover_text(&*crate::locale::t("Up = green, Down = red, Maintenance = amber")).clicked() {
                    for (v, c) in [("Up", Color32::from_rgb(0x3B, 0xA5, 0x5C)), ("Down", Color32::from_rgb(0xD9, 0x3B, 0x3B)), ("Maintenance", Color32::from_rgb(0xF0, 0xA5, 0x00))] {
                        if !rules.iter().any(|r| r.field == "Status" && r.equals == v) {
                            rules.push(ColorRule { field: "Status".into(), equals: v.into(), color: c });
                        }
                    }
                }
            });
        });
        if rules != before {
            self.checkpoint();
            self.cur_mut().color_rules = rules;
        }
        self.net.rules_open = open;
    }
}

/// Port-to-port cable list of every link (with link data columns) and the number of links.
pub fn cable_csv(doc: &Document) -> (String, usize) {
    let mut fields: Vec<String> = Vec::new();
    for p in &doc.pages {
        for c in &p.connectors {
            for d in &c.data {
                if !fields.contains(&d.label) {
                    fields.push(d.label.clone());
                }
            }
        }
    }
    let mut out = String::from("Page,From device,From port,To device,To port,Link type,Label");
    for f in &fields {
        out.push(',');
        out.push_str(&q(f));
    }
    out.push('\n');
    let mut n = 0;
    for p in &doc.pages {
        for c in &p.connectors {
            n += 1;
            let cols = [p.name.clone(), end_device(p, &c.from), c.start_label.clone(), end_device(p, &c.to), c.end_label.clone(), c.link_type.map(|t| t.label().to_string()).unwrap_or_default(), c.text.clone()];
            out.push_str(&cols.iter().map(|v| q(v)).collect::<Vec<_>>().join(","));
            for f in &fields {
                out.push(',');
                out.push_str(&q(c.data.iter().find(|d| &d.label == f).map(|d| d.value.as_str()).unwrap_or("")));
            }
            out.push('\n');
        }
    }
    (out, n)
}

/// The drawing's cabling as what each device should see: one row per device and port, naming the neighbor it should be connected to and that neighbor's
/// port (every link gives two rows, one from each end). A monitoring or audit script can check these against live neighbor data (LLDP or CDP), so the drawing
/// becomes the test. Links with no device at one end are left out. Returns the table and the number of rows.
pub fn expected_neighbors_csv(doc: &Document) -> (String, usize) {
    let mut rows: Vec<[String; 5]> = Vec::new();
    for p in &doc.pages {
        for c in &p.connectors {
            let (a, b) = (end_device(p, &c.from), end_device(p, &c.to));
            if c.from.glued_shape().is_none() || c.to.glued_shape().is_none() || a.is_empty() || b.is_empty() {
                continue;
            }
            let kind = c.link_type.map(|t| t.label().to_string()).unwrap_or_default();
            rows.push([a.clone(), crate::topology::canonical_port(&c.start_label), b.clone(), crate::topology::canonical_port(&c.end_label), kind.clone()]);
            rows.push([b, crate::topology::canonical_port(&c.end_label), a, crate::topology::canonical_port(&c.start_label), kind]);
        }
    }
    rows.sort();
    rows.dedup();
    let mut out = String::from("Device,Port,Should see device,Should see port,Link type\n");
    for r in &rows {
        out.push_str(&r.iter().map(|v| q(v)).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    (out, rows.len())
}

/// Device counts by model (Model data field, else shape name) per page plus a total.
pub fn inventory_csv(doc: &Document) -> String {
    let model_of = |s: &Shape| {
        s.data
            .iter()
            .find(|d| d.label.eq_ignore_ascii_case("Model") && !d.value.trim().is_empty())
            .map(|d| d.value.trim().to_string())
            .unwrap_or_else(|| if s.kind == ShapeKind::Custom && !s.text.trim().is_empty() && s.images.is_empty() { s.text.lines().next().unwrap_or("").to_string() } else { s.kind.label().to_string() })
    };
    let mut totals: std::collections::BTreeMap<String, usize> = Default::default();
    let mut out = String::from("Page,Model,Count\n");
    for p in &doc.pages {
        let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
        for s in p.shapes.iter().filter(|s| !s.kind.is_container() && !matches!(s.kind, ShapeKind::Text | ShapeKind::Note | ShapeKind::Callout)) {
            *counts.entry(model_of(s)).or_default() += 1;
        }
        for (m, n) in counts {
            *totals.entry(m.clone()).or_default() += n;
            out.push_str(&format!("{},{},{n}\n", q(&p.name), q(&m)));
        }
    }
    for (m, n) in totals {
        out.push_str(&format!("{},{},{n}\n", q("All pages"), q(&m)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_labels_sit_near_each_end() {
        let path = vec![pos2(0.0, 0.0), pos2(200.0, 0.0)];
        let (a, b) = port_label_spots(&path);
        assert!(a.x < 40.0 && b.x > 160.0, "{a:?} {b:?}");
        assert!((a.y.abs() - 9.0).abs() < 0.01, "beside the line");
    }

    #[test]
    fn rules_and_inventory() {
        let mut doc = Document::sample();
        let p = &mut doc.pages[0];
        p.shapes[1].data.push(DataField { label: "Status".into(), value: "down".into() });
        p.shapes[1].data.push(DataField { label: "Model".into(), value: "C9300-48P".into() });
        p.color_rules.push(ColorRule { field: "Status".into(), equals: "Down".into(), color: Color32::RED });
        assert_eq!(rule_color(p, &p.shapes[1]), Some(Color32::RED), "matching ignores case");
        assert_eq!(rule_color(p, &p.shapes[0]), None);
        let csv = inventory_csv(&doc);
        assert!(csv.contains("\"C9300-48P\",1"), "{csv}");
        assert!(csv.contains("\"All pages\""));
    }
}

#[cfg(test)]
mod expected_tests {
    use super::*;

    #[test]
    fn every_link_gives_each_end_a_row_naming_what_it_should_see() {
        let doc = crate::examples::example_network();
        let (csv, n) = expected_neighbors_csv(&doc);
        let rows = crate::datalink::parse_csv(&csv);
        assert_eq!(rows.len(), n + 1, "a header and one row per device port");
        assert!(rows.iter().all(|r| r.len() == 5), "five columns on every row");
        // Both ends of a link are there: if A's port sees B's port, B's port sees A's.
        let body = &rows[1..];
        let mut checked = 0;
        for r in body.iter().filter(|r| !r[1].is_empty() && !r[3].is_empty()).take(20) {
            assert!(body.iter().any(|o| o[0] == r[2] && o[1] == r[3] && o[2] == r[0] && o[3] == r[1]), "no return row for {r:?}");
            checked += 1;
        }
        assert!(checked > 5, "the example network has named ports to check: {checked}");
        // A drawing with no links gives just the header; a line with a loose end is left out.
        let mut blank = Document::blank();
        assert_eq!(expected_neighbors_csv(&blank).1, 0);
        let id = blank.alloc_id();
        blank.pages[0].connectors.push(Connector::new(id, End::Free(eframe::egui::pos2(1.0, 1.0)), End::Free(eframe::egui::pos2(9.0, 9.0)), Routing::Straight));
        assert_eq!(expected_neighbors_csv(&blank).1, 0);
    }
}
