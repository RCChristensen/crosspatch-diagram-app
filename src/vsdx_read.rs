//! Reading Visio .vsdx drawings and .vssx stencils (Open Packaging ZIP + XML).
//!
//! Shapes keep their own outline (from the Geometry sections), colours, text and pictures.
//! Groups are flattened into one shape with several coloured paths, so icons stay one piece.

use crate::model::*;
use base64::Engine;
use eframe::egui::{Color32, Pos2, pos2, vec2};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// One shape from a stencil (a Visio master or an imported picture).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StencilItem {
    pub name: String,
    pub shape: Shape,
    #[serde(default)]
    pub images: BTreeMap<String, String>,
}

pub struct VisioFile {
    pub doc: Document,
    pub masters: Vec<StencilItem>,
    pub skipped_pictures: usize,
}

type Parts = HashMap<String, Vec<u8>>;

fn load_parts(bytes: &[u8]) -> Result<Parts, String> {
    load_parts_within(bytes, crate::limits::ArchiveLimits::default())
}

#[cfg(test)]
pub(crate) fn load_parts_for_tests(bytes: &[u8], lim: crate::limits::ArchiveLimits) -> Result<Parts, String> {
    load_parts_within(bytes, lim)
}

fn load_parts_within(bytes: &[u8], lim: crate::limits::ArchiveLimits) -> Result<Parts, String> {
    crate::limits::read_zip_parts(bytes, lim, |n| Some(n.trim_start_matches('/').to_lowercase()))
        .map(|v| v.into_iter().collect())
        .map_err(|e| if e == "this isn't a zip-based file" { "this isn't a .vsdx/.vssx file (old .vsd/.vss files must be saved as .vsdx in Visio first)".to_string() } else { e })
}

fn xml_text(parts: &Parts, name: &str) -> Option<String> {
    let b = parts.get(&name.to_lowercase())?;
    Some(String::from_utf8_lossy(b).trim_start_matches('\u{feff}').to_string())
}

fn resolve(dir: &str, target: &str) -> String {
    if let Some(t) = target.strip_prefix('/') {
        return t.to_lowercase();
    }
    let mut segs: Vec<&str> = if dir.is_empty() { vec![] } else { dir.split('/').collect() };
    for s in target.split('/') {
        match s {
            ".." => {
                segs.pop();
            }
            "." | "" => {}
            s => segs.push(s),
        }
    }
    segs.join("/").to_lowercase()
}

/// Relationships of a part: id -> (type, resolved target).
fn rels(parts: &Parts, part: &str) -> HashMap<String, (String, String)> {
    let (dir, name) = match part.rfind('/') {
        Some(i) => (&part[..i], &part[i + 1..]),
        None => ("", part),
    };
    let path = if dir.is_empty() { format!("_rels/{name}.rels") } else { format!("{dir}/_rels/{name}.rels") };
    let mut out = HashMap::new();
    let Some(text) = xml_text(parts, &path) else { return out };
    let Ok(x) = roxmltree::Document::parse(&text) else { return out };
    for n in x.descendants().filter(|n| n.tag_name().name() == "Relationship") {
        if n.attribute("TargetMode") == Some("External") {
            continue;
        }
        if let (Some(id), Some(t), Some(target)) = (n.attribute("Id"), n.attribute("Type"), n.attribute("Target")) {
            out.insert(id.to_string(), (t.to_string(), resolve(dir, target)));
        }
    }
    out
}

fn find_rel<'a>(r: &'a HashMap<String, (String, String)>, suffix: &str) -> Option<&'a String> {
    r.values().find(|(t, _)| t.ends_with(suffix)).map(|(_, p)| p)
}

fn rel_id(n: roxmltree::Node) -> Option<String> {
    n.attributes().find(|a| a.name() == "id").map(|a| a.value().to_string())
}

#[derive(Clone, Default, Debug)]
struct Cell {
    v: String,
    f: String,
}

#[derive(Clone, Default, Debug)]
struct Row {
    t: String,
    ix: u32,
    n: String,
    del: bool,
    cells: HashMap<String, Cell>,
}

#[derive(Clone, Default, Debug)]
struct Sec {
    n: String,
    ix: u32,
    del: bool,
    cells: HashMap<String, Cell>,
    rows: Vec<Row>,
}

#[derive(Clone, Default, Debug)]
struct Raw {
    id: u32,
    typ: String,
    master: Option<u32>,
    master_shape: Option<u32>,
    styles: [Option<u32>; 3],
    cells: HashMap<String, Cell>,
    sections: Vec<Sec>,
    text: Option<String>,
    children: Option<Vec<Raw>>,
    /// Resolved part path of an embedded picture.
    picture: Option<String>,
    del: bool,
}

fn parse_cells(n: roxmltree::Node) -> HashMap<String, Cell> {
    n.children()
        .filter(|c| c.tag_name().name() == "Cell")
        .filter_map(|c| {
            Some((c.attribute("N")?.to_string(), Cell { v: c.attribute("V").unwrap_or("").to_string(), f: c.attribute("F").unwrap_or("").to_string() }))
        })
        .collect()
}

fn parse_section(n: roxmltree::Node) -> Sec {
    Sec {
        n: n.attribute("N").unwrap_or("").to_string(),
        ix: n.attribute("IX").and_then(|v| v.parse().ok()).unwrap_or(0),
        del: n.attribute("Del") == Some("1"),
        cells: parse_cells(n),
        rows: n
            .children()
            .filter(|c| c.tag_name().name() == "Row")
            .enumerate()
            .map(|(i, r)| Row {
                t: r.attribute("T").unwrap_or("").to_string(),
                ix: r.attribute("IX").and_then(|v| v.parse().ok()).unwrap_or(i as u32),
                n: r.attribute("N").unwrap_or("").to_string(),
                del: r.attribute("Del") == Some("1"),
                cells: parse_cells(r),
            })
            .collect(),
    }
}

/// Groups nested deeper than this are cut off: real drawings stay far below it, and a file that nests thousands of levels
/// would overflow the stack of every function that walks the tree.
const MAX_SHAPE_DEPTH: u32 = 64;

fn parse_shape(n: roxmltree::Node, rel_map: &HashMap<String, (String, String)>, depth: u32) -> Raw {
    let num = |a: &str| n.attribute(a).and_then(|v| v.parse::<u32>().ok());
    let mut r = Raw {
        id: num("ID").unwrap_or(0),
        typ: n.attribute("Type").unwrap_or("Shape").to_string(),
        master: num("Master"),
        master_shape: num("MasterShape"),
        styles: [num("LineStyle"), num("FillStyle"), num("TextStyle")],
        del: n.attribute("Del") == Some("1"),
        ..Default::default()
    };
    r.cells = parse_cells(n);
    for c in n.children() {
        match c.tag_name().name() {
            "Section" => r.sections.push(parse_section(c)),
            "Text" => {
                let t: String = c.descendants().filter(|d| d.is_text()).filter_map(|d| d.text()).collect();
                r.text = Some(t.trim_end_matches(['\n', '\r']).replace(['\r', '\u{2028}'], "\n"));
            }
            "Shapes" => {
                if depth < MAX_SHAPE_DEPTH {
                    r.children = Some(c.children().filter(|s| s.tag_name().name() == "Shape").map(|s| parse_shape(s, rel_map, depth + 1)).collect());
                } else if c.children().any(|s| s.tag_name().name() == "Shape") {
                    crate::limits::note_nesting_cut();
                }
            }
            "ForeignData" => {
                if let Some(id) = c.descendants().find(|d| d.tag_name().name() == "Rel").and_then(rel_id) {
                    r.picture = rel_map.get(&id).map(|(_, p)| p.clone());
                }
            }
            _ => {}
        }
    }
    r
}

/// How many levels of groups the tree parsed from `n` has (for tests).
#[cfg(test)]
pub(crate) fn parse_shape_for_tests(n: roxmltree::Node) -> u32 {
    fn levels(r: &Raw) -> u32 {
        1 + r.children.iter().flatten().map(levels).max().unwrap_or(0)
    }
    levels(&parse_shape(n, &HashMap::new(), 0))
}

/// Cells that hold a position, a size, an angle or a line width: these are held to `limits::MAX_COORD`.
fn is_geometry_cell(name: &str) -> bool {
    matches!(
        name,
        "PinX" | "PinY" | "Width" | "Height" | "Angle" | "LocPinX" | "LocPinY" | "BeginX" | "BeginY" | "EndX" | "EndY" | "LineWeight" | "TxtPinX" | "TxtPinY" | "TxtWidth" | "TxtHeight" | "TxtLocPinX" | "TxtLocPinY" | "TxtAngle" | "ShapeShdwOffsetX" | "ShapeShdwOffsetY"
    )
}

fn find_in_tree(shapes: &[Raw], id: u32) -> Option<&Raw> {
    for s in shapes {
        if s.id == id {
            return Some(s);
        }
        if let Some(ch) = &s.children
            && let Some(f) = find_in_tree(ch, id) {
                return Some(f);
            }
    }
    None
}

#[derive(Clone, Default)]
struct StyleSheet {
    cells: HashMap<String, Cell>,
    sections: Vec<Sec>,
    parents: [Option<u32>; 3],
}

const PALETTE: [u32; 24] = [
    0x000000, 0xFFFFFF, 0xFF0000, 0x00FF00, 0x0000FF, 0xFFFF00, 0xFF00FF, 0x00FFFF, 0x800000, 0x008000, 0x000080, 0x808000, 0x800080, 0x008080,
    0xC0C0C0, 0xE6E6E6, 0xCDCDCD, 0xB3B3B3, 0x9A9A9A, 0x808080, 0x666666, 0x4D4D4D, 0x333333, 0x1A1A1A,
];

fn parse_color(v: &str) -> Option<Color32> {
    let v = v.trim();
    if let Some(h) = v.strip_prefix('#') {
        let n = u32::from_str_radix(h.get(..6)?, 16).ok()?;
        return Some(Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8));
    }
    let i: usize = v.parse().ok()?;
    PALETTE.get(i).map(|n| Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, *n as u8))
}

/// 2-D affine transform: x' = a x + c y + e, y' = b x + d y + f.
#[derive(Clone, Copy)]
struct Aff {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
}

impl Aff {
    const ID: Aff = Aff { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 };
    fn then(self, o: Aff) -> Aff {
        // Apply self first, then o.
        Aff {
            a: o.a * self.a + o.c * self.b,
            b: o.b * self.a + o.d * self.b,
            c: o.a * self.c + o.c * self.d,
            d: o.b * self.c + o.d * self.d,
            e: o.a * self.e + o.c * self.f + o.e,
            f: o.b * self.e + o.d * self.f + o.f,
        }
    }
    fn apply(&self, p: Pos2) -> Pos2 {
        pos2(self.a * p.x + self.c * p.y + self.e, self.b * p.x + self.d * p.y + self.f)
    }
}

/// A shape together with the master shape it inherits from.
struct View<'a> {
    r: &'a Raw,
    m: Option<&'a Raw>,
    master_id: Option<u32>,
}

struct Ctx {
    parts: Parts,
    masters: HashMap<u32, Vec<Raw>>,
    styles: HashMap<u32, StyleSheet>,
    images: BTreeMap<String, String>,
    skipped: usize,
}

impl Ctx {
    fn style_cell(&self, id: Option<u32>, cat: usize, name: &str, depth: u32) -> Option<&Cell> {
        let s = self.styles.get(&id?)?;
        if depth > 12 {
            return None;
        }
        s.cells.get(name).or_else(|| self.style_cell(s.parents[cat], cat, name, depth + 1))
    }

    fn style_row(&self, id: Option<u32>, cat: usize, sec: &str, name: &str, depth: u32) -> Option<&Cell> {
        let s = self.styles.get(&id?)?;
        if depth > 12 {
            return None;
        }
        s.sections
            .iter()
            .find(|x| x.n == sec)
            .and_then(|x| x.rows.iter().find(|r| r.ix == 0))
            .and_then(|r| r.cells.get(name))
            .or_else(|| self.style_row(s.parents[cat], cat, sec, name, depth + 1))
    }

    fn cat(name: &str) -> usize {
        if name.starts_with("Line") || name.contains("Arrow") || name == "Rounding" {
            0
        } else if name.starts_with("Fill") || name.starts_with("Shdw") {
            1
        } else {
            2
        }
    }

    fn cell<'a>(&'a self, v: &View<'a>, name: &str) -> Option<&'a Cell> {
        let cat = Self::cat(name);
        v.r.cells
            .get(name)
            .or_else(|| v.m.and_then(|m| m.cells.get(name)))
            .or_else(|| self.style_cell(v.r.styles[cat].or(v.m.and_then(|m| m.styles[cat])), cat, name, 0))
    }

    fn num(&self, v: &View, name: &str) -> Option<f32> {
        self.cell(v, name).and_then(|c| if is_geometry_cell(name) { crate::limits::bounded_f32(&c.v) } else { crate::limits::finite_f32(&c.v) })
    }

    fn row_cell<'a>(&'a self, v: &View<'a>, sec: &str, name: &str) -> Option<&'a Cell> {
        let from = |r: &'a Raw| r.sections.iter().find(|x| x.n == sec).and_then(|x| x.rows.iter().find(|r| r.ix == 0)).and_then(|r| r.cells.get(name));
        from(v.r).or_else(|| v.m.and_then(from)).or_else(|| self.style_row(v.r.styles[2].or(v.m.and_then(|m| m.styles[2])), 2, sec, name, 0))
    }

    fn text(&self, v: &View) -> String {
        v.r.text.clone().or_else(|| v.m.and_then(|m| m.text.clone())).unwrap_or_default()
    }

    fn style(&self, v: &View) -> Style {
        let mut st = Style::default();
        let n = |name: &str| self.num(v, name);
        let col = |name: &str| self.cell(v, name).and_then(|c| parse_color(&c.v));
        if let Some(c) = col("FillForegnd") {
            let tr = n("FillForegndTrans").unwrap_or(0.0).clamp(0.0, 1.0);
            st.fill = Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), ((1.0 - tr) * 255.0) as u8);
        }
        st.no_fill = n("FillPattern").map(|p| p == 0.0).unwrap_or(false);
        // Visio's linear gradient patterns: the background colour is the gradient's second colour.
        if let Some(p) = n("FillPattern").filter(|p| (25.0..=40.0).contains(p))
            && let Some(c2) = col("FillBkgnd") {
                st.fill2 = Some(c2);
                st.grad_vertical = !(p == 25.0 || p == 26.0);
            }
        if let Some(c) = col("LineColor") {
            st.line = c;
        }
        let pat = n("LinePattern").unwrap_or(1.0);
        st.no_line = pat == 0.0;
        st.pattern = match pat as i32 {
            0 | 1 => LinePattern::Solid,
            3 | 10 | 16 => LinePattern::Dot,
            4..=6 => LinePattern::DashDot,
            7..=9 => LinePattern::LongDash,
            _ => LinePattern::Dash,
        };
        st.line_width = (n("LineWeight").unwrap_or(0.75 / 72.0) * 72.0).clamp(0.1, 24.0);
        st.shadow = n("ShdwPattern").is_some_and(|p| p > 0.0);
        if st.shadow {
            let off = n("ShapeShdwOffsetX").map(|x| x.abs() * PX_PER_INCH).unwrap_or(4.0);
            st.shadow_size = if off >= 10.0 { 2 } else if off >= 6.0 { 1 } else { 0 };
        }
        let rc = |name: &str| self.row_cell(v, "Character", name);
        st.text_color = rc("Color").and_then(|c| parse_color(&c.v)).unwrap_or(Color32::BLACK);
        st.font_size = rc("Size").and_then(|c| crate::limits::bounded_f32(&c.v)).map(|s| (s * 72.0).clamp(4.0, 120.0)).unwrap_or(12.0);
        let bits = rc("Style").and_then(|c| crate::limits::finite_f32(&c.v)).unwrap_or(0.0) as u32;
        st.bold = bits & 1 != 0;
        st.italic = bits & 2 != 0;
        st.align = match self.row_cell(v, "Paragraph", "HorzAlign").and_then(|c| crate::limits::finite_f32(&c.v)).unwrap_or(1.0) as i32 {
            0 => HAlign::Left,
            2 => HAlign::Right,
            _ => HAlign::Center,
        };
        st
    }

    /// Geometry sections merged with the master's (instance rows override by index).
    fn geometry(&self, v: &View) -> Vec<Sec> {
        let mut map: BTreeMap<u32, Sec> = BTreeMap::new();
        if let Some(m) = v.m {
            for s in m.sections.iter().filter(|s| s.n == "Geometry" && !s.del) {
                map.insert(s.ix, s.clone());
            }
        }
        for s in v.r.sections.iter().filter(|s| s.n == "Geometry") {
            if s.del {
                map.remove(&s.ix);
                continue;
            }
            let e = map.entry(s.ix).or_insert_with(|| Sec { n: s.n.clone(), ix: s.ix, ..Default::default() });
            for (k, c) in &s.cells {
                e.cells.insert(k.clone(), c.clone());
            }
            for row in &s.rows {
                match e.rows.iter_mut().position(|r| r.ix == row.ix) {
                    Some(i) if row.del => {
                        e.rows.remove(i);
                    }
                    Some(i) => {
                        let er = &mut e.rows[i];
                        if !row.t.is_empty() {
                            er.t = row.t.clone();
                        }
                        for (k, c) in &row.cells {
                            er.cells.insert(k.clone(), c.clone());
                        }
                    }
                    None if !row.del => e.rows.push(row.clone()),
                    None => {}
                }
            }
            e.rows.sort_by_key(|r| r.ix);
        }
        map.into_values().collect()
    }

    fn xform(&self, v: &View) -> (Aff, f32, f32) {
        let w = self.num(v, "Width").unwrap_or(1.0);
        let h = self.num(v, "Height").unwrap_or(1.0);
        let px = self.num(v, "PinX").unwrap_or(w / 2.0);
        let py = self.num(v, "PinY").unwrap_or(h / 2.0);
        let lx = self.num(v, "LocPinX").unwrap_or(w / 2.0);
        let ly = self.num(v, "LocPinY").unwrap_or(h / 2.0);
        let ang = self.num(v, "Angle").unwrap_or(0.0);
        let fx = if self.num(v, "FlipX").unwrap_or(0.0) != 0.0 { -1.0 } else { 1.0 };
        let fy = if self.num(v, "FlipY").unwrap_or(0.0) != 0.0 { -1.0 } else { 1.0 };
        let (s, c) = ang.sin_cos();
        let t1 = Aff { e: -lx, f: -ly, ..Aff::ID };
        let fl = Aff { a: fx, d: fy, ..Aff::ID };
        let rot = Aff { a: c, b: s, c: -s, d: c, e: 0.0, f: 0.0 };
        let t2 = Aff { e: px, f: py, ..Aff::ID };
        (t1.then(fl).then(rot).then(t2), w, h)
    }

    fn children<'a>(&'a self, v: &View<'a>) -> Vec<View<'a>> {
        let master_shapes = v.master_id.and_then(|id| self.masters.get(&id));
        match &v.r.children {
            Some(ch) => ch
                .iter()
                .filter(|c| !c.del)
                .map(|c| {
                    let (m, mid) = match c.master {
                        Some(id) => (self.masters.get(&id).and_then(|ms| ms.first()), Some(id)),
                        None => (c.master_shape.and_then(|ms| master_shapes.and_then(|t| find_in_tree(t, ms))), v.master_id),
                    };
                    View { r: c, m, master_id: mid }
                })
                .collect(),
            None => match v.m.and_then(|m| m.children.as_ref()) {
                Some(ch) => ch.iter().filter(|c| !c.del).map(|c| View { r: c, m: None, master_id: None }).collect(),
                None => vec![],
            },
        }
    }

    fn picture_key(&mut self, part: &str) -> String {
        let Some(bytes) = self.parts.get(part) else {
            self.skipped += 1;
            return "missing".into();
        };
        if !crate::emf::is_emf(bytes) && image::load_from_memory(bytes).is_err() {
            // WMF and other odd formats can't be shown yet.
            self.skipped += 1;
            return "unsupported".into();
        }
        let key = image_key(bytes);
        self.images.entry(key.clone()).or_insert_with(|| base64::engine::general_purpose::STANDARD.encode(bytes));
        key
    }
}

pub fn image_key(bytes: &[u8]) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut h);
    format!("img-{:016x}", h.finish())
}

fn f(row: &Row, n: &str) -> f32 {
    row.cells.get(n).and_then(|c| crate::limits::bounded_f32(&c.v)).unwrap_or(0.0)
}

/// Circle through three points, sampled from a to c passing through b.
fn arc3(a: Pos2, b: Pos2, c: Pos2, out: &mut Vec<Pos2>) {
    let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
    if d.abs() < 1e-9 {
        out.push(c);
        return;
    }
    let a2 = a.x * a.x + a.y * a.y;
    let b2 = b.x * b.x + b.y * b.y;
    let c2 = c.x * c.x + c.y * c.y;
    let ux = (a2 * (b.y - c.y) + b2 * (c.y - a.y) + c2 * (a.y - b.y)) / d;
    let uy = (a2 * (c.x - b.x) + b2 * (a.x - c.x) + c2 * (b.x - a.x)) / d;
    let ctr = pos2(ux, uy);
    let r = ctr.distance(a);
    let ang = |p: Pos2| (p.y - uy).atan2(p.x - ux);
    let (t0, tb, mut t1) = (ang(a), ang(b), ang(c));
    let tau = std::f32::consts::TAU;
    // Pick the direction that passes through b.
    let norm = |x: f32| x.rem_euclid(tau);
    let ccw = norm(tb - t0) < norm(t1 - t0);
    if ccw {
        t1 = t0 + norm(t1 - t0);
    } else {
        t1 = t0 - norm(t0 - t1);
    }
    let n = 20;
    for i in 1..=n {
        let t = t0 + (t1 - t0) * i as f32 / n as f32;
        out.push(pos2(ux + r * t.cos(), uy + r * t.sin()));
    }
}

fn numbers_in(formula: &str) -> Vec<f32> {
    let inner = formula.find('(').map(|i| &formula[i + 1..]).unwrap_or(formula);
    inner.trim_end_matches(')').split(',').filter_map(crate::limits::bounded_f32).collect()
}

/// Turn geometry rows into polylines (shape-local inches, y up). Returns (points, closed, fill, line).
fn geom_paths(secs: &[Sec], w: f32, h: f32) -> Vec<(Vec<Pos2>, bool, bool, bool)> {
    let mut out = Vec::new();
    for sec in secs {
        let no_fill = sec.cells.get("NoFill").is_some_and(|c| c.v.trim() == "1");
        let no_line = sec.cells.get("NoLine").is_some_and(|c| c.v.trim() == "1");
        if sec.cells.get("NoShow").is_some_and(|c| c.v.trim() == "1") {
            continue;
        }
        let mut cur: Vec<Pos2> = Vec::new();
        let flush = |cur: &mut Vec<Pos2>, out: &mut Vec<(Vec<Pos2>, bool, bool, bool)>| {
            if cur.len() >= 2 {
                let closed = cur.first().unwrap().distance(*cur.last().unwrap()) < 1e-4 * (w + h).max(1e-3) * 10.0;
                out.push((std::mem::take(cur), closed, !no_fill, !no_line));
            }
            cur.clear();
        };
        for row in &sec.rows {
            let x = f(row, "X");
            let y = f(row, "Y");
            let last = cur.last().copied().unwrap_or(pos2(0.0, 0.0));
            match row.t.as_str() {
                "MoveTo" => {
                    flush(&mut cur, &mut out);
                    cur.push(pos2(x, y));
                }
                "RelMoveTo" => {
                    flush(&mut cur, &mut out);
                    cur.push(pos2(x * w, y * h));
                }
                "LineTo" | "SplineStart" | "SplineKnot" => cur.push(pos2(x, y)),
                "RelLineTo" => cur.push(pos2(x * w, y * h)),
                "ArcTo" => {
                    let p1 = pos2(x, y);
                    let a = f(row, "A");
                    let d = p1 - last;
                    if a.abs() < 1e-6 || d.length() < 1e-6 {
                        cur.push(p1);
                    } else {
                        let n = vec2(d.y, -d.x) / d.length();
                        let mid = last + d * 0.5 + n * a;
                        arc3(last, mid, p1, &mut cur);
                    }
                }
                "EllipticalArcTo" | "RelEllipticalArcTo" => {
                    let rel = row.t.starts_with("Rel");
                    let sc = |px: f32, py: f32| if rel { pos2(px * w, py * h) } else { pos2(px, py) };
                    let p1 = sc(x, y);
                    let ctl = sc(f(row, "A"), f(row, "B"));
                    let ang = f(row, "C");
                    let ratio = f(row, "D");
                    let ratio = if ratio.abs() < 1e-6 { 1.0 } else { ratio };
                    // Map the ellipse to a circle, take the 3-point arc, map back.
                    let (s, c) = ang.sin_cos();
                    let fwd = |p: Pos2| {
                        let rx = p.x * c + p.y * s;
                        let ry = -p.x * s + p.y * c;
                        pos2(rx / ratio, ry)
                    };
                    let back = |p: Pos2| {
                        let rx = p.x * ratio;
                        pos2(rx * c - p.y * s, rx * s + p.y * c)
                    };
                    let mut tmp = Vec::new();
                    arc3(fwd(last), fwd(ctl), fwd(p1), &mut tmp);
                    cur.extend(tmp.into_iter().map(back));
                }
                "Ellipse" => {
                    flush(&mut cur, &mut out);
                    let ctr = pos2(x, y);
                    let a = pos2(f(row, "A"), f(row, "B")) - ctr;
                    let b = pos2(f(row, "C"), f(row, "D")) - ctr;
                    let mut pts: Vec<Pos2> = (0..=40)
                        .map(|i| {
                            let t = std::f32::consts::TAU * i as f32 / 40.0;
                            ctr + a * t.cos() + b * t.sin()
                        })
                        .collect();
                    pts.pop();
                    pts.push(pts[0]);
                    out.push((pts, true, !no_fill, !no_line));
                }
                "PolylineTo" => {
                    let formula = row.cells.get("A").map(|c| c.f.clone()).unwrap_or_default();
                    let nums = numbers_in(&formula);
                    if nums.len() >= 2 {
                        let (xt, yt) = (nums[0], nums[1]);
                        for p in nums[2..].chunks(2) {
                            if p.len() == 2 {
                                cur.push(pos2(if xt == 0.0 { p[0] * w } else { p[0] }, if yt == 0.0 { p[1] * h } else { p[1] }));
                            }
                        }
                    }
                    cur.push(pos2(x, y));
                }
                "NURBSTo" => {
                    // Approximate the spline through its control points.
                    let formula = row.cells.get("E").map(|c| c.f.clone()).unwrap_or_default();
                    let nums = numbers_in(&formula);
                    if nums.len() >= 4 {
                        let (xt, yt) = (nums[2], nums[3]);
                        for p in nums[4..].chunks(4) {
                            if p.len() >= 2 {
                                cur.push(pos2(if xt == 0.0 { p[0] * w } else { p[0] }, if yt == 0.0 { p[1] * h } else { p[1] }));
                            }
                        }
                    }
                    cur.push(pos2(x, y));
                }
                "RelCubBezTo" | "RelQuadBezTo" => {
                    let p1 = pos2(x * w, y * h);
                    let c1 = pos2(f(row, "A") * w, f(row, "B") * h);
                    let cubic = row.t == "RelCubBezTo";
                    let c2 = if cubic { pos2(f(row, "C") * w, f(row, "D") * h) } else { c1 };
                    for i in 1..=16 {
                        let t = i as f32 / 16.0;
                        let u = 1.0 - t;
                        let p = if cubic {
                            last.to_vec2() * u * u * u + c1.to_vec2() * 3.0 * u * u * t + c2.to_vec2() * 3.0 * u * t * t + p1.to_vec2() * t * t * t
                        } else {
                            last.to_vec2() * u * u + c1.to_vec2() * 2.0 * u * t + p1.to_vec2() * t * t
                        };
                        cur.push(p.to_pos2());
                    }
                }
                _ => {}
            }
        }
        flush(&mut cur, &mut out);
    }
    out
}

enum Built {
    Shape(Shape),
    Line { conn: Connector, begin: Pos2, end: Pos2 },
}

/// Collect paths and pictures of a shape and its children into `top`-local coordinates.
fn collect(ctx: &mut Ctx, v: &View, to_top: Aff, is_top: bool, paths: &mut Vec<GeomPath>, pics: &mut Vec<(String, [Pos2; 4])>, texts: &mut Vec<String>) {
    let (_, w, h) = ctx.xform(v);
    let st = ctx.style(v);
    let geom = ctx.geometry(v);
    for (pts, closed, fill, line) in geom_paths(&geom, w, h) {
        let pts: Vec<Pos2> = pts.into_iter().map(|p| to_top.apply(p)).collect();
        paths.push(GeomPath {
            pts,
            closed,
            fill: fill && !st.no_fill,
            line: line && !st.no_line,
            fill_color: if is_top { None } else { Some(st.fill) },
            line_color: if is_top { None } else { Some(st.line) },
            line_width: if is_top { None } else { Some(st.line_width) },
        });
    }
    if let Some(pic) = v.r.picture.clone().or_else(|| v.m.and_then(|m| m.picture.clone())) {
        let key = ctx.picture_key(&pic);
        let c = [pos2(0.0, h), pos2(w, h), pos2(w, 0.0), pos2(0.0, 0.0)].map(|p| to_top.apply(p));
        pics.push((key, c));
    }
    if !is_top {
        let t = ctx.text(v);
        if !t.trim().is_empty() {
            texts.push(t);
        }
    }
    let raws: Vec<(Raw, Option<Raw>, Option<u32>)> = ctx.children(v).into_iter().map(|c| (c.r.clone(), c.m.cloned(), c.master_id)).collect();
    for (r, m, mid) in &raws {
        let cv = View { r, m: m.as_ref(), master_id: *mid };
        let (cx, _, _) = ctx.xform(&cv);
        collect(ctx, &cv, cx.then(to_top), false, paths, pics, texts);
    }
}

fn build(ctx: &mut Ctx, v: &View, page_h: f32, id: u64) -> Option<Built> {
    let to_px = |p: Pos2| pos2(p.x * PX_PER_INCH, (page_h - p.y) * PX_PER_INCH);
    let st = ctx.style(v);
    if ctx.cell(v, "BeginX").is_some() && ctx.cell(v, "EndX").is_some() && v.r.children.is_none() && v.m.and_then(|m| m.children.as_ref()).is_none() {
        let b = to_px(pos2(ctx.num(v, "BeginX")?, ctx.num(v, "BeginY")?));
        let e = to_px(pos2(ctx.num(v, "EndX")?, ctx.num(v, "EndY")?));
        let (xf, w, h) = ctx.xform(v);
        let pts: Vec<Pos2> = geom_paths(&ctx.geometry(v), w, h).into_iter().flat_map(|p| p.0).map(|p| to_px(xf.apply(p))).collect();
        let curved = ctx.num(v, "ConLineRouteExt") == Some(2.0) || (pts.len() > 6 && pts.windows(2).any(|s| (s[0].x - s[1].x).abs() > 0.5 && (s[0].y - s[1].y).abs() > 0.5));
        let routing = if curved {
            Routing::Curved
        } else if pts.len() > 2 {
            Routing::RightAngle
        } else {
            Routing::Straight
        };
        let mut conn = Connector::new(id, End::Free(b), End::Free(e), routing);
        conn.layer = layer_member(ctx, v);
        for d in shape_data(v) {
            match d.label.as_str() {
                "Port A" => conn.start_label = d.value,
                "Port B" => conn.end_label = d.value,
                "Link type" => conn.link_type = LinkType::ALL.into_iter().find(|t| t.label() == d.value),
                _ => conn.data.push(d),
            }
        }
        conn.style = st;
        conn.text = ctx.text(v);
        let head = |name: &str, exact: &str| -> ArrowHead {
            let code = ctx.num(v, name).unwrap_or(0.0);
            let kept = v.r.sections.iter().find(|x| x.n == "User").and_then(|x| x.rows.iter().find(|r| r.n == exact)).and_then(|r| r.cells.get("Value")).map(|c| c.v.trim_matches('"').to_string());
            match (code > 0.0, kept.as_deref()) {
                (false, _) => ArrowHead::None,
                (true, Some("Diamond")) => ArrowHead::Diamond,
                (true, Some("Dot")) => ArrowHead::Dot,
                (true, Some("Bar")) => ArrowHead::Bar,
                (true, Some("Triangle")) => ArrowHead::Triangle,
                (true, Some("DiamondOpen")) => ArrowHead::DiamondOpen,
                (true, Some("CrowMany")) => ArrowHead::CrowMany,
                (true, Some("CrowOne")) => ArrowHead::CrowOne,
                (true, Some("CrowZeroMany")) => ArrowHead::CrowZeroMany,
                (true, Some("CrowZeroOne")) => ArrowHead::CrowZeroOne,
                (true, _) if code == 1.0 => ArrowHead::Open,
                (true, _) => ArrowHead::Filled,
            }
        };
        let kept_bends = v.r.sections.iter().find(|x| x.n == "User").and_then(|x| x.rows.iter().find(|r| r.n == "dsWaypoints")).and_then(|r| r.cells.get("Value")).map(|c| c.v.trim_matches('"').to_string());
        if let Some(text) = kept_bends {
            conn.waypoints = text
                .split(';')
                .take(crate::limits::MAX_BENDS)
                .filter_map(|pair| {
                    let (x, y) = pair.split_once(',')?;
                    let (x, y) = (crate::limits::bounded_f32(x)?, crate::limits::bounded_f32(y)?);
                    (x.is_finite() && y.is_finite()).then(|| pos2(x, y))
                })
                .collect();
            // The route has its own bends: keep the line style it was drawn in.
            let square = pts.windows(2).all(|w| (w[0].x - w[1].x).abs() < 0.5 || (w[0].y - w[1].y).abs() < 0.5);
            conn.routing = if ctx.num(v, "ConLineRouteExt") == Some(2.0) {
                Routing::Curved
            } else if square {
                Routing::RightAngle
            } else {
                Routing::Straight
            };
        }
        conn.rounded = ctx.num(v, "Rounding").is_some_and(|r| r > 0.0);
        conn.dimension = v.r.sections.iter().find(|x| x.n == "User").and_then(|x| x.rows.iter().find(|r| r.n == "dsDimension")).is_some();
        if let Some(sz) = ctx.num(v, "EndArrowSize").or_else(|| ctx.num(v, "BeginArrowSize")) {
            conn.arrow_size = Connector::arrow_size_from_visio(sz);
        }
        conn.start_arrow = head("BeginArrow", "dsArrowStart");
        conn.end_arrow = head("EndArrow", "dsArrowEnd");
        return Some(Built::Line { conn, begin: b, end: e });
    }

    let (xf, w, h) = ctx.xform(v);
    let (w, h) = (w.abs().max(1e-3), h.abs().max(1e-3));
    let mut paths = Vec::new();
    let mut pics = Vec::new();
    let mut texts = Vec::new();
    collect(ctx, v, Aff::ID, true, &mut paths, &mut pics, &mut texts);
    let norm = |p: Pos2| pos2(p.x / w - 0.5, 0.5 - p.y / h);
    for p in &mut paths {
        for q in &mut p.pts {
            *q = norm(*q);
        }
    }
    if paths.is_empty() && pics.is_empty() && ctx.text(v).trim().is_empty() && texts.is_empty() {
        return None;
    }
    let center = to_px(xf.apply(pos2(w / 2.0, h / 2.0)));
    let mut s = Shape::new(id, ShapeKind::Custom, center);
    s.data = shape_data(v);
    s.layer = layer_member(ctx, v);
    s.size = vec2(w * PX_PER_INCH, h * PX_PER_INCH);
    s.angle = (-ctx.num(v, "Angle").unwrap_or(0.0).to_degrees()).rem_euclid(360.0);
    s.flip_x = ctx.num(v, "FlipX").unwrap_or(0.0) != 0.0;
    s.flip_y = ctx.num(v, "FlipY").unwrap_or(0.0) != 0.0;
    s.style = st;
    s.text = ctx.text(v);
    if s.text.trim().is_empty() {
        s.text = texts.join("\n");
    }
    if paths.is_empty() {
        s.style.no_line = true;
        s.style.no_fill = true;
    }
    s.images = pics
        .into_iter()
        .map(|(key, c)| {
            let n: Vec<Pos2> = c.iter().map(|p| norm(*p)).collect();
            let (x0, x1) = (n.iter().map(|p| p.x).fold(f32::MAX, f32::min), n.iter().map(|p| p.x).fold(f32::MIN, f32::max));
            let (y0, y1) = (n.iter().map(|p| p.y).fold(f32::MAX, f32::min), n.iter().map(|p| p.y).fold(f32::MIN, f32::max));
            ImagePart { key, rect: [x0, y0, x1, y1] }
        })
        .collect();
    // Text block below the shape (icons) if the text pin sits under it.
    if let Some(ty) = ctx.num(v, "TxtPinY") {
        let th = ctx.num(v, "TxtHeight").unwrap_or(0.0);
        if ty + th / 2.0 < 0.05 * h || (!s.images.is_empty() && ty < h * 0.25) {
            s.text_below = true;
        }
    }
    // A hyperlink to a page of the same drawing (Visio's SubAddress) becomes a page link.
    s.page_link = v
        .r
        .sections
        .iter()
        .filter(|x| x.n == "Hyperlink" && !x.del)
        .flat_map(|x| x.rows.iter())
        .filter(|r| !r.del && r.cells.get("Address").is_none_or(|a| a.v.trim().is_empty()))
        .find_map(|r| r.cells.get("SubAddress").map(|c| c.v.trim().trim_matches('"').to_string()).filter(|t| !t.is_empty()));
    s.lock = Lock { pos: ctx.num(v, "LockMoveX") == Some(1.0) || ctx.num(v, "LockMoveY") == Some(1.0), size: ctx.num(v, "LockWidth") == Some(1.0) || ctx.num(v, "LockHeight") == Some(1.0), text: ctx.num(v, "LockTextEdit") == Some(1.0) };
    // A hatch pattern kept for reopening here (its ink is the fill's second colour).
    if let Some(p) = v.r.sections.iter().find(|x| x.n == "User").and_then(|x| x.rows.iter().find(|r| r.n == "dsPattern")).and_then(|r| r.cells.get("Value")).and_then(|c| c.v.trim_matches('"').parse::<u8>().ok()) {
        s.style.fill_pattern = p.min(7);
        // Hatches are written as Visio's own pattern (lines in the foreground colour, the fill behind them in the background,
        // the fill itself kept in dsBaseFill); earlier files have a plain solid pattern with the lines' colour in the background.
        let hatched = ctx.num(v, "FillPattern").is_some_and(|n| n > 1.5 && n < 24.5);
        s.style.fill2 = ctx.cell(v, if hatched { "FillForegnd" } else { "FillBkgnd" }).and_then(|c| parse_color(&c.v));
    }
    // A web, SSH or mail address (Visio's Address) becomes the shape's link.
    s.link_url = v
        .r
        .sections
        .iter()
        .filter(|x| x.n == "Hyperlink" && !x.del)
        .flat_map(|x| x.rows.iter())
        .filter(|r| !r.del)
        .find_map(|r| r.cells.get("Address").map(|c| c.v.trim().trim_matches('"').to_string()).filter(|a| crate::pagelinks::allowed_url(a)));
    // Further addresses (Visio lists several hyperlinks on a shape): the ones after the first.
    s.more_links = v
        .r
        .sections
        .iter()
        .filter(|x| x.n == "Hyperlink" && !x.del)
        .flat_map(|x| x.rows.iter())
        .filter(|r| !r.del)
        .filter_map(|r| r.cells.get("Address").map(|c| c.v.trim().trim_matches('"').to_string()).filter(|a| crate::pagelinks::allowed_url(a)))
        .filter(|a| s.link_url.as_ref() != Some(a))
        .take(crate::pagelinks::MAX_MORE_LINKS)
        .collect();
    // Our own files remember the original shape type.
    let kind = v.r.sections.iter().chain(v.m.map(|m| m.sections.iter()).into_iter().flatten()).find(|x| x.n == "User").and_then(|x| x.rows.iter().find(|r| r.n == "dsKind")).and_then(|r| r.cells.get("Value")).map(|c| c.v.trim_matches('"').to_string());
    if let Some(k) = kind.and_then(|k| serde_json::from_str::<ShapeKind>(&format!("\"{k}\"")).ok()) {
        if k != ShapeKind::Custom && s.images.is_empty() {
            s.kind = k;
            s.paths.clear();
        } else {
            // A picture or outline shape of our own (an icon): its outlines come back as they were drawn.
            s.paths = paths;
        }
    } else {
        s.paths = paths;
        // Plain rectangles and ellipses become ordinary editable shapes.
        if s.images.is_empty() && s.paths.len() == 1 && s.paths[0].closed {
            let p = &s.paths[0].pts;
            let is_box = p.len() <= 5 && p.iter().all(|q| (q.x.abs() - 0.5).abs() < 0.01 && (q.y.abs() - 0.5).abs() < 0.01);
            let is_ell = p.len() > 30 && p.iter().all(|q| ((q.x * 2.0).powi(2) + (q.y * 2.0).powi(2) - 1.0).abs() < 0.03);
            if is_box || is_ell {
                s.kind = if is_box { ShapeKind::Rectangle } else { ShapeKind::Ellipse };
                s.paths.clear();
            }
        }
    }
    // Effects (glow, soft edges, bevel, depth, reflection), kept in a hidden cell.
    let fx = v.r.sections.iter().find(|x| x.n == "User").and_then(|x| x.rows.iter().find(|r| r.n == "dsEffects")).and_then(|r| r.cells.get("Value")).map(|c| c.v.trim_matches('"').to_string());
    if let Some(t) = fx {
        let n: Vec<u8> = t.split(',').filter_map(|p| p.trim().parse::<u8>().ok()).collect();
        if let [g, so, b, d, r] = n[..] {
            (s.style.glow, s.style.soft_edge, s.style.bevel, s.style.depth, s.style.reflection) = (g.min(3), so.min(3), b.min(3), d.min(3), r != 0);
        }
    }
    // The chosen font, by name.
    let font = v.r.sections.iter().find(|x| x.n == "User").and_then(|x| x.rows.iter().find(|r| r.n == "dsFont")).and_then(|r| r.cells.get("Value")).map(|c| c.v.clone());
    if let Some(id) = font.and_then(|n| crate::fonts::id_of(n.trim_matches('"'))) {
        s.style.font = id;
    }
    // Resize and auto-size switches kept in a hidden cell.
    let flags = v.r.sections.iter().find(|x| x.n == "User").and_then(|x| x.rows.iter().find(|r| r.n == "dsFlags")).and_then(|r| r.cells.get("Value")).map(|c| c.v.clone());
    if let Some(f) = flags {
        s.keep_ratio = f.contains("ratio;");
        s.autosize = f.contains("autosize;");
    }
    // ShapeSheet formulas kept in a hidden cell.
    let formulas = v.r.sections.iter().find(|x| x.n == "User").and_then(|x| x.rows.iter().find(|r| r.n == "dsFormulas")).and_then(|r| r.cells.get("Value")).map(|c| c.v.clone());
    if let Some(j) = formulas.filter(|j| j.len() <= 64 * 1024)
        && let Ok(m) = serde_json::from_str::<std::collections::BTreeMap<String, String>>(&j) {
            s.formulas = m
                .into_iter()
                .filter(|(k, f)| k.chars().count() <= 80 && f.chars().count() <= crate::shapesheet::MAX_FORMULA_CHARS)
                .take(crate::shapesheet::MAX_FORMULAS)
                .collect();
        }
    // Rich text formatting kept in a hidden cell (the label's text itself is the file's own).
    let rich = v.r.sections.iter().find(|x| x.n == "User").and_then(|x| x.rows.iter().find(|r| r.n == "dsRich")).and_then(|r| r.cells.get("Value")).map(|c| c.v.clone());
    if let Some(j) = rich.filter(|j| j.len() <= 4 * crate::richtext::MAX_RICH_CHARS * 8) {
        let parsed = serde_json::from_str::<(Vec<CharStyle>, bool, f32, bool, u8)>(&j).ok().or_else(|| serde_json::from_str::<(Vec<CharStyle>, bool, f32)>(&j).ok().map(|(a, b, c)| (a, b, c, false, 0)));
        if let Some((styles, bullets, spacing, numbered, indent)) = parsed {
            s.numbered = numbered;
            s.indent = indent.min(crate::richtext::MAX_INDENT);
            // Only used when it still lines up with the text.
            if styles.len() == s.text.chars().count() {
                s.rich = styles;
            }
            s.bullets = bullets;
            s.line_spacing = if spacing.is_finite() { spacing.clamp(0.0, 4.0) } else { 0.0 };
        }
    }
    // The bullet's look, kept in its own hidden cell.
    if let Some(n) = v.r.sections.iter().find(|x| x.n == "User").and_then(|x| x.rows.iter().find(|r| r.n == "dsBullet")).and_then(|r| r.cells.get("Value")).and_then(|c| c.v.trim_matches('"').parse::<u8>().ok()) {
        s.bullet_style = n.min(crate::richtext::BULLETS.len() as u8 - 1);
    }
    // Connection points of your own (their real rows are in the file; the exact spots are kept here).
    let kept = v.r.sections.iter().find(|x| x.n == "User").and_then(|x| x.rows.iter().find(|r| r.n == "dsPoints")).and_then(|r| r.cells.get("Value")).map(|c| c.v.trim_matches('"').to_string());
    if let Some(text) = kept {
        s.custom_points = text
            .split(';')
            .take(crate::limits::MAX_CUSTOM_POINTS)
            .filter_map(|pair| {
                let (x, y) = pair.split_once(',')?;
                let (x, y) = (crate::limits::bounded_f32(x)?, crate::limits::bounded_f32(y)?);
                (x.is_finite() && y.is_finite()).then(|| pos2(x.clamp(-0.5, 0.5), y.clamp(-0.5, 0.5)))
            })
            .collect();
        // Their names (ports), if the file has them.
        let names = v.r.sections.iter().find(|x| x.n == "User").and_then(|x| x.rows.iter().find(|r| r.n == "dsPointNames")).and_then(|r| r.cells.get("Value")).map(|c| c.v.clone());
        if let Some(t) = names {
            s.custom_point_names = t.split(';').take(crate::limits::MAX_CUSTOM_POINTS).map(|n| n.trim().to_string()).collect();
        }
    }
    Some(Built::Shape(s))
}

#[allow(clippy::type_complexity)] // a one-off tuple, only read next to where it is made; a named type would add noise
fn parse_shapes_part(parts: &Parts, part: &str) -> (Vec<Raw>, Vec<(u32, String, u32, String, Pos2)>) {
    let rm = rels(parts, part);
    let mut shapes = Vec::new();
    let mut connects = Vec::new();
    if let Some(text) = xml_text(parts, part)
        && let Ok(x) = roxmltree::Document::parse(&text) {
            let root = x.root_element();
            if let Some(sh) = root.children().find(|n| n.tag_name().name() == "Shapes") {
                shapes = sh.children().filter(|s| s.tag_name().name() == "Shape").map(|s| parse_shape(s, &rm, 0)).collect();
            }
            for c in root.descendants().filter(|n| n.tag_name().name() == "Connect") {
                let num = |a: &str| c.attribute(a).and_then(|v| v.parse::<u32>().ok());
                if let (Some(from), Some(to)) = (num("FromSheet"), num("ToSheet")) {
                    connects.push((from, c.attribute("FromCell").unwrap_or("").to_string(), to, c.attribute("ToCell").unwrap_or("").to_string(), Pos2::ZERO));
                }
            }
        }
    (shapes, connects)
}

fn collect_ids(r: &Raw, top: u64, map: &mut HashMap<u32, u64>) {
    map.insert(r.id, top);
    if let Some(ch) = &r.children {
        for c in ch {
            collect_ids(c, top, map);
        }
    }
}

pub fn read(path: &std::path::Path) -> Result<VisioFile, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    read_bytes(&bytes)
}

/// The document properties (title, author, company, keywords, description) a file carries; "DiagramCraft" as the creator means none was set.
fn read_info(parts: &HashMap<String, Vec<u8>>) -> DocInfo {
    let get = |part: &str, tag: &str| -> String {
        let Some(text) = xml_text(parts, part) else { return String::new() };
        let Ok(x) = roxmltree::Document::parse(&text) else { return String::new() };
        x.descendants().find(|n| n.tag_name().name() == tag).and_then(|n| n.text()).unwrap_or("").to_string()
    };
    let author = get("docProps/core.xml", "creator");
    DocInfo {
        title: get("docProps/core.xml", "title"),
        author: if author == "DiagramCraft" { String::new() } else { author },
        company: get("docProps/app.xml", "Company"),
        keywords: get("docProps/core.xml", "keywords"),
        description: get("docProps/core.xml", "description"),
    }
    .cleaned()
}

pub fn read_bytes(bytes: &[u8]) -> Result<VisioFile, String> {
    let parts = load_parts(bytes)?;
    let root = rels(&parts, "");
    let doc_part = find_rel(&root, "/document").cloned().unwrap_or_else(|| "visio/document.xml".into());
    let doc_rels = rels(&parts, &doc_part);
    let mut ctx = Ctx { parts, masters: HashMap::new(), styles: HashMap::new(), images: BTreeMap::new(), skipped: 0 };

    // Style sheets.
    if let Some(text) = xml_text(&ctx.parts, &doc_part)
        && let Ok(x) = roxmltree::Document::parse(&text) {
            for s in x.descendants().filter(|n| n.tag_name().name() == "StyleSheet") {
                let num = |a: &str| s.attribute(a).and_then(|v| v.parse::<u32>().ok());
                let Some(id) = num("ID") else { continue };
                ctx.styles.insert(
                    id,
                    StyleSheet {
                        cells: parse_cells(s),
                        sections: s.children().filter(|c| c.tag_name().name() == "Section").map(parse_section).collect(),
                        parents: [num("LineStyle"), num("FillStyle"), num("TextStyle")],
                    },
                );
            }
        }

    // Masters.
    let mut master_list: Vec<(u32, String)> = Vec::new();
    if let Some(mpart) = find_rel(&doc_rels, "/masters").cloned() {
        let mrels = rels(&ctx.parts, &mpart);
        if let Some(text) = xml_text(&ctx.parts, &mpart)
            && let Ok(x) = roxmltree::Document::parse(&text) {
                for m in x.descendants().filter(|n| n.tag_name().name() == "Master") {
                    let Some(id) = m.attribute("ID").and_then(|v| v.parse::<u32>().ok()) else { continue };
                    let name = m.attribute("NameU").or(m.attribute("Name")).unwrap_or("Shape").to_string();
                    let Some(part) = m.children().find(|c| c.tag_name().name() == "Rel").and_then(rel_id).and_then(|r| mrels.get(&r).map(|(_, p)| p.clone())) else { continue };
                    let (shapes, _) = parse_shapes_part(&ctx.parts, &part);
                    ctx.masters.insert(id, shapes);
                    if m.attribute("Hidden") != Some("1") {
                        master_list.push((id, name));
                    }
                }
            }
    }

    let mut doc = Document { pages: Vec::new(), next_id: 1, images: BTreeMap::new(), data_link: None, named_styles: Vec::new(), bates: Default::default(), info: Default::default() };
    doc.info = read_info(&ctx.parts);
    // Visio page ids and the background page each page names (resolved to names once every page is read).
    let mut page_ids: HashMap<String, String> = HashMap::new();
    let mut back_of: Vec<(usize, String)> = Vec::new();
    if let Some(ppart) = find_rel(&doc_rels, "/pages").cloned() {
        let prels = rels(&ctx.parts, &ppart);
        let text = xml_text(&ctx.parts, &ppart).unwrap_or_default();
        if let Ok(x) = roxmltree::Document::parse(&text) {
            for pg in x.descendants().filter(|n| n.tag_name().name() == "Page") {
                let name = pg.attribute("Name").or(pg.attribute("NameU")).unwrap_or("Page").to_string();
                let sheet = pg.children().find(|c| c.tag_name().name() == "PageSheet").map(parse_cells).unwrap_or_default();
                let num = |n: &str, d: f32| sheet.get(n).and_then(|c| crate::limits::bounded_f32(&c.v)).unwrap_or(d);
                let (pw, ph) = (num("PageWidth", 11.0), num("PageHeight", 8.5));
                let Some(part) = pg.children().find(|c| c.tag_name().name() == "Rel").and_then(rel_id).and_then(|r| prels.get(&r).map(|(_, p)| p.clone())) else { continue };
                let (raws, connects) = parse_shapes_part(&ctx.parts, &part);
                let mut page = Page::new(name);
                page.is_background = pg.attribute("Background") == Some("1");
                if let Some(id) = pg.attribute("ID") {
                    page_ids.insert(id.to_string(), page.name.clone());
                }
                if let Some(b) = pg.attribute("BackPage") {
                    back_of.push((doc.pages.len(), b.to_string()));
                }
                // Page layers (ids are the Visio row index + 1).
                if let Some(sec) = pg.children().find(|c| c.tag_name().name() == "PageSheet").and_then(|ps| ps.children().find(|c| c.tag_name().name() == "Section" && c.attribute("N") == Some("Layer"))) {
                    for (k, row) in sec.children().filter(|r| r.tag_name().name() == "Row").enumerate() {
                        let cells = parse_cells(row);
                        let ix: u32 = row.attribute("IX").and_then(|v| v.parse().ok()).unwrap_or(k as u32);
                        let get = |n: &str| cells.get(n).map(|c| c.v.clone()).unwrap_or_default();
                        page.layers.push(Layer { id: ix + 1, name: get("Name"), visible: get("Visible") != "0", locked: get("Lock") == "1" });
                    }
                }
                // Title block, legend, colour rules and comments saved by DiagramCraft.
                let extras = pg
                    .children()
                    .find(|c| c.tag_name().name() == "PageSheet")
                    .and_then(|ps| ps.children().find(|c| c.tag_name().name() == "Section" && c.attribute("N") == Some("User")))
                    .and_then(|sec| sec.children().find(|r| r.tag_name().name() == "Row" && r.attribute("N") == Some("dsExtras")))
                    .and_then(|row| parse_cells(row).get("Value").map(|c| c.v.clone()))
                    .and_then(|json| serde_json::from_str::<crate::vsdx_write::PageExtras>(&json).ok());
                if let Some(ex) = extras {
                    ex.apply(&mut page, || doc.alloc_id());
                }
                page.landscape = pw > ph;
                page.custom_size = Some(vec2(pw, ph) * PX_PER_INCH);
                let mut ids: HashMap<u32, u64> = HashMap::new();
                let mut lines: HashMap<u32, (u64, Pos2, Pos2)> = HashMap::new();
                let user_row = |r: &Raw, name: &str| r.sections.iter().find(|x| x.n == "User").and_then(|x| x.rows.iter().find(|row| row.n == name)).and_then(|row| row.cells.get("Value")).map(|c| c.v.clone());
                // Shapes DiagramCraft drew only so Visio shows the legend, title block and comments are skipped.
                for r in raws.iter().filter(|r| !r.del && r.typ != "Guide" && user_row(r, "dsGenerated").is_none()) {
                    let m = r.master.and_then(|id| ctx.masters.get(&id)).and_then(|ms| ms.first()).cloned();
                    let v = View { r, m: m.as_ref(), master_id: r.master };
                    let id = doc.alloc_id();
                    match build(&mut ctx, &v, ph, id) {
                        Some(Built::Shape(mut s)) => {
                            collect_ids(r, id, &mut ids);
                            // A colour rule was drawn into the file; put the shape's own fill back.
                            if let Some(base) = user_row(r, "dsBaseFill").and_then(|v| parse_color(&v)) {
                                s.style.fill = base;
                            }
                            // Fields in a label were filled in for Visio; the originals come back.
                            if let Some(original) = user_row(r, "dsText") {
                                s.text = original;
                            }
                            page.shapes.push(s);
                        }
                        Some(Built::Line { conn, begin, end }) => {
                            lines.insert(r.id, (id, begin, end));
                            page.connectors.push(conn);
                        }
                        None => {}
                    }
                }
                for (from, from_cell, to, to_cell, _) in connects {
                    let (Some((cid, b, e)), Some(sid)) = (lines.get(&from).copied(), ids.get(&to).copied()) else { continue };
                    let is_begin = from_cell.starts_with("Begin");
                    let at = if is_begin { b } else { e };
                    let end = if to_cell.starts_with("Connections") {
                        let nearest = page.shape(sid).and_then(|s| {
                            let (idx, d) = s.connection_points().iter().enumerate().map(|(i, p)| (i, p.distance(at))).min_by(|a, b| a.1.total_cmp(&b.1))?;
                            // An end glued to a spot that is none of the shape's usual points but lies on its outline (the writer
                            // adds such spots as extra connection points) is that spot again, not the nearest usual point.
                            let (_, off_outline, fx, fy) = s.nearest_edge(at);
                            Some(if d > 2.0 && off_outline < 2.0 { End::Edge { shape: sid, fx, fy } } else { End::Point { shape: sid, idx } })
                        });
                        nearest.unwrap_or(End::Point { shape: sid, idx: 0 })
                    } else {
                        End::Shape { shape: sid }
                    };
                    if let Some(c) = page.connectors.iter_mut().find(|c| c.id == cid) {
                        if is_begin {
                            c.from = end;
                        } else {
                            c.to = end;
                        }
                    }
                }
                doc.pages.push(page);
            }
        }
    }

    // Pages that name a background page (only a page marked as a background counts).
    for (idx, bid) in back_of {
        let Some(name) = page_ids.get(&bid).cloned() else { continue };
        if idx < doc.pages.len() && doc.pages[idx].name != name && doc.pages.iter().any(|p| p.is_background && p.name == name) && !doc.pages[idx].is_background {
            doc.pages[idx].background_page = Some(name);
        }
    }

    // A link only counts if its page exists here.
    let names: Vec<String> = doc.pages.iter().map(|p| p.name.clone()).collect();
    for p in &mut doc.pages {
        for s in &mut p.shapes {
            if s.page_link.as_ref().is_some_and(|t| !names.contains(t)) {
                s.page_link = None;
            }
        }
    }

    // Masters become stencil items.
    let mut masters = Vec::new();
    for (mid, name) in master_list {
        let Some(shapes) = ctx.masters.get(&mid).cloned() else { continue };
        let before = ctx.images.clone();
        let group = Raw { typ: "Group".into(), children: Some(shapes.clone()), ..Default::default() };
        let top = if shapes.len() == 1 { shapes[0].clone() } else { group };
        let v = View { r: &top, m: None, master_id: Some(mid) };
        if let Some(Built::Shape(mut s)) = build(&mut ctx, &v, 0.0, 0) {
            s.center = Pos2::ZERO;
            if s.text.trim() == name.trim() {
                s.text.clear();
            }
            let images = s.images.iter().filter_map(|i| ctx.images.get(&i.key).map(|d| (i.key.clone(), d.clone()))).collect();
            let _ = before;
            masters.push(StencilItem { name, shape: s, images });
        }
    }

    doc.images = ctx.images;
    if doc.pages.is_empty() {
        doc.pages.push(Page::new("Page-1".into()));
    }
    Ok(VisioFile { doc, masters, skipped_pictures: ctx.skipped })
}

/// Shape data (Visio "Property" rows), master values overridden by the instance.
fn shape_data(v: &View) -> Vec<DataField> {
    let mut rows: Vec<(String, String, String)> = Vec::new();
    for src in [v.m, Some(v.r)].into_iter().flatten() {
        for sec in src.sections.iter().filter(|x| x.n == "Property" && !x.del) {
            for r in sec.rows.iter().filter(|r| !r.del) {
                let label = r.cells.get("Label").map(|c| c.v.trim_matches('"').to_string()).filter(|x| !x.is_empty());
                let value = r.cells.get("Value").map(|c| c.v.trim_matches('"').to_string());
                match rows.iter_mut().find(|x| x.0 == r.n) {
                    Some(x) => {
                        if let Some(val) = value {
                            x.2 = val;
                        }
                        if let Some(l) = label {
                            x.1 = l;
                        }
                    }
                    None => rows.push((r.n.clone(), label.unwrap_or_else(|| r.n.clone()), value.unwrap_or_default())),
                }
            }
        }
    }
    rows.into_iter().filter(|r| !r.1.is_empty()).map(|r| DataField { label: r.1, value: r.2 }).collect()
}

fn layer_member(ctx: &Ctx, v: &View) -> Option<u32> {
    let c = ctx.cell(v, "LayerMember")?;
    c.v.split(';').next()?.trim().parse::<u32>().ok().map(|ix| ix + 1)
}
