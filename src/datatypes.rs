// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Types for shape data: a field can be text (the default), a number, an amount of money, a date or a yes/no.
//! A typed field is checked as it is typed and tidied up when you leave it (a date becomes 2026-11-09, a number loses stray spaces, yes/no is Yes or No).
//! The type belongs to the field's name on that shape. It is kept in the drawing and, hidden, in a saved Visio file (Visio itself shows the field as text).

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DataType {
    #[default]
    Text,
    Number,
    Currency,
    Date,
    YesNo,
}

impl DataType {
    pub const ALL: [DataType; 5] = [DataType::Text, DataType::Number, DataType::Currency, DataType::Date, DataType::YesNo];

    /// The full name, for the drop-down list.
    pub fn name(self) -> String {
        match self {
            DataType::Text => crate::locale::t("Text"),
            DataType::Number => crate::locale::t("Number"),
            DataType::Currency => crate::locale::t("Currency"),
            DataType::Date => crate::locale::t("Date"),
            DataType::YesNo => crate::locale::t("Yes or no"),
        }
        .to_string()
    }

    /// A few characters for the small box beside the field.
    pub fn short(self) -> &'static str {
        match self {
            DataType::Text => "Abc",
            DataType::Number => "123",
            DataType::Currency => "0.00",
            DataType::Date => "Date",
            DataType::YesNo => "Y/N",
        }
    }

    /// The value as it should be kept, or why it is not acceptable. An empty value is always fine (the field is just not filled in).
    pub fn tidy(self, value: &str) -> Result<String, &'static str> {
        let v = value.trim();
        if v.is_empty() {
            return Ok(String::new());
        }
        match self {
            DataType::Text => Ok(value.to_string()),
            DataType::Number | DataType::Currency => {
                // Thousands separators and a currency sign in front are allowed and dropped.
                let cleaned: String = v.trim_start_matches(['$', '\u{20AC}', '\u{A3}', '\u{A5}']).chars().filter(|c| *c != ',' && *c != '_' && !c.is_whitespace()).collect();
                let n: f64 = cleaned.parse().map_err(|_| "Not a number")?;
                if !n.is_finite() || n.abs() > 1e15 {
                    return Err("Not a number");
                }
                Ok(if self == DataType::Currency { format!("{n:.2}") } else { trim_zeros(n) })
            }
            DataType::Date => {
                let day = crate::wizards::parse_date(v).ok_or("Not a date (try 2026-11-09)")?;
                let (y, m, d) = crate::wizards::civil_from_days(day);
                Ok(format!("{y:04}-{m:02}-{d:02}"))
            }
            DataType::YesNo => match v.to_ascii_lowercase().as_str() {
                "yes" | "y" | "true" | "1" | "on" => Ok("Yes".into()),
                "no" | "n" | "false" | "0" | "off" => Ok("No".into()),
                _ => Err("Yes or no"),
            },
        }
    }

}

fn trim_zeros(n: f64) -> String {
    let s = format!("{n:.6}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The saved form of a shape's field types, kept in a hidden cell of a Visio file: `Label=Number;Label2=Date`.
pub fn to_cell(types: &std::collections::BTreeMap<String, DataType>) -> String {
    serde_json::to_string(types).unwrap_or_default()
}

/// The field types read back from the hidden cell (anything unreadable, or too long, is left out).
pub fn from_cell(text: &str) -> std::collections::BTreeMap<String, DataType> {
    if text.len() > 8192 {
        return Default::default();
    }
    let map: std::collections::BTreeMap<String, DataType> = serde_json::from_str(text).unwrap_or_default();
    map.into_iter().filter(|(k, t)| *t != DataType::Text && k.chars().count() <= 80).take(64).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_type_accepts_what_it_should_tidies_it_and_refuses_the_rest() {
        assert_eq!(DataType::Number.tidy(" 1,234.50 "), Ok("1234.5".into()));
        assert_eq!(DataType::Number.tidy("-7"), Ok("-7".into()));
        assert!(DataType::Number.tidy("ten").is_err() && DataType::Number.tidy("1e999").is_err() && DataType::Number.tidy("NaN").is_err() && DataType::Number.tidy("inf").is_err());
        assert_eq!(DataType::Currency.tidy("$1,200"), Ok("1200.00".into()));
        assert_eq!(DataType::Currency.tidy("3.456"), Ok("3.46".into()));
        assert_eq!(DataType::Date.tidy("9/11/2026").map(|d| d.len()), Ok(10));
        assert_eq!(DataType::Date.tidy("2026-3-5"), Ok("2026-03-05".into()));
        assert!(DataType::Date.tidy("soon").is_err());
        for yes in ["Yes", "y", "TRUE", "1", "on"] {
            assert_eq!(DataType::YesNo.tidy(yes), Ok("Yes".into()), "{yes}");
        }
        for no in ["No", "n", "false", "0", "OFF"] {
            assert_eq!(DataType::YesNo.tidy(no), Ok("No".into()), "{no}");
        }
        assert!(DataType::YesNo.tidy("maybe").is_err());
        // Empty is always fine, and text is never changed.
        for t in DataType::ALL {
            assert_eq!(t.tidy("  "), Ok(String::new()), "{t:?}");
        }
        assert_eq!(DataType::Text.tidy("  as typed  "), Ok("  as typed  ".into()));
    }

    #[test]
    fn the_saved_form_is_small_safe_and_round_trips() {
        let mut m = std::collections::BTreeMap::new();
        m.insert("Cost".to_string(), DataType::Currency);
        m.insert("Install date".to_string(), DataType::Date);
        assert_eq!(from_cell(&to_cell(&m)), m);
        assert!(from_cell("not json").is_empty() && from_cell(&"x".repeat(9000)).is_empty());
        assert!(from_cell("{\"A\":\"Text\"}").is_empty(), "text is the default and is not kept");
        assert!(from_cell("{\"A\":\"Hologram\"}").is_empty(), "an unknown type is dropped, not guessed");
    }
}
