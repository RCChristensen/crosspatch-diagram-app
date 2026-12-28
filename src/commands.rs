// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Command search ("tell me what you want to do"): press Cmd-K (or the magnifier in the top bar), type a few words, and run the ribbon command that matches.
//!
//! The list below names the commands people reach for; each runs the same thing the ribbon button runs. A command that needs something selected or
//! pasted says so in the status line, exactly as the button does.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Key, RichText, pos2};

/// One command: its name, the ribbon tab it lives on, other words that should find it, and what it does.
pub struct Command {
    pub name: &'static str,
    pub tab: &'static str,
    pub words: &'static str,
    pub run: fn(&mut App, &egui::Context),
}

macro_rules! cmds {
    ($(($name:expr, $tab:expr, $words:expr, $run:expr)),* $(,)?) => {
        &[$(Command { name: $name, tab: $tab, words: $words, run: $run }),*]
    };
}

/// Every command the search knows.
pub const COMMANDS: &[Command] = cmds![
    ("New drawing", "File", "blank create tab", |a, _| a.new_document()),
    ("Open a drawing", "File", "file load browse", |a, _| a.open_dialog()),
    ("Make Crosspatch the default app for Visio files", "File", "open with default app vsdx visio double click finder", |a, _| a.make_visio_default_app(0.0)),
    ("From Template", "File", "templates gallery new example", |a, _| a.open_templates()),
    ("Save", "File", "store write", |a, _| a.save(false)),
    ("Save As", "File", "copy rename write", |a, _| a.save(true)),
    ("Print", "File", "paper pdf preview", |a, _| a.print()),
    ("Version History", "File", "versions restore earlier", |a, _| a.open_history()),
    ("Save a Version", "File", "snapshot keep copy", |a, _| a.save_version("")),
    ("Undo", "File", "take back", |a, _| a.do_undo()),
    ("Redo", "File", "again", |a, _| a.do_redo()),
    ("Undo List", "File", "history steps go back", |a, _| a.feat.undo_open = true),
    ("Back to Saved", "File", "revert undo everything since save", |a, _| a.back_to_saved()),
    ("Import Stencil", "File", "shapes vssx icons add", |a, _| a.import_stencil_dialog(false)),
    ("Export as PDF", "File", "save pdf", |a, _| a.export_pdf()),
    ("Export as SVG", "File", "save svg vector", |a, _| a.export_svg()),
    ("Export as PNG picture", "File", "save png image", |a, _| a.export_png()),
    ("Document properties", "File", "title author company keywords description info metadata", |a, _| a.open_info()),
    ("Help and Privacy", "File", "shortcuts keyboard guide about", |a, _| a.help_tab = Some(crate::help::HelpTab::Start)),
    ("Saved Copies", "File", "privacy recovery delete history", |a, _| a.privacy_open = true),
    ("Paste", "Home", "clipboard", |a, _| a.paste_from_clipboard()),
    ("Copy", "Home", "clipboard", |a, _| a.copy_selection()),
    ("Duplicate", "Home", "clone copy twice", |a, _| a.duplicate()),
    ("Copy as Picture", "Home", "image clipboard", |a, _| a.copy_as_picture()),
    ("Select All", "Home", "everything", |a, _| a.select_all()),
    ("Instrument Tags", "Insert", "isa fic loop number p&id tag instrument bubble engineering", |a, _| a.feat.open_instrument_tags()),
    ("Bill of Materials", "Insert", "bom parts count quantity list engineering part number", |a, _| a.feat.bom_open = true),
    ("Net List", "Insert", "electrical nets connections pins schematic engineering", |a, _| a.feat.net_open = true),
    ("Add Activation Bars", "Insert", "sequence diagram lifeline busy uml bars follow messages", |a, _| {
        a.add_activation_bars();
    }),
    ("Add Boundary Event: Timer", "Insert", "bpmn task edge event time", |a, _| {
        a.add_boundary_event("Timer", true);
    }),
    ("Add Boundary Event: Message", "Insert", "bpmn task edge event", |a, _| {
        a.add_boundary_event("Message", true);
    }),
    ("Add Boundary Event: Error", "Insert", "bpmn task edge event exception", |a, _| {
        a.add_boundary_event("Error", true);
    }),
    ("Phases", "Insert", "cross-functional flowchart bands lanes stages", |a, _| a.feat.phases_open = true),
    ("Process Map from a Table", "Insert", "cross-functional flowchart excel spreadsheet csv steps sync swimlane", |a, _| a.feat.process_open = true),
    ("Save Process Table", "Insert", "flowchart steps csv export sync", |a, _| a.save_process_table_dialog()),
    ("Planning", "Review", "lifecycle end of life compliance overlay maintenance window capacity what-if", |a, _| a.feat.plan_open = true),
    ("Lifecycle Overlay", "Review", "end of life end of support color devices red amber green age", |a, _| {
        a.feat.overlay = if a.feat.overlay == 1 { 0 } else { 1 };
    }),
    ("Compliance Overlay", "Review", "config compliance color devices pass fail audit", |a, _| {
        a.feat.overlay = if a.feat.overlay == 2 { 0 } else { 2 };
    }),
    ("Fit Page Width", "View", "zoom fit width page across window scroll down", |a, _| {
        a.fit_width = true;
        a.need_fit = true;
    }),
    ("Sketch Look on or off", "View", "hand drawn sketch wobble rough alternate view", |a, _| {
        a.privacy.sketch_look = !a.privacy.sketch_look;
        a.privacy.save();
        a.status = if a.privacy.sketch_look { "Sketch look is on".into() } else { "Sketch look is off".into() };
    }),
    ("Select Parents", "Home", "select related lines upstream shapes that lead to", |a, _| {
        a.select_related(crate::edittools::Related::Parents);
    }),
    ("Select Children", "Home", "select related lines downstream shapes this leads to", |a, _| {
        a.select_related(crate::edittools::Related::Children);
    }),
    ("Select Siblings", "Home", "select related lines same parent shapes beside", |a, _| {
        a.select_related(crate::edittools::Related::Siblings);
    }),
    ("Select Descendants", "Home", "select related lines everything below downstream tree", |a, _| {
        a.select_related(crate::edittools::Related::Descendants);
    }),
    ("Swap Two Shapes", "Home", "exchange places swap positions two selected", |a, _| {
        a.swap_selected();
    }),
    ("Tidy Up", "Home", "tidy rows level even gaps align distribute selected shapes", |a, _| {
        a.tidy_up();
    }),
    ("Copy Size", "Home", "copy size only dimensions width height", |a, _| {
        a.copy_size();
    }),
    ("Paste Size", "Home", "paste size only dimensions width height", |a, _| {
        a.paste_size();
    }),
    ("Copy Data", "Home", "copy shape data fields only", |a, _| {
        a.copy_data();
    }),
    ("Paste Data", "Home", "paste shape data fields only", |a, _| {
        a.paste_data();
    }),
    ("Copy as Text", "Home", "copy words labels plain text clipboard", |a, _| {
        a.copy_as_text();
    }),
    ("Update Shapes from Stencil", "Home", "master stencil refresh linked shapes new version icons", |a, _| {
        a.update_from_stencil();
    }),
    ("Detach from Stencil", "Home", "master stencil unlink shapes keep as they are", |a, _| {
        a.detach_from_stencil();
    }),
    ("Layout: Compact Tree", "Home", "layout tree indented list children under parent org folder", |a, _| a.apply_layout(crate::arrange::Layout::CompactDown)),
    ("Layout: Compact Tree, Left to Right", "Home", "layout tree indented list children beside parent", |a, _| a.apply_layout(crate::arrange::Layout::CompactRight)),
    ("Layout: Flowchart, Top to Bottom", "Home", "layout flowchart decision branches lanes straight main flow", |a, _| a.apply_layout(crate::arrange::Layout::FlowDown)),
    ("Layout: Flowchart, Left to Right", "Home", "layout flowchart decision branches lanes straight main flow", |a, _| a.apply_layout(crate::arrange::Layout::FlowRight)),
    ("Re-route Lines", "Home", "lines bends waypoints reset automatic route after layout move shapes", |a, _| {
        a.reroute_lines();
    }),
    ("Arrange in Tiers", "Home", "layout core distribution access rows hierarchy network devices", |a, _| {
        a.arrange_in_tiers();
    }),
    ("Cable Schedule", "Insert", "cables ports power budget patch panel rack schedule list export csv excel", |a, _| {
        a.feat.sched_tab = 0;
        a.feat.sched_open = true;
    }),
    ("Port Budget", "Insert", "ports used free switch patch panel capacity schedule", |a, _| {
        a.feat.sched_tab = 1;
        a.feat.sched_open = true;
    }),
    ("Power Budget", "Insert", "power watts rack ups pdu capacity draw schedule", |a, _| {
        a.feat.sched_tab = 2;
        a.feat.sched_open = true;
    }),
    ("Runbook PDF", "File", "export pdf page per device server print handover documentation", |a, _| a.export_runbook_dialog()),
    ("Diagram from a File", "Insert", "docker compose kubernetes terraform ansible inventory json yaml org chart import draw", |a, _| a.diagram_from_file_dialog()),
    ("Insert Linked Picture", "Insert", "picture link file logo update source not embedded", |a, _| a.insert_linked_picture_dialog()),
    ("Update Linked Pictures", "Insert", "picture link file refresh source changed logo", |a, _| {
        a.update_linked_pictures();
    }),
    ("Round Corners: Small", "Home", "rounded outline corner radius shape soft", |a, _| {
        a.set_corner_radius(6.0);
    }),
    ("Round Corners: Medium", "Home", "rounded outline corner radius shape soft", |a, _| {
        a.set_corner_radius(14.0);
    }),
    ("Round Corners: Large", "Home", "rounded outline corner radius shape soft", |a, _| {
        a.set_corner_radius(28.0);
    }),
    ("Square Corners", "Home", "sharp outline corner radius shape undo round", |a, _| {
        a.set_corner_radius(0.0);
    }),
    ("Wire Up in Order", "Insert", "auto wire connect parts electrical schematic route lines selected", |a, _| {
        a.wire_up_in_order();
    }),
    ("Clean Wall Corners", "Insert", "floor plan walls corner join square off", |a, _| {
        a.clean_wall_corners();
    }),
    ("Openings Cut the Wall", "Insert", "floor plan door window gap wall cut opening", |a, _| {
        a.cut_walls_at_openings();
    }),
    ("Find Rooms", "Insert", "floor plan rooms from walls closed space area", |a, _| {
        a.find_rooms();
    }),
    ("Hover Tips on or off", "View", "tooltip tip shape data fields rest pointer", |a, _| {
        a.hover_tips = !a.hover_tips;
        a.status = if a.hover_tips { "Hover tips are on".into() } else { "Hover tips are off".into() };
    }),
    ("Text Layout", "Home", "columns tab stops hanging indent space above below paragraph spacing text block move turn rotate label paragraph", |a, _| a.feat.textlayout_open = true),
    ("Tags", "Home", "label group filter select by tag find word mark", |a, _| a.feat.tags_open = true),
    ("Select Attached Lines", "Home", "connectors tied edges lines of selected shapes", |a, _| a.select_attached_lines()),
    ("Delete", "Home", "remove erase", |a, _| a.delete_selection()),
    ("Group", "Home", "combine together", |a, _| a.group()),
    ("Ungroup", "Home", "separate split", |a, _| a.ungroup()),
    ("Rotate 90 degrees", "Home", "turn", |a, _| a.rotate_selection(90.0)),
    ("Bring to Front", "Home", "arrange order top", |a, _| a.bring_to_front(true)),
    ("Send to Back", "Home", "arrange order bottom", |a, _| a.bring_to_front(false)),
    ("Trim shapes", "Home", "operations cut overlap pieces visio", |a, _| a.shape_trim()),
    ("Offset outline: grow 12 pt", "Home", "operations offset grow expand outline visio", |a, _| a.shape_offset(12.0)),
    ("Offset outline: shrink 12 pt", "Home", "operations offset shrink contract inset outline visio", |a, _| a.shape_offset(-12.0)),
    ("Make a Vertical List", "Home", "container list stack column order space", |a, _| a.set_container_list(Some(true))),
    ("Make a Horizontal List", "Home", "container list row order space", |a, _| a.set_container_list(Some(false))),
    ("Stop Being a List", "Home", "container list ordinary", |a, _| a.set_container_list(None)),
    ("Edit Points", "Home", "vertex corners outline reshape nodes", |a, _| a.start_edit_points()),
    ("Align Left", "Home", "arrange position", |a, _| a.align("left")),
    ("Align Center", "Home", "arrange position", |a, _| a.align("center")),
    ("Align Right", "Home", "arrange position", |a, _| a.align("right")),
    ("Align Top", "Home", "arrange position", |a, _| a.align("top")),
    ("Align Middle", "Home", "arrange position", |a, _| a.align("middle")),
    ("Align Bottom", "Home", "arrange position", |a, _| a.align("bottom")),
    ("Pointer Tool", "Home", "select arrow", |a, _| a.tool = Tool::Pointer),
    ("Connector Tool", "Home", "line join link", |a, _| a.tool = Tool::Connector),
    ("Text Tool", "Home", "label type", |a, _| a.tool = Tool::Text),
    ("Line Tool", "Home", "draw", |a, _| a.tool = Tool::Line),
    ("Add a sequence message between two lifelines", "Insert", "uml sequence diagram message call arrow lifeline", |a, _| a.add_sequence_message(false)),
    ("Add a sequence return between two lifelines", "Insert", "uml sequence diagram return reply dashed lifeline", |a, _| a.add_sequence_message(true)),
    ("BPMN message flow", "Insert", "bpmn line role message flow pool dashed", |a, _| a.set_line_role(crate::lineroles::Role::BpmnMessageFlow)),
    ("BPMN sequence flow", "Insert", "bpmn line role sequence flow", |a, _| a.set_line_role(crate::lineroles::Role::BpmnSequenceFlow)),
    ("Read a host's output into a server", "Servers", "server inventory paste ip a df free lscpu systemctl docker ipconfig systeminfo host data", |a, _| a.open_inventory()),
    ("Server drift check", "Servers", "server drift cmdb vcenter inventory compare hosts missing extra", |a, _| a.feat.servers.drift_open = true),
    ("Service dependencies", "Servers", "server service dependency depends blast radius start order shutdown order what breaks", |a, _| a.open_dependencies()),
    ("Depends on: the first selected need the last selected", "Servers", "server dependency depends on selected many one needs", |a, _| a.set_dependencies(true)),
    ("Depends on: the first selected needs all the others", "Servers", "server dependency depends on selected one many needs", |a, _| a.set_dependencies(false)),
    ("Reverse line direction", "Insert", "line reverse flip swap ends direction arrow depends on", |a, _| a.reverse_lines()),
    ("Depends on line", "Servers", "server dependency line role needs", |a, _| a.depends_on_line_tool()),
    ("Host capacity and N+1", "Servers", "server host vm capacity cluster overcommit n+1 failover cpu memory disk", |a, _| a.open_capacity()),
    ("Center on page", "Home", "align page center middle selection", |a, _| a.align_to_page("center")),
    ("Align to page left", "Home", "align page left edge selection", |a, _| a.align_to_page("left")),
    ("Align to page top", "Home", "align page top edge selection", |a, _| a.align_to_page("top")),
    ("Bring forward one step", "Home", "arrange order forward front one step", |a, _| a.step_order(true)),
    ("Send backward one step", "Home", "arrange order backward back one step", |a, _| a.step_order(false)),
    ("Paste in place", "Home", "paste same position exactly where copied", |a, _| a.paste_in_place()),
    ("Zoom to area (drag a box)", "View", "zoom box region marquee magnify area", |a, _| a.start_zoom_area()),
    ("Select next shape", "Home", "tab step cycle next shape reading order", |a, _| a.step_selection(true)),
    ("Select previous shape", "Home", "tab step cycle previous shape reading order", |a, _| a.step_selection(false)),
    ("Connect Shapes", "Home", "join link selected shapes in order lines", |a, _| a.connect_shapes()),
    ("Select Similar shapes (same type)", "Home", "select same kind type all", |a, _| a.select_similar(crate::diagramtools::Similar::Kind)),
    ("Select Similar shapes (same fill)", "Home", "select same fill color all", |a, _| a.select_similar(crate::diagramtools::Similar::Fill)),
    ("Array: copy shapes into a grid", "Home", "array grid copies rows columns repeat duplicate", |a, _| a.feat.array.open = true),
    ("Clear guide lines", "View", "ruler guide lines remove all clear", |a, _| a.clear_ruler_guides()),
    ("Check BPMN flows", "Insert", "bpmn pools message flow check validate", |a, _| a.check_bpmn_flows()),
    ("Blank Page", "Insert", "new page add", |a, _| a.new_page()),
    ("Delete Page", "Insert", "remove page", |a, _| a.delete_page(a.page)),
    ("Rectangle", "Insert", "shape box add", |a, _| { let c = a.view_center_page(); a.add_shape(ShapeKind::Rectangle, c); }),
    ("Ellipse", "Insert", "shape circle oval add", |a, _| { let c = a.view_center_page(); a.add_shape(ShapeKind::Ellipse, c); }),
    ("Container", "Insert", "shape group box add", |a, _| { let c = a.view_center_page(); a.add_shape(ShapeKind::Container, c); }),
    ("Swimlane", "Insert", "shape lane add", |a, _| { let c = a.view_center_page(); a.add_shape(ShapeKind::Swimlane, c); }),
    ("Callout", "Insert", "shape note add", |a, _| { let c = a.view_center_page(); a.add_shape(ShapeKind::Callout, c); }),
    ("Note", "Insert", "shape sticky add", |a, _| { let c = a.view_center_page(); a.add_shape(ShapeKind::Note, c); }),
    ("Number Shapes", "Insert", "number label order sequence 1 2 3 letters prefix", |a, _| { a.feat.num_open = true; if a.feat.num_start == 0 && a.feat.num_prefix.is_empty() { a.feat.num_start = 1; } }),
    ("Insert a picture", "Insert", "image photo png jpg file add", |a, _| a.insert_picture_dialog()),
    ("SVG as Shapes", "Insert", "svg vector drawing editable import logo", |a, _| a.insert_svg_shapes_dialog()),
    ("Adjust Picture", "Insert", "brightness contrast black white sepia invert transparency recolor picture", |a, _| a.open_adjust()),
    ("Crop Picture", "Insert", "cut picture edges trim", |a, _| a.open_crop()),
    ("Header and Footer", "Insert", "page number date", |a, _| a.open_header_footer()),
    ("Title Block", "Insert", "frame drawing info", |a, _| a.toggle_title_block()),
    ("Dimension Line", "Design", "measure length", |a, _| a.add_dimension()),
    ("Drawing Scale", "Design", "ruler units metric imperial", |a, _| a.scale_open = true),
    ("ERD from a database", "Data", "entity relationship diagram sqlite tables foreign keys schema", |a, _| a.erd_from_database_dialog()),
    ("Link Data", "Data", "spreadsheet csv excel database import", |a, _| a.link_data_dialog()),
    ("Macros", "Data", "automate script", |a, _| a.macros.open = true),
    ("Data Visuals", "Data", "icons bars color data", |a, _| a.net.visuals_open = true),
    ("Shape Data Report", "Data", "export csv fields", |a, _| a.export_shape_report()),
    ("Excel Workbook", "Data", "export reports xlsx", |a, _| a.export_excel()),
    ("From Neighbors", "Network", "cdp lldp build topology paste", |a, _| a.net.topo.open = true),
    ("From Config", "Network", "running config build topology paste", |a, _| a.net.cfg.open = true),
    ("Link Speeds", "Network", "interface status show interfaces", |a, _| a.open_status_for_all()),
    ("Find Weak Points", "Network", "single point of failure check", |a, _| a.find_weak_points()),
    ("Trace Path", "Network", "route hops between devices", |a, _| a.trace_selected_path()),
    ("Failure Test", "Network", "what if fails outage", |a, _| a.failure_test_selected()),
    ("IP Planner", "Network", "subnet free block vlsm", |a, _| a.open_planner(crate::netplan::Tab::Ip)),
    ("Config Lines", "Network", "interface description write", |a, _| a.open_planner(crate::netplan::Tab::Config)),
    ("Reachability", "Network", "routing can reach packet", |a, _| a.open_planner(crate::netplan::Tab::Reach)),
    ("Drift Check", "Network", "compare network drawing differences", |a, _| a.open_planner(crate::netplan::Tab::Drift)),
    ("Color by Data", "Network", "rules color devices", |a, _| a.net.rules_open = true),
    ("Check IPs", "Network", "addresses duplicate overlap", |a, _| a.run_ip_check()),
    ("Cable List", "Network", "report export csv", |a, _| a.export_cable_report()),
    ("Expected neighbors export", "Network", "lldp cdp audit monitoring script should see cabling table csv", |a, _| a.export_expected_neighbors()),
    ("Inventory", "Network", "report export devices csv", |a, _| a.export_inventory_report()),
    ("Rack Report", "Network", "report export rack", |a, _| a.export_rack_report()),
    ("Accessibility Check", "Review", "alt text screen reader", |a, _| a.run_access_check()),
    ("Compare Tabs", "Review", "planned as-built delta", |a, _| a.open_delta()),
    ("Compare Drawings", "Review", "difference file", |a, _| a.compare_dialog()),
    ("Check Diagram", "Review", "rules validate", |a, _| a.check_diagram()),
    ("Rules", "Review", "validation check diagram", |a, _| a.validate.rules_open = true),
    ("New Comment", "Review", "note add", |a, _| a.add_comment()),
    ("Comments", "Review", "notes list", |a, _| a.feat.comments_open = true),
    ("Find and Replace", "Review", "search text", |a, _| a.feat.find_open = true),
    ("Spelling", "Review", "spell check typos", |a, _| a.start_spellcheck()),
    ("Layers", "Review", "visible lock", |a, _| a.feat.layers_open = true),
    ("Present", "View", "slideshow full screen", |a, c| a.start_presenting(c)),
    ("Fit to Window", "View", "zoom whole page", |a, _| a.need_fit = true),
    ("Zoom to 100%", "View", "actual size", |a, _| a.zoom_by(1.0 / a.zoom)),
    ("Zoom In", "View", "bigger", |a, _| a.zoom_by(1.25)),
    ("Zoom Out", "View", "smaller", |a, _| a.zoom_by(0.8)),
    ("Overview and Views", "View", "map bookmark named view navigate", |a, _| a.feat.views_open = true),
    ("Save this view", "View", "bookmark remember spot zoom", |a, _| { a.add_view_mark(""); }),
    ("Welcome Tour", "File", "intro help getting started tutorial", |a, _| { a.feat.tour_step = 0; a.feat.tour_open = true; }),
    ("Zoom to Selection", "View", "focus selected fit", |a, _| a.zoom_to_selection()),
    ("Grid and snap settings", "View", "grid spacing snap step ruler guides settings visio", |a, _| a.feat.grid_open = true),
    ("Show or hide the grid", "View", "grid lines", |a, _| a.show_grid = !a.show_grid),
    ("Show or hide page breaks", "View", "print sheets edges tiles paper page break view", |a, _| a.show_page_breaks = !a.show_page_breaks),
    ("Show or hide the rulers", "View", "ruler", |a, _| a.show_rulers = !a.show_rulers),
    ("Rulers in centimeters or inches", "View", "metric imperial units ruler cm", |a, _| { a.privacy.metric_rulers = !a.privacy.metric_rulers; a.privacy.save(); }),
    ("Show or hide Shapes panel", "View", "stencils panel left", |a, _| a.show_shapes = !a.show_shapes),
    ("Show or hide Format panel", "View", "format shape panel right", |a, _| a.show_format = !a.show_format),
    ("Match system appearance", "View", "follow mac light dark automatic auto system", |a, _| a.set_appearance(true, a.privacy.dark)),
    ("Dark appearance", "View", "dark mode night theme light", |a, _| a.toggle_dark()),
];

/// The commands that match what was typed, best first: every word typed must be somewhere in the name, the tab or the extra words.
pub fn search(query: &str) -> Vec<&'static Command> {
    let words: Vec<String> = query.to_lowercase().split_whitespace().map(|w| w.to_string()).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut scored: Vec<(u32, &Command)> = Vec::new();
    for c in COMMANDS {
        let name = c.name.to_lowercase();
        let hay = format!("{name} {} {}", c.tab.to_lowercase(), c.words);
        if !words.iter().all(|w| hay.contains(w.as_str())) {
            continue;
        }
        let mut score = 0;
        if name == query.to_lowercase().trim() {
            score += 100;
        }
        for w in &words {
            if name.starts_with(w.as_str()) {
                score += 10;
            } else if name.split_whitespace().any(|n| n.starts_with(w.as_str())) {
                score += 6;
            } else if name.contains(w.as_str()) {
                score += 3;
            }
        }
        scored.push((score, c));
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.name.cmp(b.1.name)));
    scored.into_iter().map(|(_, c)| c).take(12).collect()
}

impl App {
    /// Open the command search with an empty box.
    pub fn open_command_search(&mut self) {
        self.feat.cmd_open = true;
        self.feat.cmd_query.clear();
        self.feat.cmd_sel = 0;
        self.feat.cmd_focus = true;
    }

    pub fn command_window(&mut self, ctx: &egui::Context) {
        let mut open = self.feat.cmd_open;
        let mut run: Option<&'static Command> = None;
        let found = search(&self.feat.cmd_query);
        // Arrow keys move the choice; Enter runs it; Escape closes.
        let (down, up, enter, esc) = ctx.input(|i| (i.key_pressed(Key::ArrowDown), i.key_pressed(Key::ArrowUp), i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
        if down && self.feat.cmd_sel + 1 < found.len() {
            self.feat.cmd_sel += 1;
        }
        if up && self.feat.cmd_sel > 0 {
            self.feat.cmd_sel -= 1;
        }
        self.feat.cmd_sel = self.feat.cmd_sel.min(found.len().saturating_sub(1));
        if enter && let Some(c) = found.get(self.feat.cmd_sel) {
            run = Some(c);
        }
        if esc {
            open = false;
        }
        let sel = self.feat.cmd_sel;
        let focus = std::mem::take(&mut self.feat.cmd_focus);
        let query_empty = self.feat.cmd_query.trim().is_empty();
        let screen = ctx.content_rect();
        crate::app::window("What do you want to do?").open(&mut open).default_width(420.0).resizable(false).default_pos(pos2(screen.center().x - 210.0, screen.top() + 90.0)).show(ctx, |ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut self.feat.cmd_query).hint_text(&*crate::locale::t("Type a few words, like  grid  or  export pdf  or  align")).desired_width(f32::INFINITY));
            if focus {
                r.request_focus();
            }
            if r.changed() {
                self.feat.cmd_sel = 0;
            }
            ui.add_space(4.0);
            if query_empty {
                ui.label(RichText::new(&*crate::locale::t("Press Enter to run the first one, the arrow keys to choose, Esc to close.")).weak());
            } else if found.is_empty() {
                ui.label(RichText::new(&*crate::locale::t("Nothing matches. Try fewer or different words.")).weak());
            }
            for (i, c) in found.iter().enumerate() {
                let text = format!("{}    {}", c.name, c.tab);
                let r = ui.add(egui::Button::selectable(i == sel, text).min_size(egui::vec2(ui.available_width(), 22.0)));
                if r.clicked() {
                    run = Some(c);
                }
            }
        });
        self.feat.cmd_open = open;
        if let Some(c) = run {
            self.feat.cmd_open = false;
            (c.run)(self, ctx);
            if self.status.is_empty() || self.status == "Ready" {
                self.status = c.name.to_string();
            }
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_words_find_the_command() {
        assert_eq!(search("export pdf").first().map(|c| c.name), Some("Export as PDF"));
        let grid: Vec<&str> = search("grid").iter().map(|c| c.name).take(3).collect();
        assert!(grid.contains(&"Show or hide the grid") && grid.contains(&"Grid and snap settings"), "{grid:?}");
        assert_eq!(search("align left").first().map(|c| c.name), Some("Align Left"));
        assert!(search("zzzz").is_empty());
        assert!(search("   ").is_empty());
        // Extra words find a command by what it is for.
        assert!(search("spreadsheet").iter().any(|c| c.name == "Link Data"));
        assert!(search("dark").iter().any(|c| c.name == "Dark appearance"));
    }

    #[test]
    fn no_two_commands_share_a_name() {
        let mut names: Vec<&str> = COMMANDS.iter().map(|c| c.name).collect();
        names.sort();
        let n = names.len();
        names.dedup();
        assert_eq!(names.len(), n);
    }
}
