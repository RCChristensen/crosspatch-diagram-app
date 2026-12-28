// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Calendar export: the notes typed into the day boxes of a calendar page (File > From Template > Calendar) become all-day
//! events in an iCalendar file (.ics). The app never talks to the Calendar app or any account itself (it has no network access
//! and no calendar permission): the person chooses where to save the file, then opens it in Calendar, which asks which
//! calendar to add the events to. Nothing is added until they say yes there.

use crate::model::*;

/// Most events one file holds.
const MAX_EVENTS: usize = 400;

const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];

/// One note on one day.
#[derive(Debug, PartialEq)]
pub struct Event {
    pub date: (i64, i64, i64),
    pub summary: String,
    pub notes: String,
}

/// The (year, month) a calendar page is for, read from its name ("November 2026").
fn month_of(name: &str) -> Option<(i64, i64)> {
    let lower = name.to_lowercase();
    let mut words = lower.split_whitespace();
    let month = words.clone().find_map(|w| MONTHS.iter().position(|m| *m == w))? as i64 + 1;
    let year = words.find_map(|w| w.parse::<i64>().ok().filter(|y| (1900..=2200).contains(y)))?;
    Some((year, month))
}

/// The notes on a calendar page: a day box is a shape whose first line is the day number, and whatever is typed under it is the
/// note. Days with no note are left out. None if the page is not a calendar.
pub fn events(page: &Page) -> Option<Vec<Event>> {
    let (year, month) = month_of(&page.name)?;
    let mut out: Vec<Event> = Vec::new();
    for s in &page.shapes {
        let mut lines = s.text.lines();
        let Some(day) = lines.next().and_then(|l| l.trim().parse::<i64>().ok()).filter(|d| (1..=31).contains(d)) else { continue };
        let notes: Vec<&str> = lines.map(str::trim).filter(|l| !l.is_empty()).collect();
        if notes.is_empty() || out.len() >= MAX_EVENTS {
            continue;
        }
        let first = crate::wizards::days_from_civil(year, month, 1);
        let d = first + day - 1;
        // A box for a day that the month does not have (the 31st of a short month) is not an event.
        let (y2, m2, d2) = crate::wizards::civil_from_days(d);
        if (y2, m2) != (year, month) {
            continue;
        }
        out.push(Event { date: (y2, m2, d2), summary: notes[0].to_string(), notes: notes[1..].join("\n") });
    }
    out.sort_by_key(|e| e.date);
    Some(out)
}

/// Text escaped for an iCalendar value.
fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace("\r\n", "\\n").replace(['\n', '\r'], "\\n")
}

/// A content line cut into lines of at most 75 bytes (continuation lines start with a space), as the format asks.
fn fold(line: &str) -> String {
    let mut out = String::new();
    let mut len = 0;
    for c in line.chars() {
        if len + c.len_utf8() > 74 {
            out.push_str("\r\n ");
            len = 1;
        }
        out.push(c);
        len += c.len_utf8();
    }
    out.push_str("\r\n");
    out
}

fn date_text((y, m, d): (i64, i64, i64)) -> String {
    format!("{y:04}{m:02}{d:02}")
}

/// The iCalendar file for these events. `stamp` is the creation time as YYYYMMDDTHHMMSSZ.
pub fn to_ics(events: &[Event], stamp: &str) -> String {
    let mut out = String::new();
    for l in ["BEGIN:VCALENDAR", "VERSION:2.0", "PRODID:-//Crosspatch//Calendar page//EN", "CALSCALE:GREGORIAN"] {
        out.push_str(&fold(l));
    }
    for (i, e) in events.iter().enumerate() {
        let next = crate::wizards::civil_from_days(crate::wizards::days_from_civil(e.date.0, e.date.1, e.date.2) + 1);
        out.push_str(&fold("BEGIN:VEVENT"));
        out.push_str(&fold(&format!("UID:{}-{}@crosspatch.invalid", date_text(e.date), i + 1)));
        out.push_str(&fold(&format!("DTSTAMP:{stamp}")));
        out.push_str(&fold(&format!("DTSTART;VALUE=DATE:{}", date_text(e.date))));
        out.push_str(&fold(&format!("DTEND;VALUE=DATE:{}", date_text(next))));
        out.push_str(&fold(&format!("SUMMARY:{}", escape(&e.summary))));
        if !e.notes.is_empty() {
            out.push_str(&fold(&format!("DESCRIPTION:{}", escape(&e.notes))));
        }
        out.push_str(&fold("END:VEVENT"));
    }
    out.push_str(&fold("END:VCALENDAR"));
    out
}

/// The current time as YYYYMMDDTHHMMSSZ.
fn now_stamp() -> String {
    let secs = crate::wizards::unix_secs();
    let (y, m, d) = crate::wizards::civil_from_days(secs.div_euclid(86_400));
    let t = secs.rem_euclid(86_400);
    format!("{y:04}{m:02}{d:02}T{:02}{:02}{:02}Z", t / 3600, t % 3600 / 60, t % 60)
}

/// The .ics file for a calendar page, or why there is nothing to export.
pub fn page_to_ics(page: &Page) -> Result<String, String> {
    let Some(list) = events(page) else {
        return Err("this page is not a calendar (use File > From Template > Calendar)".into());
    };
    if list.is_empty() {
        return Err("no day box has a note yet: type something under the date in a day box".into());
    }
    Ok(to_ics(&list, &now_stamp()))
}

impl crate::app::App {
    /// File > Calendar > Export Calendar: save the notes on this calendar page as an .ics file. Opening that file in Calendar asks
    /// which calendar to add the events to, so nothing reaches anyone's calendar without their say-so there.
    pub fn export_calendar(&mut self) {
        match page_to_ics(self.cur()) {
            Ok(_) => self.save_dialog_ics(),
            Err(why) => self.status = format!("Nothing to export: {why}"),
        }
    }
}

impl crate::app::App {
    /// File > Calendar > Add to Calendar: make the .ics file in the app's own temporary folder and hand it to the Calendar app. Calendar
    /// shows the events and asks which calendar to add them to; nothing is added unless the person confirms there.
    pub fn add_to_calendar(&mut self) {
        match calendar_temp_file(self.cur()) {
            Ok(path) => {
                self.status = if crate::macwin::open_file(&path) {
                    "Opened in Calendar \u{2014} it asks which calendar to add the events to; nothing is added until you say so".into()
                } else {
                    format!("Couldn't open Calendar. Use Export Calendar and open the file {} yourself", path.file_name().unwrap_or_default().to_string_lossy())
                };
            }
            Err(why) => self.status = format!("Nothing to add: {why}"),
        }
    }
}

/// Write the page's events to a file in the temporary folder, to be opened in Calendar.
pub fn calendar_temp_file(page: &Page) -> Result<std::path::PathBuf, String> {
    let text = page_to_ics(page)?;
    // A new private file in the folder the app clears when it starts and quits (nothing from the page name is in its name).
    let path = crate::privacy::new_private_temp("calendar", "ics").map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calendar() -> Page {
        let mut doc = Document::blank();
        crate::templates::calendar_doc(&mut doc, 2026, 11);
        doc.pages.remove(0)
    }

    fn note(page: &mut Page, day: &str, text: &str) {
        let s = page.shapes.iter_mut().find(|s| s.text == day).unwrap();
        s.text = format!("{day}\n{text}");
    }

    #[test]
    fn notes_in_day_boxes_become_all_day_events_and_empty_days_do_not() {
        let mut p = calendar();
        assert!(page_to_ics(&p).is_err(), "no notes yet, nothing to export");
        note(&mut p, "14", "Dentist, 3pm\nBring the forms; ask about braces");
        note(&mut p, "3", "Rent due");
        let ev = events(&p).unwrap();
        assert_eq!(ev.len(), 2);
        assert_eq!(ev[0], Event { date: (2026, 11, 3), summary: "Rent due".into(), notes: String::new() });
        assert_eq!(ev[1].date, (2026, 11, 14));
        let ics = to_ics(&ev, "20261115T120000Z");
        assert!(ics.starts_with("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n") && ics.ends_with("END:VCALENDAR\r\n"));
        assert!(ics.contains("DTSTART;VALUE=DATE:20261114\r\nDTEND;VALUE=DATE:20261115\r\n"));
        assert!(ics.contains("SUMMARY:Dentist\\, 3pm\r\n"), "commas are escaped");
        assert!(ics.contains("DESCRIPTION:Bring the forms\\; ask about braces\r\n"));
        assert_eq!(ics.matches("BEGIN:VEVENT").count(), 2);
        assert!(!ics.contains("http") && !ics.contains("ATTENDEE") && !ics.contains("ORGANIZER"), "no address, no people, no links");
    }

    #[test]
    fn the_calendar_hand_over_file_is_made_in_the_temporary_folder() {
        let mut p = calendar();
        assert!(calendar_temp_file(&p).is_err(), "nothing to add without notes");
        note(&mut p, "20", "Team lunch");
        let path = calendar_temp_file(&p).unwrap();
        assert!(path.starts_with(std::env::temp_dir()) && path.extension().is_some_and(|e| e == "ics"));
        assert!(std::fs::read_to_string(&path).unwrap().contains("SUMMARY:Team lunch"));
        assert!(!path.to_string_lossy().contains("November"), "nothing from the page is in the file's name");
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0, "readable by this account only");
        assert_ne!(calendar_temp_file(&p).unwrap(), path, "every hand-over is a new file");
    }

    #[test]
    fn the_last_day_of_a_month_ends_on_the_first_of_the_next_and_long_lines_are_folded() {
        let ev = [Event { date: (2026, 12, 31), summary: "x".repeat(200), notes: String::new() }];
        let ics = to_ics(&ev, "20261115T120000Z");
        assert!(ics.contains("DTEND;VALUE=DATE:20270101"));
        assert!(ics.split("\r\n").all(|l| l.len() <= 75), "every line is at most 75 bytes");
    }

    #[test]
    fn only_calendar_pages_with_a_month_in_their_name_export() {
        let mut p = calendar();
        note(&mut p, "5", "x");
        p.name = "Page-1".into();
        assert!(page_to_ics(&p).is_err());
        p.name = "February 2027".into();
        note(&mut p, "30", "no such day"); // (a box numbered 30 on a February page is ignored)
        assert!(events(&p).unwrap().iter().all(|e| e.date.1 == 2));
    }
}
