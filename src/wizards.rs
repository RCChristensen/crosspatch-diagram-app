//! Chart wizards that build a whole diagram from a table (CSV, Excel or a SQLite file): an **org chart**
//! (name, boss, optional title and department, laid out as a tree) and a **Gantt chart** (task, start, end or
//! days, optional owner and % done, drawn on a month scale with milestones and a "today" line). Each is
//! made as a new generated page; running the wizard again replaces it.

use crate::app::*;
use crate::arrange::{Layout, compute};
use crate::model::*;
use crate::vlanview::{banner, finish_page};
use eframe::egui::{self, Align2, Color32, RichText, Vec2, pos2, vec2};
use std::collections::HashMap;

/// People in one org chart / tasks in one Gantt chart.
pub const MAX_ROWS: usize = 1500;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Org,
    Gantt,
    Timeline,
    /// An Active Directory export (distinguished names) drawn as a tree of the domain, its OUs and what is in them.
    Directory,
}

#[derive(Default)]
pub struct WizardState {
    pub open: Option<Kind>,
    pub path: String,
    pub tables: Vec<String>,
    pub table: String,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// Chosen columns by position (None: not used). Org: name, boss, title, department, id. Gantt: task, start, end, days, owner, done.
    pub cols: [Option<usize>; 6],
    /// Gantt: the column that names the tasks each task waits for.
    pub depends: Option<usize>,
    pub message: String,
}

// ---------------------------------------------------------------- dates

/// Days since 1970-01-01 of a calendar date (proleptic Gregorian).
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn valid(y: i64, m: i64, d: i64) -> bool {
    (1900..=2200).contains(&y) && (1..=12).contains(&m) && d >= 1 && d <= [31, if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][(m - 1) as usize]
}

/// A date as days since 1970: "2026-11-09", "9/11/2026" (day first, unless the second number can't be a month),
/// "9 Nov 2026" or an Excel date number.
pub fn parse_date(text: &str) -> Option<i64> {
    let t = text.trim();
    let t = t.split(['T', ' ']).next().filter(|a| a.contains('-') || a.contains('/') || a.contains('.')).unwrap_or(t);
    let nums: Vec<&str> = t.split(['-', '/', '.']).collect();
    if nums.len() == 3 {
        let p: Vec<Option<i64>> = nums.iter().map(|n| n.trim().parse::<i64>().ok()).collect();
        if let [Some(a), Some(b), Some(c)] = p[..] {
            let (y, m, d) = if nums[0].trim().len() == 4 {
                (a, b, c)
            } else {
                let y = if c < 100 { 2000 + c } else { c };
                // 13/5/2026 is day first; 5/13/2026 is month first; 5/6/2026 is read day first.
                if b > 12 && a <= 12 { (y, a, b) } else { (y, b, a) }
            };
            return valid(y, m, d).then(|| days_from_civil(y, m, d));
        }
    }
    // "9 Nov 2026" / "Nov 9, 2026"
    let months = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let words: Vec<String> = text.trim().split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty()).map(|w| w.to_lowercase()).collect();
    if words.len() == 3 {
        let month = words.iter().find_map(|w| months.iter().position(|m| w.starts_with(m)).map(|i| i as i64 + 1));
        let nums: Vec<i64> = words.iter().filter_map(|w| w.trim_end_matches(['s', 't', 'n', 'd', 'r', 'h']).parse().ok()).collect();
        if let (Some(m), [a, b]) = (month, &nums[..]) {
            let (d, y) = if *a > 31 { (*b, *a) } else { (*a, *b) };
            return valid(y, m, d).then(|| days_from_civil(y, m, d));
        }
    }
    // An Excel date serial.
    let n: f64 = t.parse().ok()?;
    if n.is_finite() && (20_000.0..=100_000.0).contains(&n) {
        return Some(n.floor() as i64 - 25_569);
    }
    None
}

/// Seconds since 1970-01-01 00:00 UTC now (0 if the clock is before that).
pub fn unix_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Today as days since 1970-01-01.
fn today() -> i64 {
    unix_secs().div_euclid(86_400)
}

/// Today's date as (year, month, day).
pub fn today_ymd() -> (i64, i64, i64) {
    civil_from_days(today())
}

fn month_name(m: i64) -> &'static str {
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][(m - 1).clamp(0, 11) as usize]
}

// ---------------------------------------------------------------- helpers

fn cell(row: &[String], col: Option<usize>) -> &str {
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

fn box_shape(id: u64, text: &str, at: eframe::egui::Pos2, size: Vec2, fill: Color32) -> Shape {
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

const PALETTE: [(u8, u8, u8); 8] = [(0x2B, 0x7C, 0xE0), (0x2E, 0x9B, 0x4F), (0xF0, 0x8C, 0x00), (0x7B, 0x3F, 0xC4), (0xD9, 0x3B, 0x3B), (0x17, 0xA2, 0xB8), (0xB0, 0x7D, 0x2B), (0x6C, 0x75, 0x7D)];

fn colour_for(key: &str, seen: &mut Vec<String>) -> Color32 {
    let i = seen.iter().position(|k| k == key).unwrap_or_else(|| {
        seen.push(key.to_string());
        seen.len() - 1
    });
    let (r, g, b) = PALETTE[i % PALETTE.len()];
    Color32::from_rgb(r, g, b)
}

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
        let fill = if cols[3].is_some() && !dept.is_empty() { colour_for(dept, &mut seen) } else { Color32::from_rgb(0x2B, 0x7C, 0xE0) };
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

// ---------------------------------------------------------------- directory (Active Directory export)

/// The parts of a distinguished name such as `CN=Smith\, Ann,OU=Sales,DC=corp,DC=local` (a comma written `\,` stays inside its part).
fn dn_parts(dn: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut chars = dn.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                cur.push(c);
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            ',' => parts.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    parts.push(cur);
    parts.into_iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
}

/// "CN=Smith\, Ann" -> ("CN", "Smith, Ann").
fn rdn(part: &str) -> (String, String) {
    let (a, v) = part.split_once('=').unwrap_or(("", part));
    (a.trim().to_uppercase(), v.trim().replace("\\,", ",").replace("\\\\", "\\"))
}

/// What an object is called when the export does not say: the first part of its name tells (OU, a container, a domain).
fn class_of_rdn(attr: &str) -> &'static str {
    match attr {
        "OU" => "OU",
        "DC" => "domain",
        _ => "object",
    }
}

/// An org chart page of a directory export: a box per object under the one it sits in, the domain at the top. `cols`: distinguished name, type
/// (user, group, computer, organizationalUnit...), display name. Anything an object sits in that the export left out (the domain, a parent OU) is added.
pub fn directory_chart(doc: &mut Document, rows: &[Vec<String>], cols: [Option<usize>; 6], source: &str) -> Result<Page, String> {
    let Some(dn_col) = cols[0] else { return Err("Choose the column that holds each object's distinguished name (like CN=Ann,OU=Sales,DC=corp,DC=local)".into()) };
    // (id = its lower-case DN, name, type, parent id)
    let mut objects: Vec<(String, String, String, String)> = Vec::new();
    let mut known: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut add = |objects: &mut Vec<(String, String, String, String)>, parts: &[String], name: Option<String>, class: Option<String>| {
        let id = parts.join(",").to_lowercase();
        if parts.is_empty() || !known.insert(id.clone()) || objects.len() >= MAX_ROWS {
            return;
        }
        let (attr, value) = rdn(&parts[0]);
        // The domain at the top is shown as corp.local rather than DC=corp.
        let domain = parts.iter().all(|p| rdn(p).0 == "DC");
        let shown = if domain { parts.iter().map(|p| rdn(p).1).collect::<Vec<_>>().join(".") } else { name.filter(|n| !n.is_empty()).unwrap_or(value) };
        let kind = class.filter(|c| !c.is_empty()).map(|c| if c.eq_ignore_ascii_case("organizationalUnit") { "OU".to_string() } else { c }).unwrap_or_else(|| (if domain { "domain" } else { class_of_rdn(&attr) }).to_string());
        let parent = if parts.len() > 1 { parts[1..].join(",").to_lowercase() } else { String::new() };
        objects.push((id, shown, kind, parent));
    };
    let mut parsed: Vec<(Vec<String>, Option<String>, Option<String>)> = Vec::new();
    for r in rows.iter().take(MAX_ROWS) {
        let dn = cell(r, Some(dn_col));
        if dn.is_empty() {
            continue;
        }
        let parts = dn_parts(dn);
        if parts.is_empty() {
            continue;
        }
        parsed.push((parts, cols[2].map(|c| cell(r, Some(c)).to_string()).filter(|s| !s.is_empty()), cols[1].map(|c| cell(r, Some(c)).to_string()).filter(|s| !s.is_empty())));
    }
    if parsed.is_empty() {
        return Err("The table has no distinguished names (the column is empty)".into());
    }
    // The objects in the export first, then whatever they sit in that the export did not list.
    for (parts, name, class) in &parsed {
        add(&mut objects, parts, name.clone(), class.clone());
    }
    for (parts, _, _) in &parsed {
        for k in 1..parts.len() {
            add(&mut objects, &parts[k..], None, None);
        }
    }
    let table: Vec<Vec<String>> = objects.iter().map(|(id, name, kind, parent)| vec![name.clone(), parent.clone(), kind.clone(), kind.clone(), id.clone()]).collect();
    let mut page = org_chart(doc, &table, [Some(0), Some(1), Some(2), Some(3), Some(4), None], source)?;
    let (units, users, groups, computers) = (objects.iter().filter(|o| o.2 == "OU").count(), objects.iter().filter(|o| o.2.eq_ignore_ascii_case("user")).count(), objects.iter().filter(|o| o.2.eq_ignore_ascii_case("group")).count(), objects.iter().filter(|o| o.2.eq_ignore_ascii_case("computer")).count());
    page.name = format!("Directory ({source})");
    if let Some(g) = page.generated.as_mut() {
        g.kind = "directory".into();
    }
    if let Some(b) = page.shapes.last_mut() {
        b.text = format!("Generated directory diagram from {source} \u{2014} {} objects ({units} OUs, {users} users, {groups} groups, {computers} computers). Colour is the type. Run the wizard again to refresh; changes made on this page are replaced.", objects.len());
    }
    Ok(page)
}

// ---------------------------------------------------------------- timeline

/// A timeline page: events as markers on one line, in date order, with their names on stems above and below. `cols`: event, date,
/// details, group (events of one group share a colour).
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
        let colour = if group.is_empty() { Color32::from_rgb(0x2B, 0x7C, 0xE0) } else { colour_for(group, &mut seen) };
        // Alternate above and below, on three levels, taking the first slot on that side that is not crowded.
        let side = i % 2;
        let level = (0..3).find(|l| x - last_x[side * 3 + l] > 150.0).unwrap_or((i / 2) % 3);
        last_x[side * 3 + level] = x;
        let reach = 60.0 + level as f32 * 62.0;
        let dir = if side == 0 { -1.0 } else { 1.0 };
        let mut stem = Shape::new(doc.alloc_id(), ShapeKind::Rectangle, pos2(x, axis_y + dir * reach / 2.0));
        stem.size = vec2(2.0, reach);
        stem.text.clear();
        stem.style.fill = colour;
        stem.style.no_line = true;
        shapes.push(stem);
        let (y, m, dd) = civil_from_days(*d);
        let date = format!("{y:04}-{m:02}-{dd:02}");
        let mut label = box_shape(doc.alloc_id(), &if details.is_empty() { format!("{name}\n{date}") } else { format!("{name}\n{date}\n{details}") }, pos2(x, axis_y + dir * (reach + 26.0)), vec2(140.0, if details.is_empty() { 44.0 } else { 58.0 }), Color32::from_rgba_unmultiplied(colour.r(), colour.g(), colour.b(), 40));
        label.style.text_color = Color32::from_gray(25);
        label.style.line = colour;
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
        dot.style.fill = colour;
        dot.style.line = Color32::WHITE;
        dot.style.line_width = 2.0;
        shapes.push(dot);
    }
    let note = if skipped > 0 { format!(" {skipped} row(s) without a usable date were left out.") } else { String::new() };
    shapes.push(banner(doc.alloc_id(), &format!("Generated timeline from {source} \u{2014} {n} events.{note} Run the wizard again to refresh; changes made on this page are replaced.")));
    let width = left + length + 160.0;
    Ok(finish_page(format!("Timeline ({source})"), "timeline", source, shapes, Vec::new(), vec2(width, axis_y + 340.0)))
}

// ---------------------------------------------------------------- Gantt chart

/// A Gantt chart page. `cols`: task, start, end, days, owner, done.
#[cfg(test)] // the program itself always goes through `gantt_with`
pub fn gantt(doc: &mut Document, rows: &[Vec<String>], cols: [Option<usize>; 6], source: &str) -> Result<Page, String> {
    gantt_with(doc, rows, cols, None, source)
}

/// Longest chain of dependent tasks by their lengths in days (the critical path): the task numbers in order, and its length.
/// `after[i]` lists the tasks task `i` waits for. Dependencies that would make a loop are ignored.
pub fn critical_path(days: &[i64], after: &[Vec<usize>]) -> (Vec<usize>, i64) {
    let n = days.len();
    // Visit tasks so that every one comes after what it waits for (a depth-first walk that skips loops).
    let mut order: Vec<usize> = Vec::new();
    let mut state = vec![0u8; n];
    fn visit(i: usize, after: &[Vec<usize>], state: &mut [u8], order: &mut Vec<usize>) {
        if state[i] != 0 {
            return;
        }
        state[i] = 1;
        for &p in &after[i] {
            if p < state.len() && state[p] != 1 {
                visit(p, after, state, order);
            }
        }
        state[i] = 2;
        order.push(i);
    }
    for i in 0..n {
        visit(i, after, &mut state, &mut order);
    }
    let pos: Vec<usize> = {
        let mut p = vec![0; n];
        for (k, &i) in order.iter().enumerate() {
            p[i] = k;
        }
        p
    };
    let mut finish = vec![0i64; n];
    let mut via: Vec<Option<usize>> = vec![None; n];
    for &i in &order {
        let best = after[i].iter().copied().filter(|&p| p < n && pos[p] < pos[i]).max_by_key(|&p| finish[p]);
        finish[i] = days[i].max(1) + best.map_or(0, |p| finish[p]);
        via[i] = best;
    }
    let Some(end) = (0..n).max_by_key(|&i| finish[i]) else { return (Vec::new(), 0) };
    let mut chain = vec![end];
    while let Some(p) = via[*chain.last().unwrap_or(&end)] {
        chain.push(p);
        if chain.len() > n {
            break;
        }
    }
    chain.reverse();
    (chain, finish[end])
}

/// A Gantt chart page with an optional "depends on" column (task names, separated by ; or ,): each dependency is an arrow from
/// the task that comes first to the one that waits, and the longest chain of dependent tasks is drawn in red.
pub fn gantt_with(doc: &mut Document, rows: &[Vec<String>], cols: [Option<usize>; 6], depends: Option<usize>, source: &str) -> Result<Page, String> {
    let Some(task_col) = cols[0] else { return Err("Choose the column that holds each task's name".into()) };
    let Some(start_col) = cols[1] else { return Err("Choose the column that holds each task's start date".into()) };
    if cols[2].is_none() && cols[3].is_none() {
        return Err("Choose the column that holds the end date, or the one that holds the number of days".into());
    }
    struct Task {
        name: String,
        start: i64,
        end: i64,
        owner: String,
        done: f32,
        waits_for: Vec<String>,
    }
    let mut tasks: Vec<Task> = Vec::new();
    let mut skipped = 0;
    for r in rows.iter().filter(|r| !cell(r, Some(task_col)).is_empty()).take(MAX_ROWS) {
        let Some(start) = parse_date(cell(r, Some(start_col))) else {
            skipped += 1;
            continue;
        };
        let end = parse_date(cell(r, cols[2])).or_else(|| cell(r, cols[3]).trim().parse::<f32>().ok().filter(|d| d.is_finite() && *d >= 0.0 && *d < 20_000.0).map(|d| start + (d.round() as i64 - 1).max(0)));
        let Some(end) = end else {
            skipped += 1;
            continue;
        };
        let done = cell(r, cols[5]).trim_end_matches('%').trim().parse::<f32>().ok().map(|d| if d <= 1.0 && !cell(r, cols[5]).contains('%') && d > 0.0 { d * 100.0 } else { d }).unwrap_or(0.0).clamp(0.0, 100.0);
        let waits_for = cell(r, depends).split([';', ',']).map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect();
        tasks.push(Task { name: cell(r, Some(task_col)).to_string(), start, end: end.max(start), owner: cell(r, cols[4]).to_string(), done, waits_for });
    }
    if tasks.is_empty() {
        return Err("No task has a usable start and end (dates like 2026-11-09 or 9/11/2026, or a start and a number of days)".into());
    }
    let first = tasks.iter().map(|t| t.start).min().unwrap_or(0);
    let last = tasks.iter().map(|t| t.end).max().unwrap_or(0) + 1;
    // Start on the first of the month of the earliest task.
    let (y0, m0, _) = civil_from_days(first);
    let origin = days_from_civil(y0, m0, 1);
    let span = (last - origin).max(1);
    let ppd = (1400.0 / span as f32).clamp(1.5, 40.0);
    let (label_w, top, row_h) = (230.0f32, 130.0f32, 30.0f32);
    let x_of = |day: i64| label_w + 40.0 + (day - origin) as f32 * ppd;
    let width = x_of(last) + 60.0;
    let (mut shapes, mut conns): (Vec<Shape>, Vec<Connector>) = (Vec::new(), Vec::new());
    let mut bar_ids: Vec<u64> = Vec::new();
    // Stripes under the rows.
    for i in 0..tasks.len() {
        if i % 2 == 0 {
            let mut s = Shape::new(doc.alloc_id(), ShapeKind::Rectangle, pos2((40.0 + x_of(last)) / 2.0, top + 26.0 + i as f32 * row_h + row_h / 2.0));
            s.size = vec2(x_of(last) - 40.0, row_h);
            s.text.clear();
            s.style.fill = Color32::from_rgb(0xF3, 0xF6, 0xFA);
            s.style.no_line = true;
            s.lock.pos = true;
            shapes.push(s);
        }
    }
    // Month headings.
    let (mut y, mut m) = (y0, m0);
    loop {
        let start = days_from_civil(y, m, 1);
        if start >= last {
            break;
        }
        let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
        let next = days_from_civil(ny, nm, 1);
        let (x0, x1) = (x_of(start), x_of(next.min(last)));
        let text = if x1 - x0 > 50.0 { format!("{} {y}", month_name(m)) } else { month_name(m).to_string() };
        let mut s = box_shape(doc.alloc_id(), &text, pos2((x0 + x1) / 2.0, top + 2.0), vec2((x1 - x0 - 2.0).max(4.0), 22.0), Color32::from_rgb(0x1B, 0x4F, 0x9C));
        s.style.font_size = 10.0;
        s.kind = ShapeKind::Rectangle;
        s.lock.pos = true;
        shapes.push(s);
        (y, m) = (ny, nm);
        if shapes.len() > 5000 {
            break;
        }
    }
    let mut seen: Vec<String> = Vec::new();
    for (i, t) in tasks.iter().enumerate() {
        let yc = top + 26.0 + i as f32 * row_h + row_h / 2.0;
        let mut label = Shape::new(doc.alloc_id(), ShapeKind::Text, pos2(40.0 + label_w / 2.0, yc));
        label.size = vec2(label_w - 10.0, row_h);
        label.text = t.name.clone();
        label.style.font_size = 10.5;
        label.style.align = HAlign::Left;
        label.style.text_color = Color32::from_gray(30);
        shapes.push(label);
        let fill = if t.owner.is_empty() { Color32::from_rgb(0x2B, 0x7C, 0xE0) } else { colour_for(&t.owner, &mut seen) };
        let (x0, x1) = (x_of(t.start), x_of(t.end + 1));
        let mut bar = if t.start == t.end {
            // A milestone.
            let mut d = Shape::new(doc.alloc_id(), ShapeKind::Diamond, pos2((x0 + x1) / 2.0, yc));
            d.size = vec2(16.0, 16.0);
            d.text.clear();
            d.style.fill = fill;
            d.style.line = Color32::from_rgb(fill.r() / 2, fill.g() / 2, fill.b() / 2);
            d
        } else {
            let mut b = box_shape(doc.alloc_id(), "", pos2((x0 + x1) / 2.0, yc), vec2((x1 - x0).max(4.0), row_h - 10.0), fill);
            b.kind = ShapeKind::Rectangle;
            b
        };
        let (sy, ey) = (civil_from_days(t.start), civil_from_days(t.end));
        for (l, v) in [("Task", t.name.clone()), ("Start", format!("{:04}-{:02}-{:02}", sy.0, sy.1, sy.2)), ("End", format!("{:04}-{:02}-{:02}", ey.0, ey.1, ey.2)), ("Owner", t.owner.clone()), ("Done", format!("{}%", t.done.round()))] {
            if !v.is_empty() && v != "0%" {
                bar.data.push(DataField { label: l.into(), value: v });
            }
        }
        bar_ids.push(bar.id);
        shapes.push(bar);
        // How far along: a darker part of the bar.
        if t.done > 0.0 && t.end > t.start {
            let w = (x1 - x0) * t.done / 100.0;
            let mut p = Shape::new(doc.alloc_id(), ShapeKind::Rectangle, pos2(x0 + w / 2.0, yc));
            p.size = vec2(w.max(1.0), row_h - 10.0);
            p.text.clear();
            p.style.fill = Color32::from_rgba_unmultiplied(0, 0, 0, 90);
            p.style.no_line = true;
            shapes.push(p);
        }
    }
    // Today.
    let now = today();
    if now >= origin && now <= last {
        let mut line = Shape::new(doc.alloc_id(), ShapeKind::Rectangle, pos2(x_of(now) + ppd / 2.0, top + 26.0 + tasks.len() as f32 * row_h / 2.0));
        line.size = vec2(2.0, tasks.len() as f32 * row_h + 4.0);
        line.text.clear();
        line.style.fill = Color32::from_rgb(0xD9, 0x3B, 0x3B);
        line.style.no_line = true;
        shapes.push(line);
    }
    // Dependencies: an arrow from each task to the ones waiting for it, and the longest chain in red.
    let mut after: Vec<Vec<usize>> = vec![Vec::new(); tasks.len()];
    for (i, t) in tasks.iter().enumerate() {
        for name in &t.waits_for {
            if let Some(p) = tasks.iter().position(|o| o.name.trim().eq_ignore_ascii_case(name)).filter(|p| *p != i)
                && !after[i].contains(&p)
            {
                after[i].push(p);
            }
        }
    }
    let links = after.iter().map(Vec::len).sum::<usize>();
    let mut critical_note = String::new();
    if links > 0 {
        let days: Vec<i64> = tasks.iter().map(|t| t.end - t.start + 1).collect();
        let (chain, length) = critical_path(&days, &after);
        let on_path = |a: usize, b: usize| chain.windows(2).any(|w| w[0] == a && w[1] == b);
        for (i, preds) in after.iter().enumerate() {
            for &p in preds {
                let mut c = Connector::new(doc.alloc_id(), End::Point { shape: bar_ids[p], idx: 1 }, End::Point { shape: bar_ids[i], idx: 3 }, Routing::RightAngle);
                let critical = on_path(p, i);
                c.style.line = if critical { Color32::from_rgb(0xD9, 0x3B, 0x3B) } else { Color32::from_gray(110) };
                c.style.line_width = if critical { 2.2 } else { 1.0 };
                c.rounded = true;
                conns.push(c);
            }
        }
        for &i in &chain {
            if let Some(s) = shapes.iter_mut().find(|s| s.id == bar_ids[i]) {
                s.style.line = Color32::from_rgb(0xD9, 0x3B, 0x3B);
                s.style.line_width = 2.5;
                s.data.push(DataField { label: "Critical path".into(), value: "yes".into() });
            }
        }
        critical_note = format!(" {links} dependenc{}; the critical path (red) is {} task{} and {length} day{} long.", if links == 1 { "y" } else { "ies" }, chain.len(), if chain.len() == 1 { "" } else { "s" }, if length == 1 { "" } else { "s" });
    }
    let note = if skipped > 0 { format!(" {skipped} row(s) without a usable date were left out.") } else { String::new() };
    let note = format!("{note}{critical_note}");
    shapes.push(banner(doc.alloc_id(), &format!("Generated Gantt chart from {source} \u{2014} {} tasks.{note} The red line is today. Run the wizard again to refresh; changes made on this page are replaced.", tasks.len())));
    let height = top + 26.0 + tasks.len() as f32 * row_h + 80.0;
    Ok(finish_page(format!("Gantt ({source})"), "gantt", source, shapes, conns, vec2(width, height)))
}

// ---------------------------------------------------------------- the window and the command

impl App {
    pub fn open_wizard(&mut self, kind: Kind) {
        self.wizard = WizardState { open: Some(kind), ..Default::default() };
    }

    fn wizard_load(&mut self, path: std::path::PathBuf, table: &str) {
        let tables = if crate::sqlite::looks_like_sqlite(&path) { crate::sqlite::tables(&path).unwrap_or_default() } else { Vec::new() };
        let table = if table.is_empty() { tables.first().cloned().unwrap_or_default() } else { table.to_string() };
        match crate::datalink::read_table_in(&path, &table) {
            Ok((h, r)) => {
                let w = &mut self.wizard;
                let v: Vec<Option<usize>> = match w.open {
                    Some(Kind::Timeline) => vec![guess(&h, &["event", "milestone", "name", "title"]), guess(&h, &["date", "when", "start", "day"]), guess(&h, &["detail", "description", "note"]), guess(&h, &["group", "category", "type", "team"])],
                    Some(Kind::Gantt) => vec![guess(&h, &["task", "activity", "name"]), guess(&h, &["start"]), guess(&h, &["end", "finish", "due"]), guess(&h, &["duration", "days"]), guess(&h, &["owner", "assigned", "resource"]), guess(&h, &["done", "progress", "complete"])],
                    Some(Kind::Directory) => vec![guess(&h, &["distinguishedname", "distinguished name", "dn"]), guess(&h, &["objectclass", "object class", "class", "type"]), guess(&h, &["displayname", "display name", "name", "samaccountname", "cn"])],
                    _ => vec![
                        guess(&h, &["name", "employee", "person"]),
                        guess(&h, &["manager", "boss", "reports to", "supervisor"]),
                        guess(&h, &["title", "role", "position"]),
                        guess(&h, &["department", "team", "unit"]),
                        h.iter().position(|c| matches!(c.trim().to_lowercase().as_str(), "id" | "employee id" | "emp id" | "employee_id" | "empid")),
                    ],
                };
                w.depends = if w.open == Some(Kind::Gantt) { guess(&h, &["depends", "predecessor", "after", "waits"]) } else { None };
                w.cols = [None; 6];
                for (i, c) in v.into_iter().enumerate() {
                    w.cols[i] = c;
                }
                w.path = path.display().to_string();
                w.tables = tables;
                w.table = table;
                w.headers = h;
                w.rows = r;
                w.message.clear();
            }
            Err(e) => self.wizard.message = format!("Couldn't read the file: {e}"),
        }
    }

    /// Build the chart from the table in the window.
    pub fn run_wizard(&mut self) {
        let Some(kind) = self.wizard.open else { return };
        let source = std::path::Path::new(&self.wizard.path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "table".into());
        let (rows, cols) = (self.wizard.rows.clone(), self.wizard.cols);
        let mut scratch = self.doc.clone();
        let made = match kind {
            Kind::Org => org_chart(&mut scratch, &rows, cols, &source),
            Kind::Gantt => gantt_with(&mut scratch, &rows, cols, self.wizard.depends, &source),
            Kind::Timeline => timeline(&mut scratch, &rows, cols, &source),
            Kind::Directory => directory_chart(&mut scratch, &rows, cols, &source),
        };
        let page = match made {
            Ok(p) => p,
            Err(e) => {
                self.wizard.message = e;
                return;
            }
        };
        self.checkpoint();
        self.doc.next_id = scratch.next_id;
        let gen_kind = page.generated.as_ref().map(|g| g.kind.clone()).unwrap_or_default();
        self.doc.pages.retain(|p| !p.generated.as_ref().is_some_and(|g| g.kind == gen_kind && g.source == source));
        let mut name = page.name.clone();
        let mut k = 2;
        while self.doc.pages.iter().any(|q| q.name == name) {
            name = format!("{} {k}", page.name);
            k += 1;
        }
        self.doc.pages.push(Page { name, ..page });
        let idx = self.doc.pages.len() - 1;
        self.page = self.page.min(idx.saturating_sub(1));
        self.switch_page(idx);
        self.need_fit = true;
        self.status = format!("{} built from the table", match kind { Kind::Org => "Org chart", Kind::Gantt => "Gantt chart", Kind::Timeline => "Timeline", Kind::Directory => "Directory diagram" });
        self.wizard.open = None;
    }

    pub fn wizard_window(&mut self, ctx: &egui::Context) {
        let Some(kind) = self.wizard.open else { return };
        let mut open = true;
        let (mut pick, mut go, mut retable) = (false, false, false);
        let title = match kind { Kind::Org => "Org Chart from a Table", Kind::Gantt => "Gantt Chart from a Table", Kind::Timeline => "Timeline from a Table", Kind::Directory => "Active Directory Diagram from a Table" };
        crate::app::window(title).open(&mut open).resizable(false).pivot(Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(match kind { Kind::Directory => "An Active Directory export (for example Get-ADObject or Get-ADUser | Export-Csv) with a distinguished name per row, like CN=Ann,OU=Sales,DC=corp,DC=local. The domain and its OUs become boxes with what sits in each below them; the type column colours them.", Kind::Org => "A table with a row per person: their name and their boss's name (or id), and optionally title and department.", Kind::Gantt => "A table with a row per task: name, start date, and an end date or a number of days; optionally owner and % done. A Microsoft Project file saved as XML (Save As > XML Format) works too.", Kind::Timeline => "A table with a row per event: its name and its date; optionally some details and a group (one colour per group)." }).size(11.0).color(Color32::from_gray(110)));
            ui.horizontal(|ui| {
                if ui.button("Choose a file...").on_hover_text("CSV, Excel or a SQLite database file").clicked() {
                    pick = true;
                }
                ui.label(std::path::Path::new(&self.wizard.path).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_else(|| "no file chosen".into()));
            });
            if self.wizard.tables.len() > 1 {
                let before = self.wizard.table.clone();
                egui::ComboBox::from_id_salt("wiztable").selected_text(self.wizard.table.clone()).show_ui(ui, |ui| {
                    for t in self.wizard.tables.clone() {
                        ui.selectable_value(&mut self.wizard.table, t.clone(), t);
                    }
                });
                retable = self.wizard.table != before;
            }
            if !self.wizard.headers.is_empty() {
                let names: &[&str] = match kind { Kind::Directory => &["Distinguished name", "Type (user, group, computer, OU)", "Display name (optional)"], Kind::Org => &["Name", "Boss", "Title", "Department", "Id of each person"], Kind::Gantt => &["Task", "Start date", "End date", "Days (instead of end)", "Owner", "% done"], Kind::Timeline => &["Event", "Date", "Details", "Group"] };
                let headers = self.wizard.headers.clone();
                egui::Grid::new("wizcols").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                    for (i, label) in names.iter().enumerate() {
                        ui.label(*label);
                        let shown = self.wizard.cols[i].and_then(|c| headers.get(c).cloned()).unwrap_or_else(|| "(none)".into());
                        egui::ComboBox::from_id_salt(("wizcol", i)).selected_text(shown).show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.wizard.cols[i], None, "(none)");
                            for (c, h) in headers.iter().enumerate() {
                                ui.selectable_value(&mut self.wizard.cols[i], Some(c), h);
                            }
                        });
                        ui.end_row();
                    }
                });
                if kind == Kind::Gantt {
                    ui.horizontal(|ui| {
                        ui.label("Depends on");
                        let shown = self.wizard.depends.and_then(|c| headers.get(c).cloned()).unwrap_or_else(|| "(none)".into());
                        egui::ComboBox::from_id_salt("wizdepends").selected_text(shown).show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.wizard.depends, None, "(none)");
                            for (c, h) in headers.iter().enumerate() {
                                ui.selectable_value(&mut self.wizard.depends, Some(c), h);
                            }
                        });
                    });
                    ui.label(RichText::new("Names of the tasks that must finish first, separated by ; or ,").size(10.5).color(Color32::from_gray(120)));
                }
                ui.label(RichText::new(format!("{} rows", self.wizard.rows.len())).size(11.0).color(Color32::from_gray(110)));
                if ui.add(crate::app::primary_button("Build the chart")).clicked() {
                    go = true;
                }
            }
            if !self.wizard.message.is_empty() {
                ui.label(RichText::new(&self.wizard.message).size(11.0).color(Color32::from_rgb(0xC6, 0x28, 0x28)));
            }
        });
        if pick
            && let Some(p) = rfd::FileDialog::new().set_title("Choose the table").add_filter("Table or Project XML", &["csv", "xlsx", "xml", "sqlite", "sqlite3", "db", "db3"]).pick_file() {
                self.wizard_load(p, "");
            }
        if retable {
            let (p, t) = (std::path::PathBuf::from(self.wizard.path.clone()), self.wizard.table.clone());
            self.wizard_load(p, &t);
        }
        if go {
            self.run_wizard();
        }
        if !open {
            self.wizard.open = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(rows: &[&[&str]]) -> Vec<Vec<String>> {
        rows.iter().map(|r| r.iter().map(|c| c.to_string()).collect()).collect()
    }

    #[test]
    fn the_critical_path_is_the_longest_chain_and_loops_are_ignored() {
        // 0 (3 days) -> 1 (2) -> 3 (4); 0 -> 2 (10) -> 3: the way through task 2 is longest.
        let after = vec![vec![], vec![0], vec![0], vec![1, 2]];
        assert_eq!(critical_path(&[3, 2, 10, 4], &after), (vec![0, 2, 3], 17));
        // No dependencies: the single longest task.
        assert_eq!(critical_path(&[3, 9, 4], &[vec![], vec![], vec![]]), (vec![1], 9));
        // A loop (0 waits for 1, 1 waits for 0) does not hang or panic.
        let (chain, len) = critical_path(&[2, 3], &[vec![1], vec![0]]);
        assert!(!chain.is_empty() && len >= 3);
        // A nonsense reference is skipped.
        assert_eq!(critical_path(&[2], &[vec![7]]).0, vec![0]);
        assert_eq!(critical_path(&[], &[]), (Vec::new(), 0));
    }

    #[test]
    fn a_gantt_with_dependencies_draws_arrows_and_marks_the_critical_path_red() {
        let rows = table(&[
            &["Design", "2026-03-01", "2026-03-05", "Design"],
            &["Build", "2026-03-06", "2026-03-20", "Design"],
            &["Docs", "2026-03-06", "2026-03-08", "design"],
            &["Ship", "2026-03-21", "2026-03-22", "Build; Docs"],
            &["Party", "2026-03-23", "2026-03-23", "Nobody"],
        ]);
        let mut doc = Document::blank();
        let page = gantt_with(&mut doc, &rows, [Some(0), Some(1), Some(2), None, None, None], Some(3), "plan").unwrap();
        assert_eq!(page.connectors.len(), 4, "Design>Build, Design>Docs, Build>Ship, Docs>Ship; a name that matches nothing is skipped");
        let red = |c: &Connector| c.style.line == Color32::from_rgb(0xD9, 0x3B, 0x3B);
        assert_eq!(page.connectors.iter().filter(|c| red(c)).count(), 2, "Design>Build>Ship is the longest chain");
        let critical: Vec<&str> = page.shapes.iter().filter(|s| s.data.iter().any(|d| d.label == "Critical path")).map(|s| s.data[0].value.as_str()).collect();
        assert_eq!(critical, ["Design", "Build", "Ship"]);
        // Each arrow runs from the right side of the earlier bar to the left side of the later one.
        for c in &page.connectors {
            let (End::Point { shape: a, idx: 1 }, End::Point { shape: b, idx: 3 }) = (c.from, c.to) else { panic!("{c:?}") };
            let (a, b) = (page.shapes.iter().find(|s| s.id == a).unwrap(), page.shapes.iter().find(|s| s.id == b).unwrap());
            assert!(a.bounds().max.x <= b.bounds().min.x + 1.0, "the earlier task ends before the later one starts");
        }
        assert!(page.shapes.iter().any(|s| s.text.contains("critical path (red) is 3 tasks and 22 days")), "{:?}", page.shapes.iter().map(|s| &s.text).filter(|t| t.contains("Generated")).collect::<Vec<_>>());
        // Without the column nothing changes.
        let plain = gantt_with(&mut doc, &rows, [Some(0), Some(1), Some(2), None, None, None], None, "plan").unwrap();
        assert!(plain.connectors.is_empty());
    }

    #[test]
    fn a_timeline_puts_events_in_date_order_with_room_for_every_label() {
        let rows = table(&[
            &["Kick-off", "2026-03-01", "All hands", "Project"],
            &["Beta", "2026-06-15", "", "Release"],
            &["Design done", "2026-03-20", "", "Project"],
            &["No date", "soon", "", ""],
            &["Launch", "2026-09-01", "Press day", "Release"],
            &["Same week", "2026-03-02", "", "Project"],
            &["Same week too", "2026-03-02", "", "Project"],
        ]);
        let mut doc = Document::blank();
        let page = timeline(&mut doc, &rows, [Some(0), Some(1), Some(2), Some(3), None, None], "plan").unwrap();
        let labels: Vec<&Shape> = page.shapes.iter().filter(|s| s.data.iter().any(|d| d.label == "Event")).collect();
        assert_eq!(labels.len(), 6, "the row without a date is left out");
        let order: Vec<&str> = labels.iter().map(|s| s.data[0].value.as_str()).collect();
        assert_eq!(&order[..2], ["Kick-off", "Same week"], "earliest first: {order:?}");
        assert_eq!(*order.last().unwrap(), "Launch");
        // Dates are in proportion: the beta is about 3/4 of the way... between kick-off and launch.
        let x = |name: &str| labels.iter().find(|s| s.data[0].value == name).unwrap().center.x;
        let share = (x("Beta") - x("Kick-off")) / (x("Launch") - x("Kick-off"));
        assert!((share - 106.0 / 184.0).abs() < 0.01, "{share}");
        // No two labels overlap.
        for (i, a) in labels.iter().enumerate() {
            for b in &labels[i + 1..] {
                assert!(!a.bounds().intersects(b.bounds()), "{} overlaps {}", a.data[0].value, b.data[0].value);
            }
        }
        // Events of one group share a colour; an unusable table is explained.
        let fill = |name: &str| labels.iter().find(|s| s.data[0].value == name).unwrap().style.fill;
        assert_eq!(fill("Kick-off"), fill("Design done"));
        assert_ne!(fill("Kick-off"), fill("Beta"));
        assert!(timeline(&mut doc, &table(&[&["a", "never"]]), [Some(0), Some(1), None, None, None, None], "x").is_err());
        assert!(timeline(&mut doc, &rows, [None; 6], "x").is_err());
        // Events all on one day are spread out instead of piled up.
        let same = table(&[&["a", "2026-01-01"], &["b", "2026-01-01"], &["c", "2026-01-01"]]);
        let p = timeline(&mut doc, &same, [Some(0), Some(1), None, None, None, None], "x").unwrap();
        let xs: Vec<f32> = p.shapes.iter().filter(|s| s.data.iter().any(|d| d.label == "Event")).map(|s| s.center.x).collect();
        assert!(xs[0] < xs[1] && xs[1] < xs[2]);
    }

    #[test]
    fn today_is_one_date_everywhere() {
        let (y, m, d) = today_ymd();
        assert!((2026..2200).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d));
        assert_eq!(crate::findlayers::today(), format!("{y:04}-{m:02}-{d:02}"), "the header date and the calendar agree");
        assert_eq!(days_from_civil(y, m, d), today());
        assert!(unix_secs() > 1_700_000_000);
    }

    #[test]
    fn dates_in_many_spellings_and_back() {
        let d = |y, m, dd| days_from_civil(y, m, dd);
        assert_eq!(parse_date("2026-11-09"), Some(d(2026, 11, 9)));
        assert_eq!(parse_date("9/11/2026"), Some(d(2026, 11, 9)), "day first");
        assert_eq!(parse_date("11/13/2026"), Some(d(2026, 11, 13)), "13 can't be a month");
        assert_eq!(parse_date("13.11.2026"), Some(d(2026, 11, 13)));
        assert_eq!(parse_date("9 Nov 2026"), Some(d(2026, 11, 9)));
        assert_eq!(parse_date("November 9, 2026"), Some(d(2026, 11, 9)));
        assert_eq!(parse_date("2026-11-09 08:30"), Some(d(2026, 11, 9)));
        assert_eq!(parse_date("46335"), Some(d(2026, 11, 9)), "an Excel date number");
        for bad in ["", "soon", "2026-13-01", "2026-02-30", "31/04/2026", "1899-01-01"] {
            assert_eq!(parse_date(bad), None, "{bad}");
        }
        assert_eq!(civil_from_days(d(2024, 2, 29)), (2024, 2, 29));
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(parse_date("2024-02-29"), Some(d(2024, 2, 29)), "a leap day");
    }

    #[test]
    fn an_org_chart_is_a_tree_of_people_with_titles_and_department_colours() {
        let rows = table(&[
            &["Ann", "", "CEO", "Exec"],
            &["Bob", "Ann", "CTO", "Tech"],
            &["Cy", "Ann", "CFO", "Money"],
            &["Di", "Bob", "Engineer", "Tech"],
            &["Ed", "bob", "Engineer", "Tech"],
            &["Flo", "Nobody", "Contractor", ""],
            &["", "", "", ""],
        ]);
        let mut doc = Document::blank();
        let page = org_chart(&mut doc, &rows, [Some(0), Some(1), Some(2), Some(3), None, None], "staff").unwrap();
        let by = |n: &str| page.shapes.iter().find(|s| s.text.starts_with(&format!("{n}\n")) || s.text == n).unwrap();
        assert_eq!(page.generated.as_ref().map(|g| g.kind.as_str()), Some("org"));
        assert_eq!(page.connectors.len(), 4, "Ann>Bob, Ann>Cy, Bob>Di, Bob>Ed; Flo's boss isn't known");
        assert!(by("Ann").center.y < by("Bob").center.y && by("Bob").center.y < by("Di").center.y);
        assert!((by("Bob").center.y - by("Cy").center.y).abs() < 0.1);
        assert!(by("Di").center.x < by("Ed").center.x);
        assert!(((by("Bob").center.x + by("Cy").center.x) / 2.0 - by("Ann").center.x).abs() < 0.1, "a boss sits over their team");
        assert_eq!(by("Bob").style.fill, by("Di").style.fill, "same department, same colour");
        assert_ne!(by("Bob").style.fill, by("Cy").style.fill);
        assert!(by("Bob").text.contains("CTO") && by("Bob").data.iter().any(|d| d.label == "Department" && d.value == "Tech"));
        assert!(page.shapes.iter().any(|s| s.text.contains("1 person(s) name a boss who isn't in the table")), "said so on the page");
        // With an id column, the boss column holds ids.
        let rows = table(&[&["Ann", "", "1"], &["Bob", "1", "2"], &["Cy", "2", "3"]]);
        let p = org_chart(&mut doc, &rows, [Some(0), Some(1), None, None, Some(2), None], "ids").unwrap();
        assert_eq!(p.connectors.len(), 2);
        // Missing choices and empty tables are explained.
        assert!(org_chart(&mut doc, &rows, [None; 6], "x").err().is_some_and(|e| e.contains("name")));
        assert!(org_chart(&mut doc, &rows, [Some(0), None, None, None, None, None], "x").err().is_some_and(|e| e.contains("boss")));
        assert!(org_chart(&mut doc, &[], [Some(0), Some(1), None, None, None, None], "x").is_err());
        // A person who is their own boss, or a loop of bosses, doesn't hang it.
        let rows = table(&[&["A", "B"], &["B", "A"], &["C", "C"]]);
        assert!(org_chart(&mut doc, &rows, [Some(0), Some(1), None, None, None, None], "loop").is_ok());
    }

    #[test]
    fn a_gantt_chart_puts_tasks_on_a_month_scale_with_milestones_and_progress() {
        let rows = table(&[
            &["Design", "2026-11-02", "2026-11-13", "", "Ann", "50"],
            &["Build", "2026-11-16", "", "20", "Bob", "0%"],
            &["Launch", "2026-12-10", "2026-12-10", "", "Ann", ""],
            &["Broken", "someday", "2026-12-12", "", "", ""],
        ]);
        let mut doc = Document::blank();
        let page = gantt(&mut doc, &rows, [Some(0), Some(1), Some(2), Some(3), Some(4), Some(5)], "plan").unwrap();
        assert_eq!(page.generated.as_ref().map(|g| g.kind.as_str()), Some("gantt"));
        let label = |n: &str| page.shapes.iter().find(|s| s.kind == ShapeKind::Text && s.text == n).unwrap();
        assert!(label("Design").center.y < label("Build").center.y && label("Build").center.y < label("Launch").center.y);
        assert!(page.shapes.iter().all(|s| s.text != "Broken"), "the row with no usable date is left out");
        assert!(page.shapes.iter().any(|s| s.text.contains("1 row(s) without a usable date")));
        let bars: Vec<&Shape> = page.shapes.iter().filter(|s| s.data.iter().any(|d| d.label == "Task")).collect();
        assert_eq!(bars.len(), 3);
        let bar = |n: &str| *bars.iter().find(|s| s.data.iter().any(|d| d.label == "Task" && d.value == n)).unwrap();
        // Widths follow the days: Design is 12 days, Build 20 days.
        assert!(bar("Build").size.x > bar("Design").size.x * 1.5 && bar("Build").center.x > bar("Design").center.x);
        assert_eq!(bar("Launch").kind, ShapeKind::Diamond, "a task of one day is a milestone");
        assert_eq!(bar("Design").style.fill, bar("Launch").style.fill, "same owner, same colour");
        assert!(page.shapes.iter().any(|s| s.text == "Nov 2026") && page.shapes.iter().any(|s| s.text == "Dec 2026"), "month headings");
        // 50% done draws a darker half over the Design bar.
        assert!(page.shapes.iter().any(|s| s.style.fill == Color32::from_rgba_unmultiplied(0, 0, 0, 90) && (s.size.x - bar("Design").size.x / 2.0).abs() < 1.0));
        // Missing choices are explained.
        assert!(gantt(&mut doc, &rows, [Some(0), None, None, None, None, None], "x").err().is_some_and(|e| e.contains("start")));
        assert!(gantt(&mut doc, &rows, [Some(0), Some(1), None, None, None, None], "x").err().is_some_and(|e| e.contains("end date")));
        assert!(gantt(&mut doc, &table(&[&["T", "never", "never"]]), [Some(0), Some(1), Some(2), None, None, None], "x").is_err());
    }

    #[test]
    fn the_window_loads_a_file_guesses_columns_and_builds_a_replaceable_page() {
        let dir = std::env::temp_dir();
        let path = dir.join("ds_staff.csv");
        std::fs::write(&path, "Employee,Manager,Job Title,Department\nAnn,,CEO,Exec\nBob,Ann,CTO,Tech\n").unwrap();
        let mut h = crate::ui_tests::Harness::new();
        h.app.doc = Document::blank();
        h.app.page = 0;
        h.app.open_wizard(Kind::Org);
        h.app.wizard_load(path.clone(), "");
        assert_eq!(h.app.wizard.cols[..4], [Some(0), Some(1), Some(2), Some(3)], "guessed from the headers");
        h.frame();
        h.app.run_wizard();
        assert_eq!(h.app.doc.pages.len(), 2, "{}", h.app.wizard.message);
        assert!(h.app.wizard.open.is_none());
        // Again: replaced, not added.
        h.app.open_wizard(Kind::Org);
        h.app.wizard_load(path, "");
        h.app.run_wizard();
        assert_eq!(h.app.doc.pages.len(), 2);
        // Gantt from a database file made by the fixture helper: unreadable columns give a message, not a page.
        h.app.open_wizard(Kind::Gantt);
        h.app.wizard.rows = table(&[&["x"]]);
        h.app.wizard.cols = [Some(0), None, None, None, None, None];
        h.app.run_wizard();
        assert_eq!(h.app.doc.pages.len(), 2);
        assert!(!h.app.wizard.message.is_empty());
    }

    #[test]
    fn an_active_directory_export_becomes_a_tree_of_the_domain_ous_and_what_sits_in_them() {
        let rows: Vec<Vec<String>> = [
            ("OU=Sales,DC=corp,DC=local", "organizationalUnit", "Sales"),
            ("CN=Smith\\, Ann,OU=Sales,DC=corp,DC=local", "user", "Ann Smith"),
            ("CN=Sales Team,OU=Sales,DC=corp,DC=local", "group", ""),
            ("CN=PC-0042,OU=Workstations,OU=Sales,DC=corp,DC=local", "computer", ""),
            ("CN=Admin,CN=Users,DC=corp,DC=local", "user", ""),
        ]
        .iter()
        .map(|(a, b, c)| vec![a.to_string(), b.to_string(), c.to_string()])
        .collect();
        let mut doc = Document::blank();
        let page = directory_chart(&mut doc, &rows, [Some(0), Some(1), Some(2), None, None, None], "ad").unwrap();
        let find = |t: &str| page.shapes.iter().find(|s| s.text.starts_with(t)).unwrap_or_else(|| panic!("no {t}: {:?}", page.shapes.iter().map(|s| &s.text).collect::<Vec<_>>()));
        // The domain (not in the export) and the OU between the computer and Sales are added.
        let domain = find("corp.local");
        let sales = find("Sales\nOU");
        let ws = find("Workstations");
        let ann = find("Ann Smith");
        let parent_of = |child: u64| page.connectors.iter().find(|c| c.to.glued_shape() == Some(child)).and_then(|c| c.from.glued_shape());
        assert_eq!(parent_of(sales.id), Some(domain.id));
        assert_eq!(parent_of(ann.id), Some(sales.id), "a user sits under its OU (and the escaped comma stays in the name)");
        assert_eq!(parent_of(ws.id), Some(sales.id));
        assert_eq!(parent_of(find("PC-0042").id), Some(ws.id));
        assert_eq!(parent_of(find("Users").id), Some(domain.id), "a container the export left out is added under the domain");
        assert_eq!(page.generated.as_ref().map(|g| g.kind.as_str()), Some("directory"));
        assert!(page.shapes.last().unwrap().text.contains("OUs") && page.name == "Directory (ad)");
        // The same type has the same colour, a different type another.
        assert_eq!(find("Ann Smith").style.fill, find("Admin").style.fill);
        assert_ne!(find("Ann Smith").style.fill, find("PC-0042").style.fill);
        // No column chosen, an empty table, odd distinguished names: messages or pages, never a panic.
        assert!(directory_chart(&mut doc, &rows, [None; 6], "ad").is_err());
        assert!(directory_chart(&mut doc, &[], [Some(0), None, None, None, None, None], "ad").is_err());
        let odd: Vec<Vec<String>> = ["=", ",,,", "CN=", "\\", "OU=a\\", "x"].iter().map(|s| vec![s.to_string()]).collect();
        let _ = directory_chart(&mut doc, &odd, [Some(0), None, None, None, None, None], "odd");
    }

    #[test]
    fn the_directory_wizard_loads_a_file_and_builds_the_page() {
        let dir = std::env::temp_dir().join("ds_ad_wizard");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("ad.csv");
        std::fs::write(&file, "DistinguishedName,ObjectClass,Name\n\"OU=Sales,DC=corp,DC=local\",organizationalUnit,Sales\n\"CN=Ann,OU=Sales,DC=corp,DC=local\",user,Ann\n").unwrap();
        let mut h = crate::ui_tests::Harness::new();
        h.app.open_wizard(Kind::Directory);
        h.app.wizard_load(file, "");
        assert_eq!(h.app.wizard.cols[0], Some(0), "the distinguished name column is found");
        for _ in 0..2 {
            h.frame();
        }
        let before = h.app.doc.pages.len();
        h.app.run_wizard();
        assert_eq!(h.app.doc.pages.len(), before + 1, "{}", h.app.wizard.message);
        assert!(h.app.cur().name.starts_with("Directory ("));
    }
}
