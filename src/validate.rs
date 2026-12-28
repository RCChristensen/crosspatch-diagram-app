// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Diagram rules: rules of your own that Check Diagram tests the page against, such as "every decision has
//! at least two lines out", "every switch has an IP address", "no shape stands alone" or "no two shapes
//! have the same label". Problems are listed (click one to select the shape) and outlined in red on the page.
//! Rules belong to the page and are kept in the .diagram file and, hidden, in the .vsdx file.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Align2, Color32, RichText, Stroke};
use serde::{Deserialize, Serialize};

/// Most rules a page keeps.
pub const MAX_RULES: usize = 40;
/// Most problems listed (a page of thousands of faults is cut off, and says so).
pub const MAX_ISSUES: usize = 500;

/// Which shapes a rule is about.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Applies {
    /// Every shape that is not a container, note or text box.
    Any,
    Kind(ShapeKind),
    /// Shapes whose data field has this value.
    Data { field: String, value: String },
    /// Shapes whose label contains these words.
    Text(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Test {
    /// At least this many lines touch it.
    MinLines,
    MaxLines,
    /// Lines starting at it.
    MinOut,
    MaxOut,
    /// Lines ending at it.
    MinIn,
    MaxIn,
    /// Has a value in this data field.
    NeedsField,
    /// Does not have this value in the field.
    ForbidsValue,
    NeedsLabel,
    /// No other shape has the same label.
    UniqueLabel,
}

impl Test {
    pub const ALL: [Test; 10] = [Test::MinLines, Test::MaxLines, Test::MinOut, Test::MaxOut, Test::MinIn, Test::MaxIn, Test::NeedsField, Test::ForbidsValue, Test::NeedsLabel, Test::UniqueLabel];

    pub fn label(self) -> &'static str {
        match self {
            Test::MinLines => "has at least N lines",
            Test::MaxLines => "has at most N lines",
            Test::MinOut => "has at least N lines going out",
            Test::MaxOut => "has at most N lines going out",
            Test::MinIn => "has at least N lines coming in",
            Test::MaxIn => "has at most N lines coming in",
            Test::NeedsField => "has a value in the field",
            Test::ForbidsValue => "does not have the value in the field",
            Test::NeedsLabel => "has a label",
            Test::UniqueLabel => "has a label no other shape has",
        }
    }

    fn uses_n(self) -> bool {
        matches!(self, Test::MinLines | Test::MaxLines | Test::MinOut | Test::MaxOut | Test::MinIn | Test::MaxIn)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub applies: Applies,
    pub test: Test,
    #[serde(default)]
    pub n: u32,
    /// The data field (for the field tests).
    #[serde(default)]
    pub field: String,
    /// The value (for "does not have the value").
    #[serde(default)]
    pub value: String,
}

impl Rule {
    pub fn new(applies: Applies, test: Test) -> Self {
        Rule { applies, test, n: 1, field: String::new(), value: String::new() }
    }

    /// The rule in plain words.
    pub fn describe(&self) -> String {
        let who = match &self.applies {
            Applies::Any => "Every shape".to_string(),
            Applies::Kind(k) => format!("Every {}", k.label().to_lowercase()),
            Applies::Data { field, value } => format!("Every shape whose {field} is {value}"),
            Applies::Text(t) => format!("Every shape with \"{t}\" in its label"),
        };
        let what = match self.test {
            Test::MinLines => format!("has at least {} line{}", self.n, if self.n == 1 { "" } else { "s" }),
            Test::MaxLines => format!("has at most {} line{}", self.n, if self.n == 1 { "" } else { "s" }),
            Test::MinOut => format!("has at least {} line{} going out", self.n, if self.n == 1 { "" } else { "s" }),
            Test::MaxOut => format!("has at most {} line{} going out", self.n, if self.n == 1 { "" } else { "s" }),
            Test::MinIn => format!("has at least {} line{} coming in", self.n, if self.n == 1 { "" } else { "s" }),
            Test::MaxIn => format!("has at most {} line{} coming in", self.n, if self.n == 1 { "" } else { "s" }),
            Test::NeedsField => format!("has a value in {}", self.field),
            Test::ForbidsValue => format!("does not have {} = {}", self.field, self.value),
            Test::NeedsLabel => "has a label".to_string(),
            Test::UniqueLabel => "has a label no other shape has".to_string(),
        };
        format!("{who} {what}")
    }
}

/// Rules to start from.
pub fn presets() -> Vec<(&'static str, Vec<Rule>)> {
    vec![
        (
            "Flowchart basics",
            vec![
                Rule { n: 2, ..Rule::new(Applies::Kind(ShapeKind::Decision), Test::MinOut) },
                Rule::new(Applies::Any, Test::MinLines),
                Rule::new(Applies::Any, Test::NeedsLabel),
            ],
        ),
        (
            "BPMN basics",
            {
                let of = |name: &str| Applies::Data { field: crate::icons::BPMN_ELEMENT.into(), value: name.into() };
                let mut rules = Vec::new();
                // Events: a process starts with nothing before it and ends with nothing after it.
                for start in ["Start event", "Message start event", "Timer start event"] {
                    rules.push(Rule { n: 0, ..Rule::new(of(start), Test::MaxIn) });
                    rules.push(Rule { n: 1, ..Rule::new(of(start), Test::MinOut) });
                }
                rules.push(Rule { n: 1, ..Rule::new(of("End event"), Test::MinIn) });
                rules.push(Rule { n: 0, ..Rule::new(of("End event"), Test::MaxOut) });
                // Work and the steps between: something leads in, something leads out.
                for step in ["Task", "Sub-process", "Intermediate event"] {
                    rules.push(Rule { n: 1, ..Rule::new(of(step), Test::MinIn) });
                    rules.push(Rule { n: 1, ..Rule::new(of(step), Test::MinOut) });
                    rules.push(Rule::new(of(step), Test::NeedsLabel));
                }
                // A gateway that has only one way in and one way out is not deciding or joining anything.
                for gate in ["Exclusive gateway", "Parallel gateway", "Inclusive gateway"] {
                    rules.push(Rule { n: 3, ..Rule::new(of(gate), Test::MinLines) });
                }
                rules
            },
        ),
        (
            "UML basics",
            {
                let of = |name: &str| Applies::Data { field: crate::icons::UML_ELEMENT.into(), value: name.into() };
                let mut rules = Vec::new();
                // Things that have a name must have one, and the main ones must not repeat.
                for named in ["Class", "Abstract class", "Interface", "Actor", "Use case", "State", "Object", "Package", "Component", "Node", "Lifeline"] {
                    rules.push(Rule::new(of(named), Test::NeedsLabel));
                }
                for unique in ["Class", "Abstract class", "Interface"] {
                    rules.push(Rule::new(of(unique), Test::UniqueLabel));
                }
                // Nothing that takes part in a relationship floats free.
                for linked in ["Class", "Abstract class", "Interface", "Actor", "Use case", "State", "Object", "Lifeline"] {
                    rules.push(Rule { n: 1, ..Rule::new(of(linked), Test::MinLines) });
                }
                // State machines: a start has nothing before it, an end nothing after it, a decision chooses and a fork or join connects three or more.
                rules.push(Rule { n: 0, ..Rule::new(of("Initial"), Test::MaxIn) });
                rules.push(Rule { n: 1, ..Rule::new(of("Initial"), Test::MinOut) });
                rules.push(Rule { n: 1, ..Rule::new(of("Final"), Test::MinIn) });
                rules.push(Rule { n: 0, ..Rule::new(of("Final"), Test::MaxOut) });
                rules.push(Rule { n: 1, ..Rule::new(of("Decision"), Test::MinIn) });
                rules.push(Rule { n: 2, ..Rule::new(of("Decision"), Test::MinOut) });
                rules.push(Rule { n: 3, ..Rule::new(of("Fork / join"), Test::MinLines) });
                rules
            },
        ),
        (
            "Network devices",
            vec![
                Rule { field: "IP address".into(), ..Rule::new(Applies::Kind(ShapeKind::Switch), Test::NeedsField) },
                Rule { field: "IP address".into(), ..Rule::new(Applies::Kind(ShapeKind::Router), Test::NeedsField) },
                Rule { field: "IP address".into(), ..Rule::new(Applies::Kind(ShapeKind::Firewall), Test::NeedsField) },
                Rule::new(Applies::Any, Test::UniqueLabel),
                Rule::new(Applies::Any, Test::MinLines),
            ],
        ),
    ]
}

#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub shape: u64,
    pub rule: usize,
    pub text: String,
}

#[derive(Default)]
pub struct ValidateState {
    pub results_open: bool,
    pub rules_open: bool,
    pub issues: Vec<Issue>,
    /// How many problems there were beyond the listed ones.
    pub more: usize,
    pub ran: bool,
}

fn counts(page: &Page, id: u64) -> (u32, u32) {
    let (mut out, mut inn) = (0, 0);
    for c in &page.connectors {
        out += u32::from(c.from.glued_shape() == Some(id));
        inn += u32::from(c.to.glued_shape() == Some(id));
    }
    (out, inn)
}

fn in_scope(s: &Shape) -> bool {
    !s.kind.is_container() && !matches!(s.kind, ShapeKind::Text | ShapeKind::Note | ShapeKind::Callout) && !s.text.starts_with("\u{2190} Back to ")
}

fn matches_rule(a: &Applies, s: &Shape) -> bool {
    match a {
        Applies::Any => in_scope(s),
        Applies::Kind(k) => s.kind == *k,
        Applies::Data { field, value } => s.data.iter().any(|d| d.label.eq_ignore_ascii_case(field) && d.value.trim().eq_ignore_ascii_case(value.trim())),
        Applies::Text(t) => !t.is_empty() && s.text.to_lowercase().contains(&t.to_lowercase()),
    }
}

/// Every problem on a page, in the order of the rules, and how many more there were than are listed.
pub fn check(page: &Page, rules: &[Rule]) -> (Vec<Issue>, usize) {
    let mut out = Vec::new();
    let mut total = 0usize;
    let mut push = |out: &mut Vec<Issue>, shape: u64, rule: usize, text: String| {
        total += 1;
        if out.len() < MAX_ISSUES {
            out.push(Issue { shape, rule, text });
        }
    };
    for (ri, r) in rules.iter().enumerate() {
        for s in page.shapes.iter().filter(|s| !page.layer_hidden(s.layer) && matches_rule(&r.applies, s)) {
            let name = name_of(s);
            let (out_n, in_n) = counts(page, s.id);
            let plural = |n: u32| if n == 1 { "" } else { "s" };
            let problem = match r.test {
                Test::MinLines if out_n + in_n < r.n => Some(format!("{name} has {} line{}, needs at least {}", out_n + in_n, plural(out_n + in_n), r.n)),
                Test::MaxLines if out_n + in_n > r.n => Some(format!("{name} has {} lines, at most {} allowed", out_n + in_n, r.n)),
                Test::MinOut if out_n < r.n => Some(format!("{name} has {out_n} line{} going out, needs at least {}", plural(out_n), r.n)),
                Test::MaxOut if out_n > r.n => Some(format!("{name} has {out_n} lines going out, at most {} allowed", r.n)),
                Test::MinIn if in_n < r.n => Some(format!("{name} has {in_n} line{} coming in, needs at least {}", plural(in_n), r.n)),
                Test::MaxIn if in_n > r.n => Some(format!("{name} has {in_n} lines coming in, at most {} allowed", r.n)),
                Test::NeedsField if !r.field.trim().is_empty() && !s.data.iter().any(|d| d.label.eq_ignore_ascii_case(r.field.trim()) && !d.value.trim().is_empty()) => Some(format!("{name} has no {}", r.field.trim())),
                Test::ForbidsValue if s.data.iter().any(|d| d.label.eq_ignore_ascii_case(r.field.trim()) && d.value.trim().eq_ignore_ascii_case(r.value.trim())) => Some(format!("{name} has {} = {}", r.field.trim(), r.value.trim())),
                Test::NeedsLabel if s.text.trim().is_empty() => Some(format!("A {} has no label", s.kind.label().to_lowercase())),
                Test::UniqueLabel if !s.text.trim().is_empty() && page.shapes.iter().any(|o| o.id != s.id && matches_rule(&r.applies, o) && o.text.trim().eq_ignore_ascii_case(s.text.trim())) => Some(format!("More than one shape is labeled \"{}\"", s.text.trim().lines().next().unwrap_or(""))),
                _ => None,
            };
            if let Some(p) = problem {
                push(&mut out, s.id, ri, p);
            }
        }
    }
    let more = total - out.len();
    (out, more)
}

impl App {
    pub fn check_diagram(&mut self) {
        let rules = self.cur().rules.clone();
        if rules.is_empty() {
            self.validate.rules_open = true;
            self.status = "This page has no rules yet: add some (or start from a preset), then check again".into();
            return;
        }
        let (issues, more) = check(self.cur(), &rules);
        self.status = if issues.is_empty() { "Check Diagram: no problems found".into() } else { format!("Check Diagram: {} problem{}", issues.len() + more, if issues.len() + more == 1 { "" } else { "s" }) };
        self.validate.issues = issues;
        self.validate.more = more;
        self.validate.ran = true;
        self.validate.results_open = true;
    }

    /// Red outlines on the shapes with problems, while the results are showing.
    pub fn draw_rule_problems(&self, painter: &egui::Painter, view: &crate::render::View) {
        if !self.validate.results_open || !self.validate.ran {
            return;
        }
        for i in &self.validate.issues {
            if let Some(s) = self.cur().shape(i.shape) {
                painter.rect_stroke(view.rect_to_screen(s.bounds()).expand(4.0), 4.0, Stroke::new(2.0, Color32::from_rgb(0xD9, 0x3B, 0x3B)), egui::StrokeKind::Outside);
            }
        }
    }

    pub fn validate_windows(&mut self, ctx: &egui::Context) {
        if self.validate.results_open {
            let mut open = true;
            let mut pick = None;
            let mut again = false;
            crate::app::window("Check Diagram").open(&mut open).resizable(true).default_width(460.0).pivot(Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
                if self.validate.issues.is_empty() {
                    ui.label(RichText::new(&*crate::locale::t("\u{2713} No problems found.")).color(Color32::from_rgb(0x2E, 0x7D, 0x32)));
                }
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    for i in &self.validate.issues {
                        if ui.add(egui::Button::new(RichText::new(&i.text).color(Color32::from_rgb(0xC6, 0x28, 0x28))).frame(false)).on_hover_text(self.cur().rules.get(i.rule).map(Rule::describe).unwrap_or_default()).clicked() {
                            pick = Some(i.shape);
                        }
                    }
                    if self.validate.more > 0 {
                        ui.label(format!("... and {} more", self.validate.more));
                    }
                });
                ui.horizontal(|ui| {
                    if ui.add(crate::app::primary_button(&*crate::locale::t("Check again"))).clicked() {
                        again = true;
                    }
                    if ui.button(&*crate::locale::t("Rules...")).clicked() {
                        self.validate.rules_open = true;
                    }
                });
            });
            if let Some(id) = pick {
                self.selection = vec![Sel::Shape(id)];
            }
            if again {
                self.check_diagram();
            }
            self.validate.results_open = open && self.validate.results_open;
        }
        if self.validate.rules_open {
            self.rules_editor(ctx);
        }
    }

    fn rules_editor(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let labels = self.data_labels();
        let mut rules = self.cur().rules.clone();
        let before = rules.clone();
        let mut check_now = false;
        crate::app::window("Diagram Rules").open(&mut open).resizable(true).default_width(620.0).pivot(Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(&*crate::locale::t("Rules for this page. Check Diagram lists every shape that breaks one and outlines it in red.")).size(11.0).color(Color32::from_gray(110)));
            let mut remove = None;
            for (i, r) in rules.iter_mut().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    let who = match &r.applies {
                        Applies::Any => "any shape".to_string(),
                        Applies::Kind(k) => k.label().to_lowercase(),
                        Applies::Data { .. } => "shapes with data".into(),
                        Applies::Text(_) => "shapes with text".into(),
                    };
                    egui::ComboBox::from_id_salt(("ruleapplies", i)).selected_text(who).width(130.0).show_ui(ui, |ui| {
                        if ui.selectable_label(matches!(r.applies, Applies::Any), &*crate::locale::t("any shape")).clicked() {
                            r.applies = Applies::Any;
                        }
                        for k in [ShapeKind::Decision, ShapeKind::Process, ShapeKind::Terminator, ShapeKind::Switch, ShapeKind::Router, ShapeKind::Firewall, ShapeKind::Server, ShapeKind::Database, ShapeKind::Rectangle] {
                            if ui.selectable_label(r.applies == Applies::Kind(k), k.label()).clicked() {
                                r.applies = Applies::Kind(k);
                            }
                        }
                        if ui.selectable_label(matches!(r.applies, Applies::Data { .. }), &*crate::locale::t("shapes with data...")).clicked() {
                            r.applies = Applies::Data { field: labels.first().cloned().unwrap_or_default(), value: String::new() };
                        }
                        if ui.selectable_label(matches!(r.applies, Applies::Text(_)), &*crate::locale::t("shapes with text...")).clicked() {
                            r.applies = Applies::Text(String::new());
                        }
                    });
                    match &mut r.applies {
                        Applies::Data { field, value } => {
                            ui.add(egui::TextEdit::singleline(field).desired_width(80.0).hint_text(&*crate::locale::t("field")));
                            ui.label(&*crate::locale::t("="));
                            ui.add(egui::TextEdit::singleline(value).desired_width(80.0).hint_text(&*crate::locale::t("value")));
                        }
                        Applies::Text(t) => {
                            ui.add(egui::TextEdit::singleline(t).desired_width(110.0).hint_text(&*crate::locale::t("words")));
                        }
                        _ => {}
                    }
                    egui::ComboBox::from_id_salt(("ruletest", i)).selected_text(r.test.label()).width(220.0).show_ui(ui, |ui| {
                        for t in Test::ALL {
                            ui.selectable_value(&mut r.test, t, t.label());
                        }
                    });
                    if r.test.uses_n() {
                        ui.add(egui::DragValue::new(&mut r.n).range(0..=99));
                    }
                    if matches!(r.test, Test::NeedsField | Test::ForbidsValue) {
                        ui.add(egui::TextEdit::singleline(&mut r.field).desired_width(90.0).hint_text(&*crate::locale::t("field")));
                    }
                    if r.test == Test::ForbidsValue {
                        ui.add(egui::TextEdit::singleline(&mut r.value).desired_width(90.0).hint_text(&*crate::locale::t("value")));
                    }
                    if ui.small_button(SYM_CLOSE).on_hover_text(&*crate::locale::t("Remove this rule")).clicked() {
                        remove = Some(i);
                    }
                });
                ui.label(RichText::new(r.describe()).size(10.5).color(Color32::from_gray(110)));
            }
            if let Some(i) = remove {
                rules.remove(i);
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.add_enabled(rules.len() < MAX_RULES, crate::app::primary_button(&*crate::locale::t("+ Add rule"))).clicked() {
                    rules.push(Rule::new(Applies::Any, Test::MinLines));
                }
                ui.menu_button(&*crate::locale::t("Start from a preset"), |ui| {
                    for (name, set) in presets() {
                        if ui.button(name).clicked() {
                            for r in set {
                                if !rules.contains(&r) && rules.len() < MAX_RULES {
                                    rules.push(r);
                                }
                            }
                            ui.close();
                        }
                    }
                });
                if ui.button(&*crate::locale::t("Check Diagram")).clicked() {
                    check_now = true;
                }
            });
        });
        if rules != before {
            self.checkpoint();
            self.cur_mut().rules = rules;
            self.validate.ran = false;
        }
        if check_now {
            self.check_diagram();
        }
        self.validate.rules_open = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    fn page() -> Page {
        let mut p = Page::new("P".into());
        let mut add = |id: u64, kind: ShapeKind, text: &str, data: &[(&str, &str)]| {
            let mut s = Shape::new(id, kind, pos2(100.0 * id as f32, 100.0));
            s.text = text.into();
            s.data = data.iter().map(|(l, v)| DataField { label: l.to_string(), value: v.to_string() }).collect();
            p.shapes.push(s);
        };
        add(1, ShapeKind::Terminator, "Start", &[]);
        add(2, ShapeKind::Decision, "OK?", &[]);
        add(3, ShapeKind::Process, "Do it", &[]);
        add(4, ShapeKind::Process, "", &[]);
        add(5, ShapeKind::Switch, "sw1", &[("IP address", "10.0.0.1"), ("Status", "Down")]);
        add(6, ShapeKind::Switch, "sw1", &[]);
        for (a, b) in [(1, 2), (2, 3), (5, 6)] {
            let id = p.connectors.len() as u64 + 100;
            p.connectors.push(Connector::new(id, End::Shape { shape: a }, End::Shape { shape: b }, Routing::Straight));
        }
        p
    }

    fn texts(page: &Page, rules: Vec<Rule>) -> Vec<String> {
        check(page, &rules).0.into_iter().map(|i| i.text).collect()
    }

    #[test]
    fn line_rules_count_the_lines_that_touch_a_shape() {
        let p = page();
        let t = texts(&p, vec![Rule { n: 2, ..Rule::new(Applies::Kind(ShapeKind::Decision), Test::MinOut) }]);
        assert_eq!(t, vec!["OK? has 1 line going out, needs at least 2"]);
        let t = texts(&p, vec![Rule::new(Applies::Any, Test::MinLines)]);
        assert_eq!(t, vec!["Process has 0 lines, needs at least 1".to_string()], "only the unconnected shape (shape 4)");
        assert!(texts(&p, vec![Rule { n: 1, ..Rule::new(Applies::Any, Test::MaxLines) }]).len() == 1, "OK? and Do it... only OK? has 2 lines");
        assert_eq!(texts(&p, vec![Rule { n: 0, ..Rule::new(Applies::Kind(ShapeKind::Terminator), Test::MaxIn) }]), Vec::<String>::new());
        assert_eq!(texts(&p, vec![Rule { n: 1, ..Rule::new(Applies::Kind(ShapeKind::Process), Test::MinIn) }]).len(), 1, "the lone process has nothing coming in");
    }

    #[test]
    fn data_label_and_duplicate_rules() {
        let p = page();
        let need = Rule { field: "IP address".into(), ..Rule::new(Applies::Kind(ShapeKind::Switch), Test::NeedsField) };
        assert_eq!(texts(&p, vec![need]), vec!["sw1 has no IP address"]);
        let forbid = Rule { field: "status".into(), value: "down".into(), ..Rule::new(Applies::Any, Test::ForbidsValue) };
        assert_eq!(texts(&p, vec![forbid]), vec!["sw1 has status = down"], "field and value match without regard to case");
        assert_eq!(texts(&p, vec![Rule::new(Applies::Any, Test::NeedsLabel)]), vec!["A process has no label"]);
        assert_eq!(texts(&p, vec![Rule::new(Applies::Any, Test::UniqueLabel)]).len(), 2, "both sw1 shapes are listed");
        let by_data = Rule { n: 3, ..Rule::new(Applies::Data { field: "Status".into(), value: "Down".into() }, Test::MinLines) };
        assert_eq!(texts(&p, vec![by_data]).len(), 1);
        let by_text = Rule { n: 9, ..Rule::new(Applies::Text("start".into()), Test::MinLines) };
        assert_eq!(texts(&p, vec![by_text]).len(), 1);
        // Text boxes, notes and containers are not "any shape"; a hidden layer's shapes aren't checked.
        let mut q = page();
        q.shapes.push(Shape::new(9, ShapeKind::Note, pos2(0.0, 0.0)));
        q.shapes.push(Shape::new(10, ShapeKind::Container, pos2(0.0, 0.0)));
        assert_eq!(texts(&q, vec![Rule::new(Applies::Any, Test::MinLines)]).len(), 1);
    }

    #[test]
    fn a_page_of_faults_is_cut_off_and_says_how_many_more() {
        let mut p = Page::new("P".into());
        for i in 0..(MAX_ISSUES as u64 + 50) {
            p.shapes.push(Shape::new(i + 1, ShapeKind::Rectangle, pos2(0.0, 0.0)));
        }
        let (issues, more) = check(&p, &[Rule::new(Applies::Any, Test::MinLines)]);
        assert_eq!((issues.len(), more), (MAX_ISSUES, 50));
    }

    #[test]
    fn check_diagram_lists_marks_selects_and_survives_saving() {
        let mut h = crate::tests::ui::Harness::new();
        h.app.doc = Document::blank();
        h.app.doc.pages[0] = page();
        h.app.page = 0;
        h.app.check_diagram();
        assert!(h.app.validate.rules_open && !h.app.validate.ran, "no rules yet: the rules window opens");
        for (_, set) in presets() {
            h.app.cur_mut().rules.extend(set);
        }
        h.app.check_diagram();
        assert!(h.app.validate.ran && h.app.validate.results_open && !h.app.validate.issues.is_empty());
        h.frame();
        h.frame();
        let first = h.app.validate.issues[0].shape;
        h.app.selection = vec![Sel::Shape(first)];
        // Rules are kept in .diagram and .vsdx files.
        let back: Document = serde_json::from_str(&serde_json::to_string(&h.app.doc).unwrap()).unwrap();
        assert_eq!(back.pages[0].rules, h.app.cur().rules);
        let path = std::env::temp_dir().join("ds_rules.vsdx");
        crate::vsdx_write::write(&h.app.doc, &path).unwrap();
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
        let again = crate::vsdx_read::read(&path).unwrap().doc;
        assert_eq!(again.pages[0].rules, h.app.cur().rules);
    }
}

#[cfg(test)]
mod bpmn_tests {
    use super::*;

    fn rules() -> Vec<Rule> {
        presets().into_iter().find(|p| p.0 == "BPMN basics").unwrap().1
    }

    #[test]
    fn the_bpmn_starter_template_passes_the_bpmn_rules_and_a_broken_one_does_not() {
        let doc = crate::templates::build(crate::templates::Template::Bpmn);
        let (issues, more) = check(&doc.pages[0], &rules());
        assert!(issues.is_empty() && more == 0, "{issues:?}");
        // Cut the line out of the gateway: it, and the task it fed, are now wrong.
        let mut broken = doc.pages[0].clone();
        let gate = broken.shapes.iter().find(|s| s.text == "Approved?").unwrap().id;
        broken.connectors.retain(|c| c.from.glued_shape() != Some(gate));
        let (issues, _) = check(&broken, &rules());
        let texts: Vec<&str> = issues.iter().map(|i| i.text.as_str()).collect();
        assert!(texts.iter().any(|t| t.contains("Approved?") && t.contains("needs at least 3")), "{texts:?}");
        assert!(texts.iter().any(|t| t.contains("Carry out the request") && t.contains("coming in")), "{texts:?}");
        // A start event with a line coming into it breaks the first rule.
        let mut loopy = doc.pages[0].clone();
        let start = loopy.shapes.iter().find(|s| s.text == "Request received").unwrap().id;
        let task = loopy.shapes.iter().find(|s| s.text == "Review request").unwrap().id;
        let id = 900;
        loopy.connectors.push(Connector::new(id, End::Shape { shape: task }, End::Shape { shape: start }, Routing::Straight));
        assert!(check(&loopy, &rules()).0.iter().any(|i| i.text.contains("Request received") && i.text.contains("coming in")));
    }
}

#[cfg(test)]
mod uml_tests {
    use super::*;
    use eframe::egui::pos2;

    fn rules() -> Vec<Rule> {
        presets().into_iter().find(|p| p.0 == "UML basics").unwrap().1
    }

    /// A shape tagged as a UML element, as the Shapes panel makes them.
    fn uml(page: &mut Page, id: u64, element: &str, text: &str, at: (f32, f32)) {
        let mut s = Shape::new(id, ShapeKind::Rectangle, pos2(at.0, at.1));
        s.text = text.into();
        s.data.push(DataField { label: crate::icons::UML_ELEMENT.into(), value: element.into() });
        page.shapes.push(s);
    }

    #[test]
    fn the_uml_rules_find_unnamed_repeated_and_floating_elements_and_bad_state_machines() {
        let mut p = Page::new("P".into());
        uml(&mut p, 1, "Class", "Order", (100.0, 100.0));
        uml(&mut p, 2, "Class", "Customer", (400.0, 100.0));
        uml(&mut p, 3, "Initial", "", (100.0, 300.0));
        uml(&mut p, 4, "State", "Open", (300.0, 300.0));
        uml(&mut p, 5, "Final", "", (500.0, 300.0));
        let line = |p: &mut Page, id: u64, a: u64, b: u64| p.connectors.push(Connector::new(id, End::Shape { shape: a }, End::Shape { shape: b }, Routing::Straight));
        line(&mut p, 10, 1, 2);
        line(&mut p, 11, 3, 4);
        line(&mut p, 12, 4, 5);
        let (issues, more) = check(&p, &rules());
        assert!(issues.is_empty() && more == 0, "a tidy model passes: {issues:?}");
        // An unnamed class, a second class with the same name, a floating class, and an end state that leads on.
        uml(&mut p, 6, "Class", "", (100.0, 500.0));
        uml(&mut p, 7, "Class", "Order", (400.0, 500.0));
        line(&mut p, 13, 5, 4);
        let (issues, _) = check(&p, &rules());
        let texts: Vec<String> = issues.iter().map(|i| i.text.clone()).collect();
        assert!(texts.iter().any(|t| t.contains("label")), "{texts:?}");
        assert!(texts.iter().any(|t| t.contains("More than one shape is labeled")), "a repeated name: {texts:?}");
        assert!(texts.iter().any(|t| t.contains("needs at least 1")), "a floating class: {texts:?}");
        assert!(texts.iter().any(|t| t.contains("going out") || t.contains("at most 0")), "an end state that leads on: {texts:?}");
    }

    #[test]
    fn the_uml_starter_template_passes_the_uml_rules() {
        let doc = crate::templates::build(crate::templates::Template::Uml);
        let (issues, _) = check(&doc.pages[0], &rules());
        assert!(issues.is_empty(), "{issues:?}");
    }
}

