// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Application state, top-level window layout and screenshot handling.

use crate::model::*;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2, pos2, vec2};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// The version of the app (from Cargo.toml; the installer uses the same number).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const ACCENT: Color32 = Color32::from_rgb(0x2F, 0x55, 0x9E);
pub const ACCENT_DARK: Color32 = Color32::from_rgb(0x24, 0x44, 0x80);
pub const ACCENT_LIGHT: Color32 = Color32::from_rgb(0xDC, 0xE6, 0xF5);

pub use crate::appearance::*;
pub const SELECT: Color32 = Color32::from_rgb(0x2B, 0x7C, 0xE0);

/// The blue main-action button: white text on the app's blue. Use it for the one or two buttons in a window that do the job.
pub fn primary_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text).color(Color32::WHITE).strong()).fill(ACCENT)
}

// Symbols used in the UI, written as escapes.
pub const SYM_SAVE: &str = "\u{1F4BE}";
pub const SYM_UNDO: &str = "\u{27F2}";
pub const SYM_REDO: &str = "\u{27F3}";
pub const SYM_CLOSE: &str = "\u{D7}";
pub const SYM_SEARCH: &str = "\u{1F50D}";
pub const SYM_OPEN: &str = "\u{23F7}";
pub const SYM_SHUT: &str = "\u{23F5}";
pub const SYM_LEFT: &str = "\u{2039}";
pub const SYM_RIGHT: &str = "\u{203A}";
pub const SYM_FIT: &str = "Fit";
pub const SYM_MINUS: &str = "\u{2212}";
pub const SYM_CMD: &str = "\u{2318}";
pub const SYM_SHIFT: &str = "\u{21E7}";
pub const SYM_DEG: &str = "\u{B0}";
pub const SYM_DOT: &str = "\u{2022}";
pub const SYM_DASH: &str = "\u{2014}";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sel {
    Shape(u64),
    Conn(u64),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Pointer,
    Connector,
    Text,
    /// Draw the shape chosen in the Shapes drop-down (`App::draw_kind`) by dragging it out on the page.
    Shape,
    Line,
    /// Draw a line by hand.
    Freehand,
    /// A quarter of an ellipse between two dragged corners.
    Arc,
    /// A smooth curve through clicked points.
    Curve,
    /// A wall for a floor plan, dragged from one end to the other.
    Wall,
    Pan,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    File,
    Home,
    Insert,
    Design,
    View,
    Review,
    /// Everything that reads the drawing as a network: builders from pasted output, checks, planner, views, link styles, network reports.
    Network,
    /// The server and infrastructure side: read a host, compare with an inventory, dependencies, capacity.
    Servers,
    Data,
}

pub struct Stencil {
    pub name: &'static str,
    pub kinds: Vec<ShapeKind>,
    /// A category filled from a built-in stencil of the same kind of thing (the Labeling boxes) instead of plain shapes.
    pub from_stencil: Option<&'static str>,
}

/// The categories open when the app starts.
pub const OPEN_AT_START: [&str; 1] = ["Labeling"];

/// The built-in categories, in alphabetical order.
pub fn stencils() -> Vec<Stencil> {
    use ShapeKind::*;
    let cat = |name: &'static str, kinds: Vec<ShapeKind>| Stencil { name, kinds, from_stencil: None };
    let mut v = vec![
        cat("Basic Shapes", vec![
            Rectangle, RoundedRect, Square, Ellipse, Circle, Triangle, RightTriangle, Diamond,
            Pentagon, Hexagon, Octagon, Star, Cross, Parallelogram, Trapezoid, Cloud,
        ]),
        cat("Basic Flowchart", vec![
            Process, Decision, Terminator, Data, Document, MultiDocument, PredefinedProcess,
            ManualInput, Preparation, Database, OnPageRef, OffPageRef, Delay, Display,
        ]),
        cat("Arrow Shapes", vec![ArrowRight, ArrowLeft, ArrowUp, ArrowDown, ArrowLeftRight, Chevron, Pentagon5Arrow]),
        cat("Cross-Functional Flowchart", vec![Swimlane, Process, Decision, Terminator, Document, Data]),
        cat("Org Chart & People", vec![Position, Person]),
        cat("Network", vec![Switch, Router, Server, Monitor, Firewall, Cloud, Database]),
        cat("Callouts & Containers", vec![Container, Note, Callout, Text]),
        Stencil { name: "Generic", kinds: vec![], from_stencil: Some("Generic icons") },
        Stencil { name: "Labeling", kinds: vec![], from_stencil: Some("Labeling") },
        Stencil { name: "Office & Floor Plan", kinds: vec![], from_stencil: Some("Office & Floor Plan") },
        Stencil { name: "Data Center", kinds: vec![], from_stencil: Some("Data Center") },
        Stencil { name: "WAN", kinds: vec![], from_stencil: Some("WAN") },
        Stencil { name: "Voice & Video", kinds: vec![], from_stencil: Some("Voice & Video") },
        Stencil { name: "Project & Timeline", kinds: vec![], from_stencil: Some("Project & Timeline") },
        Stencil { name: "Wireless & IoT", kinds: vec![], from_stencil: Some("Wireless & IoT") },
        Stencil { name: "Security Tools", kinds: vec![], from_stencil: Some("Security Tools") },
        Stencil { name: "Cabling & Telecom", kinds: vec![], from_stencil: Some("Cabling & Telecom") },
        Stencil { name: "Cloud Services", kinds: vec![], from_stencil: Some("Cloud Services") },
        Stencil { name: "Power & Facilities", kinds: vec![], from_stencil: Some("Power & Facilities") },
    ];
    v.sort_by_key(|s| s.name.to_lowercase());
    v
}

pub struct Theme {
    pub name: &'static str,
    pub fill: Color32,
    pub line: Color32,
    pub text: Color32,
}

pub fn themes() -> Vec<Theme> {
    let c = Color32::from_rgb;
    let w = Color32::WHITE;
    vec![
        Theme { name: "Office", fill: c(0x5B, 0x9B, 0xD5), line: c(0x41, 0x71, 0x9C), text: w },
        Theme { name: "Sunrise", fill: c(0xED, 0x7D, 0x31), line: c(0xAE, 0x5A, 0x21), text: w },
        Theme { name: "Meadow", fill: c(0x70, 0xAD, 0x47), line: c(0x50, 0x7E, 0x32), text: w },
        Theme { name: "Violet", fill: c(0x7E, 0x5B, 0xB5), line: c(0x5A, 0x3E, 0x88), text: w },
        Theme { name: "Slate", fill: c(0x59, 0x67, 0x7A), line: c(0x3B, 0x45, 0x52), text: w },
        Theme { name: "Paper", fill: w, line: c(0x40, 0x40, 0x40), text: c(0x20, 0x20, 0x20) },
        Theme { name: "Mint", fill: c(0xD5, 0xF0, 0xE3), line: c(0x2E, 0x8B, 0x6A), text: c(0x1D, 0x4D, 0x3C) },
        Theme { name: "Berry", fill: c(0xC0, 0x39, 0x5D), line: c(0x8A, 0x22, 0x40), text: w },
    ]
}

#[allow(clippy::large_enum_variant)] // only one drag exists at a time, so the biggest variant costs nothing extra
pub enum Drag {
    None,
    Move {
        start: Pos2,
        orig: Vec<(u64, Pos2)>,
        conn_orig: Vec<(u64, End, End)>,
        /// Bends of lines that travel with the shapes being moved.
        wp_orig: Vec<(u64, Vec<Pos2>)>,
        moved: bool,
        primary: u64,
        /// Option was held when the drag began: at the first movement the selection is copied and the copies are what moves.
        copy: bool,
    },
    Resize {
        id: u64,
        handle: usize,
        orig: Shape,
        /// The other lanes, when a swimlane is being resized: they follow its moved edges (see `lanes.rs`).
        lanes: Vec<(u64, Rect)>,
    },
    /// Several selected shapes scaled (a handle number) or turned (None) as one block; `origin` is how they and their lines were when the drag began.
    Block {
        handle: Option<usize>,
        area: Rect,
        start: Pos2,
        origin: crate::blockselect::BlockStart,
    },
    /// A box being dragged out to zoom into (View > Zoom to Area).
    ZoomBox {
        start: Pos2,
    },
    /// The label of a line being slid along it.
    Label {
        id: u64,
    },
    /// The port name at one end of a line (`start`: the first end) being slid along the line.
    PortLabel {
        id: u64,
        start: bool,
    },
    /// A guide line pulled out of a ruler (or grabbed on the page), by its place in the page's list.
    Guide {
        idx: usize,
    },
    /// The yellow handle that sets a shape's own shape (corner size, slant, point depth...).
    Adjust {
        id: u64,
    },
    Rotate {
        id: u64,
    },
    Marquee {
        start: Pos2,
    },
    NewConnector {
        from: End,
        start: Pos2,
        /// Bends added with Space while dragging.
        bends: Vec<Pos2>,
        /// Started on a hover (AutoConnect) arrow: with Shift held, letting go on open page drops a connected copy of the shape there.
        auto: bool,
    },
    /// Dragging a bend or a stretch of a line.
    Reshape {
        lead: u64,
        handle: crate::reshape::Handle,
        orig: Vec<Pos2>,
        start: Pos2,
    },
    ConnEnd {
        id: u64,
        end_is_to: bool,
    },
    Draw {
        kind: Option<ShapeKind>,
        start: Pos2,
    },
    /// A freehand stroke being drawn.
    Freehand {
        points: Vec<Pos2>,
    },
    /// An arc being dragged out from a corner.
    Arc {
        start: Pos2,
    },
    /// A wall being dragged out.
    Wall {
        start: Pos2,
    },
    /// One of a shape's own connection points being moved (`idx` counts the four sides first).
    MovePoint {
        id: u64,
        idx: usize,
    },
    /// A corner of an outline being moved in Edit Points.
    Vertex {
        id: u64,
        path: usize,
        idx: usize,
    },
}

pub struct Shot {
    pub path: PathBuf,
    pub crop: Option<Rect>,
    pub result: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,
    pub requested: bool,
    pub exit_after: bool,
}

pub struct App {
    pub doc: Document,
    pub page: usize,
    pub undo: Vec<(Document, usize)>,
    pub redo: Vec<(Document, usize)>,
    /// How many undo steps there were when the drawing was last saved or opened (None: that state can no longer be reached by undo).
    pub saved_depth: Option<usize>,
    /// The drawing as it was when last saved or opened, kept once it is first changed (or when saved), so undoing or redoing back to exactly that state clears the
    /// unsaved-changes dot. None: not kept yet (nothing has changed since opening) or not known (a recovered drawing).
    pub saved_doc: Option<Document>,
    /// The outline whose corners are being edited (Home > Operations > Edit Points).
    pub edit_pts: Option<crate::editpoints::EditPoints>,
    pub selection: Vec<Sel>,
    pub tool: Tool,
    /// The shape the Shapes tool draws: the last one picked in the Home > Shapes drop-down.
    pub draw_kind: ShapeKind,
    pub zoom: f32,
    pub pan: Vec2,
    pub need_fit: bool,
    /// The next fit fills the window's width with the page (and starts at its top) instead of showing the whole page.
    pub fit_width: bool,
    pub drag: Drag,
    pub editing: Option<Sel>,
    pub edit_text: String,
    pub edit_focus: bool,
    pub tab: Tab,
    pub show_grid: bool,
    /// Draw where the printed sheets end on the page (View > Page Breaks), using the Print window's paper and size settings.
    pub show_page_breaks: bool,
    pub show_rulers: bool,
    /// Resting the pointer on a shape that has shape data shows its fields in a small tip.
    pub hover_tips: bool,
    pub show_shapes: bool,
    pub show_format: bool,
    pub snap: bool,
    pub show_guides: bool,
    /// The question about which switch of a stack each extra link of a port channel should use (see `portchannel`).
    pub bundle_ask: Option<crate::portchannel::BundleAsk>,
    /// Making a port channel also draws an oval round the lines (the choice in the Connector menu).
    pub bundle_ring: bool,
    /// Whether the Mac opens Visio drawings with this app (File > Open With), and when that was last asked (seconds), so it is not asked every frame.
    pub visio_default: (crate::macwin::DefaultApp, f64),
    /// The colour last copied from a colour swatch (right-click > Copy color), ready to paste onto another.
    pub color_clip: Option<egui::Color32>,
    /// The run of look changes (a colour dragged through the picker, a number dragged) in progress: when it last changed, on what, and the undo count it left.
    pub style_run: Option<(f64, Vec<Sel>, u64)>,
    /// The undo serial last looked at for the unsaved-changes dot, and when (seconds) the drawing is next compared with the saved copy.
    pub mark_seen: u64,
    /// Questions the network checks ask about a device drawn on two pages with an IP address on only one (see `netcheck::IpOffer`), (a "no" is kept in `Document::apart`).
    pub ip_offers: Vec<crate::netcheck::IpOffer>,
    pub mark_due: Option<f64>,
    /// Changes made without an undo step (a title block edit, a checkbox): counted so each one gets looked at (see `mark_changed`).
    pub loose_changes: u64,
    /// ⌘ is held during a drag: move freely, with no snapping to the grid, to other shapes or to a joined port.
    pub free_move: bool,
    /// Zoom to Area was chosen: the next drag on the page draws the box to zoom into.
    pub zoom_area_armed: bool,
    /// A line role the connector tool gives every new line (the Depends On pen); cleared by Esc or by leaving the connector tool.
    pub draw_role: Option<crate::lineroles::Role>,
    pub stencil_search: String,
    pub stencils: Vec<Stencil>,
    pub stencil_open: Vec<bool>,
    pub clipboard: (Vec<Shape>, Vec<Connector>),
    pub paste_count: u32,
    pub file: Option<PathBuf>,
    pub dirty: bool,
    pub status: String,
    pub shot: Option<Shot>,
    pub auto_shot: Option<PathBuf>,
    /// When the app started (screenshot mode takes its picture after 120 frames or a few seconds).
    pub started: std::time::Instant,
    pub frame: u64,
    pub default_routing: Routing,
    pub renaming_page: Option<usize>,
    pub rename_text: String,
    /// The page-name box has been given the keyboard already (asked once, when the rename starts; asking every frame would stop it ever losing the keyboard, which is how the name is accepted).
    pub rename_focused: bool,
    pub guides: Vec<(bool, f32)>,
    /// Equal gaps marked while dragging (start, end of each gap).
    pub gap_marks: Vec<(Pos2, Pos2)>,
    pub canvas_rect: Rect,
    pub hide_chrome_for_export: bool,
    /// PNG export size: 1.0 is screen resolution (96 dpi).
    pub png_scale: f32,
    /// Store the whole drawing inside exported PNG pictures so they reopen as editable drawings (off unless chosen: the picture then carries every detail).
    pub png_embed: bool,
    pub theme_all_pages: bool,
    pub scale_open: bool,
    pub scale_draft: crate::scale::DrawingScale,
    pub scale_all_pages: bool,
    pub print_setup: crate::printing::PrintSetup,
    pub print_ui: Option<crate::printing::PrintUi>,
    pub hf_draft: Option<crate::fields::HeaderFooter>,
    /// The header and footer window's simple choices, and whether it shows the advanced editor instead.
    pub hf_simple: crate::fields::SimpleHf,
    pub hf_advanced: bool,
    /// Where saved versions of drawings are kept.
    pub history_root: std::path::PathBuf,
    /// The Open Recent list (File > Open Recent).
    pub recent: crate::recent::Recent,
    pub history: Option<crate::history::HistoryUi>,
    /// Format Painter: the look being carried to the next shape or line.
    pub brush: Option<crate::shapetools::Brush>,
    /// Points clicked so far for the curve being drawn.
    pub curve_pts: Vec<Pos2>,
    pub pivot: crate::pivot::PivotState,
    pub wizard: crate::wizards::WizardState,
    pub validate: crate::validate::ValidateState,
    pub compare: crate::compare::CompareState,
    pub netcheck: crate::netcheck::NetCheckState,
    /// Waiting for the person to click the devices a Trace Path or Failure Test needs.
    pub net_pick: Option<crate::netcheck::Pick>,
    /// The window that adds a pasted routing table or VLAN table to a device.
    pub paste: crate::routetable::PasteWin,
    /// The window that reads show interfaces status and sets link speeds from it.
    pub ifstatus: crate::ifstatus::IfStatusWin,
    /// Compare Tabs: which tab is the planned, as-built and actual drawing.
    pub delta: crate::deltatabs::DeltaState,
    /// How Trace Path chooses its path, and whether the other paths are shown beside the main one.
    pub net_logic: crate::netcheck::Logic,
    pub net_show_alts: bool,
    /// The VLAN number typed in the trace window (empty: any).
    pub net_trace_vlan: String,
    /// Uplink Load flags a device when its links below carry more than this many times what its uplinks do.
    pub net_oversub_limit: f64,
    /// Uplink Load also counts the access ports no drawn line uses.
    pub net_count_ports: bool,
    /// How tall the ribbon's buttons were last frame (a test keeps every tab inside the ribbon's card).
    pub ribbon_content_h: f32,
    /// How wide the buttons of the ribbon tab on screen are, and how much room the ribbon has (when the first is more, the ribbon scrolls sideways).
    pub ribbon_content_w: f32,
    pub ribbon_room_w: f32,
    /// How far the ribbon is scrolled sideways (only when its buttons are wider than the window).
    pub ribbon_scroll: f32,
    pub plan: crate::netplan::PlanState,
    pub res: crate::resilience::ResState,
    /// Presentation mode: full screen, one page at a time, nothing editable.
    pub presenting: bool,
    pub help_tab: Option<crate::help::HelpTab>,
    pub text_diagram: crate::textdiagram::TextDiagramState,
    /// The (year, month) the Calendar template is made for; None means this month.
    pub calendar_month: Option<(i64, i64)>,
    pub macros: crate::macros::MacroState,
    pub sheet: crate::shapesheet::SheetState,
    pub sheet_undo_for: Option<u64>,
    pub sheet_undo_at: std::time::Instant,
    /// Rich text being edited: the styles of `edit_text`'s characters, and the text they were last lined up with.
    pub edit_rich: Vec<CharStyle>,
    pub edit_rich_text: String,
    /// The selected characters of the label being edited, as last seen (kept while a toolbar button has the focus).
    pub edit_sel: Option<(usize, usize)>,
    pub access: Option<Vec<crate::access::Finding>>,
    /// A web/SSH address being typed for a shape.
    pub url_edit: Option<crate::pagelinks::UrlEdit>,
    pub subnet_edit: Option<crate::ipcheck::SubnetEdit>,
    /// The "set a data field on all selected shapes" window.
    pub multi_field: Option<crate::multifield::MultiField>,
    /// What the app may keep on this Mac (crash recovery, Version History) and the window that sets it.
    pub privacy: crate::privacy::Privacy,
    /// Links typed in this session (they open without asking) and the one waiting to be confirmed.
    pub trusted_links: std::collections::HashSet<String>,
    pub link_confirm: Option<crate::pagelinks::LinkConfirm>,
    /// When each drawing file was last seen on disk by this program (opened or saved), and a file waiting for the person to say whether to replace changes made by another program.
    pub disk_stamps: std::collections::HashMap<std::path::PathBuf, std::time::SystemTime>,
    pub overwrite_confirm: Option<std::path::PathBuf>,
    /// What tests find was opened (tests never start another program).
    #[cfg(test)]
    pub launched_links: Vec<String>,
    pub privacy_open: bool,
    pub privacy_confirm: bool,
    /// The "add numbered ports" and "name this port" windows.
    pub ports_edit: Option<crate::connpoints::PortsEdit>,
    pub point_rename: Option<crate::connpoints::PointRename>,
    /// The question about which folder just-imported stencils should go in (see `importfolder`).
    pub import_folder_ask: Option<crate::importfolder::ImportFolderAsk>,
    /// What the last stencil import did, shown in a small window until it is closed (a line each for what was added, what was already built in, and what could not be read).
    pub import_notice: Vec<String>,
    /// The window asking for a stencil's new name (right-click a stencil > Rename stencil), and the renames being saved in the background.
    pub stencil_rename: Option<crate::stencilrename::StencilRename>,
    pub renames_pending: Vec<std::sync::mpsc::Receiver<crate::stencilrename::RenameDone>>,
    pub item_renames_pending: Vec<std::sync::mpsc::Receiver<crate::stencilrename::ItemRenameDone>>,
    /// A window close was asked for in full screen: it leaves full screen first, then closes.
    pub closing_after_fs: bool,
    /// The window was asked to close: drawings with unsaved changes are asked about one by one first.
    pub quitting: bool,
    pub templates_open: bool,
    /// What is typed in the template window's search box, and whether the box should take the keyboard when the window opens.
    pub template_search: String,
    pub template_focus_pending: bool,
    /// Where the template window was last drawn (a test keeps it on small screens).
    pub template_rect: egui::Rect,
    /// The Hidden folder in the Shapes panel is open.
    pub hidden_open: bool,
    /// Where the last right-click was, and the connection point of your own it was on, if any.
    pub context_at: Pos2,
    pub context_point: Option<(u64, usize)>,
    /// The Cmd-Q / Dock quit guard has been installed.
    pub quit_guard_on: bool,
    /// Unsaved drawings kept safe in case the app stops unexpectedly.
    pub recov: crate::recovery::RecoveryState,
    /// macOS has been told not to restore this window.
    pub restoration_off: bool,
    /// A shape data value (e.g. an IP address shown under a device) being edited in place.
    pub data_edit: Option<crate::pictureio::DataEdit>,
    /// Fingerprint of the picture last seen on the clipboard (so an old one isn't pasted twice).
    pub clip_image_seen: Option<u64>,
    /// The Mac clipboard's change counter when the app started: while it is unchanged, whatever is on the clipboard is older than this run and is not pasted.
    pub clip_count_at_launch: Option<isize>,
    /// The words the app itself last put on the clipboard when shapes were copied (so text copied elsewhere afterwards can be told apart).
    pub clip_text_ours: Option<String>,
    pub custom_stencils: Vec<crate::stencils::CustomStencil>,
    pub custom_open: Vec<bool>,
    /// User folders that group stencils in the Shapes panel.
    pub folders: crate::folders::Folders,
    /// Folder being renamed: (position, text typed so far, focus already given).
    pub folder_rename: Option<(usize, String, bool)>,
    pub textures: std::collections::HashMap<String, egui::TextureHandle>,
    pub failed_textures: std::collections::HashSet<String>,
    /// Parked drawings for the other tabs (the active slot is None; its drawing is in the fields above).
    pub tabs: Vec<Option<crate::tabs::DocTab>>,
    pub active_tab: usize,
    /// Name shown for a drawing that hasn't been saved yet.
    pub doc_name: String,
    pub untitled: u32,
    pub closing_tab: Option<usize>,
    pub feat: crate::findlayers::FeatureState,
    pub spell: crate::spell::SpellState,
    pub link: crate::datalink::LinkState,
    pub net: crate::netdocs::NetState,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, screenshot: Option<PathBuf>, open: Vec<PathBuf>) -> Self {
        let screenshot_run = screenshot.is_some();
        crate::fonts::install(&cc.egui_ctx);
        let mut app = Self::with_ctx(&cc.egui_ctx, screenshot, open, true);
        // Keep unsaved work safe, and offer what an earlier run left behind (not while taking pictures).
        if !screenshot_run {
            app.recov.dir = crate::recovery::default_dir();
            app.recov.session = format!("run{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0));
            if let Some(dir) = app.recov.dir.clone() {
                app.recov.found = crate::recovery::scan(&dir, &app.recov.session);
            }
            // Start-up housekeeping: old printing files go, and saved versions are held to their count and age limits.
            crate::privacy::clean_print_files();
            crate::history::prune_all(&app.history_root);
        }
        // A first run shows the welcome tour once (never in a test or a picture-taking run).
        if !cfg!(test) && !screenshot_run && !app.privacy.seen_tour {
            app.feat.tour_open = true;
        }
        // A picture-taking run is always light (or dark with --dark), whatever the Mac or the saved settings say, so pictures are comparable.
        if screenshot_run {
            app.privacy.follow_system = false;
            app.privacy.dark = false;
            app.privacy.language = crate::locale::Locale::default().code().to_string();
        }
        // The saved language and spelling (US English unless another was chosen).
        crate::locale::set_current(crate::locale::Locale::from_code(&app.privacy.language));
        // (--dark on the command line asked for it before the settings were read.)
        if !cfg!(test) && is_dark() {
            app.privacy.dark = true;
        }
        app
    }

    /// Build the app on an egui context (tests use this without a window).
    pub fn with_ctx(egui_ctx: &egui::Context, screenshot: Option<PathBuf>, open: Vec<PathBuf>, load_bundled: bool) -> Self {
        setup_style(egui_ctx);
        let stencils = stencils();
        let stencil_open: Vec<bool> = stencils.iter().map(|s| OPEN_AT_START.contains(&s.name)).collect();
        let mut app = App {
            doc: Document::sample(),
            page: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            saved_depth: Some(0),
            saved_doc: None,
            edit_pts: None,
            selection: Vec::new(),
            tool: Tool::Pointer,
            draw_kind: ShapeKind::Rectangle,
            zoom: 1.0,
            pan: Vec2::ZERO,
            need_fit: true,
            fit_width: false,
            drag: Drag::None,
            editing: None,
            edit_text: String::new(),
            edit_focus: false,
            tab: Tab::Home,
            show_grid: true,
            show_page_breaks: false,
            show_rulers: true,
            hover_tips: true,
            show_shapes: true,
            show_format: true,
            snap: true,
            show_guides: true,
            bundle_ask: None,
            bundle_ring: true,
            visio_default: (crate::macwin::DefaultApp::Unknown, f64::NEG_INFINITY),
            color_clip: None,
            style_run: None,
            mark_seen: 0,
            ip_offers: Vec::new(),
            mark_due: None,
            loose_changes: 0,
            free_move: false,
            zoom_area_armed: false,
            draw_role: None,
            stencil_search: String::new(),
            stencils,
            stencil_open,
            clipboard: (Vec::new(), Vec::new()),
            paste_count: 0,
            file: None,
            dirty: false,
            status: "Ready".into(),
            shot: None,
            auto_shot: screenshot,
            started: std::time::Instant::now(),
            frame: 0,
            default_routing: Routing::RightAngle,
            renaming_page: None,
            rename_text: String::new(),
            rename_focused: false,
            guides: Vec::new(),
            gap_marks: Vec::new(),
            canvas_rect: Rect::NOTHING,
            hide_chrome_for_export: false,
            png_scale: 2.0,
            png_embed: false,
            theme_all_pages: false,
            scale_open: false,
            scale_draft: crate::scale::DrawingScale { real_per_inch: 4.0, unit: crate::scale::LengthUnit::Feet },
            scale_all_pages: false,
            print_setup: Default::default(),
            print_ui: None,
            hf_draft: None,
            hf_simple: Default::default(),
            hf_advanced: false,
            history_root: crate::history::default_root(),
            recent: if cfg!(test) { Default::default() } else { crate::recent::Recent::load() },
            history: None,
            brush: None,
            curve_pts: Vec::new(),
            pivot: Default::default(),
            wizard: Default::default(),
            validate: Default::default(),
            compare: Default::default(),
            netcheck: Default::default(),
            net_pick: None,
            paste: Default::default(),
            ifstatus: Default::default(),
            delta: Default::default(),
            net_logic: Default::default(),
            net_show_alts: true,
            net_trace_vlan: String::new(),
            net_oversub_limit: 4.0,
            net_count_ports: false,
            ribbon_content_h: 0.0,
            ribbon_content_w: 0.0,
            ribbon_room_w: 0.0,
            ribbon_scroll: 0.0,
            plan: Default::default(),
            res: Default::default(),
            presenting: false,
            help_tab: None,
            text_diagram: Default::default(),
            calendar_month: None,
            macros: Default::default(),
            sheet: Default::default(),
            sheet_undo_for: None,
            sheet_undo_at: std::time::Instant::now(),
            edit_rich: Vec::new(),
            edit_rich_text: String::new(),
            edit_sel: None,
            access: None,
            url_edit: None,
            subnet_edit: None,
            multi_field: None,
            // (Tests never read or write the real settings.)
            privacy: if cfg!(test) { Default::default() } else { crate::privacy::Privacy::load() },
            privacy_open: false,
            trusted_links: Default::default(),
            link_confirm: None,
            disk_stamps: Default::default(),
            overwrite_confirm: None,
            #[cfg(test)]
            launched_links: Vec::new(),
            privacy_confirm: false,
            ports_edit: None,
            point_rename: None,
            import_folder_ask: None,
            import_notice: Vec::new(),
            stencil_rename: None,
            renames_pending: Vec::new(),
            item_renames_pending: Vec::new(),
            closing_after_fs: false,
            quitting: false,
            templates_open: false,
            template_search: String::new(),
            template_focus_pending: false,
            template_rect: egui::Rect::NOTHING,
            hidden_open: false,
            context_at: Pos2::ZERO,
            context_point: None,
            quit_guard_on: false,
            recov: Default::default(),
            restoration_off: false,
            data_edit: None,
            clip_image_seen: None,
            clip_count_at_launch: if cfg!(test) { None } else { crate::macwin::clipboard_change_count() },
            clip_text_ours: None,
            custom_stencils: Vec::new(),
            custom_open: Vec::new(),
            folders: crate::folders::Folders::load(),
            folder_rename: None,
            textures: Default::default(),
            failed_textures: Default::default(),
            tabs: vec![None],
            active_tab: 0,
            doc_name: "Drawing1".into(),
            untitled: 1,
            closing_tab: None,
            feat: crate::findlayers::FeatureState::new(),
            spell: Default::default(),
            link: Default::default(),
            net: Default::default(),
        };
        // Select one shape so the format panel shows something useful at start.
        if let Some(s) = app.doc.pages[0].shapes.get(2) {
            app.selection = vec![Sel::Shape(s.id)];
        }
        let (saved, unreadable) = crate::stencils::load_all_checked();
        app.custom_stencils = saved;
        // Development builds only (never tests, never the installed app): a development build keeps its own settings folder, so it also reads the
        // stencils of the installed app, to try vendor stencils without making an installer. Nothing is copied or written.
        #[cfg(all(debug_assertions, not(test)))]
        if let Some(home) = std::env::var_os("HOME") {
            let theirs = std::path::PathBuf::from(home).join("Library/Containers/io.github.rcchristensen.crosspatch/Data/Library/Application Support/Crosspatch/Stencils");
            for st in crate::stencils::load_folder_checked(&theirs).0 {
                if !app.custom_stencils.iter().any(|s| s.name == st.name) {
                    app.custom_stencils.push(st);
                }
            }
        }
        if !unreadable.is_empty() {
            app.status = format!("{} saved stencil file{} couldn't be read and {} left out: {}", unreadable.len(), if unreadable.len() == 1 { "" } else { "s" }, if unreadable.len() == 1 { "was" } else { "were" }, unreadable.join(", "));
        }
        app.custom_open = vec![false; app.custom_stencils.len()];
        if load_bundled {
            // The sets the app draws itself go first, ahead of your own; a saved copy of one of them under the same name is not listed twice (the saved file is left alone).
            let mut all = crate::stencils::built_in_sets();
            all.append(&mut app.custom_stencils);
            let keep = crate::stencils::not_built_in_twice(&all);
            let mut k = keep.iter();
            all.retain(|_| *k.next().unwrap_or(&true));
            app.custom_open = vec![false; all.len()];
            app.custom_stencils = all;
        }
        // Two switches for checking development builds by hand; the installed app has neither (`audit.sh` checks).
        #[cfg(debug_assertions)]
        {
            // Start minimized, to check screenshot mode copes with a hidden window.
            if std::env::var_os("CROSSPATCH_TEST_MINIMIZED").is_some() {
                egui_ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
            // Open the Shapes panel on a search.
            if let Ok(q) = std::env::var("CROSSPATCH_SEARCH") {
                app.stencil_search = q;
            }
        }
        for p in open {
            app.open_path(p);
        }
        app
    }

    pub fn cur(&self) -> &Page {
        &self.doc.pages[self.page]
    }

    pub fn cur_mut(&mut self) -> &mut Page {
        &mut self.doc.pages[self.page]
    }

    /// Zoom around the center of the canvas.
    pub fn zoom_by(&mut self, f: f32) {
        let new = (self.zoom * f).clamp(0.1, 8.0);
        let c = self.canvas_rect.center();
        if self.canvas_rect.is_positive() {
            let origin = self.canvas_rect.min + self.pan;
            let page_pt = (c - origin) / self.zoom;
            self.pan = c - self.canvas_rect.min - page_pt * new;
        }
        self.zoom = new;
    }

    fn handle_screenshot(&mut self, ctx: &egui::Context) {
        self.frame += 1;
        if let Some(p) = self.auto_shot.clone() {
            ctx.request_repaint();
            // macOS throttles hidden or covered windows, so don't rely on frame count alone.
            let waited = self.started.elapsed().as_secs_f32();
            if (self.frame >= 120 || (self.frame >= 10 && waited > 6.0)) && self.shot.is_none() {
                self.shot = Some(Shot {
                    path: p,
                    crop: None,
                    result: Arc::new(Mutex::new(None)),
                    requested: false,
                    exit_after: true,
                });
                self.auto_shot = None;
            }
        }
        let mut done = false;
        let page_rect = Rect::from_min_size(self.canvas_rect.min + self.pan, self.cur().size() * self.zoom);
        if let Some(shot) = &mut self.shot {
            ctx.request_repaint();
            if !shot.requested {
                // Wait until any pending fit has been applied so the page is fully in view.
                if !self.need_fit {
                    shot.requested = true;
                    let slot = shot.result.clone();
                    if self.hide_chrome_for_export {
                        let ppp = ctx.pixels_per_point();
                        shot.crop = Some(Rect::from_min_max(
                            (page_rect.min.to_vec2() * ppp).to_pos2(),
                            (page_rect.max.to_vec2() * ppp).to_pos2(),
                        ));
                    }
                    ctx.request_screenshot(move |img| {
                        *slot.lock().unwrap() = Some(img);
                    });
                }
            } else if let Some(img) = shot.result.lock().unwrap().take() {
                match save_png(&img, &shot.path, shot.crop) {
                    Ok(()) => {
                        self.status = format!("Saved picture to {}", shot.path.file_name().unwrap_or_default().to_string_lossy());
                    }
                    Err(e) => self.status = format!("Couldn't save picture: {e}"),
                }
                if shot.exit_after {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                done = true;
            }
        }
        if done {
            self.shot = None;
            self.hide_chrome_for_export = false;
        }
    }
}

impl eframe::App for App {
    /// Keeps screenshot mode drawing even if the window is hidden or covered.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.auto_shot.is_some() || self.shot.is_some() {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
            ctx.request_repaint();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }

    /// The app is closing: the printing files go.
    fn on_exit(&mut self) {
        crate::privacy::clean_print_files();
    }
}

impl App {
    /// Window-level jobs each frame: keep macOS from restoring the window, copy unsaved work, and handle a
    /// request to close (ask about unsaved drawings, leave full screen first).
    pub fn window_housekeeping(&mut self, ctx: &egui::Context) {
        // Never let macOS restore this window (a restored full-screen window opens in a desktop of its own).
        if !self.restoration_off {
            self.restoration_off = crate::macwin::stop_window_restoration();
        }
        self.autosave_tick(ctx);
        crate::macwin::note_state(ctx, self.any_unsaved());
        if !self.quit_guard_on {
            self.quit_guard_on = crate::macwin::guard_quit();
        }
        let (full, asked) = ctx.input(|i| (i.viewport().fullscreen.unwrap_or(false), i.viewport().close_requested()));
        // A quit from the menu, the Dock or AppleScript counts as a request to close, once it has been held back.
        let asked = asked || crate::macwin::take_quit_request();
        // Files Finder asked this app to open (double-click, Open With, a drop on the Dock icon).
        for path in crate::macwin::take_open_requests() {
            self.open_path(path);
            crate::macwin::bring_to_front();
        }
        // Closing the window with unsaved drawings: ask about each one before anything closes. (First each drawing is compared with its saved copy: one changed
        // and put back is not unsaved.)
        if asked {
            self.settle_unsaved_marks();
        }
        if asked && self.any_unsaved() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if !self.quitting {
                self.quitting = true;
                self.status = "Save your changes before closing?".into();
                // Asked from the Dock or another app, the window may be on another desktop: come forward to ask.
                crate::macwin::bring_to_front();
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
        }
        if self.quitting && self.closing_tab.is_none() {
            match self.next_unsaved_tab() {
                Some(i) => self.request_close_tab(i),
                None => {
                    self.quitting = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        // Closing for good: this run's recovery copies are not needed.
        if asked && !self.any_unsaved() {
            self.clear_session_recovery();
        }
        // Closing in full screen: leave full screen first so the desktop it made doesn't stay behind empty.
        let asked = asked && !self.quitting;
        match crate::macwin::close_step(full, asked, self.closing_after_fs) {
            crate::macwin::CloseStep::LeaveFullScreenFirst => {
                self.closing_after_fs = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                ctx.request_repaint();
            }
            crate::macwin::CloseStep::CloseNow => {
                self.closing_after_fs = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            crate::macwin::CloseStep::Nothing => {}
        }
    }

    /// One frame of the whole window. A drawing marked as final keeps no change made during the frame.
    pub fn draw(&mut self, ui: &mut egui::Ui) {
        let before = (self.active_tab, self.undo.len(), self.dirty, self.doc.info.marked_final);
        self.draw_frame(ui);
        self.keep_final_unchanged(before);
        // Last, so a change made anywhere in this frame (a ribbon button, say) is seen in the same frame and its redraw is asked for now, not when the mouse next moves.
        let ctx = ui.ctx().clone();
        self.check_unsaved_mark(&ctx);
    }

    fn draw_frame(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.window_housekeeping(&ctx);
        // With "Match system" on, the Mac's own light or dark setting (reported with the window) decides.
        let system = ctx.input(|i| i.raw.system_theme);
        self.follow_system_theme(system);
        // The dark appearance is a setting kept with the others; the window's colors follow it.
        if self.privacy.dark != is_dark() {
            set_dark(self.privacy.dark);
            setup_style(&ctx);
            ctx.request_repaint();
        }
        // Dimension lines read their own length.
        for p in &mut self.doc.pages {
            if p.connectors.iter().any(|c| c.dimension) {
                p.refresh_dimensions();
            }
        }
        self.handle_screenshot(&ctx);
        self.refresh_bundle_ovals();
        self.handle_shortcuts(&ctx);
        self.handle_dropped_files(&ctx);
        self.ensure_textures(&ctx);

        if self.frame % 30 == 1 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!("{} - {}", self.doc_title(), crate::app_title())));
        }

        if self.presenting {
            // The show: only the page, full screen. (Windows opened before it stay closed.)
            self.presentation_keys(&ctx);
            egui::CentralPanel::no_frame().show(ui, |ui| {
                crate::canvas::canvas(self, ui);
            });
            return;
        }
        self.quick_access_bar(ui);
        crate::ribbon::ribbon(self, ui);
        self.tab_bar(ui);
        self.close_prompt(&ctx);
        self.templates_window(&ctx);
        self.recovery_prompt(&ctx);
        self.feature_windows(&ctx);
        self.spell_window(&ctx);
        self.link_window(&ctx);
        self.rules_window(&ctx);
        self.visuals_window(&ctx);
        self.pivot_window(&ctx);
        self.wizard_window(&ctx);
        self.validate_windows(&ctx);
        self.compare_window(&ctx);
        self.net_pick_step(&ctx);
        self.generated_strip(&ctx);
        self.netcheck_window(&ctx);
        self.planner_window(&ctx);
        self.resilience_window(&ctx);
        self.help_window(&ctx);
        self.text_diagram_window(&ctx);
        self.macros_window(&ctx);
        self.recalc_formulas();
        self.sheet_window(&ctx);
        self.ip_window(&ctx);
        self.topology_window(&ctx);
        self.paste_window(&ctx);
        self.ifstatus_window(&ctx);
        self.delta_window(&ctx);
        self.data_edit_ui(&ctx);
        self.url_edit_ui(&ctx);
        self.subnet_edit_ui(&ctx);
        self.multi_field_ui(&ctx);
        self.ports_edit_ui(&ctx);
        self.point_rename_ui(&ctx);
        self.import_folder_ui(&ctx);
        self.import_notice_ui(&ctx);
        self.stencil_rename_ui(&ctx);
        self.poll_stencil_renames();
        self.bundle_ask_ui(&ctx);
        self.privacy_window(&ctx);
        self.link_confirm_ui(&ctx);
        self.overwrite_confirm_ui(&ctx);
        self.access_window(&ctx);
        self.history_window(&ctx);
        self.header_footer_window(&ctx);
        self.print_window(&ctx);
        self.scale_window(&ctx);
        self.status_bar(ui);
        self.page_tabs(ui);
        if self.show_shapes {
            self.shapes_panel(ui);
        } else if edge_tab(ui, true, "Shapes") {
            self.show_shapes = true;
        }
        if self.show_format {
            self.format_panel(ui);
        } else if edge_tab(ui, false, "Format Shape") {
            self.show_format = true;
        }
        egui::CentralPanel::no_frame().show(ui, |ui| {
            crate::canvas::canvas(self, ui);
        });
        // Pictures came into view that still need loading.
        if crate::render::has_wanted() {
            ctx.request_repaint();
        }
    }
}

/// A closed side panel leaves a slim tab on its edge of the window, with its name running up it: click it to open the panel again. Returns true when clicked.
fn edge_tab(ui: &mut egui::Ui, left: bool, label: &str) -> bool {
    let panel = if left { egui::Panel::left(("edge-tab", label)) } else { egui::Panel::right(("edge-tab", label)) };
    let mut clicked = false;
    panel.exact_size(26.0).resizable(false).frame(egui::Frame::new().fill(panel_bg()).stroke(Stroke::new(1.0, border()))).show(ui, |ui| {
        let rect = ui.max_rect();
        // The part that shows is a tab near the top, tall enough for the name.
        let shown = crate::locale::t(label).into_owned();
        let galley = ui.painter().layout_no_wrap(shown.clone(), egui::FontId::proportional(13.0), ACCENT_DARK);
        let tab = egui::Rect::from_min_size(rect.min + vec2(2.0, 8.0), vec2(22.0, galley.size().x + 38.0));
        let resp = ui.interact(tab, ui.scope_id().with("tab"), egui::Sense::click()).on_hover_text(format!("Open the {label} panel"));
        let hot = resp.hovered();
        ui.painter().rect(tab, 6.0, if hot { ACCENT } else { ACCENT_LIGHT }, Stroke::new(1.0, if hot { ACCENT_DARK } else { Color32::from_rgb(0xA8, 0xC0, 0xE6) }), egui::StrokeKind::Inside);
        // The name, turned to read upward, and a small arrow pointing into the window.
        let color = if hot { Color32::WHITE } else { ACCENT_DARK };
        let text_pos = pos2(tab.center().x - galley.size().y / 2.0, tab.max.y - 8.0);
        ui.painter().add(egui::epaint::TextShape::new(text_pos, ui.painter().layout_no_wrap(shown.clone(), egui::FontId::proportional(13.0), color), color).with_angle(-std::f32::consts::FRAC_PI_2));
        let c = pos2(tab.center().x, tab.min.y + 12.0);
        let d = if left { 1.0 } else { -1.0 };
        ui.painter().add(egui::Shape::convex_polygon(vec![pos2(c.x - d * 3.0, c.y - 5.0), pos2(c.x - d * 3.0, c.y + 5.0), pos2(c.x + d * 3.5, c.y)], color, Stroke::NONE));
        clicked = resp.clicked();
    });
    clicked
}

pub fn routing_label(r: Routing) -> &'static str {
    match r {
        Routing::RightAngle => "Right-angle",
        Routing::Straight => "Straight",
        Routing::Curved => "Curved",
    }
}

fn save_png(img: &egui::ColorImage, path: &std::path::Path, crop: Option<Rect>) -> Result<(), String> {
    let [w, h] = img.resolution();
    let mut buf = image::RgbaImage::new(w as u32, h as u32);
    for (i, px) in img.pixels().iter().enumerate() {
        let [r, g, b, a] = px.to_srgba_unmultiplied();
        buf.put_pixel((i % w) as u32, (i / w) as u32, image::Rgba([r, g, b, a]));
    }
    let buf = match crop {
        Some(c) => {
            let x0 = c.min.x.max(0.0) as u32;
            let y0 = c.min.y.max(0.0) as u32;
            let x1 = (c.max.x.max(0.0) as u32).min(w as u32);
            let y1 = (c.max.y.max(0.0) as u32).min(h as u32);
            if x1 > x0 && y1 > y0 {
                image::imageops::crop_imm(&buf, x0, y0, x1 - x0, y1 - y0).to_image()
            } else {
                buf
            }
        }
        None => buf,
    };
    if let Some(dir) = path.parent()
        && !dir.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(dir);
        }
    buf.save(path).map_err(|e| e.to_string())
}

pub fn snap_pos(p: Pos2, grid: f32) -> Pos2 {
    pos2((p.x / grid).round() * grid, (p.y / grid).round() * grid)
}

pub fn setup_style(ctx: &egui::Context) {
    ctx.set_visuals(if is_dark() { egui::Visuals::dark() } else { egui::Visuals::light() });
    ctx.global_style_mut(|style| {
        style.spacing.item_spacing = vec2(6.0, 4.0);
        style.spacing.button_padding = vec2(6.0, 3.0);
        style.visuals.panel_fill = panel_bg();
        style.visuals.selection.bg_fill = if is_dark() { ACCENT_DARK } else { ACCENT_LIGHT };
        style.visuals.selection.stroke = Stroke::new(1.0, if is_dark() { Color32::from_rgb(0x9D, 0xB8, 0xF0) } else { ACCENT });
        style.visuals.widgets.hovered.weak_bg_fill = if is_dark() { Color32::from_rgb(0x3C, 0x4A, 0x66) } else { ACCENT_LIGHT };
        style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0xA8, 0xC0, 0xE6));
        style.visuals.widgets.active.weak_bg_fill = if is_dark() { Color32::from_rgb(0x4A, 0x5C, 0x80) } else { Color32::from_rgb(0xC5, 0xD6, 0xF0) };
        style.visuals.widgets.inactive.weak_bg_fill = gray(236);
        // Pop-up windows and menus match the ribbon: a white rounded card with a thin light edge and a soft shadow (as in Visio for the web).
        style.visuals.window_fill = surface();
        style.visuals.window_corner_radius = CornerRadius::same(8);
        style.visuals.window_stroke = Stroke::new(1.0, gray(222));
        style.visuals.window_shadow = egui::Shadow { offset: [0, 3], blur: 14, spread: 0, color: Color32::from_black_alpha(34) };
        style.visuals.popup_shadow = egui::Shadow { offset: [0, 2], blur: 10, spread: 0, color: Color32::from_black_alpha(30) };
        style.visuals.menu_corner_radius = CornerRadius::same(8);
        style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, gray(228));
        for w in [&mut style.visuals.widgets.inactive, &mut style.visuals.widgets.hovered, &mut style.visuals.widgets.active] {
            w.corner_radius = CornerRadius::same(5);
        }
        style.interaction.tooltip_delay = 0.4;
    });
}

/// A pop-up window in the app's look: a white rounded card with a soft shadow and a title bar in the app's blue with white lettering, like the
/// top of the main window. Used exactly like `egui::Window` (the builder calls below are the ones the app's windows use); the title bar is drawn
/// here, with a white close button when the window was given `open`, so it reads well against the drawing.
pub struct CardWindow<'a> {
    inner: egui::Window<'a>,
    title: egui::WidgetText,
    open: Option<&'a mut bool>,
}

/// A pop-up window (see `CardWindow`).
pub fn window<'a>(title: impl Into<egui::WidgetText>) -> CardWindow<'a> {
    let title: egui::WidgetText = title.into();
    // The window is known by its English title, whatever the language: switching language must not make an open window forget where it was.
    let id = egui::Id::unique(title.text());
    // The title in the language in use (a title that needs no change keeps its own formatting).
    let title = match crate::locale::t(title.text()) {
        std::borrow::Cow::Owned(s) => egui::WidgetText::from(s),
        std::borrow::Cow::Borrowed(_) => title,
    };
    CardWindow { inner: egui::Window::new(title.clone()).id(id), title, open: None }
}

macro_rules! forward {
    ($($name:ident($($arg:ident: $ty:ty),*);)*) => {
        $(pub fn $name(mut self, $($arg: $ty),*) -> Self {
            self.inner = self.inner.$name($($arg),*);
            self
        })*
    };
}

impl<'a> CardWindow<'a> {
    /// Show a close button; clicking it sets `open` to false (and the window is not shown while it is false).
    pub fn open(mut self, open: &'a mut bool) -> Self {
        self.open = Some(open);
        self
    }

    forward! {
        resizable(resizable: bool);
        default_width(w: f32);
        default_height(h: f32);
        min_width(w: f32);
        min_height(h: f32);
        max_width(w: f32);
        max_height(h: f32);
        pivot(pivot: egui::Align2);
        id(id: egui::Id);
        fixed_size(size: egui::Vec2);
    }

    pub fn default_pos(mut self, pos: impl Into<Pos2>) -> Self {
        self.inner = self.inner.default_pos(pos);
        self
    }

    pub fn auto_sized(mut self) -> Self {
        self.inner = self.inner.auto_sized();
        self
    }

    /// Kept so existing calls read the same: these windows never collapse.
    pub fn collapsible(self, _collapsible: bool) -> Self {
        self
    }

    pub fn show<R>(self, ctx: &egui::Context, add_contents: impl FnOnce(&mut egui::Ui) -> R) -> Option<egui::InnerResponse<Option<R>>> {
        let CardWindow { inner, title, open } = self;
        if open.as_deref().is_some_and(|o| !*o) {
            return None;
        }
        let has_close = open.is_some();
        let mut close = false;
        let frame = egui::Frame::window(&ctx.global_style()).inner_margin(0.0).stroke(Stroke::new(1.0, Color32::from_rgb(0x9F, 0xB4, 0xD8)));
        let shown = inner.title_bar(false).frame(frame).show(ctx, |ui| {
            // The title bar is as wide as the window was last frame (a window is as wide as its contents, so it follows them a frame later).
            let memory = ui.scope_id().with("card-width");
            let last: f32 = ui.data(|d| d.get_temp(memory)).unwrap_or(0.0);
            egui::Frame::new()
                .fill(ACCENT)
                .corner_radius(CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 })
                .inner_margin(egui::Margin::symmetric(12, 7))
                .show(ui, |ui| {
                    ui.set_min_width((last - 24.0).max(0.0));
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(title.text()).strong().size(14.0).color(Color32::WHITE));
                        if has_close {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let (rect, resp) = ui.allocate_exact_size(vec2(16.0, 16.0), egui::Sense::click());
                                let color = if resp.hovered() { Color32::from_rgb(0xFF, 0xD0, 0xD0) } else { Color32::WHITE };
                                let r = rect.shrink(3.0);
                                ui.painter().line_segment([r.left_top(), r.right_bottom()], Stroke::new(1.6, color));
                                ui.painter().line_segment([r.right_top(), r.left_bottom()], Stroke::new(1.6, color));
                                if resp.on_hover_text(&*crate::locale::t("Close")).clicked() {
                                    close = true;
                                }
                            });
                        }
                    });
                });
            let body = egui::Frame::new().inner_margin(egui::Margin::same(10)).show(ui, add_contents);
            let width = ui.min_rect().width();
            ui.data_mut(|d| d.insert_temp(memory, width));
            body.inner
        });
        if close && let Some(o) = open {
            *o = false;
        }
        shown
    }
}
