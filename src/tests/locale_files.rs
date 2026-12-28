// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The language files checked against the program's own source text, so they cannot drift apart without a test failing. These read files only (they never switch
//! the language), so they run with every other test:
//! - every message the code sends through `locale::t` (or `tf`, or a template's name and description) has a translation, or is listed here as text that is the
//!   same in every language (an example address, a symbol, a short sample of syntax);
//! - every message a language file translates is still in the source (a translation left behind after a text was reworded is found);
//! - no translation is just the English message copied over; no file holds a damaged character.

use crate::locale::{Locale, whole_entries};
use std::collections::BTreeSet;

/// Every source file of the program (not the tests and not the language files), as (path, text).
pub(crate) fn sources() -> Vec<(String, String)> {
    fn walk(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let p = e.path();
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if p.is_dir() {
                if name != "tests" && name != "locale" && name != "testdata" {
                    walk(&p, out);
                }
            } else if name.ends_with(".rs")
                && !name.ends_with("tests.rs")
                && !name.ends_with("_tests.rs")
                && let Ok(text) = std::fs::read_to_string(&p)
            {
                out.push((p.display().to_string(), text));
            }
        }
    }
    let mut out = Vec::new();
    walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut out);
    out
}

/// A Rust string literal's text, with its escapes (`\"`, `\\`, `\n`, `\u{2026}`) turned into the characters they stand for.
fn unescape(raw: &str) -> String {
    let mut out = String::new();
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('"') => out.push('"'),
            Some('\'') => out.push('\''),
            Some('\\') => out.push('\\'),
            Some('u') => {
                let mut hex = String::new();
                if chars.peek() == Some(&'{') {
                    chars.next();
                    for h in chars.by_ref() {
                        if h == '}' {
                            break;
                        }
                        hex.push(h);
                    }
                }
                if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    out.push(ch);
                }
            }
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => {}
        }
    }
    out
}

/// The string literals in a piece of source text, in order (only plain `"..."` ones).
fn literals(text: &str) -> Vec<String> {
    let bytes: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == '"' {
            let mut raw = String::new();
            i += 1;
            while i < bytes.len() && bytes[i] != '"' {
                if bytes[i] == '\\' && i + 1 < bytes.len() {
                    raw.push(bytes[i]);
                    i += 1;
                }
                raw.push(bytes[i]);
                i += 1;
            }
            out.push(unescape(&raw));
        }
        i += 1;
    }
    out
}

/// The messages the code sends through the language layer: the literal right after `locale::t(` or `locale::tf(`, and the name and description of every template.
fn routed_messages() -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for (path, text) in sources() {
        for marker in ["locale::t(", "locale::tf("] {
            let mut rest = text.as_str();
            while let Some(at) = rest.find(marker) {
                rest = &rest[at + marker.len()..];
                let after = rest.trim_start();
                if after.starts_with('"')
                    && let Some(first) = literals(after).into_iter().next()
                {
                    found.insert(first);
                }
            }
        }
        if path.ends_with("templates.rs") {
            for line in text.lines().filter(|l| l.trim_start().starts_with("(Template::")) {
                for lit in literals(line).into_iter().take(2) {
                    found.insert(lit);
                }
            }
        }
    }
    found
}


/// The top-level arguments of a call, from just after its opening bracket (commas inside brackets and strings do not split).
fn call_args(after_open: &str) -> Vec<String> {
    let chars: Vec<char> = after_open.chars().collect();
    let (mut depth, mut i, mut cur) = (0i32, 0usize, String::new());
    let mut args = Vec::new();
    while i < chars.len() {
        let c = chars[i];
        match c {
            '"' => {
                cur.push(c);
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    if chars[i] == '\\' && i + 1 < chars.len() {
                        cur.push(chars[i]);
                        i += 1;
                    }
                    cur.push(chars[i]);
                    i += 1;
                }
                cur.push('"');
            }
            '(' | '[' | '{' => {
                depth += 1;
                cur.push(c);
            }
            ')' | ']' | '}' => {
                if depth == 0 {
                    args.push(cur.trim().to_string());
                    return args;
                }
                depth -= 1;
                cur.push(c);
            }
            ',' if depth == 0 => {
                args.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(c),
        }
        i += 1;
    }
    args
}

/// A plain literal argument ("...") as its text, or nothing for any other kind of argument (a format!, a variable).
fn plain_literal(arg: &str) -> Option<String> {
    let lits = literals(arg);
    (arg.starts_with('"') && arg.ends_with('"') && lits.len() == 1).then(|| lits[0].clone())
}

/// The ribbon's button labels and hover tips, and the status messages written as plain text, which are shown through the language layer without a `t(` in front.
fn shown_without_t() -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for (_, text) in sources() {
        for (marker, label_at, tip_at) in [("big_button(ui,", 2usize, 4usize), ("menu_big(ui,", 2, 3)] {
            let mut rest = text.as_str();
            while let Some(at) = rest.find(marker) {
                rest = &rest[at + marker.len()..];
                let args = call_args(rest);
                // (the arguments are counted from after "ui,": icon, label, then the flag, then the tip)
                for idx in [label_at - 1, tip_at - 1] {
                    if let Some(lit) = args.get(idx).and_then(|a| plain_literal(a)) {
                        found.insert(lit);
                    }
                }
            }
        }
        let mut rest = text.as_str();
        while let Some(at) = rest.find("status = \"") {
            rest = &rest[at + "status = ".len()..];
            if let Some(first) = literals(rest).into_iter().next() {
                let after_lit = &rest[rest.find('"').map(|i| i + 1).unwrap_or(0)..];
                // the literal ends at the next quote; what follows must be .into() or .to_string()
                if let Some(end) = after_lit.find('"') {
                    let tail = &after_lit[end + 1..];
                    if tail.starts_with(".into()") || tail.starts_with(".to_string()") {
                        found.insert(first);
                    }
                }
            }
        }
    }
    found
}

/// Text that is the same in every language on purpose: example addresses and names typed into hints, symbols, short samples of syntax, and the name of the program.
/// (A multi-line sample cannot be written in a language file, so the ones that start with these words are kept.)
const SAME_IN_EVERY_LANGUAGE: &[&str] = &[
    "B", "I", "S", "U", "1.", "A+", "A-", "A\u{2212}", "x\u{B2}", "x\u{2082}", "\u{2022}\u{2261}", "ACME-", "SW-", "Crosspatch", "AutoCAD (.dxf)", "draw.io (.drawio)",
    "10.1.0.0/24   or   /24   or   255.255.255.0", "10.1.1.10", "10.2.2.20", "Gi1/0/ or Port", "Gi1/0/12, Port 3, Uplink...", "VLAN, Location, Owner...",
    "core, dmz", "e.g. 1/1/*  or  Te*", "e.g. 10.1.0.1", "e.g. C9606R", "e.g. Gi1/0/1", "e.g. Te1/1/1", "https://10.0.0.1  or  ssh://core-sw1",
];
const SAME_IN_EVERY_LANGUAGE_STARTING: &[&str] = &["Fonts from your Mac are used", "One line per connection", "select all", "core1#show interfaces status"];

#[test]
fn every_message_sent_through_the_language_layer_has_a_translation() {
    let swedish: BTreeSet<String> = whole_entries(Locale::Sv).into_iter().map(|(k, _)| k).collect();
    let mut missing = Vec::new();
    let mut all = routed_messages();
    all.extend(shown_without_t());
    for m in all {
        let key = m.trim();
        let core = key.trim_end_matches(|c: char| !c.is_alphanumeric());
        if key.is_empty() || swedish.contains(key) || swedish.contains(core) {
            continue;
        }
        if SAME_IN_EVERY_LANGUAGE.contains(&key) || SAME_IN_EVERY_LANGUAGE_STARTING.iter().any(|p| key.starts_with(p)) {
            continue;
        }
        // A message with no letters, or a single letter (a symbol, a number, a corner mark such as W or H), needs no translation.
        if key.chars().filter(|c| c.is_alphabetic()).count() <= 1 {
            continue;
        }
        missing.push(key.to_string());
    }
    assert!(missing.is_empty(), "{} message(s) go through the language layer with no translation (add them to every language file, or list them in SAME_IN_EVERY_LANGUAGE):\n{}", missing.len(), missing.join("\n"));
}

#[test]
fn no_language_file_keeps_a_translation_for_text_the_program_no_longer_contains() {
    let source: String = sources().into_iter().map(|(_, t)| t).collect::<Vec<_>>().join("\n");
    // The source as the person would see it: escapes turned into characters, so a message written with \u{2026} or \" is found too.
    let seen = unescape(&source);
    // Messages the program builds from parts, so the whole text never appears in the source.
    let built_from_parts: &[&str] = &[
        "Added callout",
        "Added container",
        "Added ellipse",
        "Added note",
        "Added rectangle",
        "Added swimlane",
        "BPMN message flow: select one or more lines first",
        "BPMN sequence flow: select one or more lines first",
        "Network Checks \u{2014} Weak Points",
        "Offset: select a shape first",
        "Trim: select 2 or more shapes first",
    ];
    let mut stale = Vec::new();
    for (key, _) in whole_entries(Locale::Sv) {
        if built_from_parts.contains(&key.as_str()) {
            continue;
        }
        if !seen.contains(&key) && !seen.contains(key.trim_end_matches(|c: char| !c.is_alphanumeric())) {
            stale.push(key);
        }
    }
    stale.sort();
    assert!(stale.is_empty(), "{} translated message(s) are no longer in the program (remove them from every language file, or list them in built_from_parts):\n{}", stale.len(), stale.join("\n"));
}

#[test]
fn no_translation_is_just_the_english_message_copied_over() {
    let mut copied = Vec::new();
    for l in Locale::ALL {
        for (k, v) in whole_entries(l) {
            if k == v && k.split_whitespace().count() >= 3 {
                copied.push(format!("{}: {k}", l.code()));
            }
        }
    }
    copied.sort();
    assert!(copied.is_empty(), "translation left as the English text:\n{}", copied.join("\n"));
}

#[test]
fn language_files_hold_no_damaged_characters_and_no_blank_answers() {
    for l in Locale::ALL {
        for (k, v) in whole_entries(l) {
            assert!(!v.contains('\u{FFFD}') && !k.contains('\u{FFFD}'), "{}: damaged character in \"{k}\"", l.code());
            assert!(!v.trim().is_empty(), "{}: blank answer for \"{k}\"", l.code());
            assert!(v == v.trim(), "{}: spaces around the answer of \"{k}\"", l.code());
            assert!(!v.contains('\t') && !v.contains('\n'), "{}: tab or line break inside the answer of \"{k}\"", l.code());
        }
    }
}
