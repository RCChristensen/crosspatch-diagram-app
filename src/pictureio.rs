// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Pictures in and out (high-resolution PNG, copy as picture, paste and drop pictures)
//! and the Excel workbook of network reports.

use crate::app::*;
use crate::export;
use crate::datalink::parse_csv;
use crate::netdocs::{cable_csv, expected_neighbors_csv, inventory_csv};
use crate::model::*;
use crate::xlsx::{self, Sheet};
use eframe::egui::{self, Pos2, Rect, pos2, vec2};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

/// PNG quality choices: (label, scale where 1.0 = 96 dpi).
pub const PNG_SCALES: [(&str, f32); 4] = [("Screen (96 dpi)", 1.0), ("Good (192 dpi)", 2.0), ("Print (288 dpi)", 3.0), ("Very high (384 dpi)", 4.0)];

pub(crate) const PICTURE_EXTS: [&str; 7] = ["png", "jpg", "jpeg", "gif", "bmp", "svg", "svgz"];

/// Shape data of every shape as CSV (page, shape type, text, then one column per field).
pub fn shape_data_csv(doc: &Document) -> String {
    let mut labels: Vec<String> = Vec::new();
    for p in &doc.pages {
        for s in &p.shapes {
            for d in &s.data {
                if !labels.contains(&d.label) {
                    labels.push(d.label.clone());
                }
            }
        }
    }
    let q = |v: &str| format!("\"{}\"", v.replace('"', "\"\""));
    let mut out = String::from("Page,Shape,Text");
    for l in &labels {
        out.push(',');
        out.push_str(&q(l));
    }
    out.push('\n');
    for p in &doc.pages {
        for s in p.shapes.iter().filter(|s| !s.data.is_empty() || !s.text.is_empty()) {
            out.push_str(&format!("{},{},{}", q(&p.name), q(s.kind.label()), q(&s.text.replace('\n', " "))));
            for l in &labels {
                let v = s.data.iter().find(|d| &d.label == l).map(|d| d.value.as_str()).unwrap_or("");
                out.push(',');
                out.push_str(&q(v));
            }
            out.push('\n');
        }
    }
    out
}

/// Every page as one web page: a contents list at the top, then each page as a sharp, zoomable picture.
pub fn web_page(doc: &Document) -> String {
    let esc = |s: &str| crate::limits::xml_clean(s).replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let mut out = String::from("<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><title>Network diagram</title><style>body{font-family:Helvetica,Arial,sans-serif;margin:24px;color:#222}h2{margin:32px 0 8px}svg{max-width:100%;height:auto;border:1px solid #ccc;background:#fff}nav a{margin-right:14px}</style></head><body>\n<h1>Network diagram</h1>\n");
    if doc.pages.len() > 1 {
        out.push_str("<nav>");
        for (i, p) in doc.pages.iter().enumerate() {
            out.push_str(&format!("<a href=\"#page-{}\">{}</a>", i + 1, esc(&p.name)));
        }
        out.push_str("</nav>\n");
    }
    for (i, p) in doc.pages.iter().enumerate() {
        let svg = export::page_to_svg(p, &doc.images);
        let svg = svg.find("<svg").map(|at| &svg[at..]).unwrap_or(&svg);
        // Shapes that link to another page of the drawing, or to a web or ssh address, are clickable: a see-through box over each.
        let svg = match svg.rfind("</svg>") {
            Some(end) => format!("{}{}{}", &svg[..end], link_boxes(doc, p), &svg[end..]),
            None => svg.to_string(),
        };
        out.push_str(&format!("<section id=\"page-{}\"><h2>{}</h2>\n{}\n</section>\n", i + 1, esc(&p.name), svg));
    }
    out.push_str("</body></html>\n");
    out
}

/// Clickable boxes for the shapes of a page that have a link: a page link goes to that page's section of the web page, an address
/// opens in a new tab (only addresses the app itself would open: web, ssh and mail).
pub fn link_boxes(doc: &Document, page: &Page) -> String {
    let esc = |s: &str| crate::limits::xml_clean(s).replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let mut out = String::new();
    for s in page.shapes.iter().filter(|s| !page.layer_hidden(s.layer)) {
        let target = if let Some(url) = s.link_url.as_ref().filter(|u| crate::pagelinks::allowed_url(u)) {
            Some((esc(url), true))
        } else {
            s.page_link.as_ref().and_then(|name| doc.pages.iter().position(|p| &p.name == name)).map(|i| (format!("#page-{}", i + 1), false))
        };
        let Some((href, external)) = target else { continue };
        let b = s.bounds();
        out.push_str(&format!(
            "<a href=\"{href}\"{}><rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"#000\" fill-opacity=\"0\" style=\"cursor:pointer\"><title>{}</title></rect></a>",
            if external { " target=\"_blank\" rel=\"noopener noreferrer\"" } else { "" },
            b.min.x,
            b.min.y,
            b.width(),
            b.height(),
            esc(s.text.lines().next().unwrap_or("")),
        ));
    }
    out
}

/// The three report tables as workbook sheets.
pub fn workbook_sheets(doc: &Document) -> Vec<Sheet> {
    let mut sheets = vec![
        Sheet { name: "Cable list".into(), rows: parse_csv(&cable_csv(doc).0) },
        Sheet { name: "Expected neighbors".into(), rows: parse_csv(&expected_neighbors_csv(doc).0) },
        Sheet { name: "Inventory".into(), rows: parse_csv(&inventory_csv(doc)) },
        Sheet { name: "Shape data".into(), rows: parse_csv(&shape_data_csv(doc)) },
    ];
    // Racks, when the drawing has any: what is in every U.
    let racks = crate::rack::rack_rows(doc);
    if racks.len() > 1 {
        sheets.push(Sheet { name: "Racks".into(), rows: racks });
    }
    sheets
}

fn hash_bytes(b: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    b.hash(&mut h);
    h.finish()
}

/// An address (or other shape data value) being edited where it is shown on the page.
#[derive(Clone, Debug)]
pub struct DataEdit {
    pub shape: u64,
    pub label: String,
    pub text: String,
    pub focused: bool,
}

impl App {
    /// A PDF of just the page on screen.
    pub fn export_pdf_page(&mut self) {
        self.stamp_title_blocks();
        let stem = self.doc_title().trim_start_matches(SYM_DOT).trim().to_string();
        let Some(path) = crate::dialog::FileDialog::new().add_filter("PDF document", &["pdf"]).set_file_name(format!("{stem} - {}.pdf", self.cur().name)).save_file() else { return };
        let mut one = self.output_doc();
        one.pages = vec![one.pages[self.page].clone()];
        match crate::pdf::write(&one, &path) {
            Ok(()) => self.status = format!("Exported the page {} as a PDF", self.cur().name),
            Err(e) => self.status = format!("Couldn't export: {e}"),
        }
    }

    // ---- Editing shape data where it's shown -------------------------------------------

    pub fn start_data_edit(&mut self, shape: u64, label: &str) {
        let Some(value) = self.cur().shape(shape).and_then(|s| s.data.iter().find(|d| d.label == label)).map(|d| d.value.clone()) else { return };
        self.commit_edit();
        self.selection = vec![Sel::Shape(shape)];
        self.data_edit = Some(DataEdit { shape, label: label.to_string(), text: value, focused: false });
    }

    /// Store the edited value (one undo step).
    pub fn commit_data_edit(&mut self) {
        let Some(e) = self.data_edit.take() else { return };
        let unchanged = self.cur().shape(e.shape).and_then(|s| s.data.iter().find(|d| d.label == e.label)).is_none_or(|d| d.value == e.text);
        if unchanged {
            return;
        }
        self.checkpoint();
        if let Some(d) = self.cur_mut().shape_mut(e.shape).and_then(|s| s.data.iter_mut().find(|d| d.label == e.label)) {
            d.value = e.text.trim().to_string();
        }
        self.sync_stack_mates(e.shape);
        self.status = format!("Changed {} to {}", e.label, e.text.trim());
    }

    /// The members of a switch stack drawn as separate boxes are one device: whatever is entered on one
    /// (IP address, model...) is entered on all of them. Members share a "Stack" data field with the stack's name.
    pub fn sync_stack_mates(&mut self, id: u64) {
        let Some(src) = self.cur().shape(id) else { return };
        let Some(stack) = src.data.iter().find(|d| d.label == "Stack").map(|d| d.value.clone()).filter(|v| !v.is_empty()) else { return };
        // Each member keeps its own name and its own place in the stack.
        let shared: Vec<DataField> = src.data.iter().filter(|d| !matches!(d.label.as_str(), "Hostname" | "Stack")).cloned().collect();
        for s in &mut self.cur_mut().shapes {
            if s.id == id || !s.data.iter().any(|d| d.label == "Stack" && d.value == stack) {
                continue;
            }
            for f in &shared {
                match s.data.iter_mut().find(|d| d.label == f.label) {
                    Some(d) => d.value = f.value.clone(),
                    None => s.data.push(f.clone()),
                }
            }
        }
    }

    /// Turn one switch (or any device) into a stack of `n`: a picture shape becomes `n` pictures one under
    /// the other, grouped; a plain shape gets an outline and a small "Nx" note.
    pub fn make_stack(&mut self, id: u64, n: usize) {
        let n = n.clamp(2, 12);
        let Some(src) = self.cur().shape(id).cloned() else { return };
        let name = src.data.iter().find(|d| d.label == "Hostname" && !d.value.trim().is_empty()).map(|d| d.value.clone()).or_else(|| Some(src.text.lines().next().unwrap_or("").trim().to_string()).filter(|t| !t.is_empty())).unwrap_or_else(|| src.kind.label().to_string());
        self.checkpoint();
        let gid = self.doc.alloc_id();
        let mut ids = vec![id];
        let picture = !src.images.is_empty() || !src.paths.is_empty() || src.kind == ShapeKind::Custom;
        if picture {
            let step = src.size.y + 4.0;
            let mut copies: Vec<Shape> = Vec::new();
            for k in 1..n {
                let mut c = src.clone();
                c.id = self.doc.alloc_id();
                c.center = src.center + vec2(0.0, step * k as f32);
                // The name goes under the bottom picture.
                c.text = if k == n - 1 { src.text.clone() } else { String::new() };
                copies.push(c);
            }
            for c in &copies {
                ids.push(c.id);
            }
            self.cur_mut().shapes.extend(copies);
            for sid in ids.clone() {
                let last = *ids.last().unwrap();
                if let Some(s) = self.cur_mut().shape_mut(sid) {
                    s.group = Some(gid);
                    if sid != last {
                        s.text.clear();
                    }
                    match s.data.iter_mut().find(|d| d.label == "Stack") {
                        Some(d) => d.value = name.clone(),
                        None => s.data.push(DataField { label: "Stack".into(), value: name.clone() }),
                    }
                }
            }
        } else {
            let mut frame = Shape::new(self.doc.alloc_id(), ShapeKind::Rectangle, src.center);
            frame.size = src.size + vec2(16.0, 16.0);
            frame.style.no_fill = true;
            frame.style.line = egui::Color32::from_gray(0x80);
            frame.style.line_width = 1.5;
            frame.text.clear();
            frame.group = Some(gid);
            let mut note = Shape::new(self.doc.alloc_id(), ShapeKind::Text, src.center + vec2(src.size.x / 2.0 - 17.0, -src.size.y / 2.0 + 10.0));
            note.size = vec2(34.0, 16.0);
            note.text = format!("{n}x");
            note.style.font_size = 10.0;
            note.style.bold = true;
            note.style.text_color = egui::Color32::from_gray(0x50);
            note.group = Some(gid);
            let (fid, nid) = (frame.id, note.id);
            let page = self.cur_mut();
            // The outline goes behind the device, the note on top.
            let at = page.shapes.iter().position(|s| s.id == id).unwrap_or(0);
            page.shapes.insert(at, frame);
            page.shapes.push(note);
            if let Some(s) = page.shape_mut(id) {
                s.group = Some(gid);
            }
            ids.extend([fid, nid]);
        }
        self.selection = ids.into_iter().map(Sel::Shape).collect();
        self.status = format!("{name} is now a stack of {n}");
    }

    /// The little text box over the value being edited. Enter or clicking away keeps the change; Esc drops it.
    pub fn data_edit_ui(&mut self, ctx: &egui::Context) {
        let Some(edit) = self.data_edit.clone() else { return };
        let Some(shape) = self.cur().shape(edit.shape) else {
            self.data_edit = None;
            return;
        };
        let (at, w) = crate::datalink::data_anchor_in(self.cur(), shape);
        let origin = self.canvas_rect.min + self.pan;
        let top_left = origin + at.to_vec2() * self.zoom;
        let width = (w * self.zoom).clamp(150.0, 260.0);
        let mut text = edit.text.clone();
        let mut focused = edit.focused;
        let (mut keep, mut cancel) = (false, false);
        egui::Area::new(egui::Id::unique("data-edit")).order(egui::Order::Foreground).fixed_pos(top_left - vec2(0.0, 2.0)).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).inner_margin(egui::Margin::same(4)).show(ui, |ui| {
                ui.label(egui::RichText::new(format!("{} (Enter to keep, Esc to cancel)", edit.label)).size(10.0).color(egui::Color32::from_gray(100)));
                let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(width));
                if !focused {
                    r.request_focus();
                    focused = true;
                }
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    cancel = true;
                } else if r.lost_focus() {
                    keep = true;
                }
            });
        });
        if let Some(e) = &mut self.data_edit {
            e.text = text;
            e.focused = focused;
        }
        if cancel {
            self.data_edit = None;
        } else if keep {
            self.commit_data_edit();
        }
    }

    // ---- PNG export ------------------------------------------------------------------

    /// Render the current page straight to a PNG at the chosen resolution.
    pub fn export_png_to(&mut self, path: PathBuf) {
        let scale = self.png_scale;
        let out = self.output_doc();
        // Only when asked for: the whole drawing rides inside the picture, readable by anyone who has it.
        let embedded = if self.png_embed { Some(crate::pngdoc::pack(&self.doc)) } else { None };
        let result = export::render_page(&out.pages[self.page], &out.images, scale).and_then(|img| {
            let packed = embedded.transpose()?;
            let bytes = export::encode_png_with(&img, 96.0 * scale, packed.as_deref())?;
            std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
            Ok((img.width(), img.height()))
        });
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        match result {
            Ok((w, h)) if self.png_embed => self.status = format!("Saved {name} ({w} \u{D7} {h} px) \u{2014} the drawing is inside it: open the picture to get it back, and anyone who has the picture can read the drawing's details"),
            Ok((w, h)) => self.status = format!("Saved {name} ({w} \u{D7} {h} px)"),
            Err(e) => self.status = format!("Couldn't save {name}: {e}"),
        }
    }

    /// The page as a JPEG, GIF or TIFF picture at the chosen resolution (a white background, no transparency).
    pub fn export_image_as(&mut self, path: PathBuf, format: image::ImageFormat) {
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
        let scale = self.png_scale;
        let out = self.output_doc();
        let result = export::render_page(&out.pages[self.page], &out.images, scale).and_then(|img| {
            let rgb = image::DynamicImage::ImageRgba8(img).to_rgb8();
            let (w, h) = (rgb.width(), rgb.height());
            match format {
                image::ImageFormat::Jpeg => {
                    let file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
                    image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(file), 92).encode_image(&rgb).map_err(|e| e.to_string())?;
                }
                f => image::DynamicImage::ImageRgb8(rgb).save_with_format(&path, f).map_err(|e| e.to_string())?,
            }
            Ok((w, h))
        });
        match result {
            Ok((w, h)) => self.status = format!("Saved {name} ({w} \u{D7} {h} px)"),
            Err(e) => self.status = format!("Couldn't save {name}: {e}"),
        }
    }

    // ---- Copy as picture -----------------------------------------------------------------

    /// A picture of the selection (or of the whole page when nothing is selected).
    pub fn picture_of_selection(&self, scale: f32) -> Result<image::RgbaImage, String> {
        let (shapes, conns) = (self.selected_shapes(), self.selected_conns());
        let page = self.cur();
        if shapes.is_empty() && conns.is_empty() {
            return export::render_page(page, &self.doc.images, scale);
        }
        let mut p2 = page.clone();
        // Connectors keep their ends where they were, even if the shape at one end isn't copied.
        let ends: Vec<(u64, Pos2, Pos2)> = page.connectors.iter().map(|c| {
            let ((a, _), (b, _)) = page.connector_ends(c);
            (c.id, a, b)
        }).collect();
        p2.shapes.retain(|s| shapes.contains(&s.id));
        let glued_in = |e: &End| e.glued_shape().is_none_or(|s| shapes.contains(&s));
        p2.connectors.retain(|c| conns.contains(&c.id) || (glued_in(&c.from) && glued_in(&c.to) && !matches!((c.from, c.to), (End::Free(_), End::Free(_)))));
        for c in &mut p2.connectors {
            let (_, a, b) = *ends.iter().find(|e| e.0 == c.id).unwrap();
            if !glued_in(&c.from) {
                c.from = End::Free(a);
            }
            if !glued_in(&c.to) {
                c.to = End::Free(b);
            }
        }
        p2.show_legend = false;
        p2.title_block = None;
        p2.comments.clear();
        let mut bounds = Rect::NOTHING;
        for s in &p2.shapes {
            bounds = bounds.union(s.bounds());
        }
        for (_, path) in p2.connector_paths() {
            for q in path {
                bounds.extend_with(q);
            }
        }
        if !bounds.is_positive() {
            return export::render_page(page, &self.doc.images, scale);
        }
        let img = export::render_page(&p2, &self.doc.images, scale)?;
        Ok(export::crop_to(&img, bounds.expand(8.0), scale))
    }

    /// Put a picture of the selection (or page) on the Mac clipboard for Word, PowerPoint, mail...
    pub fn copy_as_picture(&mut self) {
        let page = self.selection.is_empty();
        match self.picture_of_selection(2.0) {
            // (Tests and the random-click hunts never put anything on the real clipboard: it would replace what the person last copied.)
            Ok(_) if cfg!(test) => self.status = if page { "Copied the page as a picture \u{2014} paste it into Word, PowerPoint or an email".into() } else { "Copied the selection as a picture \u{2014} paste it into Word, PowerPoint or an email".into() },
            Ok(img) => {
                let (w, h) = (img.width() as usize, img.height() as usize);
                let data = arboard::ImageData { width: w, height: h, bytes: std::borrow::Cow::Owned(img.into_raw()) };
                match arboard::Clipboard::new().and_then(|mut c| c.set_image(data)) {
                    Ok(()) => {
                        // Our own picture on the clipboard shouldn't be pasted back as a new picture.
                        self.note_clipboard_image();
                        self.status = if page { "Copied the page as a picture \u{2014} paste it into Word, PowerPoint or an email".into() } else { "Copied the selection as a picture \u{2014} paste it into Word, PowerPoint or an email".into() };
                    }
                    Err(e) => self.status = format!("Couldn't use the clipboard: {e}"),
                }
            }
            Err(e) => self.status = format!("Couldn't make the picture: {e}"),
        }
    }

    // ---- Pictures onto the page ------------------------------------------------------

    /// The page point at the middle of what's visible.
    pub fn view_center_page(&self) -> Pos2 {
        let size = self.cur().size();
        if !self.canvas_rect.is_positive() || self.zoom <= 0.0 {
            return pos2(size.x / 2.0, size.y / 2.0);
        }
        let p = ((self.canvas_rect.center() - (self.canvas_rect.min + self.pan)) / self.zoom).to_pos2();
        pos2(p.x.clamp(0.0, size.x), p.y.clamp(0.0, size.y))
    }

    /// Add picture file bytes (PNG, JPG, GIF, BMP, SVG) as a shape; returns its id.
    pub fn insert_picture(&mut self, name: &str, bytes: Vec<u8>, at: Option<Pos2>) -> Option<u64> {
        let Some(item) = crate::stencils::picture_item(Path::new(name), bytes) else {
            self.status = format!("Couldn't read the picture {name}");
            return None;
        };
        self.checkpoint();
        for (k, v) in item.images {
            self.doc.images.entry(k).or_insert(v);
        }
        let id = self.doc.alloc_id();
        let mut s = item.shape;
        // Stencil icons are 72 px; pictures keep their proportions at up to 480 px.
        let ratio = s.size.x / s.size.y.max(1.0);
        let px = image_pixels(&self.doc, &s).unwrap_or(vec2(240.0, 240.0 / ratio));
        let k = (480.0 / px.x.max(px.y)).min(1.0);
        s.size = vec2((px.x * k).max(24.0), (px.y * k).max(24.0));
        s.text_below = false;
        s.text.clear();
        s.id = id;
        s.center = at.unwrap_or_else(|| self.view_center_page());
        self.cur_mut().shapes.push(s);
        self.selection = vec![Sel::Shape(id)];
        self.status = format!("Added the picture {name}");
        Some(id)
    }

    /// Insert > Picture: choose a picture file.
    pub fn insert_picture_dialog(&mut self) {
        let Some(p) = crate::dialog::FileDialog::new().set_title("Choose a picture").add_filter("Pictures", &PICTURE_EXTS).pick_file() else { return };
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if std::fs::metadata(&p).is_ok_and(|m| m.len() > crate::limits::MAX_PART_BYTES) {
            self.status = format!("{name} is too large to insert");
            return;
        }
        match std::fs::read(&p) {
            Ok(b) => {
                self.insert_picture(&name, b, None);
            }
            Err(e) => self.status = format!("Couldn't read {name}: {e}"),
        }
    }

    /// Remember which picture is on the clipboard right now, so an older one isn't pasted by mistake.
    pub fn note_clipboard_image(&mut self) {
        self.clip_image_seen = arboard::Clipboard::new().and_then(|mut c| c.get_image()).ok().map(|i| hash_bytes(&i.bytes));
    }

    /// Cmd-V: a new picture from the clipboard if there is one, otherwise the shapes copied in the app.
    pub fn paste_from_clipboard(&mut self) {
        // (Tests never look at the real clipboard: whatever you last copied would change their result.)
        // Nothing has been copied anywhere since the app started: what is on the clipboard is left over from before (an old picture would otherwise be
        // pasted into a fresh window), so only the shapes copied inside the app count.
        let img = if cfg!(test) || self.clipboard_predates_launch() { None } else { arboard::Clipboard::new().and_then(|mut c| c.get_image()).ok() };
        if let Some(img) = img {
            // A picture of tens of millions of pixels would take gigabytes to re-encode and could freeze the window: it is refused, not pasted.
            if crate::limits::clipboard_picture_too_big(img.width, img.height) {
                self.status = format!("The picture on the clipboard is too large to paste (more than {} million pixels)", crate::limits::MAX_CLIPBOARD_PIXELS / 1_000_000);
                return;
            }
            let h = hash_bytes(&img.bytes);
            let internal_empty = self.clipboard.0.is_empty() && self.clipboard.1.is_empty();
            if self.clip_image_seen != Some(h) || internal_empty {
                self.clip_image_seen = Some(h);
                if let Some(rgba) = image::RgbaImage::from_raw(img.width as u32, img.height as u32, img.bytes.into_owned()) {
                    let mut png = std::io::Cursor::new(Vec::new());
                    if rgba.write_to(&mut png, image::ImageFormat::Png).is_ok() {
                        self.insert_picture("Pasted picture.png", png.into_inner(), None);
                        return;
                    }
                }
            }
        }
        // Text copied in another app after the last copy here comes in as a text box, instead of the older shapes being pasted over it.
        if !cfg!(test) && !self.clipboard_predates_launch() {
            let outside = arboard::Clipboard::new().and_then(|mut c| c.get_text()).ok();
            if outside.is_some_and(|t| self.paste_outside_text(&t)) {
                return;
            }
        }
        self.paste();
    }

    /// True while the Mac's clipboard has not changed since this run started.
    pub fn clipboard_predates_launch(&self) -> bool {
        self.clip_count_at_launch.is_some_and(|c| crate::macwin::clipboard_change_count() == Some(c))
    }

    /// Text that is on the clipboard from somewhere else (not the words this app put there itself): a new text box in the middle of the view.
    pub fn paste_outside_text(&mut self, text: &str) -> bool {
        if text.trim().is_empty() || self.clip_text_ours.as_deref() == Some(text) {
            return false;
        }
        let words: String = text.chars().take(5000).collect();
        let lines = words.lines().count().clamp(1, 30) as f32;
        let at = self.view_center_page();
        let id = self.add_shape(ShapeKind::Text, at);
        if let Some(s) = self.cur_mut().shape_mut(id) {
            s.text = words;
            s.size = vec2(260.0, 14.0 * lines + 16.0);
        }
        self.selection = vec![Sel::Shape(id)];
        self.status = "Pasted the text from the clipboard as a text box".into();
        true
    }

    /// Files dropped on the window: drawings open, pictures land on the page.
    pub fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let files = ctx.input(|i| i.raw.dropped_files.clone());
        if files.is_empty() {
            return;
        }
        let at = ctx.input(|i| i.pointer.hover_pos()).filter(|p| self.canvas_rect.contains(*p)).map(|p| ((p - (self.canvas_rect.min + self.pan)) / self.zoom).to_pos2());
        for f in files {
            let path = f.path().to_path_buf();
            let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if PICTURE_EXTS.contains(&ext.as_str()) {
                match f.bytes() {
                    Ok(b) => {
                        self.insert_picture(&name, b, at);
                    }
                    Err(e) => self.status = format!("Couldn't read {name}: {e}"),
                }
            } else if matches!(ext.as_str(), "vsdx" | "vsdm" | "vstx" | "vsd" | "vdx" | "vtx" | "diagram" | "json" | "vssx" | "vss" | "vsx" | "zip" | "drawio" | "xml") {
                if ext == "zip" {
                    self.import_stencils(vec![path]);
                } else {
                    self.open_path(path);
                }
            }
        }
    }

    // ---- Excel -------------------------------------------------------------------------

    pub fn export_excel(&mut self) {
        let stem = self.doc_title().trim_start_matches(SYM_DOT).trim().to_string();
        let Some(path) = crate::dialog::FileDialog::new().add_filter("Excel workbook", &["xlsx"]).set_file_name(format!("{stem} network reports.xlsx")).save_file() else { return };
        let sheets = workbook_sheets(&self.doc);
        let rows: usize = sheets.iter().map(|s| s.rows.len().saturating_sub(1)).sum();
        match xlsx::write(&path, &sheets) {
            Ok(()) => self.status = format!("Saved an Excel workbook with cable list, inventory and shape data ({rows} rows)"),
            Err(e) => self.status = format!("Couldn't save the workbook: {e}"),
        }
    }
}

/// Pixel size of the first picture in a shape (at one page pixel per picture pixel).
fn image_pixels(doc: &Document, s: &Shape) -> Option<egui::Vec2> {
    use base64::Engine;
    let key = &s.images.first()?.key;
    let bytes = base64::engine::general_purpose::STANDARD.decode(doc.images.get(key)?).ok()?;
    let img = crate::limits::decode_picture(&bytes)?;
    Some(vec2(img.width() as f32, img.height() as f32))
}

#[cfg(test)]
mod link_tests {
    use super::*;
    use eframe::egui::pos2;

    #[test]
    fn linked_shapes_are_clickable_in_the_web_page_and_unsafe_addresses_are_not() {
        let mut doc = Document::blank();
        doc.pages.push(Page::new("Second".to_string()));
        let (a, b, c) = (doc.alloc_id(), doc.alloc_id(), doc.alloc_id());
        let mut sa = Shape::new(a, ShapeKind::Rectangle, pos2(100.0, 100.0));
        sa.link_url = Some("https://example.com/a?x=1&y=2".into());
        sa.text = "Docs".into();
        let mut sb = Shape::new(b, ShapeKind::Rectangle, pos2(300.0, 100.0));
        sb.page_link = Some("Second".into());
        let mut sc = Shape::new(c, ShapeKind::Rectangle, pos2(500.0, 100.0));
        sc.link_url = Some("javascript:alert(1)".into());
        doc.pages[0].shapes.extend([sa, sb, sc]);
        let html = web_page(&doc);
        assert!(html.contains("href=\"https://example.com/a?x=1&amp;y=2\" target=\"_blank\" rel=\"noopener noreferrer\""), "{html}");
        assert!(html.contains("href=\"#page-2\"") && !html.contains("javascript:"));
        assert_eq!(html.matches("<a href=\"").count(), 2 + 2, "two links plus the two page names in the navigation");
    }
}
