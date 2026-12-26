//! Renaming one of your own stencils (right-click a stencil in the Shapes panel > Rename stencil). A stencil is known by its name everywhere: in the folder that
//! holds it, in the file it is saved in, and in the link that a shape dropped from it keeps to its master. So a rename changes all of them: the panel and the
//! folder at once, the shapes of the open drawing that were dropped from it, and the saved copy, which is written again under the new name in the background
//! (a big vendor stencil takes a few seconds to pack) and takes the old file away only when the new one is written. If that fails, the old name comes back.
//! The sets the app draws itself cannot be renamed.

use crate::app::*;
use eframe::egui::{self, RichText};

/// The longest a stencil name may be (in characters).
pub const MAX_STENCIL_NAME: usize = 80;

/// The window asking for the new name: of a stencil, or (with `stencil` set) of one shape in that stencil.
#[derive(Clone, Debug)]
pub struct StencilRename {
    pub old: String,
    pub text: String,
    pub focused: bool,
    /// Why the last try was refused.
    pub error: Option<String>,
    /// The stencil a shape belongs to when it is the shape that is being renamed.
    pub stencil: Option<String>,
}

impl StencilRename {
    pub fn new(old: &str) -> Self {
        StencilRename { old: old.to_string(), text: old.to_string(), focused: false, error: None, stencil: None }
    }

    /// Renaming the shape `item` of the stencil `stencil`.
    pub fn for_shape(stencil: &str, item: &str) -> Self {
        StencilRename { stencil: Some(stencil.to_string()), ..Self::new(item) }
    }
}

/// What the background writing of a renamed stencil came back with: the old name, the new name, and whether it was saved.
pub type RenameDone = (String, String, Result<(), String>);
/// The same for a renamed shape: the stencil, the old name, the new name, and whether it was saved.
pub type ItemRenameDone = (String, String, String, Result<(), String>);

/// A name for a stencil or a shape, cleaned (spaces at the ends cut), or why it cannot be used.
fn clean_name(new: &str) -> Result<String, String> {
    let new = new.trim();
    if new.is_empty() {
        return Err("Type a name first.".into());
    }
    if new.chars().count() > MAX_STENCIL_NAME {
        return Err(format!("A name can be at most {MAX_STENCIL_NAME} characters."));
    }
    if new.chars().any(char::is_control) {
        return Err("A name cannot hold control characters.".into());
    }
    Ok(new.to_string())
}

impl App {
    /// Give a stencil of your own a new name. Err says why not (nothing is changed then).
    pub fn rename_stencil(&mut self, old: &str, new: &str) -> Result<(), String> {
        let new = &clean_name(new)?;
        let Some(i) = self.custom_stencils.iter().position(|s| s.name == old) else { return Err(format!("There is no stencil called {old}.")) };
        if self.custom_stencils[i].bundled {
            return Err("This stencil is built into the app and cannot be renamed.".into());
        }
        if new == old {
            return Ok(());
        }
        if let Some(other) = self.custom_stencils.iter().enumerate().find(|(j, s)| *j != i && (s.name.eq_ignore_ascii_case(new) || crate::stencils::saved_file_name(&s.name) == crate::stencils::saved_file_name(new))) {
            return Err(format!("Another stencil is already called {}.", other.1.name));
        }
        self.apply_stencil_name(old, new);
        // The saved copy follows in the background.
        let mut copy = self.custom_stencils[i].clone();
        copy.name = new.to_string();
        let (old_name, new_name) = (old.to_string(), new.to_string());
        let (tx, rx) = std::sync::mpsc::channel();
        crate::stencils::save_in_order(move || {
            let result = crate::stencils::rewrite_renamed(&copy, &old_name);
            let _ = tx.send((old_name, new_name, result));
        });
        self.renames_pending.push(rx);
        self.status = format!("Renamed {old} to {new}");
        Ok(())
    }

    /// Give one shape of a stencil of your own a new name. Err says why not (nothing is changed then).
    pub fn rename_stencil_shape(&mut self, stencil: &str, old: &str, new: &str) -> Result<(), String> {
        let new = &clean_name(new)?;
        let Some(si) = self.custom_stencils.iter().position(|s| s.name == stencil) else { return Err(format!("There is no stencil called {stencil}.")) };
        if self.custom_stencils[si].bundled {
            return Err("This stencil is built into the app, so its shapes cannot be renamed.".into());
        }
        let Some(ii) = self.custom_stencils[si].items.iter().position(|it| it.name == old) else { return Err(format!("There is no shape called {old} in {stencil}.")) };
        if new == old {
            return Ok(());
        }
        if let Some(other) = self.custom_stencils[si].items.iter().enumerate().find(|(j, it)| *j != ii && it.name.eq_ignore_ascii_case(new)) {
            return Err(format!("Another shape in this stencil is already called {}.", other.1.name));
        }
        self.apply_shape_name(stencil, old, new);
        let copy = self.custom_stencils[si].clone();
        let (stencil_name, old_name, new_name) = (stencil.to_string(), old.to_string(), new.to_string());
        let (tx, rx) = std::sync::mpsc::channel();
        crate::stencils::save_in_order(move || {
            let result = crate::stencils::save(&copy);
            let _ = tx.send((stencil_name, old_name, new_name, result));
        });
        self.item_renames_pending.push(rx);
        self.status = format!("Renamed the shape {old} to {new}");
        Ok(())
    }

    /// Change a shape's name everywhere it is kept in memory: the shape in its stencil, and the master links of the open drawing that point at it.
    fn apply_shape_name(&mut self, stencil: &str, from: &str, to: &str) {
        if let Some(it) = self.custom_stencils.iter_mut().find(|s| s.name == stencil).and_then(|s| s.items.iter_mut().find(|it| it.name == from)) {
            it.name = to.to_string();
        }
        for page in &mut self.doc.pages {
            for shape in &mut page.shapes {
                if let Some(m) = shape.master.as_mut().filter(|m| m.stencil == stencil && m.item == from) {
                    m.item = to.to_string();
                }
            }
        }
    }

    /// Change the name everywhere it is kept in memory: the stencil, its folder, the first-start note and the master links of the open drawing.
    fn apply_stencil_name(&mut self, from: &str, to: &str) {
        if let Some(s) = self.custom_stencils.iter_mut().find(|s| s.name == from) {
            s.name = to.to_string();
        }
        self.folders.rename_member(from, to);
        self.folders.save();
        if self.once_built_in.remove(from) {
            self.once_built_in.insert(to.to_string());
        }
        for page in &mut self.doc.pages {
            for shape in &mut page.shapes {
                if let Some(m) = shape.master.as_mut().filter(|m| m.stencil == from) {
                    m.stencil = to.to_string();
                }
            }
        }
    }

    /// Look at the renames being written in the background: one that could not be saved goes back to its old name, and the person is told.
    pub fn poll_stencil_renames(&mut self) {
        let mut done: Vec<RenameDone> = Vec::new();
        self.renames_pending.retain(|rx| match rx.try_recv() {
            Ok(d) => {
                done.push(d);
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(_) => false,
        });
        for (old, new, result) in done {
            if let Err(e) = result {
                self.apply_stencil_name(&new, &old);
                self.import_notice.push(format!("The stencil {old} could not be saved under the new name {new}, so it keeps its old name ({e})."));
            }
        }
        let mut shapes_done: Vec<ItemRenameDone> = Vec::new();
        self.item_renames_pending.retain(|rx| match rx.try_recv() {
            Ok(d) => {
                shapes_done.push(d);
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(_) => false,
        });
        for (stencil, old, new, result) in shapes_done {
            if let Err(e) = result {
                self.apply_shape_name(&stencil, &new, &old);
                self.import_notice.push(format!("The shape {old} in {stencil} could not be saved under the new name {new}, so it keeps its old name ({e})."));
            }
        }
    }

    pub fn stencil_rename_ui(&mut self, ctx: &egui::Context) {
        let Some(mut ask) = self.stencil_rename.take() else { return };
        let (mut ok, mut cancel, mut open) = (false, false, true);
        let for_shape = ask.stencil.is_some();
        window(if for_shape { "Rename shape" } else { "Rename stencil" }).open(&mut open).collapsible(false).resizable(false).default_width(420.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            let was = match &ask.stencil {
                Some(s) => format!("{} ({s})", ask.old),
                None => ask.old.clone(),
            };
            ui.label(RichText::new(was).size(11.5).color(gray(110)));
            ui.add_space(4.0);
            ui.label(&*crate::locale::t("New name"));
            let r = ui.add(egui::TextEdit::singleline(&mut ask.text).desired_width(390.0));
            if !ask.focused {
                r.request_focus();
                ask.focused = true;
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                ok = true;
            }
            if let Some(e) = &ask.error {
                ui.label(RichText::new(e).size(11.5).color(egui::Color32::from_rgb(0xB0, 0x30, 0x30)));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.add(primary_button(&*crate::locale::t("Rename"))).clicked() {
                    ok = true;
                }
                if ui.button(&*crate::locale::t("Cancel")).clicked() {
                    cancel = true;
                }
            });
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            cancel = true;
        }
        if ok {
            let result = match ask.stencil.clone() {
                Some(stencil) => self.rename_stencil_shape(&stencil, &ask.old, &ask.text),
                None => self.rename_stencil(&ask.old, &ask.text),
            };
            match result {
                Ok(()) => return,
                Err(e) => ask.error = Some(e),
            }
        }
        if !cancel && open {
            self.stencil_rename = Some(ask);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stencils::CustomStencil;
    use crate::vsdx_read::StencilItem;
    use crate::tests::harness::Harness;

    fn stencil(name: &str, bundled: bool) -> CustomStencil {
        let item = StencilItem { name: "Front".into(), shape: crate::model::Shape::new(0, crate::model::ShapeKind::Rectangle, egui::pos2(0.0, 0.0)), images: Default::default() };
        CustomStencil { name: name.into(), items: vec![item], bundled }
    }

    fn app_with(stencils: &[(&str, bool)]) -> App {
        let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
        app.custom_stencils = stencils.iter().map(|(n, b)| stencil(n, *b)).collect();
        app.custom_open = vec![false; stencils.len()];
        app
    }

    /// Wait for the background saves to be written and looked at.
    fn settle(app: &mut App) {
        for _ in 0..400 {
            app.poll_stencil_renames();
            if app.renames_pending.is_empty() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the background save did not finish");
    }

    #[test]
    fn a_rename_follows_the_stencil_into_its_folder_the_open_drawings_links_and_the_saved_file() {
        let mut app = app_with(&[("Acme: Switches", false), ("Acme: Routers", false), ("Generic icons", true)]);
        let f = app.folders.add("Acme");
        app.folders.assign("Acme: Switches", Some(f));
        app.once_built_in.insert("Acme: Switches".into());
        let mut shape = crate::model::Shape::new(1, crate::model::ShapeKind::Rectangle, egui::pos2(0.0, 0.0));
        shape.master = Some(crate::model::MasterLink { stencil: "Acme: Switches".into(), item: "Front".into() });
        app.doc.pages[0].shapes.push(shape);
        crate::stencils::save(&app.custom_stencils[0]).unwrap();
        app.rename_stencil("Acme: Switches", "  Acme: Access Switches ").unwrap();
        // At once: the panel, the folder, the note about where it came from, the drawing's link.
        assert_eq!(app.custom_stencils[0].name, "Acme: Access Switches");
        assert_eq!(app.folders.folder_of("Acme: Access Switches"), Some(f));
        assert_eq!(app.folders.folder_of("Acme: Switches"), None);
        assert!(app.once_built_in.contains("Acme: Access Switches") && !app.once_built_in.contains("Acme: Switches"));
        assert_eq!(app.doc.pages[0].shapes.last().unwrap().master.as_ref().unwrap().stencil, "Acme: Access Switches");
        // The saved copy follows: the new file is there, the old one gone, and a restart reads it under the new name.
        settle(&mut app);
        let (saved, bad) = crate::stencils::load_all_checked();
        assert!(bad.is_empty());
        assert!(saved.iter().any(|s| s.name == "Acme: Access Switches") && !saved.iter().any(|s| s.name == "Acme: Switches"));
        assert!(app.import_notice.is_empty(), "{:?}", app.import_notice);
        crate::stencils::remove("Acme: Access Switches");
    }

    #[test]
    fn a_rename_that_cannot_be_saved_goes_back_to_the_old_name_and_says_so() {
        let mut app = app_with(&[("Old name", false)]);
        let f = app.folders.add("Mine");
        app.folders.assign("Old name", Some(f));
        let mut shape = crate::model::Shape::new(1, crate::model::ShapeKind::Rectangle, egui::pos2(0.0, 0.0));
        shape.master = Some(crate::model::MasterLink { stencil: "Old name".into(), item: "Front".into() });
        app.doc.pages[0].shapes.push(shape);
        app.apply_stencil_name("Old name", "New name");
        // The background writer answers that it failed.
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(("Old name".to_string(), "New name".to_string(), Err("disk full".to_string()))).unwrap();
        app.renames_pending.push(rx);
        app.poll_stencil_renames();
        assert_eq!(app.custom_stencils[0].name, "Old name");
        assert_eq!(app.folders.folder_of("Old name"), Some(f));
        assert_eq!(app.doc.pages[0].shapes.last().unwrap().master.as_ref().unwrap().stencil, "Old name");
        assert!(app.import_notice.iter().any(|l| l.contains("disk full") && l.contains("keeps its old name")), "{:?}", app.import_notice);
        assert!(app.renames_pending.is_empty());
    }

    #[test]
    fn names_that_cannot_be_used_are_refused_and_change_nothing() {
        let mut app = app_with(&[("Mine", false), ("Other one", false), ("A:B", false), ("Generic icons", true)]);
        let refuse = |app: &mut App, old: &str, new: &str, why: &str| {
            let e = app.rename_stencil(old, new).unwrap_err();
            assert!(e.contains(why), "{new:?}: {e}");
            assert_eq!(app.custom_stencils.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Mine", "Other one", "A:B", "Generic icons"], "nothing changed after {new:?}");
            assert!(app.renames_pending.is_empty());
        };
        refuse(&mut app, "Mine", "   ", "Type a name");
        refuse(&mut app, "Mine", &"x".repeat(81), "at most 80");
        refuse(&mut app, "Mine", "bad\u{7}name", "control characters");
        refuse(&mut app, "Mine", "other ONE", "already called Other one");
        refuse(&mut app, "Mine", "A_B", "already called A:B"); // would be saved in the same file as A:B
        refuse(&mut app, "Generic icons", "Mine 2", "built into the app");
        refuse(&mut app, "Nothing", "Mine 2", "no stencil called");
        // The same name again is fine and does nothing.
        assert!(app.rename_stencil("Mine", "Mine").is_ok() && app.renames_pending.is_empty());
        // Only the capitals changed: allowed (it is the same stencil).
        app.rename_stencil("Mine", "MINE").unwrap();
        settle(&mut app);
        assert_eq!(app.custom_stencils[0].name, "MINE");
        crate::stencils::remove("MINE");
        crate::stencils::remove("Mine");
    }

    #[test]
    fn right_clicking_a_stencil_offers_rename_and_the_window_renames_it_but_a_built_in_one_has_no_rename() {
        use eframe::egui::{Key, Modifiers};
        let mut h = Harness::new();
        h.screen_h = 1800.0;
        h.app.folders = crate::folders::Folders::default();
        h.app.folders.seeded = true;
        h.app.folders.defaults_version = 99;
        h.app.show_shapes = true;
        h.app.custom_stencils = vec![stencil("Acme: Switches", false)];
        h.app.custom_open = vec![false];
        let f = h.app.folders.add("Acme");
        h.app.folders.assign("Acme: Switches", Some(f));
        h.app.folders.folders[f].open = true;
        h.frame();
        h.frame();
        let row = h.text_places.iter().find(|(t, _)| t.contains("Switches (1)")).map(|(_, r)| r.center()).expect("the stencil row is painted");
        h.right_click(row);
        let item = h.find_text("Rename stencil\u{2026}").unwrap_or_else(|| panic!("the menu offers Rename: {}", h.last_text));
        h.click(item);
        h.frame();
        assert!(h.app.stencil_rename.is_some(), "the window asks for the name");
        h.type_text(" 2");
        h.key(Key::Enter, Modifiers::NONE);
        h.frame();
        assert!(h.app.stencil_rename.is_none(), "{:?}", h.app.stencil_rename);
        assert_eq!(h.app.custom_stencils[0].name, "Acme: Switches 2");
        assert_eq!(h.app.folders.folder_of("Acme: Switches 2"), Some(f));
        for _ in 0..300 {
            h.frame();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        crate::stencils::remove("Acme: Switches 2");
        // A built-in set: its menu says so and has no Rename.
        let mut h = Harness::new();
        h.screen_h = 1800.0;
        h.app.folders = crate::folders::Folders::default();
        h.app.folders.seeded = true;
        h.app.folders.defaults_version = 99;
        h.app.show_shapes = true;
        h.app.custom_stencils = vec![stencil("Built set", true)];
        h.app.custom_open = vec![false];
        h.frame();
        h.frame();
        let row = h.text_places.iter().find(|(t, _)| t.contains("Built set (1)")).map(|(_, r)| r.center()).expect("the built-in row is painted");
        h.right_click(row);
        assert!(h.last_text.contains("Built into this copy of the app") && !h.last_text.contains("Rename stencil"), "{}", h.last_text);
    }

    #[test]
    fn the_window_left_open_without_an_answer_keeps_the_name() {
        let mut app = app_with(&[("Mine", false)]);
        let ctx = egui::Context::default();
        app.stencil_rename = Some(StencilRename { old: "Mine".into(), text: "".into(), focused: true, error: None, stencil: None });
        // (Nothing presses OK here; the window just stays and keeps the name.)
        app.stencil_rename_ui(&ctx);
        assert_eq!(app.custom_stencils[0].name, "Mine");
        assert!(app.stencil_rename.is_some());
    }

    fn stencil_with(name: &str, shapes: &[&str], bundled: bool) -> CustomStencil {
        let mut st = stencil(name, bundled);
        st.items = shapes.iter().map(|n| StencilItem { name: n.to_string(), shape: crate::model::Shape::new(0, crate::model::ShapeKind::Rectangle, egui::pos2(0.0, 0.0)), images: Default::default() }).collect();
        st
    }

    fn settle_shapes(app: &mut App) {
        for _ in 0..400 {
            app.poll_stencil_renames();
            if app.item_renames_pending.is_empty() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the background save did not finish");
    }

    #[test]
    fn a_shape_is_renamed_in_its_stencil_the_open_drawings_links_and_the_saved_file_and_quick_renames_are_all_kept() {
        let mut app = app_with(&[]);
        app.custom_stencils = vec![stencil_with("Rename Parts", &["Front", "Rear", "Side"], false)];
        app.custom_open = vec![false];
        crate::stencils::save(&app.custom_stencils[0]).unwrap();
        let mut shape = crate::model::Shape::new(1, crate::model::ShapeKind::Rectangle, egui::pos2(0.0, 0.0));
        shape.master = Some(crate::model::MasterLink { stencil: "Rename Parts".into(), item: "Front".into() });
        let mut other = crate::model::Shape::new(2, crate::model::ShapeKind::Rectangle, egui::pos2(0.0, 0.0));
        other.master = Some(crate::model::MasterLink { stencil: "Somewhere Else".into(), item: "Front".into() });
        app.doc.pages[0].shapes.extend([shape, other]);
        // Two quick renames one after the other: both must be in the saved file (they are written in the order they were made).
        app.rename_stencil_shape("Rename Parts", "Front", " Front panel ").unwrap();
        app.rename_stencil_shape("Rename Parts", "Rear", "Back panel").unwrap();
        let names: Vec<&str> = app.custom_stencils[0].items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["Front panel", "Back panel", "Side"]);
        let links: Vec<(String, String)> = app.doc.pages[0].shapes.iter().filter_map(|s| s.master.as_ref()).map(|m| (m.stencil.clone(), m.item.clone())).collect();
        assert_eq!(links[0], ("Rename Parts".into(), "Front panel".into()));
        assert_eq!(links[1], ("Somewhere Else".into(), "Front".into()), "a link into another stencil is not touched");
        settle_shapes(&mut app);
        let (saved, bad) = crate::stencils::load_all_checked();
        assert!(bad.is_empty());
        let on_disk = saved.iter().find(|s| s.name == "Rename Parts").expect("the stencil is still saved");
        assert_eq!(on_disk.items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["Front panel", "Back panel", "Side"]);
        assert!(app.import_notice.is_empty(), "{:?}", app.import_notice);
        crate::stencils::remove("Rename Parts");
    }

    #[test]
    fn shape_names_that_cannot_be_used_are_refused_and_a_failed_save_puts_the_old_name_back() {
        let mut app = app_with(&[]);
        app.custom_stencils = vec![stencil_with("Mine", &["One", "Two"], false), stencil_with("Built", &["Gadget"], true)];
        app.custom_open = vec![false; 2];
        let refuse = |app: &mut App, stencil: &str, old: &str, new: &str, why: &str| {
            let e = app.rename_stencil_shape(stencil, old, new).unwrap_err();
            assert!(e.contains(why), "{new:?}: {e}");
            assert!(app.item_renames_pending.is_empty(), "nothing is saved for a refused name");
        };
        refuse(&mut app, "Mine", "One", "  ", "Type a name");
        refuse(&mut app, "Mine", "One", "TWO", "already called Two");
        refuse(&mut app, "Mine", "Nope", "Three", "no shape called Nope");
        refuse(&mut app, "Nothing", "One", "Three", "no stencil called");
        refuse(&mut app, "Built", "Gadget", "Thing", "built into the app");
        assert_eq!(app.custom_stencils[0].items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["One", "Two"]);
        assert!(app.rename_stencil_shape("Mine", "One", "One").is_ok() && app.item_renames_pending.is_empty());
        // The background save says it failed: the shape and the drawing's link go back, and the person is told.
        let mut shape = crate::model::Shape::new(1, crate::model::ShapeKind::Rectangle, egui::pos2(0.0, 0.0));
        shape.master = Some(crate::model::MasterLink { stencil: "Mine".into(), item: "One".into() });
        app.doc.pages[0].shapes.push(shape);
        app.apply_shape_name("Mine", "One", "Uno");
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(("Mine".to_string(), "One".to_string(), "Uno".to_string(), Err("disk full".to_string()))).unwrap();
        app.item_renames_pending.push(rx);
        app.poll_stencil_renames();
        assert_eq!(app.custom_stencils[0].items[0].name, "One");
        assert_eq!(app.doc.pages[0].shapes.last().unwrap().master.as_ref().unwrap().item, "One");
        assert!(app.import_notice.iter().any(|l| l.contains("disk full") && l.contains("keeps its old name")), "{:?}", app.import_notice);
    }

    #[test]
    fn right_clicking_a_shape_in_one_of_your_stencils_offers_rename_and_a_built_in_stencils_shapes_have_none() {
        use eframe::egui::{Key, Modifiers};
        let panel = |stencil: CustomStencil| {
            let mut h = Harness::new();
            h.screen_h = 1800.0;
            h.app.folders = crate::folders::Folders::default();
            h.app.folders.seeded = true;
            h.app.folders.defaults_version = 99;
            h.app.show_shapes = true;
            h.app.custom_stencils = vec![stencil];
            h.app.custom_open = vec![true];
            h.frame();
            h.frame();
            h
        };
        let mut h = panel(stencil_with("Menu Parts", &["Front", "Rear"], false));
        let cell = h.find_text("Front").expect("the shape's name is painted in its cell");
        h.right_click(cell);
        let item = h.find_text("Rename shape\u{2026}").unwrap_or_else(|| panic!("the menu offers it: {}", h.last_text));
        h.click(item);
        h.frame();
        assert!(matches!(&h.app.stencil_rename, Some(r) if r.stencil.as_deref() == Some("Menu Parts") && r.old == "Front"), "{:?}", h.app.stencil_rename);
        h.type_text(" panel");
        h.key(Key::Enter, Modifiers::NONE);
        h.frame();
        assert!(h.app.stencil_rename.is_none());
        assert_eq!(h.app.custom_stencils[0].items[0].name, "Front panel");
        for _ in 0..300 {
            h.frame();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        crate::stencils::remove("Menu Parts");
        // A built-in stencil: no menu at all on its shapes.
        let mut h = panel(stencil_with("Built Parts", &["Gadget"], true));
        let cell = h.find_text("Gadget").expect("painted");
        h.right_click(cell);
        assert!(!h.last_text.contains("Rename shape"), "{}", h.last_text);
    }

    #[test]
    fn dragging_a_shape_of_your_stencil_onto_the_page_still_works_with_the_rename_menu_in_place() {
        let mut h = Harness::new();
        h.screen_h = 1800.0;
        h.app.folders = crate::folders::Folders::default();
        h.app.folders.seeded = true;
        h.app.folders.defaults_version = 99;
        h.app.show_shapes = true;
        h.app.custom_stencils = vec![stencil_with("Drag Parts", &["Front"], false)];
        h.app.custom_open = vec![true];
        h.frame();
        h.frame();
        let cell = h.find_text("Front").expect("painted");
        let before = h.app.cur().shapes.len();
        let target = h.app.canvas_rect.center();
        h.drag(cell, target);
        for _ in 0..3 {
            h.frame();
        }
        assert_eq!(h.app.cur().shapes.len(), before + 1, "the dropped shape is on the page");
        assert_eq!(h.app.cur().shapes.last().unwrap().master.as_ref().map(|m| m.item.as_str()), Some("Front"));
    }
}
