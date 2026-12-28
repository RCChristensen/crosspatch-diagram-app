// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Wiring that routes itself: select the parts of an electrical or process drawing and Wire Up in Order joins each to the next, in reading order, with a
//! right-angle line from the side of one that faces the next to the side of the next that faces back. Parts already joined are left alone, and the line
//! routes around other shapes the way every right-angle line does.

use crate::app::*;
use crate::model::*;

impl App {
    /// Join the selected shapes one to the next in reading order (rows top to bottom, left to right within a row). Returns how many lines were drawn.
    pub fn wire_up_in_order(&mut self) -> usize {
        let mut parts: Vec<(u64, eframe::egui::Pos2)> = self.selected_shapes().into_iter().filter_map(|id| self.cur().shape(id)).filter(|s| !s.kind.is_container() && !matches!(s.kind, ShapeKind::Text | ShapeKind::Note)).map(|s| (s.id, s.center)).collect();
        if parts.len() < 2 {
            self.status = "Wire Up in Order: select two or more parts first".into();
            return 0;
        }
        parts.sort_by(|a, b| (a.1.y / 60.0).round().total_cmp(&(b.1.y / 60.0).round()).then(a.1.x.total_cmp(&b.1.x)));
        let joined = |page: &Page, a: u64, b: u64| page.connectors.iter().any(|c| matches!((c.from.glued_shape(), c.to.glued_shape()), (Some(x), Some(y)) if (x == a && y == b) || (x == b && y == a)));
        let mut made = 0;
        let mut first = true;
        for w in parts.windows(2) {
            let ((a, pa), (b, pb)) = (w[0], w[1]);
            if joined(self.cur(), a, b) {
                continue;
            }
            if first {
                self.checkpoint();
                first = false;
            }
            // The sides that face each other: across when the next part is further along than it is down, otherwise down or up.
            let d = pb - pa;
            let (from, to) = if d.x.abs() >= d.y.abs() {
                if d.x >= 0.0 { (1, 3) } else { (3, 1) }
            } else if d.y >= 0.0 {
                (2, 0)
            } else {
                (0, 2)
            };
            let id = self.doc.alloc_id();
            let c = Connector::new(id, End::Point { shape: a, idx: from }, End::Point { shape: b, idx: to }, Routing::RightAngle);
            self.cur_mut().connectors.push(c);
            made += 1;
        }
        self.status = if made == 0 { "Wire Up in Order: those parts are already joined in that order".into() } else { format!("Wired up {made} line{}", if made == 1 { "" } else { "s" }) };
        made
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    #[test]
    fn selected_parts_are_joined_in_reading_order_side_to_side_and_only_once() {
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        // Three across the top (out of order) and one below the first.
        let ids: Vec<u64> = [(300.0, 100.0), (100.0, 100.0), (200.0, 104.0), (100.0, 300.0)].into_iter().map(|p| a.add_shape(ShapeKind::Process, pos2(p.0, p.1))).collect();
        a.selection = ids.iter().map(|i| Sel::Shape(*i)).collect();
        assert_eq!(a.wire_up_in_order(), 3);
        let page = a.cur();
        let joined = |x: u64, y: u64| page.connectors.iter().find(|c| c.from.glued_shape() == Some(x) && c.to.glued_shape() == Some(y));
        // Left to right along the top row, then down to the part below... in reading order: (100,100) (200,104) (300,100) then (100,300).
        let c = joined(ids[1], ids[2]).expect("first to second");
        assert!(matches!((c.from, c.to), (End::Point { idx: 1, .. }, End::Point { idx: 3, .. })), "right side to left side");
        assert!(joined(ids[2], ids[0]).is_some());
        let last = joined(ids[0], ids[3]).expect("the next row");
        assert!(matches!(last.to, End::Point { idx: 1, .. } | End::Point { idx: 3, .. }), "the part below is to the left: {:?}", last.to);
        // Again: nothing new; one part: a message.
        assert_eq!(a.wire_up_in_order(), 0);
        a.selection = vec![Sel::Shape(ids[0])];
        assert_eq!(a.wire_up_in_order(), 0);
        assert!(a.status.contains("select two"));
    }
}
