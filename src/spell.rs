// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Spell check of shape text using the macOS spelling dictionary.

use crate::app::*;
use eframe::egui::{self, Color32, RichText};

pub struct Issue {
    pub page: usize,
    pub sel: Sel,
    pub word: String,
    pub guesses: Vec<String>,
    pub context: String,
}

#[derive(Default)]
pub struct SpellState {
    pub open: bool,
    pub issues: Vec<Issue>,
    pub index: usize,
    pub ignored: std::collections::HashSet<String>,
    pub done_note: String,
}

/// Words a network diagram is full of that aren't spelling mistakes: hostnames, IPs, model numbers.
fn worth_checking(w: &str) -> bool {
    w.chars().count() > 1
        && !w.chars().any(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '_' | '/' | ':' | '@'))
        && !(w.chars().all(|c| c.is_uppercase()) && w.chars().count() <= 6)
}

#[cfg(target_os = "macos")]
mod mac {
    use objc2_app_kit::NSSpellChecker;
    use objc2_foundation::{NSRange, NSString};

    /// Misspelled words in `text` with up to five suggestions each.
    pub fn check(text: &str) -> Vec<(String, Vec<String>)> {
        let checker = NSSpellChecker::sharedSpellChecker();
        let ns = NSString::from_str(text);
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut out = Vec::new();
        let mut start = 0usize;
        while start < units.len() {
            let r = checker.checkSpellingOfString_startingAt(&ns, start as isize);
            if r.location == usize::MAX || r.length == 0 || r.location < start {
                break;
            }
            let end = (r.location + r.length).min(units.len());
            let word = String::from_utf16_lossy(&units[r.location..end]);
            let guesses = checker
                .guessesForWordRange_inString_language_inSpellDocumentWithTag(NSRange::new(r.location, r.length), &ns, None, 0)
                .map(|a| a.iter().take(5).map(|s| s.to_string()).collect())
                .unwrap_or_default();
            out.push((word, guesses));
            start = end;
        }
        out
    }

    pub fn learn(word: &str) {
        NSSpellChecker::sharedSpellChecker().learnWord(&NSString::from_str(word));
    }
}

#[cfg(not(target_os = "macos"))]
mod mac {
    pub fn check(_: &str) -> Vec<(String, Vec<String>)> {
        Vec::new()
    }
    pub fn learn(_: &str) {}
}

/// Replace whole-word occurrences of `from` in `s`.
fn replace_word(s: &mut String, from: &str, to: &str, first_only: bool) -> bool {
    let mut out = String::new();
    let mut rest = s.as_str();
    let mut changed = false;
    while let Some(i) = rest.find(from) {
        let before_ok = rest[..i].chars().last().is_none_or(|c| !c.is_alphanumeric());
        let after_ok = rest[i + from.len()..].chars().next().is_none_or(|c| !c.is_alphanumeric());
        out.push_str(&rest[..i]);
        if before_ok && after_ok && !(first_only && changed) {
            out.push_str(to);
            changed = true;
        } else {
            out.push_str(from);
        }
        rest = &rest[i + from.len()..];
    }
    out.push_str(rest);
    if changed {
        *s = out;
    }
    changed
}

impl App {
    pub fn start_spellcheck(&mut self) {
        self.commit_edit();
        let mut issues = Vec::new();
        for (pi, page) in self.doc.pages.iter().enumerate() {
            let items = page
                .shapes
                .iter()
                .map(|s| {
                    let mut t = s.text.clone();
                    for d in &s.data {
                        t.push('\n');
                        t.push_str(&d.value);
                    }
                    (Sel::Shape(s.id), t)
                })
                .chain(page.connectors.iter().map(|c| (Sel::Conn(c.id), c.text.clone())));
            for (sel, text) in items {
                if text.trim().is_empty() {
                    continue;
                }
                for (word, guesses) in mac::check(&text) {
                    if worth_checking(&word) && !self.spell.ignored.contains(&word.to_lowercase()) {
                        let context = text.replace('\n', " ").chars().take(80).collect();
                        issues.push(Issue { page: pi, sel, word, guesses, context });
                    }
                }
            }
        }
        self.spell.done_note = if issues.is_empty() { crate::locale::t("No spelling mistakes found.").into_owned() } else { String::new() };
        self.spell.issues = issues;
        self.spell.index = 0;
        self.spell.open = true;
        self.show_issue();
    }

    fn show_issue(&mut self) {
        if let Some(i) = self.spell.issues.get(self.spell.index) {
            let (page, sel) = (i.page, i.sel);
            self.switch_page(page);
            self.selection = vec![sel];
        }
    }

    fn next_issue(&mut self) {
        self.spell.index += 1;
        // Skip words ignored meanwhile.
        while self.spell.issues.get(self.spell.index).is_some_and(|i| self.spell.ignored.contains(&i.word.to_lowercase())) {
            self.spell.index += 1;
        }
        if self.spell.index >= self.spell.issues.len() {
            self.spell.done_note = "Spelling check complete.".into();
        } else {
            self.show_issue();
        }
    }

    fn change_word(&mut self, to: &str, everywhere: bool) {
        let Some(issue) = self.spell.issues.get(self.spell.index) else { return };
        let (page, sel, word) = (issue.page, issue.sel, issue.word.clone());
        self.checkpoint();
        let fix = |t: &mut String| replace_word(t, &word, to, !everywhere);
        if everywhere {
            for p in &mut self.doc.pages {
                for s in &mut p.shapes {
                    fix(&mut s.text);
                    for d in &mut s.data {
                        fix(&mut d.value);
                    }
                }
                for c in &mut p.connectors {
                    fix(&mut c.text);
                }
            }
            let w = word.clone();
            self.spell.issues.retain(|i| i.word != w);
            self.spell.index = self.spell.index.saturating_sub(1);
            if self.spell.issues.is_empty() {
                self.spell.done_note = "Spelling check complete.".into();
                return;
            }
            self.spell.index = self.spell.index.min(self.spell.issues.len() - 1);
            self.show_issue();
            return;
        }
        let p = &mut self.doc.pages[page];
        match sel {
            Sel::Shape(id) => {
                if let Some(s) = p.shape_mut(id)
                    && !fix(&mut s.text) {
                        for d in &mut s.data {
                            if fix(&mut d.value) {
                                break;
                            }
                        }
                    }
            }
            Sel::Conn(id) => {
                if let Some(c) = p.connectors.iter_mut().find(|c| c.id == id) {
                    fix(&mut c.text);
                }
            }
        }
        self.next_issue();
    }

    pub fn spell_window(&mut self, ctx: &egui::Context) {
        if !self.spell.open {
            return;
        }
        let mut open = true;
        let mut action: Option<(String, String)> = None;
        crate::app::window("Spelling").open(&mut open).resizable(false).collapsible(false).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.set_width(340.0);
            match self.spell.issues.get(self.spell.index).filter(|_| self.spell.done_note.is_empty()) {
                None => {
                    ui.label(RichText::new(if self.spell.done_note.is_empty() { "Spelling check complete." } else { &self.spell.done_note }).size(14.0));
                    ui.add_space(6.0);
                    if ui.add(crate::app::primary_button(&*crate::locale::t("Check Again"))).clicked() {
                        action = Some(("again".into(), String::new()));
                    }
                }
                Some(issue) => {
                    ui.label(RichText::new(format!("Not in dictionary: \u{201C}{}\u{201D}", issue.word)).size(14.0).strong().color(Color32::from_rgb(0xC0, 0x39, 0x2B)));
                    ui.label(RichText::new(&issue.context).size(11.5).color(Color32::from_gray(100)));
                    ui.label(RichText::new(format!("{} of {}", self.spell.index + 1, self.spell.issues.len())).size(11.0).color(Color32::from_gray(120)));
                    ui.add_space(6.0);
                    ui.label(&*crate::locale::t("Suggestions:"));
                    ui.horizontal_wrapped(|ui| {
                        if issue.guesses.is_empty() {
                            ui.label(RichText::new(&*crate::locale::t("(none)")).color(Color32::from_gray(120)));
                        }
                        for g in &issue.guesses {
                            if ui.button(g).on_hover_text(&*crate::locale::t("Change to this")).clicked() {
                                action = Some(("change".into(), g.clone()));
                            }
                        }
                    });
                    ui.add_space(6.0);
                    let first = issue.guesses.first().cloned().unwrap_or_default();
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!first.is_empty(), crate::app::primary_button(&*crate::locale::t("Change"))).clicked() {
                            action = Some(("change".into(), first.clone()));
                        }
                        if ui.add_enabled(!first.is_empty(), crate::app::primary_button(&*crate::locale::t("Change All"))).clicked() {
                            action = Some(("changeall".into(), first.clone()));
                        }
                        if ui.button(&*crate::locale::t("Ignore")).clicked() {
                            action = Some(("ignore".into(), String::new()));
                        }
                        if ui.button(&*crate::locale::t("Ignore All")).clicked() {
                            action = Some(("ignoreall".into(), String::new()));
                        }
                    });
                    if ui.add(crate::app::primary_button(&*crate::locale::t("Add to Dictionary"))).on_hover_text(&*crate::locale::t("Teach your Mac's dictionary this word")).clicked() {
                        action = Some(("learn".into(), String::new()));
                    }
                }
            }
        });
        self.spell.open = open;
        let Some((what, to)) = action else { return };
        let word = self.spell.issues.get(self.spell.index).map(|i| i.word.clone()).unwrap_or_default();
        match what.as_str() {
            "change" => self.change_word(&to, false),
            "changeall" => self.change_word(&to, true),
            "ignore" => self.next_issue(),
            "ignoreall" => {
                self.spell.ignored.insert(word.to_lowercase());
                self.next_issue();
            }
            "learn" => {
                mac::learn(&word);
                self.spell.ignored.insert(word.to_lowercase());
                self.next_issue();
            }
            "again" => self.start_spellcheck(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_words_only() {
        let mut s = "teh cat and teh dog in tehran".to_string();
        assert!(replace_word(&mut s, "teh", "the", true));
        assert_eq!(s, "the cat and teh dog in tehran");
        replace_word(&mut s, "teh", "the", false);
        assert_eq!(s, "the cat and the dog in tehran");
        assert!(!worth_checking("10.0.0.1") && !worth_checking("core-sw1") && !worth_checking("VLAN") && worth_checking("Recieve"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn mac_dictionary_finds_mistakes() {
        let found = mac::check("Recieve the requst");
        let words: Vec<&str> = found.iter().map(|w| w.0.as_str()).collect();
        assert!(words.contains(&"Recieve") && words.contains(&"requst"), "{words:?}");
    }
}
