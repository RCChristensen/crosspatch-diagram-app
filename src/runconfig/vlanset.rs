// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Sets of VLAN numbers as a switch holds them.

use super::*;

/// A list of VLANs as a switch holds it: everything except some, or only some.
#[derive(Clone, Debug, PartialEq)]
pub enum VlanSet {
    All(BTreeSet<u16>),
    Only(BTreeSet<u16>),
}

/// "1-4,7,10-12" for a set of VLAN numbers.
pub fn ranges(set: &BTreeSet<u16>) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut it = set.iter().copied().peekable();
    while let Some(start) = it.next() {
        let mut end = start;
        // (checked: the last number a u16 holds has no "next one")
        while let Some(next) = end.checked_add(1).filter(|n| it.peek() == Some(n)) {
            end = next;
            it.next();
        }
        out.push(if end > start { format!("{start}-{end}") } else { start.to_string() });
    }
    out.join(",")
}

impl VlanSet {
    /// Every VLAN number in the set.
    pub fn members(&self) -> BTreeSet<u16> {
        match self {
            VlanSet::All(ex) => (VLAN_MIN..=VLAN_MAX).filter(|v| !ex.contains(v)).collect(),
            VlanSet::Only(s) => s.clone(),
        }
    }

    /// The text kept in a link's "Allowed VLANs" field.
    pub fn text(&self) -> String {
        match self {
            VlanSet::All(ex) if ex.is_empty() => "all".into(),
            VlanSet::All(ex) => ranges(&(1..=4094u16).filter(|v| !ex.contains(v)).collect()),
            VlanSet::Only(s) if s.is_empty() => "none".into(),
            VlanSet::Only(s) => ranges(s),
        }
    }

    /// Apply the rest of a `switchport trunk allowed vlan ...` line.
    pub(super) fn apply(cur: Option<VlanSet>, args: &str) -> VlanSet {
        let a = args.trim().to_lowercase();
        let (word, rest) = a.split_once(char::is_whitespace).map(|(w, r)| (w, r.trim())).unwrap_or((a.as_str(), ""));
        // "all" spelled as 1-4094 is every VLAN, not none.
        let list = |s: &str| parse_vlans(s).unwrap_or_else(|| (VLAN_MIN..=VLAN_MAX).collect());
        match word {
            "all" => VlanSet::All(BTreeSet::new()),
            "none" => VlanSet::Only(BTreeSet::new()),
            "except" => VlanSet::All(list(rest)),
            "add" => match cur {
                Some(VlanSet::All(ex)) => VlanSet::All(ex.difference(&list(rest)).copied().collect()),
                Some(VlanSet::Only(s)) => VlanSet::Only(s.union(&list(rest)).copied().collect()),
                None => VlanSet::Only(list(rest)),
            },
            "remove" => match cur {
                Some(VlanSet::All(ex)) => VlanSet::All(ex.union(&list(rest)).copied().collect()),
                Some(VlanSet::Only(s)) => VlanSet::Only(s.difference(&list(rest)).copied().collect()),
                None => VlanSet::Only(BTreeSet::new()),
            },
            _ => VlanSet::Only(list(&a)),
        }
    }
}
