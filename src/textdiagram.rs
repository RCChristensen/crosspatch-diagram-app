// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Diagram from text: type a few lines in the style of Mermaid flowcharts and get a drawing, offline. Data > Generate View >
//! Diagram from text. A small, safe subset is understood:
//!
//! ```text
//! graph TD            (or flowchart LR; TD, TB, BT, LR, RL)
//! A[Start] --> B{Ready?}
//! B -->|Yes| C(Do it)
//! B -- No --> D([End])
//! A -.-> E((Note))
//! ```
//!
//! Node shapes: `[box]`, `(rounded)`, `([terminator])`, `{decision}`, `((circle))`, `[[sub-process]]`, `[(database)]`. Lines: `-->` arrow,
//! `---` plain, `-.->` dashed, `==>` thick, each with an optional label (`|text|` or `-- text -->`). Lines can be chained
//! (`A --> B --> C`). Lines starting with `%%` are comments. Nothing else is read and nothing is run.

use crate::app::App;
use crate::arrange::{Layout, compute, fit_size};
use crate::model::*;
use eframe::egui::{Color32, Pos2, Vec2, pos2};
use std::collections::HashMap;

pub const MAX_NODES: usize = 400;
pub const MAX_EDGES: usize = 1000;
pub const MAX_LINE: usize = 1000;
pub const MAX_LABEL: usize = 200;

pub const SAMPLE: &str = "graph TD\nA([Start]) --> B[Receive order]\nB --> C{In stock?}\nC -->|Yes| D[Ship it]\nC -->|No| E[Back-order]\nE -.-> B\nD --> F([Done])\n";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dir {
    Down,
    Up,
    Right,
    Left,
}

#[derive(Clone, Debug, PartialEq)]
struct Node {
    id: String,
    label: String,
    kind: ShapeKind,
}

#[derive(Clone, Debug, PartialEq)]
struct Edge {
    from: usize,
    to: usize,
    label: String,
    dashed: bool,
    thick: bool,
    arrow: bool,
}

struct Parsed {
    dir: Dir,
    nodes: Vec<Node>,
    edges: Vec<Edge>,
}

/// A node's shape and label, when the text gave them (`id[label]` and the other bracket forms).
type Shaped = Option<(ShapeKind, String)>;

/// A node written as `id`, or `id[label]` and the other bracket forms. Returns what follows it.
fn node(s: &str) -> Option<(String, Shaped, &str)> {
    let s = s.trim_start();
    let end = s.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(s.len());
    if end == 0 {
        return None;
    }
    let (id, rest) = s.split_at(end);
    let forms: [(&str, &str, ShapeKind); 7] = [
        ("((", "))", ShapeKind::Circle),
        ("([", "])", ShapeKind::Terminator),
        ("[(", ")]", ShapeKind::Database),
        ("[[", "]]", ShapeKind::PredefinedProcess),
        ("[", "]", ShapeKind::Process),
        ("(", ")", ShapeKind::RoundedRect),
        ("{", "}", ShapeKind::Decision),
    ];
    for (open, close, kind) in forms {
        if let Some(body) = rest.strip_prefix(open) {
            let at = body.find(close)?;
            let label = body[..at].trim().trim_matches('"').replace("<br/>", "\n").replace("<br>", "\n");
            return Some((id.to_string(), Some((kind, label.chars().take(MAX_LABEL).collect())), &body[at + close.len()..]));
        }
    }
    Some((id.to_string(), None, rest))
}

/// A line between two nodes: how it looks, its label, and what follows it.
fn edge(s: &str) -> Option<(bool, bool, bool, String, &str)> {
    let s = s.trim_start();
    // (opening, closing arrow form, closing plain form, dashed, thick)
    let words: [(&str, &str, &str, bool, bool); 3] = [("-- ", "-->", "---", false, false), ("-. ", ".->", ".-", true, false), ("== ", "==>", "===", false, true)];
    for (open, arrow, plain, dashed, thick) in words {
        if let Some(body) = s.strip_prefix(open) {
            let (at, is_arrow) = match (body.find(arrow), body.find(plain)) {
                (Some(a), Some(p)) if p < a => (p, false),
                (Some(a), _) => (a, true),
                (None, Some(p)) => (p, false),
                (None, None) => return None,
            };
            let label: String = body[..at].trim().chars().take(MAX_LABEL).collect();
            let rest = &body[at + if is_arrow { arrow.len() } else { plain.len() }..];
            return Some((dashed, thick, is_arrow, label, rest));
        }
    }
    for (op, dashed, thick, arrow) in [("-.->", true, false, true), ("-.-", true, false, false), ("-->", false, false, true), ("---", false, false, false), ("==>", false, true, true), ("===", false, true, false)] {
        if let Some(rest) = s.strip_prefix(op) {
            let rest = rest.trim_start();
            if let Some(body) = rest.strip_prefix('|') {
                let at = body.find('|')?;
                let label: String = body[..at].trim().trim_matches('"').chars().take(MAX_LABEL).collect();
                return Some((dashed, thick, arrow, label, &body[at + 1..]));
            }
            return Some((dashed, thick, arrow, String::new(), rest));
        }
    }
    None
}

fn parse(text: &str) -> Result<Parsed, String> {
    let mut p = Parsed { dir: Dir::Down, nodes: Vec::new(), edges: Vec::new() };
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut seen_header = false;
    for (ln, raw) in text.lines().enumerate() {
        if raw.chars().count() > MAX_LINE {
            return Err(format!("Line {} is longer than {MAX_LINE} characters", ln + 1));
        }
        for stmt in raw.split(';') {
            let line = stmt.trim();
            if line.is_empty() || line.starts_with("%%") {
                continue;
            }
            let lower = line.to_lowercase();
            if !seen_header && (lower.starts_with("graph") || lower.starts_with("flowchart")) {
                seen_header = true;
                p.dir = match lower.split_whitespace().nth(1) {
                    Some("lr") => Dir::Right,
                    Some("rl") => Dir::Left,
                    Some("bt") => Dir::Up,
                    _ => Dir::Down,
                };
                continue;
            }
            let bad = |what: &str| format!("Line {}: {what} (near \u{201C}{}\u{201D})", ln + 1, line.chars().take(40).collect::<String>());
            let mut rest = line;
            let mut prev: Option<usize> = None;
            let mut pending: Option<(bool, bool, bool, String)> = None;
            loop {
                let Some((id, shape, after)) = node(rest) else { return Err(bad("expected a box name")) };
                let at = match index.get(&id) {
                    Some(i) => *i,
                    None => {
                        if p.nodes.len() >= MAX_NODES {
                            return Err(format!("More than {MAX_NODES} boxes: that is too many for one diagram"));
                        }
                        p.nodes.push(Node { label: id.clone(), id: id.clone(), kind: ShapeKind::Process });
                        index.insert(id.clone(), p.nodes.len() - 1);
                        p.nodes.len() - 1
                    }
                };
                if let Some((kind, label)) = shape {
                    p.nodes[at].kind = kind;
                    p.nodes[at].label = label;
                }
                if let (Some(from), Some((dashed, thick, arrow, label))) = (prev, pending.take()) {
                    if p.edges.len() >= MAX_EDGES {
                        return Err(format!("More than {MAX_EDGES} lines: that is too many for one diagram"));
                    }
                    p.edges.push(Edge { from, to: at, label, dashed, thick, arrow });
                }
                rest = after.trim_start();
                if rest.is_empty() {
                    break;
                }
                let Some((dashed, thick, arrow, label, after)) = edge(rest) else { return Err(bad("expected --> or another kind of line")) };
                pending = Some((dashed, thick, arrow, label));
                prev = Some(at);
                rest = after;
            }
        }
    }
    if p.nodes.is_empty() {
        return Err("Nothing to draw yet: type something like  A[Start] --> B[End]".into());
    }
    Ok(p)
}

/// The page for the text, or the first thing that is wrong with it.
pub fn build(text: &str, doc: &mut Document) -> Result<Page, String> {
    let parsed = parse(text)?;
    let mut page = Page::new("Diagram from text".to_string());
    let mut ids: Vec<u64> = Vec::new();
    for n in &parsed.nodes {
        let id = doc.alloc_id();
        let mut s = Shape::new(id, n.kind, Pos2::ZERO);
        s.text = n.label.clone();
        s.style.font_size = 12.0;
        s.size = fit_size(&s);
        ids.push(id);
        page.shapes.push(s);
    }
    for e in &parsed.edges {
        let mut c = Connector::new(doc.alloc_id(), End::Shape { shape: ids[e.from] }, End::Shape { shape: ids[e.to] }, Routing::RightAngle);
        c.text = e.label.clone();
        c.end_arrow = if e.arrow { ArrowHead::Filled } else { ArrowHead::None };
        c.style.line = Color32::from_gray(60);
        if e.dashed {
            c.style.pattern = LinePattern::Dash;
        }
        c.style.line_width = if e.thick { 3.5 } else { 1.5 };
        c.rounded = true;
        page.connectors.push(c);
    }
    // Place the boxes like a tree following the lines, then turn it the way the first line asked.
    let sizes: HashMap<u64, Vec2> = page.shapes.iter().map(|s| (s.id, s.size)).collect();
    let edges: Vec<(u64, u64)> = parsed.edges.iter().map(|e| (ids[e.from], ids[e.to])).collect();
    let layout = if matches!(parsed.dir, Dir::Right | Dir::Left) { Layout::TreeRight } else { Layout::TreeDown };
    let spots = compute(&ids, &edges, &sizes, layout);
    let (w, h) = spots.values().fold((0.0f32, 0.0f32), |(w, h), p| (w.max(p.x), h.max(p.y)));
    for s in &mut page.shapes {
        let p = spots.get(&s.id).copied().unwrap_or(Pos2::ZERO);
        let (x, y) = (if parsed.dir == Dir::Left { w - p.x } else { p.x }, if parsed.dir == Dir::Up { h - p.y } else { p.y });
        s.center = pos2(x + 80.0, y + 80.0);
    }
    crate::pagesetup::fit_page(&mut page, 0.6);
    Ok(page)
}

#[derive(Default)]
pub struct TextDiagramState {
    pub open: bool,
    pub text: String,
    pub message: String,
}

impl App {
    pub fn open_text_diagram(&mut self) {
        self.text_diagram = TextDiagramState { open: true, text: SAMPLE.to_string(), message: String::new() };
    }

    pub fn text_diagram_window(&mut self, ctx: &eframe::egui::Context) {
        use eframe::egui::{self, Align2, RichText};
        if !self.text_diagram.open {
            return;
        }
        let mut open = true;
        let mut go = false;
        crate::app::window("Diagram from Text").open(&mut open).resizable(true).default_width(460.0).pivot(Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(&*crate::locale::t("One line per connection, like  A[Start] --> B{Ready?}  and  B -->|Yes| C(Go). Shapes: [box] (rounded) ([end]) {decision} ((circle)) [[sub-process]] [(database)]. Lines: -->  ---  -.->  ==>. First line: graph TD (down) or graph LR (across).")).size(11.0).color(Color32::from_gray(100)));
            ui.add(egui::TextEdit::multiline(&mut self.text_diagram.text).code_editor().desired_rows(12).desired_width(f32::INFINITY));
            if ui.add(crate::app::primary_button(&*crate::locale::t("Build the diagram"))).clicked() {
                go = true;
            }
            if !self.text_diagram.message.is_empty() {
                ui.label(RichText::new(&self.text_diagram.message).size(11.0).color(Color32::from_rgb(0xC6, 0x28, 0x28)));
            }
        });
        if go {
            let mut scratch = self.doc.clone();
            match build(&self.text_diagram.text, &mut scratch) {
                Ok(mut page) => {
                    self.checkpoint();
                    self.doc.next_id = scratch.next_id;
                    let base = page.name.clone();
                    let mut k = 2;
                    while self.doc.pages.iter().any(|p| p.name == page.name) {
                        page.name = format!("{base} {k}");
                        k += 1;
                    }
                    self.doc.pages.push(page);
                    let idx = self.doc.pages.len() - 1;
                    self.switch_page(idx);
                    self.need_fit = true;
                    self.status = "Diagram built from the text".into();
                    open = false;
                }
                Err(e) => self.text_diagram.message = e,
            }
        }
        self.text_diagram.open = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make(text: &str) -> Result<Page, String> {
        build(text, &mut Document::blank())
    }

    #[test]
    fn the_sample_becomes_boxes_decisions_and_labeled_lines() {
        let p = make(SAMPLE).unwrap();
        assert_eq!(p.shapes.len(), 6);
        assert_eq!(p.connectors.len(), 6);
        let kind = |t: &str| p.shapes.iter().find(|s| s.text == t).unwrap().kind;
        assert_eq!(kind("Start"), ShapeKind::Terminator);
        assert_eq!(kind("In stock?"), ShapeKind::Decision);
        assert_eq!(kind("Ship it"), ShapeKind::Process);
        assert!(p.connectors.iter().any(|c| c.text == "Yes") && p.connectors.iter().any(|c| c.text == "No"));
        assert_eq!(p.connectors.iter().filter(|c| c.style.pattern == LinePattern::Dash).count(), 1, "the back-order line is dashed");
        // Top to bottom: the start is above the end, and nothing overlaps.
        let y = |t: &str| p.shapes.iter().find(|s| s.text == t).unwrap().center.y;
        assert!(y("Start") < y("Receive order") && y("Receive order") < y("In stock?") && y("In stock?") < y("Done"));
        for (i, a) in p.shapes.iter().enumerate() {
            for b in &p.shapes[i + 1..] {
                assert!(!a.bounds().intersects(b.bounds()), "{} overlaps {}", a.text, b.text);
            }
        }
        let size = p.size();
        assert!(p.shapes.iter().all(|s| s.bounds().min.x >= 0.0 && s.bounds().max.x <= size.x && s.bounds().max.y <= size.y));
    }

    #[test]
    fn directions_other_label_styles_chains_and_comments() {
        let p = make("flowchart LR\n%% a comment\nA --> B --> C; C == go ==> D\nD -- ok --- E\nA -.- F\nB ==> G(( ))").unwrap();
        let x = |t: &str| p.shapes.iter().find(|s| s.text == t).unwrap().center.x;
        assert!(x("A") < x("B") && x("B") < x("C") && x("C") < x("D"), "left to right");
        assert_eq!(p.connectors.len(), 6);
        assert!(p.connectors.iter().any(|c| c.text == "go" && c.style.line_width > 3.0 && c.end_arrow == ArrowHead::Filled));
        assert!(p.connectors.iter().any(|c| c.text == "ok" && c.end_arrow == ArrowHead::None), "--- has no arrow head");
        let up = make("graph BT\nA --> B").unwrap();
        assert!(up.shapes.iter().find(|s| s.text == "A").unwrap().center.y > up.shapes.iter().find(|s| s.text == "B").unwrap().center.y, "bottom to top");
        let left = make("graph RL\nA --> B").unwrap();
        assert!(left.shapes.iter().find(|s| s.text == "A").unwrap().center.x > left.shapes.iter().find(|s| s.text == "B").unwrap().center.x);
        // A later label for the same box wins; the other bracket forms work.
        let q = make("A[one]\nA[two] --> B[(Data)] --> C[[Sub]]\nC --> D((Dot))").unwrap();
        assert_eq!(q.shapes.iter().filter(|s| s.text == "two").count(), 1);
        assert!(q.shapes.iter().any(|s| s.kind == ShapeKind::Database) && q.shapes.iter().any(|s| s.kind == ShapeKind::PredefinedProcess) && q.shapes.iter().any(|s| s.kind == ShapeKind::Circle));
    }

    #[test]
    fn mistakes_name_the_line_and_limits_hold() {
        assert!(make("").unwrap_err().contains("Nothing to draw"));
        let e = make("graph TD\nA --> B\nA ~~> C").unwrap_err();
        assert!(e.contains("Line 3") && e.contains("-->"), "{e}");
        assert!(make("A --> ").unwrap_err().contains("expected a box name"));
        assert!(make("[x] --> A").is_err());
        let many: String = (0..MAX_NODES + 1).map(|i| format!("N{i}\n")).collect();
        assert!(make(&many).unwrap_err().contains("too many"));
        let long = format!("A[{}]", "x".repeat(MAX_LINE + 1));
        assert!(make(&long).unwrap_err().contains("longer than"));
        // A very long label is cut, not refused; nothing odd (HTML, script) is run or kept as markup.
        let ok = make(&format!("A[{}] --> B[<b>hi</b><script>x</script>]", "y".repeat(500))).unwrap();
        assert!(ok.shapes.iter().all(|s| s.text.chars().count() <= MAX_LABEL + 40));
    }

    #[test]
    fn the_built_page_saves_as_visio_and_comes_back() {
        let mut doc = Document::blank();
        let page = build(SAMPLE, &mut doc).unwrap();
        doc.pages.push(page);
        let path = std::env::temp_dir().join("ds_text_diagram.vsdx");
        crate::vsdx_write::write(&doc, &path).unwrap();
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
        let back = crate::vsdx_read::read(&path).unwrap().doc;
        assert_eq!(back.pages[1].shapes.len(), 6);
    }
}
