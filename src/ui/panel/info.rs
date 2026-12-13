use ratatui::Frame;
use ratatui::layout::{Margin, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use crate::file_time::{TimeFormat, format_utc};
use crate::filesystem::metadata::grouped_integer;
use crate::theme::Theme;
use crate::ui::chrome::draw_separator;
use crate::workspace::{DirectoryEntry, FileAttributes};

use super::columns::format_size;

const FULL_DATES: u16 = 27; // "Modified  DD.MM.YY HH:MM:SS"
const SHORT_DATES: u16 = 18; // "Mod DD.MM.YY HH:MM"

pub(super) fn draw(
    frame: &mut Frame<'_>,
    area: Rect,
    entry: Option<&DirectoryEntry>,
    theme: &Theme,
) {
    let background = Style::default().bg(theme.base);
    draw_separator(
        frame,
        Rect { height: 1, ..area },
        theme,
        background.fg(theme.line_number),
    );

    let entry = entry.filter(|item| !item.is_parent);
    let inner = area.inner(Margin::new(1, 0));
    let first = Rect::new(inner.x, inner.y + 1, inner.width, 1);
    let second = Rect {
        y: first.y + 1,
        ..first
    };
    let label = background.fg(theme.inactive_title);
    let bold = background.fg(theme.text).add_modifier(Modifier::BOLD);
    let attributes = attribute_spans(entry.map(|item| item.attributes).unwrap_or_default(), theme);

    if inner.height == 4 {
        let size = size_text(entry, first.width - 5);
        frame.render_widget(Span::styled(size, bold), first);
        frame.render_widget(Line::from(attributes).right_aligned(), first);
        draw_dates(
            frame,
            Rect {
                height: 2,
                ..second
            },
            entry,
            theme,
        );
        return;
    }

    let date_width = if inner.width >= 45 {
        FULL_DATES
    } else {
        SHORT_DATES
    };
    let (attr_label, label_width) = if inner.width >= 53 {
        ("Attributes", 12)
    } else {
        ("Attr", 5)
    };
    let field_width = inner.width - label_width - date_width - 2;
    let fields = Rect::new(inner.x + label_width, first.y, field_width, 1);
    frame.render_widget(Span::styled("Size", label), first);
    frame.render_widget(Span::styled(attr_label, label), second);
    frame.render_widget(Span::styled(size_text(entry, field_width), bold), fields);
    frame.render_widget(
        Line::from(attributes),
        Rect {
            y: second.y,
            ..fields
        },
    );

    let dates = Rect::new(inner.right() - date_width, first.y, date_width, 2);
    draw_dates(frame, dates, entry, theme);
}

fn draw_dates(frame: &mut Frame<'_>, area: Rect, entry: Option<&DirectoryEntry>, theme: &Theme) {
    let (modified, created, format, cells) = if area.width >= FULL_DATES {
        ("Modified", "Created", TimeFormat::DateAndSeconds, 17)
    } else {
        ("Mod", "Cre", TimeFormat::DateAndMinutes, 14)
    };
    for (y, caption, time) in [
        (area.y, modified, entry.and_then(|item| item.modified)),
        (area.y + 1, created, entry.and_then(|item| item.created)),
    ] {
        let rect = Rect::new(area.x, y, area.width - cells, 1);
        frame.render_widget(Span::styled(caption, theme.inactive_title), rect);
        let timestamp = time
            .and_then(|time| format_utc(time, format))
            .unwrap_or_else(|| "-".into());
        frame.render_widget(
            Span::styled(timestamp, theme.text),
            Rect::new(rect.right(), y, cells, 1),
        );
    }
}

fn size_text(entry: Option<&DirectoryEntry>, width: u16) -> String {
    let Some(entry) = entry else {
        return "-".into();
    };
    if entry.is_directory {
        return "<DIR>".into();
    }

    let Some(bytes) = entry.size else {
        return "-".into();
    };
    let exact = format!("{} B", grouped_integer(bytes));
    if exact.len() <= usize::from(width) {
        exact
    } else {
        format_size(bytes, width < 11)
    }
}

fn attribute_spans(flags: FileAttributes, theme: &Theme) -> Vec<Span<'static>> {
    let enabled = Style::default()
        .fg(theme.dialog_warning)
        .add_modifier(Modifier::BOLD);
    let empty = Style::default().fg(theme.inactive_title);
    [
        (flags.read_only, "R"),
        (flags.hidden, "H"),
        (flags.system, "S"),
        (flags.archive, "A"),
    ]
    .into_iter()
    .map(|(set, letter)| {
        if set {
            Span::styled(letter, enabled)
        } else {
            Span::styled("-", empty)
        }
    })
    .collect()
}
