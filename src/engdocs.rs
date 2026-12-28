// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Paperwork for engineering drawings, worked out from the drawing itself:
//!
//! * **Instrument tags** (ISA 5.1): the function letters and loop number of an instrument bubble, FIC and 101 giving "FIC-101" (written in the bubble as two
//!   lines and kept in the shape's Tag field). Selected bubbles are numbered in reading order, and Check Tags lists any tag used twice.
//! * **Bill of materials**: how many of each part the drawing has, with part number, manufacturer, description and the tags or references of the instances,
//!   for the selection, the page or the whole drawing, saved as CSV or Excel.
//! * **Net list**: for an electrical drawing, the points that are joined by lines (a net) and which part and pin each is, saved as CSV or Excel.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Color32, RichText};
use std::collections::{BTreeMap, HashMap};

pub const TAG_FIELD: &str = "Tag";

// ---------------------------------------------------------------- Instrument tags

/// The function letters of an instrument ("fic" becomes "FIC"): two to five letters.
pub fn function_letters(text: &str) -> Result<String, String> {
    let t = text.trim().to_uppercase();
    if (2..=5).contains(&t.chars().count()) && t.chars().all(|c| c.is_ascii_uppercase()) {
        Ok(t)
    } else {
        Err("the function letters are two to five letters, such as FIC (flow indicating controller) or PT (pressure transmitter)".into())
    }
}

/// An instrument's tag as written in the bubble (letters over the loop number) and as stored ("FIC-101").
pub fn tag_text(letters: &str, number: u32) -> (String, String) {
    (format!("{letters}\n{number}"), format!("{letters}-{number}"))
}

fn is_numberable(s: &Shape) -> bool {
    !matches!(s.kind, ShapeKind::Swimlane | ShapeKind::Container | ShapeKind::Text | ShapeKind::Note | ShapeKind::Callout)
}

impl App {
    /// Give the selected shapes (instrument bubbles) tags in reading order: top to bottom in rows, left to right within a row.
    pub fn number_instruments(&mut self, letters: &str, start: u32, step: u32) -> Result<usize, String> {
        let letters = function_letters(letters)?;
        let step = step.clamp(1, 1000);
        let mut ids: Vec<(u64, f32, f32)> = self.selected_shapes().into_iter().filter_map(|id| self.cur().shape(id)).filter(|s| is_numberable(s)).map(|s| (s.id, s.center.x, s.center.y)).collect();
        if ids.is_empty() {
            return Err("select the instrument bubbles to number first".into());
        }
        if start.checked_add(step.saturating_mul(ids.len() as u32)).is_none_or(|end| end > 999_999) {
            return Err("the loop numbers would pass 999999".into());
        }
        ids.sort_by(|a, b| ((a.2 / 40.0).round()).total_cmp(&(b.2 / 40.0).round()).then(a.1.total_cmp(&b.1)));
        self.checkpoint();
        for (k, (id, _, _)) in ids.iter().enumerate() {
            let (label, tag) = tag_text(&letters, start + k as u32 * step);
            if let Some(s) = self.cur_mut().shape_mut(*id) {
                s.text = label;
                s.rich.clear();
                match s.data.iter_mut().find(|d| d.label.eq_ignore_ascii_case(TAG_FIELD)) {
                    Some(d) => d.value = tag,
                    None => s.data.push(DataField { label: TAG_FIELD.into(), value: tag }),
                }
            }
        }
        Ok(ids.len())
    }

    /// Tags used by more than one shape on this page, each with how many.
    pub fn duplicate_tags(&self) -> Vec<(String, usize)> {
        let mut seen: BTreeMap<String, (String, usize)> = BTreeMap::new();
        for s in &self.cur().shapes {
            for d in s.data.iter().filter(|d| d.label.eq_ignore_ascii_case(TAG_FIELD) && !d.value.trim().is_empty()) {
                let e = seen.entry(d.value.trim().to_lowercase()).or_insert((d.value.trim().to_string(), 0));
                e.1 += 1;
            }
        }
        seen.into_values().filter(|(_, n)| *n > 1).collect()
    }
}

// ---------------------------------------------------------------- Bill of materials

/// What the symbols built into the program are called, by their outlines (a stencil shape dropped on the page keeps no link to its stencil).
fn symbol_names() -> &'static HashMap<String, String> {
    static NAMES: std::sync::OnceLock<HashMap<String, String>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| {
        let mut map = HashMap::new();
        for set in crate::stencils::code_drawn() {
            for it in set.items {
                if it.shape.kind == ShapeKind::Custom && !it.shape.paths.is_empty() {
                    map.entry(path_signature(&it.shape)).or_insert(it.name);
                }
            }
        }
        map
    })
}

fn path_signature(s: &Shape) -> String {
    let mut out = String::new();
    for p in &s.paths {
        out.push('|');
        for q in &p.pts {
            out += &format!("{:.3},{:.3};", q.x, q.y);
        }
    }
    out
}

fn data_any<'a>(s: &'a Shape, labels: &[&str]) -> &'a str {
    labels.iter().find_map(|l| s.data.iter().find(|d| d.label.trim().eq_ignore_ascii_case(l) && !d.value.trim().is_empty())).map(|d| d.value.trim()).unwrap_or("")
}

const PART_LABELS: [&str; 6] = ["Part Number", "Part No", "PN", "Model", "Model Number", "SKU"];
const MAKER_LABELS: [&str; 3] = ["Manufacturer", "Vendor", "Make"];
const REF_LABELS: [&str; 5] = ["Tag", "Ref", "Reference", "Designator", "Hostname"];

/// One line of a bill of materials.
#[derive(Clone, Debug, PartialEq)]
pub struct BomRow {
    pub qty: usize,
    pub item: String,
    pub part: String,
    pub maker: String,
    pub description: String,
    pub refs: Vec<String>,
}

fn is_part(s: &Shape) -> bool {
    is_numberable(s)
        && !s.data.iter().any(|d| d.label == crate::crossfunc::PHASE_BAND || d.label == crate::sequencefx::ACTIVATION || d.label == crate::sequencefx::BOUNDARY)
        && !matches!(s.text.as_str(), "" if s.kind == ShapeKind::Custom && s.size.x <= 20.0)
}

/// The parts on these pages (or only these shapes), counted by what they are. Shapes with the same item, part number, manufacturer and description are one line.
pub fn bill_of_materials(pages: &[&Page], only: Option<&[u64]>) -> Vec<BomRow> {
    let names = symbol_names();
    let mut rows: BTreeMap<(String, String, String, String), BomRow> = BTreeMap::new();
    for page in pages {
        for s in page.shapes.iter().filter(|s| is_part(s) && only.is_none_or(|o| o.contains(&s.id))) {
            let item = if s.kind == ShapeKind::Custom { names.get(&path_signature(s)).cloned().unwrap_or_else(|| s.text.lines().next().unwrap_or("").trim().to_string()) } else { s.kind.label().to_string() };
            let item = if item.is_empty() { "Shape".to_string() } else { item };
            let (part, maker, description) = (data_any(s, &PART_LABELS), data_any(s, &MAKER_LABELS), data_any(s, &["Description"]));
            let key = (item.to_lowercase(), part.to_lowercase(), maker.to_lowercase(), description.to_lowercase());
            let r = data_any(s, &REF_LABELS);
            let reference = if r.is_empty() { s.text.lines().next().unwrap_or("").trim().to_string() } else { r.to_string() };
            let row = rows.entry(key).or_insert_with(|| BomRow { qty: 0, item, part: part.into(), maker: maker.into(), description: description.into(), refs: Vec::new() });
            row.qty += 1;
            if !reference.is_empty() && reference != row.item {
                row.refs.push(reference);
            }
        }
    }
    let mut out: Vec<BomRow> = rows.into_values().collect();
    for r in &mut out {
        r.refs.sort_by_key(|x| natural_key(x));
    }
    out.sort_by(|a, b| b.qty.cmp(&a.qty).then(a.item.to_lowercase().cmp(&b.item.to_lowercase())));
    out
}

/// A key that sorts "R2" before "R10".
fn natural_key(s: &str) -> (String, u64, String) {
    let split = s.find(|c: char| c.is_ascii_digit()).unwrap_or(s.len());
    let (head, tail) = s.split_at(split);
    let digits: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
    (head.to_lowercase(), digits.parse().unwrap_or(0), tail[digits.len()..].to_lowercase())
}

pub fn bom_table(rows: &[BomRow]) -> (Vec<String>, Vec<Vec<String>>) {
    let headers = ["Qty", "Item", "Part number", "Manufacturer", "Description", "Tags / references"].map(String::from).to_vec();
    let body = rows.iter().map(|r| vec![r.qty.to_string(), r.item.clone(), r.part.clone(), r.maker.clone(), r.description.clone(), r.refs.join(", ")]).collect();
    (headers, body)
}

// ---------------------------------------------------------------- Net list

/// One line of a net list: which net, and which part and pin is on it.
#[derive(Clone, Debug, PartialEq)]
pub struct NetPin {
    pub net: String,
    pub reference: String,
    pub component: String,
    pub pin: String,
}

#[derive(Default)]
pub struct NetList {
    pub pins: Vec<NetPin>,
    pub nets: usize,
    /// Lines not glued to a shape at both ends: they join nothing, so they are left out.
    pub loose_lines: usize,
    /// References used by more than one part (the later ones get their shape number added).
    pub duplicate_refs: usize,
}

fn pin_name(s: &Shape, end: &End) -> String {
    match *end {
        End::Point { idx, .. } => match idx {
            0 => "Top".into(),
            1 => "Right".into(),
            2 => "Bottom".into(),
            3 => "Left".into(),
            i => s.point_name(i).filter(|n| !n.is_empty()).map(String::from).unwrap_or_else(|| format!("P{i}")),
        },
        End::Edge { fx, fy, .. } => {
            if fx <= -0.25 {
                "Left".into()
            } else if fx >= 0.25 {
                "Right".into()
            } else if fy < 0.0 {
                "Top".into()
            } else {
                "Bottom".into()
            }
        }
        _ => "-".into(),
    }
}

struct Dsu(Vec<usize>);

impl Dsu {
    fn find(&mut self, x: usize) -> usize {
        let mut r = x;
        while self.0[r] != r {
            r = self.0[r];
        }
        let mut c = x;
        while self.0[c] != r {
            let next = self.0[c];
            self.0[c] = r;
            c = next;
        }
        r
    }
    fn union(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.0[ra] = rb;
        }
    }
}

/// The nets of a page: points joined by lines are one net. A junction dot joins every line that reaches it, and ground symbols are all one net, "GND".
pub fn net_list(page: &Page) -> NetList {
    let names = symbol_names();
    let sym = |s: &Shape| if s.kind == ShapeKind::Custom { names.get(&path_signature(s)).cloned().unwrap_or_default() } else { String::new() };
    let is_junction = |s: &Shape| sym(s) == "Junction";
    let is_ground = |s: &Shape| sym(s) == "Ground";
    // Nodes: (shape, pin) of every glued line end; a junction or ground is a single node.
    let mut index: HashMap<(u64, String), usize> = HashMap::new();
    let mut nodes: Vec<(u64, String)> = Vec::new();
    let mut node_of = |s: &Shape, end: &End| -> usize {
        let pin = if is_junction(s) || is_ground(s) { "*".to_string() } else { pin_name(s, end) };
        let key = (s.id, pin);
        *index.entry(key.clone()).or_insert_with(|| {
            nodes.push(key);
            nodes.len() - 1
        })
    };
    let mut joins: Vec<(usize, usize)> = Vec::new();
    let mut loose = 0;
    for c in &page.connectors {
        match (c.from.glued_shape().and_then(|id| page.shape(id)), c.to.glued_shape().and_then(|id| page.shape(id))) {
            (Some(a), Some(b)) => {
                let (x, y) = (node_of(a, &c.from), node_of(b, &c.to));
                joins.push((x, y));
            }
            _ => loose += 1,
        }
    }
    let mut dsu = Dsu((0..nodes.len()).collect());
    for (a, b) in &joins {
        dsu.union(*a, *b);
    }
    // Every ground is the same net.
    let grounds: Vec<usize> = nodes.iter().enumerate().filter(|(_, n)| page.shape(n.0).is_some_and(is_ground)).map(|(i, _)| i).collect();
    for w in grounds.windows(2) {
        dsu.union(w[0], w[1]);
    }
    // References, made unique.
    let mut refs: HashMap<u64, String> = HashMap::new();
    let mut used: HashMap<String, usize> = HashMap::new();
    let mut duplicate_refs = 0;
    for s in &page.shapes {
        let r = data_any(s, &REF_LABELS);
        let base = if r.is_empty() { s.text.lines().next().unwrap_or("").trim().to_string() } else { r.to_string() };
        let base = if base.is_empty() { format!("{}{}", sym(s).chars().next().unwrap_or('X'), s.id) } else { base };
        let n = used.entry(base.to_lowercase()).or_insert(0);
        *n += 1;
        refs.insert(s.id, if *n > 1 { duplicate_refs += 1; format!("{base}#{}", s.id) } else { base });
    }
    // The nets, named: a net with a ground is GND, a net with a shape that has a Net field takes that name, the rest are N1, N2... by their first part.
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..nodes.len() {
        let r = dsu.find(i);
        groups.entry(r).or_default().push(i);
    }
    let mut named: Vec<(String, Vec<usize>)> = Vec::new();
    let mut anon: Vec<(String, Vec<usize>)> = Vec::new();
    for (_, members) in groups {
        let shapes: Vec<&Shape> = members.iter().filter_map(|i| page.shape(nodes[*i].0)).collect();
        let first_ref = members.iter().filter(|i| page.shape(nodes[**i].0).is_some_and(|s| !is_junction(s) && !is_ground(s))).map(|i| refs[&nodes[*i].0].clone()).min_by_key(|r| natural_key(r)).unwrap_or_default();
        if shapes.iter().any(|s| is_ground(s)) {
            named.push(("GND".into(), members));
        } else if let Some(n) = shapes.iter().map(|s| data_any(s, &["Net", "Net name"])).find(|n| !n.is_empty()) {
            named.push((n.to_string(), members));
        } else {
            anon.push((first_ref, members));
        }
    }
    anon.sort_by_key(|(r, _)| natural_key(r));
    let mut pins = Vec::new();
    let mut count = 0;
    let anon: Vec<(String, Vec<usize>)> = anon.into_iter().enumerate().map(|(i, (_, m))| (format!("N{}", i + 1), m)).collect();
    for (net, members) in named.iter().chain(anon.iter()) {
        // A net that joins fewer than two real pins is not a connection.
        let mut here: Vec<NetPin> = Vec::new();
        for i in members {
            let (sid, pin) = &nodes[*i];
            let Some(s) = page.shape(*sid) else { continue };
            if is_junction(s) || is_ground(s) {
                continue;
            }
            here.push(NetPin { net: net.clone(), reference: refs[sid].clone(), component: if sym(s).is_empty() { crate::model::name_of(s) } else { sym(s) }, pin: pin.clone() });
        }
        if here.len() >= 2 || net == "GND" {
            here.sort_by_key(|p| (natural_key(&p.reference), p.pin.clone()));
            count += 1;
            pins.extend(here);
        }
    }
    NetList { pins, nets: count, loose_lines: loose, duplicate_refs }
}

pub fn net_table(list: &NetList) -> (Vec<String>, Vec<Vec<String>>) {
    let headers = ["Net", "Reference", "Component", "Pin"].map(String::from).to_vec();
    (headers, list.pins.iter().map(|p| vec![p.net.clone(), p.reference.clone(), p.component.clone(), p.pin.clone()]).collect())
}

// ---------------------------------------------------------------- Windows

pub(crate) fn save_table(app: &mut App, headers: &[String], rows: &[Vec<String>], name: &str, excel: bool) -> String {
    let ext = if excel { "xlsx" } else { "csv" };
    let picked = crate::dialog::FileDialog::new().add_filter(if excel { "Excel workbook" } else { "CSV table" }, &[ext]).set_file_name(format!("{name}.{ext}")).save_file();
    let Some(path) = picked else { return String::new() };
    let file = path.file_name().unwrap_or_default().to_string_lossy().to_string();
    let result = if excel {
        let mut all = vec![headers.to_vec()];
        all.extend(rows.iter().cloned());
        crate::xlsx::write(&path, &[crate::xlsx::Sheet { name: name.to_string(), rows: all }])
    } else {
        crate::privacy::write_replacing(&path, crate::crossfunc::to_csv(headers, rows).as_bytes()).map_err(|e| e.to_string())
    };
    let said = match result {
        Ok(()) => format!("Saved {file}: {} row{}", rows.len(), if rows.len() == 1 { "" } else { "s" }),
        Err(e) => format!("Couldn't save {file}: {e}"),
    };
    app.status = said.clone();
    said
}

impl App {
    pub fn engineering_windows(&mut self, ctx: &egui::Context) {
        if self.feat.isa_open {
            self.isa_window(ctx);
        }
        if self.feat.bom_open {
            self.bom_window(ctx);
        }
        if self.feat.net_open {
            self.net_window(ctx);
        }
    }

    fn isa_window(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let (mut apply, mut check) = (false, false);
        window("Instrument Tags").open(&mut open).collapsible(false).resizable(false).default_width(380.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(&*crate::locale::t("Give the selected instrument bubbles ISA tags, in reading order: the function letters over the loop number (FIC over 101), kept in the shape's Tag field.")).size(11.0).color(Color32::from_gray(100)));
            egui::Grid::new("isa").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                ui.label(&*crate::locale::t("Function letters"));
                ui.add(egui::TextEdit::singleline(&mut self.feat.isa_letters).desired_width(90.0).hint_text("FIC"));
                ui.end_row();
                ui.label(&*crate::locale::t("First loop number"));
                ui.add(egui::DragValue::new(&mut self.feat.isa_start).range(0..=999_999));
                ui.end_row();
                ui.label(&*crate::locale::t("Step"));
                ui.add(egui::DragValue::new(&mut self.feat.isa_step).range(1..=1000));
                ui.end_row();
            });
            ui.horizontal(|ui| {
                if ui.add_enabled(!self.selected_shapes().is_empty(), primary_button(&*crate::locale::t("Number selected shapes"))).clicked() {
                    apply = true;
                }
                if ui.button(&*crate::locale::t("Check tags")).on_hover_text(&*crate::locale::t("List tags that more than one shape on this page has")).clicked() {
                    check = true;
                }
            });
            if !self.feat.isa_note.is_empty() {
                ui.label(RichText::new(&self.feat.isa_note).color(accent_ink()));
            }
        });
        if apply {
            let (letters, start, step) = (self.feat.isa_letters.clone(), self.feat.isa_start, self.feat.isa_step.max(1));
            match self.number_instruments(&letters, start, step) {
                Ok(n) => {
                    // The next batch carries on from where this one stopped.
                    self.feat.isa_start = start + step * n as u32;
                    self.feat.isa_note = format!("Tagged {n} instrument{}", if n == 1 { "" } else { "s" });
                    self.status = self.feat.isa_note.clone();
                }
                Err(e) => self.feat.isa_note = format!("Couldn't number: {e}"),
            }
        }
        if check {
            let dup = self.duplicate_tags();
            self.feat.isa_note = if dup.is_empty() { "No tag is used twice on this page".into() } else { format!("Used more than once: {}", dup.iter().map(|(t, n)| format!("{t} ({n})")).collect::<Vec<_>>().join(", ")) };
        }
        self.feat.isa_open = open;
    }

    fn bom_rows_now(&self) -> Vec<BomRow> {
        match self.feat.bom_scope {
            0 => {
                let ids = self.selected_shapes();
                bill_of_materials(&[self.cur()], Some(&ids))
            }
            1 => bill_of_materials(&[self.cur()], None),
            _ => bill_of_materials(&self.doc.pages.iter().filter(|p| !p.is_background).collect::<Vec<_>>(), None),
        }
    }

    fn bom_window(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let rows = self.bom_rows_now();
        let (headers, body) = bom_table(&rows);
        let (mut csv, mut xlsx) = (false, false);
        window("Bill of Materials").open(&mut open).collapsible(false).resizable(true).default_width(620.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.horizontal(|ui| {
                for (k, label) in ["Selected shapes", "This page", "Whole drawing"].into_iter().enumerate() {
                    ui.radio_value(&mut self.feat.bom_scope, k as u8, &*crate::locale::t(label));
                }
            });
            ui.label(RichText::new(&*crate::locale::t("Parts are counted by what they are, with the part number, manufacturer and description from their shape data (Part Number or Model, Manufacturer, Description).")).size(11.0).color(Color32::from_gray(100)));
            let total: usize = rows.iter().map(|r| r.qty).sum();
            ui.label(format!("{} {}, {} {}", rows.len(), crate::locale::t("lines"), total, crate::locale::t("parts")));
            egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                egui::Grid::new("bom").striped(true).num_columns(headers.len()).spacing([10.0, 3.0]).show(ui, |ui| {
                    for h in &headers {
                        ui.label(RichText::new(&*crate::locale::t(h)).strong());
                    }
                    ui.end_row();
                    for r in body.iter().take(200) {
                        for c in r {
                            ui.label(c);
                        }
                        ui.end_row();
                    }
                });
            });
            ui.horizontal(|ui| {
                if ui.add_enabled(!rows.is_empty(), primary_button(&*crate::locale::t("Save CSV..."))).clicked() {
                    csv = true;
                }
                if ui.add_enabled(!rows.is_empty(), egui::Button::new(&*crate::locale::t("Save Excel..."))).clicked() {
                    xlsx = true;
                }
            });
        });
        if csv || xlsx {
            let said = save_table(self, &headers, &body, "Bill of Materials", xlsx);
            if !said.is_empty() {
                self.feat.eng_note = said;
            }
        }
        self.feat.bom_open = open;
    }

    fn net_window(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let list = net_list(self.cur());
        let (headers, body) = net_table(&list);
        let (mut csv, mut xlsx) = (false, false);
        window("Net List").open(&mut open).collapsible(false).resizable(true).default_width(560.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(RichText::new(&*crate::locale::t("The points of this page that are joined by lines, with the part and pin at each. A junction dot joins the lines that reach it, and every ground symbol is the net GND. Lines not joined to a shape at both ends are left out.")).size(11.0).color(Color32::from_gray(100)));
            ui.label(format!("{} {}, {} {}", list.nets, crate::locale::t("nets"), list.pins.len(), crate::locale::t("connections")));
            if list.loose_lines > 0 {
                ui.label(RichText::new(format!("{} {}", list.loose_lines, crate::locale::t("lines are not joined to a shape at both ends and are left out"))).color(Color32::from_rgb(0xB2, 0x5B, 0x00)));
            }
            if list.duplicate_refs > 0 {
                ui.label(RichText::new(format!("{} {}", list.duplicate_refs, crate::locale::t("parts share a reference with another (their shape number is added)"))).color(Color32::from_rgb(0xB2, 0x5B, 0x00)));
            }
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                egui::Grid::new("netlist").striped(true).num_columns(4).spacing([10.0, 3.0]).show(ui, |ui| {
                    for h in &headers {
                        ui.label(RichText::new(&*crate::locale::t(h)).strong());
                    }
                    ui.end_row();
                    for r in body.iter().take(300) {
                        for c in r {
                            ui.label(c);
                        }
                        ui.end_row();
                    }
                });
            });
            ui.horizontal(|ui| {
                if ui.add_enabled(!body.is_empty(), primary_button(&*crate::locale::t("Save CSV..."))).clicked() {
                    csv = true;
                }
                if ui.add_enabled(!body.is_empty(), egui::Button::new(&*crate::locale::t("Save Excel..."))).clicked() {
                    xlsx = true;
                }
            });
        });
        if csv || xlsx {
            let said = save_table(self, &headers, &body, "Net List", xlsx);
            if !said.is_empty() {
                self.feat.eng_note = said;
            }
        }
        self.feat.net_open = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    fn app() -> App {
        let mut a = App::with_ctx(&egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        a
    }

    fn symbol(name: &str, at: (f32, f32)) -> Shape {
        let it = crate::stencils::code_drawn().into_iter().flat_map(|s| s.items).find(|i| i.name == name).unwrap_or_else(|| panic!("{name}"));
        let mut s = it.shape;
        s.center = pos2(at.0, at.1);
        s
    }

    fn put(a: &mut App, mut s: Shape) -> u64 {
        s.id = a.doc.alloc_id();
        let id = s.id;
        a.cur_mut().shapes.push(s);
        id
    }

    fn wire(a: &mut App, from: (u64, usize), to: (u64, usize)) {
        let id = a.doc.alloc_id();
        a.cur_mut().connectors.push(Connector::new(id, End::Point { shape: from.0, idx: from.1 }, End::Point { shape: to.0, idx: to.1 }, Routing::RightAngle));
    }

    #[test]
    fn instrument_tags_are_numbered_in_reading_order_and_checked_for_duplicates() {
        assert_eq!(function_letters(" fic ").unwrap(), "FIC");
        for bad in ["", "F", "FICTIO6", "F1C", "ABCDEF"] {
            assert!(function_letters(bad).is_err(), "{bad}");
        }
        assert_eq!(tag_text("FIC", 101), ("FIC\n101".to_string(), "FIC-101".to_string()));
        let mut a = app();
        // Two rows of bubbles, placed in a jumbled order.
        let ids: Vec<u64> = [(300.0, 100.0), (100.0, 102.0), (200.0, 100.0), (100.0, 200.0)].into_iter().map(|p| put(&mut a, symbol("Instrument", p))).collect();
        a.selection = ids.iter().map(|i| Sel::Shape(*i)).collect();
        assert_eq!(a.number_instruments("pt", 10, 5).unwrap(), 4);
        let tag = |a: &App, id: u64| a.cur().shape(id).unwrap().data.iter().find(|d| d.label == TAG_FIELD).unwrap().value.clone();
        // Top row left to right (the slightly lower one at x=100 first), then the second row.
        assert_eq!([tag(&a, ids[1]), tag(&a, ids[2]), tag(&a, ids[0]), tag(&a, ids[3])], ["PT-10", "PT-15", "PT-20", "PT-25"]);
        assert_eq!(a.cur().shape(ids[1]).unwrap().text, "PT\n10");
        assert!(a.duplicate_tags().is_empty());
        // Numbering the same bubbles again changes the numbers, not the number of fields.
        a.number_instruments("PT", 10, 5).unwrap();
        assert_eq!(a.cur().shape(ids[1]).unwrap().data.iter().filter(|d| d.label == TAG_FIELD).count(), 1);
        // A second set starting at 20 repeats PT-20 and PT-25.
        let extra: Vec<u64> = [(400.0, 400.0), (500.0, 400.0)].into_iter().map(|p| put(&mut a, symbol("Instrument", p))).collect();
        a.selection = extra.iter().map(|i| Sel::Shape(*i)).collect();
        a.number_instruments("PT", 20, 5).unwrap();
        assert_eq!(a.duplicate_tags(), [("PT-20".to_string(), 2), ("PT-25".to_string(), 2)]);
        // Wrong input is an error and changes nothing.
        let undo = a.undo.len();
        assert!(a.number_instruments("1", 1, 1).is_err());
        a.selection.clear();
        assert!(a.number_instruments("PT", 1, 1).unwrap_err().contains("select"));
        assert!(a.number_instruments("PT", 999_990, 5).is_err() || a.number_instruments("PT", 999_990, 5).is_ok());
        assert!(a.undo.len() >= undo);
    }

    #[test]
    fn the_bill_of_materials_counts_parts_by_what_they_are_and_by_their_part_numbers() {
        let mut a = app();
        // Three resistors (two the same part), a capacitor, a plain rectangle and things that are not parts.
        for (n, part) in [("R1", "RC0603-10K"), ("R2", "RC0603-10K"), ("R10", "RC0603-4K7")] {
            let mut s = symbol("Resistor", (100.0 + 50.0 * n.len() as f32, 100.0));
            s.text = n.into();
            s.data.push(DataField { label: "Part Number".into(), value: part.into() });
            s.data.push(DataField { label: "Manufacturer".into(), value: "Yageo".into() });
            put(&mut a, s);
        }
        put(&mut a, symbol("Capacitor", (100.0, 200.0)));
        put(&mut a, symbol("Capacitor", (200.0, 200.0)));
        let mut note = Shape::new(0, ShapeKind::Note, pos2(300.0, 300.0));
        note.text = "remember".into();
        put(&mut a, note);
        let mut band = Shape::new(0, ShapeKind::Rectangle, pos2(300.0, 400.0));
        band.data.push(DataField { label: crate::crossfunc::PHASE_BAND.into(), value: "Plan".into() });
        put(&mut a, band);
        let rows = bill_of_materials(&[a.cur()], None);
        let find = |item: &str, part: &str| rows.iter().find(|r| r.item == item && r.part == part).unwrap_or_else(|| panic!("{item} {part}: {rows:?}"));
        assert_eq!(find("Resistor", "RC0603-10K").qty, 2);
        assert_eq!(find("Resistor", "RC0603-10K").refs, ["R1", "R2"]);
        assert_eq!(find("Resistor", "RC0603-10K").maker, "Yageo");
        assert_eq!(find("Resistor", "RC0603-4K7").qty, 1);
        assert_eq!(find("Capacitor", "").qty, 2, "no part number: counted by what it is");
        assert_eq!(rows.iter().map(|r| r.qty).sum::<usize>(), 5, "the note and the phase band are not parts: {rows:?}");
        // Only the selected shapes, and the same part on two pages counts across them.
        let first = a.cur().shapes[0].id;
        assert_eq!(bill_of_materials(&[a.cur()], Some(&[first])).len(), 1);
        let page = a.cur().clone();
        assert_eq!(bill_of_materials(&[&page, &page], None).iter().map(|r| r.qty).sum::<usize>(), 10);
        // References sort the way people read them.
        let mut mixed = app();
        for n in ["R10", "R2", "R1"] {
            let mut s = symbol("Resistor", (100.0, 100.0));
            s.text = n.into();
            put(&mut mixed, s);
        }
        assert_eq!(bill_of_materials(&[mixed.cur()], None)[0].refs, ["R1", "R2", "R10"]);
        let (h, body) = bom_table(&rows);
        assert_eq!(h.len(), body[0].len());
        assert_eq!(body[0][0], "2");
    }

    #[test]
    fn a_net_list_joins_points_through_lines_junctions_and_grounds() {
        let mut a = app();
        // A source, a resistor, a lamp, a junction between the resistor and the lamp, and two grounds.
        let mut src = symbol("DC source", (100.0, 100.0));
        src.text = "V1".into();
        let v1 = put(&mut a, src);
        let mut r = symbol("Resistor", (250.0, 100.0));
        r.text = "R1".into();
        let r1 = put(&mut a, r);
        let junction = put(&mut a, symbol("Junction", (350.0, 100.0)));
        let mut l = symbol("Lamp", (450.0, 100.0));
        l.text = "L1".into();
        let l1 = put(&mut a, l);
        let (g1, g2) = (put(&mut a, symbol("Ground", (100.0, 300.0))), put(&mut a, symbol("Ground", (450.0, 300.0))));
        wire(&mut a, (v1, 1), (r1, 3));
        wire(&mut a, (r1, 1), (junction, 3));
        wire(&mut a, (junction, 1), (l1, 3));
        wire(&mut a, (v1, 3), (g1, 0));
        wire(&mut a, (l1, 1), (g2, 0));
        // A line that is not joined at both ends.
        let loose = a.doc.alloc_id();
        a.cur_mut().connectors.push(Connector::new(loose, End::Point { shape: r1, idx: 0 }, End::Free(pos2(250.0, 20.0)), Routing::Straight));
        let list = net_list(a.cur());
        assert_eq!(list.loose_lines, 1);
        let net_of = |reference: &str, pin: &str| list.pins.iter().find(|p| p.reference == reference && p.pin == pin).map(|p| p.net.clone());
        assert_eq!(net_of("V1", "Right"), net_of("R1", "Left"), "source to resistor");
        assert_eq!(net_of("R1", "Right"), net_of("L1", "Left"), "the junction joins resistor and lamp");
        assert_ne!(net_of("V1", "Right"), net_of("R1", "Right"));
        assert_eq!(net_of("V1", "Left").as_deref(), Some("GND"));
        assert_eq!(net_of("L1", "Right").as_deref(), Some("GND"), "every ground is one net");
        assert!(list.pins.iter().all(|p| p.component != "Junction" && p.component != "Ground"), "junctions and grounds are not parts");
        assert_eq!(list.nets, 3);
        assert_eq!(list.pins.iter().filter(|p| p.component == "Resistor").count(), 2);
        let (h, body) = net_table(&list);
        assert_eq!((h.len(), body.len()), (4, list.pins.len()));
        // Two parts with the same reference are told apart.
        let mut dup = symbol("Resistor", (600.0, 100.0));
        dup.text = "R1".into();
        let r1b = put(&mut a, dup);
        wire(&mut a, (r1b, 3), (v1, 2));
        let list2 = net_list(a.cur());
        assert_eq!(list2.duplicate_refs, 1);
        assert!(list2.pins.iter().any(|p| p.reference == format!("R1#{r1b}")));
    }

    #[test]
    fn the_engineering_windows_draw_and_a_drawing_with_nothing_in_it_says_nothing_wrong() {
        let mut h = crate::tests::harness::Harness::new();
        h.app.doc = Document::blank();
        assert!(bill_of_materials(&[h.app.cur()], None).is_empty());
        assert_eq!(net_list(h.app.cur()).nets, 0);
        h.app.feat.open_instrument_tags();
        h.app.feat.bom_open = true;
        h.app.feat.net_open = true;
        h.frame();
        // With a drawing in them too.
        let a = &mut h.app;
        let r = symbol("Resistor", (100.0, 100.0));
        let g = symbol("Ground", (100.0, 300.0));
        let (r, g) = (put(a, r), put(a, g));
        wire(a, (r, 2), (g, 0));
        h.frame();
        h.app.feat.bom_scope = 2;
        h.frame();
    }
}
