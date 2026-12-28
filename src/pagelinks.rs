// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Links between pages: a shape (say a distribution switch on the top-level diagram) opens another
//! page (everything downstream of it), and that page has a button that leads straight back.
//! In a saved Visio file these are ordinary Visio hyperlinks to a page.

use crate::app::*;
use crate::render::View;
use crate::model::*;
use eframe::egui::{self, Color32, Painter, Pos2, Stroke, pos2, vec2};

/// The look of the buttons the program makes for moving between pages (light blue, bold).
const BUTTON_FILL: Color32 = Color32::from_rgb(0xE3, 0xEE, 0xFB);

/// A "Back to ..." button, the way back from a page that was opened from another.
pub fn is_back_button(s: &Shape) -> bool {
    s.page_link.is_some() && s.text.starts_with("\u{2190} Back to ")
}

/// A box the program made that opens another page (the area and VLAN overviews): a bold light-blue rounded box with no data.
pub fn is_forward_button(s: &Shape) -> bool {
    s.page_link.is_some() && !is_back_button(s) && s.kind == ShapeKind::RoundedRect && s.data.is_empty() && s.style.bold && s.style.fill == BUTTON_FILL
}

/// Whether the drawing has any such buttons (the Print window shows its choice only then).
pub fn has_link_buttons(doc: &Document) -> bool {
    doc.pages.iter().any(|p| p.shapes.iter().any(|s| is_back_button(s) || is_forward_button(s)))
}

/// The link buttons as they go onto paper or into a PDF, where nothing can be clicked and an arrow can not be printed.
/// `numbers` is each page's number as printed (`None` for a background page, which has none).
/// Kept: a back button reads "Back to Core (page 1)" and a box that opens a page gets a second line, "Go to page 3".
/// Not kept: the back buttons are left out, and the boxes keep only their own label.
pub fn paper_links(doc: &mut Document, numbers: &[Option<usize>], keep: bool) {
    let number_of = |name: &str| doc.pages.iter().position(|p| p.name == name).and_then(|i| numbers.get(i).copied().flatten());
    let targets: Vec<Vec<Option<usize>>> = doc.pages.iter().map(|p| p.shapes.iter().map(|s| s.page_link.as_deref().and_then(number_of)).collect()).collect();
    for (page, nums) in doc.pages.iter_mut().zip(targets) {
        if !keep {
            let gone: Vec<u64> = page.shapes.iter().filter(|s| is_back_button(s)).map(|s| s.id).collect();
            if !gone.is_empty() {
                page.shapes.retain(|s| !gone.contains(&s.id));
                page.connectors.retain(|c| !c.from.glued_shape().is_some_and(|x| gone.contains(&x)) && !c.to.glued_shape().is_some_and(|x| gone.contains(&x)));
            }
            continue;
        }
        for (s, n) in page.shapes.iter_mut().zip(nums) {
            if is_back_button(s) {
                let name = s.page_link.clone().unwrap_or_default();
                s.text = match n {
                    Some(n) => format!("Back to {name} (page {n})"),
                    None => format!("Back to {name}"),
                };
            } else if is_forward_button(s)
                && let Some(n) = n
            {
                s.text = format!("{}\nGo to page {n}", s.text);
            }
        }
    }
}

/// Where a link marker sits on a shape, on screen: the page arrow first, the web/SSH one next to it.
fn badge_center(view: &View, s: &Shape, url: bool) -> Pos2 {
    let slot = if url && s.page_link.is_some() { 1.0 } else { 0.0 };
    view.to_screen(s.bounds().right_top()) + vec2(-10.0 - 20.0 * slot, 10.0)
}

/// Small badges in the corner of every shape that opens another page or a web/SSH address.
pub fn draw_badges(app: &App, painter: &Painter, view: &View) {
    let page = app.cur();
    for s in page.shapes.iter().filter(|s| (s.page_link.is_some() || s.link_url.is_some()) && !page.layer_hidden(s.layer)) {
        if let Some(name) = &s.page_link {
            let c = badge_center(view, s, false);
            let live = app.doc.pages.iter().any(|p| &p.name == name);
            let fill = if live { Color32::from_rgb(0x1E, 0x6F, 0xD9) } else { Color32::from_gray(150) };
            painter.circle(c, 8.5, fill, Stroke::new(1.5, Color32::WHITE));
            painter.add(egui::Shape::convex_polygon(vec![c + vec2(-2.5, -4.0), c + vec2(-2.5, 4.0), c + vec2(4.0, 0.0)], Color32::WHITE, Stroke::NONE));
        }
        if s.link_url.is_some() {
            // Green, with a small globe-like ring and a cross line.
            let c = badge_center(view, s, true);
            painter.circle(c, 8.5, Color32::from_rgb(0x2E, 0x9E, 0x5B), Stroke::new(1.5, Color32::WHITE));
            painter.circle_stroke(c, 4.2, Stroke::new(1.2, Color32::WHITE));
            painter.line_segment([c + vec2(-4.2, 0.0), c + vec2(4.2, 0.0)], Stroke::new(1.0, Color32::WHITE));
            painter.line_segment([c + vec2(0.0, -4.2), c + vec2(0.0, 4.2)], Stroke::new(1.0, Color32::WHITE));
        }
    }
}

/// The shape whose link badge is under this screen point, and whether it's the web/SSH one.
pub fn badge_at(app: &App, view: &View, screen: Pos2) -> Option<(u64, bool)> {
    let page = app.cur();
    page.shapes.iter().rev().filter(|s| !page.layer_hidden(s.layer)).find_map(|s| {
        if s.link_url.is_some() && badge_center(view, s, true).distance(screen) <= 10.0 {
            Some((s.id, true))
        } else if s.page_link.is_some() && badge_center(view, s, false).distance(screen) <= 10.0 {
            Some((s.id, false))
        } else {
            None
        }
    })
}

/// Only addresses that are safe to hand to the system: web pages (http and https), SSH, SFTP and mail (mailto:); not telnet (it sends everything in
/// the clear), file, ftp, smb, afp, vnc, javascript, data or any other kind. `allowed_schemes_are_exactly_these` keeps this list honest. With a real host name or
/// address (letters, digits, dots, dashes; never starting with a dash, which a program could mistake for an option), an
/// optional user name (never a password) and an optional port.
pub fn allowed_url(u: &str) -> bool {
    let t = u.trim();
    if t.is_empty() || t.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let l = t.to_lowercase();
    if let Some(rest) = l.strip_prefix("mailto:") {
        let addr = rest.split('?').next().unwrap_or("");
        return !addr.is_empty() && addr.starts_with(|c: char| c.is_ascii_alphanumeric()) && addr.chars().all(|c| c.is_ascii_alphanumeric() || "@.+_-,%".contains(c));
    }
    ["http://", "https://", "ssh://", "sftp://"].iter().find_map(|p| l.strip_prefix(p)).is_some_and(authority_ok)
}

/// `[user@]host[:port]` followed by an optional path: the part of an address that decides where it goes.
fn authority_ok(rest: &str) -> bool {
    let auth = rest.split(['/', '?', '#']).next().unwrap_or("");
    let (user, hostport) = match auth.rsplit_once('@') {
        Some((u, h)) => (Some(u), h),
        None => (None, auth),
    };
    // A user name only: no password (user:password@), no option-like name.
    if let Some(u) = user
        && (u.is_empty() || !u.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') || !u.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))) {
            return false;
        }
    let (host, port) = if let Some(v6) = hostport.strip_prefix('[') {
        let Some((h, after)) = v6.split_once(']') else { return false };
        if h.is_empty() || !h.chars().all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.') {
            return false;
        }
        (h, after.strip_prefix(':'))
    } else {
        match hostport.split_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (hostport, None),
        }
    };
    let host_ok = hostport.starts_with('[') || (host.starts_with(|c: char| c.is_ascii_alphanumeric()) && host.chars().all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c)));
    let port_ok = port.is_none_or(|p| !p.is_empty() && p.len() <= 5 && p.chars().all(|c| c.is_ascii_digit()) && p.parse::<u32>().is_ok_and(|n| n <= 65535));
    host_ok && port_ok && !host.is_empty()
}

/// What was typed, as an address: "10.0.0.1" and "switch1.lan" become https:// addresses.
pub fn normalize_url(text: &str) -> Result<String, String> {
    let t = text.trim();
    if t.is_empty() {
        return Err("Type an address, like https://10.0.0.1 or ssh://core-sw1".into());
    }
    if t.contains("://") || t.to_lowercase().starts_with("mailto:") {
        return if allowed_url(t) { Ok(t.to_string()) } else { Err("Only web (http, https), ssh, sftp and mailto addresses can be used".into()) };
    }
    if t.chars().any(char::is_whitespace) || t.contains(':') && !t.contains('.') {
        return Err("That doesn't look like an address".into());
    }
    let made = format!("https://{t}");
    if allowed_url(&made) { Ok(made) } else { Err("That doesn't look like a host name or address".into()) }
}

/// An address being typed for a shape.
#[derive(Clone, Debug)]
pub struct UrlEdit {
    pub shape: u64,
    pub text: String,
    pub focused: bool,
    pub error: String,
    /// Adding another link to the shape (instead of editing its first one).
    pub adding: bool,
}

/// Most links one shape keeps besides its first.
pub const MAX_MORE_LINKS: usize = 8;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_made_safe_and_complete() {
        assert_eq!(normalize_url("10.0.0.1").unwrap(), "https://10.0.0.1");
        assert_eq!(normalize_url(" switch1.lan ").unwrap(), "https://switch1.lan");
        assert_eq!(normalize_url("ssh://core-sw1").unwrap(), "ssh://core-sw1");
        assert_eq!(normalize_url("mailto:noc@example.com").unwrap(), "mailto:noc@example.com");
        assert!(normalize_url("").is_err() && normalize_url("javascript:alert(1)").is_err() && normalize_url("file:///etc/passwd").is_err() && normalize_url("two words").is_err());
        assert!(allowed_url("https://a.b/c") && !allowed_url("file:///x") && !allowed_url("https://a b"));
    }

    #[test]
    fn a_link_needs_a_real_host_and_never_carries_a_password_or_an_option() {
        for good in ["https://10.0.0.1", "http://sw1.lan:8080/path?x=1", "ssh://core-sw1", "ssh://admin@10.1.1.1", "ssh://admin@core-sw1:2222", "sftp://files.example.com/dir", "http://[fe80::1]:8080/", "mailto:noc@example.com", "mailto:a.b+c@example.com?subject=hi"] {
            assert!(allowed_url(good), "{good} should be allowed");
        }
        for bad in [
            "ssh://-oProxyCommand=id", "ssh://-host", "ssh://admin@-host", "ssh://-u@host", "ssh://user:secret@host", "ssh://:pw@host", "ssh://@host", "ssh://", "https://", "ssh://host:99999",
            "ssh://host:", "ssh://ho st", "ssh://host\u{1}", "ssh://ho$t", "ssh://host;rm", "ssh://[::1", "ssh://[zz]/", "mailto:", "mailto:-x@y", "mailto:a b@c", "javascript:alert(1)", "file:///etc/passwd", "ftp://host", "telnet://sw1.lan", "ssh://user%3Apw@host", "ssh://host%00", "ssh://user%40evil@host",
        ] {
            assert!(!allowed_url(bad), "{bad} should be refused");
        }
        assert!(normalize_url("-oProxyCommand=id").is_err() && normalize_url("host;x").is_err() && normalize_url("ssh://-oProxyCommand=id").is_err());
        assert_eq!(normalize_url("sw1.lan").unwrap(), "https://sw1.lan");
    }
}

/// Drop every link on a document that is not a valid address (see `allowed_url`). Used when a drawing is loaded from a
/// file, so a link a file carries (credentials in it, a leading dash, telnet...) never survives to be shown, launched
/// or exported. Returns how many were removed.
pub fn sanitize_links(doc: &mut Document) -> usize {
    let mut removed = 0;
    for s in doc.pages.iter_mut().flat_map(|p| p.shapes.iter_mut()) {
        if s.link_url.as_deref().is_some_and(|u| !allowed_url(u)) {
            s.link_url = None;
            removed += 1;
        }
        let before = s.more_links.len();
        s.more_links.retain(|u| allowed_url(u));
        s.more_links.truncate(MAX_MORE_LINKS);
        removed += before - s.more_links.len().min(before);
    }
    removed
}

/// A link waiting for the person's say-so before it is opened.
#[derive(Clone, Debug)]
pub struct LinkConfirm {
    pub url: String,
}

impl App {
    /// Open a shape's web, SSH or mail link with the system (SSH opens in Terminal on a Mac). A link that was not typed
    /// in this session (it came from a file) is shown first and opens only after the person agrees.
    pub fn open_link_of(&mut self, shape: u64) -> bool {
        let Some(url) = self.cur().shape(shape).and_then(|s| s.link_url.clone()) else { return false };
        self.open_address_checked(url)
    }

    /// Open one of a shape's further links (the `idx`th of `more_links`), with the same checks.
    pub fn open_more_link(&mut self, shape: u64, idx: usize) -> bool {
        let Some(url) = self.cur().shape(shape).and_then(|s| s.more_links.get(idx).cloned()) else { return false };
        self.open_address_checked(url)
    }

    fn open_address_checked(&mut self, url: String) -> bool {
        if !allowed_url(&url) {
            self.status = "That link isn't a valid web, SSH, SFTP or mail address, so it was not opened".into();
            return false;
        }
        if !self.trusted_links.contains(&url) {
            self.link_confirm = Some(LinkConfirm { url });
            return true;
        }
        self.launch_link(&url);
        true
    }

    /// Hand an address that has passed `allowed_url` to the system's opener. (Tests never open anything: they only note what
    /// would have been opened.)
    fn launch_link(&mut self, url: &str) {
        if !allowed_url(url) {
            return;
        }
        #[cfg(test)]
        {
            self.launched_links.push(url.to_string());
            self.status = format!("Opening {url}");
        }
        #[cfg(not(test))]
        {
            self.status = if crate::macwin::open_address(url) { format!("Opening {url}") } else { "Couldn't open that link".into() };
        }
    }

    pub fn link_confirm_ui(&mut self, ctx: &eframe::egui::Context) {
        use eframe::egui::{self, Color32, RichText};
        let Some(c) = self.link_confirm.clone() else { return };
        let (mut open_it, mut cancel) = (false, false);
        let mut open = true;
        crate::app::window("Open this link?").open(&mut open).collapsible(false).resizable(false).default_width(420.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(&*crate::locale::t("This link is stored in the drawing, not typed in just now. It will open in another program:"));
            ui.label(RichText::new(&c.url).monospace().strong());
            ui.label(RichText::new(&*crate::locale::t("Only open it if you expect it. After you agree, it opens without asking again until you quit the app.")).size(11.0).color(Color32::from_gray(100)));
            ui.horizontal(|ui| {
                if ui.add(crate::app::primary_button(&*crate::locale::t("Open"))).clicked() {
                    open_it = true;
                }
                if ui.button(&*crate::locale::t("Cancel")).clicked() {
                    cancel = true;
                }
            });
        });
        if open_it {
            self.trusted_links.insert(c.url.clone());
            self.link_confirm = None;
            self.launch_link(&c.url);
        } else if cancel || !open {
            self.link_confirm = None;
        }
    }

    /// The shape that holds a link for the current selection: the one shape selected, or, for a stack drawn as
    /// several pictures (a group), its top picture.
    pub fn link_target(&self) -> Option<u64> {
        let ids = self.selected_shapes();
        match ids[..] {
            [one] if self.selection.len() == 1 => Some(one),
            [first, ..] if self.selection.len() == ids.len() => {
                let group = self.cur().shape(first)?.group?;
                let members: Vec<&Shape> = ids.iter().filter_map(|i| self.cur().shape(*i)).collect();
                members.iter().all(|s| s.group == Some(group)).then(|| members.iter().min_by(|a, b| a.center.y.total_cmp(&b.center.y)).map(|s| s.id)).flatten()
            }
            _ => None,
        }
    }

    /// Where the link of a clicked shape is kept: on the shape itself, or (for a stack of several pictures) on the
    /// member of its group that holds one, so clicking any part of the stack follows the stack's link.
    pub fn link_owner(&self, id: u64) -> u64 {
        let Some(s) = self.cur().shape(id) else { return id };
        if s.page_link.is_some() || s.link_url.is_some() {
            return id;
        }
        match s.group {
            Some(g) => self.cur().shapes.iter().find(|o| o.group == Some(g) && (o.page_link.is_some() || o.link_url.is_some())).map(|o| o.id).unwrap_or(id),
            None => id,
        }
    }

    pub fn start_url_edit(&mut self, shape: u64) {
        let text = self.cur().shape(shape).and_then(|s| s.link_url.clone()).unwrap_or_default();
        self.url_edit = Some(UrlEdit { shape, text, focused: false, error: String::new(), adding: false });
    }

    /// Start typing another link for a shape that already has one.
    pub fn start_more_link_edit(&mut self, shape: u64) {
        self.url_edit = Some(UrlEdit { shape, text: String::new(), focused: false, error: String::new(), adding: true });
    }

    /// Add a further link to a shape (checked, not a repeat, at most `MAX_MORE_LINKS`).
    pub fn add_more_link(&mut self, shape: u64, url: String) -> Result<(), String> {
        let url = normalize_url(&url)?;
        let Some(s) = self.cur().shape(shape) else { return Err("that shape is gone".into()) };
        if s.link_url.as_deref() == Some(url.as_str()) || s.more_links.contains(&url) {
            return Err("the shape already has that link".into());
        }
        if s.more_links.len() >= MAX_MORE_LINKS {
            return Err(format!("a shape keeps at most {} links", MAX_MORE_LINKS + 1));
        }
        self.trusted_links.insert(url.clone());
        self.checkpoint();
        if let Some(s) = self.cur_mut().shape_mut(shape) {
            s.more_links.push(url);
        }
        Ok(())
    }

    pub fn remove_more_link(&mut self, shape: u64, idx: usize) {
        self.checkpoint();
        if let Some(s) = self.cur_mut().shape_mut(shape)
            && idx < s.more_links.len()
        {
            s.more_links.remove(idx);
        }
    }

    pub fn set_link_url(&mut self, shape: u64, url: Option<String>) {
        // An address typed or picked now is the person's own, and opens without asking.
        if let Some(u) = url.as_ref().filter(|u| allowed_url(u)) {
            self.trusted_links.insert(u.clone());
        }
        self.checkpoint();
        if let Some(s) = self.cur_mut().shape_mut(shape) {
            s.link_url = url;
        }
    }

    /// The small window for typing a shape's web or SSH address.
    pub fn url_edit_ui(&mut self, ctx: &egui::Context) {
        let Some(mut e) = self.url_edit.clone() else { return };
        let Some(shape) = self.cur().shape(e.shape) else {
            self.url_edit = None;
            return;
        };
        // Quick picks from the device's own address.
        let ips: Vec<String> = shape.data.iter().filter(|d| d.label.to_lowercase().contains("ip") && !d.value.trim().is_empty()).filter_map(|d| d.value.split_whitespace().next().map(|v| v.split('/').next().unwrap_or(v).to_string())).collect();
        let host = shape.data.iter().find(|d| d.label == "Hostname" && !d.value.trim().is_empty()).map(|d| d.value.clone());
        let mut open = true;
        let (mut save, mut remove) = (false, false);
        crate::app::window("Web or SSH link").open(&mut open).collapsible(false).resizable(false).default_width(380.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.label(egui::RichText::new(&*crate::locale::t("Clicking the green badge on this shape (or Ctrl+click in Visio) opens it. Use https://, http://, ssh://, sftp:// or mailto: (telnet:// and anything else is refused).")).size(11.0).color(Color32::from_gray(100)));
            let r = ui.add(egui::TextEdit::singleline(&mut e.text).desired_width(f32::INFINITY).hint_text(&*crate::locale::t("https://10.0.0.1  or  ssh://core-sw1")));
            if !e.focused {
                r.request_focus();
                e.focused = true;
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                save = true;
            }
            if !ips.is_empty() || host.is_some() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(&*crate::locale::t("Quick picks:"));
                    for ip in &ips {
                        if ui.small_button(format!("https://{ip}")).clicked() {
                            e.text = format!("https://{ip}");
                        }
                        if ui.small_button(format!("ssh://{ip}")).clicked() {
                            e.text = format!("ssh://{ip}");
                        }
                    }
                    if let Some(h) = &host
                        && ui.small_button(format!("ssh://{h}")).clicked() {
                            e.text = format!("ssh://{h}");
                        }
                });
            }
            if !e.error.is_empty() {
                ui.label(egui::RichText::new(&e.error).color(Color32::from_rgb(0xC6, 0x28, 0x28)).size(11.0));
            }
            ui.horizontal(|ui| {
                if ui.add(crate::app::primary_button(&*crate::locale::t("Save link"))).clicked() {
                    save = true;
                }
                if ui.button(&*crate::locale::t("Remove link")).clicked() {
                    remove = true;
                }
            });
        });
        if save {
            if e.adding {
                match self.add_more_link(e.shape, e.text.clone()) {
                    Ok(()) => {
                        self.status = "Added another link".into();
                        self.url_edit = None;
                    }
                    Err(msg) => {
                        e.error = msg;
                        self.url_edit = Some(e);
                    }
                }
                return;
            }
            match normalize_url(&e.text) {
                Ok(url) => {
                    self.set_link_url(e.shape, Some(url.clone()));
                    self.status = format!("Linked to {url}");
                    self.url_edit = None;
                }
                Err(msg) => {
                    e.error = msg;
                    self.url_edit = Some(e);
                }
            }
        } else if remove {
            self.set_link_url(e.shape, None);
            self.url_edit = None;
            self.status = "Removed the link".into();
        } else if !open {
            self.url_edit = None;
        } else {
            self.url_edit = Some(e);
        }
    }

    pub fn page_index(&self, name: &str) -> Option<usize> {
        self.doc.pages.iter().position(|p| p.name == name)
    }

    /// Open the page a shape links to.
    pub fn go_to_page_of(&mut self, shape: u64) -> bool {
        let Some(name) = self.cur().shape(shape).and_then(|s| s.page_link.clone()) else { return false };
        match self.page_index(&name) {
            Some(i) => {
                self.switch_page(i);
                self.status = format!("Opened the page {name} \u{2014} use its Back button to return");
                true
            }
            None => {
                self.status = format!("The page {name} no longer exists");
                false
            }
        }
    }

    /// Make sure `target` has a button that leads back to the page `from`.
    pub(crate) fn ensure_back_link(&mut self, target: usize, from: usize) {
        let from_name = self.doc.pages[from].name.clone();
        if self.doc.pages[target].shapes.iter().any(|s| s.page_link.as_deref() == Some(from_name.as_str())) {
            return;
        }
        let id = self.doc.alloc_id();
        let mut back = Shape::new(id, ShapeKind::RoundedRect, pos2(140.0, 40.0));
        back.size = vec2(220.0, 34.0);
        back.text = format!("\u{2190} Back to {from_name}");
        back.style.fill = Color32::from_rgb(0xE3, 0xEE, 0xFB);
        back.style.line = Color32::from_rgb(0x2B, 0x7C, 0xE0);
        back.style.text_color = Color32::from_rgb(0x1B, 0x4F, 0x9C);
        back.style.bold = true;
        back.page_link = Some(from_name);
        // Somewhere free in the top-left corner.
        let page = &mut self.doc.pages[target];
        for k in 0..12 {
            back.center = pos2(140.0, 40.0 + k as f32 * 46.0);
            if !page.shapes.iter().any(|s| s.bounds().intersects(back.bounds().expand(6.0))) {
                break;
            }
        }
        page.shapes.push(back);
    }

    /// Link a shape to an existing page (and give that page a way back).
    pub fn link_shape_to_page(&mut self, id: u64, target: usize) {
        if target >= self.doc.pages.len() || target == self.page {
            return;
        }
        self.checkpoint();
        let name = self.doc.pages[target].name.clone();
        if let Some(s) = self.cur_mut().shape_mut(id) {
            s.page_link = Some(name.clone());
        }
        let here = self.page;
        self.ensure_back_link(target, here);
        self.status = format!("Linked to the page {name} \u{2014} click the arrow on the shape, or double-click it, to open it");
    }

    /// A new, empty page for everything below this shape, linked both ways.
    pub fn new_page_for_shape(&mut self, id: u64) {
        let Some(s) = self.cur().shape(id) else { return };
        let base = s.data.iter().find(|d| d.label == "Hostname" && !d.value.trim().is_empty()).map(|d| d.value.trim().to_string()).or_else(|| Some(s.text.lines().next().unwrap_or("").trim().to_string()).filter(|t| !t.is_empty())).unwrap_or_else(|| "Detail".to_string());
        let mut name = base.clone();
        let mut k = 2;
        while self.doc.pages.iter().any(|p| p.name == name) {
            name = format!("{base} {k}");
            k += 1;
        }
        self.checkpoint();
        let mut page = Page::new(name.clone());
        let cur = self.cur();
        page.paper = cur.paper;
        page.landscape = cur.landscape;
        page.custom_size = cur.custom_size;
        self.doc.pages.push(page);
        let target = self.doc.pages.len() - 1;
        let here = self.page;
        if let Some(s) = self.doc.pages[here].shape_mut(id) {
            s.page_link = Some(name.clone());
        }
        self.ensure_back_link(target, here);
        self.switch_page(target);
        self.status = format!("Made the page {name} \u{2014} build what's below it here; the Back button returns");
    }

    pub fn remove_page_link(&mut self, id: u64) {
        if self.cur().shape(id).is_some_and(|s| s.page_link.is_some()) {
            self.checkpoint();
            if let Some(s) = self.cur_mut().shape_mut(id) {
                s.page_link = None;
            }
            self.status = "Removed the page link".into();
        }
    }

    /// A page name nobody else uses: the wanted one, or "name (2)", "name (3)"... Page links go by name, so two pages
    /// must never share one. `except` is the page being renamed (it may keep its own name).
    pub fn unique_page_name(&self, wanted: &str, except: Option<usize>) -> String {
        let base = wanted.trim();
        let base = if base.is_empty() { "Page" } else { base };
        let taken = |n: &str| self.doc.pages.iter().enumerate().any(|(i, p)| Some(i) != except && p.name == n);
        let mut name = base.to_string();
        let mut k = 2;
        while taken(&name) {
            name = format!("{base} ({k})");
            k += 1;
        }
        name
    }

    /// Copy a page next to the original, under a new name. A copy of a generated view is an ordinary page: it is not
    /// replaced when the view is generated again.
    pub fn duplicate_page(&mut self, idx: usize) {
        if idx >= self.doc.pages.len() {
            return;
        }
        self.checkpoint();
        let mut p = self.doc.pages[idx].clone();
        p.name = self.unique_page_name(&format!("{} (2)", p.name), None);
        p.generated = None;
        self.doc.pages.insert(idx + 1, p);
        self.page = idx + 1;
        self.selection.clear();
    }

    /// Rename a page; links that lead to it follow, and so do the views that were made from it. A name already used
    /// by another page gets a number added. Returns the name the page ended up with.
    pub fn rename_page(&mut self, idx: usize, new_name: &str) -> String {
        let old = self.doc.pages[idx].name.clone();
        let new_name = &self.unique_page_name(new_name, Some(idx));
        if old == *new_name {
            return old;
        }
        self.doc.pages[idx].name = new_name.clone();
        for p in &mut self.doc.pages {
            if let Some(g) = p.generated.as_mut().filter(|g| g.source == old) {
                g.source = new_name.clone();
            }
            if p.background_page.as_deref() == Some(old.as_str()) {
                p.background_page = Some(new_name.clone());
            }
            for s in &mut p.shapes {
                if s.page_link.as_deref() == Some(old.as_str()) {
                    s.page_link = Some(new_name.clone());
                    // A back button is named after the page it leads to.
                    if s.text.starts_with("\u{2190} Back to ") {
                        s.text = format!("\u{2190} Back to {new_name}");
                    }
                }
            }
        }
        new_name.clone()
    }

    /// A page was deleted: links to it are dropped.
    pub fn forget_page_links(&mut self, name: &str) {
        for p in &mut self.doc.pages {
            if p.background_page.as_deref() == Some(name) {
                p.background_page = None;
            }
            for s in &mut p.shapes {
                if s.page_link.as_deref() == Some(name) {
                    s.page_link = None;
                }
            }
        }
    }
}

#[cfg(test)]
mod more_links_tests {
    use super::*;

    fn app_with_linked_shape() -> (crate::app::App, u64) {
        let mut a = crate::app::App::with_ctx(&eframe::egui::Context::default(), None, Vec::new(), false);
        a.doc = Document::blank();
        let id = a.doc.alloc_id();
        let mut s = Shape::new(id, ShapeKind::Rectangle, eframe::egui::pos2(200.0, 200.0));
        s.link_url = Some("https://10.0.0.1".into());
        a.cur_mut().shapes.push(s);
        (a, id)
    }

    #[test]
    fn a_shape_can_have_several_links_each_checked_and_they_survive_a_visio_file() {
        let (mut a, id) = app_with_linked_shape();
        assert!(a.add_more_link(id, "ssh://core-sw1".into()).is_ok());
        assert!(a.add_more_link(id, "https://wiki.example.com/core".into()).is_ok());
        // Repeats, bad addresses and too many are refused with a reason.
        assert!(a.add_more_link(id, "https://10.0.0.1".into()).unwrap_err().contains("already"));
        assert!(a.add_more_link(id, "ssh://core-sw1".into()).unwrap_err().contains("already"));
        assert!(a.add_more_link(id, "javascript:alert(1)".into()).is_err());
        for i in 0..MAX_MORE_LINKS {
            let _ = a.add_more_link(id, format!("https://host{i}.example.com"));
        }
        assert_eq!(a.cur().shape(id).unwrap().more_links.len(), MAX_MORE_LINKS);
        assert!(a.add_more_link(id, "https://one-too-many.example.com".into()).unwrap_err().contains("at most"));
        // Opening one uses the same path (here only noted); a link typed in this session opens without asking.
        assert!(a.open_more_link(id, 0));
        assert_eq!(a.launched_links.last().map(String::as_str), Some("ssh://core-sw1"));
        a.remove_more_link(id, 0);
        assert!(!a.cur().shape(id).unwrap().more_links.contains(&"ssh://core-sw1".to_string()));
        // Saved in a Visio file as extra Hyperlink rows, and read back in order.
        let path = std::env::temp_dir().join("ds_more_links.vsdx");
        crate::vsdx_write::write(&a.doc, &path).unwrap();
        assert_eq!(crate::vsdx_check::validate(&path), Vec::<String>::new());
        let back = crate::vsdx_read::read(&path).unwrap().doc;
        let s = &back.pages[0].shapes[0];
        assert_eq!(s.link_url.as_deref(), Some("https://10.0.0.1"));
        assert_eq!(s.more_links, a.cur().shape(id).unwrap().more_links);
        // A file that carries a bad further link loses just that link when it is loaded.
        let mut doc = a.doc.clone();
        doc.pages[0].shapes[0].more_links.push("javascript:alert(1)".into());
        assert_eq!(sanitize_links(&mut doc), 1);
        assert!(doc.pages[0].shapes[0].more_links.iter().all(|u| allowed_url(u)));
    }
}

#[cfg(test)]
mod scheme_tests {
    use super::*;

    /// The complete list of what a link may be, written out so a change to it has to change this test too.
    #[test]
    fn allowed_schemes_are_exactly_these() {
        for ok in ["http://host.example", "https://host.example/a?b=1", "ssh://user@10.0.0.1:2222", "sftp://host.example/dir", "mailto:ops@example.com", "HTTPS://HOST.EXAMPLE"] {
            assert!(allowed_url(ok), "{ok} should be allowed");
        }
        for refused in [
            "telnet://10.0.0.1", "file:///etc/passwd", "ftp://host.example", "ftps://host.example", "smb://host/share", "afp://host/share", "vnc://host", "x-man-page://ls", "tel:+15555550100",
            "sms:+15555550100", "javascript:alert(1)", "data:text/html,<script>alert(1)</script>", "vbscript:x", "about:blank", "ws://host", "wss://host", "ldap://host", "rdp://host",
            "//host.example", "host.example", "https:/host.example", "https://", "ssh://", "mailto:", "mailto:-oProxyCommand=x", "https://user:pw@host.example", "ssh://-oProxyCommand=id",
            "https://host .example", "https://host\n.example",
        ] {
            assert!(!allowed_url(refused), "{refused} should be refused");
        }
        // What is typed as a bare name becomes https; the window's hint text names only schemes the checker allows.
        assert_eq!(normalize_url("switch1.lan").unwrap(), "https://switch1.lan");
        assert!(normalize_url("telnet://switch1.lan").is_err());
        let source = include_str!("pagelinks.rs");
        assert!(source.contains("Use https://, http://, ssh://, sftp:// or mailto:"), "the hint names the allowed schemes");
        let old_hint = ["Use https://, ssh://, ", "telnet:// or"].concat();
        assert!(!source.contains(&old_hint), "and no longer offers telnet");
    }
}

#[cfg(test)]
mod paper_tests {
    use super::*;

    /// Three pages: Top (page 1) holds a box that opens Oslo (page 2); Oslo has the way back; Backdrop is a background page with no number.
    fn linked() -> (Document, Vec<Option<usize>>) {
        let mut app = App::with_ctx(&egui::Context::default(), None, vec![], false);
        app.doc.pages[0].name = "Top".into();
        app.doc.pages.push(Page::new("Oslo".into()));
        app.doc.pages.push(Page::new("Backdrop".into()));
        app.doc.pages[2].is_background = true;
        let id = app.doc.alloc_id();
        let mut b = Shape::new(id, ShapeKind::RoundedRect, pos2(200.0, 100.0));
        b.text = "To: Oslo".into();
        b.style.bold = true;
        b.style.fill = BUTTON_FILL;
        b.page_link = Some("Oslo".into());
        app.doc.pages[0].shapes.push(b);
        // An ordinary shape that happens to open a page is content, never a button.
        let id = app.doc.alloc_id();
        let mut sw = Shape::new(id, ShapeKind::Rectangle, pos2(400.0, 100.0));
        sw.text = "Core switch".into();
        sw.page_link = Some("Oslo".into());
        app.doc.pages[0].shapes.push(sw);
        app.ensure_back_link(1, 0);
        (app.doc.clone(), vec![Some(1), Some(2), None])
    }

    fn texts(doc: &Document, page: usize) -> Vec<String> {
        doc.pages[page].shapes.iter().map(|s| s.text.clone()).collect()
    }

    #[test]
    fn link_buttons_are_found_and_ordinary_linked_shapes_are_not() {
        let (doc, _) = linked();
        assert!(has_link_buttons(&doc));
        assert!(doc.pages[0].shapes.iter().filter(|s| is_forward_button(s)).count() == 1, "only the box the program made");
        assert!(doc.pages[1].shapes.iter().any(is_back_button));
        let mut plain = doc.clone();
        for p in &mut plain.pages {
            p.shapes.retain(|s| !is_back_button(s) && !is_forward_button(s));
        }
        assert!(!has_link_buttons(&plain), "a drawing with only linked shapes shows no choice");
    }

    #[test]
    fn on_paper_the_buttons_say_which_page_to_turn_to_and_no_arrow_is_left() {
        let (mut doc, numbers) = linked();
        paper_links(&mut doc, &numbers, true);
        assert!(texts(&doc, 0).contains(&"To: Oslo\nGo to page 2".to_string()));
        assert!(texts(&doc, 0).contains(&"Core switch".to_string()), "ordinary shapes keep their text");
        assert_eq!(texts(&doc, 1), vec!["Back to Top (page 1)".to_string()]);
        assert!(doc.pages.iter().all(|p| p.shapes.iter().all(|s| !s.text.contains('\u{2190}'))));
    }

    #[test]
    fn a_target_without_a_page_number_gets_no_number() {
        let (mut doc, mut numbers) = linked();
        numbers[0] = None;
        paper_links(&mut doc, &numbers, true);
        assert_eq!(texts(&doc, 1), vec!["Back to Top".to_string()]);
    }

    #[test]
    fn turned_off_the_back_buttons_go_and_the_boxes_keep_only_their_label() {
        let (mut doc, numbers) = linked();
        paper_links(&mut doc, &numbers, false);
        assert!(texts(&doc, 1).is_empty(), "the back button is left out");
        assert!(texts(&doc, 0).contains(&"To: Oslo".to_string()), "the box stays, without the page line");
    }

    #[test]
    fn the_print_window_shows_the_choice_only_when_the_drawing_has_link_buttons() {
        let mut h = crate::tests::ui::Harness::new();
        h.frame();
        h.app.print();
        h.frame();
        assert!(h.find_text("Show the link buttons with page numbers").is_none());
        let (doc, _) = linked();
        h.app.doc = doc;
        h.frame();
        h.frame();
        assert!(h.find_text("Show the link buttons with page numbers").is_some());
        // Printing and exporting a PDF use the choice.
        h.app.print_setup.links = false;
        assert!(h.app.output_doc_foreground_for_paper().pages[1].shapes.is_empty());
        h.app.print_setup.links = true;
        let out = h.app.output_doc_foreground_for_paper();
        assert_eq!(out.pages.len(), 2, "the background page is not a page of its own");
        assert_eq!(out.pages[1].shapes[0].text, "Back to Top (page 1)");
    }
}
