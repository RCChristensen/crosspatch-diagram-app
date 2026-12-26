//! Folders that group stencils in the Shapes panel (e.g. a "Palo" folder holding every Palo Alto
//! stencil). Only the grouping is stored; the stencils themselves are untouched, so deleting a
//! folder never deletes a stencil.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Folder {
    pub name: String,
    /// Stencil names, in the order shown.
    pub members: Vec<String>,
    /// The folder this one sits inside (by name; folder names are all different), or none for a folder at the top of the Shapes panel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(skip)]
    pub open: bool,
}

/// How many folders deep they may go (a folder at the top is level 1).
pub const MAX_FOLDER_DEPTH: usize = 4;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Folders {
    pub folders: Vec<Folder>,
    /// The built-in vendors were turned into folders once, on first run.
    #[serde(default)]
    pub seeded: bool,
    /// Which set of standard folders (Cisco, Palo Alto, Fortinet, Dell) has been applied.
    #[serde(default)]
    pub defaults_version: u32,
    /// The order of everything in the Shapes panel: "cat:<built-in category>" and "folder:<folder>" entries.
    #[serde(default)]
    pub order: Vec<String>,
    /// Entries hidden from the panel (same keys); they are listed under "Hidden" until shown again.
    #[serde(default)]
    pub hidden: Vec<String>,
    /// Categories pinned to the top of the panel ("cat:<name>"), in the order they were pinned.
    #[serde(default)]
    pub pinned: Vec<String>,
    #[serde(skip)]
    path: Option<PathBuf>,
    /// Number of stencils the last tidy-up looked at.
    #[serde(skip)]
    synced_with: usize,
}

/// The standard folders (the vendors) and the stencil names (lower case, start of the name) that belong in each.
pub const STANDARD_FOLDERS: [(&str, &[&str]); 4] = [
    ("Cisco", &["cisco"]),
    ("Palo Alto", &["palo", "panw"]),
    ("Fortinet", &["forti", "faz fac"]),
    ("Dell", &["dell"]),
];

/// Rack-vendor stencils (CommScope and friends, and the "Visio Template v5" that came in their download)
/// are no longer built in or kept: Crosspatch draws its own racks.
pub fn is_removed_vendor(stencil: &str) -> bool {
    let n = stencil.trim().to_lowercase();
    ["commscope", "epx ", "propel", "visiport", "visio template"].iter().any(|s| n.starts_with(s))
}

/// Which standard folder a stencil name belongs to.
pub fn standard_folder_for(stencil: &str) -> Option<&'static str> {
    let n = stencil.trim().to_lowercase();
    STANDARD_FOLDERS.iter().find(|(_, starts)| starts.iter().any(|s| n.starts_with(s))).map(|(f, _)| *f)
}

/// "Cisco: Switches Catalyst 9000" -> "Cisco".
pub fn vendor_of(stencil: &str) -> Option<&str> {
    stencil.split_once(": ").map(|x| x.0).filter(|v| !v.trim().is_empty())
}

impl Folders {
    pub fn cat_key(name: &str) -> String {
        format!("cat:{name}")
    }

    pub fn folder_key(name: &str) -> String {
        format!("folder:{name}")
    }

    /// Everything in the panel in the order shown (hidden ones included): the pinned categories first (in the
    /// order they were pinned), then the other built-in categories alphabetically, then the folders (always at
    /// the bottom) in the order you gave them.
    pub fn effective_order(&self, builtins: &[&str]) -> Vec<String> {
        let mut cats: Vec<&str> = builtins.to_vec();
        cats.sort_by_key(|c| c.to_lowercase());
        cats.dedup();
        let keys: Vec<String> = cats.iter().map(|b| Self::cat_key(b)).collect();
        let mut out: Vec<String> = Vec::new();
        for p in &self.pinned {
            if keys.contains(p) && !out.contains(p) {
                out.push(p.clone());
            }
        }
        let rest: Vec<String> = keys.into_iter().filter(|k| !out.contains(k)).collect();
        out.extend(rest);
        // Only the folders at the top are listed here; the ones inside a folder are drawn inside it.
        out.extend(self.folders.iter().filter(|f| f.parent.is_none()).map(|f| Self::folder_key(&f.name)));
        out
    }

    pub fn is_pinned(&self, key: &str) -> bool {
        self.pinned.iter().any(|p| p == key)
    }

    /// Pin a category to the top of the list (or let go of it again).
    pub fn set_pinned(&mut self, key: &str, pin: bool) {
        self.pinned.retain(|p| p != key);
        if pin && key.starts_with("cat:") {
            self.pinned.push(key.to_string());
        }
    }

    pub fn is_hidden(&self, key: &str) -> bool {
        self.hidden.iter().any(|h| h == key)
    }

    /// The entries shown, in order.
    pub fn visible_order(&self, builtins: &[&str]) -> Vec<String> {
        self.effective_order(builtins).into_iter().filter(|k| !self.is_hidden(k)).collect()
    }

    /// Move a folder one place up (-1) or down (+1) among the folders that are shown. Built-in categories
    /// stay alphabetical and folders stay below them, so only folders can move (and only among folders).
    pub fn move_key(&mut self, builtins: &[&str], key: &str, delta: isize) -> bool {
        let Some(name) = key.strip_prefix("folder:") else { return false };
        let visible: Vec<usize> = (0..self.folders.len()).filter(|i| self.folders[*i].parent.is_none() && !self.is_hidden(&Self::folder_key(&self.folders[*i].name))).collect();
        let _ = builtins;
        let Some(p) = visible.iter().position(|i| self.folders[*i].name == name) else { return false };
        let Some(q) = p.checked_add_signed(delta).filter(|q| *q < visible.len()) else { return false };
        self.folders.swap(visible[p], visible[q]);
        true
    }

    pub fn hide(&mut self, key: &str) {
        if !self.is_hidden(key) {
            self.hidden.push(key.to_string());
        }
    }

    pub fn unhide(&mut self, key: &str) {
        self.hidden.retain(|h| h != key);
    }

    pub fn default_path() -> PathBuf {
        let stencils = crate::stencils::dir();
        stencils.parent().map(|p| p.to_path_buf()).unwrap_or(stencils).join("stencil-folders.json")
    }

    /// Folders stored in the app's settings folder.
    pub fn load() -> Self {
        let path = Self::default_path();
        let mut f: Folders = crate::limits::read_text_capped(&path, crate::limits::MAX_SETTINGS_BYTES).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        f.path = Some(path);
        f.sanitize();
        f
    }

    /// Folders kept in a particular file (used by tests so they never touch the real settings).
    #[cfg(test)]
    pub fn at(path: PathBuf) -> Self {
        Folders { path: Some(path), ..Default::default() }
    }

    pub fn save(&self) {
        let Some(path) = &self.path else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = crate::privacy::write_private(path, json.as_bytes());
        }
    }

    /// A folder name nobody else is using ("Palo", then "Palo 2", "Palo 3"...).
    pub fn unique_name(&self, wanted: &str, except: Option<usize>) -> String {
        let base = wanted.trim();
        let base = if base.is_empty() { "New folder" } else { base };
        let taken = |n: &str| self.folders.iter().enumerate().any(|(i, f)| Some(i) != except && f.name.eq_ignore_ascii_case(n));
        let mut name = base.to_string();
        let mut k = 2;
        while taken(&name) {
            name = format!("{base} {k}");
            k += 1;
        }
        name
    }

    pub fn add(&mut self, name: &str) -> usize {
        let name = self.unique_name(name, None);
        self.folders.push(Folder { name, members: Vec::new(), parent: None, open: true });
        self.folders.len() - 1
    }

    /// A new folder inside folder `parent`; None when that folder is not there or is already `MAX_FOLDER_DEPTH` levels down.
    pub fn add_inside(&mut self, parent: usize, name: &str) -> Option<usize> {
        if self.depth_of(parent)? >= MAX_FOLDER_DEPTH {
            return None;
        }
        let parent_name = self.folders[parent].name.clone();
        let i = self.add(name);
        self.folders[i].parent = Some(parent_name);
        Some(i)
    }

    /// How many levels down a folder is (a folder at the top is 1); None when there is no such folder.
    pub fn depth_of(&self, i: usize) -> Option<usize> {
        let mut depth = 1;
        let mut at = self.folders.get(i)?;
        while let Some(p) = &at.parent {
            at = self.folders.iter().find(|f| &f.name == p)?;
            depth += 1;
            if depth > self.folders.len() + 1 {
                return None; // a loop in a damaged file
            }
        }
        Some(depth)
    }

    /// The folders directly inside `parent` (the top level when None), in the order they are kept.
    pub fn children_of(&self, parent: Option<&str>) -> Vec<usize> {
        (0..self.folders.len()).filter(|i| self.folders[*i].parent.as_deref() == parent).collect()
    }

    /// A folder's name with the folders around it ("Cisco / Switches"), for lists where two folders could have the same short name.
    pub fn path_of(&self, i: usize) -> String {
        let mut parts: Vec<&str> = Vec::new();
        let mut at = self.folders.get(i);
        while let Some(f) = at {
            parts.push(&f.name);
            if parts.len() > MAX_FOLDER_DEPTH + 1 {
                break;
            }
            at = f.parent.as_ref().and_then(|p| self.folders.iter().find(|g| &g.name == p));
        }
        parts.reverse();
        parts.join(" / ")
    }

    /// Move a folder one place up or down among the folders next to it (the ones inside the same folder). True if it moved.
    pub fn move_among_siblings(&mut self, i: usize, delta: isize) -> bool {
        let Some(parent) = self.folders.get(i).map(|f| f.parent.clone()) else { return false };
        let siblings = self.children_of(parent.as_deref());
        let Some(p) = siblings.iter().position(|s| *s == i) else { return false };
        let Some(q) = p.checked_add_signed(delta).filter(|q| *q < siblings.len()) else { return false };
        self.folders.swap(siblings[p], siblings[q]);
        true
    }

    /// Make a loaded list safe: a folder whose parent is missing, is itself, runs in a circle or is too deep goes to the top.
    pub fn sanitize(&mut self) {
        for i in 0..self.folders.len() {
            let bad = match &self.folders[i].parent {
                None => false,
                Some(p) => p == &self.folders[i].name || !self.folders.iter().any(|f| &f.name == p) || self.depth_of(i).is_none_or(|d| d > MAX_FOLDER_DEPTH),
            };
            if bad {
                self.folders[i].parent = None;
            }
        }
    }

    pub fn rename(&mut self, i: usize, name: &str) {
        if i < self.folders.len() {
            let old = self.folders[i].name.clone();
            let unique = self.unique_name(name, Some(i));
            // The folders inside it follow the new name.
            for f in &mut self.folders {
                if f.parent.as_deref() == Some(old.as_str()) {
                    f.parent = Some(unique.clone());
                }
            }
            self.folders[i].name = unique;
        }
    }

    /// Delete a folder (its stencils are kept, and so are the folders inside it: they move up to where this one was).
    pub fn delete(&mut self, i: usize) {
        if i < self.folders.len() {
            let gone = self.folders.remove(i);
            for f in &mut self.folders {
                if f.parent.as_deref() == Some(gone.name.as_str()) {
                    f.parent = gone.parent.clone();
                }
            }
        }
    }

    /// Move a folder up (-1) or down (+1); returns its new position.
    #[cfg(test)]
    pub fn move_by(&mut self, i: usize, delta: isize) -> Option<usize> {
        let j = i.checked_add_signed(delta).filter(|j| *j < self.folders.len() && i < self.folders.len())?;
        self.folders.swap(i, j);
        Some(j)
    }

    /// A stencil was renamed: its place in its folder stays.
    pub fn rename_member(&mut self, from: &str, to: &str) {
        for f in &mut self.folders {
            for m in &mut f.members {
                if m == from {
                    *m = to.to_string();
                }
            }
        }
    }

    pub fn folder_of(&self, stencil: &str) -> Option<usize> {
        self.folders.iter().position(|f| f.members.iter().any(|m| m == stencil))
    }

    /// Put a stencil in a folder (or take it out of every folder with `None`).
    pub fn assign(&mut self, stencil: &str, folder: Option<usize>) {
        for f in &mut self.folders {
            f.members.retain(|m| m != stencil);
        }
        if let Some(f) = folder.and_then(|i| self.folders.get_mut(i)) {
            f.members.push(stencil.to_string());
        }
    }

    /// Move every stencil that isn't in a folder yet and whose name starts with the folder's
    /// name (so a folder called "Palo" collects "Palo Alto: ..."). Returns how many moved.
    pub fn gather(&mut self, i: usize, all_stencils: &[String]) -> usize {
        let Some(name) = self.folders.get(i).map(|f| f.name.to_lowercase()) else { return 0 };
        if name.trim().len() < 2 {
            return 0;
        }
        let filed: HashSet<&String> = self.folders.iter().flat_map(|f| f.members.iter()).collect();
        let hits: Vec<String> = all_stencils
            .iter()
            .filter(|s| !filed.contains(s) && s.to_lowercase().starts_with(&name))
            .cloned()
            .collect();
        let n = hits.len();
        self.folders[i].members.extend(hits);
        n
    }

    /// Keep folders tidy as stencils come and go. On first run the built-in vendors become folders;
    /// afterwards a new stencil joins the folder named after its vendor. Returns true if anything changed.
    pub fn sync(&mut self, stencils: &[(String, bool)]) -> bool {
        if self.seeded && self.defaults_version >= 6 && stencils.len() == self.synced_with {
            return false;
        }
        self.synced_with = stencils.len();
        let mut changed = false;
        if !self.seeded {
            self.seeded = true;
            changed = true;
            let mut vendors: Vec<&str> = Vec::new();
            for (name, bundled) in stencils {
                if let (true, Some(v)) = (*bundled, vendor_of(name))
                    && !vendors.contains(&v) {
                        vendors.push(v);
                    }
            }
            for v in vendors {
                if !self.folders.iter().any(|f| f.name.eq_ignore_ascii_case(v)) {
                    self.folders.push(Folder { name: v.to_string(), members: Vec::new(), parent: None, open: false });
                }
            }
        }
        if self.defaults_version < 1 {
            self.defaults_version = 1;
            changed = true;
            // The old per-vendor "CommScope" folder becomes "Racks".
            if !self.folders.iter().any(|f| f.name.eq_ignore_ascii_case("Racks"))
                && let Some(f) = self.folders.iter_mut().find(|f| f.name.eq_ignore_ascii_case("CommScope")) {
                    f.name = "Racks".into();
                }
            // The standard folders come first, in this order, and take every stencil that fits.
            for (pos, (name, _)) in STANDARD_FOLDERS.iter().enumerate() {
                let at = match self.folders.iter().position(|f| f.name.eq_ignore_ascii_case(name)) {
                    Some(i) => i,
                    None => {
                        self.folders.push(Folder { name: name.to_string(), members: Vec::new(), parent: None, open: false });
                        self.folders.len() - 1
                    }
                };
                let f = self.folders.remove(at);
                self.folders.insert(pos.min(self.folders.len()), f);
            }
            for (name, _) in stencils {
                if let Some(target) = standard_folder_for(name) {
                    let i = self.folders.iter().position(|f| f.name == target).unwrap();
                    self.assign(name, Some(i));
                }
            }
        }
        if self.defaults_version < 2 {
            self.defaults_version = 2;
            changed = true;
            // The Racks folder (CommScope stencils) is gone.
            self.folders.retain(|f| !f.name.eq_ignore_ascii_case("Racks"));
            self.hidden.retain(|h| !h.eq_ignore_ascii_case("folder:Racks"));
            self.order.retain(|k| !k.eq_ignore_ascii_case("folder:Racks"));
        }
        if self.defaults_version < 5 {
            self.defaults_version = 5;
            changed = true;
            // Labeling and Generic are built-in categories (like Basic Shapes), not folders: only vendor stencils live in folders.
            let own = |f: &Folder| f.members.iter().all(|m| m.eq_ignore_ascii_case("Generic icons") || m.eq_ignore_ascii_case("Labeling"));
            let gone: Vec<String> = self.folders.iter().filter(|f| (f.name.eq_ignore_ascii_case("Labeling") || f.name.eq_ignore_ascii_case("Generic")) && own(f)).map(|f| f.name.clone()).collect();
            self.folders.retain(|f| !gone.contains(&f.name));
            self.hidden.retain(|h| !gone.iter().any(|g| h.eq_ignore_ascii_case(&format!("folder:{g}"))));
        }
        if self.defaults_version < 6 {
            self.defaults_version = 6;
            changed = true;
            // The Dell folder joins the standard ones (after Fortinet) and takes the Dell stencils; with none there (a build without them) it is not made.
            let dell: Vec<&String> = stencils.iter().map(|(n, _)| n).filter(|n| standard_folder_for(n) == Some("Dell")).collect();
            if !dell.is_empty() {
                let at = match self.folders.iter().position(|f| f.name.eq_ignore_ascii_case("Dell")) {
                    Some(i) => i,
                    None => {
                        let after = self.folders.iter().position(|f| f.name == "Fortinet").map_or(self.folders.len(), |i| i + 1);
                        self.folders.insert(after, Folder { name: "Dell".into(), members: Vec::new(), parent: None, open: false });
                        after
                    }
                };
                for name in dell {
                    self.assign(name, Some(at));
                }
            }
        }
        let filed: HashSet<String> = self.folders.iter().flat_map(|f| f.members.iter().cloned()).collect();
        for (name, _) in stencils {
            if filed.contains(name) {
                continue;
            }
            if let Some(target) = standard_folder_for(name)
                && let Some(f) = self.folders.iter_mut().find(|f| f.name == target) {
                    f.members.push(name.clone());
                    changed = true;
                    continue;
                }
            if let Some(v) = vendor_of(name)
                && let Some(f) = self.folders.iter_mut().find(|f| f.name.eq_ignore_ascii_case(v)) {
                    f.members.push(name.clone());
                    changed = true;
                }
        }
        changed
    }

    /// A stencil was removed from the app.
    pub fn forget(&mut self, stencil: &str) {
        self.assign(stencil, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: &[&str]) -> Vec<(String, bool)> {
        v.iter().map(|n| (n.to_string(), true)).collect()
    }

    #[test]
    fn standard_folders_collect_cisco_palo_forti_and_commscope_stencils() {
        let mut f = Folders::default();
        let mut list = names(&["Generic icons", "Cisco: Switches", "Cisco: Routers", "Palo Alto: Firewalls", "CommScope: Fiber Panel", "Zebra: Printers", "Racks only"]);
        for n in ["panw vssx", "FortiGate Series R23 2026Q2", "Fortinet Icons R3", "EPX Panels", "Propel fiber panels", "Visio Template v5"] {
            list.push((n.to_string(), false));
        }
        assert!(f.sync(&list));
        let order: Vec<&str> = f.folders.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(order[..3], ["Cisco", "Palo Alto", "Fortinet"]);
        assert!(!order.contains(&"Generic"), "Generic icons are a built-in category, not a folder");
        assert!(order.contains(&"Zebra"), "other vendors still get their own folder");
        let of = |n: &str| f.folder_of(n).map(|i| f.folders[i].name.clone());
        assert_eq!(of("Generic icons"), None);
        assert_eq!(of("Cisco: Routers").as_deref(), Some("Cisco"));
        assert_eq!(of("panw vssx").as_deref(), Some("Palo Alto"));
        assert_eq!(of("Palo Alto: Firewalls").as_deref(), Some("Palo Alto"));
        assert_eq!(of("FortiGate Series R23 2026Q2").as_deref(), Some("Fortinet"));
        assert_eq!(of("Fortinet Icons R3").as_deref(), Some("Fortinet"));
        assert!(is_removed_vendor("CommScope: Fiber Panel") && is_removed_vendor("EPX Panels") && is_removed_vendor("Propel fiber panels") && !is_removed_vendor("Cisco: Switches"));
        assert!(!order.contains(&"Racks"), "there is no Racks folder any more");
        assert!(is_removed_vendor("Visio Template v5") && is_removed_vendor("VisiPORT Controller") && !is_removed_vendor("Visio Stencil"), "the rack-vendor download's leftovers go too");
        assert!(!f.sync(&list), "nothing to do the second time");
        // A stencil imported later follows the same rules.
        let mut more = list.clone();
        more.push(("FortiSwitch Series R15".into(), false));
        assert!(f.sync(&more));
        assert_eq!(of_name(&f, "FortiSwitch Series R15").as_deref(), Some("Fortinet"));
    }

    fn of_name(f: &Folders, n: &str) -> Option<String> {
        f.folder_of(n).map(|i| f.folders[i].name.clone())
    }

    #[test]
    fn the_dell_stencils_go_in_a_dell_folder_for_new_and_existing_setups() {
        let dell = ["Dell EMC", "Dell PowerEdge RackServers", "Dell PowerEdge XR"];
        let mut list = names(&["Generic icons", "Cisco: Switches", "Palo Alto: Firewalls", "FortiGate Series R23 2026Q2"]);
        list.extend(names(&dell));
        // A new setup gets all four standard folders, in order.
        let mut fresh = Folders::default();
        assert!(fresh.sync(&list));
        let order: Vec<&str> = fresh.folders.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(order[..4], ["Cisco", "Palo Alto", "Fortinet", "Dell"]);
        for d in dell {
            assert_eq!(of_name(&fresh, d).as_deref(), Some("Dell"), "{d}");
        }
        // A setup from before the Dell stencils (its folders already exist, the Dell ones are loose) gets the folder and the stencils in it, once.
        let folder = |n: &str, m: &[&str]| Folder { name: n.into(), members: m.iter().map(|s| s.to_string()).collect(), parent: None, open: false };
        let mut old = Folders { seeded: true, defaults_version: 5, folders: vec![folder("Cisco", &["Cisco: Switches"]), folder("Palo Alto", &["Palo Alto: Firewalls"]), folder("Fortinet", &["FortiGate Series R23 2026Q2"]), folder("Zebra", &[])], ..Default::default() };
        assert!(old.sync(&list));
        let order: Vec<&str> = old.folders.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(order, ["Cisco", "Palo Alto", "Fortinet", "Dell", "Zebra"], "Dell comes after Fortinet");
        for d in dell {
            assert_eq!(of_name(&old, d).as_deref(), Some("Dell"), "{d}");
        }
        assert!(!old.sync(&list), "nothing to do the second time");
        // A Dell stencil imported later follows too.
        let mut more = list.clone();
        more.push(("Dell PowerEdge MX".into(), false));
        assert!(old.sync(&more));
        assert_eq!(of_name(&old, "Dell PowerEdge MX").as_deref(), Some("Dell"));
    }

    #[test]
    fn an_existing_racks_folder_is_removed_and_the_generic_folder_comes_first() {
        let mut f = Folders { seeded: true, defaults_version: 1, folders: vec![Folder { name: "Cisco".into(), members: vec![], parent: None, open: false }, Folder { name: "Racks".into(), members: vec!["CommScope: fmt".into()], parent: None, open: false }], hidden: vec!["folder:Racks".into()], ..Default::default() };
        assert!(f.sync(&names(&["Generic icons", "Cisco: Switches"])));
        let order: Vec<&str> = f.folders.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(order, ["Cisco"]);
        assert!(f.hidden.is_empty() && f.folder_of("Generic icons").is_none());
        assert!(!f.sync(&names(&["Generic icons", "Cisco: Switches"])), "once");
        // A Labeling folder from an earlier version goes: Labeling is a built-in category now.
        let mut g = Folders { seeded: true, defaults_version: 3, folders: vec![Folder { name: "Generic".into(), members: vec![], parent: None, open: true }, Folder { name: "Labeling".into(), members: vec!["Labeling".into()], parent: None, open: true }], hidden: vec!["folder:Labeling".into()], ..Default::default() };
        assert!(g.sync(&names(&["Generic icons", "Labeling"])));
        assert!(g.folders.is_empty());
        assert!(g.hidden.is_empty() && g.folder_of("Labeling").is_none());
    }

    #[test]
    fn categories_are_alphabetical_folders_stay_below_and_hiding_works() {
        let builtins = ["Network", "Labeling", "Basic Shapes", "Callouts"];
        let mut f = Folders::default();
        f.add("Generic");
        f.add("Cisco");
        // Categories alphabetically, whatever order they are given in; folders always after them.
        assert_eq!(f.visible_order(&builtins), ["cat:Basic Shapes", "cat:Callouts", "cat:Labeling", "cat:Network", "folder:Generic", "folder:Cisco"]);
        // Categories can't be moved and folders only move among folders.
        assert!(!f.move_key(&builtins, "cat:Network", -1));
        assert!(!f.move_key(&builtins, "folder:Generic", -1), "can't go above the first folder");
        assert!(f.move_key(&builtins, "folder:Generic", 1));
        assert_eq!(f.visible_order(&builtins), ["cat:Basic Shapes", "cat:Callouts", "cat:Labeling", "cat:Network", "folder:Cisco", "folder:Generic"]);
        assert!(!f.move_key(&builtins, "folder:Generic", 1));
        assert!(!f.move_key(&builtins, "cat:Nonsense", 1));
        // Hiding takes entries out of the list (the rest keep their order) and lists them as hidden.
        f.hide("cat:Network");
        f.hide("cat:Network");
        assert_eq!(f.hidden.len(), 1);
        assert!(!f.visible_order(&builtins).contains(&"cat:Network".to_string()));
        assert!(f.effective_order(&builtins).contains(&"cat:Network".to_string()));
        // Moving a folder while another folder is hidden steps over the hidden one.
        f.add("Zed");
        f.hide("folder:Generic");
        assert!(f.move_key(&builtins, "folder:Zed", -1));
        assert_eq!(f.folders.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["Zed", "Generic", "Cisco"], "Zed trades places with Cisco, the folder shown above it, and the hidden Generic stays put");
        // Showing again puts it back where it was; nothing hidden means no Hidden folder.
        f.unhide("cat:Network");
        f.unhide("folder:Generic");
        assert!(f.hidden.is_empty() && f.visible_order(&builtins).contains(&"cat:Network".to_string()));
        // The folders' order survives saving and reading back; new and removed categories are handled.
        let json = serde_json::to_string(&f).unwrap();
        let back: Folders = serde_json::from_str(&json).unwrap();
        assert_eq!(back.effective_order(&builtins), f.effective_order(&builtins));
        assert_eq!(back.effective_order(&["Basic Shapes"]).len(), 1 + back.folders.len(), "a category that's gone is dropped");
        let more = back.effective_order(&["Basic Shapes", "Network", "Callouts", "Brand new"]);
        assert!(more.iter().position(|k| k == "cat:Brand new") < more.iter().position(|k| k == "cat:Callouts"), "a new category slots in alphabetically");
    }

    #[test]
    fn a_pinned_category_goes_to_the_top_and_goes_back_when_unpinned() {
        let builtins = ["Network", "Labeling", "Basic Shapes", "Callouts"];
        let mut f = Folders::default();
        f.add("Cisco");
        f.set_pinned("cat:Network", true);
        f.set_pinned("cat:Labeling", true);
        f.set_pinned("cat:Network", true);
        f.set_pinned("folder:Cisco", true);
        assert_eq!(f.pinned, ["cat:Labeling", "cat:Network"], "only categories pin, each once, and a repeat pin moves it to the end");
        assert_eq!(f.visible_order(&builtins), ["cat:Labeling", "cat:Network", "cat:Basic Shapes", "cat:Callouts", "folder:Cisco"]);
        // Hidden pinned categories stay hidden; a pin on a category that is gone does nothing.
        f.hide("cat:Labeling");
        assert_eq!(f.visible_order(&builtins)[0], "cat:Network");
        assert_eq!(f.effective_order(&["Callouts"]), ["cat:Callouts", "folder:Cisco"]);
        // Unpinning puts it back in its alphabetical place; pins are saved.
        let back: Folders = serde_json::from_str(&serde_json::to_string(&f).unwrap()).unwrap();
        assert_eq!(back.pinned, f.pinned);
        f.set_pinned("cat:Network", false);
        f.unhide("cat:Labeling");
        assert_eq!(f.visible_order(&builtins), ["cat:Labeling", "cat:Basic Shapes", "cat:Callouts", "cat:Network", "folder:Cisco"]);
    }

    #[test]
    fn empty_generic_and_labeling_folders_from_earlier_versions_are_cleaned_up() {
        for version in [2, 3, 4] {
            let folder = |n: &str, m: &[&str]| Folder { name: n.into(), members: m.iter().map(|s| s.to_string()).collect(), parent: None, open: true };
            let mut f = Folders { seeded: true, defaults_version: version, folders: vec![folder("Generic", &[]), folder("Cisco", &["Cisco: Switches"]), folder("Labeling", &[])], hidden: vec!["folder:Generic".into()], ..Default::default() };
            assert!(f.sync(&names(&["Generic icons", "Labeling", "Cisco: Switches"])));
            assert_eq!(f.folders.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["Cisco"], "from version {version}");
            assert!(f.hidden.is_empty());
        }
        // A Generic folder you filled yourself stays.
        let mut mine = Folders { seeded: true, defaults_version: 4, folders: vec![Folder { name: "Generic".into(), members: vec!["My icons".into()], parent: None, open: true }], ..Default::default() };
        mine.sync(&names(&["My icons"]));
        assert_eq!(mine.folders.len(), 1);
    }

    #[test]
    fn create_rename_reorder_delete() {
        let mut f = Folders::default();
        let a = f.add("Palo");
        let b = f.add("palo");
        assert_eq!(f.folders[b].name, "palo 2", "names stay unique");
        f.add("Cisco");
        f.rename(a, "Palo Alto");
        f.rename(1, "  ");
        assert_eq!(f.folders[0].name, "Palo Alto");
        assert_eq!(f.folders[1].name, "New folder");
        assert_eq!(f.move_by(2, -1), Some(1));
        assert_eq!(f.folders[1].name, "Cisco");
        assert_eq!(f.move_by(0, -1), None, "can't go above the top");
        assert_eq!(f.move_by(2, 1), None, "can't go below the bottom");
        assert_eq!(f.move_by(0, 1), Some(1));
        assert_eq!(f.folders[0].name, "Cisco");
        f.delete(0);
        assert_eq!(f.folders.len(), 2);
    }

    #[test]
    fn stencils_move_between_folders_and_gather_by_name() {
        let all: Vec<String> = ["Palo Alto: Firewalls", "Palo Alto: Icons", "Cisco: Switches", "Mine"].iter().map(|s| s.to_string()).collect();
        let mut f = Folders::default();
        let cisco = f.add("Cisco");
        f.assign("Cisco: Switches", Some(cisco));
        let palo = f.add("Palo");
        assert_eq!(f.gather(palo, &all), 2, "both Palo Alto stencils are collected");
        assert_eq!(f.gather(palo, &all), 0, "and only once");
        f.assign("Mine", Some(palo));
        f.assign("Mine", Some(cisco));
        assert_eq!(f.folder_of("Mine"), Some(cisco), "a stencil lives in one folder");
        f.assign("Mine", None);
        assert_eq!(f.folder_of("Mine"), None);
        f.delete(palo);
        assert_eq!(f.folder_of("Palo Alto: Icons"), None, "deleting a folder just unfiles its stencils");
    }

    #[test]
    fn folders_are_saved_and_come_back_in_order() {
        let path = std::env::temp_dir().join("ds_folders_unit.json");
        let _ = std::fs::remove_file(&path);
        let mut f = Folders::at(path.clone());
        f.add("Zebra");
        f.add("Apple");
        f.assign("Apple: x", Some(1));
        f.seeded = true;
        f.save();
        let back: Folders = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(back.folders.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["Zebra", "Apple"]);
        assert_eq!(back.folders[1].members, ["Apple: x"]);
        assert!(back.seeded);
    }

    #[test]
    fn a_folder_can_hold_folders_up_to_a_depth_and_they_follow_renames_and_deletes() {
        let mut f = Folders::default();
        let cisco = f.add("Cisco");
        let sw = f.add_inside(cisco, "Switches").unwrap();
        let cat = f.add_inside(sw, "Catalyst").unwrap();
        let deep = f.add_inside(cat, "9000").unwrap();
        assert_eq!(f.depth_of(cisco), Some(1));
        assert_eq!(f.depth_of(deep), Some(4));
        assert!(f.add_inside(deep, "Too deep").is_none(), "four levels is the most");
        assert!(f.add_inside(99, "Nowhere").is_none());
        assert_eq!(f.path_of(deep), "Cisco / Switches / Catalyst / 9000");
        // Only the folders at the top are listed in the panel's order; the others live inside.
        assert_eq!(f.effective_order(&[]), ["folder:Cisco"]);
        assert_eq!(f.children_of(None), [cisco]);
        assert_eq!(f.children_of(Some("Cisco")), [sw]);
        // A new folder with a name that is taken gets another name, whichever level it is on.
        let again = f.add_inside(cisco, "switches").unwrap();
        assert_eq!(f.folders[again].name, "switches 2");
        // Renaming a folder keeps the folders inside it attached.
        f.rename(sw, "Access");
        assert_eq!(f.folders[cat].parent.as_deref(), Some("Access"));
        assert_eq!(f.path_of(cat), "Cisco / Access / Catalyst");
        // Deleting a folder keeps its stencils out of harm (they become unfiled) and moves the folders inside it up to where it was.
        f.assign("Cisco: Switches", Some(sw));
        f.delete(sw);
        assert_eq!(f.folder_of("Cisco: Switches"), None);
        let cat = f.folders.iter().position(|x| x.name == "Catalyst").unwrap();
        assert_eq!(f.folders[cat].parent.as_deref(), Some("Cisco"));
        assert_eq!(f.depth_of(cat), Some(2));
    }

    #[test]
    fn folders_inside_a_folder_move_among_their_neighbours_only() {
        let mut f = Folders::default();
        let top_a = f.add("A");
        let top_b = f.add("B");
        let (x, y, z) = (f.add_inside(top_a, "x").unwrap(), f.add_inside(top_a, "y").unwrap(), f.add_inside(top_a, "z").unwrap());
        let names = |f: &Folders| f.children_of(Some("A")).into_iter().map(|i| f.folders[i].name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&f), ["x", "y", "z"]);
        assert!(f.move_among_siblings(z, -1));
        assert_eq!(names(&f), ["x", "z", "y"]);
        let at = |f: &Folders, n: &str| f.folders.iter().position(|g| g.name == n).unwrap();
        let _ = (x, y);
        assert!(!f.move_among_siblings(at(&f, "x"), -1), "already first");
        assert!(!f.move_among_siblings(at(&f, "y"), 1), "already last");
        assert!(!f.move_among_siblings(99, 1));
        // The folders at the top move among themselves, never past one inside another.
        assert!(f.move_key(&[], "folder:B", -1));
        assert_eq!(f.children_of(None).iter().map(|i| f.folders[*i].name.as_str()).collect::<Vec<_>>(), ["B", "A"]);
        let _ = (top_a, top_b);
    }

    #[test]
    fn a_damaged_or_old_folder_file_loads_safely_and_nesting_is_kept_when_saved() {
        // An old file has no parents at all.
        let old: Folders = serde_json::from_str(r#"{"folders":[{"name":"Cisco","members":["Cisco: Switches"]}]}"#).unwrap();
        assert!(old.folders[0].parent.is_none());
        // A damaged one: a folder inside itself, inside a folder that is not there, in a circle, and nested too deeply.
        let mut bad: Folders = serde_json::from_str(
            r#"{"folders":[
                {"name":"Self","members":[],"parent":"Self"},
                {"name":"Lost","members":[],"parent":"Nowhere"},
                {"name":"Ping","members":[],"parent":"Pong"},
                {"name":"Pong","members":[],"parent":"Ping"},
                {"name":"L1","members":[]},{"name":"L2","members":[],"parent":"L1"},{"name":"L3","members":[],"parent":"L2"},
                {"name":"L4","members":[],"parent":"L3"},{"name":"L5","members":[],"parent":"L4"}]}"#,
        )
        .unwrap();
        bad.sanitize();
        let parent = |n: &str| bad.folders.iter().find(|f| f.name == n).unwrap().parent.clone();
        assert_eq!((parent("Self"), parent("Lost")), (None, None));
        assert!(parent("Ping").is_none() || parent("Pong").is_none(), "a circle is broken");
        assert_eq!(parent("L4").as_deref(), Some("L3"));
        assert_eq!(parent("L5"), None, "a fifth level goes to the top");
        for i in 0..bad.folders.len() {
            assert!(bad.depth_of(i).is_some_and(|d| d <= MAX_FOLDER_DEPTH));
        }
        // Nesting survives a save and load; a folder at the top writes no parent at all.
        let mut f = Folders::default();
        let a = f.add("A");
        f.add_inside(a, "B").unwrap();
        let json = serde_json::to_string(&f).unwrap();
        let back: Folders = serde_json::from_str(&json).unwrap();
        assert_eq!(back.folders[1].parent.as_deref(), Some("A"));
        assert_eq!(json.matches("\"parent\"").count(), 1);
    }
}
