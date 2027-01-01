// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Reading Visio .vsdx drawings and .vssx stencils (Open Packaging ZIP + XML).
//!
//! Shapes keep their own outline (from the Geometry sections), colors, text and pictures.
//! Groups are flattened into one shape with several colored paths, so icons stay one piece.

use crate::model::*;
use base64::Engine;
use eframe::egui::{Color32, Pos2, pos2, vec2};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

mod parts;
mod raw;
mod style;
mod ctx;
mod geometry;
mod shapes;
mod shapedata;

#[cfg(not(test))]
use raw::*;
#[cfg(test)]
pub(crate) use raw::*;
use style::*;
use ctx::*;
pub use geometry::*;
use shapes::*;
use shapedata::*;
#[cfg(not(test))]
use parts::*;
#[cfg(test)]
pub(crate) use parts::*;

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

/// The names this program had before Crosspatch. Visio drawings it saved under them carry its hidden notes under those names, and still read the same.
pub(crate) const EARLIER_NAMES: [&str; 2] = ["Diagram++", "DiagramCraft"];

/// Is this the program's own name (any of the names it has had), as a drawing's maker or in a hidden note?
pub(crate) fn is_own_name(name: &str) -> bool {
    name == "Crosspatch" || EARLIER_NAMES.contains(&name)
}

pub fn read(path: &std::path::Path) -> Result<VisioFile, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    read_bytes(&bytes)
}

/// The document properties (title, author, company, keywords, description) a file carries; "Crosspatch" (or either name it had before) as the creator means none was set.
fn read_info(parts: &HashMap<String, Vec<u8>>) -> DocInfo {
    let get = |part: &str, tag: &str| -> String {
        let Some(text) = xml_text(parts, part) else { return String::new() };
        let Ok(x) = roxmltree::Document::parse(&text) else { return String::new() };
        x.descendants().find(|n| n.tag_name().name() == tag).and_then(|n| n.text()).unwrap_or("").to_string()
    };
    let author = get("docProps/core.xml", "creator");
    DocInfo {
        title: get("docProps/core.xml", "title"),
        author: if is_own_name(&author) { String::new() } else { author },
        company: get("docProps/app.xml", "Company"),
        keywords: get("docProps/core.xml", "keywords"),
        description: get("docProps/core.xml", "description"),
        marked_final: false,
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

    let mut doc = Document { pages: Vec::new(), next_id: 1, images: BTreeMap::new(), data_link: None, named_styles: Vec::new(), bates: Default::default(), info: Default::default(), visio_effect_cells: false, apart: Default::default() };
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
                // Title block, legend, color rules and comments saved by Crosspatch.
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
                // Shapes Crosspatch drew only so Visio shows the legend, title block and comments are skipped.
                for r in raws.iter().filter(|r| !r.del && r.typ != "Guide" && user_row(r, "dsGenerated").is_none()) {
                    let m = r.master.and_then(|id| ctx.masters.get(&id)).and_then(|ms| ms.first()).cloned();
                    let v = View { r, m: m.as_ref(), master_id: r.master };
                    let id = doc.alloc_id();
                    match build(&mut ctx, &v, ph, id) {
                        Some(Built::Shape(mut s)) => {
                            collect_ids(r, id, &mut ids);
                            // A color rule was drawn into the file; put the shape's own fill back.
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
        // A vendor's version stamp ("10-Nov-10") is a note about the stencil, not a shape in it.
        if is_version_stamp(&name) {
            continue;
        }
        let Some(shapes) = ctx.masters.get(&mid).cloned() else { continue };
        let before = ctx.images.clone();
        let group = Raw { typ: "Group".into(), children: Some(shapes.clone()), ..Default::default() };
        let top = if shapes.len() == 1 { shapes[0].clone() } else { group };
        let v = View { r: &top, m: None, master_id: Some(mid) };
        if let Some(Built::Shape(mut s)) = build(&mut ctx, &v, 0.0, 0) {
            s.center = Pos2::ZERO;
            // A stencil author's protection (no text edits, no moving) is Visio's own; whoever draws with the shape can rename and resize it.
            s.lock = Lock::default();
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


/// A master named like a date, "10-Nov-10" or "07-May-2025": the version stamp some vendors (Dell) put first in every stencil.
pub(crate) fn is_version_stamp(name: &str) -> bool {
    let parts: Vec<&str> = name.trim().split('-').collect();
    matches!(parts[..], [d, m, y]
        if (1..=2).contains(&d.len()) && d.chars().all(|c| c.is_ascii_digit())
        && m.len() == 3 && m.chars().all(|c| c.is_ascii_alphabetic())
        && matches!(y.len(), 2 | 4) && y.chars().all(|c| c.is_ascii_digit()))
}

#[cfg(test)]
mod version_stamp_tests {
    use super::*;

    #[test]
    fn a_date_named_master_is_a_version_stamp_and_real_names_are_not() {
        for yes in ["10-Nov-10", "07-May-25", "13-Mar-24", "7-Jan-2025"] {
            assert!(is_version_stamp(yes), "{yes}");
        }
        for no in ["XR2 Front", "R750-Front", "DD140 Front", "C9350-48P Front", "Cisco-Nexus-9000", "2x10Gb SFP+ NDC", "10-Nov", "10-Nov-10-1", "Ab-Nov-10"] {
            assert!(!is_version_stamp(no), "{no}");
        }
    }
}
