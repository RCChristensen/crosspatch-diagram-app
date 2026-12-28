// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The reading context: units, cells and what a shape's cells mean.

use super::*;

pub(super) struct Ctx {
    pub(super) parts: Parts,
    pub(super) masters: HashMap<u32, Vec<Raw>>,
    pub(super) styles: HashMap<u32, StyleSheet>,
    pub(super) images: BTreeMap<String, String>,
    pub(super) skipped: usize,
}

impl Ctx {
    pub(super) fn style_cell(&self, id: Option<u32>, cat: usize, name: &str, depth: u32) -> Option<&Cell> {
        let s = self.styles.get(&id?)?;
        if depth > 12 {
            return None;
        }
        s.cells.get(name).or_else(|| self.style_cell(s.parents[cat], cat, name, depth + 1))
    }

    pub(super) fn style_row(&self, id: Option<u32>, cat: usize, sec: &str, name: &str, depth: u32) -> Option<&Cell> {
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

    pub(super) fn cat(name: &str) -> usize {
        if name.starts_with("Line") || name.contains("Arrow") || name == "Rounding" {
            0
        } else if name.starts_with("Fill") || name.starts_with("Shdw") {
            1
        } else {
            2
        }
    }

    pub(super) fn cell<'a>(&'a self, v: &View<'a>, name: &str) -> Option<&'a Cell> {
        let cat = Self::cat(name);
        v.r.cells
            .get(name)
            .or_else(|| v.m.and_then(|m| m.cells.get(name)))
            .or_else(|| self.style_cell(v.r.styles[cat].or(v.m.and_then(|m| m.styles[cat])), cat, name, 0))
    }

    pub(super) fn num(&self, v: &View, name: &str) -> Option<f32> {
        self.cell(v, name).and_then(|c| if is_geometry_cell(name) { crate::limits::bounded_f32(&c.v) } else { crate::limits::finite_f32(&c.v) })
    }

    pub(super) fn row_cell<'a>(&'a self, v: &View<'a>, sec: &str, name: &str) -> Option<&'a Cell> {
        let from = |r: &'a Raw| r.sections.iter().find(|x| x.n == sec).and_then(|x| x.rows.iter().find(|r| r.ix == 0)).and_then(|r| r.cells.get(name));
        from(v.r).or_else(|| v.m.and_then(from)).or_else(|| self.style_row(v.r.styles[2].or(v.m.and_then(|m| m.styles[2])), 2, sec, name, 0))
    }

    pub(super) fn text(&self, v: &View) -> String {
        v.r.text.clone().or_else(|| v.m.and_then(|m| m.text.clone())).unwrap_or_default()
    }

    pub(super) fn style(&self, v: &View) -> Style {
        let mut st = Style::default();
        let n = |name: &str| self.num(v, name);
        let col = |name: &str| self.cell(v, name).and_then(|c| parse_color(&c.v));
        if let Some(c) = col("FillForegnd") {
            let tr = n("FillForegndTrans").unwrap_or(0.0).clamp(0.0, 1.0);
            st.fill = Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), ((1.0 - tr) * 255.0) as u8);
        }
        st.no_fill = n("FillPattern").map(|p| p == 0.0).unwrap_or(false);
        // Visio's linear gradient patterns: the background color is the gradient's second color.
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
    pub(super) fn geometry(&self, v: &View) -> Vec<Sec> {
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

    /// The connection points the file itself gives this shape (a stencil's built-in anchor points): where each sits as fractions of the size from the
    /// middle (y down), with its name if it has one. The shape's own rows take the place of its master's with the same index.
    pub(super) fn own_connection_points(&self, v: &View) -> Vec<(Pos2, String)> {
        let (w, h) = (self.num(v, "Width").unwrap_or(0.0), self.num(v, "Height").unwrap_or(0.0));
        if !(w > 0.0 && h > 0.0) {
            return Vec::new();
        }
        // A row from the master was measured at the master's size; one of the shape's own, at the shape's.
        let master_size = v.m.map(|m| (m.cells.get("Width").and_then(|c| crate::limits::finite_f32(&c.v)).unwrap_or(w), m.cells.get("Height").and_then(|c| crate::limits::finite_f32(&c.v)).unwrap_or(h)));
        let mut rows: BTreeMap<u32, (&Row, bool)> = BTreeMap::new();
        if let Some(m) = v.m {
            for sec in m.sections.iter().filter(|s| s.n == "Connection") {
                for r in sec.rows.iter().filter(|r| !r.del) {
                    rows.insert(r.ix, (r, true));
                }
            }
        }
        for sec in v.r.sections.iter().filter(|s| s.n == "Connection") {
            for r in &sec.rows {
                if r.del {
                    rows.remove(&r.ix);
                } else {
                    rows.insert(r.ix, (r, false));
                }
            }
        }
        // `Width*0.627` follows the shape when it is resized, so the fraction in the formula is the one to keep; any other formula is taken as measured.
        let fraction = |c: &Cell, of: &str| -> Option<f32> {
            let k = c.f.trim().strip_prefix(of)?.trim_start().strip_prefix('*')?;
            crate::limits::finite_f32(k.trim()).filter(|k| (-0.01..=1.01).contains(k))
        };
        let mut out: Vec<(Pos2, String)> = Vec::new();
        for (r, from_master) in rows.values().take(crate::limits::MAX_CUSTOM_POINTS) {
            let (mw, mh) = if *from_master { master_size.unwrap_or((w, h)) } else { (w, h) };
            let at = |cell: &str, of: &str, size: f32| r.cells.get(cell).and_then(|c| fraction(c, of).or_else(|| crate::limits::finite_f32(&c.v).filter(|_| size > 0.0).map(|v| v / size)));
            let (Some(fx), Some(fy)) = (at("X", "Width", mw), at("Y", "Height", mh)) else { continue };
            let p = pos2((fx - 0.5).clamp(-0.5, 0.5), (0.5 - fy).clamp(-0.5, 0.5));
            // A spot the program itself added (under any of its names) for a line glued along an edge is not an anchor point of the shape.
            if r.cells.get("Prompt").is_some_and(|c| c.v.split_once(" edge spot").is_some_and(|(app, _)| super::is_own_name(app))) {
                continue;
            }
            // The four sides are already there.
            if [pos2(0.0, -0.5), pos2(0.5, 0.0), pos2(0.0, 0.5), pos2(-0.5, 0.0)].iter().any(|s| s.distance(p) < 0.02) || out.iter().any(|(o, _)| o.distance(p) < 0.005) {
                continue;
            }
            let name = ["Name", "Prompt"].iter().find_map(|n| r.cells.get(*n)).map(|c| c.v.trim().chars().take(40).collect::<String>()).unwrap_or_default();
            out.push((p, name));
        }
        out
    }

    pub(super) fn xform(&self, v: &View) -> (Aff, f32, f32) {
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

    pub(super) fn children<'a>(&'a self, v: &View<'a>) -> Vec<View<'a>> {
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

    pub(super) fn picture_key(&mut self, part: &str) -> String {
        let Some(bytes) = self.parts.get(part) else {
            self.skipped += 1;
            return "missing".into();
        };
        if !crate::emf::is_emf(bytes) && crate::limits::decode_picture(bytes).is_none() {
            // WMF and other odd formats can't be shown yet.
            self.skipped += 1;
            return "unsupported".into();
        }
        let key = image_key(bytes);
        self.images.entry(key.clone()).or_insert_with(|| base64::engine::general_purpose::STANDARD.encode(bytes));
        key
    }
}
