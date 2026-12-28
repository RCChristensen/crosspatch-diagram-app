// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The file's shapes as plain cells, rows and sections.

use super::*;

#[derive(Clone, Default, Debug)]
pub(super) struct Cell {
    pub(super) v: String,
    pub(super) f: String,
}

#[derive(Clone, Default, Debug)]
pub(super) struct Row {
    pub(super) t: String,
    pub(super) ix: u32,
    pub(super) n: String,
    pub(super) del: bool,
    pub(super) cells: HashMap<String, Cell>,
}

#[derive(Clone, Default, Debug)]
pub(super) struct Sec {
    pub(super) n: String,
    pub(super) ix: u32,
    pub(super) del: bool,
    pub(super) cells: HashMap<String, Cell>,
    pub(super) rows: Vec<Row>,
}

#[derive(Clone, Default, Debug)]
pub(super) struct Raw {
    pub(super) id: u32,
    pub(super) typ: String,
    pub(super) master: Option<u32>,
    pub(super) master_shape: Option<u32>,
    pub(super) styles: [Option<u32>; 3],
    pub(super) cells: HashMap<String, Cell>,
    pub(super) sections: Vec<Sec>,
    pub(super) text: Option<String>,
    pub(super) children: Option<Vec<Raw>>,
    /// Resolved part path of an embedded picture.
    pub(super) picture: Option<String>,
    pub(super) del: bool,
}

pub(super) fn parse_cells(n: roxmltree::Node) -> HashMap<String, Cell> {
    n.children()
        .filter(|c| c.tag_name().name() == "Cell")
        .filter_map(|c| {
            Some((c.attribute("N")?.to_string(), Cell { v: c.attribute("V").unwrap_or("").to_string(), f: c.attribute("F").unwrap_or("").to_string() }))
        })
        .collect()
}

pub(super) fn parse_section(n: roxmltree::Node) -> Sec {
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
pub(super) const MAX_SHAPE_DEPTH: u32 = 64;

pub(super) fn parse_shape(n: roxmltree::Node, rel_map: &HashMap<String, (String, String)>, depth: u32) -> Raw {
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
    pub(super) fn levels(r: &Raw) -> u32 {
        1 + r.children.iter().flatten().map(levels).max().unwrap_or(0)
    }
    levels(&parse_shape(n, &HashMap::new(), 0))
}

/// Cells that hold a position, a size, an angle or a line width: these are held to `limits::MAX_COORD`.
pub(super) fn is_geometry_cell(name: &str) -> bool {
    matches!(
        name,
        "PinX" | "PinY" | "Width" | "Height" | "Angle" | "LocPinX" | "LocPinY" | "BeginX" | "BeginY" | "EndX" | "EndY" | "LineWeight" | "TxtPinX" | "TxtPinY" | "TxtWidth" | "TxtHeight" | "TxtLocPinX" | "TxtLocPinY" | "TxtAngle" | "ShapeShdwOffsetX" | "ShapeShdwOffsetY"
    )
}

pub(super) fn find_in_tree(shapes: &[Raw], id: u32) -> Option<&Raw> {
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
