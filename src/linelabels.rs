//! A line's label can be dragged along the line: grab the text of a selected line and slide it; near the middle it snaps back to the middle. Right-click >
//! Reset label position puts it back. The place is kept as a fraction of the line's length, so it follows the line when the shapes move.

use crate::app::*;
use crate::model::*;
use eframe::egui::{Pos2, Rect, vec2};

/// Within this fraction of the middle the label snaps to the middle.
const SNAP_TO_MIDDLE: f32 = 0.04;

/// Is the point on the label of this line (the text box around where the label is drawn, a little generous)?
pub fn label_hit(page: &Page, c: &Connector, p: Pos2, zoom: f32) -> bool {
    if c.text.trim().is_empty() {
        return false;
    }
    let spot = c.label_spot(&page.connector_path(c));
    let lines: Vec<&str> = c.text.lines().collect();
    let tw = lines.iter().map(|l| crate::pdf::text_w(l, c.style.font_size, c.style.bold)).fold(0.0, f32::max);
    let th = lines.len().max(1) as f32 * c.style.font_size * 1.25;
    Rect::from_center_size(spot, vec2(tw + 10.0, th + 6.0)).expand(2.0 / zoom.max(0.01)).contains(p)
}

/// Slide the label of line `id` to the spot of the line nearest the pointer.
pub fn move_label(app: &mut App, id: u64, p: Pos2) {
    let Some(c) = app.cur().connector(id) else { return };
    let path = app.cur().connector_path(c);
    let mut f = polyline_fraction(&path, p);
    if (f - 0.5).abs() < SNAP_TO_MIDDLE {
        f = 0.5;
    }
    if let Some(c) = app.cur_mut().connectors.iter_mut().find(|c| c.id == id) {
        c.label_at = if f == 0.5 { None } else { Some(f) };
    }
}

impl App {
    /// Right-click > Reset label position: the labels of the selected lines go back to the middle.
    pub fn reset_label_positions(&mut self) {
        let ids: Vec<u64> = self.selected_conns().into_iter().filter(|id| self.cur().connector(*id).is_some_and(|c| c.label_at.is_some())).collect();
        if ids.is_empty() {
            self.status = "Those labels are already in the middle of their lines".into();
            return;
        }
        self.checkpoint();
        for c in self.cur_mut().connectors.iter_mut().filter(|c| ids.contains(&c.id)) {
            c.label_at = None;
        }
        self.status = "Label back in the middle of the line".into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    fn app_with_line() -> (App, u64) {
        let mut a = App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        let (l, r) = (a.add_shape(ShapeKind::Process, pos2(100.0, 300.0)), a.add_shape(ShapeKind::Process, pos2(500.0, 300.0)));
        for (id, x) in [(l, 100.0), (r, 500.0)] {
            let s = a.cur_mut().shape_mut(id).unwrap();
            s.center = pos2(x, 300.0);
            s.size = vec2(80.0, 40.0);
        }
        let cid = a.doc.alloc_id();
        let mut c = Connector::new(cid, End::Shape { shape: l }, End::Shape { shape: r }, Routing::Straight);
        c.text = "uplink".into();
        a.cur_mut().connectors.push(c);
        (a, cid)
    }

    #[test]
    fn a_label_slides_along_its_line_snaps_to_the_middle_and_resets() {
        let (mut a, cid) = app_with_line();
        let path = a.cur().connector_path(a.cur().connector(cid).unwrap());
        let mid = polyline_mid(&path);
        // The label starts in the middle; grabbing it works there and not elsewhere.
        let c = a.cur().connector(cid).unwrap().clone();
        assert!(label_hit(a.cur(), &c, mid, 1.0));
        assert!(!label_hit(a.cur(), &c, mid + vec2(0.0, 60.0), 1.0));
        assert!(!label_hit(a.cur(), &c, path[0] + vec2(10.0, 0.0), 1.0));
        // Slid towards the right end (the pointer need not be on the line).
        move_label(&mut a, cid, pos2(path[1].x - 20.0, 340.0));
        let c = a.cur().connector(cid).unwrap().clone();
        let spot = c.label_spot(&a.cur().connector_path(&c));
        assert!(c.label_at.unwrap() > 0.85 && (spot.y - 300.0).abs() < 0.01, "{:?} {spot:?}", c.label_at);
        assert!(label_hit(a.cur(), &c, spot, 1.0) && !label_hit(a.cur(), &c, mid, 1.0));
        // Near the middle it snaps back to it.
        move_label(&mut a, cid, mid + vec2(3.0, 0.0));
        assert_eq!(a.cur().connector(cid).unwrap().label_at, None);
        // Reset.
        move_label(&mut a, cid, path[0] + vec2(30.0, 0.0));
        a.selection = vec![Sel::Conn(cid)];
        a.reset_label_positions();
        assert_eq!(a.cur().connector(cid).unwrap().label_at, None);
        a.reset_label_positions();
        assert!(a.status.contains("already"));
    }

    #[test]
    fn a_label_place_is_saved_and_a_line_without_one_is_unchanged() {
        let (mut a, cid) = app_with_line();
        assert!(!serde_json::to_string(&a.doc).unwrap().contains("label_at"));
        move_label(&mut a, cid, pos2(150.0, 300.0));
        let back: Document = serde_json::from_str(&serde_json::to_string(&a.doc).unwrap()).unwrap();
        assert!(back.pages[0].connectors[0].label_at.is_some_and(|f| f < 0.3));
        // A nonsense number is read as the middle.
        let mut c = a.cur().connector(cid).unwrap().clone();
        c.label_at = Some(f32::NAN);
        assert_eq!(c.label_spot(&a.cur().connector_path(&c)), polyline_mid(&a.cur().connector_path(&c)));
        // The text is gone: nothing to grab.
        c.text.clear();
        assert!(!label_hit(a.cur(), &c, pos2(300.0, 300.0), 1.0));
    }
}
