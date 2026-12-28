// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Smarter floor plans, on top of the wall tool in `floorplan`:
//!
//! * **Clean Wall Corners**: where two walls meet end to end, each is lengthened by half a wall's thickness so the corner is solid, not notched.
//! * **Openings Cut the Wall**: a door or window sitting in a wall opens a gap in it: the wall becomes two walls with the opening between them.
//! * **Find Rooms**: the closed spaces made by the walls (a door or window closes its gap) each get a room shape, with its area written under its name.

use crate::app::*;
use crate::floorplan::{WALL_THICKNESS, is_wall, opening_of, wall_ends};
use crate::model::*;
use eframe::egui::{Color32, Pos2, Rect, Vec2, pos2, vec2};

/// Wall ends this close (page pixels) count as meeting.
const MEET: f32 = 6.0;
/// Rooms smaller than this (page pixels squared) are gaps between walls, not rooms.
const MIN_ROOM_AREA: f32 = 900.0;
/// The data field that remembers which ends of a wall have been squared off.
const CORNERS: &str = "Corners cleaned";
/// The data field of a room made by Find Rooms.
pub const ROOM_FIELD: &str = "Room";

fn dir_of(s: &Shape) -> Vec2 {
    let a = s.angle.to_radians();
    vec2(a.cos(), a.sin())
}


impl App {
    /// Square off the corners where walls meet end to end. Returns how many wall ends were lengthened.
    pub fn clean_wall_corners(&mut self) -> usize {
        let walls: Vec<(u64, Pos2, Pos2)> = self.cur().shapes.iter().filter(|s| is_wall(s)).map(|s| {
            let (a, b) = wall_ends(s);
            (s.id, a, b)
        }).collect();
        let mut plan: Vec<(u64, usize)> = Vec::new();
        for (id, a, b) in &walls {
            let done = self.cur().shape(*id).and_then(|s| s.data.iter().find(|d| d.label == CORNERS)).map(|d| d.value.clone()).unwrap_or_default();
            for (end, p) in [(0usize, a), (1usize, b)] {
                if done.chars().nth(end) == Some('1') {
                    continue;
                }
                // Another wall's end meets this one, and the two are not running in a line (a straight join needs nothing).
                let meets = walls.iter().any(|(oid, oa, ob)| {
                    oid != id && [oa, ob].iter().any(|q| q.distance(*p) <= MEET) && {
                        let (u, v) = ((*b - *a).normalized(), (*ob - *oa).normalized());
                        u.dot(v).abs() < 0.99
                    }
                });
                if meets {
                    plan.push((*id, end));
                }
            }
        }
        if plan.is_empty() {
            self.status = "Wall corners: nothing to clean".into();
            return 0;
        }
        self.checkpoint();
        for (id, end) in &plan {
            if let Some(s) = self.cur_mut().shape_mut(*id) {
                let d = dir_of(s);
                let half = WALL_THICKNESS / 2.0;
                s.size.x += half;
                s.center += d * (half / 2.0) * if *end == 1 { 1.0 } else { -1.0 };
                let mut flags: Vec<char> = s.data.iter().find(|x| x.label == CORNERS).map(|x| x.value.chars().collect()).unwrap_or_else(|| vec!['0', '0']);
                flags.resize(2, '0');
                flags[*end] = '1';
                let value: String = flags.into_iter().collect();
                match s.data.iter_mut().find(|x| x.label == CORNERS) {
                    Some(x) => x.value = value,
                    None => s.data.push(DataField { label: CORNERS.into(), value }),
                }
            }
        }
        self.status = format!("Squared off {} wall end{}", plan.len(), if plan.len() == 1 { "" } else { "s" });
        plan.len()
    }

    /// Open a gap in the wall behind every door and window. Returns how many walls were cut.
    pub fn cut_walls_at_openings(&mut self) -> usize {
        let openings: Vec<Shape> = self.cur().shapes.iter().filter(|s| opening_of(s).is_some()).cloned().collect();
        let mut cut = 0;
        let mut checkpointed = false;
        for o in openings {
            let od = dir_of(&o);
            let half = o.size.x / 2.0;
            let walls: Vec<Shape> = self.cur().shapes.iter().filter(|s| is_wall(s)).cloned().collect();
            for w in walls {
                let (a, b) = wall_ends(&w);
                let len = a.distance(b);
                if len < 1.0 {
                    continue;
                }
                let wd = (b - a) / len;
                if wd.dot(od).abs() < 0.995 {
                    continue;
                }
                let rel = o.center - a;
                let along = rel.dot(wd);
                let across = (rel - wd * along).length();
                if across > o.size.y / 2.0 + WALL_THICKNESS {
                    continue;
                }
                let (g0, g1) = ((along - half).max(0.0), (along + half).min(len));
                // Only where the opening really overlaps the wall: after the cut it no longer does.
                if g1 - g0 < 2.0 {
                    continue;
                }
                if !checkpointed {
                    self.checkpoint();
                    checkpointed = true;
                }
                let keep: Vec<(f32, f32)> = [(0.0, g0), (g1, len)].into_iter().filter(|(s0, s1)| s1 - s0 >= 12.0).collect();
                self.cur_mut().shapes.retain(|s| s.id != w.id);
                for (k, (s0, s1)) in keep.into_iter().enumerate() {
                    let mut piece = w.clone();
                    piece.id = if k == 0 { w.id } else { self.doc.alloc_id() };
                    piece.size.x = s1 - s0;
                    piece.center = a + wd * ((s0 + s1) / 2.0);
                    piece.data.retain(|d| d.label != CORNERS);
                    self.cur_mut().shapes.push(piece);
                }
                cut += 1;
                break;
            }
        }
        self.status = if cut == 0 { "Openings: no wall needs a gap cut".into() } else { format!("Cut a gap in {cut} wall{}", if cut == 1 { "" } else { "s" }) };
        cut
    }

    /// Make a room shape for every closed space the walls make. Returns (new rooms, rooms that were there already).
    pub fn find_rooms(&mut self) -> (usize, usize) {
        let mut segs: Vec<(Pos2, Pos2)> = self.cur().shapes.iter().filter(|s| is_wall(s)).map(wall_ends).collect();
        // A door or window closes the gap it leaves in a wall.
        for o in self.cur().shapes.iter().filter(|s| opening_of(s).is_some()) {
            let h = dir_of(o) * (o.size.x / 2.0);
            segs.push((o.center - h, o.center + h));
        }
        let polys = faces(&segs);
        let existing: Vec<Rect> = self.cur().shapes.iter().filter(|s| s.data.iter().any(|d| d.label == ROOM_FIELD)).map(|s| s.bounds()).collect();
        let mut fresh: Vec<Vec<Pos2>> = Vec::new();
        let mut already = 0;
        for p in polys {
            let bb = bounds_of(&p);
            if existing.iter().any(|e| (e.min - bb.min).length() < MEET * 2.0 && (e.max - bb.max).length() < MEET * 2.0) {
                already += 1;
            } else {
                fresh.push(p);
            }
        }
        if fresh.is_empty() {
            self.status = if already > 0 { format!("Find Rooms: all {already} room{} already drawn", if already == 1 { " is" } else { "s are" }) } else { "Find Rooms: the walls don't close off any space yet".into() };
            return (0, already);
        }
        self.checkpoint();
        let mut ids = Vec::new();
        let total_before = existing.len();
        for (k, p) in fresh.iter().enumerate() {
            let bb = bounds_of(p);
            let id = self.doc.alloc_id();
            let mut s = Shape::new(id, ShapeKind::Rectangle, bb.center());
            s.size = bb.size();
            let rect_like = p.len() == 4 && p.iter().all(|q| (q.x - bb.min.x).abs() < 2.0 || (q.x - bb.max.x).abs() < 2.0) && p.iter().all(|q| (q.y - bb.min.y).abs() < 2.0 || (q.y - bb.max.y).abs() < 2.0);
            if !rect_like {
                s.kind = ShapeKind::Custom;
                s.paths = vec![GeomPath {
                    pts: p.iter().map(|q| pos2((q.x - bb.center().x) / bb.width().max(1.0), (q.y - bb.center().y) / bb.height().max(1.0))).collect(),
                    closed: true,
                    fill: true,
                    line: true,
                    fill_color: None,
                    line_color: None,
                    line_width: None,
                }];
            }
            let name = format!("Room {}", total_before + already + k + 1);
            s.text = name.clone();
            s.style.fill = Color32::from_rgb(0xF3, 0xF6, 0xFA);
            s.style.line = Color32::from_rgb(0xB8, 0xC4, 0xD6);
            s.style.text_color = Color32::from_rgb(0x2F, 0x4F, 0x75);
            s.data.push(DataField { label: ROOM_FIELD.into(), value: name });
            self.theme_new_shape(&mut s);
            // Behind the walls and furniture.
            self.cur_mut().shapes.insert(0, s);
            ids.push(id);
        }
        self.selection = ids.iter().map(|i| Sel::Shape(*i)).collect();
        self.label_room_areas();
        // The rooms and their areas are one step to undo.
        self.undo.pop();
        let n = ids.len();
        self.status = format!("Found {n} room{} (area written under each name){}", if n == 1 { "" } else { "s" }, if already > 0 { format!("; {already} already drawn" ) } else { String::new() });
        (n, already)
    }
}

fn bounds_of(p: &[Pos2]) -> Rect {
    p.iter().fold(Rect::NOTHING, |r, q| r.union(Rect::from_min_max(*q, *q)))
}

/// The closed spaces a set of line segments make, as polygons (the outside of the drawing and spaces too small to be rooms are left out).
pub fn faces(segs: &[(Pos2, Pos2)]) -> Vec<Vec<Pos2>> {
    // Points: ends and the places a wall end touches the middle of another wall (a T), merged when close.
    let mut pts: Vec<Pos2> = Vec::new();
    let id_of = |p: Pos2, pts: &mut Vec<Pos2>| -> usize {
        match pts.iter().position(|q| q.distance(p) <= MEET) {
            Some(i) => i,
            None => {
                pts.push(p);
                pts.len() - 1
            }
        }
    };
    for (a, b) in segs {
        id_of(*a, &mut pts);
        id_of(*b, &mut pts);
    }
    let mut edges: std::collections::BTreeSet<(usize, usize)> = std::collections::BTreeSet::new();
    for (a, b) in segs {
        let (ia, ib) = (id_of(*a, &mut pts), id_of(*b, &mut pts));
        if ia == ib {
            continue;
        }
        // Every point lying on this segment splits it there.
        let ab = pts[ib] - pts[ia];
        let len2 = ab.length_sq();
        let mut on: Vec<(f32, usize)> = vec![(0.0, ia), (1.0, ib)];
        for (k, q) in pts.iter().enumerate() {
            if k == ia || k == ib {
                continue;
            }
            let t = ((*q - pts[ia]).dot(ab) / len2.max(1e-6)).clamp(0.0, 1.0);
            if t > 0.0 && t < 1.0 && (pts[ia] + ab * t).distance(*q) <= MEET {
                on.push((t, k));
            }
        }
        on.sort_by(|x, y| x.0.total_cmp(&y.0));
        for w in on.windows(2) {
            if w[0].1 != w[1].1 {
                edges.insert((w[0].1.min(w[1].1), w[0].1.max(w[1].1)));
            }
        }
    }
    // Take away dead ends, which enclose nothing.
    loop {
        let mut deg = vec![0usize; pts.len()];
        for (a, b) in &edges {
            deg[*a] += 1;
            deg[*b] += 1;
        }
        let dead: Vec<(usize, usize)> = edges.iter().copied().filter(|(a, b)| deg[*a] == 1 || deg[*b] == 1).collect();
        if dead.is_empty() {
            break;
        }
        for e in dead {
            edges.remove(&e);
        }
    }
    // Neighbours of every point in turning order (y flipped, so the turn is the usual way round).
    let mut around: Vec<Vec<(f32, usize)>> = vec![Vec::new(); pts.len()];
    for (a, b) in &edges {
        for (u, v) in [(*a, *b), (*b, *a)] {
            let d = pts[v] - pts[u];
            around[u].push(((-d.y).atan2(d.x), v));
        }
    }
    for list in &mut around {
        list.sort_by(|x, y| x.0.total_cmp(&y.0));
    }
    let mut seen: std::collections::HashSet<(usize, usize)> = std::collections::HashSet::new();
    let mut out = Vec::new();
    for &(a, b) in &edges {
        for start in [(a, b), (b, a)] {
            if seen.contains(&start) {
                continue;
            }
            let mut face = Vec::new();
            let mut cur = start;
            let mut guard = 0;
            loop {
                seen.insert(cur);
                face.push(cur.0);
                let (u, v) = cur;
                // At v, the next edge is the one just before the way back to u in turning order.
                let list = &around[v];
                let Some(pos) = list.iter().position(|x| x.1 == u) else { break };
                let next = list[(pos + list.len() - 1) % list.len()].1;
                cur = (v, next);
                guard += 1;
                if cur == start || guard > edges.len() * 2 + 4 {
                    break;
                }
            }
            if cur != start || face.len() < 3 {
                continue;
            }
            let poly: Vec<Pos2> = face.iter().map(|i| pts[*i]).collect();
            // Signed area with y flipped: the spaces inside are positive, the outside of a drawing negative.
            let area: f32 = (0..poly.len()).map(|i| {
                let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
                p.x * -q.y - q.x * -p.y
            }).sum::<f32>() / 2.0;
            if area > MIN_ROOM_AREA {
                out.push(poly);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::floorplan::make_wall;

    fn app() -> App {
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        a
    }

    fn wall(a: &mut App, p: (f32, f32), q: (f32, f32)) -> u64 {
        let id = a.doc.alloc_id();
        a.cur_mut().shapes.push(make_wall(id, pos2(p.0, p.1), pos2(q.0, q.1)).unwrap());
        id
    }

    /// A rectangle of four walls.
    fn room_walls(a: &mut App, x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<u64> {
        vec![wall(a, (x0, y0), (x1, y0)), wall(a, (x1, y0), (x1, y1)), wall(a, (x1, y1), (x0, y1)), wall(a, (x0, y1), (x0, y0))]
    }

    fn opening(a: &mut App, kind: &str, at: Pos2, angle: f32, w: f32) -> u64 {
        let id = a.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Rectangle, at);
        s.size = vec2(w, 20.0);
        s.angle = angle;
        s.data.push(DataField { label: crate::icons::OPENING.into(), value: kind.into() });
        a.cur_mut().shapes.push(s);
        id
    }

    #[test]
    fn a_closed_set_of_walls_is_a_room_with_its_area_and_finding_again_adds_nothing() {
        let mut a = app();
        room_walls(&mut a, 100.0, 100.0, 400.0, 300.0);
        assert_eq!(a.find_rooms(), (1, 0));
        let room = a.cur().shapes.iter().find(|s| s.data.iter().any(|d| d.label == ROOM_FIELD)).unwrap();
        assert!((room.size.x - 300.0).abs() < 1.0 && (room.size.y - 200.0).abs() < 1.0, "{:?}", room.size);
        assert!(room.text.contains('\u{25a1}'), "the area is written under the name: {:?}", room.text);
        assert_eq!(a.cur().shapes[0].id, room.id, "behind the walls");
        assert_eq!(a.find_rooms(), (0, 1));
        a.do_undo();
        assert!(a.cur().shapes.iter().all(|s| s.data.iter().all(|d| d.label != ROOM_FIELD)), "undo takes the room away");
    }

    #[test]
    fn two_rooms_sharing_a_wall_that_ends_in_the_middle_of_another_are_found_and_open_walls_are_not_rooms() {
        let mut a = app();
        room_walls(&mut a, 100.0, 100.0, 500.0, 300.0);
        // A dividing wall from the top wall to the bottom wall, ending in the middle of each.
        wall(&mut a, (300.0, 100.0), (300.0, 300.0));
        assert_eq!(a.find_rooms().0, 2);
        // A wall with a gap in it is not closed...
        let mut open = app();
        wall(&mut open, (100.0, 100.0), (400.0, 100.0));
        wall(&mut open, (400.0, 100.0), (400.0, 300.0));
        wall(&mut open, (400.0, 300.0), (100.0, 300.0));
        assert_eq!(open.find_rooms(), (0, 0));
        assert!(open.status.contains("don't close"), "{}", open.status);
        // ...a dead-end stub inside a room changes nothing...
        let mut stub = app();
        room_walls(&mut stub, 100.0, 100.0, 400.0, 300.0);
        wall(&mut stub, (250.0, 100.0), (250.0, 180.0));
        assert_eq!(stub.find_rooms().0, 1);
        // ...and a door across the gap closes it.
        opening(&mut open, "door", pos2(100.0, 200.0), 90.0, 60.0);
        wall(&mut open, (100.0, 300.0), (100.0, 230.0));
        wall(&mut open, (100.0, 170.0), (100.0, 100.0));
        assert_eq!(open.find_rooms().0, 1, "{}", open.status);
    }

    #[test]
    fn an_l_shaped_set_of_walls_makes_one_custom_room_that_keeps_its_shape() {
        let mut a = app();
        let pts = [(100.0, 100.0), (400.0, 100.0), (400.0, 200.0), (250.0, 200.0), (250.0, 350.0), (100.0, 350.0)];
        for i in 0..pts.len() {
            wall(&mut a, pts[i], pts[(i + 1) % pts.len()]);
        }
        assert_eq!(a.find_rooms().0, 1);
        let room = a.cur().shapes.iter().find(|s| s.data.iter().any(|d| d.label == ROOM_FIELD)).unwrap();
        assert_eq!(room.kind, ShapeKind::Custom);
        assert_eq!(room.paths[0].pts.len(), 6);
    }

    #[test]
    fn corners_are_squared_off_once_and_openings_cut_a_gap_in_the_wall_once() {
        let mut a = app();
        let ids = room_walls(&mut a, 100.0, 100.0, 400.0, 300.0);
        let before: Vec<f32> = ids.iter().map(|i| a.cur().shape(*i).unwrap().size.x).collect();
        assert_eq!(a.clean_wall_corners(), 8, "two ends on each of four walls");
        for (i, id) in ids.iter().enumerate() {
            assert!((a.cur().shape(*id).unwrap().size.x - before[i] - WALL_THICKNESS).abs() < 0.01, "each wall is one thickness longer");
        }
        // The top wall now reaches past both its corners by half a thickness.
        let (l, r) = wall_ends(a.cur().shape(ids[0]).unwrap());
        assert!((l.x - 96.0).abs() < 0.01 && (r.x - 404.0).abs() < 0.01, "{l:?} {r:?}");
        assert_eq!(a.clean_wall_corners(), 0, "not twice");
        // Rooms are still found after the corners are cleaned.
        assert_eq!(a.find_rooms().0, 1);
        // A door in the bottom wall: the wall becomes two with the door's width between them.
        let door = opening(&mut a, "door", pos2(250.0, 300.0), 0.0, 60.0);
        let walls_before = a.cur().shapes.iter().filter(|s| is_wall(s)).count();
        assert_eq!(a.cut_walls_at_openings(), 1);
        assert_eq!(a.cur().shapes.iter().filter(|s| is_wall(s)).count(), walls_before + 1);
        let along_bottom: Vec<(Pos2, Pos2)> = a.cur().shapes.iter().filter(|s| is_wall(s) && (s.center.y - 300.0).abs() < 1.0).map(wall_ends).collect();
        assert_eq!(along_bottom.len(), 2);
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for (p, q) in &along_bottom {
            for x in [p.x, q.x] {
                if x > 215.0 && x < 285.0 {
                    lo = lo.min(x);
                    hi = hi.max(x);
                }
            }
        }
        assert!((hi - lo - 60.0).abs() < 1.0, "a gap the width of the door: {lo} to {hi}");
        assert!(a.cur().shape(door).is_some());
        assert_eq!(a.cut_walls_at_openings(), 0, "the gap is cut once");
    }
}
