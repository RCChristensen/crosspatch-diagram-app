// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! What every chart builder shares: reading a cell, guessing columns, boxes and the color palette.

use super::*;

// ---------------------------------------------------------------- helpers

pub(super) fn cell(row: &[String], col: Option<usize>) -> &str {
    col.and_then(|c| row.get(c)).map(|s| s.trim()).unwrap_or("")
}

/// A column whose header looks like one of the words (the first, else None).
pub fn guess(headers: &[String], words: &[&str]) -> Option<usize> {
    for w in words {
        if let Some(i) = headers.iter().position(|h| h.trim().eq_ignore_ascii_case(w)) {
            return Some(i);
        }
    }
    for w in words {
        if let Some(i) = headers.iter().position(|h| h.to_lowercase().contains(w)) {
            return Some(i);
        }
    }
    None
}

pub(super) fn box_shape(id: u64, text: &str, at: eframe::egui::Pos2, size: Vec2, fill: Color32) -> Shape {
    let mut s = Shape::new(id, ShapeKind::RoundedRect, at);
    s.size = size;
    s.text = text.to_string();
    s.style.fill = fill;
    s.style.line = Color32::from_rgb(fill.r() / 2, fill.g() / 2, fill.b() / 2);
    let lum = 0.3 * fill.r() as f32 + 0.59 * fill.g() as f32 + 0.11 * fill.b() as f32;
    s.style.text_color = if lum > 150.0 { Color32::from_gray(20) } else { Color32::WHITE };
    s.style.font_size = 11.0;
    s
}

pub(super) const PALETTE: [(u8, u8, u8); 8] = [(0x2B, 0x7C, 0xE0), (0x2E, 0x9B, 0x4F), (0xF0, 0x8C, 0x00), (0x7B, 0x3F, 0xC4), (0xD9, 0x3B, 0x3B), (0x17, 0xA2, 0xB8), (0xB0, 0x7D, 0x2B), (0x6C, 0x75, 0x7D)];

pub(super) fn color_for(key: &str, seen: &mut Vec<String>) -> Color32 {
    let i = seen.iter().position(|k| k == key).unwrap_or_else(|| {
        seen.push(key.to_string());
        seen.len() - 1
    });
    let (r, g, b) = PALETTE[i % PALETTE.len()];
    Color32::from_rgb(r, g, b)
}
