// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! Chart wizards that build a whole diagram from a table (CSV, Excel or a SQLite file): an **org chart**
//! (name, boss, optional title and department, laid out as a tree) and a **Gantt chart** (task, start, end or
//! days, optional owner and % done, drawn on a month scale with milestones and a "today" line). Each is
//! made as a new generated page; running the wizard again replaces it.

use crate::app::*;
use crate::arrange::{Layout, compute};
use crate::model::*;
use crate::vlanview::{banner, finish_page};
use eframe::egui::{self, Align2, Color32, RichText, Vec2, pos2, vec2};
use std::collections::HashMap;

/// People in one org chart / tasks in one Gantt chart.
pub const MAX_ROWS: usize = 1500;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Org,
    Gantt,
    Timeline,
    /// An Active Directory export (distinguished names) drawn as a tree of the domain, its OUs and what is in them.
    Directory,
}

#[derive(Default)]
pub struct WizardState {
    pub open: Option<Kind>,
    pub path: String,
    pub tables: Vec<String>,
    pub table: String,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// Chosen columns by position (None: not used). Org: name, boss, title, department, id. Gantt: task, start, end, days, owner, done.
    pub cols: [Option<usize>; 6],
    /// Gantt: the column that names the tasks each task waits for.
    pub depends: Option<usize>,
    pub message: String,
}

mod dates;
mod common;
mod org;
mod directory;
mod timeline;
mod gantt;
mod window;

pub use dates::*;
pub use common::*;
pub use org::*;
pub use directory::*;
pub use timeline::*;
pub use gantt::*;

#[cfg(test)]
mod tests;
