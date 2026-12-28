// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Opening the archive: its parts and the relationships between them.

use super::*;

pub(super) fn load_parts(bytes: &[u8]) -> Result<Parts, String> {
    load_parts_within(bytes, crate::limits::ArchiveLimits::default())
}

#[cfg(test)]
pub(crate) fn load_parts_for_tests(bytes: &[u8], lim: crate::limits::ArchiveLimits) -> Result<Parts, String> {
    load_parts_within(bytes, lim)
}

pub(super) fn load_parts_within(bytes: &[u8], lim: crate::limits::ArchiveLimits) -> Result<Parts, String> {
    crate::limits::read_zip_parts(bytes, lim, |n| Some(n.trim_start_matches('/').to_lowercase()))
        .map(|v| v.into_iter().collect())
        .map_err(|e| if e == "this isn't a zip-based file" { "this isn't a .vsdx/.vssx file (old .vsd/.vss files must be saved as .vsdx in Visio first)".to_string() } else { e })
}

pub(super) fn xml_text(parts: &Parts, name: &str) -> Option<String> {
    let b = parts.get(&name.to_lowercase())?;
    Some(String::from_utf8_lossy(b).trim_start_matches('\u{feff}').to_string())
}

pub(super) fn resolve(dir: &str, target: &str) -> String {
    if let Some(t) = target.strip_prefix('/') {
        return t.to_lowercase();
    }
    let mut segs: Vec<&str> = if dir.is_empty() { vec![] } else { dir.split('/').collect() };
    for s in target.split('/') {
        match s {
            ".." => {
                segs.pop();
            }
            "." | "" => {}
            s => segs.push(s),
        }
    }
    segs.join("/").to_lowercase()
}

/// Relationships of a part: id -> (type, resolved target).
pub(super) fn rels(parts: &Parts, part: &str) -> HashMap<String, (String, String)> {
    let (dir, name) = match part.rfind('/') {
        Some(i) => (&part[..i], &part[i + 1..]),
        None => ("", part),
    };
    let path = if dir.is_empty() { format!("_rels/{name}.rels") } else { format!("{dir}/_rels/{name}.rels") };
    let mut out = HashMap::new();
    let Some(text) = xml_text(parts, &path) else { return out };
    let Ok(x) = roxmltree::Document::parse(&text) else { return out };
    for n in x.descendants().filter(|n| n.tag_name().name() == "Relationship") {
        if n.attribute("TargetMode") == Some("External") {
            continue;
        }
        if let (Some(id), Some(t), Some(target)) = (n.attribute("Id"), n.attribute("Type"), n.attribute("Target")) {
            out.insert(id.to_string(), (t.to_string(), resolve(dir, target)));
        }
    }
    out
}

pub(super) fn find_rel<'a>(r: &'a HashMap<String, (String, String)>, suffix: &str) -> Option<&'a String> {
    r.values().find(|(t, _)| t.ends_with(suffix)).map(|(_, p)| p)
}

pub(super) fn rel_id(n: roxmltree::Node) -> Option<String> {
    n.attributes().find(|a| a.name() == "id").map(|a| a.value().to_string())
}
