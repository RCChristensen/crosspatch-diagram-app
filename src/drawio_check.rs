// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! A check that every draw.io file Crosspatch writes meets what draw.io needs: it is well-formed XML
//! with an `mxfile` > `diagram` > `mxGraphModel` > `root` structure, cells `0` and `1` in place, unique ids,
//! every parent / source / target pointing at a real cell, proper geometry on every shape and line,
//! valid styles and embedded pictures, and it opens again here with the same shapes and lines.
//! It re-reads the saved file, so it checks what is actually on disk.

use base64::Engine;
use std::collections::{HashMap, HashSet};
use std::path::Path;

fn number(v: Option<&str>) -> Option<f32> {
    v.and_then(|t| t.trim().parse::<f32>().ok()).filter(|n| n.is_finite())
}

/// The problems found in a draw.io file (empty means it meets the requirements).
pub fn validate(path: &Path) -> Vec<String> {
    let mut problems: Vec<String> = Vec::new();
    let Ok(text) = std::fs::read_to_string(path) else {
        return vec!["the file can't be read back".into()];
    };
    problems.extend(validate_text(&text));
    // It must open again here with the same shapes and lines.
    if problems.is_empty() {
        match (crate::drawio::read_text(&text), counts(&text)) {
            (Ok(doc), Some((vertices, edges, diagrams))) => {
                let shapes: usize = doc.pages.iter().map(|p| p.shapes.len()).sum();
                let lines: usize = doc.pages.iter().map(|p| p.connectors.len()).sum();
                if doc.pages.len() != diagrams {
                    problems.push(format!("reading it back gives {} pages, not {diagrams}", doc.pages.len()));
                }
                if shapes != vertices {
                    problems.push(format!("reading it back gives {shapes} shapes, not {vertices}"));
                }
                if lines != edges {
                    problems.push(format!("reading it back gives {lines} lines, not {edges}"));
                }
            }
            (Err(e), _) => problems.push(format!("it doesn't open again here: {e}")),
            _ => {}
        }
    }
    problems
}

/// (shapes, lines, pages) the file says it holds; edge labels are not shapes.
fn counts(text: &str) -> Option<(usize, usize, usize)> {
    let d = roxmltree::Document::parse(text).ok()?;
    let cells = d.descendants().filter(|n| n.tag_name().name() == "mxCell");
    let (mut v, mut e) = (0, 0);
    for c in cells {
        if c.attribute("edge") == Some("1") {
            e += 1;
        } else if c.attribute("vertex") == Some("1") && !c.attribute("style").unwrap_or("").contains("edgeLabel") {
            v += 1;
        }
    }
    Some((v, e, d.descendants().filter(|n| n.tag_name().name() == "diagram").count()))
}

pub fn validate_text(text: &str) -> Vec<String> {
    let mut problems: Vec<String> = Vec::new();
    let doc = match roxmltree::Document::parse(text) {
        Ok(d) => d,
        Err(e) => return vec![format!("not well-formed XML: {e}")],
    };
    let root = doc.root_element();
    if root.tag_name().name() != "mxfile" {
        problems.push(format!("the top element is <{}>, not <mxfile>", root.tag_name().name()));
        return problems;
    }
    let diagrams: Vec<_> = root.children().filter(|n| n.tag_name().name() == "diagram").collect();
    if diagrams.is_empty() {
        problems.push("the file has no diagrams".into());
    }
    let mut diagram_ids: HashSet<&str> = HashSet::new();
    for dg in &diagrams {
        let name = dg.attribute("name").unwrap_or("?");
        let pn = format!("diagram \"{name}\"");
        match dg.attribute("id") {
            Some(id) if !id.is_empty() && diagram_ids.insert(id) => {}
            _ => problems.push(format!("{pn}: the id is missing or used twice")),
        }
        let Some(model) = dg.children().find(|n| n.tag_name().name() == "mxGraphModel") else {
            problems.push(format!("{pn}: there is no mxGraphModel (compressed or empty diagram)"));
            continue;
        };
        for k in ["pageWidth", "pageHeight"] {
            if number(model.attribute(k)).is_none_or(|n| n <= 0.0) {
                problems.push(format!("{pn}: {k} isn't a positive number"));
            }
        }
        let Some(graph) = model.children().find(|n| n.tag_name().name() == "root") else {
            problems.push(format!("{pn}: there is no <root>"));
            continue;
        };
        // Every cell, whether directly under root or inside an <object>.
        let mut cells: Vec<(roxmltree::Node, Option<roxmltree::Node>)> = Vec::new();
        for n in graph.children().filter(|n| n.is_element()) {
            match n.tag_name().name() {
                "mxCell" => cells.push((n, None)),
                "object" | "UserObject" => match n.children().find(|c| c.tag_name().name() == "mxCell") {
                    Some(inner) => cells.push((inner, Some(n))),
                    None => problems.push(format!("{pn}: an <object> has no cell inside")),
                },
                other => problems.push(format!("{pn}: unexpected <{other}> in root")),
            }
        }
        let id_of = |c: &(roxmltree::Node, Option<roxmltree::Node>)| c.1.unwrap_or(c.0).attribute("id").unwrap_or("").to_string();
        let mut ids: HashMap<String, usize> = HashMap::new();
        for (i, c) in cells.iter().enumerate() {
            let id = id_of(c);
            if id.is_empty() {
                problems.push(format!("{pn}: a cell has no id"));
            } else if ids.insert(id.clone(), i).is_some() {
                problems.push(format!("{pn}: the id \"{id}\" is used twice"));
            }
            if let Some(o) = c.1
                && o.attribute("label").is_none() {
                    problems.push(format!("{pn}: \"{id}\" has properties but no label"));
                }
        }
        match ids.get("0").map(|i| cells[*i].0) {
            Some(z) if z.attribute("parent").is_none() => {}
            Some(_) => problems.push(format!("{pn}: cell 0 must have no parent")),
            None => problems.push(format!("{pn}: cell 0 is missing")),
        }
        match ids.get("1").map(|i| cells[*i].0) {
            Some(one) if one.attribute("parent") == Some("0") => {}
            Some(_) => problems.push(format!("{pn}: cell 1 must sit in cell 0")),
            None => problems.push(format!("{pn}: cell 1 (the default layer) is missing")),
        }
        for c in &cells {
            let (cell, id) = (c.0, id_of(c));
            let is_vertex = cell.attribute("vertex") == Some("1");
            let is_edge = cell.attribute("edge") == Some("1");
            if is_vertex && is_edge {
                problems.push(format!("{pn}: \"{id}\" is both a shape and a line"));
            }
            if id != "0" {
                match cell.attribute("parent") {
                    Some(p) if ids.contains_key(p) => {}
                    Some(p) => problems.push(format!("{pn}: \"{id}\" sits in \"{p}\", which doesn't exist")),
                    None => problems.push(format!("{pn}: \"{id}\" has no parent")),
                }
            }
            let style = cell.attribute("style").unwrap_or("");
            if style.contains('\n') || style.contains("\"") {
                problems.push(format!("{pn}: the style of \"{id}\" has a line break or quote in it"));
            }
            for tok in style.split(';').filter(|t| !t.is_empty()) {
                if tok.trim().is_empty() || tok.starts_with('=') {
                    problems.push(format!("{pn}: the style of \"{id}\" has an empty part"));
                }
                if let Some(data) = tok.strip_prefix("image=data:image/") {
                    match data.split_once(',') {
                        Some((meta, b64)) => {
                            match base64::engine::general_purpose::STANDARD.decode(b64.trim_end_matches('=')).or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(b64.trim_end_matches('='))) {
                                Ok(bytes) if meta.starts_with("svg") => {
                                    if roxmltree::Document::parse(&String::from_utf8_lossy(&bytes)).is_err() {
                                        problems.push(format!("{pn}: the picture in \"{id}\" isn't valid SVG"));
                                    }
                                }
                                Ok(_) => {}
                                Err(_) => problems.push(format!("{pn}: the picture in \"{id}\" isn't valid base64")),
                            }
                        }
                        None => problems.push(format!("{pn}: the picture address in \"{id}\" has no data")),
                    }
                }
            }
            let geometry = cell.children().find(|n| n.tag_name().name() == "mxGeometry");
            if is_vertex {
                let relative = geometry.is_some_and(|g| g.attribute("relative") == Some("1"));
                match geometry {
                    None => problems.push(format!("{pn}: the shape \"{id}\" has no geometry")),
                    Some(g) if g.attribute("as") != Some("geometry") => problems.push(format!("{pn}: the geometry of \"{id}\" isn't marked as=\"geometry\"")),
                    Some(g) if !relative => {
                        let ok = ["x", "y"].iter().all(|k| number(g.attribute(*k)).is_some()) && ["width", "height"].iter().all(|k| number(g.attribute(*k)).is_some_and(|n| n > 0.0));
                        if !ok {
                            problems.push(format!("{pn}: the shape \"{id}\" has a missing or non-positive position or size"));
                        }
                    }
                    Some(g) => {
                        if g.attribute("x").is_some_and(|v| number(Some(v)).is_none()) {
                            problems.push(format!("{pn}: the label \"{id}\" has a bad position"));
                        }
                    }
                }
            }
            if is_edge {
                match geometry {
                    Some(g) if g.attribute("relative") == Some("1") && g.attribute("as") == Some("geometry") => {
                        for p in g.descendants().filter(|n| n.tag_name().name() == "mxPoint") {
                            if p.attribute("as") != Some("offset") && (number(p.attribute("x")).is_none() || number(p.attribute("y")).is_none()) {
                                problems.push(format!("{pn}: a point on the line \"{id}\" isn't a number"));
                            }
                        }
                    }
                    _ => problems.push(format!("{pn}: the line \"{id}\" needs <mxGeometry relative=\"1\" as=\"geometry\">")),
                }
                for k in ["source", "target"] {
                    if let Some(t) = cell.attribute(k) {
                        match ids.get(t).map(|i| cells[*i].0) {
                            Some(tc) if tc.attribute("vertex") == Some("1") => {}
                            Some(_) => problems.push(format!("{pn}: the line \"{id}\" {k}s \"{t}\", which isn't a shape")),
                            None => problems.push(format!("{pn}: the line \"{id}\" {k}s \"{t}\", which doesn't exist")),
                        }
                    }
                }
                if cell.attribute("source").is_none() && !geometry.is_some_and(|g| g.children().any(|p| p.attribute("as") == Some("sourcePoint"))) {
                    problems.push(format!("{pn}: the line \"{id}\" has neither a source shape nor a source point"));
                }
                if cell.attribute("target").is_none() && !geometry.is_some_and(|g| g.children().any(|p| p.attribute("as") == Some("targetPoint"))) {
                    problems.push(format!("{pn}: the line \"{id}\" has neither a target shape nor a target point"));
                }
            }
        }
        // Page links point at a diagram that exists.
        for c in &cells {
            if let Some(l) = c.1.and_then(|o| o.attribute("link")).and_then(|l| l.strip_prefix("data:page/id,"))
                && !diagrams.iter().any(|d| d.attribute("id") == Some(l)) {
                    problems.push(format!("{pn}: \"{}\" links to a page \"{l}\" that isn't in the file", id_of(c)));
                }
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "<mxfile><diagram id=\"d\" name=\"P\"><mxGraphModel pageWidth=\"800\" pageHeight=\"600\"><root><mxCell id=\"0\"/><mxCell id=\"1\" parent=\"0\"/><mxCell id=\"a\" value=\"x\" style=\"rounded=1;\" vertex=\"1\" parent=\"1\"><mxGeometry x=\"1\" y=\"2\" width=\"10\" height=\"10\" as=\"geometry\"/></mxCell></root></mxGraphModel></diagram></mxfile>";

    #[test]
    fn a_good_file_passes_and_each_kind_of_mistake_is_named() {
        assert_eq!(validate_text(GOOD), Vec::<String>::new());
        let bad = |from: &str, to: &str| validate_text(&GOOD.replace(from, to));
        assert!(bad("<mxCell id=\"0\"/>", "").iter().any(|p| p.contains("cell 0 is missing")));
        assert!(bad("id=\"1\" parent=\"0\"", "id=\"1\" parent=\"9\"").iter().any(|p| p.contains("doesn't exist")));
        assert!(bad("id=\"a\"", "id=\"1\"").iter().any(|p| p.contains("used twice")));
        assert!(bad("width=\"10\"", "width=\"0\"").iter().any(|p| p.contains("non-positive")));
        assert!(bad(" as=\"geometry\"/>", "/>").iter().any(|p| p.contains("geometry")));
        assert!(bad("parent=\"1\"><mxGeometry", "parent=\"zzz\"><mxGeometry").iter().any(|p| p.contains("zzz")));
        assert!(bad("pageWidth=\"800\"", "pageWidth=\"x\"").iter().any(|p| p.contains("pageWidth")));
        assert!(bad("<mxGraphModel", "<mxGraphMod").iter().any(|p| p.contains("not well-formed")));
        assert!(validate_text("<svg/>").iter().any(|p| p.contains("not <mxfile>")));
        assert!(validate_text("<mxfile></mxfile>").iter().any(|p| p.contains("no diagrams")));
        assert!(validate_text("<mxfile><diagram id=\"d\" name=\"x\">eJzLSM3JyQcABiwCFQ==</diagram></mxfile>").iter().any(|p| p.contains("no mxGraphModel")));
        // A line to a shape that isn't there, and one with no ends at all.
        let line = GOOD.replace("</root>", "<mxCell id=\"e\" style=\"html=1;\" edge=\"1\" parent=\"1\" source=\"nope\" target=\"a\"><mxGeometry relative=\"1\" as=\"geometry\"/></mxCell></root>");
        assert!(validate_text(&line).iter().any(|p| p.contains("nope")));
        let open = GOOD.replace("</root>", "<mxCell id=\"e\" style=\"html=1;\" edge=\"1\" parent=\"1\"><mxGeometry relative=\"1\" as=\"geometry\"/></mxCell></root>");
        assert!(validate_text(&open).iter().any(|p| p.contains("source")));
        // A broken embedded picture.
        let pic = GOOD.replace("rounded=1;", "image=data:image/svg+xml,AAAA;");
        assert!(validate_text(&pic).iter().any(|p| p.contains("SVG") || p.contains("base64")));
    }
}
