//! After stencils are imported, ask where they should go in the Shapes panel: leave them loose, in a new folder, or in a folder that is already there. (Stencils that
//! already landed in a vendor folder by their name are not asked about.)

use crate::app::*;
use eframe::egui::{self, RichText};

/// The question being asked about stencils just imported.
#[derive(Clone, Debug, Default)]
pub struct ImportFolderAsk {
    pub names: Vec<String>,
    /// 0: leave them loose, 1: a new folder, 2 and up: the folder at that place in the list, plus two.
    pub choice: usize,
    pub new_name: String,
    /// The tidy-up that files stencils by their vendor name has had a frame to run, so the names still loose are the ones worth asking about.
    pub seen: bool,
}

impl App {
    /// Start asking about these just-imported stencils.
    pub fn ask_import_folder(&mut self, names: Vec<String>) {
        if names.is_empty() {
            return;
        }
        // A good first guess for a new folder: what the stencils have in common at the start of their names (a vendor), else the first name's first word.
        let first = names[0].clone();
        let guess = first.split([':', ' ', '-', '_']).next().unwrap_or("").trim().to_string();
        let choice = self.folders.folders.iter().position(|f| !guess.is_empty() && f.name.eq_ignore_ascii_case(&guess)).map_or(0, |i| i + 2);
        self.import_folder_ask = Some(ImportFolderAsk { names, choice, new_name: guess, seen: false });
    }

    /// Put the stencils in the chosen place. Returns how many were put in a folder.
    pub fn apply_import_folder(&mut self, ask: &ImportFolderAsk) -> usize {
        let target = match ask.choice {
            0 => None,
            1 => {
                let name = ask.new_name.trim();
                (!name.is_empty()).then(|| self.folders.add(name))
            }
            k => Some(k - 2).filter(|i| *i < self.folders.folders.len()),
        };
        let Some(i) = target else { return 0 };
        for n in &ask.names {
            self.folders.assign(n, Some(i));
        }
        self.folders.save();
        ask.names.len()
    }

    pub fn import_folder_ui(&mut self, ctx: &egui::Context) {
        let Some(mut ask) = self.import_folder_ask.take() else { return };
        // Only the stencils that are still loose, and still there.
        ask.names.retain(|n| self.folders.folder_of(n).is_none() && self.custom_stencils.iter().any(|s| &s.name == n));
        if ask.names.is_empty() {
            return;
        }
        if !ask.seen {
            ask.seen = true;
            self.import_folder_ask = Some(ask);
            ctx.request_repaint();
            return;
        }
        let (mut apply, mut skip) = (false, false);
        let mut open = true;
        crate::app::window("Put the new stencils in a folder").open(&mut open).collapsible(false).resizable(false).default_width(400.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            let shown: Vec<&str> = ask.names.iter().take(4).map(|s| s.as_str()).collect();
            let more = ask.names.len().saturating_sub(4);
            let list = if more > 0 { format!("{}, +{more}", shown.join(", ")) } else { shown.join(", ") };
            ui.label(RichText::new(crate::locale::tf("{} new stencil(s): {}", &[&ask.names.len(), &list])).size(12.0));
            ui.add_space(6.0);
            ui.radio_value(&mut ask.choice, 0, &*crate::locale::t("Leave them loose in the Shapes panel"));
            ui.horizontal(|ui| {
                ui.radio_value(&mut ask.choice, 1, &*crate::locale::t("A new folder named"));
                let r = ui.add(egui::TextEdit::singleline(&mut ask.new_name).desired_width(170.0));
                if r.changed() {
                    ask.choice = 1;
                }
            });
            for (i, f) in self.folders.folders.iter().enumerate() {
                ui.radio_value(&mut ask.choice, i + 2, crate::locale::tf("The folder {}", &[&f.name]));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.add(primary_button(&*crate::locale::t("Move them"))).clicked() {
                    apply = true;
                }
                if ui.button(&*crate::locale::t("Not now")).clicked() {
                    skip = true;
                }
            });
        });
        if apply {
            let n = self.apply_import_folder(&ask);
            if n > 0 {
                self.status = crate::locale::tf("Put {} stencil(s) in a folder", &[&n]);
            }
        } else if !skip && open {
            self.import_folder_ask = Some(ask);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folders::Folder;
    use crate::stencils::CustomStencil;

    fn app_with(names: &[&str]) -> App {
        let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
        app.custom_stencils = names.iter().map(|n| CustomStencil { name: n.to_string(), items: vec![], bundled: false }).collect();
        app.custom_open = vec![false; names.len()];
        app
    }

    #[test]
    fn imported_stencils_can_go_in_a_new_folder_an_existing_one_or_stay_loose() {
        let mut app = app_with(&["Dell PowerEdge MX", "Dell PowerEdge FX", "Pure Storage FlashArray"]);
        app.folders.folders = vec![Folder { name: "Dell".into(), members: vec![], open: false }, Folder { name: "Mine".into(), members: vec![], open: false }];
        // The first guess is the folder that already has the vendor's name.
        app.ask_import_folder(vec!["Dell PowerEdge MX".into(), "Dell PowerEdge FX".into()]);
        let ask = app.import_folder_ask.clone().unwrap();
        assert_eq!((ask.choice, ask.new_name.as_str()), (2, "Dell"), "the Dell folder is already there");
        assert_eq!(app.apply_import_folder(&ask), 2);
        assert_eq!(app.folders.folder_of("Dell PowerEdge MX"), Some(0));
        // A new folder, named by the person.
        let ask = ImportFolderAsk { names: vec!["Pure Storage FlashArray".into()], choice: 1, new_name: "Pure".into(), seen: true };
        assert_eq!(app.apply_import_folder(&ask), 1);
        let i = app.folders.folder_of("Pure Storage FlashArray").unwrap();
        assert_eq!(app.folders.folders[i].name, "Pure");
        // An empty new name, or "leave loose", moves nothing.
        let ask = ImportFolderAsk { names: vec!["Dell PowerEdge MX".into()], choice: 1, new_name: "  ".into(), seen: true };
        assert_eq!(app.apply_import_folder(&ask), 0);
        let ask = ImportFolderAsk { names: vec!["Dell PowerEdge MX".into()], choice: 0, new_name: String::new(), seen: true };
        assert_eq!(app.apply_import_folder(&ask), 0);
        assert_eq!(app.folders.folder_of("Dell PowerEdge MX"), Some(0), "still where it was");
        // A folder number that is not there moves nothing.
        let ask = ImportFolderAsk { names: vec!["Dell PowerEdge MX".into()], choice: 99, new_name: String::new(), seen: true };
        assert_eq!(app.apply_import_folder(&ask), 0);
    }

    #[test]
    fn the_question_waits_a_frame_and_only_asks_about_stencils_still_loose() {
        let mut app = app_with(&["Zebra: Printers", "Acme Gadgets"]);
        app.folders.folders = vec![Folder { name: "Zebra".into(), members: vec!["Zebra: Printers".into()], open: false }];
        app.ask_import_folder(vec!["Zebra: Printers".into(), "Acme Gadgets".into()]);
        let ctx = egui::Context::default();
        app.import_folder_ui(&ctx);
        let ask = app.import_folder_ask.clone().unwrap();
        assert_eq!(ask.names, ["Acme Gadgets"], "the one a vendor folder already took is not asked about");
        assert!(ask.seen);
        // Nothing left to ask: the question goes away.
        app.folders.assign("Acme Gadgets", Some(0));
        app.import_folder_ui(&ctx);
        assert!(app.import_folder_ask.is_none());
    }
}
