use ratatui::style::Color;
use ratatui::text::Span;

use crate::file_time::{TimeFormat, format_utc};
use crate::icons::IconMode;
use crate::ui::file_info::{SizeFormat, format_size};
use crate::workspace::{DirectoryEntry, LineNumberMode, LinkStatus, PanelColumns};

const SIZE: usize = 11;
const SHORT_SIZE: usize = 5;
const DATE_TIME: usize = 14;
const DATE: usize = 8;
const GAP: usize = 2;

#[derive(Clone, Copy)]
pub(super) struct RowLayout {
    pub line_numbers: LineNumberMode,
    pub name_end: usize,
    size: usize,
    modified: usize,
}

impl RowLayout {
    pub fn new(
        width: u16,
        line_numbers: LineNumberMode,
        icons: IconMode,
        columns: PanelColumns,
    ) -> Self {
        // Keep the layout stable as the cursor moves and different entries scroll into view.
        let numbers = if line_numbers == LineNumberMode::Off {
            0
        } else {
            5
        };
        let icon = if icons == IconMode::None { 0 } else { 2 };
        let marker = 2;
        let min_name = 10;
        let width = usize::from(width);
        let available = width.saturating_sub(numbers + marker + icon + min_name);

        for (size, modified) in [
            (SIZE, DATE_TIME),
            (SIZE, DATE),
            (SHORT_SIZE, DATE),
            (SIZE, 0),
            (SHORT_SIZE, 0),
        ] {
            let size = if columns.size { size } else { 0 };
            let modified = if columns.modified { modified } else { 0 };
            let count = usize::from(size != 0) + usize::from(modified != 0);
            let reserved = size + modified + GAP * count + 1;
            if count != 0 && reserved <= available {
                return Self {
                    line_numbers,
                    name_end: width - reserved,
                    size,
                    modified,
                };
            }
        }

        Self {
            line_numbers,
            name_end: width,
            size: 0,
            modified: 0,
        }
    }

    // When icons are off, let the otherwise empty size column carry the marker
    // so link names stay aligned with ordinary entries.
    pub fn link_label(
        self,
        mode: IconMode,
        entry: &DirectoryEntry,
        glyph: &'static str,
    ) -> Option<&'static str> {
        if mode != IconMode::None || self.size == 0 {
            return None;
        }
        let link = entry.link.as_deref()?;
        Some(if self.size == SHORT_SIZE {
            match link.status {
                LinkStatus::Valid => "link",
                LinkStatus::Broken => "!link",
                LinkStatus::Unavailable => "link?",
            }
        } else {
            glyph
        })
    }

    pub fn append(
        self,
        spans: &mut Vec<Span<'_>>,
        entry: &DirectoryEntry,
        padding: usize,
        color: Color,
        link_label: Option<(&str, Color)>,
    ) {
        if entry.is_parent || (self.size == 0 && self.modified == 0) {
            return;
        }

        spans.push(Span::raw(" ".repeat(padding)));
        if self.size != 0 {
            let size = if let Some((label, _)) = link_label {
                label.to_owned()
            } else if entry.is_directory {
                "<DIR>".to_owned()
            } else {
                let format = if self.size == SHORT_SIZE {
                    SizeFormat::Short
                } else {
                    SizeFormat::Column
                };
                entry
                    .size
                    .map(|bytes| format_size(bytes, format))
                    .unwrap_or_else(|| "-".to_owned())
            };
            spans.push(Span::styled(
                format!("{size:>width$}", width = self.size + GAP),
                link_label.map_or(color, |(_, accent)| accent),
            ));
        }

        if self.modified != 0 {
            let format = if self.modified == DATE_TIME {
                TimeFormat::DateAndMinutes
            } else {
                TimeFormat::Date
            };
            let date = entry
                .modified
                .and_then(|time| format_utc(time, format))
                .unwrap_or_else(|| "-".to_owned());
            spans.push(Span::styled(
                format!("{date:>width$}", width = self.modified + GAP),
                color,
            ));
        }
    }
}
