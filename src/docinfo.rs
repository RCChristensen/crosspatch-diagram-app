//! File > Properties: the document's title, author, company, keywords and description. They are saved in the .diagram file and in the .vsdx's own
//! properties (docProps/core.xml and app.xml), where Windows Explorer, the Finder's Get Info and Visio show them, and read back from a .vsdx.

use crate::app::*;
use crate::model::DocInfo;
use eframe::egui::{self, pos2};

impl App {
    /// Open the properties window with the drawing's current properties.
    pub fn open_info(&mut self) {
        self.feat.info_draft = self.doc.info.clone();
        self.feat.info_open = true;
    }

    /// Keep the properties as edited (cleaned: control characters out, each cut to a sensible length). One undo step.
    pub fn apply_info(&mut self, info: &DocInfo) {
        let clean = info.cleaned();
        if clean == self.doc.info {
            return;
        }
        self.checkpoint();
        self.doc.info = clean;
        self.status = "Document properties saved with the drawing".into();
    }

    pub fn info_window(&mut self, ctx: &egui::Context) {
        let mut open = self.feat.info_open;
        let mut apply = false;
        crate::app::window("Document Properties").open(&mut open).resizable(false).default_width(380.0).default_pos(pos2(480.0, 180.0)).show(ctx, |ui| {
            egui::Grid::new("docinfo").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                let d = &mut self.feat.info_draft;
                for (label, text) in [("Title", &mut d.title), ("Author", &mut d.author), ("Company", &mut d.company), ("Keywords", &mut d.keywords)] {
                    ui.label(&*crate::locale::t(label));
                    ui.add(egui::TextEdit::singleline(text).desired_width(260.0));
                    ui.end_row();
                }
                ui.label(&*crate::locale::t("Description"));
                ui.add(egui::TextEdit::multiline(&mut d.description).desired_width(260.0).desired_rows(3));
                ui.end_row();
            });
            if ui.add(crate::app::primary_button(&*crate::locale::t("Save properties"))).clicked() {
                apply = true;
            }
        });
        self.feat.info_open = open;
        if apply {
            let draft = self.feat.info_draft.clone();
            self.apply_info(&draft);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info() -> DocInfo {
        DocInfo { title: "HQ network".into(), author: "A. Author".into(), company: "Acme & Sons".into(), keywords: "network, hq".into(), description: "Core and access <v2>".into() }
    }

    #[test]
    fn properties_are_saved_in_the_vsdx_and_read_back_and_in_the_diagram_file() {
        let mut a = App::with_ctx(&egui::Context::default(), None, Vec::new(), false);
        a.apply_info(&info());
        assert_eq!(a.doc.info, info());
        a.do_undo();
        assert!(a.doc.info.is_empty(), "one undo step");
        a.apply_info(&info());
        let path = std::env::temp_dir().join("ds_docinfo.vsdx");
        crate::vsdx_write::write(&a.doc, &path).unwrap();
        // Visio's own properties parts carry them (escaped).
        let zip_text = {
            let mut z = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
            let mut s = String::new();
            for part in ["docProps/core.xml", "docProps/app.xml"] {
                use std::io::Read;
                z.by_name(part).unwrap().read_to_string(&mut s).unwrap();
            }
            s
        };
        assert!(zip_text.contains("<dc:title>HQ network</dc:title>") && zip_text.contains("<Company>Acme &amp; Sons</Company>") && zip_text.contains("&lt;v2&gt;"), "{zip_text}");
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
        let back = crate::vsdx_read::read(&path).unwrap().doc;
        assert_eq!(back.info, info());
        // A drawing with none writes the old creator and reads back with none; the .diagram file keeps them too.
        let plain = std::env::temp_dir().join("ds_docinfo_plain.vsdx");
        crate::vsdx_write::write(&crate::model::Document::blank(), &plain).unwrap();
        assert!(crate::vsdx_read::read(&plain).unwrap().doc.info.is_empty());
        let json: crate::model::Document = serde_json::from_str(&serde_json::to_string(&a.doc).unwrap()).unwrap();
        assert_eq!(json.info, info());
    }

    #[test]
    fn properties_are_cleaned_and_limited() {
        let long = "x".repeat(2000);
        let c = DocInfo { title: format!("a\u{0}b\u{7}c {long}"), description: "line1\nline2".into(), ..DocInfo::default() }.cleaned();
        assert!(c.title.starts_with("abc ") && c.title.chars().count() <= DocInfo::MAX_CHARS);
        assert_eq!(c.description, "line1\nline2");
        let mut a = App::with_ctx(&egui::Context::default(), None, Vec::new(), false);
        a.apply_info(&DocInfo::default());
        assert!(a.undo.is_empty(), "saving nothing new is not a change");
    }
}
