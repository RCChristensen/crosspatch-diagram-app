//! Containers that grow to fit, data graphics (shape data shown on the page) and
//! spreadsheet links (CSV or Excel rows matched to shapes).

use crate::app::*;
use crate::model::*;
use crate::render::View;
use eframe::egui::{self, Color32, FontId, Painter, Pos2, Rect, RichText, Stroke, pos2, vec2};

impl Page {
    /// Grow containers and swimlanes so the shapes sitting in them fit inside (never shrinks).
    pub fn fit_containers(&mut self) -> bool {
        let mut changed = false;
        let boxes: Vec<(u64, Rect, ShapeKind)> = self.shapes.iter().filter(|s| s.kind.is_container() && s.angle.abs() < 0.01).map(|s| (s.id, s.bounds(), s.kind)).collect();
        for (id, b, kind) in boxes {
            // Members: shapes whose centre lies inside the container.
            let mut need = b;
            for s in self.shapes.iter().filter(|s| s.id != id && !s.kind.is_container() && b.contains(s.center)) {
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
            if need != b {
                if let Some(c) = self.shape_mut(id) {
                    c.center = need.center();
                    c.size = need.size();
                    changed = true;
                }
            }
        }
        changed
    }
}

impl App {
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
        let Some(p) = rfd::FileDialog::new().set_title("Choose a spreadsheet").add_filter("Spreadsheet", &["csv", "xlsx", "xls", "ods"]).pick_file() else { return };
        match read_table(&p) {
            Ok((headers, rows)) => {
                let key = guess_key(&headers);
                self.link.headers = headers;
                self.link.rows = rows;
                self.link.pending = Some(DataLink { path: p.display().to_string(), key_column: key.clone(), match_field: if self.data_labels().contains(&key) { key } else { String::new() } });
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
                let Some(row) = rows.iter().find(|r| r.get(key_ix).is_some_and(|v| v.trim().eq_ignore_ascii_case(&key))) else { continue };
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
        self.doc.data_link = Some(link.clone());
        self.status = format!("Linked data to {matched} shape(s)");
        matched
    }

    pub fn refresh_data(&mut self) {
        let Some(link) = self.doc.data_link.clone() else {
            self.status = "No spreadsheet linked yet \u{2014} use Link Data first".into();
            return;
        };
        match read_table(std::path::Path::new(&link.path)) {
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
        egui::Window::new("Link Data to Shapes").open(&mut open).resizable(false).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            let Some(link) = self.link.pending.as_mut() else { return };
            ui.label(RichText::new(std::path::Path::new(&link.path).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()).strong());
            ui.label(RichText::new(format!("{} rows, {} columns", self.link.rows.len(), self.link.headers.len())).size(11.0).color(Color32::from_gray(110)));
            ui.add_space(6.0);
            egui::Grid::new("linkgrid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                ui.label("Spreadsheet column:");
                egui::ComboBox::from_id_salt("keycol").selected_text(&link.key_column).show_ui(ui, |ui| {
                    for h in &self.link.headers {
                        ui.selectable_value(&mut link.key_column, h.clone(), h);
                    }
                });
                ui.end_row();
                ui.label("matches shape's:");
                let shown = if link.match_field.is_empty() { "Text (label)".to_string() } else { link.match_field.clone() };
                egui::ComboBox::from_id_salt("matchfield").selected_text(shown).show_ui(ui, |ui| {
                    ui.selectable_value(&mut link.match_field, String::new(), "Text (label)");
                    for l in &labels {
                        ui.selectable_value(&mut link.match_field, l.clone(), l);
                    }
                });
                ui.end_row();
            });
            ui.label(RichText::new("Every column of a matching row becomes shape data. Use Refresh Data later to pull in changes.").size(11.0).color(Color32::from_gray(110)));
            ui.add_space(6.0);
            if ui.add(crate::app::primary_button("Link Data")).clicked() {
                apply = true;
            }
        });
        if apply {
            if let Some(link) = self.link.pending.clone() {
                let (h, r) = (self.link.headers.clone(), self.link.rows.clone());
                let n = self.apply_data_link(&link, &h, &r);
                if n > 0 && self.cur().data_graphics.is_empty() {
                    // Show the key column on the diagram straight away.
                    let key = link.key_column.clone();
                    self.cur_mut().data_graphics.push(key);
                }
                open = false;
            }
        }
        self.link.open = open;
    }
}

#[derive(Default)]
pub struct LinkState {
    pub open: bool,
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
pub fn read_table(path: &std::path::Path) -> Result<(Vec<String>, Vec<Vec<String>>), String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut rows: Vec<Vec<String>> = if ext == "csv" || ext == "txt" {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        parse_csv(&String::from_utf8_lossy(&bytes))
    } else {
        use calamine::Reader;
        let mut wb = calamine::open_workbook_auto(path).map_err(|e| e.to_string())?;
        let range = wb.worksheet_range_at(0).ok_or("the workbook has no sheets")?.map_err(|e| e.to_string())?;
        range.rows().map(|r| r.iter().map(|c| c.to_string()).collect()).collect()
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
        // A shape centred inside but sticking out past the right edge.
        p.shapes.push(Shape::new(2, ShapeKind::Rectangle, pos2(380.0, 320.0)));
        assert!(p.fit_containers());
        let cb = p.shape(1).unwrap().bounds();
        assert!(cb.contains_rect(p.shape(2).unwrap().bounds()));
        assert!(!p.fit_containers(), "already fits");
    }
}
