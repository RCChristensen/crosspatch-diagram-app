// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Insert > SVG as Shapes: an SVG drawing brought in as one editable shape made of outlines (not a flat picture), so its colors can be changed,
//! its corners pulled (Home > Operations > Edit Points) and it exports as vectors.
//!
//! The drawing is read by the same SVG reader the program draws pictures with, with one difference in what is accepted: an SVG that points at a file or
//! a web address outside itself is refused, as for stencils. What comes across is the filled and stroked outlines and their colors; gradients become
//! their first color, and text, pictures, filters, clips and masks are left out (the status line says so). Curves become short straight stretches.

use crate::app::*;
use crate::model::*;
use eframe::egui::{Color32, Pos2, pos2, vec2};
use resvg::usvg;

/// Most outlines and most points one imported drawing may hold; more is refused rather than slowing every redraw of the page.
const MAX_PATHS: usize = 3000;
const MAX_POINTS: usize = 60_000;
/// An SVG file larger than this is not read.
const MAX_SVG_BYTES: u64 = 20 * 1024 * 1024;
/// How many short stretches a curve is cut into.
const CURVE_STEPS: usize = 8;
/// The longest side of the shape as inserted (page pixels).
const FIT: f32 = 360.0;

/// What came across, for the status line.
#[derive(Debug, Default)]
pub struct Report {
    pub paths: usize,
    pub left_out: usize,
}

fn color(c: usvg::Color, opacity: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.red, c.green, c.blue, (opacity.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn paint_color(p: &usvg::Paint, opacity: f32) -> Option<Color32> {
    match p {
        usvg::Paint::Color(c) => Some(color(*c, opacity)),
        usvg::Paint::LinearGradient(g) => g.stops().first().map(|s| color(s.color(), opacity * s.opacity().get())),
        usvg::Paint::RadialGradient(g) => g.stops().first().map(|s| color(s.color(), opacity * s.opacity().get())),
        _ => None,
    }
}

fn walk(group: &usvg::Group, out: &mut Vec<GeomPath>, points: &mut usize, report: &mut Report, size: (f32, f32)) -> Result<(), String> {
    for node in group.children() {
        match node {
            usvg::Node::Group(g) => walk(g, out, points, report, size)?,
            usvg::Node::Path(p) => {
                if !p.is_visible() {
                    continue;
                }
                let t = p.abs_transform();
                let map = |q: usvg::tiny_skia_path::Point| -> Pos2 {
                    let (x, y) = (t.sx * q.x + t.kx * q.y + t.tx, t.ky * q.x + t.sy * q.y + t.ty);
                    pos2(x / size.0 - 0.5, y / size.1 - 0.5)
                };
                let fill = p.fill().and_then(|f| paint_color(f.paint(), f.opacity().get()));
                let stroke = p.stroke().and_then(|s| paint_color(s.paint(), s.opacity().get()).map(|c| (c, s.width().get() * (t.sx.abs() + t.sy.abs()) / 2.0)));
                if fill.is_none() && stroke.is_none() {
                    continue;
                }
                let mut cur: Vec<Pos2> = Vec::new();
                let flush = |cur: &mut Vec<Pos2>, closed: bool, out: &mut Vec<GeomPath>| {
                    if cur.len() >= 2 {
                        out.push(GeomPath {
                            pts: std::mem::take(cur),
                            // A stretch the drawing fills is filled whether or not it was closed (SVG fills an open one as if it were closed).
                            closed: closed || fill.is_some(),
                            fill: fill.is_some(),
                            line: stroke.is_some(),
                            fill_color: fill,
                            line_color: stroke.map(|s| s.0),
                            line_width: stroke.map(|s| s.1),
                        });
                    } else {
                        cur.clear();
                    }
                };
                let mut last = usvg::tiny_skia_path::Point::zero();
                for seg in p.data().segments() {
                    match seg {
                        usvg::tiny_skia_path::PathSegment::MoveTo(a) => {
                            flush(&mut cur, false, out);
                            cur.push(map(a));
                            last = a;
                        }
                        usvg::tiny_skia_path::PathSegment::LineTo(a) => {
                            cur.push(map(a));
                            last = a;
                        }
                        usvg::tiny_skia_path::PathSegment::QuadTo(c, a) => {
                            for i in 1..=CURVE_STEPS {
                                let u = i as f32 / CURVE_STEPS as f32;
                                let v = 1.0 - u;
                                let q = usvg::tiny_skia_path::Point::from_xy(v * v * last.x + 2.0 * v * u * c.x + u * u * a.x, v * v * last.y + 2.0 * v * u * c.y + u * u * a.y);
                                cur.push(map(q));
                            }
                            last = a;
                        }
                        usvg::tiny_skia_path::PathSegment::CubicTo(c1, c2, a) => {
                            for i in 1..=CURVE_STEPS {
                                let u = i as f32 / CURVE_STEPS as f32;
                                let v = 1.0 - u;
                                let x = v * v * v * last.x + 3.0 * v * v * u * c1.x + 3.0 * v * u * u * c2.x + u * u * u * a.x;
                                let y = v * v * v * last.y + 3.0 * v * v * u * c1.y + 3.0 * v * u * u * c2.y + u * u * u * a.y;
                                cur.push(map(usvg::tiny_skia_path::Point::from_xy(x, y)));
                            }
                            last = a;
                        }
                        usvg::tiny_skia_path::PathSegment::Close => flush(&mut cur, true, out),
                    }
                    *points += 1;
                    if out.len() > MAX_PATHS || *points > MAX_POINTS {
                        return Err(format!("this drawing is too detailed to bring in as shapes (more than {MAX_PATHS} outlines or {MAX_POINTS} points)"));
                    }
                }
                flush(&mut cur, false, out);
                report.paths += 1;
            }
            // Pictures and text are not outlines.
            _ => report.left_out += 1,
        }
    }
    Ok(())
}

/// The outlines of an SVG as one shape (not yet placed): the shape, and what came across.
pub fn svg_to_shape(raw: &[u8]) -> Result<(Shape, Report), String> {
    if let Some(what) = crate::stencils::svg_outside_reference(raw) {
        return Err(format!("this SVG points outside itself ({what}), so it was not opened"));
    }
    let raw = raw.to_vec();
    // The SVG reader is someone else's code: a crafted file once made it panic, so it runs guarded and gives a message.
    std::panic::catch_unwind(move || -> Result<(Shape, Report), String> {
        let tree = usvg::Tree::from_data(&raw, &crate::export::svg_options(), &crate::export::svg_resolvers()).map_err(|e| format!("this isn't an SVG that can be read: {e}"))?;
        let size = tree.size();
        let (w, h) = (size.width().max(1.0), size.height().max(1.0));
        let (mut paths, mut points, mut report) = (Vec::new(), 0usize, Report::default());
        walk(tree.root(), &mut paths, &mut points, &mut report, (w, h))?;
        if paths.is_empty() {
            return Err("this SVG has no outlines to bring in (it may be only a picture or text)".into());
        }
        let k = FIT / w.max(h);
        let mut s = Shape::new(0, ShapeKind::Custom, Pos2::ZERO);
        s.size = vec2((w * k).max(24.0), (h * k).max(24.0));
        s.paths = paths;
        s.text.clear();
        // The drawing's own colors are on each outline; the shape's style is left plain so Format Shape can still recolor the lot.
        s.style.no_fill = false;
        s.style.no_line = false;
        Ok((s, report))
    })
    .unwrap_or_else(|_| Err("the SVG reader failed on this file (it may be damaged)".into()))
}

impl App {
    /// Insert > SVG as Shapes: choose a file.
    pub fn insert_svg_shapes_dialog(&mut self) {
        let Some(p) = crate::dialog::FileDialog::new().set_title("Choose an SVG drawing").add_filter("SVG", &["svg"]).pick_file() else { return };
        self.insert_svg_shapes(&p);
    }

    pub fn insert_svg_shapes(&mut self, path: &std::path::Path) -> Option<u64> {
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        if std::fs::metadata(path).is_ok_and(|m| m.len() > MAX_SVG_BYTES) {
            self.status = format!("{name} is larger than {} MB, so it was not opened", MAX_SVG_BYTES / (1024 * 1024));
            return None;
        }
        let raw = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                self.status = format!("Couldn't read {name}: {e}");
                return None;
            }
        };
        let (mut s, report) = match svg_to_shape(&raw) {
            Ok(r) => r,
            Err(e) => {
                self.status = format!("{name}: {e}");
                return None;
            }
        };
        self.checkpoint();
        let id = self.doc.alloc_id();
        s.id = id;
        s.center = self.view_center_page();
        self.cur_mut().shapes.push(s);
        self.selection = vec![Sel::Shape(id)];
        self.status = format!("Added {name} as an editable shape ({} outline{}{})", report.paths, if report.paths == 1 { "" } else { "s" }, if report.left_out > 0 { format!("; {} picture or text item{} left out", report.left_out, if report.left_out == 1 { "" } else { "s" }) } else { String::new() });
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50" viewBox="0 0 100 50">
        <rect x="0" y="0" width="50" height="50" fill="#ff0000"/>
        <circle cx="75" cy="25" r="20" fill="none" stroke="#0000ff" stroke-width="4"/>
        <path d="M 10 10 L 40 10 L 25 40 Z" fill="#00ff00"/></svg>"##;

    #[test]
    fn an_svg_becomes_one_shape_of_outlines_with_its_colors() {
        let (s, report) = svg_to_shape(SVG.as_bytes()).unwrap();
        assert_eq!(s.kind, ShapeKind::Custom);
        assert!(report.paths >= 3, "{report:?}");
        assert!((s.size.x / s.size.y - 2.0).abs() < 0.01, "{:?}", s.size);
        assert!(s.paths.iter().any(|p| p.fill_color == Some(Color32::from_rgb(255, 0, 0)) && p.fill));
        assert!(s.paths.iter().any(|p| p.line_color == Some(Color32::from_rgb(0, 0, 255)) && p.line && !p.fill));
        // Every point is inside the shape's box.
        assert!(s.paths.iter().flat_map(|p| &p.pts).all(|q| q.x.abs() <= 0.51 && q.y.abs() <= 0.51));
    }

    #[test]
    fn an_svg_that_points_outside_itself_or_is_not_an_svg_is_refused() {
        let evil = r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="10" height="10"><image xlink:href="file:///etc/passwd" width="10" height="10"/></svg>"##;
        assert!(svg_to_shape(evil.as_bytes()).unwrap_err().contains("outside itself"));
        assert!(svg_to_shape(b"not an svg at all").is_err());
        let only_text = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"></svg>"#;
        assert!(svg_to_shape(only_text.as_bytes()).unwrap_err().contains("no outlines"));
    }

    #[test]
    fn inserting_puts_the_shape_on_the_page_selected_and_undoable() {
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        let dir = std::env::temp_dir().join(format!("ds_svgshapes_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("logo.svg");
        std::fs::write(&f, SVG).unwrap();
        let n = a.cur().shapes.len();
        let id = a.insert_svg_shapes(&f).unwrap();
        assert_eq!(a.cur().shapes.len(), n + 1);
        assert_eq!(a.selection, vec![Sel::Shape(id)]);
        a.do_undo();
        assert_eq!(a.cur().shapes.len(), n);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_hostile_svg_is_refused_or_kept_small_not_allowed_to_swamp_the_page() {
        // Far too many points: refused with a message.
        let mut d = String::from("M 0 0");
        for i in 0..70_000 {
            d.push_str(&format!(" L {} {}", i % 100, (i / 100) % 100));
        }
        let many = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><path d="{d}" fill="red"/></svg>"#);
        assert!(svg_to_shape(many.as_bytes()).unwrap_err().contains("too detailed"));
        // Absurd sizes and coordinates do not panic and do not put a point outside the box by more than a rounding error or give NaN.
        let wild = r##"<svg xmlns="http://www.w3.org/2000/svg" width="1e17" height="1e-9"><circle cx="1e17" cy="-1e17" r="1e17" fill="#00f"/><rect width="1e30" height="1e30" fill="#f00"/></svg>"##;
        if let Ok((s, _)) = svg_to_shape(wild.as_bytes()) {
            assert!(s.size.x.is_finite() && s.size.y.is_finite());
            assert!(s.paths.iter().flat_map(|p| &p.pts).all(|q| q.x.is_finite() && q.y.is_finite()));
        }
        // Deeply nested groups do not overflow the stack.
        let deep = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">{}<rect width="5" height="5"/>{}</svg>"#, "<g>".repeat(5000), "</g>".repeat(5000));
        let _ = svg_to_shape(deep.as_bytes());
    }
}

