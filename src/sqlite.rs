// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! A small read-only reader for SQLite database files (.sqlite, .db, .sqlite3, .db3), so a table can be used
//! like a spreadsheet in Link Data. It reads the file's own pages directly (no database library, nothing is
//! written, no SQL is run, no network), and every offset and length read from the file is checked, so a damaged
//! or hostile file gives an error and never a crash. Ordinary (rowid) tables in UTF-8 databases are supported;
//! WITHOUT ROWID tables, views and UTF-16 databases are reported as not supported.

use std::collections::HashSet;
use std::path::Path;

/// A database file bigger than this is not read.
pub const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;
/// Rows read from one table.
pub const MAX_ROWS: usize = 100_000;
/// Columns read from one table.
pub const MAX_COLUMNS: usize = 200;
/// Longest text kept from one cell (characters).
const MAX_CELL_CHARS: usize = 2000;
/// Pages visited while reading one table (a cycle or a huge table stops here).
const MAX_PAGES: usize = 2_000_000;

pub struct Db {
    data: Vec<u8>,
    page_size: usize,
    usable: usize,
}

pub fn looks_like_sqlite(path: &Path) -> bool {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "sqlite" | "sqlite3" | "db" | "db3")
}

fn be16(d: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_be_bytes(d.get(at..at.checked_add(2)?)?.try_into().ok()?) as usize)
}

fn be32(d: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(d.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize)
}

/// A variable-length integer: (value, bytes used).
fn varint(d: &[u8], at: usize) -> Option<(u64, usize)> {
    let mut v: u64 = 0;
    for i in 0..9 {
        let b = *d.get(at.checked_add(i)?)?;
        if i == 8 {
            return Some(((v << 8) | b as u64, 9));
        }
        v = (v << 7) | (b & 0x7F) as u64;
        if b & 0x80 == 0 {
            return Some((v, i + 1));
        }
    }
    None
}

#[derive(Clone, Debug, PartialEq)]
enum Value {
    Null,
    Int(i64),
    Real(f64),
    Text(String),
    Blob(usize),
}

impl Value {
    fn show(&self) -> String {
        match self {
            Value::Null => String::new(),
            Value::Int(i) => i.to_string(),
            Value::Real(r) if r.fract() == 0.0 && r.abs() < 1e15 => format!("{}", *r as i64),
            Value::Real(r) => format!("{r}"),
            Value::Text(t) => t.clone(),
            Value::Blob(n) => format!("(binary, {n} bytes)"),
        }
    }
}

fn decode_record(p: &[u8]) -> Option<Vec<Value>> {
    let (hlen, mut at) = varint(p, 0)?;
    let hlen = hlen as usize;
    if hlen > p.len() {
        return None;
    }
    let mut types = Vec::new();
    while at < hlen {
        let (t, n) = varint(p, at)?;
        at += n;
        types.push(t);
        if types.len() > 4096 {
            return None;
        }
    }
    let mut pos = hlen;
    let mut out = Vec::with_capacity(types.len());
    for t in types {
        let size = match t {
            0 | 8 | 9 => 0,
            1 => 1,
            2 => 2,
            3 => 3,
            4 => 4,
            5 => 6,
            6 | 7 => 8,
            10 | 11 => return None,
            n => ((n - 12) / 2) as usize,
        };
        let end = pos.checked_add(size)?;
        let b = p.get(pos..end)?;
        out.push(match t {
            0 => Value::Null,
            8 => Value::Int(0),
            9 => Value::Int(1),
            1..=6 => {
                // Big-endian two's complement of `size` bytes.
                let mut v: i64 = if b[0] & 0x80 != 0 { -1 } else { 0 };
                for x in b {
                    v = (v << 8) | *x as i64;
                }
                Value::Int(v)
            }
            7 => Value::Real(f64::from_be_bytes(b.try_into().ok()?)),
            n if n % 2 == 0 => Value::Blob(size),
            _ => Value::Text(String::from_utf8_lossy(b).chars().take(MAX_CELL_CHARS).collect()),
        });
        pos = end;
    }
    Some(out)
}

impl Db {
    pub fn open(path: &Path) -> Result<Db, String> {
        let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
        if meta.len() > MAX_FILE_BYTES {
            return Err(format!("the database is larger than {} MB", MAX_FILE_BYTES / (1024 * 1024)));
        }
        let data = std::fs::read(path).map_err(|e| e.to_string())?;
        Db::from_bytes(data)
    }

    pub fn from_bytes(data: Vec<u8>) -> Result<Db, String> {
        if data.len() < 100 || &data[..16] != b"SQLite format 3\0" {
            return Err("this is not a SQLite database".into());
        }
        let ps = be16(&data, 16).ok_or("damaged header")?;
        let page_size = if ps == 1 { 65536 } else { ps };
        if !(512..=65536).contains(&page_size) || !page_size.is_power_of_two() {
            return Err("the database has an invalid page size".into());
        }
        let reserved = *data.get(20).ok_or("damaged header")? as usize;
        let usable = page_size.checked_sub(reserved).filter(|u| *u >= 480).ok_or("the database has an invalid page layout")?;
        match be32(&data, 56) {
            Some(1 | 0) => {}
            _ => return Err("this database stores text as UTF-16, which isn't supported (export a table to CSV instead)".into()),
        }
        Ok(Db { data, page_size, usable })
    }

    fn page(&self, n: usize) -> Option<&[u8]> {
        let start = n.checked_sub(1)?.checked_mul(self.page_size)?;
        self.data.get(start..start.checked_add(self.page_size)?)
    }

    /// The payload of a table-leaf cell, following overflow pages.
    fn payload(&self, page: &[u8], at: usize, total: usize) -> Option<Vec<u8>> {
        let max_local = self.usable - 35;
        if total <= max_local {
            return page.get(at..at.checked_add(total)?).map(|s| s.to_vec());
        }
        let min_local = (self.usable - 12) * 32 / 255 - 23;
        let k = min_local + (total - min_local) % (self.usable - 4);
        let local = if k <= max_local { k } else { min_local };
        let mut out = page.get(at..at.checked_add(local)?)?.to_vec();
        let mut next = be32(page, at + local)?;
        let mut seen = HashSet::new();
        while out.len() < total {
            if next == 0 || !seen.insert(next) {
                return None;
            }
            let p = self.page(next)?;
            let take = (total - out.len()).min(self.usable - 4);
            out.extend_from_slice(p.get(4..4 + take)?);
            next = be32(p, 0)?;
        }
        Some(out)
    }

    /// Every row of the table whose b-tree starts at `root`: (rowid, values).
    fn scan(&self, root: usize, limit: usize) -> Result<Vec<(i64, Vec<Value>)>, String> {
        let bad = || "the database file is damaged".to_string();
        let mut rows = Vec::new();
        let mut stack = vec![root];
        let mut seen: HashSet<usize> = HashSet::new();
        while let Some(pn) = stack.pop() {
            if !seen.insert(pn) || seen.len() > MAX_PAGES {
                return Err(bad());
            }
            let page = self.page(pn).ok_or_else(bad)?;
            // Page 1 has the 100-byte file header in front of its b-tree header.
            let h = if pn == 1 { 100 } else { 0 };
            let kind = *page.get(h).ok_or_else(bad)?;
            let cells = be16(page, h + 3).ok_or_else(bad)?;
            match kind {
                0x0d => {
                    for i in 0..cells {
                        let ptr = be16(page, h + 8 + 2 * i).ok_or_else(bad)?;
                        let (total, n1) = varint(page, ptr).ok_or_else(bad)?;
                        let (rowid, n2) = varint(page, ptr + n1).ok_or_else(bad)?;
                        let total = usize::try_from(total).map_err(|_| bad())?;
                        if total > 256 * 1024 * 1024 {
                            return Err(bad());
                        }
                        let payload = self.payload(page, ptr + n1 + n2, total).ok_or_else(bad)?;
                        rows.push((rowid as i64, decode_record(&payload).ok_or_else(bad)?));
                        if rows.len() > limit {
                            return Ok(rows);
                        }
                    }
                }
                0x05 => {
                    // Interior: children are visited in order (the stack is last in, first out).
                    let mut kids = Vec::with_capacity(cells + 1);
                    for i in 0..cells {
                        let ptr = be16(page, h + 12 + 2 * i).ok_or_else(bad)?;
                        kids.push(be32(page, ptr).ok_or_else(bad)?);
                    }
                    kids.push(be32(page, h + 8).ok_or_else(bad)?);
                    stack.extend(kids.into_iter().rev());
                }
                _ => return Err("this table is not an ordinary one (it is an index or WITHOUT ROWID table), which isn't supported".into()),
            }
        }
        Ok(rows)
    }

    /// (name, root page, CREATE statement) of every ordinary table.
    fn schema(&self) -> Result<Vec<(String, usize, String)>, String> {
        let rows = self.scan(1, 100_000)?;
        Ok(rows
            .into_iter()
            .filter_map(|(_, v)| match (v.first(), v.get(1), v.get(3), v.get(4)) {
                (Some(Value::Text(kind)), Some(Value::Text(name)), Some(Value::Int(root)), Some(Value::Text(sql))) if kind == "table" && !name.starts_with("sqlite_") && *root > 0 => Some((name.clone(), *root as usize, sql.clone())),
                _ => None,
            })
            .collect())
    }

    /// Every ordinary table with its columns and the tables its foreign keys name (for an entity-relationship diagram).
    pub fn erd_tables(&self) -> Result<Vec<crate::erd::Table>, String> {
        Ok(self.schema()?.into_iter().map(|(name, _, sql)| crate::erd::Table { columns: columns(&sql).0, references: crate::erd::references_in(&sql), name }).collect())
    }

    /// The names of the tables you can read.
    pub fn tables(&self) -> Result<Vec<String>, String> {
        Ok(self.schema()?.into_iter().filter(|(_, _, sql)| !sql.to_ascii_uppercase().contains("WITHOUT ROWID")).map(|(n, _, _)| n).collect())
    }

    /// Headers and rows of a table (the first table when `table` is None or not found by that name).
    pub fn read(&self, table: Option<&str>) -> Result<(Vec<String>, Vec<Vec<String>>), String> {
        let tables = self.schema()?;
        let readable: Vec<&(String, usize, String)> = tables.iter().filter(|(_, _, sql)| !sql.to_ascii_uppercase().contains("WITHOUT ROWID")).collect();
        let (_, root, sql) = table
            .and_then(|t| readable.iter().find(|(n, _, _)| n.eq_ignore_ascii_case(t)))
            .or(readable.first())
            .map(|t| (*t).clone())
            .ok_or("the database has no tables that can be read")?;
        let (cols, alias) = columns(&sql);
        let ncols = cols.len().min(MAX_COLUMNS);
        let rows = self.scan(root, MAX_ROWS)?;
        let out: Vec<Vec<String>> = rows
            .into_iter()
            .take(MAX_ROWS)
            .map(|(rowid, vals)| {
                (0..ncols)
                    .map(|i| match vals.get(i) {
                        // An INTEGER PRIMARY KEY column is stored as the row number.
                        Some(Value::Null) if alias == Some(i) => rowid.to_string(),
                        Some(v) => v.show(),
                        None => String::new(),
                    })
                    .collect()
            })
            .collect();
        Ok((cols.into_iter().take(ncols).collect(), out))
    }
}

/// Column names from a CREATE TABLE statement, and which one (if any) is the INTEGER PRIMARY KEY alias of the row number.
fn columns(sql: &str) -> (Vec<String>, Option<usize>) {
    let Some(open) = sql.find('(') else { return (Vec::new(), None) };
    let body: Vec<char> = sql[open + 1..].chars().collect();
    // Split at commas that are not inside brackets or quotes, up to the closing bracket of the table.
    let mut parts: Vec<String> = Vec::new();
    let (mut depth, mut cur, mut quote) = (0i32, String::new(), None::<char>);
    for c in body {
        match quote {
            Some(q) => {
                cur.push(c);
                if c == q || (q == '[' && c == ']') {
                    quote = None;
                }
            }
            None => match c {
                '"' | '\'' | '`' | '[' => {
                    quote = Some(c);
                    cur.push(c);
                }
                '(' => {
                    depth += 1;
                    cur.push(c);
                }
                ')' if depth == 0 => {
                    parts.push(std::mem::take(&mut cur));
                    break;
                }
                ')' => {
                    depth -= 1;
                    cur.push(c);
                }
                ',' if depth == 0 => parts.push(std::mem::take(&mut cur)),
                _ => cur.push(c),
            },
        }
    }
    let mut names = Vec::new();
    let mut alias = None;
    for p in parts {
        let p = p.trim();
        let first = p.split_whitespace().next().unwrap_or("").to_ascii_uppercase();
        if matches!(first.as_str(), "PRIMARY" | "FOREIGN" | "UNIQUE" | "CHECK" | "CONSTRAINT") || p.is_empty() {
            continue;
        }
        let name = if let Some(rest) = p.strip_prefix('"') {
            rest.split('"').next().unwrap_or("").to_string()
        } else if let Some(rest) = p.strip_prefix('`') {
            rest.split('`').next().unwrap_or("").to_string()
        } else if let Some(rest) = p.strip_prefix('[') {
            rest.split(']').next().unwrap_or("").to_string()
        } else {
            p.split_whitespace().next().unwrap_or("").to_string()
        };
        let upper = p.to_ascii_uppercase();
        if upper.contains("INTEGER PRIMARY KEY") {
            alias = Some(names.len());
        }
        names.push(name);
    }
    (names, alias)
}

/// Tables of a database file.
/// The tables of a database file with their columns and foreign keys.
pub fn erd_tables(path: &Path) -> Result<Vec<crate::erd::Table>, String> {
    crate::limits::guard_parse(|| Db::open(path)?.erd_tables())
}

/// The table names of a database file.
pub fn tables(path: &Path) -> Result<Vec<String>, String> {
    crate::limits::guard_parse(|| Db::open(path)?.tables())
}

/// Headers and rows of one table of a database file.
pub fn read_table(path: &Path, table: Option<&str>) -> Result<(Vec<String>, Vec<Vec<String>>), String> {
    crate::limits::guard_parse(|| Db::open(path)?.read(table))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &[u8] = include_bytes!("testdata/inventory.sqlite");

    #[test]
    fn tables_and_columns_are_read_from_the_file() {
        let db = Db::from_bytes(FIXTURE.to_vec()).unwrap();
        assert_eq!(db.tables().unwrap(), vec!["devices".to_string(), "links".to_string()], "the WITHOUT ROWID table and the index are not offered");
        let (h, rows) = db.read(Some("devices")).unwrap();
        assert_eq!(h, ["id", "hostname", "site", "ports", "util", "notes", "blobby"]);
        assert_eq!(rows.len(), 1200, "every row, across the b-tree's pages");
        assert_eq!(rows[0][..4], ["1", "sw-0001", "Bergen", "48"]);
        assert_eq!(rows[1199][1], "sw-1200");
        assert_eq!(rows[1199][0], "1200", "the row number stands in for the INTEGER PRIMARY KEY");
        // A real number, a missing value, a binary value.
        assert_eq!(rows[1][4], "0.6666666666666666");
        assert_eq!(rows[2][4], "1", "a whole number shows without .0");
        assert_eq!(rows[49][4], "", "NULL is empty");
        assert_eq!(rows[4][6], "(binary, 2 bytes)");
        // A cell far bigger than a page comes back whole (cut to the cell limit).
        assert!(rows[776][5].starts_with("long note 777 long note 777") && rows[776][5].chars().count() == 2000);
        let (h, links) = db.read(Some("LINKS")).unwrap();
        assert_eq!((h.len(), links.len()), (2, 2), "table names match without regard to case");
        assert_eq!(links[1], ["sw-0002", "sw-0003"]);
        // No name (or a wrong one) gives the first table.
        assert_eq!(db.read(None).unwrap().0[0], "id");
        assert_eq!(db.read(Some("nope")).unwrap().0[0], "id");
    }

    #[test]
    fn rows_can_be_used_like_a_spreadsheet() {
        let path = std::env::temp_dir().join("ds_inventory.sqlite");
        std::fs::write(&path, FIXTURE).unwrap();
        assert!(looks_like_sqlite(&path));
        let (h, rows) = crate::datalink::read_table(&path).unwrap();
        assert_eq!(h[1], "hostname");
        assert_eq!(rows.len(), 1200);
        assert_eq!(tables(&path).unwrap().len(), 2);
    }

    #[test]
    fn damaged_and_hostile_files_give_errors_not_crashes() {
        assert!(Db::from_bytes(Vec::new()).is_err());
        assert!(Db::from_bytes(b"just some text, not a database at all, padded out to be long enough......................................................".to_vec()).is_err());
        // Cut short, with pages missing.
        for cut in [100, 1024, 2048, 5000, 50_000] {
            if let Ok(db) = Db::from_bytes(FIXTURE[..cut].to_vec()) {
                let _ = db.read(Some("devices"));
                let _ = db.tables();
            }
        }
        // Every byte of the first pages scrambled in turn: never a panic.
        let mut bytes = FIXTURE.to_vec();
        for i in (0..4096).step_by(7) {
            let keep = bytes[i];
            bytes[i] = bytes[i].wrapping_add(0x5B) ^ 0xA5;
            if let Ok(db) = Db::from_bytes(bytes.clone()) {
                let _ = db.read(Some("devices"));
            }
            bytes[i] = keep;
        }
        // A page that points to itself is a cycle, not an endless loop.
        let mut cyc = FIXTURE.to_vec();
        let ps = 1024;
        // Page 2's b-tree header: make it an interior page whose only child is itself.
        cyc[ps] = 0x05;
        cyc[ps + 3] = 0;
        cyc[ps + 4] = 0;
        cyc[ps + 8..ps + 12].copy_from_slice(&2u32.to_be_bytes());
        if let Ok(db) = Db::from_bytes(cyc) {
            let _ = db.scan(2, 10);
        }
        // Reading text as UTF-16 is refused with a clear message.
        let mut u16 = FIXTURE.to_vec();
        u16[56..60].copy_from_slice(&2u32.to_be_bytes());
        assert!(Db::from_bytes(u16).err().is_some_and(|e| e.contains("UTF-16")));
    }

    #[test]
    fn column_lists_cope_with_quotes_constraints_and_nesting() {
        let (c, alias) = columns("CREATE TABLE t (\"a b\" TEXT, `c` INTEGER PRIMARY KEY, [d e] NUMERIC(10, 2) DEFAULT (1,2), f, PRIMARY KEY (f, c), FOREIGN KEY (f) REFERENCES x(y), CONSTRAINT k CHECK (f > 1))");
        assert_eq!(c, ["a b", "c", "d e", "f"]);
        assert_eq!(alias, Some(1));
        assert_eq!(columns("garbage").0.len(), 0);
    }

    #[test]
    fn varints_and_records() {
        assert_eq!(varint(&[0x05], 0), Some((5, 1)));
        assert_eq!(varint(&[0x81, 0x00], 0), Some((128, 2)));
        assert_eq!(varint(&[0xFF; 9], 0).map(|v| v.1), Some(9));
        assert_eq!(varint(&[0x80], 0), None, "runs off the end");
        // header size 3, types: int8, text of 2 chars; values 7, "hi"
        assert_eq!(decode_record(&[3, 1, 17, 7, b'h', b'i']), Some(vec![Value::Int(7), Value::Text("hi".into())]));
        assert_eq!(decode_record(&[3, 1, 17, 7, b'h']), None, "a value cut short");
        assert_eq!(decode_record(&[200]), None);
    }

    #[test]
    fn a_database_table_builds_a_diagram_and_refreshes() {
        use crate::model::*;
        let path = std::env::temp_dir().join("ds_inventory_link.sqlite");
        std::fs::write(&path, FIXTURE).unwrap();
        let mut h = crate::tests::ui::Harness::new();
        h.app.doc = Document::blank();
        h.app.page = 0;
        // One shape already on the page, called like a row.
        let id = h.app.add_shape(ShapeKind::Rectangle, eframe::egui::pos2(300.0, 200.0));
        h.app.cur_mut().shape_mut(id).unwrap().text = "sw-0003".into();
        let (headers, rows) = read_table(&path, Some("devices")).unwrap();
        let rows: Vec<Vec<String>> = rows.into_iter().take(40).collect();
        let link = DataLink { path: path.display().to_string(), key_column: "hostname".into(), match_field: String::new(), table: "devices".into(), add_missing: true };
        let matched = h.app.apply_data_link(&link, &headers, &rows);
        assert_eq!(matched, 1);
        let page = h.app.cur();
        assert_eq!(page.shapes.len(), 40, "the matching one is kept, 39 are added: {}", h.app.status);
        let old = page.shape(id).unwrap();
        assert_eq!(old.data.iter().find(|d| d.label == "site").map(|d| d.value.as_str()), Some("Oslo"), "its data came from the row");
        assert!(old.data.iter().any(|d| d.label == "ports"));
        let new_ones: Vec<&Shape> = page.shapes.iter().filter(|s| s.id != id).collect();
        assert!(new_ones.iter().all(|s| s.center.y > 200.0 + 30.0), "added below what was there");
        assert!(new_ones.iter().any(|s| s.text == "sw-0001") && new_ones.iter().all(|s| s.kind == ShapeKind::Switch), "sw- names are switches");
        // Running it again adds nothing new (every row now has a shape).
        h.app.checkpoint();
        let again = h.app.apply_data_link(&link, &headers, &rows);
        assert_eq!(again, 40);
        assert_eq!(h.app.cur().shapes.len(), 40);
        // Refresh reads the table again from the file.
        h.app.doc.data_link = Some(link);
        h.app.refresh_data();
        assert!(h.app.cur().shapes.len() > 40 && h.app.cur().shapes.len() <= 1200, "{}", h.app.cur().shapes.len());
    }
}
