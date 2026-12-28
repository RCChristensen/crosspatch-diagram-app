// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! A "monkey" test: thousands of random editing steps (adding, deleting, copying, grouping, aligning, scaling, turning, joining lines, setting dependencies,
//! undo and redo...) on a drawing that uses the newest features, with a check after every step that nothing is broken (every number is a real number, no line
//! points at something that is gone) and every few steps a save to every file format and a drawing to a picture. It looks for crashes and for damage no
//! single test thought of. The random numbers are fixed, so a failure can be run again: the message names the seed and the step.

use crate::app::*;
use crate::model::*;
use eframe::egui::{Pos2, pos2, vec2};

/// A small fixed-seed random number generator (xorshift): the same seed always gives the same run.
pub(crate) struct Rng(pub u64);

impl Rng {
    pub(crate) fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub(crate) fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    pub(crate) fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (self.next() % 10_000) as f32 / 10_000.0 * (hi - lo)
    }
    pub(crate) fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}

const KINDS: [ShapeKind; 14] = [
    ShapeKind::Rectangle,
    ShapeKind::RoundedRect,
    ShapeKind::Ellipse,
    ShapeKind::Diamond,
    ShapeKind::Process,
    ShapeKind::Decision,
    ShapeKind::Database,
    ShapeKind::Server,
    ShapeKind::Switch,
    ShapeKind::Cloud,
    ShapeKind::Container,
    ShapeKind::Swimlane,
    ShapeKind::Text,
    ShapeKind::Person,
];

pub(crate) fn app() -> App {
    let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
    a.doc = Document::blank();
    a.selection.clear();
    a
}

/// Give a shape some of the newest settings at random.
fn dress(s: &mut Shape, rng: &mut Rng) {
    if rng.chance(40) {
        s.style.valign = [VAlign::Top, VAlign::Middle, VAlign::Bottom][rng.below(3)];
    }
    if rng.chance(25) {
        s.style.text_dir = [TextDir::Across, TextDir::Down, TextDir::Up][rng.below(3)];
    }
    if rng.chance(30) {
        s.style.margin = rng.below(70) as u8;
    }
    if rng.chance(30) {
        s.style.join = [LineJoin::Sharp, LineJoin::Round, LineJoin::Bevel][rng.below(3)];
    }
    if rng.chance(30) {
        s.style.fill2 = Some(eframe::egui::Color32::from_rgb(rng.below(255) as u8, 40, 200));
        s.style.fill_mid = rng.chance(50).then(|| eframe::egui::Color32::from_rgb(250, rng.below(255) as u8, 0));
    }
    if rng.chance(20) {
        s.text = format!("{}\nsecond line of words that wrap", s.text);
    }
    if rng.chance(15) {
        s.angle = [0.0, 30.0, 90.0, 180.0, 270.0][rng.below(5)];
    }
}

/// Check that nothing is broken. Returns what is wrong, if anything.
pub(crate) fn damage(a: &App) -> Option<String> {
    let page = a.cur();
    for s in &page.shapes {
        let numbers = [s.center.x, s.center.y, s.size.x, s.size.y, s.angle];
        if numbers.iter().any(|n| !n.is_finite()) {
            return Some(format!("shape {} has a number that is not a number: {numbers:?}", s.id));
        }
        if s.size.x <= 0.0 || s.size.y <= 0.0 {
            return Some(format!("shape {} has no size: {:?}", s.id, s.size));
        }
    }
    let ids: std::collections::HashSet<u64> = page.shapes.iter().map(|s| s.id).collect();
    let cids: std::collections::HashSet<u64> = page.connectors.iter().map(|c| c.id).collect();
    if ids.len() != page.shapes.len() || cids.len() != page.connectors.len() {
        return Some("two items share a number".into());
    }
    // Whatever is selected is still there.
    for sel in &a.selection {
        match sel {
            Sel::Shape(id) if !ids.contains(id) => return Some(format!("the selection holds shape {id}, which is gone")),
            Sel::Conn(id) if !cids.contains(id) => return Some(format!("the selection holds line {id}, which is gone")),
            _ => {}
        }
    }
    for c in &page.connectors {
        for e in [c.from, c.to] {
            match e {
                End::Point { shape, .. } | End::Shape { shape } | End::Edge { shape, .. } if !ids.contains(&shape) => return Some(format!("line {} is glued to shape {shape}, which is gone", c.id)),
                End::Line { conn, .. } if !cids.contains(&conn) => return Some(format!("line {} is joined to line {conn}, which is gone", c.id)),
                End::Line { conn, .. } if conn == c.id => return Some(format!("line {} is joined to itself", c.id)),
                End::Free(p) if !(p.x.is_finite() && p.y.is_finite()) => return Some(format!("line {} has a loose end that is not a number", c.id)),
                _ => {}
            }
        }
        if c.waypoints.iter().any(|w| !(w.x.is_finite() && w.y.is_finite())) {
            return Some(format!("line {} has a bend that is not a number", c.id));
        }
    }
    // Every line can be routed, and the route is made of real numbers.
    for (id, path) in page.connector_paths() {
        if path.iter().any(|p| !(p.x.is_finite() && p.y.is_finite())) {
            return Some(format!("line {id} routes through a point that is not a number"));
        }
    }
    None
}

/// Save to every format and draw the page: none may fail or panic.
pub(crate) fn export_everything(a: &App, tag: &str) -> Result<(), String> {
    let dir = std::env::temp_dir();
    let vsdx = dir.join(format!("ds_monkey_{tag}.vsdx"));
    crate::vsdx_write::write(&a.doc, &vsdx).map_err(|e| format!("vsdx: {e}"))?;
    let problems = crate::vsdx_check::validate(&vsdx);
    if !problems.is_empty() {
        return Err(format!("vsdx check: {problems:?}"));
    }
    crate::vsdx_read::read(&vsdx).map_err(|e| format!("vsdx read back: {e}"))?;
    let xml = crate::drawio_write::to_xml(&a.doc);
    roxmltree::Document::parse(&xml).map_err(|e| format!("draw.io is not well-formed: {e}"))?;
    let drawio = dir.join(format!("ds_monkey_{tag}.drawio"));
    crate::drawio_write::write(&a.doc, &drawio).map_err(|e| format!("draw.io: {e}"))?;
    let problems = crate::drawio_check::validate(&drawio);
    if !problems.is_empty() {
        return Err(format!("draw.io check: {problems:?}"));
    }
    crate::pdf::write(&a.doc, &dir.join(format!("ds_monkey_{tag}.pdf"))).map_err(|e| format!("pdf: {e}"))?;
    let svg = crate::export::page_to_svg(a.cur(), &a.doc.images);
    roxmltree::Document::parse(&svg).map_err(|e| format!("svg is not well-formed: {e}"))?;
    crate::export::render_page(a.cur(), &a.doc.images, 0.5).map_err(|e| format!("picture: {e}"))?;
    let json = serde_json::to_string(&a.doc).map_err(|e| e.to_string())?;
    serde_json::from_str::<Document>(&json).map_err(|e| format!("native file read back: {e}"))?;
    // The analyses read the drawing too.
    let _ = crate::servers::analyze(&a.doc);
    let _ = crate::servers::DepMap::build(&a.doc).startup_order();
    let _ = crate::netcheck::Net::build(&a.doc, None);
    Ok(())
}

fn some_ids(a: &App, rng: &mut Rng) -> Vec<Sel> {
    let page = a.cur();
    let mut out = Vec::new();
    for s in &page.shapes {
        if rng.chance(30) {
            out.push(Sel::Shape(s.id));
        }
    }
    for c in &page.connectors {
        if rng.chance(15) {
            out.push(Sel::Conn(c.id));
        }
    }
    out
}

pub(crate) fn step(a: &mut App, rng: &mut Rng) -> &'static str {
    let at = pos2(rng.range(50.0, 1200.0), rng.range(50.0, 800.0));
    // Copying things over and over doubles a drawing every few steps; past a few hundred shapes the run only gets slower, so thin it out instead.
    if a.cur().shapes.len() > 250 {
        a.selection = a.cur().shapes.iter().skip(40).map(|s| Sel::Shape(s.id)).collect();
        a.delete_selection();
    }
    match rng.below(45) {
        42 => {
            // Port channels: one line becomes a bundle with its oval, or several lines are bundled (a stack question, if any, is left unanswered).
            a.selection = some_ids(a, rng).into_iter().filter(|s| matches!(s, Sel::Conn(_))).collect();
            a.bundle_selected_lines();
            a.bundle_ask = None;
            "port channel"
        }
        43 => {
            // The newer look settings that only Crosspatch files keep: draw order, the box behind a line's text, slid port names.
            let ids = some_ids(a, rng);
            for s in a.cur_mut().shapes.iter_mut().filter(|s| ids.contains(&Sel::Shape(s.id))) {
                s.over_lines = rng.chance(50);
                s.bundle_at = rng.chance(50).then(|| rng.range(0.0, 1.0));
            }
            for c in a.cur_mut().connectors.iter_mut().filter(|c| ids.contains(&Sel::Conn(c.id))) {
                c.label_box = rng.below(101) as u8;
                c.start_label_at = rng.chance(50).then(|| rng.range(0.0, 1.0));
                c.end_label_at = rng.chance(50).then(|| rng.range(0.0, 1.0));
            }
            "newer look settings"
        }
        44 => {
            // Grouping twice: a group of groups.
            a.selection = some_ids(a, rng);
            a.group();
            a.selection = a.cur().shapes.iter().filter(|s| s.group.is_some()).map(|s| Sel::Shape(s.id)).collect();
            a.group();
            "group of groups"
        }
        39 => {
            // Pages come and go; what is selected belongs to the page that was current.
            match rng.below(3) {
                0 => a.new_page(),
                1 if a.doc.pages.len() > 1 => a.delete_page(rng.below(a.doc.pages.len())),
                _ => a.switch_page(rng.below(a.doc.pages.len())),
            }
            a.cur_mut().no_smart_routing = true;
            "pages"
        }
        40 => {
            a.selection = some_ids(a, rng);
            a.clear_dependencies();
            a.paste_in_place();
            "clear dependencies and paste in place"
        }
        0..=5 => {
            let id = a.add_shape(KINDS[rng.below(KINDS.len())], at);
            if let Some(s) = a.cur_mut().shape_mut(id) {
                s.size = vec2(rng.range(20.0, 300.0), rng.range(20.0, 200.0));
                s.center = at;
                s.text = format!("n{}", rng.below(30));
                dress(s, rng);
                if rng.chance(30) {
                    crate::multifield::set_field(s, "Depends on", &format!("n{}", rng.below(30)));
                }
                if rng.chance(20) {
                    crate::multifield::set_field(s, "RAM GB", &format!("{}", rng.below(200)));
                    crate::multifield::set_field(s, "vCPU", &format!("{}", rng.below(30)));
                }
            }
            "add shape"
        }
        6 | 7 => {
            a.selection = some_ids(a, rng);
            a.delete_selection();
            "delete"
        }
        8 | 9 => {
            a.selection = some_ids(a, rng);
            a.duplicate();
            "duplicate"
        }
        10 => {
            a.selection = some_ids(a, rng);
            a.copy_selection();
            if rng.chance(50) {
                a.paste();
            } else {
                a.paste_in_place();
            }
            "copy and paste"
        }
        11 | 12 => {
            a.selection = some_ids(a, rng);
            a.connect_shapes();
            "connect shapes"
        }
        13 => {
            a.selection = some_ids(a, rng);
            a.change_shape(KINDS[rng.below(KINDS.len())]);
            "change shape"
        }
        14 => {
            a.selection = some_ids(a, rng);
            a.align(["left", "center", "right", "top", "middle", "bottom"][rng.below(6)]);
            "align"
        }
        15 => {
            a.selection = some_ids(a, rng);
            a.align_to_page(["center", "hcenter", "vcenter", "left", "right", "top", "bottom", "margin"][rng.below(8)]);
            "align to page"
        }
        16 => {
            a.selection = some_ids(a, rng);
            a.distribute(rng.chance(50));
            "distribute"
        }
        17 => {
            a.selection = some_ids(a, rng);
            a.step_order(rng.chance(50));
            "one step order"
        }
        18 => {
            a.selection = some_ids(a, rng);
            a.bring_to_front(rng.chance(50));
            "front or back"
        }
        19 => {
            a.selection = some_ids(a, rng);
            if rng.chance(50) { a.group() } else { a.ungroup() }
            "group"
        }
        20 => {
            a.selection = some_ids(a, rng);
            a.array_shapes(1 + rng.below(3), 1 + rng.below(3), rng.range(-50.0, 80.0), rng.range(-50.0, 80.0));
            "array"
        }
        21 => {
            a.selection = some_ids(a, rng);
            a.set_line_role(crate::lineroles::Role::ALL[rng.below(crate::lineroles::Role::ALL.len())]);
            "line role"
        }
        22 => {
            a.selection = some_ids(a, rng);
            a.reverse_lines();
            "reverse lines"
        }
        23 => {
            a.selection = some_ids(a, rng);
            a.set_dependencies(rng.chance(50));
            "set dependencies"
        }
        24 => {
            a.selection = some_ids(a, rng);
            a.rotate_selection([15.0, 90.0, -45.0][rng.below(3)]);
            "rotate"
        }
        25 | 26 => {
            // Scale or turn the selection as a block.
            a.selection = some_ids(a, rng);
            let ids = a.selected_shapes();
            if let Some(area) = crate::blockselect::area_of(a.cur(), &ids) {
                let handle = if rng.chance(30) { None } else { Some(rng.below(8)) };
                if let Drag::Block { handle, area, start, origin } = a.begin_block(handle, area.center()) {
                    let to = pos2(rng.range(-200.0, 1500.0), rng.range(-200.0, 1000.0));
                    crate::blockselect::update(a, handle, area, start, &origin, to, rng.chance(30));
                }
            }
            "block scale or turn"
        }
        27 => {
            // A line from one shape to a spot on another line (a junction), or from shape to shape.
            let page = a.cur();
            if page.shapes.len() >= 2 {
                let (s1, s2) = (page.shapes[rng.below(page.shapes.len())].id, page.shapes[rng.below(page.shapes.len())].id);
                let to = if !page.connectors.is_empty() && rng.chance(60) { End::Line { conn: page.connectors[rng.below(page.connectors.len())].id, t: rng.range(0.0, 1.0) } } else { End::Shape { shape: s2 } };
                let id = a.doc.alloc_id();
                a.checkpoint();
                a.cur_mut().connectors.push(Connector::new(id, End::Shape { shape: s1 }, to, Routing::Straight));
            }
            "line or junction"
        }
        28 => {
            a.selection = some_ids(a, rng);
            a.select_similar(crate::diagramtools::Similar::ALL[rng.below(3)]);
            "select similar"
        }
        29 => {
            let ids = a.selected_shapes();
            if let Some(id) = ids.first().copied().or_else(|| a.cur().shapes.first().map(|s| s.id)) {
                a.split_line_with_shape(id);
            }
            "split line"
        }
        30 | 31 => {
            if rng.chance(50) { a.do_undo() } else { a.do_redo() }
            "undo or redo"
        }
        32 => {
            a.selection = some_ids(a, rng);
            a.relayout(rng.chance(50));
            "re-layout"
        }
        33 => {
            a.selection = some_ids(a, rng);
            a.apply_layout(crate::arrange::Layout::ALL[rng.below(5)]);
            "layout"
        }
        34 => {
            a.selection = some_ids(a, rng);
            a.make_same_size(rng.chance(50), rng.chance(50));
            a.fit_to_text();
            "sizes"
        }
        35 => {
            // Restyle: the newest style settings on whatever is selected.
            a.selection = some_ids(a, rng);
            let ids = a.selected_shapes();
            let mut r = Rng(rng.next() | 1);
            for id in ids {
                if let Some(s) = a.cur_mut().shape_mut(id) {
                    dress(s, &mut r);
                }
            }
            "restyle"
        }
        36 => {
            // Lock something, then try to move it as part of a block.
            let page = a.cur();
            if !page.shapes.is_empty() {
                let id = page.shapes[rng.below(page.shapes.len())].id;
                if let Some(s) = a.cur_mut().shape_mut(id) {
                    s.lock.pos = rng.chance(50);
                    s.lock.size = rng.chance(50);
                }
            }
            "lock"
        }
        37 => {
            // Guide lines and label places.
            let g = crate::rulerguides::RulerGuide { vertical: rng.chance(50), pos: rng.range(0.0, 1000.0) };
            if a.cur().ruler_guides.len() < 20 {
                a.cur_mut().ruler_guides.push(g);
            }
            let ids = a.selected_conns();
            for c in a.cur_mut().connectors.iter_mut().filter(|c| ids.contains(&c.id)) {
                c.label_at = Some(rng.range(0.0, 1.0));
                c.text = "label".into();
            }
            "guides and labels"
        }
        38 => {
            a.selection = some_ids(a, rng);
            a.select_underneath(at);
            a.step_selection(rng.chance(50));
            "pick shapes"
        }
        _ => {
            // Move shapes about, so lines and junctions have to follow.
            let ids: Vec<u64> = a.cur().shapes.iter().map(|s| s.id).collect();
            for id in ids {
                if rng.chance(20)
                    && let Some(s) = a.cur_mut().shape_mut(id)
                    && !s.lock.pos
                {
                    s.center += vec2(rng.range(-80.0, 80.0), rng.range(-80.0, 80.0));
                }
            }
            "move shapes"
        }
    }
}

/// One run. `detours` leaves right-angle lines routing around shapes in the way; off, they take the plain elbow (a dense random page of lines that each
/// need a detour costs about 5 ms a line to route, every time anything on the page changes, which would make this test take minutes).
fn run(seed: u64, steps: usize, detours: bool) {
    let mut rng = Rng(seed * 2_654_435_761 + 88172645463325252);
    let mut a = app();
    a.cur_mut().no_smart_routing = !detours;
    for n in 0..steps {
        let what = step(&mut a, &mut rng);
        if let Some(bad) = damage(&a) {
            panic!("seed {seed}, step {n} ({what}): {bad}");
        }
        if n % 60 == 59
            && let Err(e) = export_everything(&a, &format!("{seed}_{n}"))
        {
            panic!("seed {seed}, step {n} ({what}): {e}");
        }
    }
    export_everything(&a, &format!("{seed}_end")).unwrap_or_else(|e| panic!("seed {seed}, at the end: {e}"));
}

#[test]
fn thousands_of_random_edits_never_break_the_drawing_or_a_save() {
    for seed in 1..=6 {
        run(seed, 240, false);
    }
    // And a shorter run with detours on, so the router sees the newest features too.
    for seed in 20..=22 {
        run(seed, 70, true);
    }
}

#[test]
#[ignore = "a longer run: cargo test monkey_long -- --ignored"]
fn monkey_long() {
    for seed in 100..140 {
        run(seed, 300, false);
    }
    for seed in 200..204 {
        run(seed, 100, true);
    }
}

#[test]
fn pathological_numbers_are_survived_by_the_new_features() {
    // Shapes of no size, enormous size and far away, lines joined in rings, and labels and guides with odd numbers, through every save.
    let mut a = app();
    let ids: Vec<u64> = (0..6).map(|i| a.add_shape(KINDS[i], pos2(100.0 * i as f32, 100.0))).collect();
    for (k, id) in ids.iter().enumerate() {
        let s = a.cur_mut().shape_mut(*id).unwrap();
        s.text = format!("shape {k}");
        s.style.margin = 255;
        s.style.text_dir = TextDir::Down;
        s.style.valign = VAlign::Bottom;
        s.style.fill2 = Some(eframe::egui::Color32::RED);
        s.style.fill_mid = Some(eframe::egui::Color32::YELLOW);
        s.size = [vec2(0.5, 0.5), vec2(1.0e6, 1.0e6), vec2(1.0, 4000.0), vec2(30.0, 30.0), vec2(2000.0, 2.0), vec2(80.0, 40.0)][k];
        s.center = [pos2(0.0, 0.0), pos2(1.0e6, 1.0e6), pos2(-5000.0, 40.0), pos2(30.0, 30.0), pos2(300.0, 300.0), pos2(100.0, 100.0)][k];
    }
    // A ring of lines each joined to the next, and one joined to itself by its own number.
    let (c1, c2, c3) = (a.doc.alloc_id(), a.doc.alloc_id(), a.doc.alloc_id());
    for (id, to) in [(c1, End::Line { conn: c2, t: 0.5 }), (c2, End::Line { conn: c3, t: f32::NAN }), (c3, End::Line { conn: c1, t: 7.0 })] {
        let mut c = Connector::new(id, End::Shape { shape: ids[3] }, to, Routing::RightAngle);
        c.label_at = Some(f32::INFINITY);
        c.text = "ring".into();
        c.style.cap = LineCap::Square;
        a.cur_mut().connectors.push(c);
    }
    a.cur_mut().ruler_guides.push(crate::rulerguides::RulerGuide { vertical: true, pos: f32::NAN });
    for (id, _) in a.cur().connector_paths() {
        let _ = id;
    }
    let dir = std::env::temp_dir();
    crate::vsdx_write::write(&a.doc, &dir.join("ds_odd.vsdx")).unwrap();
    crate::pdf::write(&a.doc, &dir.join("ds_odd.pdf")).unwrap();
    let _ = crate::drawio_write::to_xml(&a.doc);
    let _ = crate::export::page_to_svg(a.cur(), &Default::default());
    // Operations on them.
    a.selection = ids.iter().map(|i| Sel::Shape(*i)).collect();
    a.align_to_page("center");
    a.array_shapes(2, 2, 10.0, 10.0);
    a.set_dependencies(true);
    a.step_order(true);
    let _: Pos2 = a.cur().shapes[0].center;
}

#[test]
fn a_long_chain_of_junctions_is_routed_in_a_blink_not_exponentially() {
    // Ten lines, each ending on the one before: finding where each lands needs the route of the one before it.
    let mut a = app();
    let (s1, s2) = (a.add_shape(ShapeKind::Process, pos2(100.0, 100.0)), a.add_shape(ShapeKind::Process, pos2(700.0, 500.0)));
    let mut prev = a.doc.alloc_id();
    a.cur_mut().connectors.push(Connector::new(prev, End::Shape { shape: s1 }, End::Shape { shape: s2 }, Routing::RightAngle));
    for _ in 0..9 {
        let id = a.doc.alloc_id();
        a.cur_mut().connectors.push(Connector::new(id, End::Shape { shape: s1 }, End::Line { conn: prev, t: 0.5 }, Routing::RightAngle));
        prev = id;
    }
    // And a line that is a junction at both ends, on two chains.
    let both = a.doc.alloc_id();
    a.cur_mut().connectors.push(Connector::new(both, End::Line { conn: prev, t: 0.3 }, End::Line { conn: prev, t: 0.7 }, Routing::RightAngle));
    let t = std::time::Instant::now();
    for _ in 0..20 {
        assert_eq!(a.cur().connector_paths().len(), 11);
    }
    assert!(t.elapsed().as_secs_f32() < 2.0, "routing took {:.2}s", t.elapsed().as_secs_f32());
}

#[test]
#[ignore = "draws a page showing the newest looks: cargo test showcase_picture -- --ignored"]
fn showcase_picture() {
    use eframe::egui::Color32;
    let mut a = app();
    a.cur_mut().custom_size = Some(vec2(1300.0, 800.0));
    let put = |a: &mut App, kind: ShapeKind, x: f32, y: f32, w: f32, h: f32, text: &str, f: &dyn Fn(&mut Shape)| -> u64 {
        let id = a.add_shape(kind, pos2(x, y));
        let s = a.cur_mut().shape_mut(id).unwrap();
        s.center = pos2(x, y);
        s.size = vec2(w, h);
        s.text = text.into();
        s.style.fill = Color32::from_rgb(0xDD, 0xEB, 0xF7);
        s.style.text_color = Color32::from_gray(20);
        f(s);
        id
    };
    // Text position: top, middle, bottom; margins; down and up; rotated shape with vertical text.
    for (i, v) in [VAlign::Top, VAlign::Middle, VAlign::Bottom].into_iter().enumerate() {
        put(&mut a, ShapeKind::Rectangle, 100.0 + i as f32 * 160.0, 100.0, 140.0, 90.0, "Top, middle or bottom", &|s| s.style.valign = v);
    }
    put(&mut a, ShapeKind::Rectangle, 620.0, 100.0, 140.0, 90.0, "Margin of 20 points around this text", &|s| s.style.margin = 20);
    put(&mut a, ShapeKind::Rectangle, 800.0, 100.0, 70.0, 140.0, "Down the shape", &|s| s.style.text_dir = TextDir::Down);
    put(&mut a, ShapeKind::Rectangle, 900.0, 100.0, 70.0, 140.0, "Up the shape", &|s| s.style.text_dir = TextDir::Up);
    put(&mut a, ShapeKind::Rectangle, 1030.0, 100.0, 120.0, 70.0, "Turned 30 degrees, text down", &|s| {
        s.angle = 30.0;
        s.style.text_dir = TextDir::Down;
    });
    put(&mut a, ShapeKind::Decision, 1200.0, 100.0, 130.0, 110.0, "Diamond bottom", &|s| s.style.valign = VAlign::Bottom);
    // Gradients: two colors, three colors, vertical and across.
    for (i, (mid, vert)) in [(None, true), (Some(Color32::YELLOW), true), (Some(Color32::from_rgb(255, 255, 255)), false)].into_iter().enumerate() {
        put(&mut a, ShapeKind::RoundedRect, 100.0 + i as f32 * 200.0, 300.0, 160.0, 90.0, "Gradient", &|s| {
            s.style.fill = Color32::from_rgb(200, 30, 30);
            s.style.fill2 = Some(Color32::from_rgb(30, 30, 200));
            s.style.fill_mid = mid;
            s.style.grad_vertical = vert;
            s.style.text_color = Color32::WHITE;
        });
    }
    put(&mut a, ShapeKind::Cloud, 780.0, 300.0, 180.0, 100.0, "Three colors", &|s| {
        s.style.fill = Color32::from_rgb(200, 30, 30);
        s.style.fill2 = Some(Color32::from_rgb(30, 30, 200));
        s.style.fill_mid = Some(Color32::from_rgb(250, 250, 30));
    });
    // Thick lines with round, square and flat ends, and round, cut-off and sharp corners.
    let mut y = 480.0;
    for (cap, join) in [(LineCap::Flat, LineJoin::Sharp), (LineCap::Round, LineJoin::Round), (LineCap::Square, LineJoin::Bevel)] {
        let (l, r) = (put(&mut a, ShapeKind::Ellipse, 100.0, y, 30.0, 30.0, "", &|_| {}), put(&mut a, ShapeKind::Ellipse, 500.0, y + 60.0, 30.0, 30.0, "", &|_| {}));
        let id = a.doc.alloc_id();
        let mut c = Connector::new(id, End::Shape { shape: l }, End::Shape { shape: r }, Routing::RightAngle);
        c.style.line_width = 14.0;
        c.style.cap = cap;
        c.style.join = join;
        c.end_arrow = ArrowHead::None;
        c.text = format!("{cap:?} / {join:?}");
        c.label_at = Some(0.2);
        a.cur_mut().connectors.push(c);
        y += 110.0;
    }
    // Junctions: three lines ending on one line, with dots.
    let (p, q) = (put(&mut a, ShapeKind::Process, 800.0, 520.0, 90.0, 40.0, "web01", &|_| {}), put(&mut a, ShapeKind::Process, 1200.0, 520.0, 90.0, 40.0, "db01", &|_| {}));
    let host = a.doc.alloc_id();
    a.cur_mut().connectors.push(Connector::new(host, End::Shape { shape: p }, End::Shape { shape: q }, Routing::Straight));
    for (k, t) in [0.3f32, 0.5, 0.7].into_iter().enumerate() {
        let below = put(&mut a, ShapeKind::Process, 900.0 + k as f32 * 120.0, 680.0, 80.0, 40.0, &format!("app0{}", k + 1), &|_| {});
        let id = a.doc.alloc_id();
        a.cur_mut().connectors.push(Connector::new(id, End::Shape { shape: below }, End::Line { conn: host, t }, Routing::RightAngle));
    }
    a.cur_mut().ruler_guides.push(crate::rulerguides::RulerGuide { vertical: true, pos: 640.0 });
    let img = crate::export::render_page(a.cur(), &a.doc.images, 1.0).unwrap();
    img.save(std::env::temp_dir().join("ds_showcase.png")).unwrap();
}
