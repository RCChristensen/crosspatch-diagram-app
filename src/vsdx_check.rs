// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! A self-check run on every saved .vsdx: re-opens the file and tests it against the rules
//! Visio for the web enforces (learned by comparing with files real Visio wrote).
//! It can't prove Visio will accept a file, but it catches every mistake we know Visio rejects.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;

fn text(z: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Result<String, String> {
    let mut s = String::new();
    z.by_name(name).map_err(|_| format!("the part {name} is missing"))?.read_to_string(&mut s).map_err(|e| format!("{name}: {e}"))?;
    Ok(s)
}

/// Resolve a relationship target ("pages/page1.xml", "/visio/pages/page1.xml") against its source part's folder.
fn resolve(base_dir: &str, target: &str) -> String {
    if let Some(t) = target.strip_prefix('/') {
        return t.to_string();
    }
    let mut parts: Vec<&str> = base_dir.split('/').filter(|p| !p.is_empty()).collect();
    for seg in target.split('/') {
        match seg {
            ".." => {
                parts.pop();
            }
            "." | "" => {}
            s => parts.push(s),
        }
    }
    parts.join("/")
}

/// Everything wrong with a saved Visio file; empty means it follows all the rules we know.
pub fn validate(path: &Path) -> Vec<String> {
    let mut problems: Vec<String> = Vec::new();
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) => return vec![format!("couldn't re-open the file: {e}")],
    };
    let mut z = match zip::ZipArchive::new(file) {
        Ok(z) => z,
        Err(e) => return vec![format!("not a valid package: {e}")],
    };
    let names: Vec<String> = (0..z.len()).filter_map(|i| z.by_index(i).ok().and_then(|e| e.name().ok().map(|n| n.to_string()))).collect();
    if names.first().map(String::as_str) != Some("[Content_Types].xml") {
        problems.push("the content-types part must come first in the package".into());
    }
    let have: HashSet<&str> = names.iter().map(String::as_str).collect();

    // Every XML part is well-formed.
    let mut parsed: HashMap<String, String> = HashMap::new();
    for n in names.iter().filter(|n| n.ends_with(".xml") || n.ends_with(".rels")) {
        match text(&mut z, n) {
            Ok(t) => {
                if let Err(e) = roxmltree::Document::parse(&t) {
                    problems.push(format!("{n} is not valid XML: {e}"));
                }
                parsed.insert(n.clone(), t);
            }
            Err(e) => problems.push(e),
        }
    }

    // Content types cover every part; relationships point at parts that exist.
    if let Some(ct) = parsed.get("[Content_Types].xml").and_then(|t| roxmltree::Document::parse(t).ok()) {
        let defaults: HashSet<String> = ct.descendants().filter(|n| n.tag_name().name() == "Default").filter_map(|n| n.attribute("Extension")).map(|s| s.to_lowercase()).collect();
        let overrides: HashSet<String> = ct.descendants().filter(|n| n.tag_name().name() == "Override").filter_map(|n| n.attribute("PartName")).map(|s| s.trim_start_matches('/').to_string()).collect();
        for o in &overrides {
            if !have.contains(o.as_str()) {
                problems.push(format!("the content types list {o}, which isn't in the package"));
            }
        }
        for n in names.iter().filter(|n| *n != "[Content_Types].xml" && !n.ends_with('/')) {
            let ext = n.rsplit('.').next().unwrap_or("").to_lowercase();
            if !overrides.contains(n.as_str()) && !defaults.contains(&ext) {
                problems.push(format!("{n} has no content type"));
            }
        }
    }
    for (rels, t) in parsed.iter().filter(|(n, _)| n.ends_with(".rels")) {
        let source_dir = rels.rsplit_once("_rels/").map(|x| x.0).unwrap_or("");
        let Ok(doc) = roxmltree::Document::parse(t) else { continue };
        for r in doc.descendants().filter(|n| n.tag_name().name() == "Relationship") {
            if r.attribute("TargetMode") == Some("External") {
                continue;
            }
            if let Some(target) = r.attribute("Target") {
                let full = resolve(source_dir, target);
                if !have.contains(full.as_str()) {
                    problems.push(format!("{rels} points at {full}, which is missing"));
                }
            }
        }
    }

    // Document part layout.
    match parsed.get("visio/document.xml").map(|d| (d, roxmltree::Document::parse(d))) {
        Some((d, Ok(dx))) => {
            let top: Vec<&str> = dx.root_element().children().filter(|c| c.is_element()).map(|c| c.tag_name().name()).collect();
            if top != ["DocumentSettings", "Colors", "FaceNames", "StyleSheets", "DocumentSheet"] {
                problems.push(format!("document.xml has the wrong layout: {top:?}"));
            }
            if !d.contains("NameU='Calibri'") && !d.contains("NameU=\"Calibri\"") {
                problems.push("the font Calibri isn't declared in document.xml".into());
            }
            if d.contains("{DOC_GUID}") {
                problems.push("the document id placeholder was never filled in".into());
            }
            match dx.descendants().find(|n| n.tag_name().name() == "StyleSheet" && n.attribute("ID") == Some("0")) {
                Some(s0) if s0.children().filter(|c| c.tag_name().name() == "Cell").count() > 200 => {}
                _ => problems.push("style 0 is missing or incomplete".into()),
            }
        }
        Some(_) => {}
        None => problems.push("visio/document.xml is missing".into()),
    }

    // Names of the drawing's pages, for checking page hyperlinks.
    let page_names: HashSet<String> = parsed
        .get("visio/pages/pages.xml")
        .and_then(|t| roxmltree::Document::parse(t).ok())
        .map(|d| d.descendants().filter(|n| n.tag_name().name() == "Page").filter_map(|n| n.attribute("Name").map(str::to_string)).collect())
        .unwrap_or_default();

    // A page's background must be a page that is marked as a background.
    if let Some(pd) = parsed.get("visio/pages/pages.xml").and_then(|t| roxmltree::Document::parse(t).ok()) {
        let pages: Vec<_> = pd.descendants().filter(|n| n.tag_name().name() == "Page").collect();
        for pg in &pages {
            if let Some(b) = pg.attribute("BackPage") {
                let ok = pages.iter().any(|o| o.attribute("ID") == Some(b) && o.attribute("Background") == Some("1")) && pg.attribute("Background") != Some("1");
                if !ok {
                    problems.push(format!("page \"{}\" names a background page ({b}) that isn't one", pg.attribute("Name").unwrap_or("?")));
                }
            }
        }
    }

    // Pages.
    let mut page_parts: Vec<&String> = parsed.keys().filter(|n| n.starts_with("visio/pages/page") && n.ends_with(".xml")).collect();
    page_parts.sort();
    if page_parts.is_empty() {
        problems.push("the drawing has no pages".into());
    }
    for pn in page_parts {
        let Ok(px) = roxmltree::Document::parse(&parsed[pn]) else { continue };
        let mut ids: HashSet<String> = HashSet::new();
        let mut shape_names: HashSet<String> = HashSet::new();
        for sh in px.descendants().filter(|n| n.tag_name().name() == "Shape") {
            let id = sh.attribute("ID").unwrap_or("").to_string();
            if !ids.insert(id.clone()) {
                problems.push(format!("{pn}: shape id {id} is used twice"));
            }
            if let Some(nu) = sh.attribute("NameU")
                && !shape_names.insert(nu.to_string()) {
                    problems.push(format!("{pn}: shape name {nu} is used twice"));
                }
            let mut seen_other = false;
            for c in sh.children().filter(|c| c.is_element()) {
                if c.tag_name().name() == "Cell" {
                    if seen_other {
                        problems.push(format!("{pn}: shape {id} has cell {:?} after a section", c.attribute("N")));
                    }
                } else {
                    seen_other = true;
                }
            }
        }
        for row in px.descendants().filter(|n| n.tag_name().name() == "Row") {
            let section = row.parent().and_then(|p| p.attribute("N")).unwrap_or("");
            let cells: Vec<&str> = row.children().filter(|c| c.tag_name().name() == "Cell").filter_map(|c| c.attribute("N")).collect();
            match section {
                "Connection" => {
                    if row.attribute("T") != Some("Connection") || !cells.contains(&"AutoGen") || !cells.contains(&"Prompt") {
                        problems.push(format!("{pn}: a Connection row is incomplete"));
                    }
                }
                "Property" if cells.len() != 11 => problems.push(format!("{pn}: a shape-data row has {} cells instead of 11", cells.len())),
                "Hyperlink" if cells.len() != 9 || !cells.contains(&"SubAddress") => problems.push(format!("{pn}: a hyperlink row has {} cells instead of 9", cells.len())),
                "User" if !cells.contains(&"Prompt") => problems.push(format!("{pn}: a User row has no Prompt cell")),
                _ => {}
            }
        }
        for g in px.descendants().filter(|n| n.tag_name().name() == "Section" && n.attribute("N") == Some("Geometry")) {
            let head: Vec<&str> = g.children().filter(|c| c.tag_name().name() == "Cell").filter_map(|c| c.attribute("N")).collect();
            if head != ["NoFill", "NoLine", "NoShow", "NoSnap", "NoQuickDrag"] {
                problems.push(format!("{pn}: a Geometry section starts with {head:?}"));
            }
        }
        for c in px.descendants().filter(|n| n.tag_name().name() == "Cell") {
            match c.attribute("V") {
                None => problems.push(format!("{pn}: cell {:?} has no value", c.attribute("N"))),
                Some(v) if matches!(v.to_ascii_lowercase().as_str(), "nan" | "inf" | "-inf") => problems.push(format!("{pn}: cell {:?} holds {v}", c.attribute("N"))),
                _ => {}
            }
        }
        for row in px.descendants().filter(|n| n.tag_name().name() == "Row" && n.parent().and_then(|p| p.attribute("N")) == Some("Hyperlink")) {
            let cell = |name: &str| row.children().find(|c| c.attribute("N") == Some(name)).and_then(|c| c.attribute("V")).unwrap_or("");
            if cell("Address").is_empty() && !cell("SubAddress").is_empty() && !page_names.contains(cell("SubAddress")) {
                problems.push(format!("{pn}: a hyperlink goes to the page {:?}, which doesn't exist", cell("SubAddress")));
            }
        }
        for c in px.descendants().filter(|n| n.tag_name().name() == "Connect") {
            for k in ["FromSheet", "ToSheet"] {
                if let Some(id) = c.attribute(k)
                    && !ids.contains(id) {
                        problems.push(format!("{pn}: a connection refers to shape {id}, which doesn't exist"));
                    }
            }
        }
    }
    problems.sort();
    problems.dedup();
    problems
}
