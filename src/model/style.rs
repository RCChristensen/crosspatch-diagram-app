// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! How a shape or line is drawn: line patterns, alignment, fill patterns and the Style that holds them.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LinePattern {
    #[default]
    Solid,
    Dash,
    Dot,
    LongDash,
    DashDot,
}

impl LinePattern {
    pub const ALL: [LinePattern; 5] = [LinePattern::Solid, LinePattern::Dash, LinePattern::Dot, LinePattern::LongDash, LinePattern::DashDot];

    pub fn label(self) -> &'static str {
        match self {
            LinePattern::Solid => "Solid",
            LinePattern::Dash => "Dash",
            LinePattern::Dot => "Dot",
            LinePattern::LongDash => "Long dash",
            LinePattern::DashDot => "Dash-dot",
        }
    }

    /// Alternating dash and gap lengths, in line widths (dash, gap, dash, gap...), or None for a solid line.
    pub fn lengths(self) -> Option<&'static [f32]> {
        match self {
            LinePattern::Solid => None,
            LinePattern::Dash => Some(&[5.0, 3.0]),
            LinePattern::Dot => Some(&[1.0, 2.0]),
            LinePattern::LongDash => Some(&[10.0, 4.0]),
            LinePattern::DashDot => Some(&[6.0, 3.0, 1.0, 3.0]),
        }
    }

    /// The dash lengths and the gap lengths for a line `w` wide, as two lists.
    pub fn dashes_and_gaps(self, w: f32) -> Option<(Vec<f32>, Vec<f32>)> {
        let l = self.lengths()?;
        Some((l.iter().step_by(2).map(|x| x * w).collect(), l.iter().skip(1).step_by(2).map(|x| x * w).collect()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum HAlign {
    Left,
    #[default]
    Center,
    Right,
}

/// Where the label sits up and down inside its shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum VAlign {
    Top,
    #[default]
    Middle,
    Bottom,
}

/// Which way the label runs: across, or turned a quarter so it reads downwards or upwards.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TextDir {
    #[default]
    Across,
    Down,
    Up,
}

/// How a line is finished at its ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LineCap {
    #[default]
    Flat,
    Round,
    Square,
}

/// How a line turns at a corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LineJoin {
    #[default]
    Sharp,
    Round,
    Bevel,
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Style {
    pub fill: Color32,
    pub line: Color32,
    pub line_width: f32,
    pub pattern: LinePattern,
    pub text_color: Color32,
    pub font_size: f32,
    pub bold: bool,
    pub italic: bool,
    pub align: HAlign,
    pub shadow: bool,
    pub no_fill: bool,
    pub no_line: bool,
    /// Second color of a gradient fill (the fill color is the first); None is a plain fill.
    #[serde(default)]
    pub fill2: Option<Color32>,
    /// Gradient runs top to bottom (otherwise left to right).
    #[serde(default = "gradient_down")]
    pub grad_vertical: bool,
    /// How far the shadow falls: 0 small, 1 medium, 2 large.
    #[serde(default)]
    pub shadow_size: u8,
    /// Hatch pattern over the fill (0 none; see `FILL_PATTERNS`). Its ink is `fill2`, or the line color.
    #[serde(default)]
    pub fill_pattern: u8,
    /// Which font (see `fonts::CATALOG`); 0 is the default.
    #[serde(default)]
    pub font: u8,
    /// Effects (0 none, 1 small, 2 medium, 3 large): a halo, a faded edge, a raised edge, a block behind.
    #[serde(default)]
    pub glow: u8,
    #[serde(default)]
    pub soft_edge: u8,
    #[serde(default)]
    pub bevel: u8,
    #[serde(default)]
    pub depth: u8,
    /// A faint upside-down copy under the shape.
    #[serde(default)]
    pub reflection: bool,
    /// Where the label sits up and down, which way it runs, and the extra space (in points) kept clear around it inside the shape.
    #[serde(default, skip_serializing_if = "is_default")]
    pub valign: VAlign,
    #[serde(default, skip_serializing_if = "is_default")]
    pub text_dir: TextDir,
    #[serde(default, skip_serializing_if = "is_default")]
    pub margin: u8,
    /// How lines end and turn.
    #[serde(default, skip_serializing_if = "is_default")]
    pub cap: LineCap,
    #[serde(default, skip_serializing_if = "is_default")]
    pub join: LineJoin,
    /// A middle color for the gradient (halfway between the fill color and `fill2`); None is a two-color gradient.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_mid: Option<Color32>,
}

pub const FILL_PATTERNS: [&str; 8] = ["Solid", "Horizontal lines", "Vertical lines", "Diagonal lines /", "Diagonal lines \\", "Cross-hatch", "Grid", "Dots"];

pub(super) fn gradient_down() -> bool {
    true
}

impl Style {
    /// How far a shadow is offset, in page pixels.
    pub fn shadow_offset(&self) -> f32 {
        [4.0, 8.0, 12.0][self.shadow_size.min(2) as usize]
    }
}

impl Default for Style {
    fn default() -> Self {
        Style {
            fill: Color32::from_rgb(0x5B, 0x9B, 0xD5),
            line: Color32::from_rgb(0x41, 0x71, 0x9C),
            line_width: 1.0,
            pattern: LinePattern::Solid,
            text_color: Color32::WHITE,
            font_size: 12.0,
            bold: false,
            italic: false,
            align: HAlign::Center,
            shadow: false,
            no_fill: false,
            no_line: false,
            fill2: None,
            grad_vertical: true,
            shadow_size: 0,
            fill_pattern: 0,
            font: 0,
            glow: 0,
            soft_edge: 0,
            bevel: 0,
            depth: 0,
            reflection: false,
            valign: VAlign::Middle,
            text_dir: TextDir::Across,
            margin: 0,
            cap: LineCap::Flat,
            join: LineJoin::Sharp,
            fill_mid: None,
        }
    }
}
