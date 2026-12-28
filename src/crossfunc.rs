// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Cross-functional flowcharts: **phases** and the **process map from a table**.
//!
//! *Phases* are the bands across the lanes of a cross-functional flowchart ("Plan", "Build", "Run"): a header band for each phase along the top and a dashed
//! line between phases down through every lane. Drag a separator to give a phase more room.
//!
//! *The process map from a table* draws a whole flowchart from a spreadsheet (.xlsx, .csv) with one row per step, and keeps the two in step with each other:
//! open the same table again after it was edited and the drawing is updated in place (steps are found by their Step ID; shapes you moved by hand in their
//! lane stay where you put them), and Save Table writes the drawing back out as a table to edit. Columns, by their headings (any capitals, spaces and
//! punctuation): Step ID, Description, Next Step ID (several separated by commas), Connector Label (one for each next step, separated by |), Shape Type
//! (Start, End, Process, Decision, Document, Data, Subprocess, Database...), Function (the lane that owns the step) and Phase.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Color32, Pos2, Rect, RichText, pos2, vec2};
use std::collections::{HashMap, HashSet};

/// The shape-data fields a step carries, so the table can find its shape again.
pub const STEP_ID: &str = "Step ID";
pub const FUNCTION: &str = "Function";
pub const PHASE: &str = "Phase";
/// Marks the shapes and lines of the phase bands (their data value is the phase name), so that adding phases again replaces them.
pub const PHASE_BAND: &str = "Phase band";

const COL_W: f32 = 170.0;
const LANE_MIN_H: f32 = 120.0;
const STACK_STEP: f32 = 84.0;
const PHASE_H: f32 = 30.0;
const MARGIN: f32 = 48.0;
const MAX_PHASES: usize = 12;

/// One row of the table.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub id: String,
    pub text: String,
    /// The steps this one leads to, each with the label on its line.
    pub next: Vec<(String, String)>,
    pub kind: ShapeKind,
    pub function: String,
    pub phase: String,
}

fn norm(h: &str) -> String {
    h.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

fn find_col(headers: &[String], names: &[&str]) -> Option<usize> {
    names.iter().find_map(|n| headers.iter().position(|h| norm(h) == *n))
}

/// The kind of shape a Shape Type word asks for.
pub fn kind_of(word: &str) -> ShapeKind {
    let w = word.to_lowercase();
    let has = |ws: &[&str]| ws.iter().any(|x| w.contains(x));
    if has(&["start", "end", "terminator", "terminal", "begin", "stop"]) {
        ShapeKind::Terminator
    } else if has(&["decision", "branch", "gateway", "condition", "if "]) || w.trim() == "if" {
        ShapeKind::Decision
    } else if has(&["subprocess", "sub-process", "sub process", "predefined"]) {
        ShapeKind::PredefinedProcess
    } else if has(&["document", "report"]) {
        ShapeKind::Document
    } else if has(&["database", "db", "storage"]) {
        ShapeKind::Database
    } else if has(&["manual"]) {
        ShapeKind::ManualInput
    } else if has(&["delay", "wait"]) {
        ShapeKind::Delay
    } else if has(&["off-page", "off page", "offpage"]) {
        ShapeKind::OffPageRef
    } else if has(&["on-page", "on page", "onpage", "connector", "reference"]) {
        ShapeKind::OnPageRef
    } else if has(&["data", "input", "output"]) {
        ShapeKind::Data
    } else {
        ShapeKind::Process
    }
}

/// The words a shape kind is written as in a table (what Save Table writes and `kind_of` reads back).
pub fn kind_word(kind: ShapeKind) -> &'static str {
    match kind {
        ShapeKind::Terminator => "Start/End",
        ShapeKind::Decision => "Decision",
        ShapeKind::PredefinedProcess => "Subprocess",
        ShapeKind::Document | ShapeKind::MultiDocument => "Document",
        ShapeKind::Database => "Database",
        ShapeKind::ManualInput => "Manual",
        ShapeKind::Delay => "Delay",
        ShapeKind::OffPageRef => "Off-page",
        ShapeKind::OnPageRef => "On-page",
        ShapeKind::Data => "Data",
        _ => "Process",
    }
}

/// The steps of a table, or why it can't be read.
pub fn parse_table(headers: &[String], rows: &[Vec<String>]) -> Result<Vec<Step>, String> {
    let id_col = find_col(headers, &["processstepid", "stepid", "id", "stepno", "stepnumber", "number", "no"]).or_else(|| find_col(headers, &["step"]));
    let text_col = find_col(headers, &["processstepdescription", "stepdescription", "description", "text", "name", "task", "activity"]);
    let (Some(id_col), Some(text_col)) = (id_col, text_col) else {
        return Err(format!("the table needs a Step ID column and a Description column (its headings are: {})", headers.iter().filter(|h| !h.trim().is_empty()).cloned().collect::<Vec<_>>().join(", ")));
    };
    let next_col = find_col(headers, &["nextstepid", "nextstepids", "nextsteps", "nextstep", "next", "successor", "successors", "goto"]);
    let label_col = find_col(headers, &["connectorlabel", "connectorlabels", "branchlabel", "branchlabels", "linelabel", "edgelabel", "condition"]);
    let kind_col = find_col(headers, &["shapetype", "steptype", "type", "shape"]);
    let func_col = find_col(headers, &["function", "lane", "swimlane", "owner", "role", "department", "responsible", "actor", "team"]);
    let phase_col = find_col(headers, &["phase", "stage", "milestone"]);
    let cell = |row: &Vec<String>, c: Option<usize>| c.and_then(|c| row.get(c)).map(|s| s.trim().to_string()).unwrap_or_default();
    let mut steps: Vec<Step> = Vec::new();
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (i, row) in rows.iter().enumerate() {
        let (id, text) = (cell(row, Some(id_col)), cell(row, Some(text_col)));
        if id.is_empty() && text.is_empty() {
            continue;
        }
        if id.is_empty() {
            return Err(format!("row {} has a description but no Step ID", i + 2));
        }
        if let Some(first) = seen.insert(id.to_lowercase(), i + 2) {
            return Err(format!("Step ID {id} is used twice (rows {first} and {})", i + 2));
        }
        if steps.len() >= crate::limits::MAX_ROW_SHAPES {
            return Err(format!("more than {} steps: split the process", crate::limits::MAX_ROW_SHAPES));
        }
        let ids: Vec<String> = cell(row, next_col).split([',', ';']).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        let labels: Vec<String> = cell(row, label_col).split('|').map(|s| s.trim().to_string()).collect();
        let next = ids.into_iter().enumerate().map(|(k, n)| (n, labels.get(k).cloned().unwrap_or_default())).collect();
        steps.push(Step { id, text, next, kind: kind_of(&cell(row, kind_col)), function: cell(row, func_col), phase: cell(row, phase_col) });
    }
    if steps.is_empty() {
        return Err("the table has no steps".into());
    }
    Ok(steps)
}

/// What a sync or a build did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub added: usize,
    pub updated: usize,
    pub moved: usize,
    pub links_added: usize,
    pub links_removed: usize,
    /// Shapes in the drawing with a Step ID that the table no longer lists (they are left alone).
    pub not_in_table: usize,
    /// Next Step IDs that no row has (those lines are not drawn).
    pub unknown_next: usize,
}

impl Report {
    pub fn said(&self, built: bool) -> String {
        let mut s = if built {
            format!("Drew {} step{} from the table", self.added, if self.added == 1 { "" } else { "s" })
        } else {
            format!("Table synced: {} added, {} changed, {} moved to another lane, {} line{} added, {} removed", self.added, self.updated, self.moved, self.links_added, if self.links_added == 1 { "" } else { "s" }, self.links_removed)
        };
        if self.not_in_table > 0 {
            s += &format!("; {} shape{} no longer in the table (left as they are)", self.not_in_table, if self.not_in_table == 1 { " is" } else { "s are" });
        }
        if self.unknown_next > 0 {
            s += &format!("; {} Next Step ID{} matched no step", self.unknown_next, if self.unknown_next == 1 { "" } else { "s" });
        }
        s
    }
}

fn data_of<'a>(s: &'a Shape, label: &str) -> Option<&'a str> {
    s.data.iter().find(|d| d.label.trim().eq_ignore_ascii_case(label)).map(|d| d.value.as_str())
}

fn set_data(s: &mut Shape, label: &str, value: &str) {
    match s.data.iter_mut().find(|d| d.label.trim().eq_ignore_ascii_case(label)) {
        Some(d) => d.value = value.to_string(),
        None if value.is_empty() => {}
        None => s.data.push(DataField { label: label.to_string(), value: value.to_string() }),
    }
}

/// How far along each step is, left to right: the longest chain of steps before it (a line that goes back to an earlier step is a loop and doesn't count).
fn ranks(steps: &[Step], index: &HashMap<String, usize>, same_phase_only: bool) -> Vec<usize> {
    let n = steps.len();
    let edges: Vec<Vec<usize>> = steps
        .iter()
        .map(|s| s.next.iter().filter_map(|(id, _)| index.get(&id.to_lowercase()).copied()).collect::<Vec<_>>())
        .enumerate()
        .map(|(i, v)| v.into_iter().filter(|&j| j != i && (!same_phase_only || steps[i].phase == steps[j].phase)).collect())
        .collect();
    let has_in: HashSet<usize> = edges.iter().flatten().copied().collect();
    // Depth-first from the steps nothing leads to (then from any not reached), keeping the order they finish in and leaving out the lines that close a loop.
    let mut state = vec![0u8; n];
    let mut post: Vec<usize> = Vec::new();
    let mut forward: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut roots: Vec<usize> = (0..n).filter(|i| !has_in.contains(i)).collect();
    roots.extend(0..n);
    for r in roots {
        if state[r] != 0 {
            continue;
        }
        let mut stack: Vec<(usize, usize)> = vec![(r, 0)];
        state[r] = 1;
        while let Some(&mut (v, ref mut k)) = stack.last_mut() {
            if *k < edges[v].len() {
                let w = edges[v][*k];
                *k += 1;
                match state[w] {
                    0 => {
                        forward[v].push(w);
                        state[w] = 1;
                        stack.push((w, 0));
                    }
                    2 => forward[v].push(w),
                    _ => {} // still being explored: this line goes back, a loop
                }
            } else {
                state[v] = 2;
                post.push(v);
                stack.pop();
            }
        }
    }
    let mut rank = vec![0usize; n];
    for &v in post.iter().rev() {
        for &w in &forward[v] {
            rank[w] = rank[w].max(rank[v] + 1);
        }
    }
    rank
}

/// Where the steps go: for each step its lane, and its column; plus the lanes in order and the phases with how many columns each takes.
struct Plan {
    lanes: Vec<String>,
    phases: Vec<(String, usize)>,
    /// (lane, column, place in the pile when several share a lane and column) for each step.
    place: Vec<(usize, usize, usize)>,
    columns: usize,
    /// The most steps piled in one spot of each lane.
    pile: Vec<usize>,
}

/// How many columns a table's steps would be laid out in (the layout run on its own, for the fuzzer).
pub fn layout_columns(steps: &[Step]) -> usize {
    plan(steps).columns
}

fn plan(steps: &[Step]) -> Plan {
    let index: HashMap<String, usize> = steps.iter().enumerate().map(|(i, s)| (s.id.to_lowercase(), i)).collect();
    let mut lanes: Vec<String> = Vec::new();
    for s in steps {
        let f = if s.function.trim().is_empty() { "Process".to_string() } else { s.function.trim().to_string() };
        if !lanes.iter().any(|l| l.eq_ignore_ascii_case(&f)) {
            lanes.push(f);
        }
    }
    let lane_of = |s: &Step| {
        let f = if s.function.trim().is_empty() { "Process" } else { s.function.trim() };
        lanes.iter().position(|l| l.eq_ignore_ascii_case(f)).unwrap_or(0)
    };
    // A step with no phase takes the one before it in the table.
    let mut phase_of: Vec<String> = Vec::new();
    let mut last = String::new();
    for s in steps {
        if !s.phase.trim().is_empty() {
            last = s.phase.trim().to_string();
        }
        phase_of.push(last.clone());
    }
    if let Some(first) = phase_of.iter().find(|p| !p.is_empty()).cloned() {
        for p in phase_of.iter_mut().filter(|p| p.is_empty()) {
            *p = first.clone();
        }
    }
    let mut phase_names: Vec<String> = Vec::new();
    for p in phase_of.iter().filter(|p| !p.is_empty()) {
        if !phase_names.iter().any(|x| x.eq_ignore_ascii_case(p)) {
            phase_names.push(p.clone());
        }
    }
    phase_names.truncate(MAX_PHASES);
    let with_phase: Vec<Step> = steps.iter().zip(&phase_of).map(|(s, p)| Step { phase: p.clone(), ..s.clone() }).collect();
    let mut column = vec![0usize; steps.len()];
    let mut phases: Vec<(String, usize)> = Vec::new();
    let columns = if phase_names.is_empty() {
        column = ranks(&with_phase, &index, false);
        column.iter().max().map_or(1, |m| m + 1)
    } else {
        let local = ranks(&with_phase, &index, true);
        let mut start = 0;
        for name in &phase_names {
            let members: Vec<usize> = (0..steps.len()).filter(|&i| phase_of[i].eq_ignore_ascii_case(name)).collect();
            let width = members.iter().map(|&i| local[i]).max().map_or(1, |m| m + 1);
            for &i in &members {
                column[i] = start + local[i];
            }
            phases.push((name.clone(), width));
            start += width;
        }
        // Steps whose phase was cut off (more phases than fit) go in the last one.
        for i in 0..steps.len() {
            if !phase_names.iter().any(|p| p.eq_ignore_ascii_case(&phase_of[i])) {
                column[i] = start.saturating_sub(1);
            }
        }
        start.max(1)
    };
    let mut piles: HashMap<(usize, usize), usize> = HashMap::new();
    let mut place = Vec::new();
    let mut pile = vec![1usize; lanes.len()];
    for (i, s) in steps.iter().enumerate() {
        let lane = lane_of(s);
        let k = piles.entry((lane, column[i])).or_insert(0);
        place.push((lane, column[i], *k));
        *k += 1;
        pile[lane] = pile[lane].max(*k);
    }
    Plan { lanes, phases, place, columns, pile }
}

fn lane_height(pile: usize) -> f32 {
    LANE_MIN_H.max(STACK_STEP * pile as f32 + 36.0)
}

impl App {
    /// The lanes on this page, top to bottom, with their text and bounds.
    fn lanes_on_page(&self) -> Vec<(u64, String, Rect)> {
        let mut v: Vec<(u64, String, Rect)> = self.cur().shapes.iter().filter(|s| s.kind == ShapeKind::Swimlane && s.angle == 0.0).map(|s| (s.id, s.text.trim().to_string(), s.bounds())).collect();
        v.sort_by(|a, b| a.2.min.y.total_cmp(&b.2.min.y));
        v
    }

    fn remove_phase_bands(&mut self) -> usize {
        let is_band = |s: &Shape| data_of(s, PHASE_BAND).is_some();
        let gone: Vec<u64> = self.cur().shapes.iter().filter(|s| is_band(s)).map(|s| s.id).collect();
        let lines: Vec<u64> = self.cur().connectors.iter().filter(|c| c.data.iter().any(|d| d.label == PHASE_BAND)).map(|c| c.id).collect();
        let page = self.cur_mut();
        page.shapes.retain(|s| !gone.contains(&s.id));
        page.connectors.retain(|c| !lines.contains(&c.id));
        gone.len()
    }

    /// Draw the phase bands: a header for each `(name, width)` along the top of the lanes, starting at `x0`, and a dashed separator between phases down to `bottom`.
    fn draw_phase_bands(&mut self, phases: &[(String, f32)], x0: f32, top: f32, bottom: f32) {
        let mut x = x0;
        for (i, (name, w)) in phases.iter().enumerate() {
            let id = self.doc.alloc_id();
            let mut s = Shape::new(id, ShapeKind::Rectangle, pos2(x + w / 2.0, top - PHASE_H / 2.0));
            s.size = vec2(*w, PHASE_H);
            s.text = name.clone();
            s.style.fill = Color32::from_rgb(0xE6, 0xEC, 0xF5);
            s.style.line = Color32::from_rgb(0x8E, 0xA9, 0xC9);
            s.style.text_color = Color32::from_rgb(0x2F, 0x4F, 0x75);
            s.style.bold = true;
            s.style.font_size = 13.0;
            s.data.push(DataField { label: PHASE_BAND.into(), value: name.clone() });
            self.theme_new_shape(&mut s);
            self.cur_mut().shapes.push(s);
            x += w;
            if i + 1 < phases.len() {
                let cid = self.doc.alloc_id();
                let mut c = Connector::new(cid, End::Free(pos2(x, top - PHASE_H)), End::Free(pos2(x, bottom)), Routing::Straight);
                c.end_arrow = ArrowHead::None;
                c.style.pattern = LinePattern::Dash;
                c.style.line = Color32::from_rgb(0x8E, 0xA9, 0xC9);
                c.style.line_width = 1.25;
                c.data.push(DataField { label: PHASE_BAND.into(), value: name.clone() });
                self.cur_mut().connectors.push(c);
            }
        }
    }

    /// Phases across the lanes of this page, equal in width (drag the dashed lines to change that). Names replace phases added before.
    pub fn add_phases(&mut self, names_text: &str) -> Result<usize, String> {
        let names: Vec<String> = names_text.split([',', '\n', ';']).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).take(MAX_PHASES).collect();
        if names.is_empty() {
            return Err("type the names of the phases, separated by commas".into());
        }
        let lanes = self.lanes_on_page();
        if lanes.is_empty() {
            return Err("this page has no lanes: add Swimlanes first (Insert > Swimlane)".into());
        }
        self.checkpoint();
        self.remove_phase_bands();
        let left = lanes.iter().map(|l| l.2.min.x).fold(f32::MAX, f32::min) + SWIMLANE_HEADER;
        let right = lanes.iter().map(|l| l.2.max.x).fold(f32::MIN, f32::max);
        let top = lanes.iter().map(|l| l.2.min.y).fold(f32::MAX, f32::min);
        let w = ((right - left) / names.len() as f32).max(40.0);
        // The bands sit above the lanes: if the top lane is at the very top of the page, everything moves down to make room.
        if top - PHASE_H < 4.0 {
            let by = PHASE_H + 8.0 - top;
            let page = self.cur_mut();
            for s in page.shapes.iter_mut() {
                s.center.y += by;
            }
            for c in page.connectors.iter_mut() {
                for e in [&mut c.from, &mut c.to] {
                    if let End::Free(p) = e {
                        p.y += by;
                    }
                }
                for p in c.waypoints.iter_mut() {
                    p.y += by;
                }
            }
        }
        let lanes = self.lanes_on_page();
        let top = lanes.iter().map(|l| l.2.min.y).fold(f32::MAX, f32::min);
        let bottom = lanes.iter().map(|l| l.2.max.y).fold(f32::MIN, f32::max);
        let phases: Vec<(String, f32)> = names.iter().map(|n| (n.clone(), w)).collect();
        self.draw_phase_bands(&phases, left, top, bottom);
        Ok(names.len())
    }

    fn new_step_shape(&mut self, step: &Step, at: Pos2) -> u64 {
        let id = self.doc.alloc_id();
        let mut s = Shape::new(id, step.kind, at);
        s.text = step.text.clone();
        // A step shape is no bigger than a step needs to be and keeps its kind's usual proportions.
        let d = step.kind.default_size();
        s.size = vec2(d.x.clamp(80.0, 132.0), d.y.clamp(44.0, 72.0));
        s.data.push(DataField { label: STEP_ID.into(), value: step.id.clone() });
        set_data(&mut s, FUNCTION, step.function.trim());
        set_data(&mut s, PHASE, step.phase.trim());
        self.theme_new_shape(&mut s);
        self.cur_mut().shapes.push(s);
        id
    }

    fn join_steps(&mut self, a: u64, b: u64, label: &str) -> u64 {
        let id = self.doc.alloc_id();
        let mut c = Connector::new(id, End::Shape { shape: a }, End::Shape { shape: b }, Routing::RightAngle);
        c.text = label.to_string();
        self.cur_mut().connectors.push(c);
        id
    }

    /// Draw a whole flowchart from the steps on a new set of lanes under whatever is on the page already.
    pub fn build_process_map(&mut self, steps: &[Step]) -> Report {
        let pl = plan(steps);
        let mut report = Report::default();
        self.checkpoint();
        // Below anything already drawn.
        let below = self.cur().shapes.iter().map(|s| s.bounds().max.y).fold(0.0f32, f32::max);
        let phase_h = if pl.phases.is_empty() { 0.0 } else { PHASE_H };
        let top = if below > 0.0 { below + 48.0 } else { MARGIN } + phase_h;
        let lane_x0 = MARGIN;
        let lane_w = SWIMLANE_HEADER + 40.0 + pl.columns as f32 * COL_W;
        let mut lane_top = vec![0.0f32; pl.lanes.len()];
        let mut y = top;
        for (i, name) in pl.lanes.iter().enumerate() {
            let h = lane_height(pl.pile[i]);
            lane_top[i] = y;
            let id = self.doc.alloc_id();
            let mut s = Shape::new(id, ShapeKind::Swimlane, pos2(lane_x0 + lane_w / 2.0, y + h / 2.0));
            s.size = vec2(lane_w, h);
            s.text = name.clone();
            self.theme_new_shape(&mut s);
            self.cur_mut().shapes.push(s);
            y += h;
        }
        let bottom = y;
        let content_x = lane_x0 + SWIMLANE_HEADER + 20.0;
        if !pl.phases.is_empty() {
            let widths: Vec<(String, f32)> = pl.phases.iter().map(|(n, c)| (n.clone(), *c as f32 * COL_W + if n == &pl.phases[0].0 { 20.0 } else { 0.0 })).collect();
            let mut widths = widths;
            if let Some(last) = widths.last_mut() {
                last.1 += 20.0;
            }
            self.draw_phase_bands(&widths, lane_x0 + SWIMLANE_HEADER, top, bottom);
        }
        let mut ids: Vec<u64> = Vec::new();
        for (st, &(lane, col, k)) in steps.iter().zip(&pl.place) {
            let h = lane_height(pl.pile[lane]);
            let piled = pl.pile[lane] as f32;
            let _ = piled;
            let in_pile = steps.iter().zip(&pl.place).filter(|(_, p)| p.0 == lane && p.1 == col).count() as f32;
            let at = pos2(content_x + col as f32 * COL_W + COL_W / 2.0, lane_top[lane] + h / 2.0 + (k as f32 - (in_pile - 1.0) / 2.0) * STACK_STEP);
            ids.push(self.new_step_shape(st, at));
            report.added += 1;
        }
        report.links_added = self.draw_step_lines(steps, &ids, &mut report);
        // The page grows to hold the chart.
        let need = vec2(lane_x0 + lane_w + MARGIN, bottom + MARGIN);
        let size = self.cur().size();
        if need.x > size.x || need.y > size.y {
            self.cur_mut().custom_size = Some(vec2(size.x.max(need.x), size.y.max(need.y)));
            self.need_fit = true;
        }
        report
    }

    fn draw_step_lines(&mut self, steps: &[Step], ids: &[u64], report: &mut Report) -> usize {
        let index: HashMap<String, usize> = steps.iter().enumerate().map(|(i, s)| (s.id.to_lowercase(), i)).collect();
        let mut made = 0;
        for (i, st) in steps.iter().enumerate() {
            for (to, label) in &st.next {
                match index.get(&to.to_lowercase()) {
                    Some(&j) if j != i => {
                        self.join_steps(ids[i], ids[j], label);
                        made += 1;
                    }
                    Some(_) => {}
                    None => report.unknown_next += 1,
                }
            }
        }
        made
    }

    /// The shapes of this page that are steps (they carry a Step ID), by Step ID.
    fn step_shapes(&self) -> HashMap<String, u64> {
        self.cur().shapes.iter().filter_map(|s| data_of(s, STEP_ID).filter(|v| !v.trim().is_empty()).map(|v| (v.trim().to_lowercase(), s.id))).collect()
    }

    /// Bring the drawing in line with the table: steps are found by Step ID; changed text, shape type and lane are applied, new steps are added, and the
    /// lines between steps are made to match the Next Step IDs. Where nothing on the page is a step yet, the whole chart is drawn.
    pub fn sync_process_map(&mut self, steps: &[Step]) -> (Report, bool) {
        let existing = self.step_shapes();
        if existing.is_empty() {
            return (self.build_process_map(steps), true);
        }
        self.checkpoint();
        let mut report = Report::default();
        let mut lanes = self.lanes_on_page();
        let lane_for = |lanes: &[(u64, String, Rect)], f: &str| lanes.iter().find(|l| l.1.eq_ignore_ascii_case(if f.trim().is_empty() { "Process" } else { f.trim() })).map(|l| l.2);
        // A function the drawing has no lane for gets one under the last.
        for st in steps {
            let f = if st.function.trim().is_empty() { "Process" } else { st.function.trim() };
            if lane_for(&lanes, f).is_none() && (!st.function.trim().is_empty() || !lanes.is_empty()) {
                let last = lanes.last().map(|l| l.2);
                let (x_min, w, y) = last.map_or((MARGIN, 900.0, MARGIN), |r| (r.min.x, r.width(), r.max.y));
                let id = self.doc.alloc_id();
                let mut s = Shape::new(id, ShapeKind::Swimlane, pos2(x_min + w / 2.0, y + LANE_MIN_H / 2.0));
                s.size = vec2(w, LANE_MIN_H);
                s.text = f.to_string();
                self.theme_new_shape(&mut s);
                self.cur_mut().shapes.push(s);
                lanes = self.lanes_on_page();
            }
        }
        let index: HashMap<String, usize> = steps.iter().enumerate().map(|(i, s)| (s.id.to_lowercase(), i)).collect();
        let mut ids: Vec<u64> = Vec::new();
        for st in steps {
            let key = st.id.to_lowercase();
            if let Some(&sid) = existing.get(&key) {
                let lane = lane_for(&lanes, &st.function);
                let mut changed = false;
                let mut moved = false;
                if let Some(s) = self.cur_mut().shape_mut(sid) {
                    if s.text != st.text {
                        s.text = st.text.clone();
                        changed = true;
                    }
                    if s.kind != st.kind && !s.kind.is_container() {
                        s.kind = st.kind;
                        changed = true;
                    }
                    if let Some(l) = lane
                        && !l.contains(s.center)
                    {
                        s.center.y = l.center().y;
                        moved = true;
                    }
                    set_data(s, FUNCTION, st.function.trim());
                    set_data(s, PHASE, st.phase.trim());
                }
                report.updated += usize::from(changed);
                report.moved += usize::from(moved);
                ids.push(sid);
            } else {
                // A new step goes in its lane, one column right of the step that leads to it (or at the lane's left), clear of what is there.
                let lane = lane_for(&lanes, &st.function).unwrap_or_else(|| lanes.first().map_or(Rect::from_min_size(pos2(MARGIN, MARGIN), vec2(900.0, LANE_MIN_H)), |l| l.2));
                let pred_x = steps.iter().filter(|p| p.next.iter().any(|(n, _)| n.eq_ignore_ascii_case(&st.id))).filter_map(|p| existing.get(&p.id.to_lowercase())).filter_map(|id| self.cur().shape(*id)).map(|s| s.center.x).fold(f32::MIN, f32::max);
                let mut x = if pred_x > f32::MIN { pred_x + COL_W } else { lane.min.x + SWIMLANE_HEADER + 20.0 + COL_W / 2.0 };
                let y = lane.center().y;
                let blocked = |page: &Page, x: f32| page.shapes.iter().any(|o| o.kind != ShapeKind::Swimlane && Rect::from_center_size(pos2(x, y), vec2(110.0, 60.0)).intersects(o.bounds()));
                let mut guard = 0;
                while blocked(self.cur(), x) && guard < 200 {
                    x += COL_W;
                    guard += 1;
                }
                if x + 80.0 > lane.max.x {
                    // The lanes are not wide enough: every lane grows to hold it.
                    let grow = x + 80.0 - lane.max.x;
                    for s in self.cur_mut().shapes.iter_mut().filter(|s| s.kind == ShapeKind::Swimlane && s.angle == 0.0) {
                        s.size.x += grow;
                        s.center.x += grow / 2.0;
                    }
                }
                ids.push(self.new_step_shape(st, pos2(x, y)));
                report.added += 1;
            }
        }
        // Lines: make the ones between steps match the table.
        let step_ids: HashSet<u64> = ids.iter().copied().collect();
        let mut wanted: Vec<(u64, u64, String)> = Vec::new();
        for (i, st) in steps.iter().enumerate() {
            for (to, label) in &st.next {
                match index.get(&to.to_lowercase()) {
                    Some(&j) if j != i => wanted.push((ids[i], ids[j], label.clone())),
                    Some(_) => {}
                    None => report.unknown_next += 1,
                }
            }
        }
        // A line out of a step the table lists is the table's to decide (even when it leads to a step the table no longer lists); lines out of other shapes are left alone.
        let all_steps: HashSet<u64> = existing.values().copied().chain(ids.iter().copied()).collect();
        let between: Vec<(u64, u64, u64)> = self.cur().connectors.iter().filter_map(|c| Some((c.id, c.from.glued_shape().filter(|s| step_ids.contains(s))?, c.to.glued_shape().filter(|s| all_steps.contains(s))?))).collect();
        let mut keep: HashSet<u64> = HashSet::new();
        let mut covered: HashSet<usize> = HashSet::new();
        for (cid, a, b) in &between {
            if let Some(k) = wanted.iter().enumerate().position(|(k, w)| w.0 == *a && w.1 == *b && !covered.contains(&k)) {
                covered.insert(k);
                keep.insert(*cid);
                let label = wanted[k].2.clone();
                if let Some(c) = self.cur_mut().connectors.iter_mut().find(|c| c.id == *cid)
                    && c.text != label
                {
                    c.text = label;
                    report.updated += 1;
                }
            }
        }
        let drop_ids: Vec<u64> = between.iter().map(|b| b.0).filter(|c| !keep.contains(c)).collect();
        report.links_removed = drop_ids.len();
        self.cur_mut().connectors.retain(|c| !drop_ids.contains(&c.id));
        for (k, (a, b, label)) in wanted.iter().enumerate() {
            if !covered.contains(&k) {
                self.join_steps(*a, *b, label);
                report.links_added += 1;
            }
        }
        report.not_in_table = existing.iter().filter(|(k, _)| !index.contains_key(*k)).count();
        (report, false)
    }

    /// The drawing as a table, one row per step (columns as `parse_table` reads them). Shapes of a hand-drawn flowchart that have no Step ID yet are numbered
    /// first (S1, S2...), in reading order, so that the table and the drawing stay linked from then on.
    pub fn process_table(&mut self) -> (Vec<String>, Vec<Vec<String>>) {
        let lanes = self.lanes_on_page();
        let eligible = |s: &Shape| !matches!(s.kind, ShapeKind::Swimlane | ShapeKind::Container | ShapeKind::Text | ShapeKind::Note | ShapeKind::Callout) && data_of(s, PHASE_BAND).is_none() && s.paths.is_empty();
        let lane_of = |p: Pos2| lanes.iter().find(|l| l.2.contains(p)).map(|l| l.1.clone()).unwrap_or_default();
        let have_ids = self.cur().shapes.iter().any(|s| data_of(s, STEP_ID).is_some_and(|v| !v.trim().is_empty()));
        if !have_ids {
            let mut order: Vec<(u64, f32, f32)> = self.cur().shapes.iter().filter(|s| eligible(s)).map(|s| (s.id, s.center.x, s.center.y)).collect();
            order.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.2.total_cmp(&b.2)));
            let taken: HashSet<String> = HashSet::new();
            let _ = taken;
            self.checkpoint();
            for (n, (id, _, _)) in order.iter().enumerate() {
                if let Some(s) = self.cur_mut().shape_mut(*id) {
                    set_data(s, STEP_ID, &format!("S{}", n + 1));
                }
            }
        }
        let page = self.cur();
        let mut steps: Vec<&Shape> = page.shapes.iter().filter(|s| eligible(s) && data_of(s, STEP_ID).is_some_and(|v| !v.trim().is_empty())).collect();
        steps.sort_by(|a, b| a.center.x.total_cmp(&b.center.x).then(a.center.y.total_cmp(&b.center.y)));
        let id_of: HashMap<u64, String> = steps.iter().map(|s| (s.id, data_of(s, STEP_ID).unwrap_or("").trim().to_string())).collect();
        let headers: Vec<String> = ["Step ID", "Description", "Next Step ID", "Connector Label", "Shape Type", "Function", "Phase"].map(String::from).to_vec();
        let rows = steps
            .iter()
            .map(|s| {
                let out: Vec<(&String, &str)> = page.connectors.iter().filter(|c| c.from.glued_shape() == Some(s.id)).filter_map(|c| Some((id_of.get(&c.to.glued_shape()?)?, c.text.as_str()))).collect();
                let function = lane_of(s.center);
                let function = if function.is_empty() { data_of(s, FUNCTION).unwrap_or("").to_string() } else { function };
                vec![
                    id_of[&s.id].clone(),
                    s.text.replace('\n', " "),
                    out.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>().join(", "),
                    if out.iter().any(|(_, l)| !l.is_empty()) { out.iter().map(|(_, l)| *l).collect::<Vec<_>>().join(" | ") } else { String::new() },
                    kind_word(s.kind).to_string(),
                    function,
                    data_of(s, PHASE).unwrap_or("").to_string(),
                ]
            })
            .collect();
        (headers, rows)
    }

    pub fn open_process_table_dialog(&mut self) {
        let picked = crate::dialog::FileDialog::new().add_filter("Process table", &["xlsx", "xlsm", "xls", "csv", "tsv", "txt"]).pick_file();
        if let Some(p) = picked {
            self.apply_process_table(&p);
        }
    }

    /// Read a table file and draw or sync the process map from it.
    pub fn apply_process_table(&mut self, path: &std::path::Path) {
        let result = crate::datalink::read_table_in(path, "").and_then(|(h, r)| parse_table(&h, &r));
        match result {
            Ok(steps) => {
                let (report, built) = self.sync_process_map(&steps);
                self.feat.process_note = report.said(built);
                self.status = self.feat.process_note.clone();
            }
            Err(e) => {
                self.feat.process_note = format!("Couldn't use the table: {e}");
                self.status = self.feat.process_note.clone();
            }
        }
    }

    pub fn save_process_table_dialog(&mut self) {
        let picked = crate::dialog::FileDialog::new().add_filter("CSV table", &["csv"]).set_file_name("process.csv").save_file();
        if let Some(p) = picked {
            self.save_process_table(&p);
        }
    }

    pub fn save_process_table(&mut self, path: &std::path::Path) {
        let (headers, rows) = self.process_table();
        if rows.is_empty() {
            self.status = "Nothing to save: this page has no flowchart steps".into();
            return;
        }
        let text = to_csv(&headers, &rows);
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        match crate::privacy::write_replacing(path, text.as_bytes()) {
            Ok(()) => {
                self.feat.process_note = format!("Saved {name}: {} steps. Edit it and open it again to update the drawing", rows.len());
                self.status = self.feat.process_note.clone();
            }
            Err(e) => self.status = format!("Couldn't save {name}: {e}"),
        }
    }

    pub fn crossfunc_windows(&mut self, ctx: &egui::Context) {
        if self.feat.phases_open {
            let mut open = true;
            let mut go = false;
            window("Phases").open(&mut open).collapsible(false).resizable(false).default_width(380.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
                ui.label(RichText::new(&*crate::locale::t("Phases are the bands across the lanes of a cross-functional flowchart. Type their names, separated by commas. Drag the dashed lines to change how wide each is.")).size(11.0).color(Color32::from_gray(100)));
                ui.add(egui::TextEdit::singleline(&mut self.feat.phase_names).desired_width(f32::INFINITY).hint_text(&*crate::locale::t("Plan, Build, Run")));
                if ui.add(primary_button(&*crate::locale::t("Add phases to the lanes"))).clicked() {
                    go = true;
                }
                if !self.feat.phase_note.is_empty() {
                    ui.label(RichText::new(&self.feat.phase_note).color(accent_ink()));
                }
            });
            if go {
                let names = self.feat.phase_names.clone();
                match self.add_phases(&names) {
                    Ok(n) => {
                        self.feat.phase_note = format!("Added {n} phase{}", if n == 1 { "" } else { "s" });
                        self.status = self.feat.phase_note.clone();
                    }
                    Err(e) => self.feat.phase_note = format!("Couldn't add phases: {e}"),
                }
            }
            self.feat.phases_open = open;
        }
        if self.feat.process_open {
            let mut open = true;
            let (mut load, mut save) = (false, false);
            window("Process Map from a Table").open(&mut open).collapsible(false).resizable(false).default_width(460.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
                ui.label(RichText::new(&*crate::locale::t("Draw a cross-functional flowchart from a spreadsheet with one row for each step. Open the table again after changing it and the drawing is updated in place; Save Table writes the drawing back out as a table.")).size(11.0).color(Color32::from_gray(100)));
                ui.label(RichText::new(&*crate::locale::t("Columns, by heading: Step ID, Description, Next Step ID (commas between several), Connector Label (| between several), Shape Type (Start, End, Process, Decision, Document, Data, Subprocess...), Function (the lane), Phase.")).size(11.0).color(Color32::from_gray(100)));
                ui.horizontal(|ui| {
                    if ui.add(primary_button(&*crate::locale::t("Open Table..."))).clicked() {
                        load = true;
                    }
                    if ui.button(&*crate::locale::t("Save Table...")).clicked() {
                        save = true;
                    }
                });
                if !self.feat.process_note.is_empty() {
                    ui.label(RichText::new(&self.feat.process_note).color(accent_ink()));
                }
            });
            if load {
                self.open_process_table_dialog();
            }
            if save {
                self.save_process_table_dialog();
            }
            self.feat.process_open = open;
        }
    }
}

/// A table as CSV text: fields with a comma, quote or line break are quoted.
pub fn to_csv(headers: &[String], rows: &[Vec<String>]) -> String {
    let field = |f: &str| {
        // A cell that starts like a formula would run in a spreadsheet: it is stored as plain text.
        let f = if f.starts_with(['=', '+', '-', '@']) { format!("'{f}") } else { f.to_string() };
        if f.contains([',', '"', '\n', '\r']) { format!("\"{}\"", f.replace('"', "\"\"")) } else { f }
    };
    let mut out = headers.iter().map(|h| field(h)).collect::<Vec<_>>().join(",");
    out.push('\n');
    for r in rows {
        out += &r.iter().map(|f| field(f)).collect::<Vec<_>>().join(",");
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(text: &str) -> Vec<Step> {
        let rows = crate::datalink::parse_csv(text);
        parse_table(&rows[0], &rows[1..]).unwrap()
    }

    const T: &str = "Step ID,Description,Next Step ID,Connector Label,Shape Type,Function,Phase\n\
        1,Request received,2,,Start,Sales,Plan\n\
        2,Check credit,\"3, 4\",Approved | Refused,Decision,Finance,Plan\n\
        3,Ship order,5,,Process,Warehouse,Run\n\
        4,Send refusal,5,,Document,Sales,Run\n\
        5,Done,,,End,Sales,Run\n";

    #[test]
    fn a_table_is_read_by_its_headings_and_wrong_ones_say_what_is_wrong() {
        let s = table(T);
        assert_eq!(s.len(), 5);
        assert_eq!(s[1].next, [("3".to_string(), "Approved".to_string()), ("4".to_string(), "Refused".to_string())]);
        assert_eq!((s[0].kind, s[1].kind, s[3].kind, s[4].kind), (ShapeKind::Terminator, ShapeKind::Decision, ShapeKind::Document, ShapeKind::Terminator));
        assert_eq!(s[2].function, "Warehouse");
        // Other headings and capitals read the same.
        let alt = table("STEP,task,NEXT,Lane\nA,Do it,B,Ops\nB,Check,,Ops\n");
        assert_eq!((alt[0].id.as_str(), alt[0].text.as_str(), alt[0].function.as_str(), alt[0].next.len()), ("A", "Do it", "Ops", 1));
        let rows = |t: &str| {
            let r = crate::datalink::parse_csv(t);
            parse_table(&r[0], &r[1..])
        };
        assert!(rows("Name,Value\na,1\n").unwrap_err().contains("Step ID"));
        assert!(rows("Step ID,Description\n1,a\n1,b\n").unwrap_err().contains("used twice"));
        assert!(rows("Step ID,Description\n,a\n").unwrap_err().contains("no Step ID"));
        assert!(rows("Step ID,Description\n").unwrap_err().contains("no steps"));
    }

    #[test]
    fn shape_type_words_map_to_kinds_and_back() {
        for (w, k) in [("Start", ShapeKind::Terminator), ("decision", ShapeKind::Decision), ("Sub-process", ShapeKind::PredefinedProcess), ("Database", ShapeKind::Database), ("Report", ShapeKind::Document), ("", ShapeKind::Process), ("whatever", ShapeKind::Process)] {
            assert_eq!(kind_of(w), k, "{w}");
        }
        for k in [ShapeKind::Terminator, ShapeKind::Decision, ShapeKind::PredefinedProcess, ShapeKind::Document, ShapeKind::Database, ShapeKind::Process, ShapeKind::Data, ShapeKind::Delay] {
            assert_eq!(kind_of(kind_word(k)), k, "{k:?}");
        }
    }

    #[test]
    fn steps_are_laid_out_left_to_right_by_how_far_along_they_are_and_loops_do_not_hang() {
        let s = table("Step ID,Description,Next Step ID,Function\na,A,b,X\nb,B,c,X\nc,C,a,Y\n");
        let pl = plan(&s);
        assert_eq!(pl.lanes, ["X", "Y"]);
        assert_eq!(pl.place.iter().map(|p| p.1).collect::<Vec<_>>(), [0, 1, 2], "the line back to a is a loop, so c is the third column");
        // Two steps with the same lane and column pile up rather than overlap.
        let p2 = plan(&table("Step ID,Description,Next Step ID,Function\na,A,\"b,c\",X\nb,B,,X\nc,C,,X\n"));
        assert_eq!(p2.place[1].1, p2.place[2].1);
        assert_ne!(p2.place[1].2, p2.place[2].2);
        assert_eq!(p2.pile[0], 2);
        // Phases take their steps' columns in order.
        let p3 = plan(&table(T));
        assert_eq!(p3.phases.iter().map(|p| p.0.as_str()).collect::<Vec<_>>(), ["Plan", "Run"]);
        assert!(p3.place[0].1 < p3.place[2].1, "Plan comes before Run");
    }

    fn app_with(steps: &[Step]) -> (App, Report) {
        let mut a = App::with_ctx(&egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        let r = a.build_process_map(steps);
        (a, r)
    }

    #[test]
    fn a_table_draws_lanes_steps_lines_and_phases_that_sit_inside_each_other() {
        let steps = table(T);
        let (a, r) = app_with(&steps);
        assert_eq!((r.added, r.links_added, r.unknown_next), (5, 5, 0));
        let page = a.cur();
        let lanes: Vec<&Shape> = page.shapes.iter().filter(|s| s.kind == ShapeKind::Swimlane).collect();
        assert_eq!(lanes.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["Sales", "Finance", "Warehouse"]);
        for st in &steps {
            let s = page.shapes.iter().find(|s| data_of(s, STEP_ID) == Some(st.id.as_str())).unwrap();
            let lane = lanes.iter().find(|l| l.text == st.function).unwrap();
            assert!(lane.bounds().contains_rect(s.bounds()), "{} sits inside its lane {}", st.id, st.function);
            assert_eq!(s.text, st.text);
        }
        let bands: Vec<&Shape> = page.shapes.iter().filter(|s| data_of(s, PHASE_BAND).is_some()).collect();
        assert_eq!(bands.len(), 2);
        assert_eq!(page.connectors.iter().filter(|c| c.data.iter().any(|d| d.label == PHASE_BAND)).count(), 1, "one separator between two phases");
        assert!(page.connectors.iter().any(|c| c.text == "Refused"));
        // The page grew to hold it.
        let all = page.shapes.iter().fold(Rect::NOTHING, |r, s| r.union(s.bounds()));
        assert!(Rect::from_min_size(Pos2::ZERO, page.size()).contains_rect(all), "everything is on the page");
    }

    #[test]
    fn opening_the_edited_table_again_updates_the_drawing_in_place() {
        let (mut a, _) = app_with(&table(T));
        let id_of = |a: &App, step: &str| a.cur().shapes.iter().find(|s| data_of(s, STEP_ID) == Some(step)).map(|s| s.id).unwrap();
        let ship = id_of(&a, "3");
        // The person moves a shape by hand inside its lane: that stays.
        a.cur_mut().shape_mut(ship).unwrap().center.x += 33.0;
        let moved_x = a.cur().shape(ship).unwrap().center.x;
        let shapes_before = a.cur().shapes.len();
        // Edited table: step 2 renamed, step 4 now belongs to Finance and goes to 3 instead of 5, step 6 is new, step 5 gone from the list.
        let edited = "Step ID,Description,Next Step ID,Connector Label,Shape Type,Function,Phase\n\
            1,Request received,2,,Start,Sales,Plan\n\
            2,Check customer credit,\"3, 4\",Approved | Refused,Decision,Finance,Plan\n\
            3,Ship order,6,,Process,Warehouse,Run\n\
            4,Send refusal,3,,Document,Finance,Run\n\
            6,Invoice,,,Process,Finance,Run\n";
        let (r, built) = a.sync_process_map(&table(edited));
        assert!(!built, "synced in place, not drawn again");
        assert_eq!(r.added, 1, "{r:?}");
        assert_eq!(r.not_in_table, 1, "step 5 is no longer listed but stays: {r:?}");
        assert!(r.moved >= 1, "step 4 changed lane: {r:?}");
        assert!(r.updated >= 1, "step 2 was renamed: {r:?}");
        assert_eq!(a.cur().shapes.len(), shapes_before + 1);
        assert_eq!(a.cur().shape(id_of(&a, "2")).unwrap().text, "Check customer credit");
        assert_eq!(a.cur().shape(ship).unwrap().center.x, moved_x, "a hand-placed shape keeps its place");
        let lane = |a: &App, name: &str| a.cur().shapes.iter().find(|s| s.kind == ShapeKind::Swimlane && s.text == name).unwrap().bounds();
        assert!(lane(&a, "Finance").contains(a.cur().shape(id_of(&a, "4")).unwrap().center), "step 4 moved to the Finance lane");
        let (four, three, five, six) = (id_of(&a, "4"), id_of(&a, "3"), id_of(&a, "5"), id_of(&a, "6"));
        let has = |a: &App, x: u64, y: u64| a.cur().connectors.iter().any(|c| c.from.glued_shape() == Some(x) && c.to.glued_shape() == Some(y));
        assert!(has(&a, four, three), "4 now leads to 3");
        assert!(!has(&a, four, five), "and no longer to 5");
        assert!(has(&a, three, six), "3 leads to the new step");
        // Doing it again changes nothing more.
        let n = a.cur().connectors.len();
        let (again, _) = a.sync_process_map(&table(edited));
        assert_eq!((again.added, again.moved, again.links_added, again.links_removed), (0, 0, 0, 0), "{again:?}");
        assert_eq!(a.cur().connectors.len(), n);
        // One undo takes the whole sync back (the second sync changed nothing, so it left a step of its own that does nothing).
        a.do_undo();
        a.do_undo();
        assert_eq!(a.cur().shapes.len(), shapes_before);
    }

    #[test]
    fn the_drawing_saves_back_out_as_a_table_that_reads_the_same_and_a_hand_drawn_chart_gets_numbered() {
        let (mut a, _) = app_with(&table(T));
        let (h, rows) = a.process_table();
        let text = to_csv(&h, &rows);
        let again = table(&text);
        let original = table(T);
        assert_eq!(again.len(), original.len());
        for o in &original {
            let b = again.iter().find(|s| s.id == o.id).unwrap_or_else(|| panic!("{} came back", o.id));
            assert_eq!((&b.text, b.kind, &b.function), (&o.text, o.kind, &o.function), "{}", o.id);
            let mut got: Vec<_> = b.next.clone();
            let mut want: Vec<_> = o.next.clone();
            got.sort();
            want.sort();
            assert_eq!(got, want, "{}", o.id);
        }
        // A flowchart drawn by hand: three shapes and two lines, no Step IDs.
        let mut b = App::with_ctx(&egui::Context::default(), None, Vec::new(), false);
        b.doc = Document::blank();
        let ids: Vec<u64> = (0..3).map(|i| b.add_shape(ShapeKind::Process, pos2(100.0 + 150.0 * i as f32, 200.0))).collect();
        for w in ids.windows(2) {
            b.join_steps(w[0], w[1], "");
        }
        let (_, rows) = b.process_table();
        assert_eq!(rows.iter().map(|r| r[0].as_str()).collect::<Vec<_>>(), ["S1", "S2", "S3"]);
        assert_eq!(rows[0][2], "S2");
        assert_eq!(rows[2][2], "");
        // And now the table drives the drawing.
        let steps = parse_table(&["Step ID".into(), "Description".into(), "Next Step ID".into()], &rows).unwrap();
        let (r, built) = b.sync_process_map(&steps);
        assert!(!built);
        assert_eq!((r.added, r.links_added, r.links_removed), (0, 0, 0), "{r:?}");
    }

    #[test]
    #[ignore = "writes a picture to the temporary folder"]
    fn preview_process_map() {
        let (a, _) = app_with(&table(T));
        let out = a.output_doc();
        let img = crate::export::render_page(&out.pages[0], &out.images, 1.0).unwrap();
        img.save(std::env::temp_dir().join("dpp_process_map.png")).unwrap();
    }

    #[test]
    fn csv_output_quotes_what_needs_it_and_defuses_spreadsheet_formulas() {
        let out = to_csv(&["A".into(), "B".into()], &[vec!["x, y".into(), "say \"hi\"".into()], vec!["=1+1".into(), "plain".into()]]);
        assert_eq!(out, "A,B\n\"x, y\",\"say \"\"hi\"\"\"\n'=1+1,plain\n");
    }

    #[test]
    fn phases_go_across_the_lanes_replace_each_other_and_need_lanes() {
        let mut a = App::with_ctx(&egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        assert!(a.add_phases("Plan, Build").unwrap_err().contains("no lanes"));
        a.add_shape(ShapeKind::Swimlane, pos2(400.0, 100.0));
        a.add_shape(ShapeKind::Swimlane, pos2(400.0, 300.0));
        assert!(a.add_phases("  , ").is_err());
        assert_eq!(a.add_phases("Plan, Build, Run").unwrap(), 3);
        let count = |a: &App| (a.cur().shapes.iter().filter(|s| data_of(s, PHASE_BAND).is_some()).count(), a.cur().connectors.iter().filter(|c| c.data.iter().any(|d| d.label == PHASE_BAND)).count());
        assert_eq!(count(&a), (3, 2));
        let lanes = a.lanes_on_page();
        let band = a.cur().shapes.iter().find(|s| data_of(s, PHASE_BAND).is_some()).unwrap();
        assert!(band.bounds().max.y <= lanes[0].2.min.y + 0.5, "the bands sit above the top lane");
        assert!(a.cur().shapes.iter().all(|s| s.bounds().min.y >= 0.0), "nothing was pushed off the top of the page");
        // Again with other names: replaced, not doubled.
        assert_eq!(a.add_phases("One, Two").unwrap(), 2);
        assert_eq!(count(&a), (2, 1));
        a.do_undo();
        assert_eq!(count(&a), (3, 2), "undo brings the earlier phases back");
    }
}
