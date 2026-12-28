// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Lanes that resize together. In a cross-functional flowchart the swimlanes are stacked boxes. Dragging the edge between two lanes moves that edge for both,
//! so no gap or overlap opens up, and dragging a lane's left or right edge gives every lane stacked in the same column the same width. Hold Option while
//! dragging to move only the lane you grab. Pure functions of rectangles, so they are tested without a window.

use eframe::egui::Rect;

/// The shortest a lane may be made by dragging the edge it shares with its neighbor.
pub const MIN_LANE_HEIGHT: f32 = 40.0;

fn same(a: f32, b: f32) -> bool {
    (a - b).abs() < 1.0
}

/// Do two rectangles share some of their width (so that one is above the other, not beside it)?
fn share_width(a: &Rect, b: &Rect) -> bool {
    b.min.x < a.max.x - 1.0 && b.max.x > a.min.x + 1.0
}

/// Is `other` the lane directly under `old` (its top edge is `old`'s bottom edge)?
fn below(old: &Rect, other: &Rect) -> bool {
    share_width(old, other) && same(other.min.y, old.max.y)
}

/// Is `other` the lane directly over `old`?
fn above(old: &Rect, other: &Rect) -> bool {
    share_width(old, other) && same(other.max.y, old.min.y)
}

/// Keep the neighbors tall enough: the edge shared with a neighbor cannot be dragged into it further than its minimum height. Returns the adjusted `new`.
pub fn clamp_to_neighbors(old: Rect, mut new: Rect, others: &[(u64, Rect)]) -> Rect {
    for (_, r) in others {
        if below(&old, r) && !same(old.max.y, new.max.y) {
            new.max.y = new.max.y.min(r.max.y - MIN_LANE_HEIGHT);
        }
        if above(&old, r) && !same(old.min.y, new.min.y) {
            new.min.y = new.min.y.max(r.min.y + MIN_LANE_HEIGHT);
        }
    }
    new
}

/// Where the other lanes go when the lane at `old` is dragged to `new`: the lanes in the same column take its new width, and the lane that shares a moved
/// top or bottom edge moves that edge too. Only the lanes that change are listed.
pub fn follow(old: Rect, new: Rect, others: &[(u64, Rect)]) -> Vec<(u64, Rect)> {
    let mut out = Vec::new();
    let width_changed = !same(old.min.x, new.min.x) || !same(old.max.x, new.max.x);
    for (id, r) in others {
        let mut n = *r;
        if width_changed && same(r.min.x, old.min.x) && same(r.max.x, old.max.x) {
            n.min.x = new.min.x;
            n.max.x = new.max.x;
        }
        if below(&old, r) && !same(old.max.y, new.max.y) {
            n.min.y = new.max.y;
        }
        if above(&old, r) && !same(old.min.y, new.min.y) {
            n.max.y = new.min.y;
        }
        if n != *r {
            out.push((*id, n));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};

    fn lane(y: f32) -> Rect {
        Rect::from_min_size(pos2(100.0, y), vec2(800.0, 100.0))
    }

    #[test]
    fn the_edge_between_two_lanes_moves_for_both() {
        let (a, b, c) = (lane(100.0), lane(200.0), lane(300.0));
        let others = [(2, b), (3, c)];
        // Lane A's bottom edge dragged down 30: lane B starts 30 lower (and so is 30 shorter); lane C does not move.
        let mut new = a;
        new.max.y = 230.0;
        let moved = follow(a, new, &others);
        assert_eq!(moved.len(), 1);
        assert_eq!((moved[0].0, moved[0].1.min.y, moved[0].1.max.y), (2, 230.0, 300.0));
        // Dragging B's top edge up moves A's bottom edge up with it.
        let mut new = b;
        new.min.y = 170.0;
        let moved = follow(b, new, &[(1, a), (3, c)]);
        assert_eq!((moved[0].0, moved[0].1.max.y), (1, 170.0));
        // Nothing changes when nothing moves.
        assert!(follow(a, a, &others).is_empty());
    }

    #[test]
    fn the_width_of_a_column_of_lanes_changes_together_but_not_a_lane_beside_it() {
        let (a, b) = (lane(100.0), lane(200.0));
        let beside = Rect::from_min_size(pos2(1000.0, 100.0), vec2(300.0, 100.0));
        let mut new = a;
        new.max.x = 1000.0;
        let moved = follow(a, new, &[(2, b), (3, beside)]);
        assert_eq!(moved.len(), 1, "{moved:?}");
        assert_eq!((moved[0].0, moved[0].1.min.x, moved[0].1.max.x), (2, 100.0, 1000.0));
        // Dragging the left edge too.
        let mut new = a;
        new.min.x = 60.0;
        assert_eq!(follow(a, new, &[(2, b)])[0].1.min.x, 60.0);
    }

    #[test]
    fn a_neighbor_is_never_squeezed_below_its_minimum() {
        let (a, b) = (lane(100.0), lane(200.0));
        let mut new = a;
        new.max.y = 290.0;
        let c = clamp_to_neighbors(a, new, &[(2, b)]);
        assert_eq!(c.max.y, 300.0 - MIN_LANE_HEIGHT);
        // An edge that did not move is left alone, even beside a thin lane.
        let thin = Rect::from_min_size(pos2(100.0, 200.0), vec2(800.0, 20.0));
        let mut new = a;
        new.max.x = 950.0;
        assert_eq!(clamp_to_neighbors(a, new, &[(2, thin)]), new);
    }
}
