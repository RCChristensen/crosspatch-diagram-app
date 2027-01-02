// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The layout for a paste taken from one device: that device (or its stack) on top and everything it
//! sees in grid rows below, with every link on a lane of its own. A link leaves the root at its own spot,
//! runs sideways along its own horizontal lane, drops down the gap beside its device (each link with
//! its own place in the gap) and ends on the side of the device. So no line runs along another, and none
//! passes through a device. Only used for the right-angle look and only when the drawing really is a star;
//! every other drawing keeps the tier layout.

use super::*;
use eframe::egui::Pos2;

/// Fewer spokes than this look fine in the tier layout; more than the top limit is left to the tier layout too.
const MIN_SPOKES: usize = 5;
const MAX_SPOKES: usize = 60;
/// Distance between two lanes, and between two lines sharing a gap.
const LANE_PITCH: f32 = 6.0;
const LANE_SPREAD: f32 = 7.0;
/// What a line needs either side of it in a gap.
const GAP_EDGE: f32 = 22.0;

/// The root device (one box, or the members of its stack) and the devices around it, in the order they are drawn.
/// `units` are the places in the grid: one device, or the two members of a stack drawn as separate boxes side by side.
pub(super) struct Star {
    pub root: Vec<usize>,
    pub spokes: Vec<usize>,
    pub units: Vec<Vec<usize>>,
}

/// The drawing is a star when every link has exactly one end in the root, no stack around it has more than two members drawn as separate boxes,
/// and there are neither too few nor too many places around it.
pub(super) fn star(ex: &Expanded, root_name: Option<&str>) -> Option<Star> {
    let topo = &ex.topo;
    let root: Vec<usize> = match ex.root_tie {
        Some(g) => ex.ties[g].clone(),
        None => {
            let name = root_name?;
            vec![topo.devices.iter().position(|d| d.name.eq_ignore_ascii_case(name))?]
        }
    };
    if ex.ties.iter().enumerate().any(|(g, t)| Some(g) != ex.root_tie && t.len() != 2) {
        return None;
    }
    let index: HashMap<String, usize> = topo.devices.iter().enumerate().map(|(i, d)| (d.name.to_lowercase(), i)).collect();
    let mut linked = vec![false; topo.devices.len()];
    for l in &topo.links {
        let (a, b) = (*index.get(&l.a.to_lowercase())?, *index.get(&l.b.to_lowercase())?);
        if root.contains(&a) == root.contains(&b) {
            return None;
        }
        linked[a] = true;
        linked[b] = true;
    }
    let spokes: Vec<usize> = (0..topo.devices.len()).filter(|i| !root.contains(i)).collect();
    if spokes.iter().any(|i| !linked[*i]) {
        return None;
    }
    // A stack drawn as two boxes is one place in the grid; its members keep their order.
    let mut units: Vec<Vec<usize>> = Vec::new();
    for i in &spokes {
        match ex.ties.iter().enumerate().find(|(g, t)| Some(*g) != ex.root_tie && t.contains(i)) {
            Some((_, t)) if t[0] != *i => {}
            Some((_, t)) => units.push(t.clone()),
            None => units.push(vec![*i]),
        }
    }
    if !(MIN_SPOKES..=MAX_SPOKES).contains(&units.len()) {
        return None;
    }
    let key = |u: &Vec<usize>| {
        let d = &topo.devices[u[0]];
        (if d.stack_name.is_empty() { d.name.clone() } else { d.stack_name.clone() }).to_lowercase()
    };
    units.sort_by_key(key);
    let spokes: Vec<usize> = units.iter().flatten().copied().collect();
    Some(Star { root, spokes, units })
}

/// Room for a line at the root's edge, and how much bigger than usual the root may be drawn to get it.
const EXIT_STEP: f32 = 4.5;
const MAX_ROOT_GROWTH: f32 = 2.6;

/// The width a root box needs so all its lines can leave it on either side of its name, and how many times larger than its picture that is.
pub(super) fn root_growth(topo: &Topology, member: usize, width: f32) -> f32 {
    let links = topo.links.iter().filter(|l| [&l.a, &l.b].iter().any(|n| n.eq_ignore_ascii_case(&topo.devices[member].name))).count();
    let need = name_band(&topo.devices[member].name) + links as f32 * EXIT_STEP + 20.0;
    (need / width.max(1.0)).clamp(1.0, MAX_ROOT_GROWTH)
}

/// The width of a device's name under it (a rough count of letters), which the lines leaving the root keep clear of.
fn name_band(name: &str) -> f32 {
    name.chars().count() as f32 * 6.4 + 10.0
}

/// Where everything sits: the centre of each device, the gaps between the columns, and the page size.
pub(super) struct Plan {
    pub centers: Vec<(usize, Pos2)>,
    pub size: eframe::egui::Vec2,
    /// Left edge and width of each gap (gap k is left of column k; the last is right of the last column).
    pub gaps: Vec<(f32, f32)>,
    /// Column of each spoke (by position in `Star::spokes`), and whether its lines use the gap on its right.
    pub col_of: Vec<usize>,
    pub right_side: Vec<bool>,
    pub lane_top: f32,
}

pub(super) struct Sizes {
    pub slot_w: f32,
    pub max_w: f32,
    pub max_h: f32,
    pub label_h: f32,
    pub margin: f32,
    /// The widest name under a device, in pixels.
    pub name_w: f32,
}

pub(super) fn plan(topo: &Topology, star: &Star, z: &Sizes) -> Plan {
    let n = star.spokes.len();
    let units = star.units.len();
    let index: HashMap<String, usize> = star.spokes.iter().enumerate().map(|(k, i)| (topo.devices[*i].name.to_lowercase(), k)).collect();
    let mut links_of = vec![0usize; n];
    for l in &topo.links {
        for name in [&l.a, &l.b] {
            if let Some(k) = index.get(&name.to_lowercase()) {
                links_of[*k] += 1;
            }
        }
    }
    // A place holds one device, or the two members of a stack side by side (with room for the frame round them); a column is as wide as its widest place.
    let member_gap = 40.0;
    let member_w = z.max_w.max(z.name_w);
    let unit_w = |members: usize| (members as f32 * member_w + (members as f32 - 1.0) * member_gap).max(110.0);
    // The (column, row) of each place. Stacks drawn as two boxes go in the middle columns where there are some (their two lines each need a gap
    // beside the stack, and an outer gap would send one of them a long way round); everything else fills the rest in name order.
    let assign = |cols: usize| -> Vec<(usize, usize)> {
        let rows = units.div_ceil(cols);
        let slots: Vec<(usize, usize)> = (0..rows).flat_map(|r| (0..cols).map(move |c| (c, r))).take(units).collect();
        let mut taken = vec![false; slots.len()];
        let mut out = vec![(0usize, 0usize); units];
        let mut placed = vec![false; units];
        let mut inner: Vec<usize> = (0..slots.len()).filter(|k| slots[*k].0 > 0 && slots[*k].0 + 1 < cols).collect();
        inner.sort_by_key(|k| ((2 * slots[*k].0 as i32 - (cols as i32 - 1)).abs(), slots[*k].1));
        let mut inner = inner.into_iter();
        for u in (0..units).filter(|u| star.units[*u].len() == 2) {
            if let Some(k) = inner.next() {
                taken[k] = true;
                out[u] = slots[k];
                placed[u] = true;
            }
        }
        let mut free = (0..slots.len()).filter(|k| !taken[*k]);
        for u in (0..units).filter(|u| !placed[*u]) {
            if let Some(k) = free.next() {
                out[u] = slots[k];
            }
        }
        out
    };
    let widths_for = |cols: usize| -> Vec<f32> {
        let mut w = vec![110.0f32; cols];
        for (u, (c, _)) in assign(cols).into_iter().enumerate() {
            w[c] = w[c].max(unit_w(star.units[u].len()));
        }
        w
    };
    // As many columns as fit on a page of the usual width (at least two).
    let per_gap = 100.0;
    let mut cols = 2.min(units);
    for c in 2..=units {
        if widths_for(c).iter().sum::<f32>() + (c as f32 + 1.0) * per_gap + 2.0 * z.margin <= PAGE_WIDTH_TARGET {
            cols = c;
        }
    }
    // With stacks around, three columns at least, so they can have a middle one.
    if units >= 6 && star.units.iter().any(|u| u.len() == 2) {
        cols = cols.max(3);
    }
    let rows = units.div_ceil(cols);
    let cols = units.div_ceil(rows);
    let slots = assign(cols);
    let col_widths = widths_for(cols);
    // Each device uses the gap on the side facing the middle of the page, so the lines stay short; the two members of a stack each use the gap on
    // their own outer side.
    let mut col_of: Vec<usize> = Vec::new();
    let mut right_side: Vec<bool> = Vec::new();
    for (u, members) in star.units.iter().enumerate() {
        let c = slots[u].0;
        for m in 0..members.len() {
            col_of.push(c);
            right_side.push(if members.len() == 2 { m == 1 } else { (c as f32) < (cols as f32 - 1.0) / 2.0 || (cols % 2 == 1 && c == cols / 2) });
        }
    }
    let mut load = vec![0usize; cols + 1];
    for k in 0..n {
        load[col_of[k] + usize::from(right_side[k])] += links_of[k];
    }
    let gap_w: Vec<f32> = load.iter().map(|l| (*l as f32 * LANE_SPREAD + 2.0 * GAP_EDGE).max(46.0)).collect();
    let mut gaps = Vec::new();
    let mut x = z.margin;
    let mut col_x = Vec::new();
    for (k, w) in gap_w.iter().enumerate() {
        gaps.push((x, *w));
        x += w;
        if k < cols {
            col_x.push(x + col_widths[k] / 2.0);
            x += col_widths[k];
        }
    }
    let root_w = star.root.len() as f32 * z.slot_w;
    let width = (x + z.margin).max(root_w + 2.0 * z.margin).max(11.0 * PX_PER_INCH);
    // The root is in the middle of the page; its lines fan out from it on lanes of their own.
    let shift = (width - (x + z.margin)) / 2.0;
    let mut centers = Vec::new();
    let root_y = z.margin + z.max_h / 2.0;
    let left = (width - root_w) / 2.0;
    for (j, i) in star.root.iter().enumerate() {
        centers.push((*i, pos2(left + (j as f32 + 0.5) * z.slot_w, root_y)));
    }
    let lanes = topo.links.len() as f32;
    let lane_top = z.margin + z.max_h + z.label_h + 30.0;
    let first_row = lane_top + (lanes - 1.0).max(0.0) * LANE_PITCH + 40.0;
    let pitch = z.max_h + z.label_h + 40.0;
    let mut k = 0;
    for (u, members) in star.units.iter().enumerate() {
        let span = unit_w(members.len());
        for (m, i) in members.iter().enumerate() {
            let x = col_x[col_of[k]] + shift - span / 2.0 + (m as f32 + 0.5) * (span / members.len() as f32);
            centers.push((*i, pos2(x, first_row + z.max_h / 2.0 + slots[u].1 as f32 * pitch)));
            k += 1;
        }
    }
    for g in &mut gaps {
        g.0 += shift;
    }
    let height = first_row + (rows - 1) as f32 * pitch + z.max_h + z.label_h + z.margin;
    Plan { centers, size: vec2(width, height), gaps, col_of, right_side, lane_top }
}

/// One link's finished route: the two ends (as the link names them: first `a`, then `b`) and the bends between them.
pub(super) struct Route {
    pub from: End,
    pub to: End,
    pub bends: Vec<Pos2>,
}

/// The route of every link (in the order of `topo.links`). `shape_of` gives the shape a line ends on: the device, and the port the line has on it (a stack drawn as pictures has a picture for each switch).
pub(super) fn routes(topo: &Topology, star: &Star, plan: &Plan, shape_of: &dyn Fn(usize, &str) -> Option<Shape>) -> Vec<Option<Route>> {
    struct Hop {
        link: usize,
        member: usize,
        spoke: usize,
        attach: Pos2,
        end: End,
        gap: usize,
        chan_x: f32,
        exit: Pos2,
        exit_end: End,
    }
    let index: HashMap<String, usize> = topo.devices.iter().enumerate().map(|(i, d)| (d.name.to_lowercase(), i)).collect();
    let spoke_pos: HashMap<usize, usize> = star.spokes.iter().enumerate().map(|(k, i)| (*i, k)).collect();
    let mut hops: Vec<Hop> = Vec::new();
    for (li, l) in topo.links.iter().enumerate() {
        let (Some(&a), Some(&b)) = (index.get(&l.a.to_lowercase()), index.get(&l.b.to_lowercase())) else { continue };
        let (member, spoke) = if star.root.contains(&a) { (a, b) } else { (b, a) };
        let Some(&k) = spoke_pos.get(&spoke) else { continue };
        let gap = plan.col_of[k] + usize::from(plan.right_side[k]);
        hops.push(Hop { link: li, member, spoke, attach: Pos2::ZERO, end: End::Free(Pos2::ZERO), gap, chan_x: 0.0, exit: Pos2::ZERO, exit_end: End::Free(Pos2::ZERO) });
    }
    // Where each line ends on its device: on the side that faces its gap, one above the other.
    let mut by_shape: Vec<(Shape, Vec<usize>)> = Vec::new();
    for h in 0..hops.len() {
        let l = &topo.links[hops[h].link];
        let port = if index[&l.a.to_lowercase()] == hops[h].spoke { &l.a_port } else { &l.b_port };
        let Some(s) = shape_of(hops[h].spoke, port) else { continue };
        match by_shape.iter_mut().find(|(t, _)| t.id == s.id) {
            Some((_, list)) => list.push(h),
            None => by_shape.push((s, vec![h])),
        }
    }
    for (s, mine) in by_shape {
        let k = spoke_pos[&hops[mine[0]].spoke];
        let m = mine.len();
        let step = if m > 1 { (s.size.y * 0.6 / (m - 1) as f32).min(10.0) } else { 0.0 };
        for (j, h) in mine.into_iter().enumerate() {
            let dy = (j as f32 - (m as f32 - 1.0) / 2.0) * step;
            let dx = s.size.x / 2.0 * if plan.right_side[k] { 1.0 } else { -1.0 };
            let (at, _, fx, fy) = s.nearest_edge(pos2(s.center.x + dx, s.center.y + dy));
            hops[h].attach = at;
            hops[h].end = End::Edge { shape: s.id, fx, fy };
        }
    }
    // Each line's own place in its gap. Lines that bend toward a device on the left sit left of the lines that bend toward one on the right;
    // in each group the one that ends higher sits nearer its device, so no line's last stretch crosses another line.
    for g in 0..plan.gaps.len() {
        let mut to_left: Vec<usize> = (0..hops.len()).filter(|h| hops[*h].gap == g && plan.col_of[spoke_pos[&hops[*h].spoke]] + 1 == g).collect();
        let mut to_right: Vec<usize> = (0..hops.len()).filter(|h| hops[*h].gap == g && plan.col_of[spoke_pos[&hops[*h].spoke]] == g).collect();
        to_left.sort_by(|a, b| hops[*a].attach.y.total_cmp(&hops[*b].attach.y));
        to_right.sort_by(|a, b| hops[*b].attach.y.total_cmp(&hops[*a].attach.y));
        let order: Vec<usize> = to_left.into_iter().chain(to_right).collect();
        let (x0, w) = plan.gaps[g];
        for (i, h) in order.iter().enumerate() {
            hops[*h].chan_x = if order.len() > 1 { x0 + GAP_EDGE + i as f32 * (w - 2.0 * GAP_EDGE) / (order.len() - 1) as f32 } else { x0 + w / 2.0 };
        }
    }
    // Where each line leaves the root: along the bottom of the member it belongs to, in the order of where the lines go.
    for &member in &star.root {
        let Some(s) = shape_of(member, "") else { continue };
        let mut mine: Vec<usize> = (0..hops.len()).filter(|h| hops[*h].member == member).collect();
        mine.sort_by(|a, b| hops[*a].chan_x.total_cmp(&hops[*b].chan_x).then(hops[*a].attach.y.total_cmp(&hops[*b].attach.y)));
        // The name sits under the picture, so the lines leave on either side of it when there is room.
        let half = name_band(&topo.devices[member].name) / 2.0;
        let band = s.size.x / 2.0 - 6.0 - half;
        let n = mine.len();
        let (nl, nr) = (n.div_ceil(2), n / 2);
        let step = (band / nl.max(1) as f32).min(12.0);
        let xs: Vec<f32> = if band > 0.0 && step >= 3.0 {
            // Each side's lines sit in the middle of their side, shoulder to shoulder.
            let run = |count: usize, from: f32, dir: f32| -> Vec<f32> { (0..count).map(|j| from + dir * (j as f32 + 0.5) * step).collect() };
            let (lx, rx) = (s.center.x - half - (nl as f32 * step), s.center.x + half);
            run(nl, lx, 1.0).into_iter().chain(run(nr, rx, 1.0)).collect()
        } else {
            let m = n.max(1) as f32;
            let step = (s.size.x * 0.9 / m).min(12.0);
            (0..n).map(|j| s.center.x + (j as f32 + 0.5 - m / 2.0) * step).collect()
        };
        for (h, x) in mine.into_iter().zip(xs) {
            let (at, _, fx, fy) = s.nearest_edge(pos2(x, s.center.y + s.size.y / 2.0));
            hops[h].exit = at;
            hops[h].exit_end = End::Edge { shape: s.id, fx, fy };
        }
    }
    // Lines that run right and lines that run left each take their lanes outermost first (the one that ends farthest out on the top lane), so no
    // line has to cross the lane above it; the two kinds never reach over each other, so they are interleaved by how far they go.
    let reach = |h: usize| (hops[h].chan_x - hops[h].exit.x).abs();
    let (mut right, mut left): (Vec<usize>, Vec<usize>) = (0..hops.len()).partition(|h| hops[*h].chan_x >= hops[*h].exit.x);
    right.sort_by(|a, b| hops[*b].chan_x.total_cmp(&hops[*a].chan_x).then(hops[*b].exit.x.total_cmp(&hops[*a].exit.x)));
    left.sort_by(|a, b| hops[*a].chan_x.total_cmp(&hops[*b].chan_x).then(hops[*a].exit.x.total_cmp(&hops[*b].exit.x)));
    let (mut right, mut left) = (right.into_iter().peekable(), left.into_iter().peekable());
    let mut by_reach: Vec<usize> = Vec::new();
    loop {
        let next = match (right.peek(), left.peek()) {
            (Some(r), Some(l)) => if reach(*r) >= reach(*l) { right.next() } else { left.next() },
            (Some(_), None) => right.next(),
            (None, Some(_)) => left.next(),
            (None, None) => break,
        };
        by_reach.extend(next);
    }
    let mut out: Vec<Option<Route>> = (0..topo.links.len()).map(|_| None).collect();
    for (rank, h) in by_reach.into_iter().enumerate() {
        let hop = &hops[h];
        let lane = plan.lane_top + rank as f32 * LANE_PITCH;
        let mut bends = vec![pos2(hop.exit.x, lane), pos2(hop.chan_x, lane), pos2(hop.chan_x, hop.attach.y)];
        let l = &topo.links[hop.link];
        let root_is_a = star.root.contains(&index[&l.a.to_lowercase()]);
        let (from, to) = if root_is_a { (hop.exit_end, hop.end) } else { (hop.end, hop.exit_end) };
        if !root_is_a {
            bends.reverse();
        }
        out[hop.link] = Some(Route { from, to, bends });
    }
    out
}
