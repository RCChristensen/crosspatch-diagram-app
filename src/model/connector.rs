// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Lines between shapes: their ends, routing, arrowheads, link types, color rules and the title block.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum End {
    Free(Pos2),
    /// Glued to a specific connection point.
    Point { shape: u64, idx: usize },
    /// Glued to the shape as a whole; picks the nearest side each time (dynamic glue).
    Shape { shape: u64 },
    /// Glued to any spot on the shape's outline. (fx, fy) is that spot as a fraction of the
    /// shape's width and height measured from its center, so it follows moves, turns and resizes.
    Edge { shape: u64, fx: f32, fy: f32 },
    /// Joined to another line (a junction): the spot `t` of the way along that line's route (0 to 1, by length), so it follows the line when the line moves.
    Line { conn: u64, t: f32 },
}

impl End {
    /// The shape this end is glued to, if any.
    pub fn glued_shape(&self) -> Option<u64> {
        match *self {
            End::Point { shape, .. } | End::Shape { shape } | End::Edge { shape, .. } => Some(shape),
            End::Free(_) | End::Line { .. } => None,
        }
    }

    /// The line this end is joined to, if it is joined to a line.
    pub fn glued_line(&self) -> Option<u64> {
        match *self {
            End::Line { conn, .. } => Some(conn),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Routing {
    #[default]
    RightAngle,
    Straight,
    Curved,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ArrowHead {
    None,
    #[default]
    Filled,
    Open,
    Diamond,
    Dot,
    Bar,
    /// UML generalization: a hollow triangle.
    Triangle,
    /// UML aggregation: a hollow diamond.
    DiamondOpen,
    /// Entity-relationship: many (crow's foot).
    CrowMany,
    /// Entity-relationship: exactly one (two bars).
    CrowOne,
    /// Entity-relationship: zero or many.
    CrowZeroMany,
    /// Entity-relationship: zero or one.
    CrowZeroOne,
    /// A hollow circle with a plus in it (UML "owned by", draw.io circlePlus).
    CirclePlus,
    /// A half circle open toward the line (the socket of a UML ball and socket).
    HalfCircle,
    /// Two filled arrowheads one behind the other.
    DoubleArrow,
    /// A cross (an X) across the line: "does not happen" or a blocked end.
    Cross,
    /// Half an arrowhead (a barb on one side only), as for an asynchronous message.
    HalfArrow,
}

impl ArrowHead {
    pub const ALL: [ArrowHead; 17] = [ArrowHead::None, ArrowHead::Filled, ArrowHead::Open, ArrowHead::Diamond, ArrowHead::Dot, ArrowHead::Bar, ArrowHead::Triangle, ArrowHead::DiamondOpen, ArrowHead::CrowMany, ArrowHead::CrowOne, ArrowHead::CrowZeroMany, ArrowHead::CrowZeroOne, ArrowHead::CirclePlus, ArrowHead::HalfCircle, ArrowHead::DoubleArrow, ArrowHead::Cross, ArrowHead::HalfArrow];

    /// Heads drawn as an outline over the line (the line stops at their base).
    pub fn is_hollow(self) -> bool {
        matches!(self, ArrowHead::Triangle | ArrowHead::DiamondOpen)
    }
    pub fn label(self) -> &'static str {
        match self {
            ArrowHead::None => "None",
            ArrowHead::Filled => "Filled arrow",
            ArrowHead::Open => "Open arrow",
            ArrowHead::Diamond => "Diamond",
            ArrowHead::Dot => "Dot",
            ArrowHead::Bar => "Bar (T)",
            ArrowHead::Triangle => "Hollow triangle (inheritance)",
            ArrowHead::DiamondOpen => "Hollow diamond (aggregation)",
            ArrowHead::CrowMany => "Many (crow's foot)",
            ArrowHead::CrowOne => "Exactly one",
            ArrowHead::CrowZeroMany => "Zero or many",
            ArrowHead::CrowZeroOne => "Zero or one",
            ArrowHead::CirclePlus => "Circle with a plus",
            ArrowHead::HalfCircle => "Half circle (socket)",
            ArrowHead::DoubleArrow => "Double arrow",
            ArrowHead::Cross => "Cross",
            ArrowHead::HalfArrow => "Half arrow (asynchronous)",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Connector {
    pub id: u64,
    pub from: End,
    pub to: End,
    pub routing: Routing,
    pub start_arrow: ArrowHead,
    pub end_arrow: ArrowHead,
    pub text: String,
    pub style: Style,
    #[serde(default)]
    pub layer: Option<u32>,
    /// Port names shown at each end, e.g. "Gi1/0/1" and "Te1/1/1".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub start_label: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub end_label: String,
    /// Link data: speed, VLAN, cable ID, circuit ID...
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub data: Vec<DataField>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_type: Option<LinkType>,
    /// Runs alongside another connector (a dual uplink): this one's path is that connector's
    /// path moved sideways by the given distance, so the two always stay together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parallel: Option<(u64, f32)>,
    /// With `parallel`: the links share the lead's route and only split apart at one end. `true` means
    /// the split is at this connector's end, `false` at its start; the number above is how far
    /// this link's last stretch is moved from the lead's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_end: Option<bool>,
    /// This line is one of the lines of a port channel but keeps its own route and ends (lines between the units of two stacks): the first line of the bundle, and
    /// whether the bundle made this line (true: it goes when the bundle is undone) or it was already there (false: it stays, just no longer bundled).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle_of: Option<(u64, bool)>,
    /// The group this line belongs to, if it was grouped with shapes (the same number as theirs): it is selected, moved and copied with them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<u64>,
    /// Bends are drawn with rounded corners (a line with bends only; the route itself is unchanged).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rounded: bool,
    /// How big the arrowheads are: 0 small, 1 medium (the usual), 2 large, 3 extra large (see `ARROW_SCALES`).
    #[serde(default = "medium_arrow", skip_serializing_if = "is_medium_arrow")]
    pub arrow_size: u8,
    /// How solid the white box behind the line's text and its port names is, in percent (0 shows what is underneath, 100 hides it).
    #[serde(default = "usual_label_box", skip_serializing_if = "is_usual_label_box")]
    pub label_box: u8,
    /// How far along the line, from its own end, the start / end port name sits, as a fraction of the line's length (None: where it is put automatically).
    /// Dragged with the pointer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_label_at: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_label_at: Option<f32>,
    /// Where the label sits along the line, as a fraction of its length (None: in the middle). Dragged with the pointer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_at: Option<f32>,
    /// A dimension line: its label is its own length in the page's drawing scale.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dimension: bool,
    /// The line's own route: its bends, in page coordinates. Empty means the automatic route.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waypoints: Vec<Pos2>,
    /// After a reshape snapped a very small step straight: (the route as snapped, the route as dragged), so
    /// "Undo line snap" can bring the step back. Only valid while the route is still the snapped one; not saved.
    #[serde(skip)]
    pub snap_undo: Option<(Vec<Pos2>, Vec<Pos2>)>,
}

/// Standard network link styles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LinkType {
    /// (Saved as "Fibre", the older spelling, so earlier drawings still open.)
    #[serde(rename = "Fibre")]
    Fiber,
    Copper,
    Trunk,
    Access,
    Wan,
    Vpn,
}

impl LinkType {
    pub const ALL: [LinkType; 6] = [LinkType::Fiber, LinkType::Copper, LinkType::Trunk, LinkType::Access, LinkType::Wan, LinkType::Vpn];
    pub fn label(self) -> &'static str {
        match self {
            LinkType::Fiber => "Fiber",
            LinkType::Copper => "Copper",
            LinkType::Trunk => "Trunk",
            LinkType::Access => "Access",
            LinkType::Wan => "WAN",
            LinkType::Vpn => "VPN",
        }
    }
    /// (color, width in pt, pattern)
    pub fn look(self) -> (Color32, f32, LinePattern) {
        match self {
            LinkType::Fiber => (Color32::from_rgb(0xF2, 0x8C, 0x28), 2.0, LinePattern::Solid),
            LinkType::Copper => (Color32::from_rgb(0x2F, 0x6F, 0xD6), 1.5, LinePattern::Solid),
            LinkType::Trunk => (Color32::from_rgb(0x1E, 0x7B, 0x3A), 3.0, LinePattern::Solid),
            LinkType::Access => (Color32::from_gray(110), 1.0, LinePattern::Solid),
            LinkType::Wan => (Color32::from_rgb(0x7E, 0x3F, 0xB5), 2.0, LinePattern::Dash),
            LinkType::Vpn => (Color32::from_rgb(0xC0, 0x39, 0x2B), 1.5, LinePattern::Dot),
        }
    }
}

/// Color shapes whose data field matches a value (e.g. Status = Down -> red).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColorRule {
    pub field: String,
    pub equals: String,
    pub color: Color32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TitleBlock {
    pub title: String,
    pub site: String,
    pub author: String,
    pub revision: String,
    /// Updated automatically each time the drawing is saved.
    pub date: String,
}

/// How much bigger or smaller each arrowhead size draws than the usual one.
pub const ARROW_SCALES: [f32; 4] = [0.65, 1.0, 1.5, 2.1];
pub const ARROW_SIZE_NAMES: [&str; 4] = ["Small", "Medium", "Large", "Extra large"];
/// Visio's own arrow size numbers for the same four (its BeginArrowSize and EndArrowSize cells run 0 to 6; 2 is its medium).
pub const VISIO_ARROW_SIZES: [u8; 4] = [1, 2, 4, 6];

/// The usual solidity of the box behind a line's text: 92 % (what it always was, 235 of 255).
pub const USUAL_LABEL_BOX: u8 = 92;

pub(super) fn usual_label_box() -> u8 {
    USUAL_LABEL_BOX
}

pub(super) fn is_usual_label_box(n: &u8) -> bool {
    *n == USUAL_LABEL_BOX
}

pub(super) fn medium_arrow() -> u8 {
    1
}

pub(super) fn is_medium_arrow(n: &u8) -> bool {
    *n == 1
}

impl Connector {
    /// Is the dot at the start (`at_start`) or the end of this line sitting on one of the device's own ports? Such a dot is centred exactly on the port;
    /// any other dot sits just short of the shape it points at, like an arrowhead.
    pub fn dot_on_port(&self, at_start: bool) -> bool {
        let (arrow, end) = if at_start { (self.start_arrow, &self.from) } else { (self.end_arrow, &self.to) };
        arrow == ArrowHead::Dot && matches!(end, End::Point { idx, .. } if *idx >= 4)
    }

    /// The white box behind this line's text and port names, with the see-through the line asks for (a damaged number counts as 100).
    pub fn label_box_color(&self) -> Color32 {
        Color32::from_rgba_unmultiplied(255, 255, 255, (self.label_box.min(100) as f32 * 2.55).round() as u8)
    }

    /// The size factor of this line's arrowheads (a damaged size counts as medium).
    pub fn arrow_scale(&self) -> f32 {
        ARROW_SCALES.get(self.arrow_size as usize).copied().unwrap_or(1.0)
    }

    /// The nearest of the four sizes to a Visio arrow size number.
    pub fn arrow_size_from_visio(n: f32) -> u8 {
        if n <= 1.5 { 0 } else if n <= 2.5 { 1 } else if n <= 4.5 { 2 } else { 3 }
    }

    /// Where the label goes on a route: the middle, or where it was dragged to.
    pub fn label_spot(&self, path: &[Pos2]) -> Pos2 {
        match self.label_at {
            Some(f) if f.is_finite() => polyline_at(path, f),
            _ => polyline_mid(path),
        }
    }

    pub fn new(id: u64, from: End, to: End, routing: Routing) -> Self {
        let style = Style {
            line: Color32::from_rgb(0x44, 0x72, 0xC4),
            line_width: 1.5,
            text_color: Color32::from_gray(30),
            ..Style::default()
        };
        Connector {
            id,
            from,
            to,
            routing,
            start_arrow: ArrowHead::None,
            end_arrow: ArrowHead::Filled,
            text: String::new(),
            style,
            layer: None,
            start_label: String::new(),
            end_label: String::new(),
            data: Vec::new(),
            link_type: None,
            parallel: None,
            bundle_end: None,
            waypoints: Vec::new(),
            snap_undo: None,
            dimension: false,
            label_at: None,
            start_label_at: None,
            end_label_at: None,
            group: None,
            bundle_of: None,
            rounded: false,
            arrow_size: 1,
            label_box: USUAL_LABEL_BOX,
        }
    }
}
