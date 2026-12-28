// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Floor-plan behavior: the **Wall tool** (drag to draw a wall that snaps to straight lines and to the ends of
//! other walls), **doors and windows that snap into walls** (drop or drag one near a wall: it lines itself up
//! with the wall and, for a door, swings to the side you dropped it on), **Room Areas** (writes each room's
//! area under its name, in the page's drawing scale) and **Dimension Walls** (a self-measuring dimension line
//! beside each wall).

use crate::app::*;
use crate::icons::OPENING;
use crate::model::*;
use eframe::egui::{Color32, Pos2, Vec2, pos2, vec2};

/// Wall thickness in page pixels (a bit under a foot at the 1/4 inch = 1 foot scale).
pub const WALL_THICKNESS: f32 = 8.0;
/// A door or window this close (page pixels) to a wall snaps into it.
pub const SNAP_DISTANCE: f32 = 30.0;
/// The ends of a new wall jump to the end of another wall this close.
const END_SNAP: f32 = 10.0;
/// Walls shorter than this are not drawn (a click, not a wall).
const MIN_WALL: f32 = 12.0;

pub(crate) fn is_wall(s: &Shape) -> bool {
    s.data.iter().any(|d| d.label == "Type" && d.value == "Wall")
}

pub(crate) fn opening_of(s: &Shape) -> Option<&str> {
    s.data.iter().find(|d| d.label == OPENING).map(|d| d.value.as_str())
}

/// The two ends of a wall's center line on the page.
pub fn wall_ends(s: &Shape) -> (Pos2, Pos2) {
    let a = s.angle.to_radians();
    let half = vec2(a.cos(), a.sin()) * (s.size.x / 2.0);
    (s.center - half, s.center + half)
}

fn closest_on_segment(p: Pos2, a: Pos2, b: Pos2) -> (Pos2, f32) {
    let ab = b - a;
    let len2 = ab.length_sq();
    let t = if len2 < 1e-6 { 0.0 } else { ((p - a).dot(ab) / len2).clamp(0.0, 1.0) };
    (a + ab * t, t)
}

/// A wall end that is close to another wall's end moves onto it (so walls meet cleanly).
fn snap_to_wall_ends(page: &Page, p: Pos2) -> Pos2 {
    let mut best: Option<(f32, Pos2)> = None;
    for s in page.shapes.iter().filter(|s| is_wall(s)) {
        let (a, b) = wall_ends(s);
        for q in [a, b] {
            let d = q.distance(p);
            if d <= END_SNAP && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, q));
            }
        }
    }
    best.map_or(p, |(_, q)| q)
}

/// A wall shape from `a` to `b` (None for a click).
pub fn make_wall(id: u64, a: Pos2, b: Pos2) -> Option<Shape> {
    let d = b - a;
    let len = d.length();
    if len < MIN_WALL || !len.is_finite() {
        return None;
    }
    let mut deg = d.y.atan2(d.x).to_degrees();
    // Close to straight: made straight.
    for target in [-180.0f32, -90.0, 0.0, 90.0, 180.0] {
        if (deg - target).abs() < 4.0 {
            deg = target;
        }
    }
    let mut s = Shape::new(id, ShapeKind::Rectangle, pos2((a.x + b.x) / 2.0, (a.y + b.y) / 2.0));
    s.size = vec2(len, WALL_THICKNESS);
    s.angle = deg.rem_euclid(360.0);
    s.text.clear();
    s.style.fill = Color32::from_rgb(0x4A, 0x4A, 0x4A);
    s.style.no_line = true;
    s.data.push(DataField { label: "Type".into(), value: "Wall".into() });
    Some(s)
}

impl App {
    /// Finish a wall drag from `start` to `end` (page positions).
    pub fn finish_wall(&mut self, start: Pos2, end: Pos2) {
        let a = snap_to_wall_ends(self.cur(), start);
        let mut b = snap_to_wall_ends(self.cur(), end);
        // Close to straight across or up and down: made exactly straight about the start.
        let d = b - a;
        let deg = d.y.atan2(d.x).to_degrees().abs();
        if deg < 4.0 || deg > 176.0 {
            b.y = a.y;
        } else if (deg - 90.0).abs() < 4.0 {
            b.x = a.x;
        }
        let id = self.doc.alloc_id();
        let Some(wall) = make_wall(id, a, b) else {
            self.status = "Drag along the wall you want: from one end to the other".into();
            return;
        };
        self.checkpoint();
        self.cur_mut().shapes.push(wall);
        self.selection = vec![Sel::Shape(id)];
        self.status = format!("Wall drawn, {} long \u{2014} drop doors and windows next to it and they snap in", crate::scale::length_text(self.cur().scale.as_ref(), a.distance(b)));
    }

    /// Line doors and windows up with the nearest wall. Returns how many snapped.
    pub fn snap_openings(&mut self, ids: &[u64]) -> usize {
        let walls: Vec<(Pos2, Pos2)> = self.cur().shapes.iter().filter(|s| is_wall(s)).map(wall_ends).collect();
        if walls.is_empty() {
            return 0;
        }
        let mut done = 0;
        for id in ids {
            let Some(s) = self.cur().shape(*id).cloned() else { continue };
            let Some(kind) = opening_of(&s).map(str::to_string) else { continue };
            if s.lock.pos {
                continue;
            }
            // A door's wall line is near its top edge (it swings down) or, turned over, its bottom edge (it swings up); a
            // window's runs through its middle. Whichever is nearer a wall decides.
            let rot = |v: Vec2, deg: f32| {
                let (sn, cs) = deg.to_radians().sin_cos();
                vec2(v.x * cs - v.y * sn, v.x * sn + v.y * cs)
            };
            let edge = s.size.y / 2.0 - 4.0;
            let top_local = if kind == "door" { vec2(0.0, -edge) } else { Vec2::ZERO };
            let candidates: Vec<(Vec2, bool)> = if kind == "door" { vec![(top_local, false), (vec2(0.0, edge), true)] } else { vec![(top_local, false)] };
            let Some((turned, t, wa, wb, dist)) = candidates
                .iter()
                .filter_map(|(local, turned)| {
                    let anchor = s.center + rot(*local, s.angle);
                    walls
                        .iter()
                        .map(|(a, b)| {
                            let (q, t) = closest_on_segment(anchor, *a, *b);
                            (*turned, t, *a, *b, q.distance(anchor))
                        })
                        .min_by(|x, y| x.4.total_cmp(&y.4))
                })
                .min_by(|x, y| x.4.total_cmp(&y.4))
            else {
                continue;
            };
            if dist > SNAP_DISTANCE {
                continue;
            }
            let dir = (wb - wa).normalized();
            let len = wa.distance(wb);
            // The opening stays inside the wall's length (or in its middle if the wall is shorter).
            let half = s.size.x / 2.0;
            let along = if len > s.size.x { (t * len).clamp(half, len - half) } else { len / 2.0 };
            let on_wall = wa + dir * along;
            let wall_angle = dir.y.atan2(dir.x).to_degrees();
            // Turned over, the same top edge lies on the wall but the door's body is on the other side.
            let angle = (wall_angle + if turned { 180.0 } else { 0.0 }).rem_euclid(360.0);
            let center = on_wall - rot(top_local, angle);
            if let Some(m) = self.cur_mut().shape_mut(*id) {
                m.angle = angle;
                m.center = center;
                done += 1;
            }
        }
        if done > 0 {
            self.status = format!("{done} snapped into a wall");
        }
        done
    }

    /// Snap whatever is selected (after a drop or a drag).
    pub fn snap_selected_openings(&mut self) {
        let ids = self.selected_shapes();
        self.snap_openings(&ids);
    }

    /// Write each room's area under its name: the selected rooms, or every shape with a "Room" data field.
    pub fn label_room_areas(&mut self) {
        let sel: Vec<u64> = self.selected_shapes().into_iter().filter(|id| self.cur().shape(*id).is_some_and(|s| !s.kind.is_container() && !is_wall(s) && opening_of(s).is_none())).collect();
        let ids: Vec<u64> = if sel.is_empty() { self.cur().shapes.iter().filter(|s| s.data.iter().any(|d| d.label == "Room")).map(|s| s.id).collect() } else { sel };
        if ids.is_empty() {
            self.status = "Select the rooms first (or give rooms a \"Room\" data field), then label their areas".into();
            return;
        }
        let scale = self.cur().scale.clone();
        self.checkpoint();
        for id in &ids {
            let Some(s) = self.cur_mut().shape_mut(*id) else { continue };
            let area = area_text(scale.as_ref(), s.size);
            // The area is the last line; a label that already has one gets it replaced.
            let mut lines: Vec<String> = s.text.lines().map(str::to_string).collect();
            if lines.last().is_some_and(|l| l.starts_with("\u{25a1} ")) {
                lines.pop();
            }
            if lines.is_empty() {
                lines.push("Room".into());
            }
            lines.push(format!("\u{25a1} {area}"));
            s.text = lines.join("\n");
            s.rich.clear();
        }
        self.status = format!("Area written under {} room(s)", ids.len());
    }

    /// A dimension line beside each wall (the selected ones, or all).
    pub fn dimension_walls(&mut self) {
        let sel: Vec<u64> = self.selected_shapes().into_iter().filter(|id| self.cur().shape(*id).is_some_and(is_wall)).collect();
        let ids: Vec<u64> = if sel.is_empty() { self.cur().shapes.iter().filter(|s| is_wall(s)).map(|s| s.id).collect() } else { sel };
        if ids.is_empty() {
            self.status = "There are no walls to dimension: draw some with the Wall tool first".into();
            return;
        }
        self.checkpoint();
        let mut made = 0;
        for id in ids {
            let Some(s) = self.cur().shape(id).cloned() else { continue };
            let (a, b) = wall_ends(&s);
            let dir = (b - a).normalized();
            let off = vec2(-dir.y, dir.x) * -(WALL_THICKNESS / 2.0 + 16.0);
            // Not twice for the same wall.
            let (da, db) = (a + off, b + off);
            if self.cur().connectors.iter().any(|c| c.dimension && matches!((c.from, c.to), (End::Free(p), End::Free(q)) if p.distance(da) < 1.0 && q.distance(db) < 1.0)) {
                continue;
            }
            let cid = self.doc.alloc_id();
            let mut c = Connector::new(cid, End::Free(da), End::Free(db), Routing::Straight);
            c.start_arrow = ArrowHead::Filled;
            c.end_arrow = ArrowHead::Filled;
            c.style.line = Color32::from_gray(60);
            c.style.line_width = 1.0;
            c.style.font_size = 10.0;
            c.style.text_color = Color32::from_gray(20);
            c.dimension = true;
            self.cur_mut().connectors.push(c);
            made += 1;
        }
        self.cur_mut().refresh_dimensions();
        self.status = format!("{made} dimension line(s) added; they measure themselves in the page's scale");
    }
}

/// "180 sq ft" for a box of this size on the page (inches of paper when the page has no scale).
pub fn area_text(scale: Option<&crate::scale::DrawingScale>, size: Vec2) -> String {
    let (w_in, h_in) = (size.x / PX_PER_INCH, size.y / PX_PER_INCH);
    let (k, unit) = match scale {
        Some(sc) if sc.real_per_inch.is_finite() && sc.real_per_inch > 0.0 => (sc.real_per_inch, match sc.unit {
            crate::scale::LengthUnit::Feet => "sq ft",
            crate::scale::LengthUnit::Inches => "sq in",
            crate::scale::LengthUnit::Meters => "m\u{b2}",
            crate::scale::LengthUnit::Centimeters => "cm\u{b2}",
            crate::scale::LengthUnit::Millimeters => "mm\u{b2}",
        }),
        _ => (1.0, "sq in on the page"),
    };
    let area = (w_in * k) * (h_in * k);
    let text = if area >= 100.0 { format!("{area:.0}") } else { format!("{area:.1}") };
    format!("{text} {unit}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feet_page() -> App {
        let mut app = App::with_ctx(&eframe::egui::Context::default(), None, vec![], false);
        app.doc = Document::blank();
        app.cur_mut().scale = Some(crate::scale::DrawingScale { real_per_inch: 4.0, unit: crate::scale::LengthUnit::Feet });
        app
    }

    #[test]
    fn a_wall_is_a_dark_bar_between_two_points_that_straightens_and_meets_its_neighbors() {
        let w = make_wall(1, pos2(100.0, 100.0), pos2(300.0, 102.0)).unwrap();
        assert_eq!(w.angle, 0.0, "nearly straight is made straight");
        assert!((w.size.x - 200.01).abs() < 0.1 && w.size.y == WALL_THICKNESS);
        let (a, b) = wall_ends(&w);
        assert!(a.distance(pos2(100.0, 101.0)) < 2.5 && b.distance(pos2(300.0, 101.0)) < 2.5);
        assert!(make_wall(2, pos2(0.0, 0.0), pos2(3.0, 3.0)).is_none(), "a click is not a wall");
        let diagonal = make_wall(3, pos2(0.0, 0.0), pos2(100.0, 100.0)).unwrap();
        assert!((diagonal.angle - 45.0).abs() < 0.01);
        // Drawn with the tool: the end jumps onto the end of a wall already there.
        let mut h = crate::tests::ui::Harness::new();
        h.app.doc = Document::blank();
        h.app.page = 0;
        h.app.tool = Tool::Wall;
        h.frame();
        h.drag(h.screen(pos2(200.0, 200.0)), h.screen(pos2(500.0, 200.0)));
        assert_eq!(h.app.cur().shapes.len(), 1, "{}", h.app.status);
        assert_eq!(h.app.tool, Tool::Wall, "the tool stays in hand for the next wall");
        h.drag(h.screen(pos2(505.0, 203.0)), h.screen(pos2(505.0, 450.0)));
        assert_eq!(h.app.cur().shapes.len(), 2);
        let first = h.app.cur().shapes[0].clone();
        let second = h.app.cur().shapes[1].clone();
        assert!(wall_ends(&second).0.distance(wall_ends(&first).1) < 1.0, "the second wall starts exactly where the first ends");
        assert_eq!(second.angle, 90.0);
        assert!(second.data.iter().any(|d| d.label == "Type" && d.value == "Wall"));
        h.app.do_undo();
        assert_eq!(h.app.cur().shapes.len(), 1);
    }

    #[test]
    fn doors_and_windows_snap_into_the_nearest_wall_and_a_door_swings_to_the_side_it_was_dropped_on() {
        let mut app = feet_page();
        let wall = make_wall(1, pos2(200.0, 300.0), pos2(500.0, 300.0)).unwrap();
        let mut wall = wall;
        wall.id = app.doc.alloc_id();
        app.cur_mut().shapes.push(wall);
        let set = crate::icons::floor_plan_icons();
        let place = |app: &mut App, name: &str, at: Pos2| {
            let id = app.doc.alloc_id();
            let mut s = set.items.iter().find(|i| i.name == name).unwrap().shape.clone();
            s.id = id;
            s.center = at;
            app.cur_mut().shapes.push(s);
            id
        };
        // A window dropped a bit off the wall lines up with it.
        let win = place(&mut app, "Window", pos2(350.0, 320.0));
        assert_eq!(app.snap_openings(&[win]), 1);
        let w = app.cur().shape(win).unwrap();
        assert!((w.center.y - 300.0).abs() < 0.01 && w.angle == 0.0 && (w.center.x - 350.0).abs() < 0.01, "{:?} {}", w.center, w.angle);
        // A door dropped below the wall swings down; dropped above, it is turned over and swings up.
        let below = place(&mut app, "Door", pos2(260.0, 345.0));
        let above = place(&mut app, "Door", pos2(440.0, 255.0));
        assert_eq!(app.snap_openings(&[below, above]), 2);
        let (b, a) = (app.cur().shape(below).unwrap().clone(), app.cur().shape(above).unwrap().clone());
        assert_eq!(b.angle, 0.0);
        assert!((a.angle - 180.0).abs() < 0.01, "{}", a.angle);
        // Each door's wall line (near its top edge) is on the wall's center line, so its body is on its own side.
        assert!(b.center.y > 300.0 && a.center.y < 300.0, "{} {}", b.center.y, a.center.y);
        // It can't slide off the end of the wall.
        let end = place(&mut app, "Door", pos2(495.0, 330.0));
        app.snap_openings(&[end]);
        assert!(app.cur().shape(end).unwrap().center.x <= 500.0 - 36.0 + 0.01);
        // Far from any wall: left alone. A locked one too.
        let far = place(&mut app, "Window", pos2(350.0, 600.0));
        assert_eq!(app.snap_openings(&[far]), 0);
        assert_eq!(app.cur().shape(far).unwrap().center, pos2(350.0, 600.0));
        let locked = place(&mut app, "Window", pos2(300.0, 310.0));
        app.cur_mut().shape_mut(locked).unwrap().lock.pos = true;
        assert_eq!(app.snap_openings(&[locked]), 0);
        // With no walls on the page nothing happens.
        let mut empty = feet_page();
        let d = place(&mut empty, "Door", pos2(100.0, 100.0));
        assert_eq!(empty.snap_openings(&[d]), 0);
    }

    #[test]
    fn dropping_a_door_from_the_panel_snaps_it_and_dragging_one_does_too() {
        let mut h = crate::tests::ui::Harness::new();
        h.app.doc = Document::blank();
        h.app.page = 0;
        h.app.cur_mut().shapes.push(make_wall(1, pos2(200.0, 300.0), pos2(500.0, 300.0)).unwrap());
        h.app.doc.next_id = 10;
        h.app.custom_stencils.push(crate::icons::floor_plan_icons());
        h.app.custom_open.push(false);
        let si = h.app.custom_stencils.len() - 1;
        let ii = h.app.custom_stencils[si].items.iter().position(|i| i.name == "Window").unwrap();
        let id = h.app.add_custom_item(si, ii, pos2(300.0, 318.0)).unwrap();
        assert!((h.app.cur().shape(id).unwrap().center.y - 300.0).abs() < 0.01, "snapped as it was dropped");
        // Drag it off by hand to somewhere near the wall again: it snaps back on.
        h.app.selection = vec![Sel::Shape(id)];
        h.frame();
        let from = h.screen(h.app.cur().shape(id).unwrap().center - vec2(20.0, 0.0));
        h.drag(from, from + vec2(60.0, 14.0) * h.app.zoom);
        let s = h.app.cur().shape(id).unwrap();
        assert!((s.center.y - 300.0).abs() < 0.01 && s.center.x > 330.0, "{:?}", s.center);
    }

    #[test]
    fn room_areas_use_the_page_scale_and_replace_earlier_ones() {
        // 25 ft by 20 ft at 24 px per foot.
        assert_eq!(area_text(feet_page().cur().scale.as_ref(), vec2(600.0, 480.0)), "500 sq ft");
        assert_eq!(area_text(Some(&crate::scale::DrawingScale { real_per_inch: 1.0, unit: crate::scale::LengthUnit::Meters }), vec2(96.0, 96.0)), "1.0 m\u{b2}");
        assert!(area_text(None, vec2(96.0, 96.0)).contains("sq in on the page"));
        let mut app = feet_page();
        let set = crate::icons::floor_plan_icons();
        let id = app.doc.alloc_id();
        let mut room = set.items.iter().find(|i| i.name == "Room").unwrap().shape.clone();
        room.id = id;
        room.text = "Office".into();
        room.size = vec2(600.0, 480.0);
        app.cur_mut().shapes.push(room);
        app.label_room_areas();
        assert_eq!(app.cur().shape(id).unwrap().text, "Office\n\u{25a1} 500 sq ft", "no selection: every shape with a Room field");
        app.cur_mut().shape_mut(id).unwrap().size = vec2(480.0, 480.0);
        app.selection = vec![Sel::Shape(id)];
        app.label_room_areas();
        assert_eq!(app.cur().shape(id).unwrap().text, "Office\n\u{25a1} 400 sq ft", "replaced, not added to");
        // Nothing to label says so.
        let mut none = feet_page();
        none.label_room_areas();
        assert!(none.status.contains("Select the rooms"));
    }

    #[test]
    fn wall_dimensions_measure_themselves_once_per_wall() {
        let mut app = feet_page();
        app.cur_mut().shapes.push(make_wall(1, pos2(120.0, 200.0), pos2(120.0 + 24.0 * 20.0, 200.0)).unwrap());
        app.dimension_walls();
        assert_eq!(app.cur().connectors.len(), 1);
        let c = &app.cur().connectors[0];
        assert!(c.dimension && c.text.contains("20"), "reads in feet: {:?}", c.text);
        app.dimension_walls();
        assert_eq!(app.cur().connectors.len(), 1, "not twice for the same wall");
        let mut empty = feet_page();
        empty.dimension_walls();
        assert!(empty.status.contains("no walls"));
    }
}
