// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The Text Layout window: columns, a hanging indent, tab stops and the text block (move and turn the label apart from its shape) of the selected shapes. The
//! layout itself, shared by the screen, the picture exports and the PDF, is in `richtext`.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Color32, RichText};

impl App {
    /// Change the layout of every selected shape's label.
    pub fn set_text_layout(&mut self, now: f64, f: impl Fn(&mut Shape)) {
        let ids = self.selected_shapes();
        if ids.is_empty() {
            return;
        }
        self.checkpoint_run(now);
        for s in self.cur_mut().shapes.iter_mut().filter(|s| ids.contains(&s.id)) {
            f(s);
            s.tabs = crate::richtext::clean_tabs(&s.tabs);
            s.columns = s.columns.min(crate::richtext::MAX_COLUMNS);
            s.hang = s.hang.min(crate::richtext::MAX_INDENT);
            s.space_before = crate::richtext::clean_para(s.space_before);
            s.space_after = crate::richtext::clean_para(s.space_after);
            s.block = s.block.map(TextBlock::sane).filter(|b| !b.is_none());
        }
    }

    pub fn text_layout_window(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let now = ctx.input(|i| i.time);
        let first = self.selected_shapes().first().and_then(|id| self.cur().shape(*id)).cloned();
        window("Text Layout").open(&mut open).collapsible(false).resizable(false).default_width(380.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            let Some(s) = first.clone() else {
                ui.label(&*crate::locale::t("Select a shape with text first."));
                return;
            };
            ui.label(RichText::new(&*crate::locale::t("How the text of the selected shapes is laid out: in columns, with a hanging indent, with tab stops, and where its text block sits.")).size(11.0).color(Color32::from_gray(100)));
            let (mut columns, mut hang) = (s.columns.max(1), s.hang);
            let (mut before, mut after) = (crate::richtext::clean_para(s.space_before), crate::richtext::clean_para(s.space_after));
            let mut tabs = s.tabs.clone();
            let mut block = s.block.unwrap_or_default();
            let mut changed = false;
            egui::Grid::new("textlayout").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                ui.label(&*crate::locale::t("Columns")).on_hover_text(&*crate::locale::t("The text flows down one column and on into the next"));
                changed |= ui.add(egui::DragValue::new(&mut columns).range(1..=crate::richtext::MAX_COLUMNS)).changed();
                ui.end_row();
                ui.label(&*crate::locale::t("Hanging indent")).on_hover_text(&*crate::locale::t("After the first line of a paragraph the lines start this many steps in; a bullet or number hangs out to the left of the text"));
                changed |= ui.add(egui::DragValue::new(&mut hang).range(0..=crate::richtext::MAX_INDENT)).changed();
                ui.end_row();
                ui.label(&*crate::locale::t("Space above paragraphs")).on_hover_text(&*crate::locale::t("Extra space above each paragraph (the text up to a new line), in page pixels"));
                changed |= ui.add(egui::DragValue::new(&mut before).range(0.0..=crate::richtext::MAX_PARA_SPACE).speed(0.5).max_decimals(0)).changed();
                ui.end_row();
                ui.label(&*crate::locale::t("Space below paragraphs")).on_hover_text(&*crate::locale::t("Extra space below each paragraph (the text up to a new line), in page pixels"));
                changed |= ui.add(egui::DragValue::new(&mut after).range(0.0..=crate::richtext::MAX_PARA_SPACE).speed(0.5).max_decimals(0)).changed();
                ui.end_row();
            });
            ui.separator();
            ui.label(RichText::new(&*crate::locale::t("Tab stops (distance from the left of the text; drag a number or type it)")).size(11.0).color(Color32::from_gray(110)));
            let mut remove = None;
            ui.horizontal_wrapped(|ui| {
                for (i, t) in tabs.iter_mut().enumerate() {
                    ui.group(|ui| {
                        changed |= ui.add(egui::DragValue::new(t).range(8.0..=2000.0).speed(1.0).max_decimals(0)).changed();
                        if ui.small_button(SYM_CLOSE).on_hover_text(&*crate::locale::t("Remove this tab stop")).clicked() {
                            remove = Some(i);
                        }
                    });
                }
            });
            if let Some(i) = remove {
                tabs.remove(i);
                changed = true;
            }
            ui.horizontal(|ui| {
                if ui.button(&*crate::locale::t("Add a tab stop")).clicked() && tabs.len() < crate::richtext::MAX_TABS {
                    tabs.push(tabs.last().copied().unwrap_or(0.0) + crate::richtext::DEFAULT_TAB);
                    changed = true;
                }
                if ui.add_enabled(!tabs.is_empty(), egui::Button::new(&*crate::locale::t("Clear tab stops"))).clicked() {
                    tabs.clear();
                    changed = true;
                }
            });
            ui.label(RichText::new(&*crate::locale::t("With tab stops set, the Tab key types a tab while you edit the text.")).size(11.0).color(Color32::from_gray(110)));
            ui.separator();
            ui.label(RichText::new(&*crate::locale::t("Text block: move and turn the text apart from its shape")).size(11.0).color(Color32::from_gray(110)));
            egui::Grid::new("textblock").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                ui.label(&*crate::locale::t("Move right"));
                changed |= ui.add(egui::DragValue::new(&mut block.dx).range(-2000.0..=2000.0).speed(1.0).max_decimals(0)).changed();
                ui.end_row();
                ui.label(&*crate::locale::t("Move down"));
                changed |= ui.add(egui::DragValue::new(&mut block.dy).range(-2000.0..=2000.0).speed(1.0).max_decimals(0)).changed();
                ui.end_row();
                ui.label(&*crate::locale::t("Turn (degrees)"));
                changed |= ui.add(egui::DragValue::new(&mut block.angle).range(-360.0..=360.0).speed(1.0).max_decimals(0)).changed();
                ui.end_row();
            });
            if ui.button(&*crate::locale::t("Reset all")).clicked() {
                columns = 1;
                hang = 0;
                before = 0.0;
                after = 0.0;
                tabs.clear();
                block = TextBlock::default();
                changed = true;
            }
            if changed {
                self.set_text_layout(now, |s| {
                    s.columns = if columns > 1 { columns } else { 0 };
                    s.hang = hang;
                    s.space_before = before;
                    s.space_after = after;
                    s.tabs = tabs.clone();
                    s.block = Some(block).filter(|b| !b.is_none());
                });
            }
        });
        self.feat.textlayout_open = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::richtext as rt;
    use eframe::egui::pos2;

    /// Every character ten wide, so positions can be counted by hand.
    fn ten(_: char, _: &CharStyle) -> f32 {
        10.0
    }

    fn left() -> Style {
        Style { align: HAlign::Left, ..Style::default() }
    }

    fn lay(text: &str, tabs: &[f32], columns: u8, hang: u8, width: f32) -> rt::Advanced {
        rt::layout_advanced(text, &[], &left(), rt::Marks::default(), tabs, columns, hang, 1.0, (0.0, 0.0), width, &ten)
    }

    fn xs(a: &rt::Advanced, line: usize) -> Vec<f32> {
        a.lines[line].segs.iter().map(|s| s.x).collect()
    }

    #[test]
    fn a_tab_moves_to_the_next_stop_and_past_the_last_one_to_the_default_width() {
        // "ab" ends at 20: the tab goes to the stop at 100; then "cd" ends at 120, so the next tab goes to 200.
        let a = lay("ab\tcd\tef", &[100.0, 200.0], 0, 0, 500.0);
        assert_eq!(xs(&a, 0), [0.0, 100.0, 200.0]);
        assert_eq!(a.lines[0].segs.iter().map(|s| s.pieces[0].0.as_str()).collect::<Vec<_>>(), ["ab", "cd", "ef"]);
        // Past the last stop, tabs fall to the default width after it.
        let past = lay("abcdefghijklmnop\tx", &[50.0], 0, 0, 800.0);
        assert_eq!(xs(&past, 0)[1], 50.0 + 2.0 * rt::DEFAULT_TAB, "the text ends at 160, past the stop at 50: the next is 50 + 2 x 56 = 162");
        // With no stops: multiples of the default width.
        let plain = lay("abc\tx", &[], 0, 0, 500.0);
        assert_eq!(xs(&plain, 0)[1], rt::DEFAULT_TAB);
        // Stops are cleaned: junk and repeats are dropped, order restored.
        assert_eq!(rt::clean_tabs(&[200.0, f32::NAN, -4.0, 100.0, 100.2, 99999.0]), [100.0, 200.0]);
        // A tab that would not fit wraps instead of running out of the box.
        let wrap = lay("abcdef\tx", &[300.0], 0, 0, 100.0);
        assert_eq!(wrap.lines.len(), 2, "the tab wrapped to a new line");
    }

    #[test]
    fn a_hanging_indent_puts_the_later_lines_in_and_a_bullet_hangs_out_to_the_left() {
        // Width 100 holds 10 characters: "aaaa bbbb cccc" wraps after "aaaa bbbb ".
        let a = lay("aaaa bbbb cccc", &[], 0, 2, 120.0);
        assert_eq!(a.lines.len(), 2);
        assert_eq!(xs(&a, 0), [0.0]);
        assert_eq!(xs(&a, 1), [2.0 * rt::INDENT_PX], "the second line hangs two steps in");
        // A bulleted paragraph: the bullet at the edge, the text after the hang, wrapped lines under the text.
        let b = rt::layout_advanced("aaaa bbbb cccc dddd", &[], &left(), rt::Marks { bullets: true, ..Default::default() }, &[], 0, 2, 1.0, (0.0, 0.0), 140.0, &ten);
        assert!(b.lines.len() >= 2);
        assert_eq!(b.lines[0].segs.len(), 2, "the bullet and the text are separate runs");
        assert_eq!(b.lines[0].segs[0].x, 0.0);
        assert_eq!(b.lines[0].segs[1].x, 2.0 * rt::INDENT_PX);
        assert_eq!(b.lines[1].segs[0].x, 2.0 * rt::INDENT_PX);
        // Without a hang nothing changes: the later lines start at the edge.
        assert_eq!(xs(&lay("aaaa bbbb cccc", &[], 0, 0, 120.0), 1), [0.0]);
    }

    #[test]
    fn columns_pour_the_lines_down_one_column_and_into_the_next() {
        let text = "one\ntwo\nthree\nfour\nfive\nsix\nseven";
        let a = lay(text, &[], 2, 0, 216.0);
        assert_eq!(a.lines.len(), 7);
        // 7 lines in 2 columns: 4 and 3. Column width (216 - 16) / 2 = 100.
        let first: Vec<f32> = a.lines.iter().take(4).map(|l| l.segs[0].x).collect();
        let second: Vec<f32> = a.lines.iter().skip(4).map(|l| l.segs[0].x).collect();
        assert_eq!(first, [0.0; 4]);
        assert_eq!(second, [116.0; 3]);
        assert_eq!(a.lines[4].y, 0.0, "the second column starts at the top");
        assert!(a.lines[3].y > a.lines[2].y);
        assert_eq!(a.height, a.lines[3].y + a.lines[3].h, "the block is as tall as its tallest column");
        // Long text wraps inside its column, not the whole width.
        let narrow = lay("aaaa bbbb cccc dddd", &[], 2, 0, 216.0);
        assert!(narrow.lines.iter().all(|l| l.segs.iter().all(|s| s.x == 0.0 || s.x == 116.0)));
        assert_eq!(narrow.lines.len(), 2, "a column 100 wide holds 9 characters of text per line");
        assert_eq!((narrow.lines[0].segs[0].x, narrow.lines[1].segs[0].x), (0.0, 116.0), "the second line went to the second column");
        // Columns and more than four are held to the limit; one column is the plain layout.
        assert_eq!(lay(text, &[], 9, 0, 400.0).lines.iter().map(|l| l.segs[0].x).fold(0.0, f32::max) as u32, 3 * (((400.0 - 16.0 * 3.0) / 4.0) as u32 + 16));
        assert!(lay(text, &[], 1, 0, 216.0).lines.iter().all(|l| l.segs[0].x == 0.0));
    }

    fn lay_para(text: &str, columns: u8, para: (f32, f32), width: f32) -> rt::Advanced {
        rt::layout_advanced(text, &[], &left(), rt::Marks::default(), &[], columns, 0, 1.0, para, width, &ten)
    }

    #[test]
    fn space_above_and_below_paragraphs_separates_paragraphs_but_not_the_lines_of_one() {
        let plain = lay_para("aa\nbb\ncc", 0, (0.0, 0.0), 200.0);
        let spaced = lay_para("aa\nbb\ncc", 0, (10.0, 6.0), 200.0);
        let h = plain.lines[0].h;
        assert_eq!(plain.lines.iter().map(|l| l.y).collect::<Vec<_>>(), [0.0, h, 2.0 * h]);
        // The first paragraph has nothing above it; each later one has the space below the one before plus its own space above.
        assert_eq!(spaced.lines.iter().map(|l| l.y).collect::<Vec<_>>(), [0.0, h + 16.0, 2.0 * h + 32.0]);
        // The last paragraph has nothing below it: the block is exactly as tall as its lines and the gaps between.
        assert_eq!(spaced.height, 3.0 * h + 32.0);
        // A paragraph that wraps keeps its lines together: the space comes between paragraphs only.
        let wrapped = lay_para("aaaa bbbb cccc\nzz", 0, (10.0, 6.0), 100.0);
        assert_eq!(wrapped.lines.len(), 3);
        assert_eq!(wrapped.lines[1].y, wrapped.lines[0].y + h, "the two lines of one paragraph touch");
        assert_eq!(wrapped.lines[2].y, wrapped.lines[1].y + h + 16.0, "the next paragraph is 16 lower");
        // An empty line is a paragraph of its own.
        let blank = lay_para("aa\n\nbb", 0, (0.0, 5.0), 200.0);
        assert_eq!(blank.lines.len(), 3);
        assert_eq!(blank.lines[2].y, 2.0 * h + 10.0);
        // Only above, or only below, work alone.
        assert_eq!(lay_para("aa\nbb", 0, (7.0, 0.0), 200.0).lines[1].y, h + 7.0);
        assert_eq!(lay_para("aa\nbb", 0, (0.0, 7.0), 200.0).lines[1].y, h + 7.0);
    }

    #[test]
    fn a_column_starts_at_its_top_whatever_the_space_above_and_damaged_numbers_mean_none() {
        // Six one-line paragraphs in two columns of three: the fourth starts the second column at the top, with no space above it.
        let a = lay_para("1\n2\n3\n4\n5\n6", 2, (20.0, 0.0), 216.0);
        assert_eq!(a.lines[3].y, 0.0);
        assert!(a.lines[1].y > a.lines[0].h && a.lines[4].y > a.lines[3].h);
        // Not a number, negative or enormous: none, none, and the largest allowed.
        let none = lay_para("aa\nbb", 0, (0.0, 0.0), 200.0);
        let bad = lay_para("aa\nbb", 0, (f32::NAN, -5.0), 200.0);
        assert_eq!(bad.lines[1].y, none.lines[1].y);
        let huge = lay_para("aa\nbb", 0, (1.0e9, f32::INFINITY), 200.0);
        assert_eq!(huge.lines[1].y, none.lines[1].y + rt::MAX_PARA_SPACE, "the space above is held to the limit, and infinity below means none");
        assert_eq!((rt::clean_para(f32::NAN), rt::clean_para(-1.0), rt::clean_para(40.0), rt::clean_para(f32::INFINITY)), (0.0, 0.0, 40.0, 0.0));
        // The shape asks for the full layout only when there is real spacing to draw.
        let mut s = Shape::new(1, ShapeKind::Rectangle, pos2(0.0, 0.0));
        assert!(!rt::advanced(&s));
        s.space_after = f32::NAN;
        assert!(!rt::advanced(&s), "a damaged number is none");
        s.space_after = 4.0;
        assert!(rt::advanced(&s) && rt::is_rich(&s));
    }

    #[test]
    fn alignment_applies_to_lines_without_tabs_and_empty_text_lays_out_to_nothing() {
        let center = Style { align: HAlign::Center, ..Style::default() };
        let a = rt::layout_advanced("abcd", &[], &center, rt::Marks::default(), &[], 0, 0, 1.0, (0.0, 0.0), 100.0, &ten);
        assert_eq!(a.lines[0].segs[0].x, 30.0, "(100 - 40) / 2");
        let b = rt::layout_advanced("ab\tc", &[], &center, rt::Marks::default(), &[60.0], 0, 0, 1.0, (0.0, 0.0), 100.0, &ten);
        assert_eq!(b.lines[0].segs[0].x, 0.0, "a line with tabs keeps its stops");
        let e = lay("", &[], 3, 2, 100.0);
        assert!(e.lines.iter().all(|l| l.segs.is_empty()));
    }

    #[test]
    fn the_text_block_moves_and_turns_apart_from_the_shape() {
        let mut s = Shape::new(1, ShapeKind::Rectangle, pos2(200.0, 100.0));
        s.size = eframe::egui::vec2(100.0, 40.0);
        let area = eframe::egui::Rect::from_center_size(pos2(0.0, 0.0), s.size);
        // No block: a point of the text area is where the shape puts it.
        let (p, a) = rt::place(&s, 0.0, area, pos2(10.0, 5.0));
        assert!((p - pos2(210.0, 105.0)).length() < 1e-3 && a == 0.0);
        // Moved: the same point moves with it.
        s.block = Some(TextBlock { dx: 30.0, dy: -20.0, angle: 0.0 });
        let (p, _) = rt::place(&s, 0.0, area, pos2(10.0, 5.0));
        assert!((p - pos2(240.0, 85.0)).length() < 1e-3, "{p:?}");
        // Turned a quarter: a point 10 to the right of the middle of the block ends up 10 below it.
        s.block = Some(TextBlock { dx: 0.0, dy: 0.0, angle: 90.0 });
        let (p, a) = rt::place(&s, 0.0, area, pos2(10.0, 0.0));
        assert!((p - pos2(200.0, 110.0)).length() < 1e-3 && a == 90.0, "{p:?} {a}");
        // The shape's own turn carries the block with it, and the block's turn is added.
        let (p, a) = rt::place(&s, 90.0, area, pos2(0.0, 0.0));
        assert!((p - pos2(200.0, 100.0)).length() < 1e-3 && a == 180.0);
        // Damaged numbers can't send it off the page.
        s.block = Some(TextBlock { dx: f32::NAN, dy: 1.0e9, angle: f32::INFINITY });
        let (p, a) = rt::place(&s, 0.0, area, pos2(0.0, 0.0));
        assert!(p.x.is_finite() && p.y.is_finite() && p.y <= 100.0 + 5000.0 + 1.0 && a == 0.0, "{p:?} {a}");
        assert!(!rt::advanced(&Shape::new(2, ShapeKind::Rectangle, pos2(0.0, 0.0))));
        assert!(rt::advanced(&s) && rt::is_rich(&s));
    }
}
