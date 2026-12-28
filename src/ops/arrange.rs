// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Laying a page out again.

use super::*;

impl App {
    /// Lay out shapes on the page in layers following connector direction.
    pub fn relayout(&mut self, top_down: bool) {
        self.checkpoint();
        let page = self.cur_mut();
        let ids: Vec<u64> = page
            .shapes
            .iter()
            .filter(|s| !(matches!(s.kind, ShapeKind::Note | ShapeKind::Text) || s.kind.is_container()))
            .map(|s| s.id)
            .collect();
        if ids.is_empty() {
            return;
        }
        let end_shape = |e: &End| e.glued_shape();
        let edges: Vec<(u64, u64)> = page
            .connectors
            .iter()
            .filter_map(|c| Some((end_shape(&c.from)?, end_shape(&c.to)?)))
            .filter(|(a, b)| ids.contains(a) && ids.contains(b) && a != b)
            .collect();
        // Longest-path layering; capped so cycles can't push layers forever.
        let mut layer: std::collections::HashMap<u64, usize> = ids.iter().map(|i| (*i, 0)).collect();
        for _ in 0..ids.len() {
            let mut changed = false;
            for (a, b) in &edges {
                let la = layer[a];
                if layer[b] <= la && la + 1 < ids.len() {
                    layer.insert(*b, la + 1);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        let max_layer = *layer.values().max().unwrap_or(&0);
        let size = page.size();
        let mut rows: Vec<Vec<u64>> = vec![Vec::new(); max_layer + 1];
        for id in &ids {
            rows[layer[id]].push(*id);
        }
        // Order the shapes inside each row so that fewer lines cross.
        crate::arrange::reduce_crossings(&mut rows, &layer, &edges);
        let gap = 48.0;
        let mut cursor = 72.0;
        let mut positions = Vec::new();
        for row in rows.iter().filter(|r| !r.is_empty()) {
            let sizes: Vec<Vec2> = row.iter().map(|id| page.shape(*id).unwrap().bounds().size()).collect();
            let thick = sizes.iter().map(|s| if top_down { s.y } else { s.x }).fold(0.0, f32::max);
            let total: f32 = sizes.iter().map(|s| if top_down { s.x } else { s.y }).sum::<f32>() + gap * (row.len() as f32 - 1.0);
            let mut c = (if top_down { size.x } else { size.y } - total) / 2.0;
            for (id, sz) in row.iter().zip(&sizes) {
                let len = if top_down { sz.x } else { sz.y };
                let center = if top_down { pos2(c + len / 2.0, cursor + thick / 2.0) } else { pos2(cursor + thick / 2.0, c + len / 2.0) };
                positions.push((*id, center));
                c += len + gap;
            }
            cursor += thick + gap;
        }
        for (id, c) in positions {
            page.shape_mut(id).unwrap().center = c;
        }
        // A line's own bends were made for the old places: the lines go back to their automatic route.
        for c in &mut page.connectors {
            if c.from.glued_shape().is_some_and(|s| ids.contains(&s)) && c.to.glued_shape().is_some_and(|s| ids.contains(&s)) {
                c.waypoints.clear();
                c.snap_undo = None;
            }
        }
        // Let connectors pick the best side after the move.
        for c in &mut page.connectors {
            if let End::Point { shape, .. } | End::Edge { shape, .. } = c.from
                && ids.contains(&shape) {
                    c.from = End::Shape { shape };
                }
            if let End::Point { shape, .. } | End::Edge { shape, .. } = c.to
                && ids.contains(&shape) {
                    c.to = End::Shape { shape };
                }
        }
        self.need_fit = true;
        self.status = "Re-laid out the page".into();
    }
}
