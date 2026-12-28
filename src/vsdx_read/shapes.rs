// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Building shapes and lines from what was read.

use super::*;

pub(super) enum Built {
    Shape(Shape),
    Line { conn: Connector, begin: Pos2, end: Pos2 },
}

/// Collect paths and pictures of a shape and its children into `top`-local coordinates.
pub(super) fn collect(ctx: &mut Ctx, v: &View, to_top: Aff, is_top: bool, paths: &mut Vec<GeomPath>, pics: &mut Vec<(String, [Pos2; 4])>, texts: &mut Vec<String>) {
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

pub(super) fn build(ctx: &mut Ctx, v: &View, page_h: f32, id: u64) -> Option<Built> {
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
                (true, Some("CirclePlus")) => ArrowHead::CirclePlus,
                (true, Some("HalfCircle")) => ArrowHead::HalfCircle,
                (true, Some("DoubleArrow")) => ArrowHead::DoubleArrow,
                (true, Some("Cross")) => ArrowHead::Cross,
                (true, Some("HalfArrow")) => ArrowHead::HalfArrow,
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
    // A hatch pattern kept for reopening here (its ink is the fill's second color).
    if let Some(p) = v.r.sections.iter().find(|x| x.n == "User").and_then(|x| x.rows.iter().find(|r| r.n == "dsPattern")).and_then(|r| r.cells.get("Value")).and_then(|c| c.v.trim_matches('"').parse::<u8>().ok()) {
        s.style.fill_pattern = p.min(7);
        // Hatches are written as Visio's own pattern (lines in the foreground color, the fill behind them in the background,
        // the fill itself kept in dsBaseFill); earlier files have a plain solid pattern with the lines' color in the background.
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
    } else {
        // A drawing made in Visio itself: its own effect cells (lengths in inches) become the nearest of the three levels.
        let len_pt = |name: &str| ctx.cell(v, name).and_then(|c| c.v.trim().parse::<f32>().ok()).filter(|x| x.is_finite() && *x > 0.0).map(|inches| inches * 72.0);
        let level = |points: Option<f32>, cuts: [f32; 2]| points.map_or(0u8, |p| if p < cuts[0] { 1 } else if p < cuts[1] { 2 } else { 3 });
        s.style.glow = level(len_pt("GlowSize"), [6.0, 11.0]);
        s.style.soft_edge = level(len_pt("SoftEdgesSize"), [4.5, 8.0]);
        s.style.bevel = level(len_pt("BevelTopWidth"), [4.0, 6.5]);
        s.style.reflection = ctx.cell(v, "ReflectionSize").and_then(|c| c.v.trim().parse::<f32>().ok()).is_some_and(|x| x.is_finite() && x > 0.0);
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
    // Tab stops, columns, the hanging indent and the text block, kept in a hidden cell (Visio shows the text plainly).
    let layout = v.r.sections.iter().find(|x| x.n == "User").and_then(|x| x.rows.iter().find(|r| r.n == "dsLayout")).and_then(|r| r.cells.get("Value")).map(|c| c.v.clone());
    if let Some((tabs, columns, hang, block, before, after)) = layout.filter(|j| j.len() <= 4096).and_then(|j| parse_layout_cell(&j)) {
        s.space_before = crate::richtext::clean_para(before);
        s.space_after = crate::richtext::clean_para(after);
        s.tabs = crate::richtext::clean_tabs(&tabs);
        s.columns = columns.min(crate::richtext::MAX_COLUMNS);
        s.hang = hang.min(crate::richtext::MAX_INDENT);
        s.block = block.map(TextBlock::sane).filter(|b| !b.is_none());
    }
    // The types of the shape data fields, kept in a hidden cell (Visio shows every field as text). Only fields the shape really has keep a type.
    let types = v.r.sections.iter().find(|x| x.n == "User").and_then(|x| x.rows.iter().find(|r| r.n == "dsDataTypes")).and_then(|r| r.cells.get("Value")).map(|c| c.v.clone());
    if let Some(t) = types {
        s.data_types = crate::datatypes::from_cell(&t).into_iter().filter(|(k, _)| s.data.iter().any(|d| &d.label == k)).collect();
    }
    // Without that hidden cell (a file from Visio itself, or another program), Visio's own cells give the paragraph spacing, the hanging indent and
    // the text block. (A label under or at the top of its shape is placed by its kind, not by these.)
    if layout_is_missing(v) {
        let para = |name: &str| ctx.row_cell(v, "Paragraph", name).and_then(|c| crate::limits::bounded_f32(&c.v));
        s.space_before = crate::richtext::clean_para(para("SpBefore").unwrap_or(0.0) * PX_PER_INCH);
        s.space_after = crate::richtext::clean_para(para("SpAfter").unwrap_or(0.0) * PX_PER_INCH);
        if let Some(first) = para("IndFirst").filter(|f| *f < -0.001) {
            let steps = (-first * PX_PER_INCH / crate::richtext::INDENT_PX).round();
            if !s.bullets && steps >= 1.0 {
                s.hang = (steps as u8).min(crate::richtext::MAX_INDENT);
            }
        }
        if !s.text_below && !s.kind.label_top() && !s.label_below() {
            let g = |name: &str| ctx.num(v, name);
            if let (Some(px), Some(py), Some(tw), Some(th), Some(lx), Some(ly)) = (g("TxtPinX"), g("TxtPinY"), g("TxtWidth"), g("TxtHeight"), g("TxtLocPinX"), g("TxtLocPinY")) {
                // Where the text block's middle sits in the shape, against the shape's own middle.
                let (cx, cy) = (px - lx + tw / 2.0, py - ly + th / 2.0);
                let block = TextBlock { dx: (cx - w / 2.0) * PX_PER_INCH, dy: -(cy - h / 2.0) * PX_PER_INCH, angle: (-g("TxtAngle").unwrap_or(0.0).to_degrees()).rem_euclid(360.0) }.sane();
                // Only a real move or turn counts (a few hundredths of an inch is rounding in the file).
                if block.dx.abs() >= 2.0 || block.dy.abs() >= 2.0 || (block.angle > 0.5 && block.angle < 359.5) {
                    s.block = Some(block);
                }
            }
        }
    }
    // The stencil shape it was made from, kept in a hidden cell.
    let master = v.r.sections.iter().find(|x| x.n == "User").and_then(|x| x.rows.iter().find(|r| r.n == "dsMaster")).and_then(|r| r.cells.get("Value")).map(|c| c.v.clone());
    if let Some(j) = master.filter(|j| j.len() <= 1024)
        && let Ok((stencil, item)) = serde_json::from_str::<(String, String)>(&j)
        && !stencil.is_empty()
        && !item.is_empty()
    {
        s.master = Some(MasterLink { stencil, item });
    }
    // Rounded corners, kept in a hidden cell.
    let round = v.r.sections.iter().find(|x| x.n == "User").and_then(|x| x.rows.iter().find(|r| r.n == "dsRound")).and_then(|r| r.cells.get("Value")).and_then(|c| c.v.trim_matches('"').trim().parse::<f32>().ok());
    if let Some(r) = round.filter(|r| r.is_finite()) {
        s.round = r.clamp(0.0, 200.0);
    }
    // The bullet's look, kept in its own hidden cell.
    if let Some(n) = v.r.sections.iter().find(|x| x.n == "User").and_then(|x| x.rows.iter().find(|r| r.n == "dsBullet")).and_then(|r| r.cells.get("Value")).and_then(|c| c.v.trim_matches('"').parse::<u8>().ok()) {
        s.bullet_style = n.min(crate::richtext::BULLETS.len() as u8 - 1);
    }
    // The anchor points the stencil or drawing itself gives the shape (Crosspatch's own saved points, below, take their place when there are any).
    let built_in = ctx.own_connection_points(v);
    s.custom_point_names = built_in.iter().map(|(_, n)| n.clone()).collect();
    s.custom_points = built_in.into_iter().map(|(p, _)| p).collect();
    if s.custom_point_names.iter().all(|n| n.is_empty()) {
        s.custom_point_names.clear();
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
pub(super) fn parse_shapes_part(parts: &Parts, part: &str) -> (Vec<Raw>, Vec<(u32, String, u32, String, Pos2)>) {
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

pub(super) fn collect_ids(r: &Raw, top: u64, map: &mut HashMap<u32, u64>) {
    map.insert(r.id, top);
    if let Some(ch) = &r.children {
        for c in ch {
            collect_ids(c, top, map);
        }
    }
}

/// The hidden layout cell: tab stops, columns, hanging indent, text block, space above and below paragraphs. Files saved by versions 0.10.0 to 0.10.2 hold the first four only.
type LayoutCell = (Vec<f32>, u8, u8, Option<TextBlock>, f32, f32);

/// True when the shape has no hidden layout cell (it was not saved by this program).
fn layout_is_missing(v: &View) -> bool {
    !v.r.sections.iter().find(|x| x.n == "User").is_some_and(|x| x.rows.iter().any(|r| r.n == "dsLayout"))
}

fn parse_layout_cell(j: &str) -> Option<LayoutCell> {
    serde_json::from_str::<LayoutCell>(j).ok().or_else(|| serde_json::from_str::<(Vec<f32>, u8, u8, Option<TextBlock>)>(j).ok().map(|(t, c, h, b)| (t, c, h, b, 0.0, 0.0)))
}

#[cfg(test)]
mod layout_cell_tests {
    use super::*;

    #[test]
    fn the_layout_cell_reads_the_four_value_form_of_earlier_versions_and_the_six_value_form_and_nothing_else() {
        assert_eq!(parse_layout_cell("[[110.0,220.0],2,1,null]"), Some((vec![110.0, 220.0], 2, 1, None, 0.0, 0.0)));
        assert_eq!(parse_layout_cell("[[],0,0,null,10.0,6.0]"), Some((vec![], 0, 0, None, 10.0, 6.0)));
        assert_eq!(parse_layout_cell("[[],0,0,null,10.0]"), None, "five values is neither form");
        assert_eq!(parse_layout_cell("not json"), None);
    }
}
