// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Sizing and layout for a selection: Make Same Width / Height / Size, Fit to Text, Auto-size to Text,
//! Lock Aspect Ratio (in the shape; the resize handles honor it), and layout styles that place the selected
//! shapes by how their lines connect them: tree (down or right), radial, circle and grid.

use crate::app::*;
use crate::model::*;
use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};
use std::collections::{HashMap, HashSet};

/// Most shapes one layout moves (a tree is laid out recursively).
pub const MAX_LAYOUT_SHAPES: usize = 3000;
const GAP: f32 = 40.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    TreeDown,
    TreeRight,
    Radial,
    Circle,
    Grid,
    /// Children listed in a column under their parent, each level indented (a folder tree), in a few rows instead of one wide one.
    CompactDown,
    /// The same turned on its side: children listed in a row after their parent, each level stepped down.
    CompactRight,
    /// A flowchart: the main flow runs straight, and the other branches of a decision go off to the sides.
    FlowDown,
    FlowRight,
}

impl Layout {
    pub const ALL: [Layout; 9] = [Layout::TreeDown, Layout::TreeRight, Layout::CompactDown, Layout::CompactRight, Layout::FlowDown, Layout::FlowRight, Layout::Radial, Layout::Circle, Layout::Grid];

    pub fn label(self) -> &'static str {
        match self {
            Layout::TreeDown => "Tree, top to bottom",
            Layout::TreeRight => "Tree, left to right",
            Layout::Radial => "Radial (rings around the root)",
            Layout::Circle => "Circle",
            Layout::Grid => "Grid",
            Layout::CompactDown => "Compact tree, top to bottom",
            Layout::CompactRight => "Compact tree, left to right",
            Layout::FlowDown => "Flowchart, top to bottom",
            Layout::FlowRight => "Flowchart, left to right",
        }
    }
}

/// How big a shape needs to be to show its label on its own lines, never smaller than a small box.
#[allow(clippy::manual_clamp)] // kept as max/min on purpose: unlike clamp, it turns a NaN into a number instead of passing it on
pub fn fit_size(s: &Shape) -> Vec2 {
    let size = s.style.font_size;
    let lines: Vec<&str> = if s.text.is_empty() { vec![""] } else { s.text.lines().collect() };
    let widest = lines.iter().map(|l| crate::pdf::text_w(l, size, s.style.bold)).fold(0.0, f32::max);
    // Diamonds, triangles and ellipses lose room at the corners.
    let (kw, kh) = match s.kind {
        ShapeKind::Diamond | ShapeKind::Decision => (1.9, 1.9),
        ShapeKind::Ellipse | ShapeKind::Circle | ShapeKind::OnPageRef => (1.35, 1.35),
        ShapeKind::Triangle => (1.7, 1.9),
        ShapeKind::Parallelogram | ShapeKind::Data | ShapeKind::Preparation => (1.3, 1.0),
        _ => (1.0, 1.0),
    };
    let w = (widest * 1.05 + 20.0) * kw;
    let h = (lines.len() as f32 * size * 1.3 + 14.0) * kh;
    vec2(w.max(24.0).min(2000.0), h.max(18.0).min(2000.0))
}

/// How many pairs of lines cross between the same two rows (a line that skips a row is only compared with lines that skip the same rows).
pub fn crossings(rows: &[Vec<u64>], layer: &HashMap<u64, usize>, edges: &[(u64, u64)]) -> usize {
    let pos: HashMap<u64, usize> = rows.iter().flat_map(|r| r.iter().enumerate().map(|(i, id)| (*id, i))).collect();
    let mut groups: HashMap<(usize, usize), Vec<(usize, usize)>> = HashMap::new();
    for (a, b) in edges {
        if let (Some(la), Some(lb), Some(pa), Some(pb)) = (layer.get(a), layer.get(b), pos.get(a), pos.get(b)) {
            groups.entry((*la, *lb)).or_default().push((*pa, *pb));
        }
    }
    let mut n = 0;
    for g in groups.values() {
        for (i, x) in g.iter().enumerate() {
            for y in &g[i + 1..] {
                if (x.0 < y.0 && x.1 > y.1) || (x.0 > y.0 && x.1 < y.1) {
                    n += 1;
                }
            }
        }
    }
    n
}

/// Reorder the shapes inside each row of a layered layout to cut down crossing lines: sweeps down and up, placing each shape at the average place of the
/// shapes it is joined to in the neighboring rows. The best order found is kept (never worse than the one given). Left alone above 2,000 lines.
pub fn reduce_crossings(rows: &mut [Vec<u64>], layer: &HashMap<u64, usize>, edges: &[(u64, u64)]) {
    if edges.len() > 2000 || rows.len() < 2 {
        return;
    }
    let mut best: Vec<Vec<u64>> = rows.to_vec();
    let mut best_n = crossings(rows, layer, edges);
    for sweep in 0..8 {
        if best_n == 0 {
            break;
        }
        let down = sweep % 2 == 0;
        let order: Vec<usize> = if down { (1..rows.len()).collect() } else { (0..rows.len() - 1).rev().collect() };
        for r in order {
            // Where every shape sits across its row, as a fraction of the row's length.
            let at: HashMap<u64, f32> = rows.iter().flat_map(|row| { let n = row.len() as f32; row.iter().enumerate().map(move |(i, id)| (*id, (i as f32 + 0.5) / n)) }).collect();
            let mut keyed: Vec<(f32, u64)> = rows[r]
                .iter()
                .map(|id| {
                    let mine = layer.get(id).copied().unwrap_or(r);
                    let ns: Vec<f32> = edges
                        .iter()
                        .filter_map(|(a, b)| if a == id { Some(*b) } else if b == id { Some(*a) } else { None })
                        .filter(|o| layer.get(o).is_some_and(|l| if down { *l < mine } else { *l > mine }))
                        .filter_map(|o| at.get(&o).copied())
                        .collect();
                    (if ns.is_empty() { at[id] } else { ns.iter().sum::<f32>() / ns.len() as f32 }, *id)
                })
                .collect();
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
            rows[r] = keyed.into_iter().map(|k| k.1).collect();
        }
        let n = crossings(rows, layer, edges);
        if n < best_n {
            best_n = n;
            best = rows.to_vec();
        }
    }
    for (r, b) in rows.iter_mut().zip(best) {
        *r = b;
    }
}

/// Where the shapes of a layout go: the middle of each, with the layout's top-left corner at the origin.
pub fn compute(ids: &[u64], edges: &[(u64, u64)], sizes: &HashMap<u64, Vec2>, layout: Layout) -> HashMap<u64, Pos2> {
    let n = ids.len();
    let mut out = HashMap::new();
    if n == 0 {
        return out;
    }
    let ext = |id: &u64| sizes.get(id).copied().unwrap_or(vec2(100.0, 60.0));
    let max_w = ids.iter().map(|i| ext(i).x).fold(0.0, f32::max);
    let max_h = ids.iter().map(|i| ext(i).y).fold(0.0, f32::max);
    match layout {
        Layout::Grid => {
            let cols = (n as f32).sqrt().ceil().max(1.0) as usize;
            for (i, id) in ids.iter().enumerate() {
                out.insert(*id, pos2((i % cols) as f32 * (max_w + GAP) + max_w / 2.0, (i / cols) as f32 * (max_h + GAP) + max_h / 2.0));
            }
        }
        Layout::Circle => {
            let order = tree(ids, edges).order;
            let perimeter: f32 = order.iter().map(|i| ext(i).x.max(ext(i).y) + GAP).sum();
            let r = (perimeter / std::f32::consts::TAU).max(max_w.max(max_h));
            for (k, id) in order.iter().enumerate() {
                let a = k as f32 / order.len() as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                out.insert(*id, pos2(r + max_w / 2.0 + r * a.cos(), r + max_h / 2.0 + r * a.sin()));
            }
        }
        Layout::TreeDown | Layout::TreeRight => {
            let t = tree(ids, edges);
            let down = layout == Layout::TreeDown;
            // Along the line of a level (cross) and down the levels (main).
            let cross = |id: &u64| if down { ext(id).x } else { ext(id).y };
            let main = |id: &u64| if down { ext(id).y } else { ext(id).x };
            // Subtree widths, children first (the order list has parents before children).
            let mut width: HashMap<u64, f32> = HashMap::new();
            for id in t.order.iter().rev() {
                let kids: f32 = t.children[id].iter().map(|c| width[c]).sum::<f32>() + GAP * t.children[id].len().saturating_sub(1) as f32;
                width.insert(*id, kids.max(cross(id)));
            }
            // Where each level starts along the main axis.
            let depth_of = &t.depth;
            let levels = depth_of.values().copied().max().unwrap_or(0) + 1;
            let mut level_main = vec![0.0f32; levels];
            for id in &t.order {
                level_main[depth_of[id]] = level_main[depth_of[id]].max(main(id));
            }
            let mut start = vec![0.0f32; levels];
            for l in 1..levels {
                start[l] = start[l - 1] + level_main[l - 1] + GAP * 1.6;
            }
            let mut x0 = 0.0f32;
            for root in &t.roots {
                place(root, x0, &t, &width, &start, &level_main, depth_of, down, &mut out);
                x0 += width[root] + GAP * 1.5;
            }
        }
        Layout::CompactDown | Layout::CompactRight => {
            let t = tree(ids, edges);
            let down = layout == Layout::CompactDown;
            // Laid out as the "down" form with the sides swapped, then turned over.
            let size = |id: &u64| if down { ext(id) } else { vec2(ext(id).y, ext(id).x) };
            let mut x0 = 0.0f32;
            for root in &t.roots {
                let mut local: HashMap<u64, Pos2> = HashMap::new();
                place_compact(root, 0.0, 0.0, &t, &size, &mut local);
                let right = local.iter().map(|(id, p)| p.x + size(id).x / 2.0).fold(0.0, f32::max);
                for (id, p) in local {
                    let q = pos2(x0 + p.x, p.y);
                    out.insert(id, if down { q } else { pos2(q.y, q.x) });
                }
                x0 += right + GAP * 1.5;
            }
        }
        Layout::FlowDown | Layout::FlowRight => flow(ids, edges, &ext, layout == Layout::FlowDown, &mut out),
        Layout::Radial => {
            let t = tree(ids, edges);
            let ring = max_w.max(max_h) * 1.15 + 50.0;
            let mut leaves: HashMap<u64, f32> = HashMap::new();
            for id in t.order.iter().rev() {
                let l: f32 = t.children[id].iter().map(|c| leaves[c]).sum();
                leaves.insert(*id, l.max(1.0));
            }
            let total: f32 = t.roots.iter().map(|r| leaves[r]).sum();
            let levels = t.depth.values().copied().max().unwrap_or(0) + 1;
            // Several roots share the circle; a single root sits in the middle.
            let single = t.roots.len() == 1;
            let mut pos: HashMap<u64, Pos2> = HashMap::new();
            #[allow(clippy::too_many_arguments)] // a plain list of numbers or flags; grouping them into a struct would only move the same list elsewhere
            fn go(id: u64, a0: f32, a1: f32, t: &Tree, leaves: &HashMap<u64, f32>, ring: f32, single: bool, pos: &mut HashMap<u64, Pos2>) {
                let d = t.depth[&id] + usize::from(!single);
                let mid = (a0 + a1) / 2.0;
                let r = ring * d as f32;
                pos.insert(id, pos2(r * mid.cos(), r * mid.sin()));
                let total: f32 = t.children[&id].iter().map(|c| leaves[c]).sum();
                let mut a = a0;
                for c in &t.children[&id] {
                    let span = (a1 - a0) * leaves[c] / total.max(1.0);
                    go(*c, a, a + span, t, leaves, ring, single, pos);
                    a += span;
                }
            }
            let mut a = -std::f32::consts::FRAC_PI_2;
            for r in &t.roots {
                let span = std::f32::consts::TAU * leaves[r] / total.max(1.0);
                go(*r, a, a + span, &t, &leaves, ring, single, &mut pos);
                a += span;
            }
            let reach = ring * (levels + usize::from(!single)) as f32 + max_w.max(max_h);
            for (id, p) in pos {
                out.insert(id, pos2(p.x + reach, p.y + reach));
            }
        }
    }
    // Shift so the top-left of the whole layout is the origin.
    let mut lo = pos2(f32::MAX, f32::MAX);
    for (id, p) in &out {
        let e = ext(id);
        lo = pos2(lo.x.min(p.x - e.x / 2.0), lo.y.min(p.y - e.y / 2.0));
    }
    for p in out.values_mut() {
        *p -= lo.to_vec2();
    }
    out
}

struct Tree {
    roots: Vec<u64>,
    children: HashMap<u64, Vec<u64>>,
    depth: HashMap<u64, usize>,
    /// Parents before their children, roots in the order of `ids`.
    order: Vec<u64>,
}

/// A spanning forest of the shapes by their lines: roots are shapes nothing points at (else the first one),
/// children follow the direction of the lines first.
fn tree(ids: &[u64], edges: &[(u64, u64)]) -> Tree {
    let set: HashSet<u64> = ids.iter().copied().collect();
    let mut out: HashMap<u64, Vec<u64>> = HashMap::new();
    let mut any: HashMap<u64, Vec<u64>> = HashMap::new();
    let mut indeg: HashMap<u64, usize> = HashMap::new();
    for (a, b) in edges.iter().filter(|(a, b)| a != b && set.contains(a) && set.contains(b)) {
        out.entry(*a).or_default().push(*b);
        any.entry(*a).or_default().push(*b);
        any.entry(*b).or_default().push(*a);
        *indeg.entry(*b).or_default() += 1;
    }
    let mut t = Tree { roots: Vec::new(), children: ids.iter().map(|i| (*i, Vec::new())).collect(), depth: HashMap::new(), order: Vec::new() };
    let mut seen: HashSet<u64> = HashSet::new();
    let walk = |root: u64, follow: &HashMap<u64, Vec<u64>>, t: &mut Tree, seen: &mut HashSet<u64>| {
        t.roots.push(root);
        seen.insert(root);
        t.depth.insert(root, 0);
        t.order.push(root);
        let mut queue = std::collections::VecDeque::from([root]);
        while let Some(p) = queue.pop_front() {
            for c in follow.get(&p).cloned().unwrap_or_default() {
                if seen.insert(c) {
                    if let Some(v) = t.children.get_mut(&p) { v.push(c) }
                    t.depth.insert(c, t.depth[&p] + 1);
                    t.order.push(c);
                    queue.push_back(c);
                }
            }
        }
    };
    for id in ids.iter().filter(|i| indeg.get(i).copied().unwrap_or(0) == 0) {
        if !seen.contains(id) {
            walk(*id, &out, &mut t, &mut seen);
        }
    }
    // Whatever is left is in a loop: start from the first, following lines either way.
    for id in ids {
        if !seen.contains(id) {
            walk(*id, &any, &mut t, &mut seen);
        }
    }
    t
}

/// How far a level of a compact tree steps in from its parent.
const COMPACT_STEP: f32 = 36.0;

/// A compact tree: `id` with its top-left at (x, y), its children one under another below it and stepped in, each with its own children the same way.
/// Returns the y just under everything placed.
fn place_compact(id: &u64, x: f32, y: f32, t: &Tree, size: &dyn Fn(&u64) -> Vec2, out: &mut HashMap<u64, Pos2>) -> f32 {
    let s = size(id);
    out.insert(*id, pos2(x + s.x / 2.0, y + s.y / 2.0));
    let mut next = y + s.y + GAP * 0.5;
    for c in &t.children[id] {
        next = place_compact(c, x + COMPACT_STEP, next, t, size, out);
    }
    if t.children[id].is_empty() { y + s.y + GAP * 0.5 } else { next }
}

/// A flowchart: boxes in rows by how far along the flow they are; a box's first branch stays in its lane (so the main flow runs straight) and the other
/// branches take the nearest free lanes beside it. `edges` are in the order the lines were drawn, which is the order of a decision's branches.
fn flow(ids: &[u64], edges: &[(u64, u64)], ext: &dyn Fn(&u64) -> Vec2, down: bool, out: &mut HashMap<u64, Pos2>) {
    let index: HashMap<u64, usize> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    let pairs: Vec<(usize, usize)> = edges.iter().filter_map(|(a, b)| Some((*index.get(a)?, *index.get(b)?))).collect();
    let rank = crate::filegraph::layer_ranks(ids.len(), &pairs);
    let mut lane: Vec<Option<i32>> = vec![None; ids.len()];
    let mut taken: HashSet<(usize, i32)> = HashSet::new();
    // The nearest lane to `want` that nothing at this rank has.
    let free = |rank: usize, want: i32, taken: &HashSet<(usize, i32)>| -> i32 {
        (0..).flat_map(|k: i32| [want + k, want - k]).find(|l| !taken.contains(&(rank, *l))).unwrap_or(want)
    };
    let mut order: Vec<usize> = (0..ids.len()).collect();
    order.sort_by_key(|i| (rank[*i], *i));
    let mut next_root = 0i32;
    for &n in &order {
        if lane[n].is_none() {
            // Something nothing leads to (or the first of a loop): its own lane, to the right of the roots so far.
            let l = free(rank[n], next_root, &taken);
            lane[n] = Some(l);
            taken.insert((rank[n], l));
            next_root = l + 1;
        }
        let here = lane[n].unwrap_or(0);
        let mut side = 0;
        for (a, b) in pairs.iter().filter(|(a, b)| *a == n && rank[*b] > rank[n]) {
            let _ = a;
            if lane[*b].is_some() {
                continue;
            }
            // The first branch carries straight on; the next go to the right and the left in turn.
            let want = if side == 0 { here } else if side % 2 == 1 { here + (side + 1) / 2 } else { here - side / 2 };
            let l = free(rank[*b], want, &taken);
            lane[*b] = Some(l);
            taken.insert((rank[*b], l));
            side += 1;
        }
    }
    // Rows follow the flow; lanes are as wide as the widest box.
    let main = |i: usize| if down { ext(&ids[i]).y } else { ext(&ids[i]).x };
    let cross = |i: usize| if down { ext(&ids[i]).x } else { ext(&ids[i]).y };
    let levels = rank.iter().copied().max().unwrap_or(0) + 1;
    let mut level_main = vec![0.0f32; levels];
    for i in 0..ids.len() {
        level_main[rank[i]] = level_main[rank[i]].max(main(i));
    }
    let mut start = vec![0.0f32; levels];
    for l in 1..levels {
        start[l] = start[l - 1] + level_main[l - 1] + GAP * 1.6;
    }
    let pitch = (0..ids.len()).map(cross).fold(0.0, f32::max) + GAP;
    let lo = lane.iter().flatten().copied().min().unwrap_or(0);
    for i in 0..ids.len() {
        let m = start[rank[i]] + level_main[rank[i]] / 2.0;
        let c = (lane[i].unwrap_or(0) - lo) as f32 * pitch + pitch / 2.0;
        out.insert(ids[i], if down { pos2(c, m) } else { pos2(m, c) });
    }
}

#[allow(clippy::too_many_arguments)] // a plain list of numbers and flags that belong together only in this one call; grouping them into a struct would only move the same list elsewhere
fn place(id: &u64, x0: f32, t: &Tree, width: &HashMap<u64, f32>, start: &[f32], level_main: &[f32], depth: &HashMap<u64, usize>, down: bool, out: &mut HashMap<u64, Pos2>) {
    let d = depth[id];
    let mid_main = start[d] + level_main[d] / 2.0;
    let kids = &t.children[id];
    let used: f32 = kids.iter().map(|c| width[c]).sum::<f32>() + GAP * kids.len().saturating_sub(1) as f32;
    let mut x = x0 + (width[id] - used) / 2.0;
    let mut mids = Vec::new();
    for c in kids {
        place(c, x, t, width, start, level_main, depth, down, out);
        mids.push(if down { out[c].x } else { out[c].y });
        x += width[c] + GAP;
    }
    // A parent sits over the middle of its first and last child; with no children, in the middle of its own slot.
    let mid_cross = match (mids.first(), mids.last()) {
        (Some(a), Some(b)) => (a + b) / 2.0,
        _ => x0 + width[id] / 2.0,
    };
    out.insert(*id, if down { pos2(mid_cross, mid_main) } else { pos2(mid_main, mid_cross) });
}

impl App {
    /// The selected shapes that are not containers (all of them if fewer than two are selected).
    fn layout_targets(&self) -> Vec<u64> {
        let sel: Vec<u64> = self.selected_shapes().into_iter().filter(|id| self.cur().shape(*id).is_some_and(|s| !s.kind.is_container() && !s.lock.pos)).collect();
        if sel.len() >= 2 {
            return sel;
        }
        self.cur().shapes.iter().filter(|s| !s.kind.is_container() && !s.lock.pos && !self.cur().layer_blocked(s.layer)).map(|s| s.id).collect()
    }

    /// Place shapes by how their lines connect them.
    pub fn apply_layout(&mut self, layout: Layout) {
        let ids = self.layout_targets();
        if ids.len() < 2 {
            self.status = "A layout needs two or more shapes".into();
            return;
        }
        if ids.len() > MAX_LAYOUT_SHAPES {
            self.status = format!("A layout moves up to {MAX_LAYOUT_SHAPES} shapes at a time: select fewer");
            return;
        }
        let page = self.cur();
        let sizes: HashMap<u64, Vec2> = ids.iter().filter_map(|i| page.shape(*i).map(|s| (*i, s.bounds().size()))).collect();
        let edges: Vec<(u64, u64)> = page.connectors.iter().filter_map(|c| Some((c.from.glued_shape()?, c.to.glued_shape()?))).collect();
        let origin = ids.iter().filter_map(|i| page.shape(*i)).fold(Rect::NOTHING, |r, s| r.union(s.bounds())).min;
        let spots = compute(&ids, &edges, &sizes, layout);
        self.checkpoint();
        let moved: HashSet<u64> = ids.iter().copied().collect();
        let page = self.cur_mut();
        for (id, p) in &spots {
            if let Some(s) = page.shape_mut(*id).filter(|s| !s.lock.pos) {
                s.center = origin + p.to_vec2();
            }
        }
        // A line's own bends were made for the old places.
        for c in &mut page.connectors {
            if c.from.glued_shape().is_some_and(|s| moved.contains(&s)) && c.to.glued_shape().is_some_and(|s| moved.contains(&s)) {
                c.waypoints.clear();
            }
        }
        self.need_fit = true;
        self.status = format!("Layout: {}", layout.label());
    }

    /// Put lines back on their own automatic routes, dropping the bends made for places the shapes have since left: the selected lines, else the lines between the
    /// selected shapes, else every line on the page. Returns how many lines were given back their routes.
    pub fn reroute_lines(&mut self) -> usize {
        let lines = self.selected_conns();
        let shapes = self.selected_shapes();
        let page = self.cur();
        let ids: Vec<u64> = if !lines.is_empty() {
            lines
        } else if shapes.len() >= 2 {
            page.connectors.iter().filter(|c| c.from.glued_shape().is_some_and(|s| shapes.contains(&s)) && c.to.glued_shape().is_some_and(|s| shapes.contains(&s))).map(|c| c.id).collect()
        } else {
            page.connectors.iter().map(|c| c.id).collect()
        };
        let bent: Vec<u64> = ids.into_iter().filter(|id| page.connector(*id).is_some_and(|c| !c.waypoints.is_empty() || c.snap_undo.is_some())).collect();
        if bent.is_empty() {
            self.status = "Re-route Lines: no line has a bend of its own to drop".into();
            return 0;
        }
        self.checkpoint();
        for c in self.cur_mut().connectors.iter_mut().filter(|c| bent.contains(&c.id)) {
            c.waypoints.clear();
            c.snap_undo = None;
        }
        self.status = format!("{} line{} put back on {} own route{}", bent.len(), if bent.len() == 1 { "" } else { "s" }, if bent.len() == 1 { "its" } else { "their" }, if bent.len() == 1 { "" } else { "s" });
        bent.len()
    }

    /// Make every selected shape as wide and/or tall as the first one selected.
    pub fn make_same_size(&mut self, width: bool, height: bool) {
        let ids = self.selected_shapes();
        if ids.len() < 2 {
            self.status = "Select two or more shapes first (they all take the size of the first one selected)".into();
            return;
        }
        let Some(model) = self.cur().shape(ids[0]).map(|s| s.size) else { return };
        self.checkpoint();
        for id in &ids[1..] {
            if let Some(s) = self.cur_mut().shape_mut(*id).filter(|s| !s.lock.size) {
                if width {
                    s.size.x = model.x;
                }
                if height {
                    s.size.y = model.y;
                }
            }
        }
        self.status = "Same size".into();
    }

    /// Resize the selected shapes to fit their labels once.
    pub fn fit_to_text(&mut self) {
        let ids = self.selected_shapes();
        if ids.is_empty() {
            self.status = "Select the shapes to fit to their text".into();
            return;
        }
        self.checkpoint();
        let mut n = 0;
        for id in ids {
            if let Some(s) = self.cur_mut().shape_mut(id).filter(|s| !s.lock.size && !s.kind.is_container() && !s.text.trim().is_empty()) {
                s.size = fit_size(s);
                n += 1;
            }
        }
        self.status = format!("Fitted {n} shape(s) to their text");
    }

    /// Turn "grow and shrink with my label" on or off for the selected shapes, and lock or free their aspect ratio.
    pub fn set_shape_flags(&mut self, autosize: Option<bool>, keep_ratio: Option<bool>) {
        let ids = self.selected_shapes();
        if ids.is_empty() {
            return;
        }
        self.checkpoint();
        for id in ids {
            if let Some(s) = self.cur_mut().shape_mut(id) {
                if let Some(a) = autosize {
                    s.autosize = a && !s.kind.is_container();
                }
                if let Some(k) = keep_ratio {
                    s.keep_ratio = k;
                }
            }
        }
    }

    /// Shapes set to auto-size follow their labels (every frame; it only changes what differs).
    pub fn autosize_shapes(&mut self) {
        for p in &mut self.doc.pages {
            for s in p.shapes.iter_mut().filter(|s| s.autosize && !s.lock.size && !s.text.trim().is_empty()) {
                let want = fit_size(s);
                if (want.x - s.size.x).abs() > 0.5 || (want.y - s.size.y).abs() > 0.5 {
                    s.size = want;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world(n: usize, edges: &[(usize, usize)]) -> App {
        let mut app = App::with_ctx(&eframe::egui::Context::default(), None, vec![], false);
        app.doc = Document::blank();
        for i in 0..n {
            let id = app.doc.alloc_id();
            let mut s = Shape::new(id, ShapeKind::Rectangle, pos2(100.0 + i as f32 * 10.0, 100.0));
            s.size = vec2(100.0, 50.0);
            s.text = format!("n{i}");
            app.cur_mut().shapes.push(s);
        }
        let ids: Vec<u64> = app.cur().shapes.iter().map(|s| s.id).collect();
        for (a, b) in edges {
            let id = app.doc.alloc_id();
            app.cur_mut().connectors.push(Connector::new(id, End::Shape { shape: ids[*a] }, End::Shape { shape: ids[*b] }, Routing::Straight));
        }
        app
    }

    fn c(app: &App, i: usize) -> Pos2 {
        app.cur().shapes[i].center
    }

    #[test]
    fn a_tree_puts_children_under_their_parent_without_overlaps() {
        // 0 -> 1, 2 ; 1 -> 3, 4 ; 2 -> 5
        let mut app = world(6, &[(0, 1), (0, 2), (1, 3), (1, 4), (2, 5)]);
        app.apply_layout(Layout::TreeDown);
        assert!(c(&app, 0).y < c(&app, 1).y && (c(&app, 1).y - c(&app, 2).y).abs() < 0.1 && c(&app, 1).y < c(&app, 3).y);
        assert!(((c(&app, 1).x + c(&app, 2).x) / 2.0 - c(&app, 0).x).abs() < 0.1, "a parent is centered over its children");
        assert!(c(&app, 3).x < c(&app, 4).x && c(&app, 1).x < c(&app, 2).x);
        let b: Vec<Rect> = app.cur().shapes.iter().map(|s| s.bounds()).collect();
        for i in 0..b.len() {
            for j in i + 1..b.len() {
                assert!(!b[i].intersects(b[j]), "{i} overlaps {j}");
            }
        }
        // Left to right turns it on its side.
        app.apply_layout(Layout::TreeRight);
        assert!(c(&app, 0).x < c(&app, 1).x && (c(&app, 1).x - c(&app, 2).x).abs() < 0.1 && c(&app, 3).y < c(&app, 4).y);
        // One Undo puts the shapes back where they were.
        app.do_undo();
        assert!(c(&app, 0).y < c(&app, 1).y, "back to the top-to-bottom layout");
        app.do_undo();
        assert_eq!(c(&app, 3), pos2(130.0, 100.0));
    }

    fn no_overlaps(app: &App) {
        let b: Vec<Rect> = app.cur().shapes.iter().map(|s| s.bounds()).collect();
        for i in 0..b.len() {
            for j in i + 1..b.len() {
                assert!(!b[i].intersects(b[j]), "{i} overlaps {j}");
            }
        }
    }

    #[test]
    fn a_compact_tree_lists_children_under_their_parent_stepped_in() {
        // 0 -> 1, 2, 3 ; 1 -> 4, 5
        let mut app = world(6, &[(0, 1), (0, 2), (0, 3), (1, 4), (1, 5)]);
        app.apply_layout(Layout::CompactDown);
        no_overlaps(&app);
        // The children are under the parent, one below the other, all stepped in the same amount.
        assert!(c(&app, 0).y < c(&app, 1).y && c(&app, 1).y < c(&app, 4).y && c(&app, 4).y < c(&app, 5).y && c(&app, 5).y < c(&app, 2).y && c(&app, 2).y < c(&app, 3).y, "depth-first order, top to bottom");
        assert!(c(&app, 1).x > c(&app, 0).x && (c(&app, 1).x - c(&app, 2).x).abs() < 0.1 && (c(&app, 2).x - c(&app, 3).x).abs() < 0.1, "children line up under each other");
        assert!(c(&app, 4).x > c(&app, 1).x && (c(&app, 4).x - c(&app, 5).x).abs() < 0.1, "grandchildren step in again");
        // Much narrower than the ordinary tree for the same shapes.
        let wide = {
            let mut a = world(6, &[(0, 1), (0, 2), (0, 3), (1, 4), (1, 5)]);
            a.apply_layout(Layout::TreeDown);
            a.cur().shapes.iter().fold(Rect::NOTHING, |r, s| r.union(s.bounds())).width()
        };
        assert!(app.cur().shapes.iter().fold(Rect::NOTHING, |r, s| r.union(s.bounds())).width() < wide);
        // Turned on its side: children are listed to the right, one after the other.
        app.apply_layout(Layout::CompactRight);
        no_overlaps(&app);
        assert!(c(&app, 0).x < c(&app, 1).x && c(&app, 1).x < c(&app, 4).x && c(&app, 1).y > c(&app, 0).y - 1.0);
        assert!(c(&app, 1).x < c(&app, 2).x && c(&app, 2).x < c(&app, 3).x, "the siblings run along");
    }

    #[test]
    fn a_flowchart_layout_keeps_the_main_flow_straight_and_sends_other_branches_sideways() {
        // 0 -> 1 -> 2 -> 3 straight on; 1 also -> 4 (a decision's other branch, drawn second); 4 -> 3 joins back.
        let mut app = world(5, &[(0, 1), (1, 2), (1, 4), (2, 3), (4, 3)]);
        app.apply_layout(Layout::FlowDown);
        no_overlaps(&app);
        let x = |i: usize| c(&app, i).x;
        let y = |i: usize| c(&app, i).y;
        assert!((x(0) - x(1)).abs() < 0.1 && (x(1) - x(2)).abs() < 0.1 && (x(2) - x(3)).abs() < 0.1, "the main flow is in one column: {:?}", (0..4).map(x).collect::<Vec<_>>());
        assert!(y(0) < y(1) && y(1) < y(2) && y(2) < y(3));
        assert!((y(2) - y(4)).abs() < 0.1 && (x(4) - x(2)).abs() > 50.0, "the second branch is beside the first, in the same row");
        // Left to right turns it round.
        app.apply_layout(Layout::FlowRight);
        no_overlaps(&app);
        assert!((c(&app, 0).y - c(&app, 3).y).abs() < 0.1 && c(&app, 0).x < c(&app, 3).x && (c(&app, 2).x - c(&app, 4).x).abs() < 0.1);
        // A loop back and a shape with nothing joined to it do not hang or overlap.
        let mut loops = world(4, &[(0, 1), (1, 2), (2, 0)]);
        loops.apply_layout(Layout::FlowDown);
        no_overlaps(&loops);
    }

    #[test]
    fn rerouting_lines_drops_old_bends_for_the_selected_lines_or_the_shapes_or_the_page() {
        let mut app = world(3, &[(0, 1), (1, 2)]);
        assert_eq!(app.reroute_lines(), 0);
        assert!(app.status.contains("no line has a bend"));
        for c in &mut app.cur_mut().connectors {
            c.waypoints = vec![pos2(5.0, 5.0)];
        }
        let first = app.cur().connectors[0].id;
        app.selection = vec![Sel::Conn(first)];
        assert_eq!(app.reroute_lines(), 1);
        assert!(app.cur().connectors[0].waypoints.is_empty() && !app.cur().connectors[1].waypoints.is_empty());
        let (a, b) = (app.cur().shapes[1].id, app.cur().shapes[2].id);
        app.selection = vec![Sel::Shape(a), Sel::Shape(b)];
        assert_eq!(app.reroute_lines(), 1, "the line between the selected shapes");
        app.cur_mut().connectors[0].waypoints = vec![pos2(1.0, 1.0)];
        app.selection.clear();
        assert_eq!(app.reroute_lines(), 1, "no selection: the whole page");
        app.do_undo();
        assert!(!app.cur().connectors[0].waypoints.is_empty(), "undo brings the bends back");
    }

    #[test]
    fn radial_circle_and_grid_layouts() {
        let mut app = world(7, &[(0, 1), (0, 2), (0, 3), (1, 4), (1, 5), (3, 6)]);
        app.apply_layout(Layout::Radial);
        let root = c(&app, 0);
        let r = |i: usize| c(&app, i).distance(root);
        assert!(r(1) > 50.0 && (r(1) - r(2)).abs() < 1.0 && (r(1) - r(3)).abs() < 1.0, "first ring");
        assert!(r(4) > r(1) + 40.0 && (r(4) - r(5)).abs() < 1.0, "second ring");
        app.apply_layout(Layout::Circle);
        let ctr = pos2((0..7).map(|i| c(&app, i).x).sum::<f32>() / 7.0, (0..7).map(|i| c(&app, i).y).sum::<f32>() / 7.0);
        let radii: Vec<f32> = (0..7).map(|i| c(&app, i).distance(ctr)).collect();
        assert!(radii.iter().all(|r| (r - radii[0]).abs() < radii[0] * 0.2), "{radii:?}");
        app.apply_layout(Layout::Grid);
        let xs: std::collections::BTreeSet<i32> = (0..7).map(|i| c(&app, i).x.round() as i32).collect();
        assert_eq!(xs.len(), 3, "7 shapes make 3 columns");
    }

    #[test]
    fn layouts_keep_the_top_left_in_place_skip_locked_shapes_and_cope_with_loops_and_strangers() {
        let mut app = world(4, &[(0, 1), (1, 2), (2, 0)]);
        let corner = app.cur().shapes.iter().fold(Rect::NOTHING, |r, s| r.union(s.bounds())).min;
        app.cur_mut().shapes[3].lock.pos = true;
        let locked = c(&app, 3);
        app.apply_layout(Layout::TreeDown);
        assert_eq!(c(&app, 3), locked, "a locked shape stays");
        let after = app.cur().shapes.iter().filter(|s| !s.lock.pos).fold(Rect::NOTHING, |r, s| r.union(s.bounds())).min;
        assert!(after.distance(corner) < 60.0, "{after:?} vs {corner:?}");
        // Two shapes selected: only those move.
        let mut app = world(5, &[(0, 1)]);
        app.selection = vec![Sel::Shape(app.cur().shapes[0].id), Sel::Shape(app.cur().shapes[1].id)];
        let untouched = c(&app, 4);
        app.apply_layout(Layout::TreeRight);
        assert_eq!(c(&app, 4), untouched);
        assert!(c(&app, 0).x < c(&app, 1).x);
        // One shape on its own: not enough.
        let mut one = world(1, &[]);
        one.apply_layout(Layout::Grid);
        assert!(one.status.contains("two or more"));
    }

    #[test]
    fn same_size_fit_to_text_and_auto_size() {
        let mut app = world(3, &[]);
        app.cur_mut().shapes[0].size = vec2(200.0, 80.0);
        app.selection = (0..3).map(|i| Sel::Shape(app.cur().shapes[i].id)).collect();
        app.make_same_size(true, false);
        assert!(app.cur().shapes.iter().all(|s| s.size.x == 200.0) && app.cur().shapes[1].size.y == 50.0);
        app.make_same_size(false, true);
        assert!(app.cur().shapes.iter().all(|s| s.size.y == 80.0));
        app.cur_mut().shapes[1].lock.size = true;
        app.cur_mut().shapes[2].size = vec2(10.0, 10.0);
        app.make_same_size(true, true);
        assert_eq!(app.cur().shapes[1].size, vec2(200.0, 80.0), "a size-locked shape isn't resized (it already matched)");
        // Fit to text: a short label gets a small box, a long one a wide box, several lines a tall one.
        let id = app.cur().shapes[0].id;
        app.selection = vec![Sel::Shape(id)];
        app.cur_mut().shape_mut(id).unwrap().text = "Hi".into();
        app.fit_to_text();
        let small = app.cur().shape(id).unwrap().size;
        app.cur_mut().shape_mut(id).unwrap().text = "A much longer label than before".into();
        app.fit_to_text();
        let wide = app.cur().shape(id).unwrap().size;
        app.cur_mut().shape_mut(id).unwrap().text = "a\nb\nc\nd".into();
        app.fit_to_text();
        let tall = app.cur().shape(id).unwrap().size;
        assert!(wide.x > small.x * 2.0 && tall.y > small.y * 2.0, "{small:?} {wide:?} {tall:?}");
        // Auto-size follows the text by itself.
        app.set_shape_flags(Some(true), Some(true));
        app.cur_mut().shape_mut(id).unwrap().text = "Short".into();
        app.autosize_shapes();
        assert!(app.cur().shape(id).unwrap().size.x < wide.x);
        assert!(app.cur().shape(id).unwrap().keep_ratio);
    }

    #[test]
    fn dragging_a_handle_of_a_ratio_locked_shape_keeps_its_proportions() {
        let mut h = crate::tests::ui::Harness::new();
        h.app.doc = Document::blank();
        h.app.page = 0;
        let id = h.app.add_shape(ShapeKind::Rectangle, pos2(400.0, 300.0));
        h.app.cur_mut().shape_mut(id).unwrap().size = vec2(200.0, 100.0);
        h.app.cur_mut().shape_mut(id).unwrap().keep_ratio = true;
        h.app.selection = vec![Sel::Shape(id)];
        h.frame();
        // The right-hand middle handle: dragging it wider makes it taller too.
        let right = h.app.cur().shape(id).unwrap().bounds().right_center();
        let from = h.screen(right);
        h.drag(from, from + vec2(100.0, 0.0) * h.app.zoom);
        let s = h.app.cur().shape(id).unwrap();
        assert!(s.size.x > 250.0 && (s.size.x / s.size.y - 2.0).abs() < 0.05, "{:?}", s.size);
    }
}

#[cfg(test)]
mod crossing_tests {
    use super::*;

    #[test]
    fn rows_are_reordered_so_that_fewer_lines_cross_and_a_tidy_order_is_kept() {
        // Top row A B; bottom row C D; A joins D and B joins C: as given the two lines cross.
        let layer: HashMap<u64, usize> = [(1, 0), (2, 0), (3, 1), (4, 1)].into_iter().collect();
        let edges = [(1, 4), (2, 3)];
        let mut rows = vec![vec![1, 2], vec![3, 4]];
        assert_eq!(crossings(&rows, &layer, &edges), 1);
        reduce_crossings(&mut rows, &layer, &edges);
        assert_eq!(crossings(&rows, &layer, &edges), 0, "{rows:?}");
        // An order with no crossings is not disturbed.
        let mut tidy = vec![vec![1, 2], vec![3, 4]];
        reduce_crossings(&mut tidy, &layer, &[(1, 3), (2, 4)]);
        assert_eq!(tidy, vec![vec![1, 2], vec![3, 4]]);
        // A bigger tangle never ends worse than it began.
        let layer: HashMap<u64, usize> = (1..=12).map(|i| (i, usize::from(i > 6))).collect();
        let edges: Vec<(u64, u64)> = (1..=6).map(|i| (i, 7 + (i * 5) % 6)).collect();
        let mut rows = vec![(1..=6).collect::<Vec<u64>>(), (7..=12).collect()];
        let before = crossings(&rows, &layer, &edges);
        reduce_crossings(&mut rows, &layer, &edges);
        assert!(crossings(&rows, &layer, &edges) <= before);
        assert_eq!(rows[0].len() + rows[1].len(), 12, "no shape is lost");
        // Too many lines: left alone.
        let many: Vec<(u64, u64)> = (0..2001).map(|_| (1, 3)).collect();
        let mut same = vec![vec![1, 2], vec![3, 4]];
        reduce_crossings(&mut same, &layer, &many);
        assert_eq!(same, vec![vec![1, 2], vec![3, 4]]);
    }

    #[test]
    fn re_layout_uncrosses_the_lines_and_resets_their_old_bends() {
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, vec![], false);
        a.doc = Document::blank();
        let mut ids = Vec::new();
        for i in 0..4 {
            let id = a.doc.alloc_id();
            let mut s = Shape::new(id, ShapeKind::Rectangle, pos2(100.0 + i as f32 * 10.0, 100.0));
            s.size = vec2(100.0, 50.0);
            a.cur_mut().shapes.push(s);
            ids.push(id);
        }
        for (f, t) in [(0usize, 3usize), (1, 2)] {
            let cid = a.doc.alloc_id();
            let mut c = Connector::new(cid, End::Shape { shape: ids[f] }, End::Shape { shape: ids[t] }, Routing::RightAngle);
            c.waypoints = vec![pos2(5.0, 5.0)];
            a.cur_mut().connectors.push(c);
        }
        a.relayout(true);
        let x = |i: usize| a.cur().shape(ids[i]).unwrap().center.x;
        // Whichever way round the second row is put, the line from shape 0 and the line from shape 1 do not cross.
        assert!((x(0) < x(1)) == (x(3) < x(2)), "the lines run straight down: {} {} / {} {}", x(0), x(1), x(3), x(2));
        assert!(a.cur().connectors.iter().all(|c| c.waypoints.is_empty()), "old bends are gone");
    }
}
