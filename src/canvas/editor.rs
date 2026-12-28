// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The label editor, its toolbar and rich text actions.

use super::*;

pub(super) fn text_editor(app: &mut App, ui: &mut Ui, view: &View) {
    let Some(sel) = app.editing else { return };
    let page = app.cur();
    let (rect, style) = match sel {
        Sel::Shape(id) => match page.shape(id) {
            Some(s) => {
                let tr = render::text_rect_local(s);
                let c = view.to_screen(s.to_page(tr.center()));
                let size = (tr.size() * view.zoom).max(vec2(80.0, 26.0));
                (Rect::from_center_size(c, size), s.style)
            }
            None => {
                app.editing = None;
                return;
            }
        },
        Sel::Conn(id) => match page.connector(id) {
            Some(c) => {
                let mid = view.to_screen(c.label_spot(&page.connector_path(c)));
                (Rect::from_center_size(mid, vec2(140.0, 30.0)), c.style)
            }
            None => {
                app.editing = None;
                return;
            }
        },
    };
    let align = match style.align {
        HAlign::Left => egui::Align::LEFT,
        HAlign::Center => egui::Align::Center,
        HAlign::Right => egui::Align::RIGHT,
    };
    let font = FontId::new((style.font_size * view.zoom * 1.05).max(8.0), crate::fonts::family(style.font));
    let frame = egui::Frame::new().fill(Color32::from_rgba_unmultiplied(255, 255, 255, 235)).stroke(Stroke::new(1.0, SELECT)).inner_margin(2);
    let editor_id = Id::unique("label_editor");
    let ctx = ui.ctx().clone();
    let is_shape = matches!(sel, Sel::Shape(_));
    // Keep the styles lined up with the text as it is typed.
    sync_rich(app);
    let selection = || {
        egui::TextEdit::load_state(&ctx, editor_id).and_then(|s| s.cursor.char_range()).map(|r| (r.primary.index.0.min(r.secondary.index.0), r.primary.index.0.max(r.secondary.index.0)))
    };
    let selected = selection().filter(|(a, b)| b > a);
    // Keys: Cmd-B, Cmd-I, Cmd-U act on the selected text.
    let mut action: Option<RichAction> = None;
    if is_shape {
        ui.input_mut(|i| {
            for (key, act) in [(egui::Key::B, RichAction::Bold), (egui::Key::I, RichAction::Italic), (egui::Key::U, RichAction::Underline)] {
                if i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, key)) {
                    action = Some(act);
                }
            }
        });
    }
    // The little toolbar over the editor (only for a shape's own label).
    let mut toolbar_rect = Rect::NOTHING;
    let mut toolbar_pick: Option<RichAction> = None;
    if is_shape {
        let top = if rect.min.y > 70.0 { rect.min.y - 34.0 } else { rect.max.y + 6.0 };
        let (bullets, spacing, numbered, bullet_style) = match sel {
            Sel::Shape(id) => app.cur().shape(id).map(|s| (s.bullets, s.line_spacing, s.numbered, s.bullet_style)).unwrap_or((false, 0.0, false, 0)),
            _ => (false, 0.0, false, 0),
        };
        let n = app.edit_text.chars().count();
        let (from, to) = selected.unwrap_or((0, 0));
        let on = |f: fn(&CharStyle) -> bool| crate::richtext::all(&app.edit_rich, n, from, to, f);
        let (b_on, i_on, u_on, s_on, m_on) = (on(|c| c.bold), on(|c| c.italic), on(|c| c.underline), on(|c| c.strike), on(|c| c.mono));
        let (sup_on, sub_on) = (on(|c| c.script > 0), on(|c| c.script < 0));
        let area = egui::Area::new(Id::unique("label_toolbar")).order(egui::Order::Foreground).fixed_pos(pos2(rect.min.x, top)).show(&ctx, |ui| {
            egui::Frame::popup(ui.style()).inner_margin(3).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let btn = |ui: &mut Ui, label: egui::RichText, tip: &str, pressed: bool, act: RichAction| -> Option<RichAction> {
                        ui.add(egui::Button::new(label).selected(pressed).min_size(vec2(22.0, 20.0))).on_hover_text(tip).clicked().then_some(act)
                    };
                    let mut picked: Option<RichAction> = None;
                    picked = picked.or(btn(ui, egui::RichText::new(&*crate::locale::t("B")).strong(), "Bold (Cmd-B): select text first", b_on, RichAction::Bold));
                    btn(ui, egui::RichText::new(&*crate::locale::t("I")).italics(), "Italic (Cmd-I)", i_on, RichAction::Italic);
                    picked = picked.or(btn(ui, egui::RichText::new(&*crate::locale::t("U")).underline(), "Underline (Cmd-U)", u_on, RichAction::Underline));
                    btn(ui, egui::RichText::new(&*crate::locale::t("S")).strikethrough(), "Strike-through", s_on, RichAction::Strike);
                    picked = picked.or(btn(ui, egui::RichText::new(&*crate::locale::t("M")).monospace(), "Typewriter lettering", m_on, RichAction::Mono));
                    picked = picked.or(btn(ui, egui::RichText::new(&*crate::locale::t("x\u{b2}")), "Superscript (raised and smaller)", sup_on, RichAction::Script(1)));
                    picked = picked.or(btn(ui, egui::RichText::new(&*crate::locale::t("x\u{2082}")), "Subscript (lowered and smaller)", sub_on, RichAction::Script(-1)));
                    picked = picked.or(btn(ui, egui::RichText::new(&*crate::locale::t("A\u{2212}")), "Smaller text", false, RichAction::Size(-2.0)));
                    picked = picked.or(btn(ui, egui::RichText::new(&*crate::locale::t("A+")), "Bigger text", false, RichAction::Size(2.0)));
                    for (c, name) in RICH_COLORS {
                        let (r, resp) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::click());
                        ui.painter().rect_filled(r, 3.0, c);
                        if resp.on_hover_text(format!("{name} text")).clicked() {
                            picked = picked.or(Some(RichAction::Color(Some(c))));
                        }
                    }
                    picked = picked.or(btn(ui, egui::RichText::new(&*crate::locale::t("\u{2715}")), "Back to the shape's own color", false, RichAction::Color(None)));
                    ui.separator();
                    picked = picked.or(btn(ui, egui::RichText::new(&*crate::locale::t("\u{2022}\u{2261}")), "Bullets on every line", bullets && !numbered, RichAction::Bullets));
                    picked = picked.or(btn(ui, egui::RichText::new(crate::richtext::bullet_char(bullet_style).to_string()), "Bullet look: tap to step through a dot, a dash, a chevron and a star", false, RichAction::BulletStyle));
                    picked = picked.or(btn(ui, egui::RichText::new(&*crate::locale::t("1.")), "Numbered lines (1. 2. 3.)", numbered, RichAction::Numbered));
                    picked = picked.or(btn(ui, egui::RichText::new(&*crate::locale::t("\u{21e4}")), "Move the label out", false, RichAction::Indent(-1)));
                    picked = picked.or(btn(ui, egui::RichText::new(&*crate::locale::t("\u{21e5}")), "Move the label in (indent)", false, RichAction::Indent(1)));
                    btn(ui, egui::RichText::new(if spacing > 0.0 { format!("\u{2195}{spacing}") } else { "\u{2195}".to_string() }), "Line spacing: tap to step through 1, 1.15, 1.5, 2", spacing > 0.0, RichAction::Spacing);
                    picked = picked.or(btn(ui, egui::RichText::new(&*crate::locale::t("Clear")), "Remove all formatting from this label", false, RichAction::Clear));
                    toolbar_pick = picked;
                });
            });
        });
        toolbar_rect = area.response.rect;
        action = action.or(toolbar_pick);
    }
    let prev = app.edit_rich_text.clone();
    let rich = app.edit_rich.clone();
    let spacing_now = match sel {
        Sel::Shape(id) => app.cur().shape(id).map(crate::richtext::spacing).unwrap_or(1.0),
        _ => 1.0,
    };
    let zoom = view.zoom;
    let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, wrap: f32| {
        let t = text.as_str();
        let styles = if t == prev { rich.clone() } else { crate::richtext::reconcile(&prev, t, &rich) };
        let mut job = crate::richtext::layout_job(t, &styles, &style, spacing_now, crate::richtext::Marks::default(), zoom, wrap, Color32::from_gray(20), crate::richtext::Pass::All);
        keep_spaces_while_typing(&mut job);
        // Bold can't be drawn with these fonts while typing: bold text shows darker than the rest.
        if styles.iter().any(|c| c.bold) {
            for sec in &mut job.sections {
                if sec.format.color == Color32::from_gray(20) && !styles.is_empty() {
                    sec.format.color = Color32::from_gray(90);
                }
            }
            let mut at = 0;
            for (txt, st) in crate::richtext::runs(t, &styles) {
                let len = txt.len();
                if st.bold {
                    for sec in job.sections.iter_mut().filter(|sec| sec.byte_range.start.0 >= at && sec.byte_range.end.0 <= at + len) {
                        if sec.format.color == Color32::from_gray(90) {
                            sec.format.color = Color32::BLACK;
                        }
                    }
                }
                at += len;
            }
        }
        ui.painter().layout_job(job)
    };
    // A label with tab stops takes the Tab key as a tab (everywhere else Tab moves on).
    let wants_tabs = matches!(app.editing, Some(Sel::Shape(id)) if app.cur().shape(id).is_some_and(|s| !s.tabs.is_empty()));
    let resp = ui.put(
        rect,
        egui::TextEdit::multiline(&mut app.edit_text)
            .id(editor_id)
            .lock_focus(wants_tabs)
            .font(font)
            .text_color(Color32::from_gray(20))
            .align(egui::Align2([align, egui::Align::TOP]))
            .frame(frame)
            .desired_rows(1)
            .desired_width(rect.width())
            .layouter(&mut layouter),
    );
    sync_rich(app);
    if let Some(r) = selection() {
        app.edit_sel = Some(r);
    }
    // A press on the toolbar must not end the edit.
    let on_toolbar = ui.input(|i| i.pointer.any_down() && i.pointer.interact_pos().is_some_and(|p| toolbar_rect.contains(p)));
    if let Some(act) = action {
        apply_rich_action(app, act, if selected.is_some() { selected } else { app.edit_sel.filter(|(a, b)| b > a) });
        // Put the selection back and keep typing.
        if let Some((a, b)) = app.edit_sel
            && let Some(mut st) = egui::TextEdit::load_state(&ctx, editor_id) {
                st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(a), egui::text::CCursor::new(b))));
                st.store(&ctx, editor_id);
            }
        resp.request_focus();
        return;
    }
    if app.edit_focus {
        resp.request_focus();
        app.edit_focus = false;
    } else if on_toolbar && resp.lost_focus() {
        resp.request_focus();
        if let Some((a, b)) = app.edit_sel
            && let Some(mut st) = egui::TextEdit::load_state(&ctx, editor_id) {
                st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(a), egui::text::CCursor::new(b))));
                st.store(&ctx, editor_id);
            }
    } else if resp.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.commit_edit();
    }
}

#[derive(Clone, Copy)]
pub(super) enum RichAction {
    Bold,
    Italic,
    Underline,
    Strike,
    Mono,
    Size(f32),
    Color(Option<Color32>),
    /// Raised (1) or lowered (-1).
    Script(i8),
    Bullets,
    /// Step through the bullet looks (turning bullets on first if they are off).
    BulletStyle,
    Numbered,
    /// Move the label in (1) or out (-1) by one step.
    Indent(i8),
    Spacing,
    Clear,
}

pub(super) const RICH_COLORS: [(Color32, &str); 7] = [
    (Color32::from_rgb(0x1A, 0x1A, 0x1A), "Black"),
    (Color32::from_rgb(0xD9, 0x3B, 0x3B), "Red"),
    (Color32::from_rgb(0xF0, 0x8C, 0x00), "Orange"),
    (Color32::from_rgb(0x2E, 0x9B, 0x4F), "Green"),
    (Color32::from_rgb(0x1E, 0x6F, 0xD9), "Blue"),
    (Color32::from_rgb(0x7B, 0x3F, 0xC4), "Purple"),
    (Color32::from_rgb(0x80, 0x80, 0x80), "Gray"),
];

/// Line the styles of the label being edited up with its text.
pub(super) fn sync_rich(app: &mut App) {
    if app.edit_text != app.edit_rich_text {
        app.edit_rich = crate::richtext::reconcile(&app.edit_rich_text, &app.edit_text, &app.edit_rich);
        app.edit_rich_text = app.edit_text.clone();
    }
}

pub(super) fn apply_rich_action(app: &mut App, act: RichAction, range: Option<(usize, usize)>) {
    let Some(Sel::Shape(id)) = app.editing else { return };
    let n = app.edit_text.chars().count();
    match act {
        RichAction::Bullets | RichAction::BulletStyle | RichAction::Numbered | RichAction::Indent(_) | RichAction::Spacing => {
            app.checkpoint();
            if let Some(s) = app.cur_mut().shape_mut(id) {
                match act {
                    // Bullets and numbers are alternatives.
                    RichAction::Bullets => {
                        s.bullets = !(s.bullets && !s.numbered);
                        s.numbered = false;
                    }
                    RichAction::BulletStyle => {
                        // Bullets come on if they were off; otherwise the look moves on to the next.
                        if s.bullets && !s.numbered {
                            s.bullet_style = (s.bullet_style + 1) % crate::richtext::BULLETS.len() as u8;
                        }
                        s.bullets = true;
                        s.numbered = false;
                    }
                    RichAction::Numbered => {
                        s.numbered = !s.numbered;
                        s.bullets = false;
                    }
                    RichAction::Indent(d) => s.indent = (s.indent as i16 + d as i16).clamp(0, crate::richtext::MAX_INDENT as i16) as u8,
                    _ => {
                        let steps = [0.0f32, 1.15, 1.5, 2.0];
                        let at = steps.iter().position(|v| (*v - s.line_spacing).abs() < 0.01).unwrap_or(0);
                        s.line_spacing = steps[(at + 1) % steps.len()];
                    }
                }
            }
        }
        RichAction::Clear => {
            app.edit_rich.clear();
            if let Some(s) = app.cur_mut().shape_mut(id) {
                s.bullets = false;
                s.bullet_style = 0;
                s.numbered = false;
                s.indent = 0;
                s.line_spacing = 0.0;
            }
        }
        _ => {
            // With nothing selected, the whole label.
            let (from, to) = range.unwrap_or((0, n));
            let base = app.cur().shape(id).map(|s| s.style).unwrap_or_default();
            let first = app.edit_rich.get(from).copied().unwrap_or_default();
            let all_on = |f: fn(&CharStyle) -> bool| crate::richtext::all(&app.edit_rich, n, from, to, f);
            let turn_on = match act {
                RichAction::Bold => !all_on(|c| c.bold),
                RichAction::Italic => !all_on(|c| c.italic),
                RichAction::Underline => !all_on(|c| c.underline),
                RichAction::Strike => !all_on(|c| c.strike),
                RichAction::Mono => !all_on(|c| c.mono),
                RichAction::Script(d) => !all_on(if d > 0 { |c: &CharStyle| c.script > 0 } else { |c: &CharStyle| c.script < 0 }),
                _ => true,
            };
            let size = crate::richtext::run_size(&base, &first);
            crate::richtext::apply(&mut app.edit_rich, n, from, to, |c| match act {
                RichAction::Bold => c.bold = turn_on,
                RichAction::Italic => c.italic = turn_on,
                RichAction::Underline => c.underline = turn_on,
                RichAction::Strike => c.strike = turn_on,
                RichAction::Mono => c.mono = turn_on,
                RichAction::Script(d) => c.script = if turn_on { d } else { 0 },
                RichAction::Size(d) => c.size = Some((crate::richtext::run_size(&base, c).max(size.min(c.size.unwrap_or(size))) + d).clamp(6.0, 96.0)),
                RichAction::Color(col) => c.color = col,
                _ => {}
            });
        }
    }
}

/// While a label is being typed, a space at the end of it must show at once (the cursor moves on); the text layout leaves trailing spaces out of a row's width by
/// default, which for centred or right-aligned text meant a space only appeared when the next letter was typed.
pub(super) fn keep_spaces_while_typing(job: &mut egui::text::LayoutJob) {
    job.keep_trailing_whitespace = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_space_at_the_end_of_centred_text_widens_the_row_at_once() {
        let ctx = egui::Context::default();
        let width = |keep: bool| {
            let mut w = 0.0;
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))), ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| {
                let style = Style { align: HAlign::Center, ..Style::default() };
                let mut job = crate::richtext::layout_job("core   ", &[], &style, 1.0, crate::richtext::Marks::default(), 1.0, f32::INFINITY, Color32::BLACK, crate::richtext::Pass::All);
                if keep {
                    keep_spaces_while_typing(&mut job);
                }
                w = ui.painter().layout_job(job).rect.width();
            });
            out.textures_delta.clear();
            w
        };
        assert!(width(true) > width(false) + 5.0, "with the spaces kept the row is wider: {} vs {}", width(true), width(false));
    }
}
