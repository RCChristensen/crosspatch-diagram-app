// Copyright (c) 2026 Richard Christensen. Released under the MIT License (see LICENSE). SPDX-License-Identifier: MIT
//! The file and folder pickers. The real program uses the system's panels (through the `rfd` library); under test they pick nothing and return at once, so a
//! test can run every command in the program without a window opening and waiting for someone to answer it.

#[cfg(not(test))]
pub use rfd::FileDialog;

#[cfg(test)]
#[derive(Default)]
pub struct FileDialog;

#[cfg(test)]
impl FileDialog {
    pub fn new() -> Self {
        FileDialog
    }
    pub fn set_title(self, _title: impl Into<String>) -> Self {
        self
    }
    pub fn add_filter(self, _name: impl Into<String>, _extensions: &[impl ToString]) -> Self {
        self
    }
    pub fn set_file_name(self, _name: impl Into<String>) -> Self {
        self
    }
    pub fn set_directory(self, _dir: impl AsRef<std::path::Path>) -> Self {
        self
    }
    pub fn pick_file(self) -> Option<std::path::PathBuf> {
        None
    }
    pub fn pick_files(self) -> Option<Vec<std::path::PathBuf>> {
        None
    }
    pub fn pick_folder(self) -> Option<std::path::PathBuf> {
        None
    }
    pub fn save_file(self) -> Option<std::path::PathBuf> {
        None
    }
}
