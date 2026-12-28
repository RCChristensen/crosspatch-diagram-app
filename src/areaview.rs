// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Per-area views: split a physical page by a data field (Site, Area, Building...) into one page per area
//! plus an overview. Each area page holds that area's devices and the links among them; a link that goes to
//! another area ends at a "To: <area>" box that opens that area's page. The overview shows one box per area
//! (opening its page) with a line between areas that are linked, labeled with the number of links.
//! Pages are marked as generated: generating again replaces them, and hand-drawn pages are never touched.

use crate::app::*;
use crate::model::*;
use crate::vlanview::{banner, cell_center, copy_device, finish_page, grid_for, is_device};
use eframe::egui::{Color32, Rect, pos2, vec2};
use std::collections::{BTreeMap, HashMap};

/// Most areas one overview holds (each is a page).
pub const MAX_AREAS: usize = 40;
/// Shown for devices with no value in the chosen field.
const NO_AREA: &str = "(no area)";

fn area_of(s: &Shape, field: &str) -> String {
    s.data.iter().find(|d| d.label.eq_ignore_ascii_case(field) && !d.value.trim().is_empty()).map(|d| d.value.trim().to_string()).unwrap_or_else(|| NO_AREA.into())
}

/// The fields of a page that split its devices into two or more areas, most likely first.
pub fn area_fields(page: &Page) -> Vec<String> {
    let mut labels: Vec<String> = Vec::new();
    for s in page.shapes.iter().filter(|s| is_device(s)) {
        for d in &s.data {
            if !labels.iter().any(|l| l.eq_ignore_ascii_case(&d.label)) {
                labels.push(d.label.clone());
            }
        }
    }
    let likely = ["site", "area", "location", "building", "zone", "region", "floor", "room", "campus"];
    let rank = |l: &String| likely.iter().position(|k| l.eq_ignore_ascii_case(k)).unwrap_or(likely.len());
    labels.retain(|l| page.shapes.iter().filter(|s| is_device(s)).map(|s| area_of(s, l)).collect::<std::collections::BTreeSet<_>>().len() >= 2);
    labels.sort_by_key(rank);
    labels
}

fn area_box(id: u64, text: &str, center: eframe::egui::Pos2, link: &str) -> Shape {
    let mut s = Shape::new(id, ShapeKind::RoundedRect, center);
    s.size = vec2(190.0, 56.0);
    s.text = text.to_string();
    s.style.fill = Color32::from_rgb(0xE3, 0xEE, 0xFB);
    s.style.line = Color32::from_rgb(0x2B, 0x7C, 0xE0);
    s.style.text_color = Color32::from_rgb(0x1B, 0x4F, 0x9C);
    s.style.bold = true;
    s.page_link = Some(link.to_string());
    s
}

fn page_name(source: &str, area: &str) -> String {
    format!("Area: {area} ({source})")
}

fn overview_name(source: &str) -> String {
    format!("Areas ({source})")
}

/// A link between two devices that are both in some area.
struct Link {
    ci: usize,
    a: u64,
    b: u64,
}

/// All the pages for one source page and field: the overview first, then one page per area (alphabetical).
pub fn area_views(doc: &mut Document, source: usize, field: &str) -> Result<Vec<Page>, String> {
    let src = doc.pages[source].clone();
    let mut by_area: BTreeMap<String, Vec<u64>> = BTreeMap::new();
    for s in src.shapes.iter().filter(|s| is_device(s)) {
        by_area.entry(area_of(s, field)).or_default().push(s.id);
    }
    if by_area.len() < 2 {
        return Err(format!("Every device has the same {field}, so there is nothing to split. Give devices different values in the \"{field}\" data field (or pick another field)."));
    }
    let total = by_area.len();
    if total > MAX_AREAS {
        by_area = by_area.into_iter().take(MAX_AREAS).collect();
    }
    let more = if total > MAX_AREAS { format!(" Showing the first {MAX_AREAS} of {total} areas.") } else { String::new() };
    let area_of_id: HashMap<u64, String> = by_area.iter().flat_map(|(a, ids)| ids.iter().map(move |i| (*i, a.clone()))).collect();
    let src_name = src.name.clone();

    let links: Vec<Link> = src
        .connectors
        .iter()
        .enumerate()
        .filter_map(|(ci, c)| {
            let (a, b) = (c.from.glued_shape()?, c.to.glued_shape()?);
            (a != b && area_of_id.contains_key(&a) && area_of_id.contains_key(&b)).then_some(Link { ci, a, b })
        })
        .collect();

    let mut pages: Vec<Page> = Vec::new();
    // ---- the area pages
    for (area, ids) in &by_area {
        let mut ids = ids.clone();
        ids.sort_by_key(|id| src.shape(*id).map(name_of).unwrap_or_default().to_lowercase());
        let cols = grid_for(ids.len()).0.clamp(3, 6);
        let rows = ids.len().div_ceil(cols);
        let rect = Rect::from_min_size(pos2(40.0, 120.0), vec2(cols as f32 * 150.0 + 30.0, rows as f32 * 118.0 + 62.0));
        let (mut shapes, mut conns) = (Vec::new(), Vec::new());
        let mut copy_of: HashMap<u64, u64> = HashMap::new();
        for (i, id) in ids.iter().enumerate() {
            let Some(s) = src.shape(*id) else { continue };
            let copy = copy_device(s, doc.alloc_id(), cell_center(rect, i, cols) - vec2(0.0, 36.0));
            copy_of.insert(*id, copy.id);
            shapes.push(copy);
        }
        // Boxes for the other areas that these devices link to, in a row under the devices.
        let mut remote: BTreeMap<String, u64> = BTreeMap::new();
        for l in &links {
            for (mine, theirs) in [(l.a, l.b), (l.b, l.a)] {
                if area_of_id[&mine] == *area && area_of_id[&theirs] != *area {
                    let other = area_of_id[&theirs].clone();
                    if !remote.contains_key(&other) {
                        let id = doc.alloc_id();
                        let at = pos2(rect.min.x + 100.0 + remote.len() as f32 * 220.0, rect.max.y + 72.0);
                        shapes.push(area_box(id, &format!("To: {other}"), at, &page_name(&src_name, &other)));
                        remote.insert(other, id);
                    }
                }
            }
        }
        for l in &links {
            let (aa, ab) = (&area_of_id[&l.a], &area_of_id[&l.b]);
            let sc = &src.connectors[l.ci];
            let (mine_dev, from_end, to_end) = if aa == area && ab == area {
                (l.a, copy_of[&l.a], copy_of[&l.b])
            } else if aa == area {
                (l.a, copy_of[&l.a], remote[ab])
            } else if ab == area {
                (l.b, copy_of[&l.b], remote[aa])
            } else {
                continue;
            };
            let mut c = Connector::new(doc.alloc_id(), End::Shape { shape: from_end }, End::Shape { shape: to_end }, Routing::Straight);
            c.link_type = sc.link_type;
            c.style = sc.style;
            c.end_arrow = ArrowHead::None;
            c.data = sc.data.clone();
            // Ports: this area's end first (the far end of an outside link is a box, so its port goes in the label).
            let flip = sc.from.glued_shape() != Some(mine_dev);
            let (mine, theirs) = if flip { (sc.end_label.clone(), sc.start_label.clone()) } else { (sc.start_label.clone(), sc.end_label.clone()) };
            c.start_label = mine;
            if aa == area && ab == area {
                c.end_label = theirs;
            } else {
                let far = if aa == area { l.b } else { l.a };
                let far_name = src.shape(far).map(name_of).unwrap_or_default();
                c.text = if theirs.is_empty() { far_name } else { format!("{far_name} {theirs}") };
            }
            conns.push(c);
        }
        shapes.push(banner(doc.alloc_id(), &format!("Generated area view of \"{src_name}\": {area} \u{2014} {} device{}. Generate the area views again to refresh; changes made on this page are replaced.", ids.len(), if ids.len() == 1 { "" } else { "s" })));
        let size = vec2(rect.max.x + 40.0, rect.max.y + 160.0);
        pages.push(finish_page(page_name(&src_name, area), "area", &src_name, shapes, conns, size));
    }

    // ---- the overview
    let cols = ((by_area.len() as f32).sqrt().ceil() as usize).clamp(2, 6);
    let (mut shapes, mut conns) = (Vec::new(), Vec::new());
    let mut box_of: HashMap<String, u64> = HashMap::new();
    for (i, (area, ids)) in by_area.iter().enumerate() {
        let id = doc.alloc_id();
        let center = pos2(140.0 + (i % cols) as f32 * 280.0, 200.0 + (i / cols) as f32 * 170.0);
        let mut b = area_box(id, &format!("{area}\n{} device{}", ids.len(), if ids.len() == 1 { "" } else { "s" }), center, &page_name(&src_name, area));
        b.data = vec![DataField { label: field.to_string(), value: area.clone() }];
        box_of.insert(area.clone(), id);
        shapes.push(b);
    }
    let mut pairs: BTreeMap<(String, String), (usize, usize)> = BTreeMap::new();
    for l in &links {
        let (a, b) = (area_of_id[&l.a].clone(), area_of_id[&l.b].clone());
        if a == b {
            continue;
        }
        let key = if a <= b { (a, b) } else { (b, a) };
        pairs.entry(key).and_modify(|e| e.1 += 1).or_insert((l.ci, 1));
    }
    for ((a, b), (ci, n)) in pairs {
        let mut c = Connector::new(doc.alloc_id(), End::Shape { shape: box_of[&a] }, End::Shape { shape: box_of[&b] }, Routing::Straight);
        c.link_type = src.connectors[ci].link_type;
        c.style = src.connectors[ci].style;
        c.end_arrow = ArrowHead::None;
        c.text = format!("{n} link{}", if n == 1 { "" } else { "s" });
        conns.push(c);
    }
    shapes.push(banner(doc.alloc_id(), &format!("Generated overview of \"{src_name}\" by {field} \u{2014} {} areas.{more} Click an arrow on a box to open that area's page. Generate again to refresh; changes made on this page are replaced.", by_area.len())));
    let size = vec2(140.0 + cols as f32 * 280.0, 200.0 + by_area.len().div_ceil(cols) as f32 * 170.0);
    pages.insert(0, finish_page(overview_name(&src_name), "area", &src_name, shapes, conns, size));
    Ok(pages)
}

impl App {
    /// Make (or remake) the overview and one page per area of the current physical page.
    pub fn generate_area_views(&mut self, field: &str) {
        let source = match self.cur().generated.as_ref().and_then(|g| self.page_index(&g.source)) {
            Some(i) => i,
            None => self.page,
        };
        let source_name = self.doc.pages[source].name.clone();
        let mut scratch = self.doc.clone();
        let pages = match area_views(&mut scratch, source, field) {
            Ok(p) => p,
            Err(e) => {
                self.status = e;
                return;
            }
        };
        self.checkpoint();
        self.doc.next_id = scratch.next_id;
        // The earlier area pages for this page go; the new ones take their names (links to them keep working).
        self.doc.pages.retain(|p| !p.generated.as_ref().is_some_and(|g| g.kind == "area" && g.source == source_name));
        let n = pages.len() - 1;
        let mut first = None;
        for p in pages {
            let mut name = p.name.clone();
            let mut k = 2;
            while self.doc.pages.iter().any(|q| q.name == name) {
                name = format!("{} {k}", p.name);
                k += 1;
            }
            self.doc.pages.push(Page { name, ..p });
            first.get_or_insert(self.doc.pages.len() - 1);
        }
        let overview = first.unwrap_or(0);
        let src = self.page_index(&source_name).unwrap_or(0);
        self.ensure_back_link(overview, src);
        for i in overview + 1..self.doc.pages.len() {
            self.ensure_back_link(i, overview);
        }
        self.page = src.min(self.doc.pages.len() - 1);
        self.switch_page(overview);
        self.need_fit = true;
        self.status = format!("Made {} new pages from \"{source_name}\" (an overview and {n} area page{}): see the tabs at the bottom. \"{source_name}\" itself is unchanged.", n + 1, if n == 1 { "" } else { "s" });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> App {
        let mut app = App::with_ctx(&eframe::egui::Context::default(), None, vec![], false);
        app.doc = Document::blank();
        let add = |app: &mut App, name: &str, site: &str, x: f32| {
            let id = app.doc.alloc_id();
            let mut s = Shape::new(id, ShapeKind::Switch, pos2(x, 200.0));
            s.text = name.into();
            s.data = vec![DataField { label: "Site".into(), value: site.into() }, DataField { label: "Model".into(), value: "C9300".into() }];
            app.cur_mut().shapes.push(s);
            id
        };
        let (a1, a2) = (add(&mut app, "oslo-core", "Oslo", 100.0), add(&mut app, "oslo-edge", "Oslo", 250.0));
        let (b1, b2) = (add(&mut app, "bergen-core", "Bergen", 500.0), add(&mut app, "bergen-edge", "Bergen", 650.0));
        let lonely = add(&mut app, "lab-sw", "", 900.0);
        for (x, y, p) in [(a1, a2, ("Gi1/0/1", "Gi1/0/2")), (b1, b2, ("Gi1/0/1", "Gi1/0/2")), (a1, b1, ("Te1/1/1", "Te1/1/1")), (a2, b2, ("Te1/1/2", "Te1/1/2")), (b2, lonely, ("Gi1/0/9", "Gi1/0/1"))] {
            let id = app.doc.alloc_id();
            let mut c = Connector::new(id, End::Shape { shape: x }, End::Shape { shape: y }, Routing::Straight);
            c.start_label = p.0.into();
            c.end_label = p.1.into();
            app.cur_mut().connectors.push(c);
        }
        app
    }

    #[test]
    fn a_page_is_split_by_site_into_an_overview_and_one_page_per_area() {
        let mut app = world();
        assert_eq!(area_fields(app.cur()), vec!["Site".to_string()], "Model has one value, so only Site is offered");
        app.generate_area_views("Site");
        let names: Vec<String> = app.doc.pages.iter().map(|p| p.name.clone()).collect();
        assert_eq!(names.len(), 5, "{names:?}");
        let src = app.doc.pages[0].name.clone();
        assert!(names.contains(&format!("Areas ({src})")) && names.contains(&format!("Area: Oslo ({src})")) && names.contains(&format!("Area: (no area) ({src})")));
        let ov = app.doc.pages.iter().find(|p| p.name.starts_with("Areas (")).unwrap();
        // Overview: three boxes (Bergen, Oslo, no area), lines between linked areas with their counts.
        let boxes = ov.shapes.iter().filter(|s| s.page_link.as_deref().is_some_and(|l| l.starts_with("Area: "))).count();
        assert_eq!(boxes, 3);
        assert!(ov.connectors.iter().any(|c| c.text == "2 links"), "Oslo-Bergen has two links");
        assert!(ov.connectors.iter().any(|c| c.text == "1 link"));
        // The Oslo page: its two switches and the link between them with ports, plus two lines out to a "To: Bergen" box.
        let oslo = app.doc.pages.iter().find(|p| p.name.starts_with("Area: Oslo")).unwrap();
        assert_eq!(oslo.shapes.iter().filter(|s| s.kind == ShapeKind::Switch).count(), 2);
        assert!(oslo.shapes.iter().any(|s| s.text == "To: Bergen" && s.page_link.as_deref().is_some_and(|l| l.starts_with("Area: Bergen"))));
        assert_eq!(oslo.connectors.len(), 3);
        assert!(oslo.connectors.iter().any(|c| c.start_label == "Gi1/0/1" && c.end_label == "Gi1/0/2"));
        assert!(oslo.connectors.iter().any(|c| c.text.contains("bergen-core") && c.text.contains("Te1/1/1")), "the far device and port are on the line");
        // Every generated page has a Back button; area pages go back to the overview.
        assert!(oslo.shapes.iter().any(|s| s.text.starts_with("\u{2190} Back to Areas")));
        assert!(ov.shapes.iter().any(|s| s.text.starts_with("\u{2190} Back to ") && s.page_link.as_deref() == Some(src.as_str())));
        assert!(app.doc.pages.iter().skip(1).all(|p| p.generated.as_ref().is_some_and(|g| g.kind == "area" && g.source == src)));
        // Generating again replaces them: still five pages, none duplicated.
        app.generate_area_views("Site");
        assert_eq!(app.doc.pages.len(), 5);
    }

    #[test]
    fn nothing_to_split_says_so_and_changes_nothing() {
        let mut app = world();
        app.generate_area_views("Model");
        assert_eq!(app.doc.pages.len(), 1);
        assert!(app.status.contains("same Model"), "{}", app.status);
    }
}
