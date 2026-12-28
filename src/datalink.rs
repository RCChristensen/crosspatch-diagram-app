// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Containers that grow to fit, data graphics (shape data shown on the page) and
//! spreadsheet links (CSV or Excel rows matched to shapes).

use crate::app::*;
use crate::model::*;
use crate::render::View;
use eframe::egui::{self, Color32, FontId, Painter, Pos2, Rect, RichText, Stroke, pos2, vec2};

/// The data field that makes a container a list ("Vertical" or "Horizontal"): its members are kept in a neat row or column in the order they sit.
pub const LIST_FIELD: &str = "List";
/// Space between the members of a list, and around them.
const LIST_GAP: f32 = 8.0;
const LIST_PAD: f32 = 12.0;
/// The title band at the top of a container (members stay below it).
const LIST_TITLE: f32 = 26.0;
/// A shape dropped this close past the end of a list (in points) still joins it.
const LIST_REACH: f32 = 30.0;

/// Which way a container's list runs: Some(true) vertical, Some(false) horizontal, None when it is not a list.
pub fn list_direction(s: &Shape) -> Option<bool> {
    if s.kind != ShapeKind::Container {
        return None;
    }
    let v = s.data.iter().find(|d| d.label == LIST_FIELD)?.value.to_lowercase();
    match v.as_str() {
        "vertical" => Some(true),
        "horizontal" => Some(false),
        _ => None,
    }
}

impl Page {
    /// Keep the members of every list container in order and evenly spaced, and make the container just big enough for them. Members are the shapes
    /// whose middle is inside the list (or just past its end, so a shape dropped at the end joins it); they are ordered by where they sit along the
    /// list, so dropping a shape between two others puts it there. Locked shapes stay where they are. True if anything moved.
    pub fn respace_lists(&mut self) -> bool {
        let mut changed = false;
        let lists: Vec<(u64, bool)> = self.shapes.iter().filter(|s| s.angle.abs() < 0.01).filter_map(|s| list_direction(s).map(|v| (s.id, v))).collect();
        for (id, vertical) in lists {
            let Some(c) = self.shape(id) else { continue };
            let b = c.bounds();
            let reach = if vertical { Rect::from_min_max(b.min, b.max + vec2(0.0, LIST_REACH)) } else { Rect::from_min_max(b.min, b.max + vec2(LIST_REACH, 0.0)) };
            let mut members: Vec<(u64, egui::Vec2, f32)> = self
                .shapes
                .iter()
                .filter(|s| s.id != id && !s.kind.is_container() && s.angle.abs() < 0.01 && reach.contains(s.center) && !s.lock.pos)
                .map(|s| (s.id, s.bounds().size(), if vertical { s.center.y } else { s.center.x }))
                .collect();
            if members.is_empty() {
                continue;
            }
            members.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)));
            let across = members.iter().map(|m| if vertical { m.1.x } else { m.1.y }).fold(0.0f32, f32::max);
            let along: f32 = members.iter().map(|m| if vertical { m.1.y } else { m.1.x }).sum::<f32>() + LIST_GAP * (members.len() - 1) as f32;
            // The container: top-left stays, the other side is what the members need.
            let (w, h) = if vertical { ((across + 2.0 * LIST_PAD).max(b.width().min(across + 2.0 * LIST_PAD)), along + 2.0 * LIST_PAD + LIST_TITLE) } else { (along + 2.0 * LIST_PAD, across + 2.0 * LIST_PAD + LIST_TITLE) };
            let (w, h) = (w.max(60.0), h.max(60.0));
            let new_box = Rect::from_min_size(b.min, vec2(w, h));
            let mut cursor = if vertical { new_box.min.y + LIST_TITLE + LIST_PAD } else { new_box.min.x + LIST_PAD };
            let body_mid_y = new_box.min.y + LIST_TITLE + (new_box.height() - LIST_TITLE) / 2.0;
            for (mid, size, _) in members {
                let at = if vertical { pos2(new_box.center().x, cursor + size.y / 2.0) } else { pos2(cursor + size.x / 2.0, body_mid_y) };
                cursor += (if vertical { size.y } else { size.x }) + LIST_GAP;
                if let Some(s) = self.shape_mut(mid)
                    && (s.center - at).length() > 0.01
                {
                    s.center = at;
                    changed = true;
                }
            }
            if let Some(c) = self.shape_mut(id)
                && ((c.center - new_box.center()).length() > 0.01 || (c.size - new_box.size()).length() > 0.01)
            {
                c.center = new_box.center();
                c.size = new_box.size();
                changed = true;
            }
        }
        changed
    }

    /// Grow containers and swimlanes so the shapes sitting in them fit inside (never shrinks).
    pub fn fit_containers(&mut self) -> bool {
        // Lists first: they set their members' places and their own size exactly.
        let mut changed = self.respace_lists();
        let boxes: Vec<(u64, Rect, ShapeKind)> = self.shapes.iter().filter(|s| s.kind.is_container() && s.angle.abs() < 0.01).map(|s| (s.id, s.bounds(), s.kind)).collect();
        for (id, b, kind) in boxes {
            // Members: shapes whose center lies inside the container (not the oval round a port channel: it belongs to its line, which may leave the container, and
            // must not make the container stretch after it).
            let mut need = b;
            for s in self.shapes.iter().filter(|s| s.id != id && !s.kind.is_container() && s.bundle_of.is_none() && b.contains(s.center)) {
                let sb = s.bounds();
                let pad = 12.0;
                need = need.union(Rect::from_min_max(sb.min - vec2(pad, pad), sb.max + vec2(pad, pad)));
                if kind == ShapeKind::Container {
                    // Keep members below the title band.
                    need.min.y = need.min.y.min(sb.min.y - 26.0 - pad);
                } else {
                    need.min.x = need.min.x.min(sb.min.x - SWIMLANE_HEADER - pad);
                }
            }
            if need != b
                && let Some(c) = self.shape_mut(id) {
                    c.center = need.center();
                    c.size = need.size();
                    changed = true;
                }
        }
        changed
    }
}

impl App {
    /// Make the selected container a list (`Some(vertical)`) or an ordinary container again (`None`).
    pub fn set_container_list(&mut self, direction: Option<bool>) {
        let ids = self.selected_shapes();
        let containers: Vec<u64> = ids.into_iter().filter(|id| self.cur().shape(*id).is_some_and(|s| s.kind == ShapeKind::Container)).collect();
        if containers.is_empty() {
            self.status = "Lists: select a container first (Insert > Container)".into();
            return;
        }
        self.checkpoint();
        for id in &containers {
            if let Some(s) = self.cur_mut().shape_mut(*id) {
                s.data.retain(|d| d.label != LIST_FIELD);
                if let Some(v) = direction {
                    s.data.push(DataField { label: LIST_FIELD.into(), value: if v { "Vertical" } else { "Horizontal" }.into() });
                }
            }
        }
        self.cur_mut().fit_containers();
        self.status = match direction {
            Some(true) => "The container is now a vertical list: its shapes stay in a neat column in the order they sit".into(),
            Some(false) => "The container is now a horizontal list: its shapes stay in a neat row in the order they sit".into(),
            None => "The container is an ordinary container again".into(),
        };
    }

    pub fn fit_containers(&mut self) {
        if self.cur_mut().fit_containers() {
            self.status = "Container resized to fit".into();
        }
    }

    /// Field names used by shapes on this page (for the data graphics menu).
    pub fn data_labels(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for s in &self.cur().shapes {
            for d in &s.data {
                if !out.contains(&d.label) {
                    out.push(d.label.clone());
                }
            }
        }
        out
    }

    // ---- Spreadsheet link ---------------------------------------------------------------

    pub fn link_data_dialog(&mut self) {
        let Some(p) = crate::dialog::FileDialog::new().set_title("Choose a spreadsheet or database").add_filter("Spreadsheet or database", &["csv", "xlsx", "xls", "xlsb", "ods", "sqlite", "sqlite3", "db", "db3"]).pick_file() else { return };
        let tables = if crate::sqlite::looks_like_sqlite(&p) { crate::sqlite::tables(&p).unwrap_or_default() } else { Vec::new() };
        let table = tables.first().cloned().unwrap_or_default();
        match read_table_in(&p, &table) {
            Ok((headers, rows)) => {
                let key = guess_key(&headers);
                self.link.headers = headers;
                self.link.rows = rows;
                self.link.pending = Some(DataLink { path: p.display().to_string(), key_column: key.clone(), match_field: if self.data_labels().contains(&key) { key } else { String::new() }, table: table.clone(), add_missing: false });
                self.link.tables = tables;
                self.link.open = true;
            }
            Err(e) => self.status = format!("Couldn't read the spreadsheet: {e}"),
        }
    }

    /// Copy spreadsheet values into shape data on every page. Returns matched shapes.
    pub fn apply_data_link(&mut self, link: &DataLink, headers: &[String], rows: &[Vec<String>]) -> usize {
        let Some(key_ix) = headers.iter().position(|h| h == &link.key_column) else { return 0 };
        self.checkpoint();
        let mut matched = 0;
        let mut matched_rows: std::collections::HashSet<usize> = Default::default();
        for page in &mut self.doc.pages {
            for s in &mut page.shapes {
                let key = if link.match_field.is_empty() {
                    s.text.lines().next().unwrap_or("").trim().to_string()
                } else {
                    s.data.iter().find(|d| d.label == link.match_field).map(|d| d.value.trim().to_string()).unwrap_or_default()
                };
                if key.is_empty() {
                    continue;
                }
                let Some(row_ix) = rows.iter().position(|r| r.get(key_ix).is_some_and(|v| v.trim().eq_ignore_ascii_case(&key))) else { continue };
                let row = &rows[row_ix];
                matched_rows.insert(row_ix);
                matched += 1;
                for (h, v) in headers.iter().zip(row) {
                    if h.trim().is_empty() {
                        continue;
                    }
                    match s.data.iter_mut().find(|d| &d.label == h) {
                        Some(d) => d.value = v.clone(),
                        None => s.data.push(DataField { label: h.clone(), value: v.clone() }),
                    }
                }
            }
        }
        let added = if link.add_missing { self.add_shapes_for_rows(link, headers, rows, key_ix, &matched_rows) } else { 0 };
        self.doc.data_link = Some(link.clone());
        self.status = if added > 0 { format!("Linked data to {matched} shape(s) and added {added} new one(s) for rows that had none") } else { format!("Linked data to {matched} shape(s)") };
        matched
    }

    /// A new shape on the current page for each row that matched nothing, laid out in a grid under what is already there.
    fn add_shapes_for_rows(&mut self, link: &DataLink, headers: &[String], rows: &[Vec<String>], key_ix: usize, matched: &std::collections::HashSet<usize>) -> usize {
        // Rows are keyed by their key column: the same key twice makes one shape.
        let mut seen: std::collections::HashSet<String> = Default::default();
        let todo: Vec<usize> = (0..rows.len())
            .filter(|i| !matched.contains(i))
            .filter(|i| rows[*i].get(key_ix).is_some_and(|k| !k.trim().is_empty() && seen.insert(k.trim().to_lowercase())))
            .take(crate::limits::MAX_ROW_SHAPES)
            .collect();
        if todo.is_empty() {
            return 0;
        }
        let bottom = self.cur().shapes.iter().map(|s| s.bounds().max.y).fold(60.0f32, f32::max);
        let left = self.cur().shapes.iter().map(|s| s.bounds().min.x).fold(f32::MAX, f32::min);
        let left = if left.is_finite() && left < 1.0e5 { left.max(40.0) } else { 40.0 };
        let top = if self.cur().shapes.is_empty() { 80.0 } else { bottom + 90.0 };
        let cols = 6usize;
        let mut ids = Vec::new();
        for (n, ri) in todo.iter().enumerate() {
            let row = &rows[*ri];
            let id = self.doc.alloc_id();
            let kind = guess_kind(headers, row);
            let mut s = Shape::new(id, kind, pos2(left + 80.0 + (n % cols) as f32 * 170.0, top + 40.0 + (n / cols) as f32 * 110.0));
            s.text = row.get(key_ix).map(|k| k.trim().to_string()).unwrap_or_default();
            for (h, v) in headers.iter().zip(row) {
                if !h.trim().is_empty() && !v.trim().is_empty() {
                    s.data.push(DataField { label: h.clone(), value: v.clone() });
                }
            }
            // The match field the link uses has to find this shape again at the next refresh.
            if !link.match_field.is_empty() && !s.data.iter().any(|d| d.label == link.match_field) {
                s.data.push(DataField { label: link.match_field.clone(), value: s.text.clone() });
            }
            self.theme_new_shape(&mut s);
            ids.push(id);
            self.cur_mut().shapes.push(s);
        }
        self.selection = ids.into_iter().map(Sel::Shape).collect();
        self.need_fit = true;
        todo.len()
    }

    pub fn refresh_data(&mut self) {
        let Some(link) = self.doc.data_link.clone() else {
            self.status = "No spreadsheet linked yet \u{2014} use Link Data first".into();
            return;
        };
        match read_table_in(std::path::Path::new(&link.path), &link.table) {
            Ok((h, r)) => {
                let n = self.apply_data_link(&link, &h, &r);
                self.status = format!("Refreshed data from the spreadsheet ({n} shape(s))");
            }
            Err(e) => self.status = format!("Couldn't read {}: {e}", link.path),
        }
    }

    pub fn link_window(&mut self, ctx: &egui::Context) {
        if !self.link.open {
            return;
        }
        let mut open = true;
        let mut apply = false;
        let labels = self.data_labels();
        crate::app::window("Link Data to Shapes").open(&mut open).resizable(false).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            let Some(link) = self.link.pending.as_mut() else { return };
            ui.label(RichText::new(std::path::Path::new(&link.path).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()).strong());
            ui.label(RichText::new(format!("{} rows, {} columns", self.link.rows.len(), self.link.headers.len())).size(11.0).color(Color32::from_gray(110)));
            ui.add_space(6.0);
            egui::Grid::new("linkgrid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                ui.label(&*crate::locale::t("Spreadsheet column:"));
                egui::ComboBox::from_id_salt("keycol").selected_text(&link.key_column).show_ui(ui, |ui| {
                    for h in &self.link.headers {
                        ui.selectable_value(&mut link.key_column, h.clone(), h);
                    }
                });
                ui.end_row();
                ui.label(&*crate::locale::t("matches shape's:"));
                let shown = if link.match_field.is_empty() { "Text (label)".to_string() } else { link.match_field.clone() };
                egui::ComboBox::from_id_salt("matchfield").selected_text(shown).show_ui(ui, |ui| {
                    ui.selectable_value(&mut link.match_field, String::new(), &*crate::locale::t("Text (label)"));
                    for l in &labels {
                        ui.selectable_value(&mut link.match_field, l.clone(), l);
                    }
                });
                ui.end_row();
            });
            if self.link.tables.len() > 1 {
                let before = link.table.clone();
                ui.horizontal(|ui| {
                    ui.label(&*crate::locale::t("Database table:"));
                    egui::ComboBox::from_id_salt("dbtable").selected_text(&link.table).show_ui(ui, |ui| {
                        for t in &self.link.tables {
                            ui.selectable_value(&mut link.table, t.clone(), t);
                        }
                    });
                });
                if link.table != before
                    && let Ok((h, r)) = read_table_in(std::path::Path::new(&link.path), &link.table) {
                        link.key_column = guess_key(&h);
                        self.link.headers = h;
                        self.link.rows = r;
                    }
            }
            ui.checkbox(&mut link.add_missing, &*crate::locale::t("Add a shape for every row that matches no shape yet")).on_hover_text(&*crate::locale::t("Builds a diagram from the table: each new row becomes a device (a switch, router, firewall or server when its Type, Role or Model says so), laid out under what is on the page."));
            ui.label(RichText::new(&*crate::locale::t("Every column of a matching row becomes shape data. Use Refresh Data later to pull in changes (new rows are added again when the box above is ticked).")).size(11.0).color(Color32::from_gray(110)));
            ui.add_space(6.0);
            if ui.add(crate::app::primary_button(&*crate::locale::t("Link Data"))).clicked() {
                apply = true;
            }
        });
        if apply
            && let Some(link) = self.link.pending.clone() {
                let (h, r) = (self.link.headers.clone(), self.link.rows.clone());
                let n = self.apply_data_link(&link, &h, &r);
                if n > 0 && self.cur().data_graphics.is_empty() {
                    // Show the key column on the diagram straight away.
                    let key = link.key_column.clone();
                    self.cur_mut().data_graphics.push(key);
                }
                open = false;
            }
        self.link.open = open;
    }
}

#[derive(Default)]
pub struct LinkState {
    pub open: bool,
    /// The tables of a database file (empty for a spreadsheet).
    pub tables: Vec<String>,
    pub pending: Option<DataLink>,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

fn guess_key(headers: &[String]) -> String {
    for want in ["hostname", "host", "name", "device", "ip address", "ip"] {
        if let Some(h) = headers.iter().find(|h| h.trim().eq_ignore_ascii_case(want)) {
            return h.clone();
        }
    }
    headers.first().cloned().unwrap_or_default()
}

/// Simple CSV parser (quotes, doubled quotes, commas/semicolons/tabs).
pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let first = text.lines().next().unwrap_or("");
    let sep = [',', ';', '\t'].into_iter().max_by_key(|c| first.matches(*c).count()).unwrap_or(',');
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            c if c == sep && !quoted => row.push(std::mem::take(&mut field)),
            '\n' if !quoted => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            '\r' if !quoted => {}
            c => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows.retain(|r| r.iter().any(|f| !f.trim().is_empty()));
    rows
}

/// Headers and rows from a CSV or Excel file (first sheet).
#[cfg(test)]
pub fn read_table(path: &std::path::Path) -> Result<(Vec<String>, Vec<Vec<String>>), String> {
    read_table_in(path, "")
}

/// A kind of shape for a row of device data: its Type / Role / Model / name mentions a switch, router, firewall or server.
fn guess_kind(headers: &[String], row: &[String]) -> ShapeKind {
    let text: String = headers.iter().zip(row).filter(|(h, _)| ["type", "role", "model", "device type", "kind", "category", "name", "hostname"].contains(&h.trim().to_lowercase().as_str())).map(|(_, v)| v.to_lowercase()).collect::<Vec<_>>().join(" ");
    let has = |ws: &[&str]| ws.iter().any(|w| text.contains(w));
    if has(&["firewall", "fortigate", "palo", "asa", "ftd"]) {
        ShapeKind::Firewall
    } else if has(&["router", "rtr", "isr", "asr"]) {
        ShapeKind::Router
    } else if has(&["switch", "sw-", "-sw", "catalyst", "c9", "nexus"]) {
        ShapeKind::Switch
    } else if has(&["server", "srv", "host", "vm"]) {
        ShapeKind::Server
    } else {
        ShapeKind::Rectangle
    }
}

/// The largest spreadsheet or CSV file read for a table: far more than any device list, and small enough that reading it whole cannot use up the memory.
pub const MAX_TABLE_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// Refuse a table file that is too big by its size on disk.
fn check_table_file(path: &std::path::Path) -> Result<(), String> {
    let len = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if len > MAX_TABLE_FILE_BYTES {
        return Err(format!("the file is larger than {} MB, which no device list is", MAX_TABLE_FILE_BYTES / (1024 * 1024)));
    }
    Ok(())
}

/// An .xlsx, .xlsb or .ods (each a zip archive) unpacked here under counted limits and packed again, uncompressed, in memory, for the spreadsheet reader to open. The unpacking
/// counts the bytes it actually produces, so a file that lies about its unpacked size ("zip bomb") is stopped at the limit; the reader then only ever sees
/// an archive whose sizes are true and small.
fn clean_xlsx(path: &std::path::Path) -> Result<std::io::Cursor<Vec<u8>>, String> {
    use std::io::Write;
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let lim = crate::limits::ArchiveLimits { input_bytes: MAX_TABLE_FILE_BYTES, part_bytes: 128 * 1024 * 1024, total_bytes: 256 * 1024 * 1024, parts: crate::limits::MAX_ARCHIVE_PARTS };
    let parts = crate::limits::read_zip_parts(&bytes, lim, |name| Some(name.to_string()))?;
    drop(bytes);
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, data) in parts {
        zip.start_file(name, opts).map_err(|e| e.to_string())?;
        zip.write_all(&data).map_err(|e| e.to_string())?;
    }
    let mut out = zip.finish().map_err(|e| e.to_string())?;
    out.set_position(0);
    Ok(out)
}

/// The rows of the first sheet of an opened workbook, as text.
fn first_sheet<R: calamine::Reader<std::io::Cursor<Vec<u8>>>>(opened: Result<R, R::Error>) -> Result<Vec<Vec<String>>, String> {
    let mut wb = opened.map_err(|e| format!("{e:?}"))?;
    let range = wb.worksheet_range_at(0).ok_or("the workbook has no sheets")?.map_err(|e| format!("{e:?}"))?;
    Ok(range.rows().map(|r| r.iter().map(|c| c.to_string()).collect()).collect())
}

/// Headers and rows of a spreadsheet, or of one table (the first when `table` is empty) of a database file.
pub fn read_table_in(path: &std::path::Path, table: &str) -> Result<(Vec<String>, Vec<Vec<String>>), String> {
    // Every reader behind this (CSV, database, Project XML, the spreadsheet library) runs under the guard: a file that makes one panic gives a message.
    crate::limits::guard_parse(|| read_table_unguarded(path, table))
}

fn read_table_unguarded(path: &std::path::Path, table: &str) -> Result<(Vec<String>, Vec<Vec<String>>), String> {
    if crate::sqlite::looks_like_sqlite(path) {
        return crate::sqlite::read_table(path, Some(table).filter(|t| !t.is_empty()));
    }
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    check_table_file(path)?;
    // A Microsoft Project file saved as XML: its tasks as a table (for the Gantt chart wizard).
    if ext == "xml" {
        return crate::msproject::read(path);
    }
    let mut rows: Vec<Vec<String>> = if ext == "csv" || ext == "txt" {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        parse_csv(&String::from_utf8_lossy(&bytes))
    } else {
        // The spreadsheet reader is someone else's code: a damaged file once made it panic (an overflow in reading a cell range), so a panic
        // inside it is turned into a message here. The format is chosen by the extension: .xls (old binary) is read from the bytes (size-limited
        // above); .xlsx, .xlsb and .ods are zip archives, unpacked under counted limits first, so the reader only sees true, small sizes.
        let old_binary = matches!(ext.as_str(), "xls" | "xlt" | "xla");
        let input = if old_binary { std::io::Cursor::new(std::fs::read(path).map_err(|e| e.to_string())?) } else { clean_xlsx(path)? };
        std::panic::catch_unwind(move || -> Result<Vec<Vec<String>>, String> {
            use calamine::Reader;
            match ext.as_str() {
                "xls" | "xlt" | "xla" => first_sheet(calamine::Xls::new(input)),
                "xlsb" => first_sheet(calamine::Xlsb::new(input)),
                "ods" => first_sheet(calamine::Ods::new(input)),
                _ => first_sheet(calamine::Xlsx::new(input)),
            }
        })
        .unwrap_or_else(|_| Err("the spreadsheet reader failed on this file (it may be damaged)".to_string()))?
    };
    if rows.is_empty() {
        return Err("the file is empty".into());
    }
    let headers: Vec<String> = rows.remove(0).into_iter().map(|h| h.trim().to_string()).collect();
    Ok((headers, rows))
}

/// "Label: value" lines shown under a shape for the page's chosen data graphic fields.
pub fn data_lines(page: &Page, s: &Shape) -> Vec<String> {
    // A stack shown as several boxes is one device: its address is listed once, under the last box.
    if let Some(stack) = s.data.iter().find(|d| d.label == "Stack" && !d.value.is_empty()).map(|d| &d.value) {
        let last = page.shapes.iter().filter(|o| o.data.iter().any(|d| d.label == "Stack" && &d.value == stack)).max_by(|a, b| a.center.y.total_cmp(&b.center.y).then(a.center.x.total_cmp(&b.center.x)));
        if last.is_some_and(|l| l.id != s.id) {
            return Vec::new();
        }
    }
    page.data_graphics
        .iter()
        .filter_map(|l| s.data.iter().find(|d| &d.label == l && !d.value.trim().is_empty()).map(|d| format!("{}: {}", d.label, d.value)))
        .collect()
}

/// The shape data line shown under a shape at this page point (e.g. its "IP address" line), if any.
pub fn data_graphic_at(page: &Page, p: Pos2) -> Option<(u64, String)> {
    const LINE: f32 = 12.4;
    for s in page.shapes.iter().rev().filter(|s| !page.layer_hidden(s.layer)) {
        let lines = data_lines(page, s);
        if lines.is_empty() {
            continue;
        }
        let (at, w) = data_anchor_in(page, s);
        let tw = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as f32 * 5.6 + 8.0;
        let cx = at.x + w / 2.0;
        let block = Rect::from_min_max(pos2(cx - tw / 2.0 - 4.0, at.y - 2.0), pos2(cx + tw / 2.0 + 4.0, at.y + lines.len() as f32 * LINE + 4.0));
        if block.contains(p) {
            let k = (((p.y - at.y - 2.0) / LINE).floor().max(0.0) as usize).min(lines.len() - 1);
            // The k-th line shown is the k-th chosen field that this shape has a value for.
            let label = page.data_graphics.iter().filter(|l| s.data.iter().any(|d| &d.label == *l && !d.value.trim().is_empty())).nth(k)?.clone();
            return Some((s.id, label));
        }
    }
    None
}

/// Where the data graphic block starts (page coordinates, top-left) and its width.
pub fn data_anchor(s: &Shape) -> (Pos2, f32) {
    let b = s.bounds();
    let below = if s.label_below() && !s.text.trim().is_empty() { 18.0 + s.style.font_size * 1.3 * (s.text.lines().count() as f32) } else { 4.0 };
    (pos2(b.min.x, b.max.y + below), b.width().max(110.0))
}

/// The data block's place for a shape inside a page: for a switch stack drawn as several boxes it sits in the
/// middle under the whole stack, not under one member.
pub fn data_anchor_in(page: &Page, s: &Shape) -> (Pos2, f32) {
    let (at, w) = data_anchor(s);
    let Some(name) = s.data.iter().find(|d| d.label == "Stack" && !d.value.is_empty()).map(|d| d.value.clone()) else { return (at, w) };
    let members: Vec<&Shape> = page.shapes.iter().filter(|o| o.data.iter().any(|d| d.label == "Stack" && d.value == name)).collect();
    if members.len() < 2 {
        return (at, w);
    }
    let all = members.iter().fold(Rect::NOTHING, |r, m| r.union(m.bounds()));
    let below = at.y - s.bounds().max.y;
    (pos2(all.min.x, all.max.y + below), all.width().max(110.0))
}

/// The horizontal middle of the switch stack a shape belongs to (None for a shape on its own).
pub fn stack_center_x(page: &Page, s: &Shape) -> Option<f32> {
    let name = s.data.iter().find(|d| d.label == "Stack" && !d.value.is_empty()).map(|d| d.value.clone())?;
    let xs: Vec<f32> = page.shapes.iter().filter(|o| o.data.iter().any(|d| d.label == "Stack" && d.value == name)).map(|o| o.center.x).collect();
    (xs.len() >= 2).then(|| xs.iter().sum::<f32>() / xs.len() as f32)
}

pub fn draw_data_graphics(app: &App, painter: &Painter, view: &View) {
    let page = app.cur();
    if page.data_graphics.is_empty() {
        return;
    }
    for s in page.shapes.iter().filter(|s| !page.layer_hidden(s.layer)) {
        let lines = data_lines(page, s);
        if lines.is_empty() {
            continue;
        }
        let (at, w) = data_anchor_in(page, s);
        let size = (9.5 * view.zoom).max(5.0);
        let galleys: Vec<_> = lines.iter().map(|l| painter.layout_no_wrap(l.clone(), FontId::proportional(size), Color32::from_gray(45))).collect();
        let tw = galleys.iter().map(|g| g.size().x).fold(0.0, f32::max);
        let th: f32 = galleys.iter().map(|g| g.size().y).sum();
        let top_left = view.to_screen(at);
        let x = top_left.x + (w * view.zoom - tw) / 2.0;
        let r = Rect::from_min_size(pos2(x - 4.0, top_left.y), vec2(tw + 8.0, th + 4.0));
        painter.rect(r, 3.0, Color32::from_rgba_unmultiplied(255, 255, 255, 230), Stroke::new(1.0, Color32::from_rgb(0xC9, 0xD3, 0xE0)), egui::StrokeKind::Inside);
        let mut y = r.min.y + 2.0;
        for g in galleys {
            let h = g.size().y;
            painter.galley(pos2(x, y), g, Color32::from_gray(45));
            y += h;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_parsing_handles_quotes_and_separators() {
        let rows = parse_csv("Hostname,IP Address,Note\ncore-sw1,10.0.0.1,\"Rack A, U12\"\n\"edge \"\"fw\"\"\",10.0.0.254,\n");
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1], vec!["core-sw1", "10.0.0.1", "Rack A, U12"]);
        assert_eq!(rows[2][0], "edge \"fw\"");
        assert_eq!(parse_csv("a;b\n1;2")[1], vec!["1", "2"]);
    }

    #[test]
    fn container_grows_to_fit_a_shape_dropped_at_its_edge() {
        let mut p = Page::new("P".into());
        let mut c = Shape::new(1, ShapeKind::Container, pos2(300.0, 300.0));
        c.size = vec2(200.0, 150.0);
        p.shapes.push(c);
        // A shape centered inside but sticking out past the right edge.
        p.shapes.push(Shape::new(2, ShapeKind::Rectangle, pos2(380.0, 320.0)));
        assert!(p.fit_containers());
        let cb = p.shape(1).unwrap().bounds();
        assert!(cb.contains_rect(p.shape(2).unwrap().bounds()));
        assert!(!p.fit_containers(), "already fits");
    }

    #[test]
    fn a_list_container_keeps_its_members_in_order_evenly_spaced_and_takes_a_new_one_where_it_is_dropped() {
        let mut p = Page::new("P".into());
        let mut c = Shape::new(1, ShapeKind::Container, pos2(300.0, 300.0));
        c.size = vec2(200.0, 300.0);
        c.data.push(DataField { label: LIST_FIELD.into(), value: "Vertical".into() });
        p.shapes.push(c);
        // Three boxes dropped untidily: out of order, off center, unequal gaps.
        for (id, x, y) in [(2u64, 320.0f32, 330.0f32), (3, 270.0, 250.0), (4, 300.0, 400.0)] {
            let mut s = Shape::new(id, ShapeKind::Rectangle, pos2(x, y));
            s.size = vec2(80.0, 40.0);
            p.shapes.push(s);
        }
        assert!(p.fit_containers());
        let mut order: Vec<&Shape> = p.shapes.iter().filter(|s| s.id != 1).collect();
        order.sort_by(|a, b| a.center.y.total_cmp(&b.center.y));
        assert_eq!(order.iter().map(|s| s.id).collect::<Vec<_>>(), vec![3, 2, 4], "ordered by where they sat");
        let gap = |a: &Shape, b: &Shape| b.bounds().min.y - a.bounds().max.y;
        assert!((gap(order[0], order[1]) - LIST_GAP).abs() < 0.01 && (gap(order[1], order[2]) - LIST_GAP).abs() < 0.01);
        assert!(order.iter().all(|s| (s.center.x - p.shape(1).unwrap().center.x).abs() < 0.01), "centered in the list");
        assert!(p.shape(1).unwrap().bounds().contains_rect(order[2].bounds()), "the container fits them");
        let (y0, y1) = (order[0].center.y, order[1].center.y);
        assert!(!p.fit_containers(), "tidy stays tidy");
        // A new shape dropped between the first two joins there; the list grows to take it.
        let mut s = Shape::new(5, ShapeKind::Rectangle, pos2(300.0, (y0 + y1) / 2.0 + 3.0));
        s.size = vec2(80.0, 40.0);
        p.shapes.push(s);
        let before = p.shape(1).unwrap().size.y;
        assert!(p.fit_containers());
        let mut order: Vec<&Shape> = p.shapes.iter().filter(|s| s.id != 1).collect();
        order.sort_by(|a, b| a.center.y.total_cmp(&b.center.y));
        assert_eq!(order.iter().map(|s| s.id).collect::<Vec<_>>(), vec![3, 5, 2, 4]);
        assert!(p.shape(1).unwrap().size.y > before);
        // Taking the list away leaves an ordinary container that no longer moves things.
        p.shape_mut(1).unwrap().data.clear();
        p.shape_mut(2).unwrap().center.x += 20.0;
        let x = p.shape(2).unwrap().center.x;
        p.fit_containers();
        assert_eq!(p.shape(2).unwrap().center.x, x);
    }

    #[test]
    fn a_horizontal_list_runs_left_to_right() {
        let mut p = Page::new("P".into());
        let mut c = Shape::new(1, ShapeKind::Container, pos2(300.0, 200.0));
        c.size = vec2(400.0, 120.0);
        c.data.push(DataField { label: LIST_FIELD.into(), value: "Horizontal".into() });
        p.shapes.push(c);
        for (id, x) in [(2u64, 360.0f32), (3, 240.0)] {
            let mut s = Shape::new(id, ShapeKind::Rectangle, pos2(x, 210.0));
            s.size = vec2(60.0, 40.0);
            p.shapes.push(s);
        }
        assert!(p.fit_containers());
        assert!(p.shape(3).unwrap().center.x < p.shape(2).unwrap().center.x);
        assert!((p.shape(2).unwrap().bounds().min.x - p.shape(3).unwrap().bounds().max.x - LIST_GAP).abs() < 0.01);
        assert!((p.shape(2).unwrap().center.y - p.shape(3).unwrap().center.y).abs() < 0.01);
    }
}

