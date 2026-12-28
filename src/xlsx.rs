// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Minimal Excel (.xlsx) writer: several sheets, bold header row, frozen header,
//! filter buttons, sensible column widths, and numbers stored as real numbers.

use std::fmt::Write as _;
use std::io::Write;

pub struct Sheet {
    pub name: String,
    pub rows: Vec<Vec<String>>,
}

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in crate::limits::xml_clean(s).chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // Control characters aren't allowed in XML 1.0.
            c if (c as u32) < 32 && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}

/// Excel column letters: 0 -> A, 25 -> Z, 26 -> AA.
fn col(mut i: usize) -> String {
    let mut s = String::new();
    loop {
        s.insert(0, (b'A' + (i % 26) as u8) as char);
        if i < 26 {
            break;
        }
        i = i / 26 - 1;
    }
    s
}

/// Plain integers and decimals become numbers; things like IPs, VLAN ranges or 007 stay text.
fn is_number(v: &str) -> bool {
    let t = v.trim();
    if t.is_empty() || t.len() > 15 {
        return false;
    }
    let body = t.strip_prefix('-').unwrap_or(t);
    let (int, frac) = match body.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (body, None),
    };
    let int_ok = !int.is_empty() && int.chars().all(|c| c.is_ascii_digit()) && (int == "0" || !int.starts_with('0'));
    let frac_ok = frac.is_none_or(|f| !f.is_empty() && f.chars().all(|c| c.is_ascii_digit()));
    int_ok && frac_ok
}

fn sheet_xml(sheet: &Sheet) -> String {
    let cols = sheet.rows.iter().map(|r| r.len()).max().unwrap_or(0);
    let mut widths = vec![8.0f32; cols];
    for r in &sheet.rows {
        for (i, v) in r.iter().enumerate() {
            let longest = v.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f32;
            widths[i] = widths[i].max((longest + 2.0).min(60.0));
        }
    }
    let mut x = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">");
    if !sheet.rows.is_empty() {
        let _ = write!(x, "<dimension ref=\"A1:{}{}\"/>", col(cols.max(1) - 1), sheet.rows.len());
        x.push_str("<sheetViews><sheetView workbookViewId=\"0\"><pane ySplit=\"1\" topLeftCell=\"A2\" activePane=\"bottomLeft\" state=\"frozen\"/></sheetView></sheetViews>");
    }
    x.push_str("<sheetFormatPr defaultRowHeight=\"15\"/>");
    if cols > 0 {
        x.push_str("<cols>");
        for (i, w) in widths.iter().enumerate() {
            let _ = write!(x, "<col min=\"{0}\" max=\"{0}\" width=\"{w:.1}\" customWidth=\"1\"/>", i + 1);
        }
        x.push_str("</cols>");
    }
    x.push_str("<sheetData>");
    for (r, row) in sheet.rows.iter().enumerate() {
        let _ = write!(x, "<row r=\"{}\">", r + 1);
        for (c, v) in row.iter().enumerate() {
            let at = format!("{}{}", col(c), r + 1);
            let style = if r == 0 { " s=\"1\"" } else { "" };
            if v.is_empty() {
                let _ = write!(x, "<c r=\"{at}\"{style}/>");
            } else if r > 0 && is_number(v) {
                let _ = write!(x, "<c r=\"{at}\"><v>{}</v></c>", v.trim());
            } else {
                let _ = write!(x, "<c r=\"{at}\"{style} t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>", esc(v));
            }
        }
        x.push_str("</row>");
    }
    x.push_str("</sheetData>");
    if sheet.rows.len() > 1 && cols > 0 {
        let _ = write!(x, "<autoFilter ref=\"A1:{}{}\"/>", col(cols - 1), sheet.rows.len());
    }
    x.push_str("</worksheet>");
    x
}

/// Excel limits sheet names to 31 characters and a few symbols.
fn sheet_name(n: &str, used: &[String]) -> String {
    let mut base: String = n.chars().filter(|c| !matches!(c, '\\' | '/' | '?' | '*' | '[' | ']' | ':')).take(31).collect();
    if base.trim().is_empty() {
        base = "Sheet".into();
    }
    let mut name = base.clone();
    let mut k = 2;
    while used.iter().any(|u| u.eq_ignore_ascii_case(&name)) {
        name = format!("{} {k}", base.chars().take(27).collect::<String>());
        k += 1;
    }
    name
}

pub fn write(path: &std::path::Path, sheets: &[Sheet]) -> Result<(), String> {
    let mut names: Vec<String> = Vec::new();
    for s in sheets {
        let n = sheet_name(&s.name, &names);
        names.push(n);
    }
    let head = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
    let mut ct = format!("{head}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>");
    let mut wb = format!("{head}<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets>");
    let mut wb_rels = format!("{head}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
    for (i, n) in names.iter().enumerate() {
        let _ = write!(ct, "<Override PartName=\"/xl/worksheets/sheet{}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>", i + 1);
        let _ = write!(wb, "<sheet name=\"{}\" sheetId=\"{}\" r:id=\"rId{}\"/>", esc(n), i + 1, i + 1);
        let _ = write!(wb_rels, "<Relationship Id=\"rId{0}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{0}.xml\"/>", i + 1);
    }
    ct.push_str("</Types>");
    wb.push_str("</sheets></workbook>");
    let _ = write!(wb_rels, "<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/></Relationships>", names.len() + 1);
    let root_rels = format!("{head}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>");
    // Style 0 = normal, style 1 = bold on a light blue band (header row).
    let styles = format!(
        "{head}<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font><font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><fills count=\"3\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill><fill><patternFill patternType=\"solid\"><fgColor rgb=\"FFDCE6F5\"/><bgColor indexed=\"64\"/></patternFill></fill></fills><borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"2\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/><xf numFmtId=\"0\" fontId=\"1\" fillId=\"2\" borderId=\"0\" xfId=\"0\" applyFont=\"1\" applyFill=\"1\"/></cellXfs></styleSheet>"
    );

    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut z = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut put = |name: &str, data: &str| -> Result<(), String> {
        z.start_file(name, opts).map_err(|e| e.to_string())?;
        z.write_all(data.as_bytes()).map_err(|e| e.to_string())
    };
    put("[Content_Types].xml", &ct)?;
    put("_rels/.rels", &root_rels)?;
    put("xl/workbook.xml", &wb)?;
    put("xl/_rels/workbook.xml.rels", &wb_rels)?;
    put("xl/styles.xml", &styles)?;
    for (i, s) in sheets.iter().enumerate() {
        put(&format!("xl/worksheets/sheet{}.xml", i + 1), &sheet_xml(s))?;
    }
    z.finish().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use calamine::Reader;

    #[test]
    fn numbers_stay_numbers_and_ips_stay_text() {
        assert!(is_number("42") && is_number("-3.5") && is_number("0") && is_number("10"));
        assert!(!is_number("10.0.0.1") && !is_number("007") && !is_number("1/2") && !is_number("") && !is_number("Gi1/0/1"));
        assert_eq!(col(0), "A");
        assert_eq!(col(25), "Z");
        assert_eq!(col(26), "AA");
        assert_eq!(col(27), "AB");
        assert_eq!(col(701), "ZZ");
        assert_eq!(col(702), "AAA");
    }

    #[test]
    fn writes_a_workbook_excel_can_read() {
        let path = std::env::temp_dir().join("ds_xlsx_unit.xlsx");
        let sheets = vec![
            Sheet { name: "Cable list".into(), rows: vec![vec!["From".into(), "Port".into(), "Speed".into()], vec!["core <1>".into(), "Gi1/0/1".into(), "10".into()], vec!["edge & fw".into(), "".into(), "2.5".into()]] },
            Sheet { name: "Cable list".into(), rows: vec![vec!["Model".into(), "Count".into()], vec!["C9300".into(), "2".into()]] },
        ];
        write(&path, &sheets).unwrap();
        let mut wb = calamine::open_workbook_auto(&path).unwrap();
        let names = wb.sheet_names();
        assert_eq!(names, vec!["Cable list".to_string(), "Cable list 2".to_string()], "duplicate names are made unique");
        let r = wb.worksheet_range("Cable list").unwrap();
        let rows: Vec<Vec<String>> = r.rows().map(|r| r.iter().map(|c| c.to_string()).collect()).collect();
        assert_eq!(rows[0], ["From", "Port", "Speed"]);
        assert_eq!(rows[1], ["core <1>", "Gi1/0/1", "10"]);
        assert_eq!(rows[2][0], "edge & fw");
        assert!(matches!(r.get((1, 2)), Some(calamine::Data::Float(_) | calamine::Data::Int(_))), "10 is a number");
    }
}
