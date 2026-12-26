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

    /// Say once what moving the built-in vendor stencils into the person's own stencils did.
    pub fn note_stencils_moved(&mut self, report: &crate::stencils::MoveReport) {
        if !report.moved.is_empty() {
            self.import_notice.push(format!(
                "The {} built-in vendor stencils were copied into your own stencils (saved in {}). From now on they are yours: you can rename, move or remove them, and they stay even if a later version of Crosspatch no longer carries them.",
                report.moved.len(),
                crate::stencils::dir().display()
            ));
        }
        if !report.failed.is_empty() {
            self.import_notice.push(format!("These could not be copied into your own stencils and stay built in for now (the copy is tried again next time you start the app): {}", report.failed.join("; ")));
        }
    }

    /// The window that says what an import did (shown until it is closed).
    pub fn import_notice_ui(&mut self, ctx: &egui::Context) {
        if self.import_notice.is_empty() {
            return;
        }
        let (mut close, mut open) = (false, true);
        crate::app::window("Import result").open(&mut open).collapsible(false).resizable(false).default_width(460.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.set_max_width(440.0);
            for line in &self.import_notice {
                ui.label(RichText::new(line).size(12.0));
                ui.add_space(3.0);
            }
            ui.add_space(4.0);
            if ui.add(primary_button(&*crate::locale::t("Close"))).clicked() {
                close = true;
            }
        });
        if close || !open {
            self.import_notice.clear();
        }
    }

    pub fn import_folder_ui(&mut self, ctx: &egui::Context) {
        let Some(mut ask) = self.import_folder_ask.take() else { return };
        // Only the stencils that are still loose, and still there.
        let all_names = ask.names.clone();
        ask.names.retain(|n| self.folders.folder_of(n).is_none() && self.custom_stencils.iter().any(|s| &s.name == n));
        if ask.names.is_empty() {
            // Every new stencil was filed by the vendor in its name: nothing to ask, but say where they went (they would otherwise seem to vanish).
            let filed: Vec<String> = all_names.iter().filter_map(|n| self.folders.folder_of(n).map(|f| format!("{n} (in the folder {})", self.folders.path_of(f)))).collect();
            if !filed.is_empty() {
                let shown: Vec<&str> = filed.iter().take(6).map(|s| s.as_str()).collect();
                self.import_notice.push(format!("Filed by the vendor name, so no question: {}{}", shown.join("; "), if filed.len() > 6 { format!(" and {} more", filed.len() - 6) } else { String::new() }));
            }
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
            for i in 0..self.folders.folders.len() {
                ui.radio_value(&mut ask.choice, i + 2, crate::locale::tf("The folder {}", &[&self.folders.path_of(i)]));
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

    /// A folder holding one small picture, to import as an icon.
    fn icon_folder(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("dpp_into_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        image::RgbaImage::from_pixel(8, 8, image::Rgba([20, 90, 160, 255])).save(dir.join("router.png")).unwrap();
        dir
    }

    #[test]
    fn importing_from_a_folders_right_click_menu_puts_the_new_stencils_straight_in_that_folder() {
        let mut app = app_with(&[]);
        app.folders.folders = vec![Folder { name: "Mine".into(), members: vec![], parent: None, open: false }, Folder { name: "Other".into(), members: vec![], parent: None, open: false }];
        let dir = icon_folder("into");
        let before: Vec<String> = app.custom_stencils.iter().map(|s| s.name.clone()).collect();
        // Into the second folder: no question is asked, the stencil is in that folder, and the folder is opened.
        app.import_stencils_into(vec![dir.join("router.png")], Some(1));
        let added: Vec<String> = app.custom_stencils.iter().map(|s| s.name.clone()).filter(|n| !before.contains(n)).collect();
        assert_eq!(added.len(), 1, "{}", app.status);
        assert!(app.import_folder_ask.is_none(), "the folder was chosen by the right-click, so nothing is asked");
        assert_eq!(app.folders.folder_of(&added[0]), Some(1));
        assert!(app.folders.folders[1].open && app.folders.folders[0].members.is_empty());
        assert!(app.status.contains("Other"), "{}", app.status);
        // The same pictures imported again into the first folder move there (a stencil is in one folder at a time).
        app.import_stencils_into(vec![dir.join("router.png")], Some(0));
        assert_eq!(app.folders.folder_of(&added[0]), Some(0));
        assert!(app.folders.folders[1].members.is_empty());
        // The ordinary Import buttons still ask which folder, and a folder that is no longer there is treated as no choice.
        app.folders.assign(&added[0], None);
        app.import_stencils_into(vec![dir.join("router.png")], Some(7));
        assert!(app.import_folder_ask.is_some(), "no valid folder: the usual question");
        app.import_folder_ask = None;
        app.import_stencils(vec![dir.join("router.png")]);
        assert!(app.import_folder_ask.is_some());
        // Importing a whole folder works the same way.
        app.import_folder_ask = None;
        app.import_stencils_into(vec![dir.clone()], Some(1));
        assert_eq!(app.folders.folder_of(&added[0]), Some(1));
    }

    #[test]
    fn imported_stencils_can_go_in_a_new_folder_an_existing_one_or_stay_loose() {
        let mut app = app_with(&["Dell PowerEdge MX", "Dell PowerEdge FX", "Pure Storage FlashArray"]);
        app.folders.folders = vec![Folder { name: "Dell".into(), members: vec![], parent: None, open: false }, Folder { name: "Mine".into(), members: vec![], parent: None, open: false }];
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
        app.folders.folders = vec![Folder { name: "Zebra".into(), members: vec!["Zebra: Printers".into()], parent: None, open: false }];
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

    /// A folder named like a built-in stencil, holding one picture: importing it makes a stencil with that name.
    fn folder_named(name: &str, tag: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("dpp_named_{tag}_{}", std::process::id()));
        let dir = root.join(name);
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&dir).unwrap();
        image::RgbaImage::from_pixel(8, 8, image::Rgba([200, 30, 30, 255])).save(dir.join("icon.png")).unwrap();
        dir
    }

    #[test]
    fn importing_a_stencil_that_is_already_built_in_says_so_and_moves_it_into_the_chosen_folder() {
        let mut app = app_with(&[]);
        app.custom_stencils = vec![CustomStencil { name: "Dell: Dell EMC".into(), items: vec![], bundled: true }];
        app.custom_open = vec![false];
        app.folders.folders = vec![Folder { name: "Dell".into(), members: vec!["Dell: Dell EMC".into()], parent: None, open: false }, Folder { name: "Mine".into(), members: vec![], parent: None, open: false }];
        let dir = folder_named("Dell EMC", "builtin");
        // The ordinary Import: nothing new, and a window says where the built-in one already is (the status bar alone was easy to miss).
        app.import_stencils(vec![dir.clone()]);
        assert_eq!(app.custom_stencils.len(), 1, "it was not added a second time");
        assert!(app.import_folder_ask.is_none());
        let text = app.import_notice.join("\n");
        assert!(text.contains("Dell: Dell EMC is already built in") && text.contains("folder Dell") && text.contains("Import files into this folder"), "{text}");
        // Through a folder's right-click menu: the built-in stencil moves into that folder, and the window says so.
        app.import_notice.clear();
        app.import_stencils_into(vec![dir], Some(1));
        assert_eq!(app.folders.folder_of("Dell: Dell EMC"), Some(1));
        assert!(app.folders.folders[0].members.is_empty() && app.folders.folders[1].open);
        let text = app.import_notice.join("\n");
        assert!(text.contains("moved into the folder Mine"), "{text}");
    }

    #[test]
    fn an_import_always_says_what_it_did_even_when_it_found_nothing() {
        let mut app = app_with(&[]);
        app.folders.folders = vec![Folder { name: "Mine".into(), members: vec![], parent: None, open: false }];
        let empty = std::env::temp_dir().join(format!("dpp_empty_import_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&empty);
        std::fs::create_dir_all(&empty).unwrap();
        app.import_stencils(vec![empty]);
        assert!(app.import_notice.iter().any(|l| l.contains("Nothing was found to import")), "{:?}", app.import_notice);
        // New stencils into a folder: the window lists them and the folder.
        app.import_notice.clear();
        let dir = folder_named("Acme Gadgets", "added");
        app.import_stencils_into(vec![dir], Some(0));
        let text = app.import_notice.join("\n");
        assert!(text.contains("Added 1 stencil: Acme Gadgets") && text.contains("Put it in the folder Mine"), "{text}");
        // The ordinary Import of something new asks which folder (no window needed: the question is the answer).
        app.import_notice.clear();
        let dir = folder_named("Other Gadgets", "plain");
        app.import_stencils(vec![dir]);
        assert!(app.import_notice.is_empty() && app.import_folder_ask.is_some());
    }

    #[test]
    fn new_stencils_filed_by_their_vendor_name_are_reported_instead_of_vanishing() {
        let mut app = app_with(&["Zebra: Printers"]);
        app.folders.folders = vec![Folder { name: "Zebra".into(), members: vec!["Zebra: Printers".into()], parent: None, open: false }];
        app.ask_import_folder(vec!["Zebra: Printers".into()]);
        let ctx = egui::Context::default();
        app.import_folder_ui(&ctx);
        assert!(app.import_folder_ask.is_none(), "nothing left to ask");
        assert!(app.import_notice.iter().any(|l| l.contains("Zebra: Printers (in the folder Zebra)")), "{:?}", app.import_notice);
        // The window draws, and closing it clears the list.
        app.import_notice_ui(&ctx);
        assert!(!app.import_notice.is_empty(), "it stays until closed");
    }

    #[test]
    fn the_shapes_panel_draws_folders_inside_folders_and_the_import_result_window() {
        use crate::tests::harness::Harness;
        let mut h = Harness::new();
        h.app.custom_stencils = vec![CustomStencil { name: "Acme: Switches".into(), items: vec![], bundled: false }];
        h.app.custom_open = vec![false];
        h.app.show_shapes = true;
        let a = h.app.folders.add("Acme");
        let b = h.app.folders.add_inside(a, "Access").unwrap();
        h.app.folders.assign("Acme: Switches", Some(b));
        h.app.folders.folders[a].open = true;
        h.app.folders.folders[b].open = true;
        h.frame();
        h.app.import_notice = vec!["Added 1 stencil: Acme: Switches".into(), "Put it in the folder Acme / Access".into()];
        h.frame();
        assert!(!h.app.import_notice.is_empty());
        assert_eq!(h.app.folders.folder_of("Acme: Switches"), Some(b), "drawing the panel changed nothing");
    }

    #[test]
    fn a_stencil_the_person_already_has_under_another_vendor_name_is_not_added_a_second_time() {
        let mut app = app_with(&["Dell: Dell EMC"]);
        app.folders.folders = vec![Folder { name: "Dell".into(), members: vec!["Dell: Dell EMC".into()], parent: None, open: false }, Folder { name: "Mine".into(), members: vec![], parent: None, open: false }];
        let dir = folder_named("Dell EMC", "own");
        app.import_stencils(vec![dir.clone()]);
        assert_eq!(app.custom_stencils.len(), 1, "not added again");
        let text = app.import_notice.join("\n");
        assert!(text.contains("Dell: Dell EMC is already in your stencils") && text.contains("folder Dell"), "{text}");
        // Into a folder: it moves there, as a built-in one used to.
        app.import_notice.clear();
        app.import_stencils_into(vec![dir], Some(1));
        assert_eq!(app.folders.folder_of("Dell: Dell EMC"), Some(1));
        // The same name exactly is the person updating their own stencil: it is replaced, not skipped.
        let mut app = app_with(&["Dell EMC"]);
        app.import_stencils(vec![folder_named("Dell EMC", "same")]);
        assert_eq!(app.custom_stencils.len(), 1);
        assert!(!app.custom_stencils[0].items.is_empty(), "replaced by the imported one");
    }

    #[test]
    fn the_report_of_the_move_says_where_the_copies_are_and_what_failed() {
        let mut app = app_with(&[]);
        app.note_stencils_moved(&crate::stencils::MoveReport::default());
        assert!(app.import_notice.is_empty(), "nothing moved, nothing to say");
        app.note_stencils_moved(&crate::stencils::MoveReport { moved: vec!["a".into(), "b".into()], failed: vec!["c (disk full)".into()] });
        let text = app.import_notice.join("\n");
        assert!(text.contains("The 2 built-in vendor stencils were copied") && text.contains("tried again next time") && text.contains("c (disk full)"), "{text}");
    }

    #[test]
    fn on_a_new_install_the_moved_vendor_stencils_still_get_their_vendor_folders() {
        use crate::tests::harness::Harness;
        let mut h = Harness::new();
        h.app.folders = crate::folders::Folders::default(); // a first run: nothing seeded yet
        let names = ["Zebra: Printers", "Zebra: Labels", "Acme: Gadgets"];
        // Just moved into the person's own stencils: not flagged built in any more, but known to have been.
        h.app.custom_stencils = names.iter().map(|n| CustomStencil { name: n.to_string(), items: vec![], bundled: false }).collect();
        h.app.custom_open = vec![false; names.len()];
        h.app.once_built_in = names.iter().map(|n| n.to_string()).collect();
        h.app.show_shapes = true;
        h.frame();
        let zebra = h.app.folders.folders.iter().position(|f| f.name == "Zebra").expect("the vendor folder is made");
        assert_eq!(h.app.folders.folders[zebra].members, ["Zebra: Printers", "Zebra: Labels"]);
        assert!(h.app.folders.folders.iter().any(|f| f.name == "Acme"));
        // A person's own stencil that was never built in does not get a folder of its own this way.
        let mut h = Harness::new();
        h.app.folders = crate::folders::Folders::default();
        h.app.custom_stencils = vec![CustomStencil { name: "Mine: Custom".into(), items: vec![], bundled: false }];
        h.app.custom_open = vec![false];
        h.app.show_shapes = true;
        h.frame();
        assert!(!h.app.folders.folders.iter().any(|f| f.name == "Mine"));
    }

    #[test]
    fn a_folder_inside_a_folder_can_be_renamed_like_one_at_the_top() {
        use crate::tests::harness::Harness;
        use eframe::egui::{Key, Modifiers};
        let mut h = Harness::new();
        h.app.folders = crate::folders::Folders::default();
        h.app.folders.seeded = true;
        h.app.folders.defaults_version = 99;
        h.app.show_shapes = true;
        let a = h.app.folders.add("Alpha");
        let b = h.app.folders.add_inside(a, "Inner").unwrap();
        let c = h.app.folders.add("Zeta");
        for i in [a, b, c] {
            h.app.folders.folders[i].open = true;
        }
        h.frame();
        for (i, typed) in [(c, "-top"), (b, "-sub")] {
            h.app.folder_rename = Some((i, h.app.folders.folders[i].name.clone(), false));
            h.frame();
            h.type_text(typed);
            h.frame();
            h.key(Key::Enter, Modifiers::NONE);
            h.frame();
            h.frame();
            assert!(h.app.folder_rename.is_none(), "the name box closed for folder {i}");
        }
        let names: Vec<&str> = h.app.folders.folders.iter().map(|f| f.name.as_str()).collect();
        assert!(names.contains(&"Zeta-top"), "{names:?}");
        assert!(names.contains(&"Inner-sub"), "a folder inside a folder takes a new name too: {names:?}");
        let inner = h.app.folders.folders.iter().find(|f| f.name == "Inner-sub").unwrap();
        assert_eq!(inner.parent.as_deref(), Some("Alpha"), "and stays where it was");
    }

    /// A panel with one folder at the top that holds one folder, both open.
    fn panel_with_inner_folder() -> crate::tests::harness::Harness {
        let mut h = crate::tests::harness::Harness::new();
        h.screen_h = 1800.0; // room for the whole panel
        h.app.folders = crate::folders::Folders::default();
        h.app.folders.seeded = true;
        h.app.folders.defaults_version = 99;
        h.app.show_shapes = true;
        let a = h.app.folders.add("Alpha");
        let b = h.app.folders.add_inside(a, "Inner").unwrap();
        h.app.folders.folders[a].open = true;
        h.app.folders.folders[b].open = true;
        h.frame();
        h.frame();
        h
    }

    #[test]
    fn double_clicking_or_right_clicking_a_folder_inside_a_folder_starts_the_rename_like_one_at_the_top() {
        // Double-click on the name.
        let mut h = panel_with_inner_folder();
        let at = h.find_text("Inner").expect("the inner folder's name is painted");
        h.double_click(at);
        let inner = h.app.folders.folders.iter().position(|f| f.name == "Inner").unwrap();
        assert!(matches!(&h.app.folder_rename, Some((i, _, _)) if *i == inner), "double-click: {:?}", h.app.folder_rename);
        // Right-click, then the menu's Rename folder.
        let mut h = panel_with_inner_folder();
        let at = h.find_text("Inner").unwrap();
        h.right_click(at);
        let item = h.find_text("Rename folder").unwrap_or_else(|| panic!("the right-click menu opens: {}", h.last_text));
        h.click(item);
        let inner = h.app.folders.folders.iter().position(|f| f.name == "Inner").unwrap();
        assert!(matches!(&h.app.folder_rename, Some((i, _, _)) if *i == inner), "menu: {:?}", h.app.folder_rename);
        // And the same two ways work on the folder at the top, so a difference would show.
        let mut h = panel_with_inner_folder();
        let at = h.find_text("Alpha").unwrap();
        h.right_click(at);
        let item = h.find_text("Rename folder").unwrap();
        h.click(item);
        assert!(matches!(&h.app.folder_rename, Some((0, _, _))), "{:?}", h.app.folder_rename);
    }

    #[test]
    fn a_new_folder_inside_a_folder_and_a_double_clicked_inner_folder_both_end_with_the_name_typed() {
        use eframe::egui::{Key, Modifiers};
        // Rename an inner folder by double-clicking it, typing and pressing Enter.
        let mut h = panel_with_inner_folder();
        let at = h.find_text("Inner").unwrap();
        h.double_click(at);
        h.frame();
        h.type_text("-x");
        h.key(Key::Enter, Modifiers::NONE);
        h.frame();
        assert!(h.app.folders.folders.iter().any(|f| f.name == "Inner-x"), "{:?}", h.app.folders.folders.iter().map(|f| &f.name).collect::<Vec<_>>());
        // Make a new folder inside Alpha from the right-click menu, and name it.
        let mut h = panel_with_inner_folder();
        let at = h.find_text("Alpha").unwrap();
        h.right_click(at);
        let item = h.find_text("New folder inside this folder").unwrap_or_else(|| panic!("menu: {}", h.last_text));
        h.click(item);
        h.frame();
        h.frame();
        assert!(h.app.folder_rename.is_some(), "the name box opens for the new folder");
        h.type_text("Fresh");
        h.key(Key::Enter, Modifiers::NONE);
        h.frame();
        let names: Vec<String> = h.app.folders.folders.iter().map(|f| f.name.clone()).collect();
        assert!(names.iter().any(|n| n.contains("Fresh")), "{names:?}");
        assert!(h.app.folder_rename.is_none());
    }

    #[test]
    fn folders_at_every_level_with_stencils_and_neighbours_can_be_renamed_by_double_click() {
        use eframe::egui::{Key, Modifiers};
        let mut h = crate::tests::harness::Harness::new();
        h.screen_h = 2400.0;
        h.app.folders = crate::folders::Folders::default();
        h.app.folders.seeded = true;
        h.app.folders.defaults_version = 99;
        h.app.show_shapes = true;
        h.app.custom_stencils = ["Acme: One", "Acme: Two", "Acme: Three"].iter().map(|n| CustomStencil { name: n.to_string(), items: vec![], bundled: false }).collect();
        h.app.custom_open = vec![false; 3];
        let a = h.app.folders.add("Level1");
        let b = h.app.folders.add_inside(a, "Level2").unwrap();
        let c = h.app.folders.add_inside(b, "Level3").unwrap();
        let d = h.app.folders.add_inside(b, "Level3 sibling").unwrap();
        let e = h.app.folders.add_inside(a, "Level2 sibling").unwrap();
        h.app.folders.assign("Acme: One", Some(a));
        h.app.folders.assign("Acme: Two", Some(b));
        h.app.folders.assign("Acme: Three", Some(c));
        for i in [a, b, c, d, e] {
            h.app.folders.folders[i].open = true;
        }
        h.frame();
        h.frame();
        for name in ["Level1", "Level2", "Level3", "Level3 sibling", "Level2 sibling"] {
            let at = h.find_text(name).unwrap_or_else(|| panic!("{name} is painted: {}", h.last_text));
            h.double_click(at);
            h.frame();
            assert!(h.app.folder_rename.is_some(), "double-click on {name} opens the name box");
            h.type_text("+");
            h.key(Key::Enter, Modifiers::NONE);
            h.frame();
            h.frame();
            assert!(h.app.folder_rename.is_none(), "{name}: the name box closed");
            assert!(h.app.folders.folders.iter().any(|f| f.name == format!("{name}+")), "{name} was renamed: {:?}", h.app.folders.folders.iter().map(|f| &f.name).collect::<Vec<_>>());
            // The next name to look for is the old one with the new ending, so keep the panel as it is and move on.
            let old = name.to_string();
            let new = format!("{name}+");
            h.app.folders.rename(h.app.folders.folders.iter().position(|f| f.name == new).unwrap(), &old);
            // A person takes a moment before the next click; clicking at once after Enter is taken for part of the same click run.
            for _ in 0..60 {
                h.frame();
            }
        }
    }
}
