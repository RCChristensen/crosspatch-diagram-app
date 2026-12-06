//! Line roles for sequence diagrams and BPMN: one click gives the selected lines the look their role has (a sequence message is a solid line with a filled
//! arrow, a return is dashed with an open one; a BPMN message flow is dashed with a small circle at its start and an open arrow, an association is dotted),
//! and "Add Message" draws a level message between two selected lifelines at the next free height, glued to each lifeline's side so it stays level when
//! either is moved or stretched. "Check BPMN Flows" reports a message flow inside one pool and a sequence flow that crosses from one pool to another.

use crate::app::*;
use crate::model::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    SequenceMessage,
    SequenceReturn,
    BpmnSequenceFlow,
    BpmnMessageFlow,
    BpmnAssociation,
}

/// The shape data field that records a BPMN line's role (so the check, and a saved file, know it).
pub const FLOW_FIELD: &str = "Flow type";

impl Role {
    pub const ALL: [Role; 5] = [Role::SequenceMessage, Role::SequenceReturn, Role::BpmnSequenceFlow, Role::BpmnMessageFlow, Role::BpmnAssociation];

    pub fn label(self) -> &'static str {
        match self {
            Role::SequenceMessage => "Sequence message",
            Role::SequenceReturn => "Sequence return",
            Role::BpmnSequenceFlow => "BPMN sequence flow",
            Role::BpmnMessageFlow => "BPMN message flow",
            Role::BpmnAssociation => "BPMN association",
        }
    }

    pub fn help(self) -> &'static str {
        match self {
            Role::SequenceMessage => "A straight line with a filled arrow: a call from one lifeline to another",
            Role::SequenceReturn => "A dashed straight line with an open arrow: the answer to a call",
            Role::BpmnSequenceFlow => "A solid line with a filled arrow: the order of work inside one pool",
            Role::BpmnMessageFlow => "A dashed line with a small circle at the start and an open arrow: a message between two pools",
            Role::BpmnAssociation => "A dotted line with no arrows: ties a note or data to an element",
        }
    }

    fn flow_name(self) -> Option<&'static str> {
        match self {
            Role::BpmnSequenceFlow => Some("Sequence flow"),
            Role::BpmnMessageFlow => Some("Message flow"),
            Role::BpmnAssociation => Some("Association"),
            _ => None,
        }
    }

    fn apply(self, c: &mut Connector) {
        let (pattern, start, end) = match self {
            Role::SequenceMessage | Role::BpmnSequenceFlow => (LinePattern::Solid, ArrowHead::None, ArrowHead::Filled),
            Role::SequenceReturn => (LinePattern::Dash, ArrowHead::None, ArrowHead::Open),
            Role::BpmnMessageFlow => (LinePattern::Dash, ArrowHead::Dot, ArrowHead::Open),
            Role::BpmnAssociation => (LinePattern::Dot, ArrowHead::None, ArrowHead::None),
        };
        c.style.pattern = pattern;
        c.start_arrow = start;
        c.end_arrow = end;
        if matches!(self, Role::SequenceMessage | Role::SequenceReturn) {
            c.routing = Routing::Straight;
        }
        c.data.retain(|d| d.label != FLOW_FIELD);
        if let Some(name) = self.flow_name() {
            c.data.push(DataField { label: FLOW_FIELD.into(), value: name.into() });
        }
    }
}

/// The swimlane (pool) a shape sits in, if any: the lane whose box holds the shape's centre.
fn pool_of(page: &Page, id: u64) -> Option<u64> {
    let s = page.shape(id)?;
    page.shapes.iter().filter(|p| p.kind == ShapeKind::Swimlane && p.id != id).find(|p| p.bounds().contains(s.center)).map(|p| p.id)
}

/// What is wrong with the BPMN lines of a page: a message flow between two shapes in the same pool, and a sequence flow between different pools.
pub fn bpmn_problems(page: &Page) -> Vec<String> {
    let name = |id: u64| page.shape(id).map(|s| s.text.lines().next().unwrap_or("").trim().to_string()).filter(|t| !t.is_empty()).unwrap_or_else(|| "a shape".into());
    let mut out = Vec::new();
    for c in &page.connectors {
        let Some(role) = c.data.iter().find(|d| d.label == FLOW_FIELD).map(|d| d.value.as_str()) else { continue };
        let (Some(a), Some(b)) = (c.from.glued_shape(), c.to.glued_shape()) else { continue };
        let (pa, pb) = (pool_of(page, a), pool_of(page, b));
        match role {
            "Message flow" if pa.is_some() && pa == pb => out.push(format!("The message flow from {} to {} stays inside one pool: a message goes between pools", name(a), name(b))),
            "Sequence flow" if pa != pb && (pa.is_some() || pb.is_some()) => out.push(format!("The sequence flow from {} to {} crosses from one pool to another: use a message flow", name(a), name(b))),
            _ => {}
        }
    }
    out
}

impl App {
    /// Give the selected lines a role's look.
    pub fn set_line_role(&mut self, role: Role) {
        let ids = self.selected_conns();
        if ids.is_empty() {
            self.status = format!("{}: select one or more lines first", role.label());
            return;
        }
        self.checkpoint();
        for id in &ids {
            if let Some(c) = self.cur_mut().connectors.iter_mut().find(|c| c.id == *id) {
                role.apply(c);
            }
        }
        self.status = format!("{} line{} set to {}", ids.len(), if ids.len() == 1 { "" } else { "s" }, role.label());
    }

    /// Draw a level message (or its dashed return) between the two selected lifelines at the next free height.
    pub fn add_sequence_message(&mut self, ret: bool) {
        let ids = self.selected_shapes();
        if ids.len() != 2 {
            self.status = "Add Message: select the two lifelines first".into();
            return;
        }
        let page = self.cur();
        let (Some(a), Some(b)) = (page.shape(ids[0]).cloned(), page.shape(ids[1]).cloned()) else { return };
        // From the left lifeline to the right one for a message, back for a return.
        let (from, to) = if (a.center.x <= b.center.x) != ret { (a, b) } else { (b, a) };
        // The next free height: below the lowest message already between these two, else a little under the heads.
        let between = |c: &Connector| matches!((c.from.glued_shape(), c.to.glued_shape()), (Some(x), Some(y)) if (x == from.id && y == to.id) || (x == to.id && y == from.id));
        let top = from.bounds().min.y.max(to.bounds().min.y);
        let bottom = from.bounds().max.y.min(to.bounds().max.y);
        let lowest = page.connectors.iter().filter(|c| between(c)).filter_map(|c| page.connector_path(c).first().map(|p| p.y)).fold(top + 20.0, f32::max);
        let y = (lowest + 40.0).min(bottom - 10.0);
        if bottom <= top + 30.0 {
            self.status = "Add Message: the lifelines do not overlap in height".into();
            return;
        }
        let side = if from.center.x <= to.center.x { 0.5 } else { -0.5 };
        let spot = |s: &Shape, fx: f32| End::Edge { shape: s.id, fx, fy: ((y - s.center.y) / s.size.y.max(1.0)).clamp(-0.5, 0.5) };
        let cid = self.doc.alloc_id();
        let mut c = Connector::new(cid, spot(&from, side), spot(&to, -side), Routing::Straight);
        c.text = if ret { "return".into() } else { "message()".into() };
        (if ret { Role::SequenceReturn } else { Role::SequenceMessage }).apply(&mut c);
        self.checkpoint();
        self.cur_mut().connectors.push(c);
        self.selection = vec![Sel::Conn(cid)];
        self.status = if ret { "Added a return message" } else { "Added a message: type its text with F2" }.into();
    }

    /// Report the BPMN lines that break the pool rules.
    pub fn check_bpmn_flows(&mut self) {
        let problems = bpmn_problems(self.cur());
        self.status = match problems.len() {
            0 => "BPMN flows: no problems (lines set with Line Roles are checked against the pools)".into(),
            n => format!("BPMN flows: {n} problem{}: {}{}", if n == 1 { "" } else { "s" }, problems[0], if n > 1 { format!(" (and {} more)", n - 1) } else { String::new() }),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};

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

    #[test]
    fn messages_between_lifelines_are_level_glued_and_stack_downwards() {
        let mut a = app();
        let (l1, l2) = (lifeline(&mut a, 200.0), lifeline(&mut a, 500.0));
        a.selection = vec![Sel::Shape(l1), Sel::Shape(l2)];
        a.add_sequence_message(false);
        a.selection = vec![Sel::Shape(l1), Sel::Shape(l2)];
        a.add_sequence_message(false);
        a.selection = vec![Sel::Shape(l1), Sel::Shape(l2)];
        a.add_sequence_message(true);
        let cs = &a.cur().connectors;
        assert_eq!(cs.len(), 3);
        let ys: Vec<f32> = cs.iter().map(|c| a.cur().connector_path(c)[0].y).collect();
        assert!(ys[0] < ys[1] && ys[1] < ys[2], "each is lower than the last: {ys:?}");
        for c in cs {
            let p = a.cur().connector_path(c);
            assert!((p[0].y - p.last().unwrap().y).abs() < 0.5, "level: {p:?}");
        }
        // The first goes left to right with a filled arrow; the return goes back, dashed, with an open arrow.
        assert!(a.cur().connector_path(&cs[0])[0].x < 300.0);
        assert_eq!((cs[0].end_arrow, cs[0].style.pattern), (ArrowHead::Filled, LinePattern::Solid));
        assert!(a.cur().connector_path(&cs[2])[0].x > 300.0);
        assert_eq!((cs[2].end_arrow, cs[2].style.pattern), (ArrowHead::Open, LinePattern::Dash));
        // With no lifelines selected it says so.
        a.selection.clear();
        a.add_sequence_message(false);
        assert!(a.status.contains("select the two lifelines"));
    }

    #[test]
    fn roles_set_the_look_and_the_bpmn_check_knows_pools() {
        let mut a = app();
        let mut pools = Vec::new();
        for (i, y) in [200.0f32, 500.0].iter().enumerate() {
            let id = a.doc.alloc_id();
            let mut s = Shape::new(id, ShapeKind::Swimlane, pos2(500.0, *y));
            s.size = vec2(800.0, 200.0);
            s.text = format!("Pool {i}");
            a.cur_mut().shapes.push(s);
            pools.push(id);
        }
        let task = |a: &mut App, x: f32, y: f32, t: &str| {
            let id = a.doc.alloc_id();
            let mut s = Shape::new(id, ShapeKind::Rectangle, pos2(x, y));
            s.text = t.into();
            a.cur_mut().shapes.push(s);
            id
        };
        let (t1, t2, t3) = (task(&mut a, 300.0, 200.0, "Order"), task(&mut a, 600.0, 200.0, "Pack"), task(&mut a, 450.0, 500.0, "Ship"));
        let line = |a: &mut App, f: u64, t: u64| {
            let id = a.doc.alloc_id();
            a.cur_mut().connectors.push(Connector::new(id, End::Shape { shape: f }, End::Shape { shape: t }, Routing::RightAngle));
            id
        };
        let (same, across) = (line(&mut a, t1, t2), line(&mut a, t1, t3));
        // A message flow inside one pool, and a sequence flow across pools, are the two mistakes.
        a.selection = vec![Sel::Conn(same)];
        a.set_line_role(Role::BpmnMessageFlow);
        a.selection = vec![Sel::Conn(across)];
        a.set_line_role(Role::BpmnSequenceFlow);
        let c = a.cur().connector(same).unwrap();
        assert_eq!((c.style.pattern, c.start_arrow, c.end_arrow), (LinePattern::Dash, ArrowHead::Dot, ArrowHead::Open));
        assert_eq!(bpmn_problems(a.cur()).len(), 2, "{:?}", bpmn_problems(a.cur()));
        // Swapped round, both are fine.
        a.selection = vec![Sel::Conn(same)];
        a.set_line_role(Role::BpmnSequenceFlow);
        a.selection = vec![Sel::Conn(across)];
        a.set_line_role(Role::BpmnMessageFlow);
        assert!(bpmn_problems(a.cur()).is_empty());
        a.check_bpmn_flows();
        assert!(a.status.contains("no problems"));
        // With no line selected a role says so.
        a.selection.clear();
        a.set_line_role(Role::BpmnAssociation);
        assert!(a.status.contains("select one or more lines"));
    }
}
