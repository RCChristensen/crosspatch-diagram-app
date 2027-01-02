// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Two finishing touches for process and sequence diagrams.
//!
//! **Boundary events** (BPMN): a small circle on the edge of a task, for something that can happen while the task is running (a timer runs out, an error, a
//! message arrives). It is grouped with its task so it moves with it, and Check BPMN Flows reports a boundary event that has a line coming into it (only lines
//! leaving it make sense) or none leaving it (where does the work go when it happens?). A dashed ring means the task carries on (non-interrupting).
//!
//! **Activation bars** (sequence diagrams): the thin bar on a lifeline for as long as it is busy: from the call that reaches it to the dashed return it sends
//! back. Bars are drawn from the messages, and they follow them: they are worked out again when a message is added or moved or a lifeline moves.

use crate::app::*;
use crate::model::*;
use eframe::egui::{Color32, pos2, vec2};
use std::collections::BTreeSet;

/// Shape-data labels that mark the shapes these features made.
pub const BOUNDARY: &str = "Boundary event";
pub const ATTACHED_TO: &str = "Attached to";
pub const ACTIVATION: &str = "Activation bar";

/// The kinds of boundary event, with the letter written inside the circle.
pub const EVENT_KINDS: [(&str, &str); 5] = [("Timer", "T"), ("Message", "M"), ("Error", "E"), ("Signal", "S"), ("Escalation", "^")];

const EVENT_SIZE: f32 = 28.0;
const EVENT_GAP: f32 = 34.0;
const BAR_W: f32 = 12.0;
const BAR_NEST: f32 = 6.0;
const BAR_MIN_H: f32 = 20.0;

fn field<'a>(s: &'a Shape, label: &str) -> Option<&'a str> {
    s.data.iter().find(|d| d.label == label).map(|d| d.value.as_str())
}

/// What is wrong with the boundary events of a page (added to Check BPMN Flows).
pub fn boundary_problems(page: &Page) -> Vec<String> {
    let mut out = Vec::new();
    for e in page.shapes.iter().filter(|s| field(s, BOUNDARY).is_some()) {
        let kind = field(e, BOUNDARY).unwrap_or("").to_string();
        let host = field(e, ATTACHED_TO).and_then(|v| v.parse::<u64>().ok()).and_then(|id| page.shape(id)).map(crate::model::name_of).unwrap_or_else(|| "a task".into());
        if page.connectors.iter().any(|c| c.to.glued_shape() == Some(e.id)) {
            out.push(format!("The {kind} boundary event on {host} has a line coming into it: an event on the edge of a task only has lines leaving it"));
        }
        if !page.connectors.iter().any(|c| c.from.glued_shape() == Some(e.id)) {
            out.push(format!("The {kind} boundary event on {host} has no line leaving it: where does the work go when it happens?"));
        }
    }
    out
}

/// The heights at which a lifeline is busy: each call that reaches it paired with the dashed return it sends back (calls inside calls nest), as (top, bottom, depth).
fn bar_spans(page: &Page, lifeline: u64) -> Vec<(f32, f32, usize)> {
    // (height, is a call that arrives)
    let mut events: Vec<(f32, bool)> = Vec::new();
    for c in &page.connectors {
        let path = page.connector_path(c);
        let dashed = c.style.pattern == LinePattern::Dash;
        if c.to.glued_shape() == Some(lifeline) && c.from.glued_shape() != Some(lifeline) && !dashed
            && let Some(p) = path.last()
        {
            events.push((p.y, true));
        } else if c.from.glued_shape() == Some(lifeline) && c.to.glued_shape() != Some(lifeline) && dashed
            && let Some(p) = path.first()
        {
            events.push((p.y, false));
        }
    }
    events.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut spans = Vec::new();
    let mut open: Vec<f32> = Vec::new();
    for (y, call) in events {
        if call {
            open.push(y);
        } else if let Some(top) = open.pop() {
            spans.push((top, y, open.len()));
        }
    }
    // A call that is never answered keeps the lifeline busy for a short while.
    for (k, top) in open.into_iter().enumerate() {
        spans.push((top, top + 36.0, k));
    }
    spans.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
    spans
}

impl App {
    /// Put a boundary event on the edge of every selected task. Returns how many were added.
    pub fn add_boundary_event(&mut self, kind: &str, interrupting: bool) -> usize {
        let Some(&(kind_name, letter)) = EVENT_KINDS.iter().find(|(k, _)| k.eq_ignore_ascii_case(kind)) else { return 0 };
        let page = self.cur();
        let hosts: Vec<u64> = self
            .selected_shapes()
            .into_iter()
            .filter(|id| page.shape(*id).is_some_and(|s| !s.kind.is_container() && !matches!(s.kind, ShapeKind::Swimlane | ShapeKind::Text | ShapeKind::Note) && field(s, BOUNDARY).is_none() && field(s, ACTIVATION).is_none()))
            .collect();
        if hosts.is_empty() {
            self.status = "Boundary event: select the task to put it on first".into();
            return 0;
        }
        self.checkpoint();
        let mut made = Vec::new();
        for host_id in hosts {
            let Some(host) = self.cur().shape(host_id).cloned() else { continue };
            let already = self.cur().shapes.iter().filter(|s| field(s, ATTACHED_TO).and_then(|v| v.parse::<u64>().ok()) == Some(host_id) && field(s, BOUNDARY).is_some()).count();
            let b = host.bounds();
            let x = (b.max.x - 22.0 - already as f32 * EVENT_GAP).max(b.min.x + EVENT_SIZE / 2.0);
            let id = self.doc.alloc_id();
            let mut e = Shape::new(id, ShapeKind::Circle, pos2(x, b.max.y));
            e.size = vec2(EVENT_SIZE, EVENT_SIZE);
            e.text = letter.to_string();
            e.style.fill = Color32::WHITE;
            e.style.line = Color32::from_rgb(0x2F, 0x4F, 0x75);
            e.style.line_width = 2.0;
            e.style.text_color = Color32::from_rgb(0x2F, 0x4F, 0x75);
            e.style.font_size = 11.0;
            e.style.bold = true;
            if !interrupting {
                e.style.pattern = LinePattern::Dash;
            }
            e.data.push(DataField { label: BOUNDARY.into(), value: if interrupting { kind_name.to_string() } else { format!("{kind_name} (non-interrupting)") } });
            e.data.push(DataField { label: ATTACHED_TO.into(), value: host_id.to_string() });
            self.theme_new_shape(&mut e);
            // It moves with its task: they share a group (the task's own, when it has one).
            let g = match host.group {
                Some(g) => g,
                None => {
                    let g = self.doc.alloc_id();
                    if let Some(h) = self.cur_mut().shape_mut(host_id) {
                        h.group = Some(g);
                    }
                    g
                }
            };
            e.group = Some(g);
            self.cur_mut().shapes.push(e);
            made.push(id);
        }
        self.selection = made.iter().map(|i| Sel::Shape(*i)).collect();
        self.status = format!("Added {} {kind_name} boundary event{}: draw its line out to where the work goes", made.len(), if made.len() == 1 { "" } else { "s" });
        made.len()
    }

    /// The lifelines that bars are drawn for: the selected shapes, or else every tall thin shape that a call arrives at.
    fn lifelines_for_bars(&self) -> Vec<u64> {
        let page = self.cur();
        let selected: Vec<u64> = self.selected_shapes().into_iter().filter(|id| page.shape(*id).is_some_and(|s| field(s, ACTIVATION).is_none())).collect();
        if !selected.is_empty() {
            return selected;
        }
        page.shapes
            .iter()
            .filter(|s| field(s, ACTIVATION).is_none() && s.size.y >= s.size.x * 3.0 && page.connectors.iter().any(|c| c.to.glued_shape() == Some(s.id)))
            .map(|s| s.id)
            .collect()
    }

    /// Make the bars of one lifeline match its messages, reusing the bars it has (top to bottom) and adding or removing the difference. Says whether anything changed.
    fn sync_bars_of(&mut self, lifeline: u64) -> bool {
        let Some(l) = self.cur().shape(lifeline).cloned() else { return false };
        let spans = bar_spans(self.cur(), lifeline);
        let tag = lifeline.to_string();
        let mut existing: Vec<u64> = self.cur().shapes.iter().filter(|s| field(s, ACTIVATION) == Some(tag.as_str())).map(|s| s.id).collect();
        existing.sort_by(|a, b| {
            let (sa, sb) = (self.cur().shape(*a).map_or(0.0, |s| s.bounds().min.y), self.cur().shape(*b).map_or(0.0, |s| s.bounds().min.y));
            sa.total_cmp(&sb)
        });
        let mut changed = false;
        for (i, (top, bottom, depth)) in spans.iter().enumerate() {
            let h = (bottom - top).max(BAR_MIN_H);
            let center = pos2(l.center.x + *depth as f32 * BAR_NEST, top + h / 2.0);
            match existing.get(i) {
                Some(&id) => {
                    if let Some(s) = self.cur_mut().shape_mut(id)
                        && (s.center.distance(center) > 0.01 || (s.size.y - h).abs() > 0.01)
                    {
                        s.center = center;
                        s.size = vec2(BAR_W, h);
                        changed = true;
                    }
                }
                None => {
                    let id = self.doc.alloc_id();
                    let mut s = Shape::new(id, ShapeKind::Rectangle, center);
                    s.size = vec2(BAR_W, h);
                    s.style.fill = Color32::from_rgb(0xFF, 0xFF, 0xFF);
                    s.style.line = Color32::from_rgb(0x2F, 0x4F, 0x75);
                    s.style.line_width = 1.5;
                    s.text.clear();
                    s.data.push(DataField { label: ACTIVATION.into(), value: tag.clone() });
                    self.theme_new_shape(&mut s);
                    self.cur_mut().shapes.push(s);
                    changed = true;
                }
            }
        }
        if existing.len() > spans.len() {
            let gone: Vec<u64> = existing[spans.len()..].to_vec();
            self.cur_mut().shapes.retain(|s| !gone.contains(&s.id));
            changed = true;
        }
        changed
    }

    /// Draw activation bars on the selected lifelines (or on every lifeline that is called, when none is selected). Returns how many bars there are afterwards.
    pub fn add_activation_bars(&mut self) -> usize {
        let lifelines = self.lifelines_for_bars();
        if lifelines.is_empty() {
            self.status = "Activation bars: select a lifeline (a tall thin shape that messages arrive at) first".into();
            return 0;
        }
        self.checkpoint();
        let mut changed = false;
        for l in &lifelines {
            changed |= self.sync_bars_of(*l);
        }
        let total: usize = lifelines.iter().map(|l| self.cur().shapes.iter().filter(|s| field(s, ACTIVATION) == Some(l.to_string().as_str())).count()).sum();
        if !changed {
            self.undo.pop();
        }
        self.status = if total == 0 { "Activation bars: no message arrives at this lifeline yet".into() } else { format!("{total} activation bar{} drawn from the messages; they follow the messages when these move", if total == 1 { "" } else { "s" }) };
        total
    }

    /// After an edit: work the bars of every lifeline that has some out again, so they stay with the messages. Nothing happens on a page with no bars.
    pub fn refresh_activation_bars(&mut self) {
        let tags: BTreeSet<u64> = self.cur().shapes.iter().filter_map(|s| field(s, ACTIVATION).and_then(|v| v.parse().ok())).collect();
        if tags.is_empty() {
            return;
        }
        let mut changed = false;
        for l in tags {
            if self.cur().shape(l).is_some() {
                changed |= self.sync_bars_of(l);
            } else {
                // The lifeline is gone: its bars go with it.
                let tag = l.to_string();
                let before = self.cur().shapes.len();
                self.cur_mut().shapes.retain(|s| field(s, ACTIVATION) != Some(tag.as_str()));
                changed |= self.cur().shapes.len() != before;
            }
        }
        if changed {
            self.mark_changed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lineroles::Role;

    fn app() -> App {
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        a
    }

    fn lifeline(a: &mut App, x: f32) -> u64 {
        let id = a.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Rectangle, pos2(x, 300.0));
        s.size = vec2(10.0, 240.0);
        a.cur_mut().shapes.push(s);
        id
    }

    fn bars(a: &App, l: u64) -> Vec<Shape> {
        let mut v: Vec<Shape> = a.cur().shapes.iter().filter(|s| field(s, ACTIVATION) == Some(l.to_string().as_str())).cloned().collect();
        v.sort_by(|x, y| x.bounds().min.y.total_cmp(&y.bounds().min.y));
        v
    }

    fn call_and_return(a: &mut App, l1: u64, l2: u64) {
        for ret in [false, false, true] {
            a.selection = vec![Sel::Shape(l1), Sel::Shape(l2)];
            a.add_sequence_message(ret);
        }
    }

    #[test]
    fn a_boundary_event_sits_on_the_task_edge_moves_with_it_and_is_checked() {
        let mut a = app();
        let task = a.add_shape(ShapeKind::Process, pos2(300.0, 200.0));
        let other = a.add_shape(ShapeKind::Process, pos2(500.0, 200.0));
        a.selection = vec![Sel::Shape(task)];
        assert_eq!(a.add_boundary_event("timer", true), 1);
        a.selection = vec![Sel::Shape(task)];
        assert_eq!(a.add_boundary_event("Error", false), 1);
        assert_eq!(a.add_boundary_event("Nonsense", true), 0);
        let events: Vec<Shape> = a.cur().shapes.iter().filter(|s| field(s, BOUNDARY).is_some()).cloned().collect();
        assert_eq!(events.len(), 2);
        let host = a.cur().shape(task).unwrap().clone();
        for e in &events {
            assert!((e.center.y - host.bounds().max.y).abs() < 0.01, "on the bottom edge");
            assert!(e.center.x > host.bounds().min.x && e.center.x < host.bounds().max.x, "inside the task's width");
            assert_eq!(e.group, host.group, "grouped with the task, so it moves with it");
        }
        assert!((events[0].center.x - events[1].center.x).abs() >= EVENT_GAP - 0.01, "two events don't sit on each other");
        assert_eq!(events[1].style.pattern, LinePattern::Dash, "non-interrupting is a dashed ring");
        assert!(field(&events[1], BOUNDARY).unwrap().contains("non-interrupting"));
        // Check BPMN Flows: events with no line out are reported; with one out they are fine; a line into one is reported.
        assert_eq!(boundary_problems(a.cur()).len(), 2);
        let (e0, e1) = (events[0].id, events[1].id);
        for e in [e0, e1] {
            let cid = a.doc.alloc_id();
            a.cur_mut().connectors.push(Connector::new(cid, End::Shape { shape: e }, End::Shape { shape: other }, Routing::RightAngle));
        }
        assert!(boundary_problems(a.cur()).is_empty());
        let cid = a.doc.alloc_id();
        a.cur_mut().connectors.push(Connector::new(cid, End::Shape { shape: other }, End::Shape { shape: e0 }, Routing::RightAngle));
        let p = boundary_problems(a.cur());
        assert_eq!(p.len(), 1);
        assert!(p[0].contains("coming into it"), "{p:?}");
        a.check_bpmn_flows();
        assert!(a.status.contains("problem"), "{}", a.status);
        // Select the task alone and nothing to attach to: a message, not a crash.
        a.selection.clear();
        assert_eq!(a.add_boundary_event("Timer", true), 0);
        assert!(a.status.contains("select the task"));
        // A task already in a group shares it.
        let t2 = a.add_shape(ShapeKind::Process, pos2(300.0, 400.0));
        let t3 = a.add_shape(ShapeKind::Process, pos2(500.0, 400.0));
        a.selection = vec![Sel::Shape(t2), Sel::Shape(t3)];
        a.group();
        let g = a.cur().shape(t2).unwrap().group;
        a.selection = vec![Sel::Shape(t2)];
        a.add_boundary_event("Message", true);
        let ev = a.cur().shapes.iter().rev().find(|s| field(s, BOUNDARY).is_some_and(|v| v == "Message")).unwrap();
        assert_eq!(ev.group, g);
    }

    #[test]
    fn activation_bars_run_from_each_call_to_its_return_nest_and_follow_the_messages() {
        let mut a = app();
        let (l1, l2) = (lifeline(&mut a, 200.0), lifeline(&mut a, 500.0));
        // Two calls from l1 to l2, then one return from l2.
        call_and_return(&mut a, l1, l2);
        a.selection = vec![Sel::Shape(l2)];
        assert_eq!(a.add_activation_bars(), 2, "two calls arrived, one return left: a nested pair");
        let b = bars(&a, l2);
        assert_eq!(b.len(), 2);
        let ys = |s: &Shape| (s.bounds().min.y, s.bounds().max.y);
        // The return answers the later call, so the inner bar is the short one, and the other waits (unanswered) a short time.
        assert!(b.iter().all(|s| (s.center.x - 500.0).abs() < 20.0 && s.size.x == BAR_W));
        assert!(b[0].bounds().min.y < b[1].bounds().min.y);
        // The lifeline that only sends has no bars from this command.
        assert!(bars(&a, l1).is_empty());
        // Move the return message down: the bar follows after the refresh the mouse release makes.
        let ret = a.cur().connectors.iter().find(|c| c.style.pattern == LinePattern::Dash).unwrap().id;
        let before = ys(&bars(&a, l2)[1]);
        {
            let l2s = a.cur().shape(l2).unwrap().clone();
            let c = a.cur_mut().connectors.iter_mut().find(|c| c.id == ret).unwrap();
            c.from = End::Edge { shape: l2, fx: -0.5, fy: ((l2s.center.y + 100.0 - l2s.center.y) / l2s.size.y).clamp(-0.5, 0.5) };
        }
        a.refresh_activation_bars();
        let after = ys(&bars(&a, l2)[1]);
        assert!(after.1 > before.1 + 20.0, "the bar grew down with the return: {before:?} -> {after:?}");
        // Nothing moved: nothing changes, and nothing is marked as edited.
        a.dirty = false;
        a.refresh_activation_bars();
        assert!(!a.dirty);
        // Delete the lifeline: its bars go with it. A page with no bars is left alone.
        a.cur_mut().shapes.retain(|s| s.id != l2);
        a.refresh_activation_bars();
        assert!(bars(&a, l2).is_empty());
        let mut plain = app();
        plain.refresh_activation_bars();
        assert!(!plain.dirty);
        let _ = Role::SequenceMessage;
    }

    #[test]
    #[ignore = "writes a picture to the temporary folder"]
    fn preview_boundary_events_and_bars() {
        let mut a = app();
        let (l1, l2) = (lifeline(&mut a, 200.0), lifeline(&mut a, 500.0));
        call_and_return(&mut a, l1, l2);
        a.selection = vec![Sel::Shape(l2)];
        a.add_activation_bars();
        let task = a.add_shape(ShapeKind::Process, pos2(800.0, 200.0));
        let next = a.add_shape(ShapeKind::Process, pos2(1000.0, 360.0));
        a.selection = vec![Sel::Shape(task)];
        a.add_boundary_event("Timer", true);
        a.selection = vec![Sel::Shape(task)];
        a.add_boundary_event("Error", false);
        let ev = a.cur().shapes.iter().find(|s| field(s, BOUNDARY).is_some()).unwrap().id;
        let cid = a.doc.alloc_id();
        a.cur_mut().connectors.push(Connector::new(cid, End::Shape { shape: ev }, End::Shape { shape: next }, Routing::RightAngle));
        let out = a.output_doc();
        let img = crate::export::render_page(&out.pages[0], &out.images, 1.0).unwrap();
        img.save(std::env::temp_dir().join("dpp_fx_preview.png")).unwrap();
    }

    #[test]
    fn with_no_lifeline_selected_every_called_lifeline_gets_its_bars_and_the_empty_cases_say_so() {
        let mut a = app();
        a.selection.clear();
        assert_eq!(a.add_activation_bars(), 0);
        assert!(a.status.contains("select a lifeline"), "{}", a.status);
        let (l1, l2) = (lifeline(&mut a, 200.0), lifeline(&mut a, 500.0));
        a.selection = vec![Sel::Shape(l1), Sel::Shape(l2)];
        a.add_sequence_message(false);
        a.selection.clear();
        assert_eq!(a.add_activation_bars(), 1, "only l2 is called");
        assert_eq!(bars(&a, l2).len(), 1);
        // Asked again: nothing more is added and no empty undo step is left.
        let undo = a.undo.len();
        a.selection.clear();
        assert_eq!(a.add_activation_bars(), 1);
        assert_eq!(a.undo.len(), undo);
        assert_eq!(bars(&a, l2).len(), 1);
    }
}
