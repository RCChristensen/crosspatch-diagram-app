// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Turning an old binary Visio file (see `vss_read`) into Crosspatch stencil items and pages.

use crate::model::*;
use crate::vsdx_read::{StencilItem, image_key};
use crate::vss_read::{Node, f64_at, parse, u32_at};
use base64::Engine;
use eframe::egui::{Color32, Pos2, pos2, vec2};
use std::collections::{BTreeMap, HashMap};

/// One Visio shape with all its property records in file order.
#[derive(Default, Clone)]
struct VShape {
    id: u32,
    parent: u32,
    fill_style: u32,
    line_style: u32,
    props: Vec<(u32, Vec<u8>)>,
    picture: Option<Vec<u8>>,
}

#[derive(Clone, Copy)]
struct Line {
    width_in: f64,
    color: Color32,
    pattern: u8,
}

#[derive(Clone, Copy)]
struct Fill {
    color: Color32,
    pattern: u8,
}

fn blob_data(n: &Node) -> &[u8] {
    let shift = if n.format & 2 == 2 { 4 } else { 0 };
    n.blob.get(shift..).unwrap_or(&[])
}

fn shape_record(v: &mut VShape, d: &[u8]) {
    v.parent = u32_at(d, 10);
    v.fill_style = u32_at(d, 34);
    v.line_style = u32_at(d, 42);
}

fn gather(n: &Node, v: &mut VShape, top: bool) {
    if n.typ == 0x0c && !n.blob.is_empty() {
        v.picture = Some(blob_data(n).to_vec());
        return;
    }
    if top && n.chunks.is_empty() && !n.children.is_empty() {
        // Picture shapes keep their shape record in the stream's own data.
        shape_record(v, blob_data(n));
    }
    for c in &n.chunks {
        if top && matches!(c.typ, 0x47 | 0x48 | 0x4e) {
            shape_record(v, &c.data);
        }
        v.props.push((c.typ, c.data.clone()));
    }
    if !top && n.chunks.is_empty() && n.children.is_empty() && !n.blob.is_empty() {
        v.props.push((n.typ, blob_data(n).to_vec()));
    }
    for c in &n.children {
        gather(c, v, false);
    }
}

fn shapes_in(page: &Node) -> Vec<VShape> {
    // Drawing pages keep every shape in one run of records: a shape record starts each shape
    // and the records after it (geometry, line, fill, text, pictures...) belong to it.
    if page.chunks.iter().any(|c| matches!(c.typ, 0x47 | 0x48 | 0x4e)) {
        let mut out: Vec<VShape> = Vec::new();
        for c in &page.chunks {
            if matches!(c.typ, 0x47 | 0x48 | 0x4e) {
                let mut v = VShape { id: c.id, ..Default::default() };
                shape_record(&mut v, &c.data);
                out.push(v);
            }
            if let Some(v) = out.last_mut() {
                if c.typ == 0x0c && !c.data.is_empty() {
                    v.picture = Some(c.data.clone());
                } else {
                    v.props.push((c.typ, c.data.clone()));
                }
            }
        }
        return out;
    }
    page.children
        .iter()
        .filter(|c| matches!(c.typ, 0x47 | 0x48 | 0x4e))
        .map(|c| {
            let mut v = VShape { id: c.index, ..Default::default() };
            gather(c, &mut v, true);
            v
        })
        .collect()
}

fn rgb(d: &[u8], o: usize) -> Color32 {
    Color32::from_rgb(*d.get(o).unwrap_or(&0), *d.get(o + 1).unwrap_or(&0), *d.get(o + 2).unwrap_or(&0))
}

/// A line width from the file (inches) as points: between 0.1 and 12. `clamp` lets NaN through, so a value that is not a finite
/// number is turned into the thinnest line first.
fn line_width_pt(width_in: f64) -> f32 {
    let w = (width_in * 72.0) as f32;
    if w.is_finite() { w.clamp(0.1, 12.0) } else { 0.1 }
}

fn line_of(d: &[u8]) -> Line {
    Line { width_in: fin(f64_at(d, 1)), color: rgb(d, 10), pattern: *d.get(14).unwrap_or(&1) }
}

/// Fill record: foreground [index, r, g, b, transparency], background (same), pattern.
fn fill_of(d: &[u8]) -> Fill {
    let a = 255 - *d.get(4).unwrap_or(&0);
    let (fg, bg) = (rgb(d, 1), rgb(d, 6));
    let pattern = *d.get(10).unwrap_or(&1);
    // Hatches (2-24) and gradients (25-40) are shown as a blend of their two colors.
    let c = if pattern >= 2 {
        let m = |a: u8, b: u8| ((a as u16 + b as u16) / 2) as u8;
        Color32::from_rgb(m(fg.r(), bg.r()), m(fg.g(), bg.g()), m(fg.b(), bg.b()))
    } else {
        fg
    };
    Fill { color: Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a), pattern }
}

type Styles = HashMap<u32, (Option<Line>, Option<Fill>)>;

/// Style sheets: id -> (line, fill).
fn styles(root: &Node) -> Styles {
    fn visit(n: &Node, out: &mut Styles) {
        if n.typ == 0x1a || n.typ == 0x4a {
            let mut cur = None;
            for c in &n.chunks {
                match c.typ {
                    0x4a => cur = Some(c.id),
                    0x85 => {
                        if let Some(id) = cur {
                            out.entry(id).or_default().0 = Some(line_of(&c.data));
                        }
                    }
                    0x86 => {
                        if let Some(id) = cur {
                            out.entry(id).or_default().1 = Some(fill_of(&c.data));
                        }
                    }
                    _ => {}
                }
            }
        }
        for c in &n.children {
            visit(c, out);
        }
    }
    let mut out = Styles::new();
    visit(root, &mut out);
    out
}

#[derive(Clone, Copy)]
struct Aff {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
}

impl Aff {
    const ID: Aff = Aff { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 };
    /// Apply self first, then o.
    fn then(self, o: Aff) -> Aff {
        Aff {
            a: o.a * self.a + o.c * self.b,
            b: o.b * self.a + o.d * self.b,
            c: o.a * self.c + o.c * self.d,
            d: o.b * self.c + o.d * self.d,
            e: o.a * self.e + o.c * self.f + o.e,
            f: o.b * self.e + o.d * self.f + o.f,
        }
    }
    fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        (self.a * x + self.c * y + self.e, self.b * x + self.d * y + self.f)
    }
}

/// A position, size, angle or line width from a record: as is if it is a finite number within `limits::MAX_COORD`, else 0.
fn fin(v: f64) -> f64 {
    crate::limits::bounded_f64(v).unwrap_or(0.0)
}

/// Local -> parent transform plus width and height (inches).
fn xform(v: &VShape) -> (Aff, f64, f64) {
    let Some((_, d)) = v.props.iter().find(|(t, _)| *t == 0x9b) else { return (Aff::ID, 0.0, 0.0) };
    let g = |o| fin(f64_at(d, o));
    let (px, py, w, h, lx, ly, ang) = (g(1), g(10), g(19), g(28), g(37), g(46), g(55));
    let fx = if *d.get(63).unwrap_or(&0) != 0 { -1.0 } else { 1.0 };
    let fy = if *d.get(64).unwrap_or(&0) != 0 { -1.0 } else { 1.0 };
    let (s, c) = ang.sin_cos();
    let t1 = Aff { e: -lx, f: -ly, ..Aff::ID };
    let fl = Aff { a: fx, d: fy, ..Aff::ID };
    let rot = Aff { a: c, b: s, c: -s, d: c, e: 0.0, f: 0.0 };
    let t2 = Aff { e: px, f: py, ..Aff::ID };
    (t1.then(fl).then(rot).then(t2), w, h)
}

/// Circle through three points, sampled from a to c via b.
fn arc3(a: (f64, f64), b: (f64, f64), c: (f64, f64), out: &mut Vec<(f64, f64)>) {
    let d = 2.0 * (a.0 * (b.1 - c.1) + b.0 * (c.1 - a.1) + c.0 * (a.1 - b.1));
    if d.abs() < 1e-12 {
        out.push(c);
        return;
    }
    let sq = |p: (f64, f64)| p.0 * p.0 + p.1 * p.1;
    let ux = (sq(a) * (b.1 - c.1) + sq(b) * (c.1 - a.1) + sq(c) * (a.1 - b.1)) / d;
    let uy = (sq(a) * (c.0 - b.0) + sq(b) * (a.0 - c.0) + sq(c) * (b.0 - a.0)) / d;
    let r = ((a.0 - ux).powi(2) + (a.1 - uy).powi(2)).sqrt();
    let ang = |p: (f64, f64)| (p.1 - uy).atan2(p.0 - ux);
    let tau = std::f64::consts::TAU;
    let (t0, tb, t1) = (ang(a), ang(b), ang(c));
    let ccw = (tb - t0).rem_euclid(tau) < (t1 - t0).rem_euclid(tau);
    let t1 = if ccw { t0 + (t1 - t0).rem_euclid(tau) } else { t0 - (t0 - t1).rem_euclid(tau) };
    for i in 1..=16 {
        let t = t0 + (t1 - t0) * i as f64 / 16.0;
        out.push((ux + r * t.cos(), uy + r * t.sin()));
    }
}

type Poly = (Vec<(f64, f64)>, bool, bool, bool);

/// Geometry rows into polylines (shape-local inches, y up): (points, closed, fill, line).
fn geometry(v: &VShape, w: f64, h: f64) -> Vec<Poly> {
    let mut out: Vec<Poly> = Vec::new();
    let mut cur: Vec<(f64, f64)> = Vec::new();
    let (mut no_fill, mut no_line, mut no_show) = (false, false, false);
    let tol = 1e-4 * (w + h).max(1e-3);
    let flush = |cur: &mut Vec<(f64, f64)>, out: &mut Vec<Poly>, nf: bool, nl: bool, ns: bool| {
        if cur.len() >= 2 && !ns {
            let (a, b) = (cur[0], *cur.last().unwrap());
            let closed = (a.0 - b.0).abs() + (a.1 - b.1).abs() < tol;
            out.push((std::mem::take(cur), closed, !nf, !nl));
        }
        cur.clear();
    };
    for (t, d) in &v.props {
        let (x, y) = (fin(f64_at(d, 1)), fin(f64_at(d, 10)));
        let last = cur.last().copied().unwrap_or((0.0, 0.0));
        match t {
            0x89 => {
                flush(&mut cur, &mut out, no_fill, no_line, no_show);
                let fl = *d.first().unwrap_or(&0);
                no_fill = fl & 1 != 0;
                no_line = fl & 2 != 0;
                no_show = fl & 4 != 0;
            }
            0x8a => {
                flush(&mut cur, &mut out, no_fill, no_line, no_show);
                cur.push((x, y));
            }
            0x8b | 0xc1 | 0xc3 | 0xa5 | 0xa6 => cur.push((x, y)),
            0x8c => {
                let bow = fin(f64_at(d, 19));
                let (dx, dy) = (x - last.0, y - last.1);
                let len = (dx * dx + dy * dy).sqrt();
                if bow.abs() < 1e-9 || len < 1e-9 {
                    cur.push((x, y));
                } else {
                    let mid = (last.0 + dx / 2.0 + dy / len * bow, last.1 + dy / 2.0 - dx / len * bow);
                    arc3(last, mid, (x, y), &mut cur);
                }
            }
            0x90 => {
                let (cx, cy, ang, ecc) = (fin(f64_at(d, 19)), fin(f64_at(d, 28)), fin(f64_at(d, 37)), f64_at(d, 46));
                let ecc = if !ecc.is_finite() || ecc.abs() < 1e-9 || ecc.abs() > crate::limits::MAX_COORD as f64 { 1.0 } else { ecc };
                let (s, c) = ang.sin_cos();
                let fwd = |p: (f64, f64)| ((p.0 * c + p.1 * s) / ecc, -p.0 * s + p.1 * c);
                let back = |p: (f64, f64)| {
                    let rx = p.0 * ecc;
                    (rx * c - p.1 * s, rx * s + p.1 * c)
                };
                let mut tmp = Vec::new();
                arc3(fwd(last), fwd((cx, cy)), fwd((x, y)), &mut tmp);
                cur.extend(tmp.into_iter().map(back));
            }
            0x8f => {
                flush(&mut cur, &mut out, no_fill, no_line, no_show);
                let (ax, ay, bx, by) = (fin(f64_at(d, 19)) - x, fin(f64_at(d, 28)) - y, fin(f64_at(d, 37)) - x, fin(f64_at(d, 46)) - y);
                let pts: Vec<(f64, f64)> = (0..=36)
                    .map(|i| {
                        let t = std::f64::consts::TAU * i as f64 / 36.0;
                        (x + ax * t.cos() + bx * t.sin(), y + ay * t.cos() + by * t.sin())
                    })
                    .collect();
                if !no_show {
                    out.push((pts, true, !no_fill, !no_line));
                }
            }
            _ => {}
        }
    }
    flush(&mut cur, &mut out, no_fill, no_line, no_show);
    out
}

fn text_of(v: &VShape) -> String {
    let Some((_, d)) = v.props.iter().find(|(t, _)| *t == 0x0e) else { return String::new() };
    let units: Vec<u16> = d.get(8..).unwrap_or(&[]).chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&units).replace(['\u{fffc}', '\0'], "").replace('\r', "\n").trim().to_string()
}

/// Paper inches per drawing unit: page scale / drawing scale. A scale that is zero, negative or not a finite number, or a
/// ratio that is not finite, is not above zero or is beyond anything a drawing uses (1 to a million either way), is read as 1.
fn scale_ratio(page_scale: f64, drawing_scale: f64) -> f64 {
    if !(page_scale.is_finite() && drawing_scale.is_finite()) || page_scale <= 0.0 || drawing_scale <= 0.0 {
        return 1.0;
    }
    let ratio = page_scale / drawing_scale;
    if ratio.is_finite() && ratio > 0.0 && (1.0e-6..=1.0e6).contains(&ratio) { ratio } else { 1.0 }
}

struct Ctx {
    /// Paper inches per drawing unit (page scale / drawing scale) for scaled drawings.
    scale: f64,
    styles: Styles,
    images: BTreeMap<String, String>,
    skipped: usize,
}

impl Ctx {
    fn picture_key(&mut self, data: &[u8]) -> String {
        let bytes: Option<Vec<u8>> = if crate::emf::is_emf(data) || crate::limits::decode_picture(data).is_some() {
            Some(data.to_vec())
        } else if matches!(u32_at(data, 0), 40 | 108 | 124) {
            crate::emf::dib_to_png(data)
        } else {
            None
        };
        match bytes {
            Some(b) => {
                let key = image_key(&b);
                self.images.entry(key.clone()).or_insert_with(|| base64::engine::general_purpose::STANDARD.encode(&b));
                key
            }
            None => {
                self.skipped += 1;
                "unsupported".into()
            }
        }
    }

    fn line(&self, v: &VShape) -> Line {
        v.props
            .iter()
            .rev()
            .find(|(t, _)| *t == 0x85)
            .map(|(_, d)| line_of(d))
            .or_else(|| self.styles.get(&v.line_style).and_then(|s| s.0))
            .unwrap_or(Line { width_in: 0.75 / 72.0, color: Color32::BLACK, pattern: 1 })
    }

    fn fill(&self, v: &VShape) -> Fill {
        v.props
            .iter()
            .rev()
            .find(|(t, _)| *t == 0x86)
            .map(|(_, d)| fill_of(d))
            .or_else(|| self.styles.get(&v.fill_style).and_then(|s| s.1))
            .unwrap_or(Fill { color: Color32::WHITE, pattern: 1 })
    }

    /// Flatten `roots` (with their children) into one shape. Page coordinates are inches, y up.
    fn flatten(&mut self, all: &[VShape], roots: &[u32], page_h: f64) -> Option<Shape> {
        let by_id: HashMap<u32, &VShape> = all.iter().map(|s| (s.id, s)).collect();
        let world = |id: u32| -> Aff {
            let mut m = xform(by_id[&id]).0;
            let mut p = by_id[&id].parent;
            let mut guard = 0;
            while let Some(ps) = by_id.get(&p) {
                m = m.then(xform(ps).0);
                p = ps.parent;
                guard += 1;
                if guard > 32 {
                    break;
                }
            }
            m
        };
        let mut members: Vec<u32> = Vec::new();
        let mut stack: Vec<u32> = roots.to_vec();
        while let Some(id) = stack.pop() {
            if members.contains(&id) {
                continue;
            }
            members.push(id);
            stack.extend(all.iter().filter(|s| s.parent == id && s.id != id).map(|s| s.id));
        }
        members.sort();
        let mut paths: Vec<(Poly, Line, Fill)> = Vec::new();
        let mut pics: Vec<(String, [(f64, f64); 4])> = Vec::new();
        let mut texts = Vec::new();
        for id in &members {
            let v = by_id[id];
            let m = world(*id);
            let (_, w, h) = xform(v);
            let (ln, fl) = (self.line(v), self.fill(v));
            for (pts, closed, f, l) in geometry(v, w, h) {
                paths.push(((pts.iter().map(|p| m.apply(p.0, p.1)).collect(), closed, f, l), ln, fl));
            }
            if let Some(data) = &v.picture {
                let key = self.picture_key(data);
                pics.push((key, [m.apply(0.0, h), m.apply(w, h), m.apply(w, 0.0), m.apply(0.0, 0.0)]));
            }
            let t = text_of(v);
            if !t.is_empty() {
                texts.push(t);
            }
        }
        // Frame of the root shapes.
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for id in roots {
            let (_, w, h) = xform(by_id[id]);
            let m = world(*id);
            for p in [m.apply(0.0, 0.0), m.apply(w, 0.0), m.apply(w, h), m.apply(0.0, h)] {
                x0 = x0.min(p.0);
                y0 = y0.min(p.1);
                x1 = x1.max(p.0);
                y1 = y1.max(p.1);
            }
        }
        if (paths.is_empty() && pics.is_empty()) || !x0.is_finite() || !x1.is_finite() {
            return None;
        }
        let (w, h) = ((x1 - x0).max(1e-3), (y1 - y0).max(1e-3));
        let norm = |p: (f64, f64)| pos2(((p.0 - x0) / w - 0.5) as f32, (0.5 - (p.1 - y0) / h) as f32);
        let k = PX_PER_INCH as f64 * self.scale;
        let mut s = Shape::new(0, ShapeKind::Custom, pos2(((x0 + x1) / 2.0 * k) as f32, ((page_h - (y0 + y1) / 2.0) * k) as f32));
        s.size = vec2((w * k) as f32, (h * k) as f32);
        s.style.text_color = Color32::BLACK;
        s.style.font_size = 10.0;
        if let Some((_, ln, fl)) = paths.first() {
            s.style.line = ln.color;
            s.style.fill = fl.color;
        }
        s.paths = paths
            .into_iter()
            .map(|((pts, closed, f, l), ln, fl)| GeomPath {
                pts: pts.into_iter().map(norm).collect(),
                closed,
                fill: f && fl.pattern != 0,
                line: l && ln.pattern != 0,
                fill_color: Some(fl.color),
                line_color: Some(ln.color),
                line_width: Some(line_width_pt(ln.width_in)),
            })
            .collect();
        s.images = pics
            .into_iter()
            .map(|(key, c)| {
                let n: Vec<Pos2> = c.iter().map(|p| norm(*p)).collect();
                let (mut a, mut b) = (n[0], n[0]);
                for p in &n {
                    a = pos2(a.x.min(p.x), a.y.min(p.y));
                    b = pos2(b.x.max(p.x), b.y.max(p.y));
                }
                ImagePart { key, rect: [a.x, a.y, b.x, b.y] }
            })
            .collect();
        s.text = texts.join("\n");
        if !s.images.is_empty() {
            s.text_below = true;
        }
        Some(s)
    }
}

fn find<'a>(n: &'a Node, typ: u32, out: &mut Vec<&'a Node>) {
    if n.typ == typ {
        out.push(n);
    }
    for c in &n.children {
        find(c, typ, out);
    }
}

fn utf16_after(d: &[u8], skip: usize) -> String {
    let units: Vec<u16> = d.get(skip..).unwrap_or(&[]).chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|u| *u != 0).collect();
    String::from_utf16_lossy(&units).trim().to_string()
}

/// The document's name list: index -> name.
fn names(root: &Node) -> HashMap<u32, String> {
    let mut list = HashMap::new();
    let mut lists = Vec::new();
    find(root, 0x32, &mut lists);
    for l in lists {
        for c in l.children.iter().filter(|c| c.typ == 0x33) {
            list.insert(c.index, utf16_after(blob_data(c), 4));
        }
    }
    list
}

/// Names of the pages in a container, via its name index (name id -> page index).
fn page_names(container: &Node, list: &HashMap<u32, String>) -> HashMap<u32, String> {
    let mut out = HashMap::new();
    for idx in container.children.iter().filter(|c| c.typ == 0xc9) {
        let d = blob_data(idx);
        let n = u32_at(d, 0) as usize;
        for k in 0..n.min(10_000) {
            let (name_id, page) = (u32_at(d, 4 + k * 12), u32_at(d, 12 + k * 12));
            if let Some(nm) = list.get(&name_id).filter(|s| !s.is_empty()) {
                out.insert(page, nm.clone());
            }
        }
    }
    out
}

fn description(page: &Node) -> String {
    page.children.iter().filter(|c| c.typ == 0x0a).map(|c| utf16_after(blob_data(c), 0)).find(|s| !s.is_empty()).unwrap_or_default()
}

pub struct Converted {
    pub doc: Document,
    pub masters: Vec<StencilItem>,
    pub skipped_pictures: usize,
}

pub fn convert(bytes: &[u8]) -> Result<Converted, String> {
    let file = parse(bytes)?;
    let root = &file.root;
    let mut ctx = Ctx { scale: 1.0, styles: styles(root), images: BTreeMap::new(), skipped: 0 };
    let list = names(root);

    // Masters (stencil pages) become stencil items.
    let mut masters = Vec::new();
    let mut containers = Vec::new();
    find(root, 0x1d, &mut containers);
    for st in containers {
        let pnames = page_names(st, &list);
        for page in st.children.iter().filter(|c| c.typ == 0x1e) {
            let shapes = shapes_in(page);
            let ids: Vec<u32> = shapes.iter().map(|s| s.id).collect();
            let roots: Vec<u32> = shapes.iter().filter(|s| !ids.contains(&s.parent)).map(|s| s.id).collect();
            if roots.is_empty() {
                continue;
            }
            let Some(mut s) = ctx.flatten(&shapes, &roots, 0.0) else { continue };
            s.center = Pos2::ZERO;
            let name = pnames.get(&page.index).cloned().unwrap_or_else(|| {
                let d = description(page);
                if d.is_empty() { format!("Shape {}", masters.len() + 1) } else { d.chars().take(48).collect() }
            });
            if s.text.trim() == name.trim() {
                s.text.clear();
            }
            let images = s.images.iter().filter_map(|i| ctx.images.get(&i.key).map(|d| (i.key.clone(), d.clone()))).collect();
            masters.push(StencilItem { name, shape: s, images });
        }
    }

    // Drawing pages (.vsd files).
    let mut doc = Document::blank();
    doc.pages.clear();
    let mut page_lists = Vec::new();
    find(root, 0x27, &mut page_lists);
    for pl in page_lists {
        let pnames = page_names(pl, &list);
        for page in pl.children.iter().filter(|c| c.typ == 0x15) {
            let mut sheet = VShape::default();
            if let Some(ps) = page.children.iter().find(|c| c.typ == 0x46) {
                gather(ps, &mut sheet, false);
            }
            // Pages stored as one run of records carry their page properties before the first shape.
            for c in page.chunks.iter().take_while(|c| !matches!(c.typ, 0x47 | 0x48 | 0x4e)) {
                sheet.props.push((c.typ, c.data.clone()));
            }
            let (pw, ph, ratio) = sheet
                .props
                .iter()
                .find(|(t, _)| *t == 0x92)
                .map(|(_, d)| {
                    // Page properties: width, height, shadow x/y, page scale, drawing scale.
                    let (page_scale, drawing_scale) = (f64_at(d, 37), f64_at(d, 46));
                    (f64_at(d, 1), f64_at(d, 10), scale_ratio(page_scale, drawing_scale))
                })
                .filter(|(w, h, _)| *w > 0.01 && *h > 0.01 && *w < 100_000.0 && *h < 100_000.0)
                .unwrap_or((11.0, 8.5, 1.0));
            ctx.scale = ratio;
            // The page itself is shown at paper size.
            let (pw, ph_paper) = (pw * ratio, ph * ratio);
            let mut pg = Page::new(pnames.get(&page.index).cloned().unwrap_or_else(|| format!("Page-{}", doc.pages.len() + 1)));
            pg.custom_size = Some(vec2(pw as f32, ph_paper as f32) * PX_PER_INCH);
            pg.landscape = pw > ph_paper;
            let shapes = shapes_in(page);
            let ids: Vec<u32> = shapes.iter().map(|s| s.id).collect();
            for r in shapes.iter().filter(|s| !ids.contains(&s.parent)) {
                if let Some(mut s) = ctx.flatten(&shapes, &[r.id], ph) {
                    s.id = doc.alloc_id();
                    pg.shapes.push(s);
                }
            }
            doc.pages.push(pg);
        }
    }
    if doc.pages.is_empty() {
        doc.pages.push(Page::new("Page-1".into()));
    }
    doc.images = ctx.images;
    Ok(Converted { doc, masters, skipped_pictures: ctx.skipped })
}


#[cfg(test)]
mod finite_tests {
    use super::*;

    fn line_record(width: f64) -> Vec<u8> {
        let mut d = vec![0u8; 20];
        d[1..9].copy_from_slice(&width.to_le_bytes());
        d
    }

    #[test]
    fn a_line_width_that_is_not_a_number_becomes_the_thinnest_line_never_nan() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let ln = line_of(&line_record(bad));
            assert!(ln.width_in.is_finite(), "{bad}: the width read is {}", ln.width_in);
            assert_eq!(line_width_pt(ln.width_in), 0.1, "{bad}");
            // And whatever else a record could hand over, the width in points is always a real number in range.
            assert_eq!(line_width_pt(bad), 0.1, "{bad}");
        }
        for huge in [1e300, -1e300, 1e38, f64::MAX] {
            let w = line_width_pt(line_of(&line_record(huge)).width_in);
            assert!(w.is_finite() && (0.1..=12.0).contains(&w), "{huge}: {w}");
        }
        // Ordinary widths are as before: 0.75 pt is 0.75/72 inches; very thick lines stop at 12.
        assert!((line_width_pt(0.75 / 72.0) - 0.75).abs() < 1e-4);
        assert_eq!(line_width_pt(5.0), 12.0);
        assert_eq!(line_width_pt(0.0), 0.1);
        // A short record (nothing to read) is a thin line, not a crash.
        assert!(line_width_pt(line_of(&[]).width_in).is_finite());
    }
}


#[cfg(test)]
mod size_tests {
    use super::*;

    fn rec(typ_values: &[(usize, f64)], len: usize) -> Vec<u8> {
        let mut d = vec![0u8; len];
        for (o, v) in typ_values {
            d[*o..*o + 8].copy_from_slice(&v.to_le_bytes());
        }
        d
    }

    #[test]
    fn the_page_scale_ratio_is_one_unless_both_scales_make_a_sane_ratio() {
        assert_eq!(scale_ratio(1.0, 48.0), 1.0 / 48.0);
        assert_eq!(scale_ratio(2.0, 1.0), 2.0);
        assert_eq!(scale_ratio(1.0, 1.0), 1.0);
        for (p, d) in [(1.0, 0.0), (1.0, -2.0), (-1.0, 2.0), (0.0, 1.0), (f64::NAN, 1.0), (1.0, f64::NAN), (f64::INFINITY, 1.0), (1.0, f64::INFINITY), (1e300, 1e-300), (1e-300, 1e300), (1.0, 1e-300), (1e300, 1.0), (1.0, 1e9)] {
            assert_eq!(scale_ratio(p, d), 1.0, "{p} / {d}");
        }
    }

    #[test]
    fn positions_sizes_and_angles_of_nan_infinity_or_1e300_in_a_record_never_reach_the_drawing() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e300, -1e300, f64::MAX, 1.0e7 + 1.0] {
            // The shape's transform record: pin, size, local pin and angle all bad.
            let xf = rec(&[(1, bad), (10, bad), (19, bad), (28, bad), (37, bad), (46, bad), (55, bad)], 70);
            let v = VShape { props: vec![(0x9b, xf)], ..Default::default() };
            let (aff, w, h) = xform(&v);
            let all = [aff.a, aff.b, aff.c, aff.d, aff.e, aff.f, w, h];
            assert!(all.iter().all(|n| n.is_finite()), "{bad}: {all:?}");
            assert!(all.iter().all(|n| n.abs() <= 3.0 * crate::limits::MAX_COORD as f64), "{bad}: {all:?}");
            // Geometry rows: a move, a line, a bow and an ellipse arc with bad numbers.
            let row = |t: u32| (t, rec(&[(1, bad), (10, bad), (19, bad), (28, bad), (37, bad), (46, bad)], 60));
            let geom = VShape { props: vec![row(0x8a), row(0x8b), row(0x8c), row(0x90), (0x8a, rec(&[(1, 0.0), (10, 0.0)], 20)), (0x8b, rec(&[(1, 1.0), (10, 1.0)], 20))], ..Default::default() };
            for (pts, _, _, _) in geometry(&geom, 1.0, 1.0) {
                assert!(pts.iter().all(|p| p.0.is_finite() && p.1.is_finite() && p.0.abs() <= 1.0e8 && p.1.abs() <= 1.0e8), "{bad}: {pts:?}");
            }
            // Line width, as stored and as drawn.
            let ln = line_of(&rec(&[(1, bad)], 20));
            assert!(ln.width_in.is_finite() && ln.width_in.abs() <= crate::limits::MAX_COORD as f64);
            assert!((0.1..=12.0).contains(&line_width_pt(ln.width_in)), "{bad}");
        }
        // Ordinary numbers are as before.
        let xf = rec(&[(1, 2.0), (10, 3.0), (19, 1.0), (28, 0.5), (37, 0.5), (46, 0.25), (55, 0.0)], 70);
        let (aff, w, h) = xform(&VShape { props: vec![(0x9b, xf)], ..Default::default() });
        assert_eq!((w, h), (1.0, 0.5));
        assert!((aff.e - 1.5).abs() < 1e-9 && (aff.f - 2.75).abs() < 1e-9, "{} {}", aff.e, aff.f);
        assert_eq!(crate::limits::bounded_f64(1.0e7), Some(1.0e7));
        assert_eq!(crate::limits::bounded_f64(1.0e7 + 1.0), None);
        assert_eq!(crate::limits::bounded_f64(f64::NAN), None);
    }
}
