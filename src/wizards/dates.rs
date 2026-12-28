// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Dates: days and calendar dates, many spellings of a date, today.

// ---------------------------------------------------------------- dates

/// Days since 1970-01-01 of a calendar date (proleptic Gregorian).
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

pub(super) fn valid(y: i64, m: i64, d: i64) -> bool {
    (1900..=2200).contains(&y) && (1..=12).contains(&m) && d >= 1 && d <= [31, if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][(m - 1) as usize]
}

/// A date as days since 1970: "2026-11-09", "9/11/2026" (day first, unless the second number can't be a month),
/// "9 Nov 2026" or an Excel date number.
pub fn parse_date(text: &str) -> Option<i64> {
    let t = text.trim();
    let t = t.split(['T', ' ']).next().filter(|a| a.contains('-') || a.contains('/') || a.contains('.')).unwrap_or(t);
    let nums: Vec<&str> = t.split(['-', '/', '.']).collect();
    if nums.len() == 3 {
        let p: Vec<Option<i64>> = nums.iter().map(|n| n.trim().parse::<i64>().ok()).collect();
        if let [Some(a), Some(b), Some(c)] = p[..] {
            let (y, m, d) = if nums[0].trim().len() == 4 {
                (a, b, c)
            } else {
                let y = if c < 100 { 2000 + c } else { c };
                // 13/5/2026 is day first; 5/13/2026 is month first; 5/6/2026 is read day first.
                if b > 12 && a <= 12 { (y, a, b) } else { (y, b, a) }
            };
            return valid(y, m, d).then(|| days_from_civil(y, m, d));
        }
    }
    // "9 Nov 2026" / "Nov 9, 2026"
    let months = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let words: Vec<String> = text.trim().split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty()).map(|w| w.to_lowercase()).collect();
    if words.len() == 3 {
        let month = words.iter().find_map(|w| months.iter().position(|m| w.starts_with(m)).map(|i| i as i64 + 1));
        let nums: Vec<i64> = words.iter().filter_map(|w| w.trim_end_matches(['s', 't', 'n', 'd', 'r', 'h']).parse().ok()).collect();
        if let (Some(m), [a, b]) = (month, &nums[..]) {
            let (d, y) = if *a > 31 { (*b, *a) } else { (*a, *b) };
            return valid(y, m, d).then(|| days_from_civil(y, m, d));
        }
    }
    // An Excel date serial.
    let n: f64 = t.parse().ok()?;
    if n.is_finite() && (20_000.0..=100_000.0).contains(&n) {
        return Some(n.floor() as i64 - 25_569);
    }
    None
}

/// Seconds since 1970-01-01 00:00 UTC now (0 if the clock is before that).
pub fn unix_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// How many seconds this Mac's clock is ahead of UTC at `at` (seconds since 1970 UTC): minus six hours (-21600) in Central Standard Time. 0 if it can't be told.
pub fn local_offset_secs(at: i64) -> i64 {
    #[cfg(unix)]
    {
        let t = at as libc::time_t;
        // SAFETY: `tm` is a plain struct of integers that localtime_r fills in; both pointers are valid for the call.
        let off = unsafe {
            let mut tm: libc::tm = std::mem::zeroed();
            if libc::localtime_r(&t, &mut tm).is_null() { 0 } else { tm.tm_gmtoff as i64 }
        };
        // No real zone is further than 14 hours from UTC; anything else is a failed answer.
        return if off.abs() <= 14 * 3600 { off } else { 0 };
    }
    #[allow(unreachable_code)]
    {
        let _ = at;
        0
    }
}

/// The day it is on this Mac's own clock, as days since 1970-01-01 (the date a person sees, not the date in London: at 6 pm in Chicago it is still today).
pub(super) fn today() -> i64 {
    day_at(unix_secs(), local_offset_secs(unix_secs()))
}

/// The day (days since 1970-01-01) that a moment, in seconds since 1970 UTC, falls on for a clock that is `offset` seconds ahead of UTC.
pub fn day_at(secs: i64, offset: i64) -> i64 {
    (secs + offset).div_euclid(86_400)
}

/// Today's date as (year, month, day).
pub fn today_ymd() -> (i64, i64, i64) {
    civil_from_days(today())
}

pub(super) fn month_name(m: i64) -> &'static str {
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][(m - 1).clamp(0, 11) as usize]
}
