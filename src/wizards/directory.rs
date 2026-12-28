// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The Active Directory diagram (an export with a distinguished name per row).

use super::*;

// ---------------------------------------------------------------- directory (Active Directory export)

/// The parts of a distinguished name such as `CN=Smith\, Ann,OU=Sales,DC=corp,DC=local` (a comma written `\,` stays inside its part).
pub(super) fn dn_parts(dn: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut chars = dn.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                cur.push(c);
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            ',' => parts.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    parts.push(cur);
    parts.into_iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
}

/// "CN=Smith\, Ann" -> ("CN", "Smith, Ann").
pub(super) fn rdn(part: &str) -> (String, String) {
    let (a, v) = part.split_once('=').unwrap_or(("", part));
    (a.trim().to_uppercase(), v.trim().replace("\\,", ",").replace("\\\\", "\\"))
}

/// What an object is called when the export does not say: the first part of its name tells (OU, a container, a domain).
pub(super) fn class_of_rdn(attr: &str) -> &'static str {
    match attr {
        "OU" => "OU",
        "DC" => "domain",
        _ => "object",
    }
}

/// An org chart page of a directory export: a box per object under the one it sits in, the domain at the top. `cols`: distinguished name, type
/// (user, group, computer, organizationalUnit...), display name. Anything an object sits in that the export left out (the domain, a parent OU) is added.
pub fn directory_chart(doc: &mut Document, rows: &[Vec<String>], cols: [Option<usize>; 6], source: &str) -> Result<Page, String> {
    let Some(dn_col) = cols[0] else { return Err("Choose the column that holds each object's distinguished name (like CN=Ann,OU=Sales,DC=corp,DC=local)".into()) };
    // (id = its lower-case DN, name, type, parent id)
    let mut objects: Vec<(String, String, String, String)> = Vec::new();
    let mut known: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut add = |objects: &mut Vec<(String, String, String, String)>, parts: &[String], name: Option<String>, class: Option<String>| {
        let id = parts.join(",").to_lowercase();
        if parts.is_empty() || !known.insert(id.clone()) || objects.len() >= MAX_ROWS {
            return;
        }
        let (attr, value) = rdn(&parts[0]);
        // The domain at the top is shown as corp.local rather than DC=corp.
        let domain = parts.iter().all(|p| rdn(p).0 == "DC");
        let shown = if domain { parts.iter().map(|p| rdn(p).1).collect::<Vec<_>>().join(".") } else { name.filter(|n| !n.is_empty()).unwrap_or(value) };
        let kind = class.filter(|c| !c.is_empty()).map(|c| if c.eq_ignore_ascii_case("organizationalUnit") { "OU".to_string() } else { c }).unwrap_or_else(|| (if domain { "domain" } else { class_of_rdn(&attr) }).to_string());
        let parent = if parts.len() > 1 { parts[1..].join(",").to_lowercase() } else { String::new() };
        objects.push((id, shown, kind, parent));
    };
    let mut parsed: Vec<(Vec<String>, Option<String>, Option<String>)> = Vec::new();
    for r in rows.iter().take(MAX_ROWS) {
        let dn = cell(r, Some(dn_col));
        if dn.is_empty() {
            continue;
        }
        let parts = dn_parts(dn);
        if parts.is_empty() {
            continue;
        }
        parsed.push((parts, cols[2].map(|c| cell(r, Some(c)).to_string()).filter(|s| !s.is_empty()), cols[1].map(|c| cell(r, Some(c)).to_string()).filter(|s| !s.is_empty())));
    }
    if parsed.is_empty() {
        return Err("The table has no distinguished names (the column is empty)".into());
    }
    // The objects in the export first, then whatever they sit in that the export did not list.
    for (parts, name, class) in &parsed {
        add(&mut objects, parts, name.clone(), class.clone());
    }
    for (parts, _, _) in &parsed {
        for k in 1..parts.len() {
            add(&mut objects, &parts[k..], None, None);
        }
    }
    let table: Vec<Vec<String>> = objects.iter().map(|(id, name, kind, parent)| vec![name.clone(), parent.clone(), kind.clone(), kind.clone(), id.clone()]).collect();
    let mut page = org_chart(doc, &table, [Some(0), Some(1), Some(2), Some(3), Some(4), None], source)?;
    let (units, users, groups, computers) = (objects.iter().filter(|o| o.2 == "OU").count(), objects.iter().filter(|o| o.2.eq_ignore_ascii_case("user")).count(), objects.iter().filter(|o| o.2.eq_ignore_ascii_case("group")).count(), objects.iter().filter(|o| o.2.eq_ignore_ascii_case("computer")).count());
    page.name = format!("Directory ({source})");
    if let Some(g) = page.generated.as_mut() {
        g.kind = "directory".into();
    }
    if let Some(b) = page.shapes.last_mut() {
        b.text = format!("Generated directory diagram from {source} \u{2014} {} objects ({units} OUs, {users} users, {groups} groups, {computers} computers). Color is the type. Run the wizard again to refresh; changes made on this page are replaced.", objects.len());
    }
    Ok(page)
}
