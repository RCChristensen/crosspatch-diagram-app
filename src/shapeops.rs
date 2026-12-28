// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Shape operations on two or more selected shapes: Union (merge into one outline), Combine (keep what
//! does not overlap), Fragment (cut into every separate piece), Intersect (keep only the overlap) and
//! Subtract (cut the later shapes out of the first). The result is an ordinary editable shape in the
//! look of the first shape selected.
//!
//! The geometry works on "regions": lists of closed loops, outer edges running one way and holes the
//! other, so the inside is always on the same side. Both regions are cut at every place their edges
//! cross, each little piece of edge is judged inside, outside or shared with the other region, and the
//! pieces the operation wants are joined back into loops. A hole is drawn as a filled outline with a
//! hairline slit to it (so every picture format fills it correctly) plus separate line-only outlines.

use crate::app::*;
use crate::model::*;
use eframe::egui::{Pos2, pos2, vec2};

type P = (f64, f64);
pub type Region = Vec<Vec<P>>;

/// Points closer than this (page pixels) are the same point; an edge this close to a point passes through it.
const EPS: f64 = 1e-3;
/// Loops enclosing less than this (square pixels) are slivers from rounding and are dropped.
const MIN_AREA: f64 = 0.05;
/// A shape operation refuses regions with more edges than this (it is quadratic in the edges).
const MAX_EDGES: usize = 6000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Union,
    Combine,
    Fragment,
    Intersect,
    Subtract,
}

impl Op {
    pub const ALL: [Op; 5] = [Op::Union, Op::Combine, Op::Fragment, Op::Intersect, Op::Subtract];

    pub fn label(self) -> &'static str {
        match self {
            Op::Union => "Union",
            Op::Combine => "Combine",
            Op::Fragment => "Fragment",
            Op::Intersect => "Intersect",
            Op::Subtract => "Subtract",
        }
    }

    pub fn help(self) -> &'static str {
        match self {
            Op::Union => "Merge the selected shapes into one outline",
            Op::Combine => "Merge them but cut out the parts where they overlap",
            Op::Fragment => "Cut them into every separate piece (overlaps become pieces of their own)",
            Op::Intersect => "Keep only the part where all of them overlap",
            Op::Subtract => "Cut the other selected shapes out of the first one selected",
        }
    }
}

fn signed_area(l: &[P]) -> f64 {
    let n = l.len();
    (0..n).map(|i| l[i].0 * l[(i + 1) % n].1 - l[(i + 1) % n].0 * l[i].1).sum::<f64>() / 2.0
}

/// Outer loops get a positive area and holes a negative one.
fn normalize(region: Region) -> Region {
    region.into_iter().filter(|l| l.len() >= 3 && signed_area(l).abs() >= MIN_AREA).collect()
}

/// A plain polygon as a region (turned the right way round).
pub fn region_of_polygon(mut poly: Vec<P>) -> Region {
    poly.dedup_by(|a, b| (a.0 - b.0).abs() < EPS && (a.1 - b.1).abs() < EPS);
    if poly.len() > 1 && same(poly[0], *poly.last().unwrap()) {
        poly.pop();
    }
    if poly.len() < 3 || signed_area(&poly).abs() < MIN_AREA {
        return Vec::new();
    }
    if signed_area(&poly) < 0.0 {
        poly.reverse();
    }
    vec![poly]
}

fn same(a: P, b: P) -> bool {
    (a.0 - b.0).abs() < EPS && (a.1 - b.1).abs() < EPS
}

/// Inside the region? (Even-odd over all its loops, so holes count.)
fn inside(region: &Region, p: P) -> bool {
    let mut c = false;
    for l in region {
        let n = l.len();
        for i in 0..n {
            let (a, b) = (l[i], l[(i + 1) % n]);
            if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 {
                c = !c;
            }
        }
    }
    c
}

fn dist_to_segment(p: P, a: P, b: P) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 < 1e-18 { 0.0 } else { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0) };
    ((p.0 - a.0 - t * dx).powi(2) + (p.1 - a.1 - t * dy).powi(2)).sqrt()
}

fn edges_of(region: &Region) -> Vec<(P, P)> {
    region.iter().flat_map(|l| (0..l.len()).map(move |i| (l[i], l[(i + 1) % l.len()]))).collect()
}

/// An edge cut wherever the other region's edges cross it or touch it.
fn cut(e: (P, P), other: &[(P, P)]) -> Vec<(P, P)> {
    let (a, b) = e;
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    if len2 < EPS * EPS {
        return Vec::new();
    }
    let mut ts: Vec<f64> = vec![0.0, 1.0];
    let along = |p: P| ((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2;
    for &(c, d) in other {
        // The other edge's ends lying on this edge (a touch, a T-junction, or the end of an overlap).
        for q in [c, d] {
            if dist_to_segment(q, a, b) < EPS {
                ts.push(along(q));
            }
        }
        // A proper crossing.
        let (ex, ey) = (d.0 - c.0, d.1 - c.1);
        let den = dx * ey - dy * ex;
        if den.abs() < 1e-12 {
            continue;
        }
        let t = ((c.0 - a.0) * ey - (c.1 - a.1) * ex) / den;
        let u = ((c.0 - a.0) * dy - (c.1 - a.1) * dx) / den;
        if t > 0.0 && t < 1.0 && u > 0.0 && u < 1.0 {
            ts.push(t);
        }
    }
    ts.retain(|t| (0.0..=1.0).contains(t));
    ts.sort_by(|x, y| x.total_cmp(y));
    let pt = |t: f64| if t <= 0.0 { a } else if t >= 1.0 { b } else { (a.0 + dx * t, a.1 + dy * t) };
    let mut out = Vec::new();
    for w in ts.windows(2) {
        let (p, q) = (pt(w[0]), pt(w[1]));
        if !same(p, q) {
            out.push((p, q));
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Where {
    In,
    Out,
    /// Along an edge of the other region, running the same way.
    Same,
    /// Along an edge of the other region, running the opposite way.
    Opposite,
}

fn classify(e: (P, P), other: &Region, other_edges: &[(P, P)]) -> Where {
    let m = ((e.0.0 + e.1.0) / 2.0, (e.0.1 + e.1.1) / 2.0);
    for &(c, d) in other_edges {
        if dist_to_segment(m, c, d) < EPS {
            let dot = (e.1.0 - e.0.0) * (d.0 - c.0) + (e.1.1 - e.0.1) * (d.1 - c.1);
            return if dot > 0.0 { Where::Same } else { Where::Opposite };
        }
    }
    if inside(other, m) { Where::In } else { Where::Out }
}

type Key = (i64, i64);

fn key(p: P) -> Key {
    ((p.0 * 1000.0).round() as i64, (p.1 * 1000.0).round() as i64)
}

/// Join directed edges end to start into closed loops.
fn stitch(edges: Vec<(P, P)>) -> Region {
    let mut from: std::collections::HashMap<Key, Vec<usize>> = Default::default();
    for (i, e) in edges.iter().enumerate() {
        from.entry(key(e.0)).or_default().push(i);
    }
    let mut used = vec![false; edges.len()];
    let mut out: Region = Vec::new();
    for start in 0..edges.len() {
        if used[start] {
            continue;
        }
        used[start] = true;
        let mut l = vec![edges[start].0];
        let first = key(edges[start].0);
        let mut at = edges[start].1;
        let mut closed = false;
        for _ in 0..=edges.len() {
            if key(at) == first {
                closed = true;
                break;
            }
            l.push(at);
            // At a point where several edges leave, take the one that turns most sharply to the left.
            let back = (l[l.len() - 2], at);
            let heading = (back.1.0 - back.0.0, back.1.1 - back.0.1);
            let next = from.get(&key(at)).and_then(|v| {
                v.iter()
                    .copied()
                    .filter(|i| !used[*i])
                    .max_by(|x, y| turn(heading, &edges[*x]).total_cmp(&turn(heading, &edges[*y])))
            });
            let Some(n) = next else { break };
            used[n] = true;
            at = edges[n].1;
        }
        if closed {
            out.push(l);
        }
    }
    normalize(out)
}

/// How far left an edge turns from a heading (larger = more to the left).
fn turn(h: P, e: &(P, P)) -> f64 {
    let d = (e.1.0 - e.0.0, e.1.1 - e.0.1);
    (h.0 * d.1 - h.1 * d.0).atan2(h.0 * d.0 + h.1 * d.1)
}

/// One boolean operation between two regions.
pub fn clip(a: &Region, b: &Region, op: Op) -> Result<Region, String> {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => return Ok(Vec::new()),
        (true, false) => return Ok(if op == Op::Union { b.clone() } else { Vec::new() }),
        (false, true) => return Ok(if matches!(op, Op::Union | Op::Subtract) { a.clone() } else { Vec::new() }),
        _ => {}
    }
    let (ea, eb) = (edges_of(a), edges_of(b));
    if ea.len() + eb.len() > MAX_EDGES {
        return Err("These shapes have too many edges for a shape operation".into());
    }
    let mut kept: Vec<(P, P)> = Vec::new();
    for e in ea.iter().flat_map(|e| cut(*e, &eb)) {
        let w = classify(e, b, &eb);
        let keep = match op {
            Op::Union => matches!(w, Where::Out | Where::Same),
            Op::Intersect => matches!(w, Where::In | Where::Same),
            Op::Subtract => matches!(w, Where::Out | Where::Opposite),
            Op::Combine | Op::Fragment => unreachable!("composed from the others"),
        };
        if keep {
            kept.push(e);
        }
    }
    for e in eb.iter().flat_map(|e| cut(*e, &ea)) {
        let w = classify(e, a, &ea);
        match op {
            Op::Union if w == Where::Out => kept.push(e),
            Op::Intersect if w == Where::In => kept.push(e),
            Op::Subtract if w == Where::In => kept.push((e.1, e.0)),
            _ => {}
        }
    }
    Ok(stitch(kept))
}

pub fn union(a: &Region, b: &Region) -> Result<Region, String> {
    clip(a, b, Op::Union)
}

pub fn subtract(a: &Region, b: &Region) -> Result<Region, String> {
    clip(a, b, Op::Subtract)
}

pub fn intersect(a: &Region, b: &Region) -> Result<Region, String> {
    clip(a, b, Op::Intersect)
}

/// Total area of a region (holes taken off).
pub fn area(r: &Region) -> f64 {
    r.iter().map(|l| signed_area(l)).sum()
}

/// What each operation makes out of the regions of the selected shapes, in the order they were selected.
/// Fragment gives several regions, the others one.
pub fn operate(op: Op, regions: &[Region]) -> Result<Vec<Region>, String> {
    let Some(first) = regions.first() else { return Ok(Vec::new()) };
    match op {
        Op::Union => {
            let mut acc = first.clone();
            for r in &regions[1..] {
                acc = union(&acc, r)?;
            }
            Ok(vec![acc])
        }
        Op::Subtract => {
            let mut acc = first.clone();
            for r in &regions[1..] {
                acc = subtract(&acc, r)?;
            }
            Ok(vec![acc])
        }
        Op::Intersect => {
            let mut acc = first.clone();
            for r in &regions[1..] {
                acc = intersect(&acc, r)?;
            }
            Ok(vec![acc])
        }
        Op::Combine => {
            // What is covered an odd number of times: the union with the overlaps cut out.
            let mut acc = first.clone();
            for r in &regions[1..] {
                let both = intersect(&acc, r)?;
                acc = subtract(&union(&acc, r)?, &both)?;
            }
            Ok(vec![acc])
        }
        Op::Fragment => {
            let mut pieces: Vec<Region> = vec![first.clone()];
            for r in &regions[1..] {
                let mut next: Vec<Region> = Vec::new();
                let mut covered: Region = Vec::new();
                for p in &pieces {
                    next.push(intersect(p, r)?);
                    next.push(subtract(p, r)?);
                    covered = union(&covered, p)?;
                }
                next.push(subtract(r, &covered)?);
                pieces = next.into_iter().filter(|p| area(p) >= MIN_AREA).collect();
            }
            Ok(pieces)
        }
    }
}

/// Trim: each region with everything the other regions cover cut away, as separate pieces: (index of the region it came from, the piece).
/// Where two shapes overlap, the overlap is gone from both.
pub fn trim(regions: &[Region]) -> Result<Vec<(usize, Region)>, String> {
    let mut out = Vec::new();
    for (i, r) in regions.iter().enumerate() {
        let mut others: Region = Vec::new();
        for (j, o) in regions.iter().enumerate() {
            if j != i {
                others = union(&others, o)?;
            }
        }
        let rest = subtract(r, &others)?;
        for island in islands(&rest) {
            if area(&island) >= MIN_AREA {
                out.push((i, island));
            }
        }
    }
    Ok(out)
}

/// Most corners an outline may have for Offset (every corner and edge is a piece that is merged in).
pub const MAX_OFFSET_CORNERS: usize = 80;

/// Offset: the outline grown by `d` page pixels (or shrunk, for a negative `d`), corners rounded when growing. Done with the engine already here:
/// a band `d` wide is laid along every edge and a round dot at every corner, and the band is merged into the region (grow) or cut out of it (shrink).
pub fn offset(region: &Region, d: f64) -> Result<Region, String> {
    let r = d.abs();
    if r < EPS {
        return Ok(region.clone());
    }
    if region.iter().map(Vec::len).sum::<usize>() > MAX_OFFSET_CORNERS {
        return Err(format!("this outline has too many corners for Offset (more than {MAX_OFFSET_CORNERS})"));
    }
    let mut band: Region = Vec::new();
    for l in region {
        let n = l.len();
        for i in 0..n {
            let (a, b) = (l[i], l[(i + 1) % n]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len = (dx * dx + dy * dy).sqrt();
            if len < EPS {
                continue;
            }
            let (nx, ny) = (-dy / len * r, dx / len * r);
            band = union(&band, &region_of_polygon(vec![(a.0 + nx, a.1 + ny), (b.0 + nx, b.1 + ny), (b.0 - nx, b.1 - ny), (a.0 - nx, a.1 - ny)]))?;
            // A round dot at the corner (16 sides).
            let dot: Vec<P> = (0..16).map(|k| {
                let t = k as f64 / 16.0 * std::f64::consts::TAU;
                (a.0 + r * t.cos(), a.1 + r * t.sin())
            }).collect();
            band = union(&band, &region_of_polygon(dot))?;
        }
    }
    if d > 0.0 { union(region, &band) } else { subtract(region, &band) }
}

/// Split a region into its separate islands (each outer loop with the holes inside it).
pub fn islands(region: &Region) -> Vec<Region> {
    let outers: Vec<&Vec<P>> = region.iter().filter(|l| signed_area(l) > 0.0).collect();
    let mut out: Vec<Region> = outers.iter().map(|o| vec![(*o).clone()]).collect();
    for hole in region.iter().filter(|l| signed_area(l) < 0.0) {
        let best = (0..outers.len())
            .filter(|i| inside(&vec![outers[*i].clone()], hole[0]))
            .min_by(|x, y| signed_area(outers[*x]).total_cmp(&signed_area(outers[*y])));
        if let Some(i) = best {
            out[i].push(hole.clone());
        }
    }
    out
}

/// An outer loop and its holes as one outline: each hole joined to the outside by a hairline slit.
fn slit_polygon(island: &Region) -> Vec<P> {
    let mut poly = island[0].clone();
    let mut holes: Vec<Vec<P>> = island[1..].to_vec();
    // Joining the right-most hole first keeps the slits from crossing each other.
    holes.sort_by(|a, b| b.iter().map(|p| p.0).fold(f64::MIN, f64::max).total_cmp(&a.iter().map(|p| p.0).fold(f64::MIN, f64::max)));
    let crosses = |a: P, b: P, loops: &[&Vec<P>]| {
        loops.iter().any(|l| {
            (0..l.len()).any(|i| {
                let (c, d) = (l[i], l[(i + 1) % l.len()]);
                if same(c, a) || same(c, b) || same(d, a) || same(d, b) {
                    return false;
                }
                let o = |p: P, q: P, r: P| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
                o(a, b, c) * o(a, b, d) < 0.0 && o(c, d, a) * o(c, d, b) < 0.0
            })
        })
    };
    for (n, hole) in holes.iter().enumerate() {
        // The hole's right-most point, joined to the nearest outline point it can see.
        let hi = (0..hole.len()).max_by(|x, y| hole[*x].0.total_cmp(&hole[*y].0)).unwrap_or(0);
        let h = hole[hi];
        let others: Vec<&Vec<P>> = std::iter::once(&poly).chain(holes[n..].iter()).collect();
        let target = (0..poly.len())
            .filter(|i| !crosses(h, poly[*i], &others))
            .min_by(|x, y| ((poly[*x].0 - h.0).powi(2) + (poly[*x].1 - h.1).powi(2)).total_cmp(&((poly[*y].0 - h.0).powi(2) + (poly[*y].1 - h.1).powi(2))));
        let Some(v) = target else { continue };
        let mut joined: Vec<P> = poly[..=v].to_vec();
        joined.extend((0..=hole.len()).map(|k| hole[(hi + k) % hole.len()]));
        joined.extend_from_slice(&poly[v..]);
        poly = joined;
    }
    poly
}

/// The paths of a custom shape for a region, with the shape's middle and size: (paths, middle, size).
pub fn paths_for(region: &Region) -> Option<(Vec<GeomPath>, Pos2, eframe::egui::Vec2)> {
    if region.is_empty() {
        return None;
    }
    let (mut lo, mut hi) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
    for p in region.iter().flatten() {
        lo = (lo.0.min(p.0), lo.1.min(p.1));
        hi = (hi.0.max(p.0), hi.1.max(p.1));
    }
    let size = ((hi.0 - lo.0).max(2.0), (hi.1 - lo.1).max(2.0));
    let mid = ((lo.0 + hi.0) / 2.0, (lo.1 + hi.1) / 2.0);
    let norm = |l: &[P]| -> Vec<Pos2> { l.iter().map(|p| pos2(((p.0 - mid.0) / size.0) as f32, ((p.1 - mid.1) / size.1) as f32)).collect() };
    let mut paths = Vec::new();
    for island in islands(region) {
        let fill = if island.len() == 1 { island[0].clone() } else { slit_polygon(&island) };
        paths.push(GeomPath { pts: norm(&fill), closed: true, fill: true, line: island.len() == 1, fill_color: None, line_color: None, line_width: None });
        if island.len() > 1 {
            for l in &island {
                paths.push(GeomPath { pts: norm(l), closed: true, fill: false, line: true, fill_color: None, line_color: None, line_width: None });
            }
        }
    }
    Some((paths, pos2(mid.0 as f32, mid.1 as f32), vec2(size.0 as f32, size.1 as f32)))
}

/// A shape as a region on the page: its outline (turned and moved as drawn), or for a drawn shape its filled closed paths.
pub fn region_of_shape(s: &Shape) -> Result<Region, String> {
    let to_page = |p: Pos2| -> P {
        let q = s.to_page(p);
        (q.x as f64, q.y as f64)
    };
    let rect = || {
        let r = s.local_rect();
        region_of_polygon([r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()].iter().map(|p| to_page(*p)).collect())
    };
    if s.kind == ShapeKind::Custom {
        let loops: Vec<Vec<P>> = s
            .paths
            .iter()
            .filter(|p| p.closed && p.fill && p.pts.len() >= 3)
            .map(|p| p.pts.iter().map(|q| to_page(pos2(q.x * s.size.x, q.y * s.size.y))).collect())
            .collect();
        if loops.is_empty() {
            return Ok(if s.paths.is_empty() { rect() } else { Vec::new() });
        }
        // Several filled loops make up one shape: they are merged (a loop inside another is not a hole here, as
        // such shapes are drawn with each path filled on its own).
        let mut acc: Region = Vec::new();
        for l in loops {
            acc = union(&acc, &region_of_polygon(l))?;
        }
        return Ok(acc);
    }
    let (main, _) = s.outline();
    let region = region_of_polygon(main.iter().map(|p| to_page(*p)).collect());
    Ok(if region.is_empty() { rect() } else { region })
}

impl Page {
    /// Take shapes out of the page; lines that were glued to them keep their place as free ends.
    fn remove_shapes_keeping_lines(&mut self, gone: &[u64]) {
        let ends: Vec<(u64, Pos2, Pos2)> = self.connectors.iter().map(|c| {
            let ((a, _), (b, _)) = self.connector_ends(c);
            (c.id, a, b)
        }).collect();
        for c in &mut self.connectors {
            let (_, a, b) = *ends.iter().find(|u| u.0 == c.id).unwrap();
            if c.from.glued_shape().is_some_and(|s| gone.contains(&s)) {
                c.from = End::Free(a);
            }
            if c.to.glued_shape().is_some_and(|s| gone.contains(&s)) {
                c.to = End::Free(b);
            }
        }
        self.shapes.retain(|s| !gone.contains(&s.id));
    }
}

/// Turn a shape into the drawn outline `paths` (an ordinary editable shape), keeping its look, label, data and links.
fn make_outline(s: &mut Shape, paths: Vec<GeomPath>, mid: Pos2, size: eframe::egui::Vec2) {
    s.kind = ShapeKind::Custom;
    s.paths = paths;
    s.images.clear();
    s.center = mid;
    s.size = size;
    s.angle = 0.0;
    s.flip_x = false;
    s.flip_y = false;
}

impl App {
    /// The selected shapes as regions, or why that cannot be done.
    fn regions_for(&mut self, what: &str, need: usize) -> Option<(Vec<u64>, Vec<Shape>, Vec<Region>)> {
        let ids = self.selected_shapes();
        if ids.len() < need {
            self.status = format!("{what}: select {} first", if need == 1 { "a shape".to_string() } else { format!("{need} or more shapes") });
            return None;
        }
        let shapes: Vec<Shape> = ids.iter().filter_map(|id| self.cur().shape(*id)).cloned().collect();
        if shapes.iter().any(|s| s.kind.is_container() || s.lock.pos || s.lock.size) {
            self.status = format!("{what}: containers and locked shapes can't be used (unlock them first)");
            return None;
        }
        match shapes.iter().map(region_of_shape).collect::<Result<Vec<Region>, String>>() {
            Ok(r) => Some((ids, shapes, r)),
            Err(e) => {
                self.status = format!("{what}: {e}");
                None
            }
        }
    }

    /// Put `pieces` (region, with the index of the shape it belongs to) in place of the selected shapes: the biggest piece of each shape keeps that shape
    /// (so its lines stay on it), the other pieces become shapes of the same look, and a shape with no piece left is taken away.
    fn replace_with_pieces(&mut self, ids: &[u64], shapes: &[Shape], pieces: Vec<(usize, Region)>) -> Vec<u64> {
        let mut result: Vec<u64> = Vec::new();
        let mut gone: Vec<u64> = Vec::new();
        for (i, original) in shapes.iter().enumerate() {
            let mut mine: Vec<&Region> = pieces.iter().filter(|(k, _)| *k == i).map(|(_, r)| r).collect();
            mine.sort_by(|a, b| area(b).total_cmp(&area(a)));
            let mut first = true;
            for piece in mine {
                let Some((paths, mid, size)) = paths_for(piece) else { continue };
                if first {
                    if let Some(s) = self.cur_mut().shape_mut(ids[i]) {
                        make_outline(s, paths, mid, size);
                    }
                    result.push(ids[i]);
                    first = false;
                } else {
                    let id = self.doc.alloc_id();
                    let mut s = original.clone();
                    s.id = id;
                    s.text.clear();
                    s.rich.clear();
                    make_outline(&mut s, paths, mid, size);
                    self.cur_mut().shapes.push(s);
                    result.push(id);
                }
            }
            if first {
                gone.push(ids[i]);
            }
        }
        self.cur_mut().remove_shapes_keeping_lines(&gone);
        result
    }

    /// Home > Operations > Trim: where selected shapes overlap, the overlap is cut away from all of them, leaving the pieces.
    pub fn shape_trim(&mut self) {
        let Some((ids, shapes, regions)) = self.regions_for("Trim", 2) else { return };
        let pieces = match trim(&regions) {
            Ok(p) => p,
            Err(e) => {
                self.status = format!("Trim: {e}");
                return;
            }
        };
        if pieces.iter().map(|(_, r)| area(r)).sum::<f64>() >= regions.iter().map(area).sum::<f64>() - MIN_AREA {
            self.status = "Trim: these shapes don't overlap, so nothing was cut".into();
            return;
        }
        self.checkpoint();
        let new_ids = self.replace_with_pieces(&ids, &shapes, pieces);
        self.selection = new_ids.iter().map(|id| Sel::Shape(*id)).collect();
        self.status = format!("Trim: {} piece(s) left", new_ids.len());
    }

    /// Home > Operations > Offset Outline: each selected shape grown (positive) or shrunk (negative) by `by` page pixels.
    pub fn shape_offset(&mut self, by: f32) {
        let Some((ids, shapes, regions)) = self.regions_for("Offset", 1) else { return };
        let mut pieces: Vec<(usize, Region)> = Vec::new();
        for (i, r) in regions.iter().enumerate() {
            match offset(r, by as f64) {
                Ok(o) => pieces.extend(islands(&o).into_iter().filter(|x| area(x) >= MIN_AREA).map(|x| (i, x))),
                Err(e) => {
                    self.status = format!("Offset: {e}");
                    return;
                }
            }
        }
        self.checkpoint();
        let new_ids = self.replace_with_pieces(&ids, &shapes, pieces);
        self.selection = new_ids.iter().map(|id| Sel::Shape(*id)).collect();
        self.status = if new_ids.len() < ids.len() { format!("Offset: {} shape(s) shrank to nothing and were taken away", ids.len() - new_ids.len()) } else { format!("Offset by {by} pt") };
    }

    /// Run a shape operation on the selected shapes.
    pub fn shape_operation(&mut self, op: Op) {
        let ids = self.selected_shapes();
        if ids.len() < 2 {
            self.status = format!("{}: select two or more shapes first", op.label());
            return;
        }
        let page = self.cur();
        let shapes: Vec<Shape> = ids.iter().filter_map(|id| page.shape(*id)).cloned().collect();
        if shapes.iter().any(|s| s.kind.is_container() || s.lock.pos || s.lock.size) {
            self.status = format!("{}: containers and locked shapes can't be used (unlock them first)", op.label());
            return;
        }
        let regions: Result<Vec<Region>, String> = shapes.iter().map(region_of_shape).collect();
        let result = regions.and_then(|r| operate(op, &r));
        let regions = match result {
            Ok(r) => r.into_iter().filter(|r| area(r) >= MIN_AREA).collect::<Vec<_>>(),
            Err(e) => {
                self.status = e;
                return;
            }
        };
        if regions.is_empty() {
            self.status = match op {
                Op::Intersect => "These shapes don't overlap, so there is nothing to keep".into(),
                _ => format!("{} left nothing: no shape was changed", op.label()),
            };
            return;
        }
        // Fragment makes a shape for every separate island; the others one shape per island of their single region.
        let islands: Vec<Region> = regions.iter().flat_map(islands).collect();
        self.checkpoint();
        let template = shapes[0].clone();
        let mut new_ids = Vec::new();
        let mut made = Vec::new();
        for (i, island) in islands.iter().enumerate() {
            let Some((paths, mid, size)) = paths_for(island) else { continue };
            let id = self.doc.alloc_id();
            let mut s = Shape::new(id, ShapeKind::Custom, mid);
            // The look (and for single results, the label and data) of the first shape selected.
            s.style = template.style;
            s.layer = template.layer;
            s.size = size;
            s.paths = paths;
            s.text.clear();
            if i == 0 && op != Op::Fragment {
                s.text = template.text.clone();
                s.data = template.data.clone();
                s.link_url = template.link_url.clone();
                s.page_link = template.page_link.clone();
            }
            new_ids.push(id);
            made.push(s);
        }
        let ends: Vec<(u64, Pos2, Pos2)> = {
            let page = self.cur();
            page.connectors.iter().map(|c| {
                let ((a, _), (b, _)) = page.connector_ends(c);
                (c.id, a, b)
            }).collect()
        };
        let first_new = new_ids.first().copied();
        let page = self.cur_mut();
        for c in &mut page.connectors {
            let (_, a, b) = *ends.iter().find(|u| u.0 == c.id).unwrap();
            let glued = |e: &End| e.glued_shape().is_some_and(|s| ids.contains(&s));
            // Lines that were on the shapes stay on the result if there is one result, else keep their place.
            if glued(&c.from) {
                c.from = if op == Op::Fragment { End::Free(a) } else { first_new.map(|shape| End::Shape { shape }).unwrap_or(End::Free(a)) };
            }
            if glued(&c.to) {
                c.to = if op == Op::Fragment { End::Free(b) } else { first_new.map(|shape| End::Shape { shape }).unwrap_or(End::Free(b)) };
            }
        }
        page.shapes.retain(|s| !ids.contains(&s.id));
        page.shapes.extend(made);
        self.selection = new_ids.iter().map(|id| Sel::Shape(*id)).collect();
        self.status = match op {
            Op::Fragment => format!("Fragment: {} piece(s)", new_ids.len()),
            _ => format!("{} done", op.label()),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: f64, y: f64, s: f64) -> Region {
        region_of_polygon(vec![(x, y), (x + s, y), (x + s, y + s), (x, y + s)])
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn overlapping_squares_union_intersect_and_subtract() {
        let (a, b) = (square(0.0, 0.0, 100.0), square(50.0, 50.0, 100.0));
        assert!(near(area(&union(&a, &b).unwrap()), 10000.0 + 10000.0 - 2500.0));
        assert!(near(area(&intersect(&a, &b).unwrap()), 2500.0));
        assert!(near(area(&subtract(&a, &b).unwrap()), 7500.0));
        assert!(near(area(&subtract(&b, &a).unwrap()), 7500.0));
        assert_eq!(union(&a, &b).unwrap().len(), 1, "one outline");
    }

    #[test]
    fn shapes_that_do_not_touch_or_that_sit_inside_each_other() {
        let (a, far) = (square(0.0, 0.0, 100.0), square(500.0, 0.0, 50.0));
        assert!(intersect(&a, &far).unwrap().is_empty());
        assert_eq!(union(&a, &far).unwrap().len(), 2);
        assert!(near(area(&subtract(&a, &far).unwrap()), 10000.0));
        // A small square inside a big one: subtracting makes a hole, intersecting gives the small one.
        let small = square(30.0, 30.0, 40.0);
        let holed = subtract(&a, &small).unwrap();
        assert_eq!(holed.len(), 2, "outline and hole");
        assert!(near(area(&holed), 10000.0 - 1600.0));
        assert!(near(area(&intersect(&a, &small).unwrap()), 1600.0));
        assert!(near(area(&union(&a, &small).unwrap()), 10000.0));
        assert!(subtract(&small, &a).unwrap().is_empty());
    }

    #[test]
    fn squares_sharing_an_edge_merge_and_identical_squares_are_themselves() {
        let (a, b) = (square(0.0, 0.0, 100.0), square(100.0, 0.0, 100.0));
        let u = union(&a, &b).unwrap();
        assert_eq!(u.len(), 1);
        assert!(near(area(&u), 20000.0));
        assert!(intersect(&a, &b).unwrap().is_empty(), "touching is not overlapping");
        assert!(near(area(&union(&a, &a).unwrap()), 10000.0));
        assert!(near(area(&intersect(&a, &a).unwrap()), 10000.0));
        assert!(subtract(&a, &a).unwrap().is_empty());
        // Sharing only part of an edge.
        let c = square(100.0, 40.0, 100.0);
        assert!(near(area(&union(&a, &c).unwrap()), 20000.0));
    }

    #[test]
    fn trim_cuts_the_overlap_out_of_both_and_offset_grows_and_shrinks() {
        let (a, b) = (square(0.0, 0.0, 100.0), square(50.0, 50.0, 100.0));
        let pieces = trim(&[a.clone(), b.clone()]).unwrap();
        // Each square lost the 50 by 50 overlap: 7500 each, in an L shape.
        let total: f64 = pieces.iter().map(|(_, r)| area(r)).sum();
        assert!(near(total, 15000.0), "{total}");
        assert_eq!(pieces.iter().filter(|(i, _)| *i == 0).count(), 1);
        // Squares that do not touch lose nothing.
        let far = square(500.0, 0.0, 50.0);
        assert!(near(trim(&[a.clone(), far]).unwrap().iter().map(|(_, r)| area(r)).sum::<f64>(), 12500.0));
        // Growing a 100 square by 10 gives a 120 square with round corners (a bit less than 120 x 120); shrinking gives an 80 square.
        let grown = area(&offset(&a, 10.0).unwrap());
        let rounded = 100.0 * 100.0 + 4.0 * 100.0 * 10.0 + std::f64::consts::PI * 100.0;
        assert!((grown - rounded).abs() < 40.0, "{grown} vs {rounded}");
        assert!(near(area(&offset(&a, -10.0).unwrap()), 80.0 * 80.0));
        // Shrinking past nothing leaves nothing; zero changes nothing; a too-detailed outline is refused.
        assert!(offset(&a, -60.0).unwrap().is_empty());
        assert!(near(area(&offset(&a, 0.0).unwrap()), 10000.0));
        let circle: Vec<P> = (0..200).map(|k| ((k as f64 / 200.0 * std::f64::consts::TAU).cos() * 50.0, (k as f64 / 200.0 * std::f64::consts::TAU).sin() * 50.0)).collect();
        assert!(offset(&region_of_polygon(circle), 5.0).is_err());
    }

    #[test]
    fn trim_and_offset_work_on_selected_shapes_and_undo() {
        let mut app = crate::app::App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        app.doc = Document::blank();
        let add = |app: &mut crate::app::App, x: f32| {
            let id = app.doc.alloc_id();
            let mut s = Shape::new(id, ShapeKind::Rectangle, pos2(x, 300.0));
            s.size = vec2(100.0, 100.0);
            s.text = format!("S{x}");
            app.cur_mut().shapes.push(s);
            id
        };
        let (a, b) = (add(&mut app, 300.0), add(&mut app, 350.0));
        app.selection = vec![Sel::Shape(a), Sel::Shape(b)];
        app.shape_trim();
        assert!(app.status.starts_with("Trim:"), "{}", app.status);
        assert_eq!(app.cur().shapes.len(), 2, "each square keeps one piece");
        assert!(app.cur().shapes.iter().all(|s| s.kind == ShapeKind::Custom && s.text.starts_with('S')), "look and label kept");
        app.do_undo();
        assert!(app.cur().shapes.iter().all(|s| s.kind == ShapeKind::Rectangle));
        // Offset one shape.
        app.selection = vec![Sel::Shape(a)];
        app.shape_offset(10.0);
        let s = app.cur().shape(a).unwrap();
        assert!(s.size.x > 115.0 && s.size.x < 125.0, "{:?}", s.size);
        // Shrinking to nothing takes the shape away, and its lines stay as free ends.
        let c = app.doc.alloc_id();
        app.cur_mut().connectors.push(Connector::new(c, End::Shape { shape: b }, End::Free(pos2(900.0, 900.0)), Routing::Straight));
        app.selection = vec![Sel::Shape(b)];
        app.shape_offset(-80.0);
        assert!(app.cur().shape(b).is_none());
        assert!(matches!(app.cur().connector(c).unwrap().from, End::Free(_)));
        // Nothing selected, or shapes that don't overlap, say so.
        app.selection.clear();
        app.shape_offset(5.0);
        assert!(app.status.contains("select a shape"));
    }

    #[test]
    fn combine_cuts_out_the_overlap_and_fragment_cuts_every_piece() {
        let (a, b) = (square(0.0, 0.0, 100.0), square(50.0, 50.0, 100.0));
        let c = operate(Op::Combine, &[a.clone(), b.clone()]).unwrap();
        assert!(near(area(&c[0]), 20000.0 - 5000.0), "{}", area(&c[0]));
        let f = operate(Op::Fragment, &[a.clone(), b.clone()]).unwrap();
        assert_eq!(f.len(), 3);
        let mut areas: Vec<f64> = f.iter().map(area).collect();
        areas.sort_by(|x, y| x.total_cmp(y));
        assert!(near(areas[0], 2500.0) && near(areas[1], 7500.0) && near(areas[2], 7500.0), "{areas:?}");
        // A third square across both: every piece is still separate and nothing is counted twice.
        let third = square(25.0, 25.0, 100.0);
        let f3 = operate(Op::Fragment, &[a.clone(), b.clone(), third.clone()]).unwrap();
        let total: f64 = f3.iter().map(area).sum();
        let all = union(&union(&a, &b).unwrap(), &third).unwrap();
        assert!(near(total, area(&all)), "{total} vs {}", area(&all));
    }

    #[test]
    fn rounded_shapes_work_too_and_a_hole_gets_a_slit_that_fills_properly() {
        let circle = |cx: f64, cy: f64, r: f64| region_of_polygon((0..48).map(|i| (cx + r * (i as f64 / 48.0 * std::f64::consts::TAU).cos(), cy + r * (i as f64 / 48.0 * std::f64::consts::TAU).sin())).collect());
        let (big, small) = (circle(100.0, 100.0, 80.0), circle(100.0, 100.0, 30.0));
        let ring = subtract(&big, &small).unwrap();
        assert!(near(area(&ring), area(&big) - area(&small)));
        let (paths, _, size) = paths_for(&ring).unwrap();
        assert_eq!(paths.len(), 3, "a filled outline with a slit, then the two lines");
        assert!(paths[0].fill && !paths[0].line && !paths[1].fill && paths[1].line);
        assert!(size.x > 150.0);
        // The slit outline fills to the ring's area.
        let pts: Vec<Pos2> = paths[0].pts.iter().map(|p| pos2(p.x * size.x, p.y * size.y)).collect();
        let tris = crate::render::triangulate(&pts);
        let filled: f32 = tris.iter().map(|t| ((pts[t[1]] - pts[t[0]]).x * (pts[t[2]] - pts[t[0]]).y - (pts[t[1]] - pts[t[0]]).y * (pts[t[2]] - pts[t[0]]).x).abs() / 2.0).sum();
        assert!((filled as f64 - area(&ring)).abs() < area(&ring) * 0.03, "filled {filled} of {}", area(&ring));
    }

    #[test]
    fn the_buttons_work_on_selected_shapes_and_keep_lines_attached() {
        let mut h = crate::tests::ui::Harness::new();
        h.app.doc = Document::blank();
        h.app.page = 0;
        let a = h.app.add_shape(ShapeKind::Rectangle, pos2(300.0, 300.0));
        let b = h.app.add_shape(ShapeKind::Ellipse, pos2(360.0, 330.0));
        let far = h.app.add_shape(ShapeKind::Rectangle, pos2(700.0, 300.0));
        for id in [a, b, far] {
            h.app.cur_mut().shape_mut(id).unwrap().size = vec2(120.0, 80.0);
        }
        h.app.cur_mut().shape_mut(a).unwrap().text = "Keep me".into();
        let cid = h.app.doc.alloc_id();
        h.app.cur_mut().connectors.push(Connector::new(cid, End::Shape { shape: a }, End::Shape { shape: far }, Routing::Straight));
        h.app.selection = vec![Sel::Shape(a), Sel::Shape(b)];
        h.app.shape_operation(Op::Union);
        let page = h.app.cur();
        assert_eq!(page.shapes.len(), 2, "{}", h.app.status);
        let merged = page.shapes.iter().find(|s| s.id != far).unwrap();
        assert!(merged.kind == ShapeKind::Custom && merged.text == "Keep me");
        assert_eq!(page.connectors[0].from, End::Shape { shape: merged.id }, "the line stays on the result");
        // Undo brings the two originals back.
        h.app.do_undo();
        assert_eq!(h.app.cur().shapes.len(), 3);
        // Intersect of shapes that don't overlap changes nothing and says so.
        h.app.selection = vec![Sel::Shape(a), Sel::Shape(far)];
        h.app.shape_operation(Op::Intersect);
        assert_eq!(h.app.cur().shapes.len(), 3);
        assert!(h.app.status.contains("overlap"), "{}", h.app.status);
        // One shape is not enough.
        h.app.selection = vec![Sel::Shape(a)];
        h.app.shape_operation(Op::Subtract);
        assert!(h.app.status.contains("two or more"));
        // Fragment of the overlapping pair makes three separate shapes.
        h.app.selection = vec![Sel::Shape(a), Sel::Shape(b)];
        h.app.shape_operation(Op::Fragment);
        assert_eq!(h.app.cur().shapes.len(), 4, "{}", h.app.status);
    }
}
