// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Entity-relationship diagram from a database: Data > Generate View > ERD from a database file. Each table of a SQLite file becomes a box that lists its
//! columns, and each foreign key (`REFERENCES other_table`) becomes a line with a crow's foot at the table that holds the key and two bars at the
//! table it points to. The file is only read, with the same reader as Link Data (size-limited, no SQL is run).

use crate::app::*;
use crate::model::*;
use eframe::egui::{Color32, pos2, vec2};

/// Most tables drawn; a database with more is cut off and the status line says so.
pub const MAX_TABLES: usize = 150;
/// Most columns listed in a table's box; the rest are counted.
const MAX_COLUMNS: usize = 14;

const BOX_W: f32 = 200.0;
const LINE_H: f32 = 15.0;
const GAP: f32 = 60.0;

/// One table: its name, its columns, and the tables its foreign keys point to.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub name: String,
    pub columns: Vec<String>,
    pub references: Vec<String>,
}

/// The table names after each `REFERENCES` in a CREATE statement (quotes and brackets removed, no repeats).
pub fn references_in(sql: &str) -> Vec<String> {
    let upper = sql.to_ascii_uppercase();
    let mut out: Vec<String> = Vec::new();
    let mut from = 0;
    while let Some(at) = upper[from..].find("REFERENCES") {
        let start = from + at + "REFERENCES".len();
        from = start;
        let rest = sql[start..].trim_start();
        let rest = rest.trim_start_matches(['"', '\'', '`', '[']);
        let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$').collect();
        if !name.is_empty() && !out.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
            out.push(name);
        }
    }
    out
}

/// A page with a box per table and a line per foreign key. Tables are laid out in a grid, the most-referenced first.
pub fn erd_page(tables: &[Table], doc: &mut Document, name: &str) -> Page {
    let mut page = Page::new(name.to_string());
    let mut order: Vec<usize> = (0..tables.len().min(MAX_TABLES)).collect();
    let refs_to = |t: &Table| tables.iter().filter(|o| o.references.iter().any(|r| r.eq_ignore_ascii_case(&t.name))).count();
    order.sort_by_key(|i| std::cmp::Reverse(refs_to(&tables[*i])));
    let cols = (order.len() as f32).sqrt().ceil().max(1.0) as usize;
    let mut ids: Vec<(String, u64)> = Vec::new();
    let (mut x, mut y, mut row_h) = (40.0f32, 40.0f32, 0.0f32);
    let mut max_x = 0.0f32;
    for (n, i) in order.iter().enumerate() {
        let t = &tables[*i];
        let shown = t.columns.len().min(MAX_COLUMNS);
        let mut text = format!("{}\n", t.name);
        for c in t.columns.iter().take(shown) {
            text.push_str(c);
            text.push('\n');
        }
        if t.columns.len() > shown {
            text.push_str(&format!("... and {} more", t.columns.len() - shown));
        } else {
            text.pop();
        }
        let h = 34.0 + LINE_H * (shown.max(1) + usize::from(t.columns.len() > shown)) as f32;
        if n > 0 && n % cols == 0 {
            x = 40.0;
            y += row_h + GAP;
            row_h = 0.0;
        }
        let id = doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Rectangle, pos2(x + BOX_W / 2.0, y + h / 2.0));
        s.size = vec2(BOX_W, h);
        s.text = text;
        s.style.fill = Color32::from_rgb(0xEA, 0xF1, 0xFB);
        s.style.line = Color32::from_rgb(0x2F, 0x55, 0x9E);
        s.style.text_color = Color32::from_gray(30);
        s.data.push(DataField { label: "Table".into(), value: t.name.clone() });
        page.shapes.push(s);
        ids.push((t.name.to_lowercase(), id));
        row_h = row_h.max(h);
        x += BOX_W + GAP;
        max_x = max_x.max(x);
    }
    for i in &order {
        let t = &tables[*i];
        let Some(&(_, from)) = ids.iter().find(|(n, _)| *n == t.name.to_lowercase()) else { continue };
        for r in &t.references {
            let Some(&(_, to)) = ids.iter().find(|(n, _)| *n == r.to_lowercase()) else { continue };
            if from == to {
                continue;
            }
            let cid = doc.alloc_id();
            let mut c = Connector::new(cid, End::Shape { shape: from }, End::Shape { shape: to }, Routing::Straight);
            c.start_arrow = ArrowHead::CrowZeroMany;
            c.end_arrow = ArrowHead::CrowOne;
            page.connectors.push(c);
        }
    }
    // A page big enough for the grid (the paper sizes are too small for a big database).
    page.custom_size = Some(vec2((max_x + 40.0 - GAP).max(400.0), (y + row_h + 80.0).max(300.0)));
    page
}

impl App {
    /// Data > Generate View > ERD from a database file.
    pub fn erd_from_database_dialog(&mut self) {
        let Some(p) = crate::dialog::FileDialog::new().set_title("Choose a database file").add_filter("SQLite database", &["sqlite", "sqlite3", "db", "db3"]).pick_file() else { return };
        self.erd_from_database(&p);
    }

    pub fn erd_from_database(&mut self, path: &std::path::Path) -> bool {
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        let tables = match crate::sqlite::erd_tables(path) {
            Ok(t) => t,
            Err(e) => {
                self.status = format!("Couldn't read {name}: {e}");
                return false;
            }
        };
        if tables.is_empty() {
            self.status = format!("{name} has no tables to draw");
            return false;
        }
        let cut = tables.len().saturating_sub(MAX_TABLES);
        self.checkpoint();
        let mut page_name = format!("ERD {name}");
        let mut k = 2;
        while self.doc.pages.iter().any(|q| q.name == page_name) {
            page_name = format!("ERD {name} {k}");
            k += 1;
        }
        let page = erd_page(&tables, &mut self.doc, &page_name);
        let links = page.connectors.len();
        self.doc.pages.push(page);
        let idx = self.doc.pages.len() - 1;
        self.switch_page(idx);
        self.need_fit = true;
        self.status = format!("ERD of {name}: {} table{}, {links} relationship{}{}", tables.len() - cut, if tables.len() - cut == 1 { "" } else { "s" }, if links == 1 { "" } else { "s" }, if cut > 0 { format!(" ({cut} more tables left out)") } else { String::new() });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foreign_keys_are_found_in_a_create_statement() {
        let sql = "CREATE TABLE orders (id INTEGER PRIMARY KEY, customer_id INTEGER REFERENCES customers(id), \"item\" INT, FOREIGN KEY (item) REFERENCES [items](id), x INT REFERENCES customers (id))";
        assert_eq!(references_in(sql), vec!["customers", "items"]);
        assert!(references_in("CREATE TABLE t (a INT)").is_empty());
    }

    #[test]
    fn tables_become_boxes_and_foreign_keys_become_lines_with_crow_feet() {
        let tables = vec![
            Table { name: "customers".into(), columns: vec!["id".into(), "name".into()], references: vec![] },
            Table { name: "orders".into(), columns: vec!["id".into(), "customer_id".into()], references: vec!["customers".into()] },
            Table { name: "loose".into(), columns: (0..30).map(|i| format!("c{i}")).collect(), references: vec!["missing_table".into(), "loose".into()] },
        ];
        let mut doc = Document::blank();
        let page = erd_page(&tables, &mut doc, "ERD");
        assert_eq!(page.shapes.len(), 3);
        // Only the real, non-self relationship is drawn, from the table holding the key (crow's foot) to the one it points at (two bars).
        assert_eq!(page.connectors.len(), 1);
        let c = &page.connectors[0];
        assert_eq!((c.start_arrow, c.end_arrow), (ArrowHead::CrowZeroMany, ArrowHead::CrowOne));
        let customers = page.shapes.iter().find(|s| s.text.starts_with("customers")).unwrap().id;
        assert_eq!(c.to.glued_shape(), Some(customers));
        // A table with many columns lists the first ones and counts the rest; boxes do not overlap.
        let loose = page.shapes.iter().find(|s| s.text.starts_with("loose")).unwrap();
        assert!(loose.text.contains("... and 16 more"));
        for (i, a) in page.shapes.iter().enumerate() {
            for b in &page.shapes[i + 1..] {
                assert!(!a.bounds().intersects(b.bounds()), "{} overlaps {}", a.text.lines().next().unwrap(), b.text.lines().next().unwrap());
            }
        }
        // The page is as big as its grid.
        let size = page.custom_size.unwrap();
        assert!(page.shapes.iter().all(|s| s.bounds().max.x <= size.x && s.bounds().max.y <= size.y));
    }

    #[test]
    fn a_database_file_gives_an_erd_page_and_a_bad_file_gives_a_message() {
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        let dir = std::env::temp_dir().join(format!("ds_erd_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("inventory.sqlite");
        std::fs::write(&good, include_bytes!("testdata/inventory.sqlite")).unwrap();
        let pages = a.doc.pages.len();
        assert!(a.erd_from_database(&good), "{}", a.status);
        assert_eq!(a.doc.pages.len(), pages + 1);
        assert!(!a.cur().shapes.is_empty() && a.status.starts_with("ERD of inventory.sqlite"), "{}", a.status);
        a.do_undo();
        assert_eq!(a.doc.pages.len(), pages);
        let bad = dir.join("bad.sqlite");
        std::fs::write(&bad, b"this is not a database").unwrap();
        assert!(!a.erd_from_database(&bad));
        assert!(a.status.contains("Couldn't read"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
