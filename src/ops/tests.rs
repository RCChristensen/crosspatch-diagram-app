// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Tests of the document operations.

use super::*;

#[cfg(test)]
impl App {
    /// Test helper: write in one of the save formats without the save panel.
    pub fn write_to_for_tests(&mut self, p: PathBuf, idx: usize) {
        self.write_to(p, idx, false);
    }
}

#[cfg(test)]
mod move_page_tests {
    use super::*;

    #[test]
    fn pages_move_and_the_one_on_screen_stays_on_screen_and_undo_puts_them_back() {
        let mut a = App::with_ctx(&egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        a.new_page();
        a.new_page();
        let names: Vec<String> = a.doc.pages.iter().map(|p| p.name.clone()).collect();
        assert_eq!(names.len(), 3);
        a.page = 2;
        a.move_page(2, 0);
        assert_eq!(a.doc.pages.iter().map(|p| p.name.clone()).collect::<Vec<_>>(), [names[2].clone(), names[0].clone(), names[1].clone()]);
        assert_eq!(a.page, 0, "still looking at the same page");
        a.do_undo();
        assert_eq!(a.doc.pages.iter().map(|p| p.name.clone()).collect::<Vec<_>>(), names);
        // Out-of-range or no-op moves change nothing and make no undo step.
        let undo = a.undo.len();
        a.move_page(1, 1);
        a.move_page(9, 0);
        a.move_page(0, 9);
        assert_eq!(a.undo.len(), undo);
    }
}

