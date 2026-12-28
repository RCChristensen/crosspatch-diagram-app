// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The kinds of shape and what each one is called and sized like.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ShapeKind {
    Rectangle,
    RoundedRect,
    Square,
    Ellipse,
    Circle,
    Triangle,
    RightTriangle,
    Diamond,
    Pentagon,
    Hexagon,
    Octagon,
    Star,
    Cross,
    Parallelogram,
    Trapezoid,
    // Flowchart
    Process,
    Decision,
    Terminator,
    Data,
    Document,
    MultiDocument,
    PredefinedProcess,
    ManualInput,
    Preparation,
    Database,
    OnPageRef,
    OffPageRef,
    Delay,
    Display,
    // Arrows
    ArrowRight,
    ArrowLeft,
    ArrowUp,
    ArrowDown,
    ArrowLeftRight,
    Chevron,
    Pentagon5Arrow,
    // Org chart / misc
    Person,
    Position,
    Container,
    // Cross-functional flowchart lane (title band on the left)
    Swimlane,
    Note,
    Callout,
    Cloud,
    // Network
    Switch,
    Router,
    Server,
    Monitor,
    Firewall,
    // Text block
    Text,
    // Imported outline/picture (Visio shapes, vendor icons)
    Custom,
}

impl ShapeKind {
    /// Other words people look a shape up by (the shapes panel search matches these as well as the name): "if" finds the decision diamond.
    pub fn search_words(self) -> &'static str {
        use ShapeKind::*;
        match self {
            Rectangle => "box block",
            RoundedRect => "box pill button",
            Square => "box block",
            Ellipse => "oval",
            Circle => "round dot ring",
            Triangle => "warning delta",
            Diamond | Decision => "decision if condition choice question branch yes no",
            Pentagon => "home plate",
            Star => "favorite rating",
            Cross => "plus add",
            Process => "step action task activity",
            Terminator => "start end begin stop oval",
            Data => "input output io",
            Document | MultiDocument => "report paper file page",
            PredefinedProcess => "subroutine subprocess",
            ManualInput => "keyboard type",
            Preparation => "setup initialize",
            Database => "db sql storage cylinder disk",
            OnPageRef => "connector link jump",
            OffPageRef => "page connector link jump",
            Delay => "wait pause",
            Display => "screen output",
            ArrowRight | ArrowLeft | ArrowUp | ArrowDown | ArrowLeftRight => "direction flow pointer",
            Chevron | Pentagon5Arrow => "step phase process flow",
            Person => "user actor people stick",
            Position => "role job org chart",
            Container => "group box frame region zone",
            Swimlane => "lane pool column",
            Note => "sticky comment annotation memo",
            Callout => "speech bubble balloon comment",
            Cloud => "internet wan cloud provider",
            Switch => "layer 2 l2 ethernet lan",
            Router => "layer 3 l3 gateway wan",
            Server => "host machine vm rack",
            Monitor => "screen computer pc display workstation desktop",
            Firewall => "security fw wall protect",
            Text => "label caption title words",
            _ => "",
        }
    }

    pub fn label(self) -> &'static str {
        use ShapeKind::*;
        match self {
            Rectangle => "Rectangle",
            RoundedRect => "Rounded rectangle",
            Square => "Square",
            Ellipse => "Ellipse",
            Circle => "Circle",
            Triangle => "Triangle",
            RightTriangle => "Right triangle",
            Diamond => "Diamond",
            Pentagon => "Pentagon",
            Hexagon => "Hexagon",
            Octagon => "Octagon",
            Star => "Star",
            Cross => "Cross",
            Parallelogram => "Parallelogram",
            Trapezoid => "Trapezoid",
            Process => "Process",
            Decision => "Decision",
            Terminator => "Start/End",
            Data => "Data",
            Document => "Document",
            MultiDocument => "Multiple documents",
            PredefinedProcess => "Subprocess",
            ManualInput => "Manual input",
            Preparation => "Preparation",
            Database => "Database",
            OnPageRef => "On-page reference",
            OffPageRef => "Off-page reference",
            Delay => "Delay",
            Display => "Display",
            ArrowRight => "Right arrow",
            ArrowLeft => "Left arrow",
            ArrowUp => "Up arrow",
            ArrowDown => "Down arrow",
            ArrowLeftRight => "Double arrow",
            Chevron => "Chevron",
            Pentagon5Arrow => "Block arrow",
            Person => "Person",
            Position => "Position",
            Container => "Container",
            Swimlane => "Swimlane",
            Note => "Note",
            Callout => "Callout",
            Cloud => "Cloud",
            Switch => "Switch",
            Router => "Router",
            Server => "Server",
            Monitor => "Workstation",
            Firewall => "Firewall",
            Text => "Text",
            Custom => "Custom shape",
        }
    }

    /// Default size when dropped, in page units.
    pub fn default_size(self) -> Vec2 {
        use ShapeKind::*;
        match self {
            Square | Circle | Star | Cross | Octagon | Pentagon | Hexagon => vec2(84.0, 84.0),
            OnPageRef => vec2(42.0, 42.0),
            OffPageRef => vec2(48.0, 54.0),
            Decision | Diamond => vec2(120.0, 84.0),
            ArrowUp | ArrowDown => vec2(60.0, 96.0),
            Person => vec2(60.0, 84.0),
            Position => vec2(150.0, 66.0),
            Container => vec2(288.0, 192.0),
            Swimlane => vec2(864.0, 144.0),
            Note => vec2(108.0, 96.0),
            Switch => vec2(96.0, 48.0),
            Router => vec2(78.0, 60.0),
            Server => vec2(60.0, 96.0),
            Monitor => vec2(84.0, 72.0),
            Firewall => vec2(84.0, 72.0),
            Text => vec2(120.0, 30.0),
            Custom => vec2(72.0, 72.0),
            Database => vec2(84.0, 96.0),
            _ => vec2(132.0, 72.0),
        }
    }

    pub fn default_text(self) -> String {
        use ShapeKind::*;
        match self {
            Decision => "Decision".into(),
            Terminator => "Start".into(),
            Process => "Process".into(),
            Position => "Name\nTitle".into(),
            Container => "Container".into(),
            Swimlane => "Lane".into(),
            Note => "Note".into(),
            Text => "Text".into(),
            _ => String::new(),
        }
    }

    /// Where the label sits: inside (default) or below the shape (for icons).
    pub fn label_below(self) -> bool {
        matches!(
            self,
            ShapeKind::Person | ShapeKind::Server | ShapeKind::Monitor | ShapeKind::Firewall | ShapeKind::Switch | ShapeKind::Router
        )
    }

    /// Container labels sit in a header band at the top.
    /// Shapes that hold other shapes (moving them carries their contents).
    pub fn is_container(self) -> bool {
        matches!(self, ShapeKind::Container | ShapeKind::Swimlane)
    }

    pub fn label_top(self) -> bool {
        matches!(self, ShapeKind::Container)
    }
}
