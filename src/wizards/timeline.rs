// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The timeline.

use super::*;

// ---------------------------------------------------------------- timeline

/// A timeline page: events as markers on one line, in date order, with their names on stems above and below. `cols`: event, date,
/// details, group (events of one group share a color).
pub fn timeline(doc: &mut Document, rows: &[Vec<String>], cols: [Option<usize>; 6], source: &str) -> Result<Page, String> {
    let Some(name_col) = cols[0] else { return Err("Choose the column that holds each event's name".into()) };
    let Some(date_col) = cols[1] else { return Err("Choose the column that holds each event's date".into()) };
    let mut events: Vec<(i64, String, String, String)> = Vec::new();
    let mut skipped = 0;
    for r in rows.iter().filter(|r| !cell(r, Some(name_col)).is_empty()).take(MAX_ROWS) {
        match parse_date(cell(r, Some(date_col))) {
            Some(d) => events.push((d, cell(r, Some(name_col)).to_string(), cell(r, cols[2]).to_string(), cell(r, cols[3]).to_string())),
            None => skipped += 1,
        }
    }
    if events.is_empty() {
        return Err("No event has a usable date (dates like 2026-11-09 or 9/11/2026)".into());
    }
    events.sort_by_key(|e| e.0);
    let n = events.len();
    let (first, last) = (events[0].0, events[n - 1].0);
    let (left, axis_y) = (120.0f32, 420.0f32);
    let length = (n as f32 * 120.0).clamp(900.0, 6000.0);
    // Dates run in proportion; if every event is on one day they are spread evenly.
    let x_of = |i: usize, d: i64| if last > first { left + (d - first) as f32 / (last - first) as f32 * length } else { left + length * i as f32 / n.max(2).saturating_sub(1) as f32 };
    let mut shapes: Vec<Shape> = Vec::new();
    let mut axis = Shape::new(doc.alloc_id(), ShapeKind::Rectangle, pos2(left + length / 2.0, axis_y));
    axis.size = vec2(length + 80.0, 5.0);
    axis.text.clear();
    axis.style.fill = Color32::from_gray(90);
    axis.style.no_line = true;
    axis.lock.pos = true;
    shapes.push(axis);
    let mut seen: Vec<String> = Vec::new();
    let mut last_x = [f32::MIN; 6];
    for (i, (d, name, details, group)) in events.iter().enumerate() {
        let x = x_of(i, *d);
        let color = if group.is_empty() { Color32::from_rgb(0x2B, 0x7C, 0xE0) } else { color_for(group, &mut seen) };
        // Alternate above and below, on three levels, taking the first slot on that side that is not crowded.
        let side = i % 2;
        let level = (0..3).find(|l| x - last_x[side * 3 + l] > 150.0).unwrap_or((i / 2) % 3);
        last_x[side * 3 + level] = x;
        let reach = 60.0 + level as f32 * 62.0;
        let dir = if side == 0 { -1.0 } else { 1.0 };
        let mut stem = Shape::new(doc.alloc_id(), ShapeKind::Rectangle, pos2(x, axis_y + dir * reach / 2.0));
        stem.size = vec2(2.0, reach);
        stem.text.clear();
        stem.style.fill = color;
        stem.style.no_line = true;
        shapes.push(stem);
        let (y, m, dd) = civil_from_days(*d);
        let date = format!("{y:04}-{m:02}-{dd:02}");
        let mut label = box_shape(doc.alloc_id(), &if details.is_empty() { format!("{name}\n{date}") } else { format!("{name}\n{date}\n{details}") }, pos2(x, axis_y + dir * (reach + 26.0)), vec2(140.0, if details.is_empty() { 44.0 } else { 58.0 }), Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 40));
        label.style.text_color = Color32::from_gray(25);
        label.style.line = color;
        label.data = vec![DataField { label: "Event".into(), value: name.clone() }, DataField { label: "Date".into(), value: date }];
        if !details.is_empty() {
            label.data.push(DataField { label: "Details".into(), value: details.clone() });
        }
        if !group.is_empty() {
            label.data.push(DataField { label: "Group".into(), value: group.clone() });
        }
        shapes.push(label);
        let mut dot = Shape::new(doc.alloc_id(), ShapeKind::Circle, pos2(x, axis_y));
        dot.size = vec2(16.0, 16.0);
        dot.text.clear();
        dot.style.fill = color;
        dot.style.line = Color32::WHITE;
        dot.style.line_width = 2.0;
        shapes.push(dot);
    }
    let note = if skipped > 0 { format!(" {skipped} row(s) without a usable date were left out.") } else { String::new() };
    shapes.push(banner(doc.alloc_id(), &format!("Generated timeline from {source} \u{2014} {n} events.{note} Run the wizard again to refresh; changes made on this page are replaced.")));
    let width = left + length + 160.0;
    Ok(finish_page(format!("Timeline ({source})"), "timeline", source, shapes, Vec::new(), vec2(width, axis_y + 340.0)))
}
