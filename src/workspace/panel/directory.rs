use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::{PanelSort, PanelState};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FileAttributes {
    pub read_only: bool,
    pub hidden: bool,
    pub system: bool,
    pub archive: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DirectoryEntry {
    pub path: PathBuf,
    pub link: Option<Box<LinkInfo>>,
    pub name: String,
    pub is_directory: bool,
    pub is_parent: bool,
    pub is_hidden: bool,
    pub size: Option<u64>,
    pub modified: Option<SystemTime>,
    pub created: Option<SystemTime>,
    pub attributes: FileAttributes,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LinkStatus {
    Valid,
    Broken,
    Unavailable,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LinkInfo {
    pub target: Option<PathBuf>,
    pub status: LinkStatus,
}

impl LinkInfo {
    pub fn target_text(&self) -> std::borrow::Cow<'_, str> {
        self.target
            .as_deref()
            .map_or_else(|| "Unavailable".into(), Path::to_string_lossy)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DirectorySnapshot {
    pub directory: PathBuf,
    pub entries: Vec<DirectoryEntry>,
    pub selected: usize,
}

impl PanelState {
    pub fn replace_directory(
        &mut self,
        directory: PathBuf,
        entries: Vec<DirectoryEntry>,
        selected: usize,
        configured_scroll_offset: usize,
    ) {
        self.revision = self.revision.wrapping_add(1);
        self.directory = directory;
        self.entries = entries;
        self.marked.clear();

        self.selected = selected.min(self.entries.len().saturating_sub(1));
        self.all_entries = self.entries.clone();
        self.apply_view(self.selected_path().map(Path::to_path_buf));

        self.viewport.scroll = 0;
        self.viewport
            .ensure_visible(self.selected, self.entries.len(), configured_scroll_offset);
    }

    pub fn refresh_directory(
        &mut self,
        snapshot: DirectorySnapshot,
        configured_scroll_offset: usize,
    ) {
        self.revision = self.revision.wrapping_add(1);
        let previous_scroll = self.viewport.scroll;

        self.directory = snapshot.directory;
        self.entries = snapshot.entries;
        self.selected = snapshot.selected.min(self.entries.len().saturating_sub(1));
        self.all_entries = self.entries.clone();
        self.apply_view(self.selected_path().map(Path::to_path_buf));

        self.viewport.scroll = previous_scroll;
        self.viewport
            .ensure_visible(self.selected, self.entries.len(), configured_scroll_offset);
    }

    pub fn set_sort(&mut self, sort: PanelSort, scroll_offset: usize) {
        let selected_path = self.selected_path().map(Path::to_path_buf);
        self.sort = sort;
        self.sort.sort(&mut self.entries);
        self.restore_selection(selected_path.as_deref());
        self.viewport
            .ensure_visible(self.selected, self.entries.len(), scroll_offset);
    }

    pub fn set_show_hidden(&mut self, show: bool, scroll_offset: usize) {
        // Keep the original, unfiltered snapshot in its filesystem order.
        if !self.hide_hidden && self.all_entries.is_empty() {
            self.all_entries = self.entries.clone();
            if self.sort != PanelSort::default() {
                PanelSort::default().sort(&mut self.all_entries);
            }
        }

        let selected_path = self.selected_path().map(Path::to_path_buf);
        self.hide_hidden = !show;
        self.entries = self.all_entries.clone();

        self.apply_view(selected_path);

        self.viewport
            .ensure_visible(self.selected, self.entries.len(), scroll_offset);
    }

    fn apply_view(&mut self, selected_path: Option<PathBuf>) {
        if self.hide_hidden {
            self.entries
                .retain(|entry| entry.is_parent || !entry.is_hidden);
        }

        if self.sort != PanelSort::default() {
            self.sort.sort(&mut self.entries);
        }
        self.restore_selection(selected_path.as_deref());

        self.marked.retain(|path| {
            self.entries
                .iter()
                .any(|entry| !entry.is_parent && entry.path == *path)
        });
    }

    fn restore_selection(&mut self, selected_path: Option<&Path>) {
        self.selected = selected_path
            .and_then(|path| self.entries.iter().position(|entry| entry.path == path))
            .unwrap_or_else(|| self.selected.min(self.entries.len().saturating_sub(1)));
    }
}
