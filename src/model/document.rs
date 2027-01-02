// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The whole drawing: its pages, pictures, document properties and named styles.

use super::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub pages: Vec<Page>,
    pub next_id: u64,
    /// Embedded pictures (base64 file bytes) used by shapes.
    #[serde(default)]
    pub images: std::collections::BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_link: Option<DataLink>,
    /// Looks saved under a name (Home > Shape Styles > Named Styles).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub named_styles: Vec<NamedStyle>,
    /// How the {bates} field numbers the pages (Insert > Header & Footer).
    #[serde(default, skip_serializing_if = "crate::fields::Bates::is_default")]
    pub bates: crate::fields::Bates,
    /// Title, author, company, keywords and description (File > Properties); kept in the .vsdx where Windows and the Finder show them.
    #[serde(default, skip_serializing_if = "DocInfo::is_empty")]
    pub info: DocInfo,
    /// Also write glow, soft edges, reflection and bevel as Visio's own effect cells in a saved .vsdx (File > Export). Off unless chosen: those cell names are written
    /// from the Visio ShapeSheet reference and have not been checked in desktop Visio. The effects come back in Crosspatch either way (they are kept in a hidden row).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub visio_effect_cells: bool,
    /// Names (as the network checks know a device) that the person said are *different* devices on different pages, though they share a name: each page's drawing of
    /// it is then its own device, so a trace does not cross from one to the other. Saved in the .diagram file.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub apart: std::collections::BTreeSet<String>,
}

impl Document {
    /// The embedded pictures that some shape uses. A picture stays in the file's list after its shape is deleted, and that leftover is not part of the drawing.
    fn pictures_in_use(&self) -> std::collections::BTreeMap<&String, &String> {
        let used: std::collections::HashSet<&String> = self.pages.iter().flat_map(|p| p.shapes.iter()).flat_map(|s| s.images.iter().map(|i| &i.key)).collect();
        self.images.iter().filter(|(k, _)| used.contains(k)).collect()
    }

    /// Is this the same drawing as `other`? Everything that is saved or shown counts, except the number the next new shape will be given (adding a shape and
    /// deleting it again moves that number on) and pictures no shape uses any more (a picture stays in the list after its shape is deleted). (Every field is named, so adding one to `Document` stops this compiling
    /// until it is decided whether it counts.)
    pub fn same_drawing_as(&self, other: &Document) -> bool {
        let Document { pages, next_id: _, images, data_link, named_styles, bates, info, visio_effect_cells, apart } = self;
        let Document { pages: pages2, next_id: _, images: images2, data_link: data_link2, named_styles: named_styles2, bates: bates2, info: info2, visio_effect_cells: effects2, apart: apart2 } = other;
        pages.len() == pages2.len() && pages.iter().zip(pages2).all(|(a, b)| a == b || same_page_to_the_eye(a, b)) && (images == images2 || self.pictures_in_use() == other.pictures_in_use()) && data_link == data_link2 && named_styles == named_styles2 && bates == bates2 && info == info2 && visio_effect_cells == effects2 && apart == apart2
    }
}

/// Two pages that differ only by rounding, such as a shape dragged away and dragged back, which comes back a hair off (168.00002 for 168): every number is
/// compared to a thousandth of a point, far less than can be seen. Only looked at when the exact comparison says they differ.
fn same_page_to_the_eye(a: &Page, b: &Page) -> bool {
    fn rounded(v: serde_json::Value) -> serde_json::Value {
        use serde_json::Value;
        match v {
            Value::Number(n) if n.is_f64() => n.as_f64().and_then(|f| serde_json::Number::from_f64((f * 1000.0).round() / 1000.0)).map(Value::Number).unwrap_or(Value::Null),
            Value::Array(items) => Value::Array(items.into_iter().map(rounded).collect()),
            Value::Object(map) => Value::Object(map.into_iter().map(|(k, v)| (k, rounded(v))).collect()),
            other => other,
        }
    }
    // A shape or line added or taken away is a difference whatever the rounding.
    if a.shapes.len() != b.shapes.len() || a.connectors.len() != b.connectors.len() {
        return false;
    }
    match (serde_json::to_value(a), serde_json::to_value(b)) {
        (Ok(x), Ok(y)) => rounded(x) == rounded(y),
        _ => false,
    }
}

/// The document properties a file carries.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DocInfo {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub company: String,
    #[serde(default)]
    pub keywords: String,
    #[serde(default)]
    pub description: String,
    /// Review > Protect > Mark as Final: edits are not kept until it is turned off again. A guard against accidental changes, with no password (anyone can turn it off).
    #[serde(default)]
    pub marked_final: bool,
}

impl DocInfo {
    pub fn is_empty(&self) -> bool {
        *self == DocInfo::default()
    }

    /// Longest any one property is kept.
    pub const MAX_CHARS: usize = 500;

    /// The properties with control characters taken out and each cut to a sensible length.
    pub fn cleaned(&self) -> DocInfo {
        let c = |s: &str| s.chars().filter(|ch| !ch.is_control() || *ch == '\n').take(Self::MAX_CHARS).collect::<String>().trim().to_string();
        DocInfo { title: c(&self.title), author: c(&self.author), company: c(&self.company), keywords: c(&self.keywords), description: c(&self.description), marked_final: self.marked_final }
    }
}

/// A look (fill, line, text) kept under a name, so one click applies it and one change restyles everything that uses it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NamedStyle {
    pub name: String,
    pub style: Style,
}

impl Document {
    /// Take out the pictures no shape uses any more (a picture that was deleted from the page stays in the table so that Undo can bring it back). Done on
    /// the copy that is written to a file, so a saved drawing never carries a picture the person removed. Returns how many were taken out.
    pub fn prune_unused_images(&mut self) -> usize {
        let used: std::collections::HashSet<&String> = self.pages.iter().flat_map(|p| p.shapes.iter()).flat_map(|s| s.images.iter().map(|i| &i.key)).collect();
        let gone: Vec<String> = self.images.keys().filter(|k| !used.contains(k)).cloned().collect();
        for k in &gone {
            self.images.remove(k);
        }
        gone.len()
    }

    pub fn blank() -> Self {
        Document {
            pages: vec![Page::new("Page-1".into())],
            next_id: 1,
            images: Default::default(),
            data_link: None,
            named_styles: Vec::new(),
            bates: Default::default(),
            info: Default::default(),
            visio_effect_cells: false,
            apart: Default::default(),
        }
    }

    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// A small starter flowchart so the canvas isn't empty on first launch.
    pub fn sample() -> Self {
        let mut d = Document::blank();
        let add = |d: &mut Document, kind: ShapeKind, x: f32, y: f32, text: &str| -> u64 {
            let id = d.alloc_id();
            let mut s = Shape::new(id, kind, pos2(x, y));
            s.text = text.into();
            d.pages[0].shapes.push(s);
            id
        };
        let start = add(&mut d, ShapeKind::Terminator, 216.0, 144.0, "Start");
        let req = add(&mut d, ShapeKind::Process, 216.0, 264.0, "Receive request");
        let ok = add(&mut d, ShapeKind::Decision, 216.0, 396.0, "Approved?");
        let done = add(&mut d, ShapeKind::Process, 216.0, 540.0, "Fulfills order");
        let end = add(&mut d, ShapeKind::Terminator, 216.0, 660.0, "End");
        let rev = add(&mut d, ShapeKind::Document, 456.0, 396.0, "Send revision");
        let db = add(&mut d, ShapeKind::Database, 456.0, 540.0, "Orders");
        let note = add(&mut d, ShapeKind::Note, 720.0, 168.0, "Drag shapes from\nthe left panel\nonto the page");
        let _ = note;
        // A tiny org chart to the right.
        let boss = add(&mut d, ShapeKind::Position, 816.0, 360.0, "Alex Morgan\nManager");
        let a = add(&mut d, ShapeKind::Position, 720.0, 492.0, "Sam Lee\nLead");
        let b = add(&mut d, ShapeKind::Position, 912.0, 492.0, "Jo Park\nAnalyst");
        for id in [boss, a, b] {
            if let Some(s) = d.pages[0].shape_mut(id) {
                s.size = vec2(156.0, 60.0);
                s.style.fill = Color32::from_rgb(0xED, 0x7D, 0x31);
                s.style.line = Color32::from_rgb(0xAE, 0x5A, 0x21);
            }
        }
        let link = |d: &mut Document, f: u64, fi: usize, t: u64, ti: usize, text: &str| {
            let id = d.alloc_id();
            let mut c = Connector::new(
                id,
                End::Point { shape: f, idx: fi },
                End::Point { shape: t, idx: ti },
                Routing::RightAngle,
            );
            c.text = text.into();
            d.pages[0].connectors.push(c);
        };
        link(&mut d, start, 2, req, 0, "");
        link(&mut d, req, 2, ok, 0, "");
        link(&mut d, ok, 2, done, 0, "Yes");
        link(&mut d, ok, 1, rev, 3, "No");
        link(&mut d, rev, 0, req, 1, "");
        link(&mut d, done, 2, end, 0, "");
        link(&mut d, done, 1, db, 3, "");
        link(&mut d, boss, 2, a, 0, "");
        link(&mut d, boss, 2, b, 0, "");
        for c in d.pages[0].connectors.iter_mut().rev().take(2) {
            c.end_arrow = ArrowHead::None;
            c.style.line = Color32::from_gray(110);
        }
        d
    }
}
