// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Language switching. Switching back and forth must never mix languages up: after any order of switches a screen looks exactly as it did the first time in
//! that language, English comes back exactly as it was, and nothing that a language translates is left in English on the screen. The hunt also writes what
//! stays in English (hover tips, dialog text and messages not yet translated) to the test output, so the gaps are known.
//! It switches the whole program's language, so it is run by hand, by itself:
//! `cargo test languages -- --ignored --test-threads=1 --nocapture` (one at a time: they share the language).

use super::ui::Harness;
use crate::app::*;
use crate::locale::{Locale, set_current};
use std::collections::{BTreeMap, BTreeSet};

type Scenes = BTreeMap<String, BTreeSet<String>>;

fn lines_of(h: &Harness) -> BTreeSet<String> {
    h.last_text.lines().map(str::to_string).collect()
}

/// A program with the example drawing, ready.
fn fresh() -> Harness {
    let mut h = Harness::new();
    h.app.new_from_template(crate::templates::Template::Example);
    for _ in 0..3 {
        h.frame();
    }
    h
}

/// Every scene worth looking at in the language in use: each ribbon tab with nothing selected, a shape selected and a connector selected, then each command that
/// opens a window, one at a time.
fn scenes_in(l: Locale) -> Scenes {
    set_current(l);
    let mut out = Scenes::new();
    let mut broken: BTreeSet<String> = BTreeSet::new();
    // A word broken across two rows is a fault, except in a path or an address (those have no spaces to break at).
    let note_broken = |broken: &mut BTreeSet<String>, h: &Harness, scene: &str| {
        for w in h.broken_words.iter().filter(|w| !w.contains(['/', '\\', '.', ':', '_', '@', '#']) && !w.chars().any(|c| c.is_ascii_digit())) {
            broken.insert(format!("{scene}: {w}"));
        }
    };
    let mut h = fresh();
    for tab in [Tab::File, Tab::Home, Tab::Insert, Tab::Design, Tab::View, Tab::Review, Tab::Network, Tab::Servers, Tab::Data] {
        h.app.tab = tab;
        let shape = h.app.cur().shapes.first().map(|s| s.id);
        let conn = h.app.cur().connectors.first().map(|c| c.id);
        let picks: [(&str, Vec<Sel>); 3] = [("nothing selected", vec![]), ("shape selected", shape.map(Sel::Shape).into_iter().collect()), ("connector selected", conn.map(Sel::Conn).into_iter().collect())];
        for (what, selection) in picks {
            h.app.selection = selection;
            for _ in 0..4 {
                h.frame();
            }
            note_broken(&mut broken, &h, &format!("{tab:?}, {what}"));
            out.insert(format!("{tab:?}, {what}"), lines_of(&h));
        }
    }
    for cmd in crate::commands::COMMANDS {
        let mut h = fresh();
        let ctx = h.ctx.clone();
        (cmd.run)(&mut h.app, &ctx);
        for _ in 0..5 {
            h.frame();
        }
        note_broken(&mut broken, &h, &format!("window: {}", cmd.name));
        out.insert(format!("window: {}", cmd.name), lines_of(&h));
    }
    out.insert("broken words".to_string(), broken);
    out
}

#[test]
#[ignore = "switches the language for the whole program: run by itself"]
fn languages_do_not_mix_when_switching() {
    let first: BTreeMap<Locale, Scenes> = Locale::ALL.iter().map(|l| (*l, scenes_in(*l))).collect();
    let mut problems = Vec::new();
    // Switch in several orders and look again: every language must give the very same screens.
    for order in [[Locale::Sv, Locale::De, Locale::EnUs, Locale::Fr, Locale::Sv], [Locale::EnGb, Locale::Pt, Locale::EnUs, Locale::Es, Locale::It], [Locale::Da, Locale::It, Locale::De, Locale::Pt, Locale::EnUs]] {
        for l in order {
            let again = scenes_in(l);
            for (scene, lines) in &first[&l] {
                if again.get(scene) != Some(lines) {
                    let now = again.get(scene).cloned().unwrap_or_default();
                    problems.push(format!(
                        "[{}] \"{scene}\" changed after switching: now has {:?}, before had {:?}",
                        l.code(),
                        now.difference(lines).take(3).collect::<Vec<_>>(),
                        lines.difference(&now).take(3).collect::<Vec<_>>()
                    ));
                }
            }
        }
    }
    // No word is broken across two rows anywhere (ribbon, panels, windows), in any language.
    for l in Locale::ALL {
        if let Some(broken) = first[&l].get("broken words").filter(|b| !b.is_empty()) {
            problems.push(format!("[{}] words broken across two rows: {:?}", l.code(), broken.iter().take(12).collect::<Vec<_>>()));
        }
    }
    // Nothing that a language translates may be left in English on its screens.
    let english = &first[&Locale::EnUs];
    let english_lines: BTreeSet<&String> = english.values().flatten().collect();
    for l in Locale::ALL.into_iter().filter(|l| !crate::locale::whole_entries(*l).is_empty()) {
        let entries: BTreeMap<String, String> = crate::locale::whole_entries(l).into_iter().collect();
        let answers: BTreeSet<&str> = entries.values().map(|v| v.trim_end_matches(|c: char| !c.is_alphanumeric())).collect();
        let mut leftover = BTreeSet::new();
        let mut untranslated = BTreeSet::new();
        for (scene, lines) in &first[&l] {
            for line in lines {
                let core = line.trim().trim_end_matches(|c: char| !c.is_alphanumeric());
                // (Words that are the drawing's own content, not the program's: shape and stencil names, the font called Default, data and theme names, and what the
                // title block and legend draw onto the page, are English in every language on purpose.)
                let content = ["Container", "Note", "Default", "Legend", "Print", "Speed", "Author", "Date", "Site", "Title", "Revision", "Name", "100%", "Example network (27 devices)", "Example servers (a small data center)", "Example network and servers (where they overlap)"].iter().any(|c| *c == core || *c == line.trim());
                // (A word that is also what another message translates to, such as Italian "Data" for "Date" and English "Data", is not English left behind.)
                if !content && !answers.contains(core) && [core, line.trim()].iter().any(|k| entries.get(*k).is_some_and(|answer| answer != k)) {
                    if !leftover.iter().any(|x: &String| x.starts_with(&format!("{} [", line.trim()))) {
                        leftover.insert(format!("{} [{scene}]", line.trim()));
                    }
                } else if core.chars().filter(|c| c.is_alphabetic()).count() >= 3 && !answers.contains(core) && english_lines.contains(line) {
                    untranslated.insert(format!("{}\t{scene}", line.trim()));
                }
            }
        }
        if !leftover.is_empty() {
            problems.push(format!("[{}] English left where a translation exists: {:?}", l.code(), leftover.iter().take(200).collect::<Vec<_>>()));
        }
        eprintln!("[{}] {} different texts stay in English, for example: {:?}", l.code(), untranslated.len(), untranslated.iter().take(5000).collect::<Vec<_>>());
    }
    set_current(Locale::default());
    assert!(problems.is_empty(), "{} problem(s):\n{}", problems.len(), problems.join("\n"));
}

/// A window left open while the language is switched stays where it was and does not open a second copy of itself.
#[test]
#[ignore = "switches the language for the whole program: run by itself"]
fn an_open_window_stays_put_when_the_language_changes() {
    set_current(Locale::EnUs);
    let mut h = fresh();
    let ctx = h.ctx.clone();
    let cmd = crate::commands::COMMANDS.iter().find(|c| c.name == "Comments").expect("there is a Comments command");
    (cmd.run)(&mut h.app, &ctx);
    for _ in 0..6 {
        h.frame();
    }
    let windows = |h: &Harness| h.ctx.memory(|m| m.areas().visible_layer_ids().into_iter().filter(|l| l.order == eframe::egui::Order::Middle).filter_map(|l| m.area_rect(l.id)).collect::<Vec<_>>());
    let before = windows(&h);
    assert_eq!(before.len(), 1, "one window is open");
    for l in [Locale::Sv, Locale::Da, Locale::EnGb, Locale::EnUs] {
        set_current(l);
        for _ in 0..6 {
            h.frame();
        }
        let now = windows(&h);
        assert_eq!(now.len(), 1, "{}: still one window", l.code());
        assert!((now[0].min - before[0].min).length() < 1.0, "{}: the window moved from {:?} to {:?}", l.code(), before[0].min, now[0].min);
    }
    set_current(Locale::default());
}
