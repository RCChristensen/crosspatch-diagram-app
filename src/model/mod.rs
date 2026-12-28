// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Document model: pages, shapes, connectors and their geometry (in page units, 96 per inch).

use eframe::egui::{Color32, Pos2, Rect, Vec2, pos2, vec2};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

pub const PX_PER_INCH: f32 = 96.0;
/// Width of a swimlane's title band.
pub const SWIMLANE_HEADER: f32 = 36.0;

mod kinds;
mod style;
mod shape;
mod outline;
mod connector;
mod page;
mod geometry;
mod document;

pub use kinds::*;
pub use style::*;
pub use shape::*;
pub use outline::*;
pub use connector::*;
pub use page::*;
pub use geometry::*;
pub use document::*;

#[cfg(test)]
mod tests;
