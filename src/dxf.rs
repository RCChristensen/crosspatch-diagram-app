// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Export to AutoCAD's open DXF format (outlines, lines and text) so a drawing can be opened in AutoCAD,
//! BricsCAD, LibreCAD, DraftSight and the like. (DWG, AutoCAD's own binary format, is closed and can't be
//! written without a license from Autodesk; every CAD program opens DXF and can save it as DWG.)
//!
//! One page per file. Units are paper inches, or real distance (feet, meters...) when the page has a
//! drawing scale. Shapes become closed polylines in their line color on the layer "Shapes", lines on
//! "Connectors" and labels on "Text". Fills, pictures and arrow heads are not exported.

use crate::model::*;
use eframe::egui::{Color32, Pos2};
use std::fmt::Write;

const SHAPES: &str = "Shapes";
const CONNECTORS: &str = "Connectors";
const TEXT: &str = "Text";

struct Out {
    s: String,
    handle: u32,
    /// Page pixels -> drawing units.
    k: f64,
    page_h: f64,
}

fn clean(t: &str) -> String {
    // DXF text is one line of plain characters.
    t.chars().filter(|c| !c.is_control()).collect()
}

fn rgb(c: Color32) -> u32 {
    ((c.r() as u32) << 16) | ((c.g() as u32) << 8) | c.b() as u32
}

impl Out {
    fn group(&mut self, code: i32, value: impl std::fmt::Display) {
        let _ = write!(self.s, "{code}\n{value}\n");
    }

    fn next_handle(&mut self) -> String {
        self.handle += 1;
        format!("{:X}", self.handle)
    }

    fn xy(&self, p: Pos2) -> (f64, f64) {
        (p.x as f64 * self.k, (self.page_h - p.y as f64) * self.k)
    }

    fn polyline(&mut self, pts: &[Pos2], closed: bool, layer: &str, color: Color32) {
        let pts: Vec<Pos2> = pts.iter().copied().filter(|p| p.x.is_finite() && p.y.is_finite()).collect();
        if pts.len() < 2 {
            return;
        }
        let h = self.next_handle();
        self.group(0, "LWPOLYLINE");
        self.group(5, h);
        self.group(100, "AcDbEntity");
        self.group(8, layer);
        self.group(420, rgb(color));
        self.group(100, "AcDbPolyline");
        self.group(90, pts.len());
        self.group(70, if closed { 1 } else { 0 });
        for p in pts {
            let (x, y) = self.xy(p);
            self.group(10, format!("{x:.6}"));
            self.group(20, format!("{y:.6}"));
        }
    }

    /// Text centered on `at` (page position), `size` in page pixels.
    fn text(&mut self, text: &str, at: Pos2, size: f32, angle_deg: f32, color: Color32) {
        let text = clean(text);
        if text.trim().is_empty() || !at.x.is_finite() || !at.y.is_finite() {
            return;
        }
        let (x, y) = self.xy(at);
        let h = self.next_handle();
        self.group(0, "TEXT");
        self.group(5, h);
        self.group(100, "AcDbEntity");
        self.group(8, TEXT);
        self.group(420, rgb(color));
        self.group(100, "AcDbText");
        self.group(10, format!("{x:.6}"));
        self.group(20, format!("{y:.6}"));
        self.group(30, "0.0");
        self.group(40, format!("{:.6}", (size as f64 * 0.75) * self.k));
        self.group(1, text);
        // Page angles turn clockwise, CAD angles anticlockwise.
        self.group(50, format!("{:.3}", -angle_deg));
        self.group(72, 1);
        self.group(11, format!("{x:.6}"));
        self.group(21, format!("{y:.6}"));
        self.group(31, "0.0");
        self.group(100, "AcDbText");
        self.group(73, 2);
    }
}

/// The DXF code for the unit a drawing is in ($INSUNITS).
fn insunits(scale: Option<&crate::scale::DrawingScale>) -> i32 {
    use crate::scale::LengthUnit::*;
    match scale.map(|s| s.unit) {
        None | Some(Inches) => 1,
        Some(Feet) => 2,
        Some(Millimeters) => 4,
        Some(Centimeters) => 5,
        Some(Meters) => 6,
    }
}

pub fn page_to_dxf(page: &Page) -> String {
    let k = match &page.scale {
        Some(sc) if sc.real_per_inch.is_finite() && sc.real_per_inch > 0.0 => sc.real_per_inch as f64 / PX_PER_INCH as f64,
        _ => 1.0 / PX_PER_INCH as f64,
    };
    let mut o = Out { s: String::new(), handle: 0x100, k, page_h: page.size().y as f64 };
    // Header, then the layers (and the one line type they use).
    o.group(0, "SECTION");
    o.group(2, "HEADER");
    o.group(9, "$ACADVER");
    o.group(1, "AC1018");
    o.group(9, "$HANDSEED");
    o.group(5, "FFFFFF");
    o.group(9, "$INSUNITS");
    o.group(70, insunits(page.scale.as_ref()));
    o.group(0, "ENDSEC");
    o.group(0, "SECTION");
    o.group(2, "TABLES");
    o.group(0, "TABLE");
    o.group(2, "LTYPE");
    o.group(70, 1);
    o.group(0, "LTYPE");
    o.group(5, "10");
    o.group(100, "AcDbSymbolTableRecord");
    o.group(100, "AcDbLinetypeTableRecord");
    o.group(2, "CONTINUOUS");
    o.group(70, 0);
    o.group(3, "Solid line");
    o.group(72, 65);
    o.group(73, 0);
    o.group(40, "0.0");
    o.group(0, "ENDTAB");
    o.group(0, "TABLE");
    o.group(2, "LAYER");
    o.group(70, 3);
    for (i, name) in [SHAPES, CONNECTORS, TEXT].iter().enumerate() {
        o.group(0, "LAYER");
        o.group(5, format!("{:X}", 0x20 + i));
        o.group(100, "AcDbSymbolTableRecord");
        o.group(100, "AcDbLayerTableRecord");
        o.group(2, name);
        o.group(70, 0);
        o.group(62, 7);
        o.group(6, "CONTINUOUS");
    }
    o.group(0, "ENDTAB");
    o.group(0, "ENDSEC");
    o.group(0, "SECTION");
    o.group(2, "ENTITIES");

    for s in page.shapes.iter().filter(|s| !page.layer_hidden(s.layer)) {
        // A shape with no line is drawn in its fill color (CAD has no "fill only").
        let col = if s.style.no_line { s.style.fill } else { s.style.line };
        if s.kind == ShapeKind::Custom {
            for p in &s.paths {
                let pts: Vec<Pos2> = p.pts.iter().map(|q| s.to_page(Pos2::new(q.x * s.size.x, q.y * s.size.y))).collect();
                // The line-only copies carry the outline of a shape with holes; its slit-filled twin is only a fill.
                if !p.line && p.fill {
                    continue;
                }
                o.polyline(&pts, p.closed, SHAPES, p.line_color.unwrap_or(col));
            }
            if s.paths.is_empty() {
                let r = s.local_rect();
                let pts: Vec<Pos2> = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()].iter().map(|q| s.to_page(*q)).collect();
                o.polyline(&pts, true, SHAPES, col);
            }
        } else {
            let (main, deco) = s.outline();
            let pts: Vec<Pos2> = main.iter().map(|q| s.to_page(*q)).collect();
            o.polyline(&pts, true, SHAPES, col);
            for d in deco {
                let pts: Vec<Pos2> = d.iter().map(|q| s.to_page(*q)).collect();
                o.polyline(&pts, false, SHAPES, col);
            }
        }
        for (i, line) in s.text.lines().enumerate() {
            let below = s.label_below();
            let y = if below { s.bounds().max.y + 12.0 + i as f32 * s.style.font_size * 1.3 } else { s.center.y + (i as f32 - (s.text.lines().count() as f32 - 1.0) / 2.0) * s.style.font_size * 1.3 };
            o.text(line, Pos2::new(s.center.x, y), s.style.font_size, if below { 0.0 } else { s.angle }, if below { Color32::from_gray(30) } else { s.style.line });
        }
    }
    for c in page.connectors.iter().filter(|c| !page.layer_hidden(c.layer)) {
        let path = page.connector_path(c);
        o.polyline(&path, false, CONNECTORS, c.style.line);
        if !c.text.trim().is_empty() && path.len() >= 2 {
            let mid = path[path.len() / 2];
            o.text(&c.text, mid, 10.0, 0.0, Color32::from_gray(30));
        }
    }
    o.group(0, "ENDSEC");
    o.group(0, "EOF");
    o.s
}

/// Check a DXF text is well formed: an even number of lines, numeric group codes, the right sections and a
/// closing EOF. Returns what is wrong, empty when fine.
pub fn validate(text: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    if !lines.len().is_multiple_of(2) {
        problems.push("odd number of lines".to_string());
    }
    for (i, pair) in lines.chunks(2).enumerate() {
        if pair[0].trim().parse::<i32>().is_err() {
            problems.push(format!("group {i}: '{}' is not a group code", pair[0]));
            break;
        }
    }
    let values: Vec<&str> = lines.chunks(2).filter(|p| p[0].trim() == "0").filter_map(|p| p.get(1).copied()).collect();
    let count = |w: &str| values.iter().filter(|v| **v == w).count();
    if count("SECTION") != count("ENDSEC") || count("SECTION") != 3 {
        problems.push("sections are not paired".into());
    }
    if values.last() != Some(&"EOF") {
        problems.push("no EOF".into());
    }
    problems
}

impl crate::app::App {
    /// Save the current page as a DXF file for CAD programs.
    pub fn export_dxf(&mut self) {
        self.save_dialog_dxf();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};

    #[test]
    fn a_page_becomes_a_well_formed_dxf_with_shapes_lines_and_text() {
        let mut p = Page::new("P".into());
        let mut a = Shape::new(1, ShapeKind::Rectangle, pos2(200.0, 200.0));
        a.size = vec2(96.0, 48.0);
        a.text = "Router".into();
        p.shapes.push(a);
        p.shapes.push(Shape::new(2, ShapeKind::Ellipse, pos2(500.0, 200.0)));
        let mut c = Connector::new(3, End::Shape { shape: 1 }, End::Shape { shape: 2 }, Routing::Straight);
        c.text = "10G".into();
        p.connectors.push(c);
        let dxf = page_to_dxf(&p);
        assert_eq!(validate(&dxf), Vec::<String>::new());
        assert_eq!(dxf.matches("LWPOLYLINE").count(), 3, "two shapes and a line");
        assert!(dxf.contains("\nRouter\n") && dxf.contains("\n10G\n"));
        // The rectangle is 1 inch by half an inch in drawing units, and y runs upwards.
        let xs: Vec<f64> = dxf.lines().collect::<Vec<_>>().chunks(2).filter(|c| c[0].trim() == "10").take(4).map(|c| c[1].parse().unwrap()).collect();
        let (lo, hi) = (xs.iter().cloned().fold(f64::MAX, f64::min), xs.iter().cloned().fold(f64::MIN, f64::max));
        assert!((hi - lo - 1.0).abs() < 1e-4, "{xs:?}");
    }

    #[test]
    fn a_drawing_scale_gives_real_units() {
        let mut p = Page::new("P".into());
        p.scale = Some(crate::scale::DrawingScale { real_per_inch: 4.0, unit: crate::scale::LengthUnit::Feet });
        let mut a = Shape::new(1, ShapeKind::Rectangle, pos2(200.0, 200.0));
        a.size = vec2(96.0, 96.0);
        p.shapes.push(a);
        let dxf = page_to_dxf(&p);
        assert!(dxf.contains("$INSUNITS\n70\n2\n"), "feet");
        let xs: Vec<f64> = dxf.lines().collect::<Vec<_>>().chunks(2).filter(|c| c[0].trim() == "10").take(4).map(|c| c[1].parse().unwrap()).collect();
        let (lo, hi) = (xs.iter().cloned().fold(f64::MAX, f64::min), xs.iter().cloned().fold(f64::MIN, f64::max));
        assert!((hi - lo - 4.0).abs() < 1e-4, "one paper inch is four feet: {xs:?}");
    }

    #[test]
    fn a_shape_with_a_hole_exports_its_outlines_not_the_fill_slit() {
        let big = crate::shapeops::region_of_polygon(vec![(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)]);
        let hole = crate::shapeops::region_of_polygon(vec![(30.0, 30.0), (70.0, 30.0), (70.0, 70.0), (30.0, 70.0)]);
        let ring = crate::shapeops::subtract(&big, &hole).unwrap();
        let (paths, mid, size) = crate::shapeops::paths_for(&ring).unwrap();
        let mut p = Page::new("P".into());
        let mut s = Shape::new(1, ShapeKind::Custom, mid);
        s.size = size;
        s.paths = paths;
        p.shapes.push(s);
        assert_eq!(page_to_dxf(&p).matches("LWPOLYLINE").count(), 2, "outer edge and hole edge");
    }
}
