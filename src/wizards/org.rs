// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The org chart.

use super::*;

// ---------------------------------------------------------------- org chart

/// An org chart page. `cols`: name, boss, title, department, id (the boss column holds the boss's id when an id column is given).
pub fn org_chart(doc: &mut Document, rows: &[Vec<String>], cols: [Option<usize>; 6], source: &str) -> Result<Page, String> {
    let Some(name_col) = cols[0] else { return Err("Choose the column that holds each person's name".into()) };
    let Some(boss_col) = cols[1] else { return Err("Choose the column that holds each person's boss".into()) };
    let people: Vec<&Vec<String>> = rows.iter().filter(|r| !cell(r, Some(name_col)).is_empty()).take(MAX_ROWS).collect();
    if people.is_empty() {
        return Err("The table has no people (the name column is empty)".into());
    }
    let id_col = cols[4];
    // A boss is found by name, or by id when there is an id column.
    let key_of = |r: &Vec<String>| cell(r, id_col.or(Some(name_col))).to_lowercase();
    let mut by_key: HashMap<String, usize> = HashMap::new();
    for (i, r) in people.iter().enumerate() {
        by_key.entry(key_of(r)).or_insert(i);
    }
    let ids: Vec<u64> = people.iter().map(|_| doc.alloc_id()).collect();
    let mut edges: Vec<(u64, u64)> = Vec::new();
    let mut unknown_bosses = 0;
    for (i, r) in people.iter().enumerate() {
        let boss = cell(r, Some(boss_col)).to_lowercase();
        if boss.is_empty() {
            continue;
        }
        match by_key.get(&boss) {
            Some(b) if *b != i => edges.push((ids[*b], ids[i])),
            Some(_) => {}
            None => unknown_bosses += 1,
        }
    }
    let size = vec2(168.0, 58.0);
    let sizes: HashMap<u64, Vec2> = ids.iter().map(|i| (*i, size)).collect();
    let spots = compute(&ids, &edges, &sizes, Layout::TreeDown);
    let mut seen: Vec<String> = Vec::new();
    let mut shapes = Vec::new();
    for (i, r) in people.iter().enumerate() {
        let title = cell(r, cols[2]);
        let text = if title.is_empty() { cell(r, Some(name_col)).to_string() } else { format!("{}\n{}", cell(r, Some(name_col)), title) };
        let dept = cell(r, cols[3]);
        let fill = if cols[3].is_some() && !dept.is_empty() { color_for(dept, &mut seen) } else { Color32::from_rgb(0x2B, 0x7C, 0xE0) };
        let mut s = box_shape(ids[i], &text, spots[&ids[i]] + vec2(60.0, 130.0), size, fill);
        if !dept.is_empty() {
            s.data.push(DataField { label: "Department".into(), value: dept.to_string() });
        }
        s.data.insert(0, DataField { label: "Name".into(), value: cell(r, Some(name_col)).to_string() });
        shapes.push(s);
    }
    let conns: Vec<Connector> = edges
        .iter()
        .map(|(a, b)| {
            let mut c = Connector::new(doc.alloc_id(), End::Shape { shape: *a }, End::Shape { shape: *b }, Routing::RightAngle);
            c.end_arrow = ArrowHead::None;
            c
        })
        .collect();
    let (mut w, mut h) = (11.0 * PX_PER_INCH, 8.5 * PX_PER_INCH);
    for s in &shapes {
        w = w.max(s.bounds().max.x + 60.0);
        h = h.max(s.bounds().max.y + 60.0);
    }
    let note = if unknown_bosses > 0 { format!(" {unknown_bosses} person(s) name a boss who isn't in the table and sit at the top.") } else { String::new() };
    shapes.push(banner(doc.alloc_id(), &format!("Generated org chart from {source} \u{2014} {} people.{note} Run the wizard again to refresh; changes made on this page are replaced.", people.len())));
    Ok(finish_page(format!("Org chart ({source})"), "org", source, shapes, conns, vec2(w, h)))
}
