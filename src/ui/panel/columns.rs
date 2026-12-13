use ratatui::style::Color;
use ratatui::text::Span;

use crate::file_time::{TimeFormat, format_utc};
use crate::icons::IconMode;
use crate::workspace::{DirectoryEntry, LineNumberMode, PanelColumns};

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

    pub fn append(
        self,
        spans: &mut Vec<Span<'_>>,
        entry: &DirectoryEntry,
        padding: usize,
        color: Color,
    ) {
        if entry.is_parent || (self.size == 0 && self.modified == 0) {
            return;
        }

        spans.push(Span::raw(" ".repeat(padding)));
        if self.size != 0 {
            let size = if entry.is_directory {
                "<DIR>".to_owned()
            } else {
                entry
                    .size
                    .map(|bytes| format_size(bytes, self.size == SHORT_SIZE))
                    .unwrap_or_else(|| "-".to_owned())
            };
            spans.push(Span::styled(
                format!("{size:>width$}", width = self.size + GAP),
                color,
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

pub(super) fn format_size(bytes: u64, short: bool) -> String {
    if bytes < 1024 {
        return if short {
            format!("{bytes}B")
        } else {
            format!("{bytes} B")
        };
    }

    let mut value = bytes as f64 / 1024.0;
    let mut unit = 'K';
    for next in ['M', 'G', 'T', 'P', 'E'] {
        if value < 1024.0 {
            break;
        }
        value /= 1024.0;
        unit = next;
    }

    if short {
        if value < 99.95 {
            format!("{value:.1}{unit}")
        } else {
            format!("{value:.0}{unit}")
        }
    } else {
        format!("{value:.2} {unit}iB")
    }
}
