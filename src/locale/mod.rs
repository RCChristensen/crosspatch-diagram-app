// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Language and spelling. Every message in the program is written in US English, which is the default and needs no translation. A language or a
//! spelling is one text file in this folder (`en-US.txt`, `en-GB.txt`) that lists what differs, plus one line in [`Locale::ALL`]: nothing else in the
//! program changes. Text goes through [`t`] on its way to the screen: the ribbon (tabs, buttons, groups and menu items), window titles and the status bar
//! already do, and any other place can be routed through it as it is touched. Four exist: US English (default), UK English spelling, and Swedish and Danish
//! (`sv-SE.txt`, `da-DK.txt`, which translate the messages listed in them and leave every other message in English until its line is added; they were
//! written without a native speaker and should be read by one). A spelling file lists words; a language file starts with `@whole` and lists whole messages.
//!
//! The choice is saved with the other settings (`Privacy::language`, as the code such as `en-US`). Nothing here reads anything from the Mac or the network:
//! the files are built into the program.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Locale {
    /// English, US spelling: the default.
    #[default]
    EnUs,
    /// English, UK spelling.
    EnGb,
    /// Swedish.
    Sv,
    /// Danish.
    Da,
    /// Spanish.
    Es,
    /// French.
    Fr,
    /// German.
    De,
    /// Italian.
    It,
    /// Portuguese (Brazil).
    Pt,
}

impl Locale {
    pub const ALL: [Locale; 9] = [Locale::EnUs, Locale::EnGb, Locale::Sv, Locale::Da, Locale::Es, Locale::Fr, Locale::De, Locale::It, Locale::Pt];
    /// The code saved in the settings.
    pub fn code(self) -> &'static str {
        match self {
            Locale::EnUs => "en-US",
            Locale::EnGb => "en-GB",
            Locale::Sv => "sv-SE",
            Locale::Da => "da-DK",
            Locale::Es => "es-ES",
            Locale::Fr => "fr-FR",
            Locale::De => "de-DE",
            Locale::It => "it-IT",
            Locale::Pt => "pt-BR",
        }
    }
    /// The name shown to the person (each language in its own name, so it can be found whatever language is on).
    pub fn label(self) -> &'static str {
        match self {
            Locale::EnUs => "English (United States)",
            Locale::EnGb => "English (United Kingdom)",
            Locale::Sv => "Svenska",
            Locale::Da => "Dansk",
            Locale::Es => "Español",
            Locale::Fr => "Français",
            Locale::De => "Deutsch",
            Locale::It => "Italiano",
            Locale::Pt => "Português (Brasil)",
        }
    }
    /// A saved code back to a locale; anything unknown (or missing) is the default, US English.
    pub fn from_code(code: &str) -> Locale {
        Locale::ALL.into_iter().find(|l| l.code().eq_ignore_ascii_case(code.trim())).unwrap_or_default()
    }
    /// The text of this locale's file, built into the program.
    fn file(self) -> &'static str {
        match self {
            Locale::EnUs => include_str!("en-US.txt"),
            Locale::EnGb => include_str!("en-GB.txt"),
            Locale::Sv => include_str!("sv-SE.txt"),
            Locale::Da => include_str!("da-DK.txt"),
            Locale::Es => include_str!("es-ES.txt"),
            Locale::Fr => include_str!("fr-FR.txt"),
            Locale::De => include_str!("de-DE.txt"),
            Locale::It => include_str!("it-IT.txt"),
            Locale::Pt => include_str!("pt-BR.txt"),
        }
    }
    fn index(self) -> u8 {
        Locale::ALL.iter().position(|l| *l == self).unwrap_or(0) as u8
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// The language in use now.
pub fn current() -> Locale {
    Locale::ALL.get(CURRENT.load(Ordering::Relaxed) as usize).copied().unwrap_or_default()
}

pub fn set_current(l: Locale) {
    CURRENT.store(l.index(), Ordering::Relaxed);
}

/// One locale's entries. Two kinds of file: a spelling file (`en-GB.txt`) lists single words, matched whole in any capitalization, and phrases; a language
/// file (`sv-SE.txt`, `da-DK.txt`) starts with the line `@whole` and lists whole messages, each replaced only when the message is exactly that text
/// (apart from a trailing arrow, dots or colon, which are kept), so a short word never changes inside a longer sentence.
struct Catalog {
    words: HashMap<String, String>,
    phrases: Vec<(String, String)>,
    whole: HashMap<String, String>,
}

/// One line of a locale file as (message, answer): the two are separated by a tab when the message or answer itself contains an `=`, otherwise by the first `=`.
fn split_entry(line: &str) -> Option<(&str, &str)> {
    line.split_once('\t').or_else(|| line.split_once('='))
}

fn parse(text: &str) -> Catalog {
    let mut c = Catalog { words: HashMap::new(), phrases: Vec::new(), whole: HashMap::new() };
    let whole_mode = text.lines().any(|l| l.trim() == "@whole");
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with('@')) {
        let Some((key, value)) = split_entry(line) else { continue };
        let (key, value) = (key.trim(), value.trim());
        if key.is_empty() || value.is_empty() {
            continue;
        }
        if whole_mode {
            c.whole.insert(key.to_string(), value.to_string());
        } else if key.contains(char::is_whitespace) {
            c.phrases.push((key.to_string(), value.to_string()));
        } else {
            c.words.insert(key.to_lowercase(), value.to_string());
        }
    }
    c
}

fn catalog(l: Locale) -> &'static Catalog {
    static CATALOGS: OnceLock<Vec<Catalog>> = OnceLock::new();
    &CATALOGS.get_or_init(|| Locale::ALL.iter().map(|l| parse(l.file())).collect())[l.index() as usize]
}

/// The answer in the same capitalization as the word it replaces.
fn match_case(original: &str, answer: &str) -> String {
    let first_upper = original.chars().next().is_some_and(char::is_uppercase);
    if original.chars().count() > 1 && original.chars().all(|c| !c.is_alphabetic() || c.is_uppercase()) {
        answer.to_uppercase()
    } else if first_upper {
        let mut a = answer.chars();
        a.next().map(|f| f.to_uppercase().collect::<String>() + a.as_str()).unwrap_or_default()
    } else {
        answer.to_string()
    }
}

/// `text` in the given locale. US English (and any text with nothing to change) comes back as it is, without copying.
pub fn translate(l: Locale, text: &str) -> Cow<'_, str> {
    let c = catalog(l);
    if !c.whole.is_empty() {
        return translate_whole(c, text);
    }
    if c.words.is_empty() && c.phrases.is_empty() {
        return Cow::Borrowed(text);
    }
    let mut out: Cow<str> = Cow::Borrowed(text);
    for (key, value) in &c.phrases {
        if out.contains(key.as_str()) {
            out = Cow::Owned(out.replace(key.as_str(), value));
        }
    }
    if c.words.is_empty() {
        return out;
    }
    let s = out.as_ref();
    let mut result = String::new();
    let mut changed = false;
    let mut word_start: Option<usize> = None;
    let mut last = 0;
    for (i, ch) in s.char_indices().chain(std::iter::once((s.len(), ' '))) {
        let in_word = ch.is_alphabetic() || (ch == '\'' && word_start.is_some());
        match (word_start, in_word) {
            (None, true) => word_start = Some(i),
            (Some(start), false) => {
                let word = &s[start..i];
                if let Some(answer) = c.words.get(&word.to_lowercase()) {
                    result.push_str(&s[last..start]);
                    result.push_str(&match_case(word, answer));
                    last = i;
                    changed = true;
                }
                word_start = None;
            }
            _ => {}
        }
    }
    if !changed {
        return out;
    }
    result.push_str(&s[last..]);
    Cow::Owned(result)
}

/// A language file's answer for a whole message: the message itself, or the message without a trailing arrow, dots or colon (put back after the answer).
/// A message with no entry stays as it is (English), so a language can be filled in a little at a time.
fn translate_whole<'a>(c: &Catalog, text: &'a str) -> Cow<'a, str> {
    if let Some(answer) = c.whole.get(text) {
        return Cow::Owned(answer.clone());
    }
    // Spaces in front of or behind the message (an indent, a trailing space) are kept and the message between them is looked up.
    let inner = text.trim();
    if inner.is_empty() {
        return Cow::Borrowed(text);
    }
    let lead = &text[..text.len() - text.trim_start().len()];
    let tail = &text[text.trim_end().len()..];
    if let Some(answer) = c.whole.get(inner) {
        return Cow::Owned(format!("{lead}{answer}{tail}"));
    }
    let core = inner.trim_end_matches(|ch: char| !ch.is_alphanumeric());
    if core.len() < inner.len()
        && !core.is_empty()
        && let Some(answer) = c.whole.get(core)
    {
        return Cow::Owned(format!("{lead}{answer}{}{tail}", &inner[core.len()..]));
    }
    Cow::Borrowed(text)
}

/// `text` in the language in use now: the way every message goes to the screen.
pub fn t(text: &str) -> Cow<'_, str> {
    translate(current(), text)
}

/// A list heading such as `    Switches (12)` or `Hidden (3)` in the language in use now: the indent and the count in brackets are kept, the name between
/// is translated (a name with no entry, such as a vendor's, stays as it is).
pub fn heading(text: &str) -> String {
    let body = text.trim_start();
    let indent = &text[..text.len() - body.len()];
    let (core, count) = match body.rfind(" (") {
        Some(i) if body.ends_with(')') => (&body[..i], &body[i..]),
        _ => (body, ""),
    };
    format!("{indent}{}{count}", t(core))
}

/// Every whole message a language file translates (message, answer), for the tests that look for English left on the screen.
#[cfg(test)]
pub(crate) fn whole_entries(l: Locale) -> Vec<(String, String)> {
    catalog(l).whole.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
}

/// A message with `{}` marks for numbers or names, in the language in use now, the marks filled in order: `tf("Page {} of {}", &[&1, &4])`.
pub fn tf(template: &str, args: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::new();
    let mut rest: &str = &t(template);
    for a in args {
        let Some(i) = rest.find("{}") else { break };
        out.push_str(&rest[..i]);
        out.push_str(&a.to_string());
        rest = &rest[i + 2..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn us_english_is_the_default_and_comes_back_untouched() {
        assert_eq!(Locale::default(), Locale::EnUs);
        assert_eq!(current(), Locale::EnUs, "no test may leave another language switched on");
        assert!(matches!(translate(Locale::EnUs, "Fill color and center"), Cow::Borrowed(_)));
        assert_eq!(t("Neighbors"), "Neighbors");
        assert_eq!(Locale::from_code("en-US"), Locale::EnUs);
        assert_eq!(Locale::from_code(""), Locale::EnUs);
        assert_eq!(Locale::from_code("xx-YY"), Locale::EnUs, "an unknown saved language falls back to the default");
    }

    #[test]
    fn the_saved_language_defaults_to_us_english_and_settings_from_before_it_existed_still_load() {
        assert_eq!(crate::privacy::Privacy::default().language, "en-US");
        let old = crate::privacy::Privacy::from_json(r#"{"autosave":true,"keep_history":false}"#).expect("an older settings file loads");
        assert_eq!(Locale::from_code(&old.language), Locale::EnUs);
        let chosen = crate::privacy::Privacy::from_json(r#"{"language":"en-GB"}"#).unwrap();
        assert_eq!(Locale::from_code(&chosen.language), Locale::EnGb);
    }

    #[test]
    fn uk_spelling_changes_whole_words_and_keeps_capitalization() {
        let uk = |s: &str| translate(Locale::EnGb, s).into_owned();
        assert_eq!(uk("Fill color"), "Fill colour");
        assert_eq!(uk("COLORS"), "COLOURS");
        assert_eq!(uk("Centered gray text"), "Centred grey text");
        assert_eq!(uk("Expected neighbors (4)."), "Expected neighbours (4).");
        assert_eq!(uk("Nothing recognized yet."), "Nothing recognised yet.");
        // Whole words only: a longer word that merely contains one is left alone, and so is text with no match.
        assert_eq!(uk("Centerpiece and colorado"), "Centerpiece and colorado");
        assert!(matches!(translate(Locale::EnGb, "Home Insert Design"), Cow::Borrowed(_)));
        // The license wording is not changed (a noun and a verb in the US reading).
        assert_eq!(uk("License"), "License");
    }

    #[test]
    fn every_locale_file_is_well_formed_and_every_uk_entry_differs_from_its_key() {
        for l in Locale::ALL {
            for line in l.file().lines().map(str::trim).filter(|x| !x.is_empty() && !x.starts_with('#') && !x.starts_with('@')) {
                let (k, v) = split_entry(line).unwrap_or_else(|| panic!("{}: not `key = value`: {line}", l.code()));
                assert!(!k.trim().is_empty() && !v.trim().is_empty(), "{}: {line}", l.code());
                // (A spelling file lists only what differs; a language file may keep a word that is the same in both languages.)
                assert!(l != Locale::EnGb || k.trim() != v.trim(), "{}: {line}", l.code());
            }
            assert_eq!(Locale::from_code(l.code()), l);
        }
    }

    #[test]
    fn swedish_and_danish_replace_whole_messages_only_and_keep_a_trailing_arrow_or_dots() {
        let sv = |s: &str| translate(Locale::Sv, s).into_owned();
        let da = |s: &str| translate(Locale::Da, s).into_owned();
        assert_eq!((sv("File"), da("File")), ("Arkiv".to_string(), "Filer".to_string()));
        assert_eq!(sv("Save As\u{2026}"), "Spara som\u{2026}");
        assert_eq!(da("Fill \u{25BE}"), "Udfyldning \u{25BE}");
        assert_eq!(da("Pivot diagram..."), "Pivotdiagram...");
        assert_eq!(sv("Rotate Right 90\u{B0}"), "Rotera 90\u{B0} åt höger");
        // A short word inside a longer message is never changed, and a message with no entry stays English.
        assert_eq!(sv("Fill the page with color"), "Fill the page with color");
        assert_eq!(da("Something nobody translated"), "Something nobody translated");
        assert!(matches!(translate(Locale::Sv, "Something nobody translated"), Cow::Borrowed(_)));
        assert_eq!(translate(Locale::Sv, "").as_ref(), "");
        assert_eq!(translate(Locale::Da, "...").as_ref(), "...");
        // Numbers and names are filled into the translated message, in order.
        let fill = |l: Locale, t: &str, a: &[&dyn std::fmt::Display]| {
            let mut out = String::new();
            let tr = translate(l, t).into_owned();
            let mut rest = tr.as_str();
            for x in a {
                let i = rest.find("{}").unwrap();
                out.push_str(&rest[..i]);
                out.push_str(&x.to_string());
                rest = &rest[i + 2..];
            }
            out + rest
        };
        assert_eq!(fill(Locale::Sv, "Page {} of {}", &[&2, &5]), "Sida 2 av 5");
        assert_eq!(fill(Locale::Da, "{} items selected", &[&3]), "3 elementer markeret");
        assert_eq!(tf("Page {} of {}", &[&2, &5]), "Page 2 of 5", "US English is the message itself");
    }

    #[test]
    fn swedish_and_danish_cover_the_same_messages_and_keep_every_placeholder() {
        // Every language file (not the spelling file) lists the same messages as the Swedish one, and keeps every {} mark.
        let languages: Vec<Locale> = Locale::ALL.into_iter().filter(|l| !parse(l.file()).whole.is_empty()).collect();
        assert!(languages.len() >= 7, "only {} language files", languages.len());
        let sv = parse(Locale::Sv.file());
        assert!(sv.whole.len() > 250, "the Swedish file has only {} messages", sv.whole.len());
        for l in &languages {
            let cat = parse(l.file());
            let mut missing: Vec<_> = sv.whole.keys().filter(|k| !cat.whole.contains_key(*k)).collect();
            let mut extra: Vec<_> = cat.whole.keys().filter(|k| !sv.whole.contains_key(*k)).collect();
            missing.sort();
            extra.sort();
            assert!(missing.is_empty() && extra.is_empty(), "{}: messages missing {missing:?}, messages the others do not have {extra:?}", l.code());
            for (k, v) in &cat.whole {
                assert_eq!(k.matches("{}").count(), v.matches("{}").count(), "{}: the {{}} marks of \"{k}\" and its answer differ", l.code());
            }
        }
        // No message listed twice in one file (the second would silently win).
        for l in languages {
            let mut seen = std::collections::HashSet::new();
            for line in l.file().lines().map(str::trim).filter(|x| !x.is_empty() && !x.starts_with('#') && !x.starts_with('@')) {
                let key = split_entry(line).unwrap().0.trim().to_string();
                assert!(seen.insert(key.clone()), "{}: \"{key}\" is listed twice", l.code());
            }
        }
    }

    #[test]
    fn list_headings_keep_their_indent_and_count_and_translate_the_name() {
        // `heading` uses the language in use (US English here), so it is the heading itself.
        assert_eq!(heading("    Switches (12)"), "    Switches (12)");
        assert_eq!(heading("Hidden (3)"), "Hidden (3)");
        assert_eq!(heading("Data Center"), "Data Center");
        // The parts it works on, in the other languages (the stencil names, and a trailing ellipsis kept).
        assert_eq!(translate(Locale::Sv, "Hidden").as_ref(), "Dolda");
        assert_eq!(translate(Locale::Da, "Data Center").as_ref(), "Datacenter");
        assert_eq!(translate(Locale::Sv, "Loading\u{2026}").as_ref(), "Läser in\u{2026}");
    }

    #[test]
    fn the_program_text_is_us_spelling_so_a_uk_spelling_never_slips_in() {
        // Every UK spelling in the catalog must be absent from the program's own source text (the program is written in US English).
        let uk = parse(Locale::EnGb.file());
        let src = include_str!("../ribbon/home.rs");
        for word in uk.words.values() {
            let hit = src.split(|c: char| !c.is_alphabetic()).any(|w| w.eq_ignore_ascii_case(word));
            assert!(!hit, "the UK spelling \"{word}\" is in the program text");
        }
    }
}
