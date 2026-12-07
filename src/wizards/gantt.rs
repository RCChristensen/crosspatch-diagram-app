//! The Gantt chart: bars on a month scale, dependencies and the critical path.

use super::*;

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
