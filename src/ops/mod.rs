// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Document operations: undo, selection, clipboard, arrange, styles, pages, files, shortcuts.

use crate::app::*;
use crate::model::*;
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers, Pos2, Rect, Vec2, pos2, vec2};
use std::path::PathBuf;

/// Most shapes (and half-counted lines) all the undo steps together may hold.
pub const UNDO_WEIGHT_LIMIT: usize = 250_000;

mod selection;
mod edit;
pub use edit::{apply_direct_look, apply_port_link_look, is_direct_pair, is_port_link};
#[cfg(test)]
pub use edit::words_of_copy;
mod pages;
mod files;
mod arrange;
mod shortcuts;

#[cfg(test)]
mod tests;
