use std::path::is_separator;

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::dialogs::{DialogKind, FileConflict, FileConflictState};
use crate::file_operations::FileOperationKind;
use crate::preview::FileMetadata;
use crate::theme::DialogColors;
use crate::ui::chrome::{fit_name, visible_prefix, visible_tail};

use super::content::DialogContent;

const LABEL_WIDTH: usize = 10;

pub(super) fn build(
    state: &FileConflictState,
    conflict: &FileConflict,
    kind: DialogKind,
    colors: DialogColors,
    inner: Option<Rect>,
    key: &impl Fn(&'static str) -> Span<'static>,
) -> DialogContent {
    let source = conflict.source.to_string_lossy();
    let destination = conflict.destination.to_string_lossy();
    let filename = conflict
        .destination
        .file_name()
        .unwrap_or(conflict.destination.as_os_str())
        .to_string_lossy();
    let versions = [
        (
            "New",
            &conflict.new_metadata,
            source.as_ref(),
            destination.as_ref(),
        ),
        (
            "Existing",
            &conflict.existing_metadata,
            destination.as_ref(),
            source.as_ref(),
        ),
    ];
    // Reserve one cell on either side for the frame and one for padding.
    let preferred = source
        .width()
        .max(destination.width())
        .max(super::PREFERRED_WIDTH - 4);
    let width = inner.map_or(preferred, |area| {
        preferred.min(usize::from(area.width.saturating_sub(2)))
    });
    let rows = inner.map_or(usize::MAX, |area| usize::from(area.height));
    let mut actions = actions(state, width + 2, rows, key);
    let detail_rows = rows.saturating_sub(actions.len() + 1);
    let mut body = Vec::new();
    if rows == 1 {
        let controls = &mut actions[0];
        let remaining = width.saturating_sub(controls.width());
        if remaining > 0 {
            let mut line = heading(&filename, state, Some(remaining), colors);
            line.spans.append(&mut controls.spans);
            *controls = line;
        }
    } else {
        body.push(heading(&filename, state, inner.map(|_| width), colors));
    }

    if detail_rows >= 2 {
        let split = detail_rows >= 6
            && inner.is_some()
            && versions.iter().any(|(_, meta, _, _)| {
                LABEL_WIDTH + meta.size.width() + 1 + meta.modified.width() > width
            });
        let show_metadata = detail_rows >= 4;
        let spacing = detail_rows - 2 * (1 + usize::from(show_metadata) + usize::from(split));
        if spacing >= 3 {
            body.push(Line::default());
        }

        for (index, (label, metadata, path, other)) in versions.into_iter().enumerate() {
            if index == 1 && spacing >= 2 {
                body.push(Line::default());
            }

            let mut line = Line::from(Span::styled(
                format!(" {label:<LABEL_WIDTH$}"),
                Style::default().add_modifier(Modifier::BOLD),
            ));
            if show_metadata {
                append_metadata(&mut body, line, metadata, inner.map(|_| width), split);
                line = Line::raw(" ");
            }

            let space = (width + 1).saturating_sub(line.width());
            append_path(&mut line, path, other, space, colors);
            body.push(line);
        }
        if spacing >= 1 {
            body.push(Line::default());
        }
    }

    DialogContent {
        title: match state.request.kind() {
            Some(FileOperationKind::Move) => "Move conflict",
            _ => "Copy conflict",
        },
        body,
        actions,
        kind,
    }
}

fn heading(
    name: &str,
    state: &FileConflictState,
    width: Option<usize>,
    colors: DialogColors,
) -> Line<'static> {
    let total = state.conflicts.len();
    let current = state.current + 1;
    let mut position = if total > 1 {
        format!("{current} / {total}")
    } else {
        String::new()
    };
    let width = width.unwrap_or_else(|| name.width() + 2 + position.len());
    if total > 1 && name.width() + 2 + position.len() > width {
        position = format!("{current}/{total}");
        if position.len() + 1 >= width {
            position.clear();
        }
    }

    let count_width = position.len() + usize::from(!position.is_empty());
    let name = fit_name(name, width - count_width, false);
    let mut line = Line::from(Span::styled(
        format!(" {name}"),
        Style::default().add_modifier(Modifier::BOLD),
    ));
    if count_width > 0 {
        line.push_span(" ".repeat(width - name.width() - position.len()));
        line.push_span(Span::styled(position, colors.secondary));
    }
    line.push_span(" ");
    line
}

fn append_metadata(
    body: &mut Vec<Line<'static>>,
    mut line: Line<'static>,
    metadata: &FileMetadata,
    width: Option<usize>,
    split: bool,
) {
    let size = metadata.size.as_str();
    let modified = metadata.modified.as_str();
    let Some(width) = width else {
        line.push_span(format!("{size}  {modified}"));
        body.push(line);
        return;
    };

    let available = width.saturating_sub(LABEL_WIDTH);
    let size = if size.width() <= available
        && (split || size.width() + 1 + modified.width() <= available)
    {
        size
    } else {
        size.split_once(" (").map_or(size, |(value, _)| value)
    };
    if size.width() <= available {
        line.push_span(size.to_owned());
    }

    if split {
        body.push(line);
        line = Line::raw(" ");
    }

    // A partial timestamp or byte count can suggest a different version of the file.
    let room = (width + 1).saturating_sub(line.width() + usize::from(!split));
    let date = modified.split_whitespace().next().unwrap_or("");
    if let Some(value) = [modified, date]
        .into_iter()
        .find(|value| !value.is_empty() && value.width() <= room)
    {
        let gap = width + 1 - line.width() - value.width();
        line.push_span(" ".repeat(if split { gap.min(LABEL_WIDTH) } else { gap }));
        line.push_span(value.to_owned());
    }
    body.push(line);
}

fn append_path(
    line: &mut Line<'static>,
    path: &str,
    other: &str,
    width: usize,
    colors: DialogColors,
) {
    if width < 3 {
        return;
    }

    let divergence: usize = path
        .graphemes(true)
        .zip(other.graphemes(true))
        .take_while(|(a, b)| a == b)
        .map(|(part, _)| part.len())
        .sum();
    let first = path[..divergence].rfind(is_separator).map_or(0, |i| i + 1);
    let shared_tail: usize = path[first..]
        .split_inclusive(is_separator)
        .rev()
        .zip(other[first..].split_inclusive(is_separator).rev())
        .take_while(|(a, b)| a == b)
        .map(|(part, _)| part.len())
        .sum();
    let last = path[..path.len() - shared_tail]
        .trim_end_matches(is_separator)
        .len()
        .max(first);

    // Use the shared path layout only when the distinguishing component survives.
    if path.width() > width
        && let Some((head, tail)) = crate::ui::path::sections(path, width)
    {
        if last <= head.len() {
            append_highlight(
                line,
                &path[..first],
                &path[first..last],
                &format!("{}…{tail}", &head[last..]),
                colors,
            );
            return;
        }
        let tail_start = path.len() - tail.len();
        if first >= tail_start {
            append_highlight(
                line,
                &format!("{head}…{}", &path[tail_start..first]),
                &path[first..last],
                &path[last..],
                colors,
            );
            return;
        }
    }

    // Prefer the filename end, but keep the first difference even inside a long component.
    let (start, end) = if path.width() <= width {
        (0, path.len())
    } else {
        let tail_start = path.len() - visible_tail(path, width - 1).len();
        let focus = divergence - visible_tail(&path[..divergence], width / 3).len();
        let start = tail_start.min(focus);
        let end = if start == tail_start {
            path.len()
        } else {
            start + visible_prefix(&path[start..], width - 1 - usize::from(start > 0)).len()
        };
        (start, end)
    };

    let first = first.clamp(start, end);
    let last = last.clamp(first, end);
    let prefix = if start > 0 { "…" } else { "" };
    let suffix = if end < path.len() { "…" } else { "" };
    append_highlight(
        line,
        &format!("{prefix}{}", &path[start..first]),
        &path[first..last],
        &format!("{}{suffix}", &path[last..end]),
        colors,
    );
}

fn append_highlight(
    line: &mut Line<'static>,
    head: &str,
    difference: &str,
    tail: &str,
    colors: DialogColors,
) {
    line.push_span(Span::styled(head.to_owned(), colors.secondary));
    line.push_span(Span::styled(
        difference.to_owned(),
        Style::default()
            .fg(colors.accent)
            .add_modifier(Modifier::BOLD),
    ));
    line.push_span(Span::styled(tail.to_owned(), colors.secondary));
}

fn actions(
    state: &FileConflictState,
    width: usize,
    rows: usize,
    key: &impl Fn(&'static str) -> Span<'static>,
) -> Vec<Line<'static>> {
    let mut actions = Vec::new();
    let mut line = Line::default();
    if state.is_batch() {
        let check = if state.apply_to_all { "[x]" } else { "[ ]" };
        let inline = rows <= 2;
        let full = !inline && width >= " [ ] Apply to all remaining conflicts ".len();
        let label = if !inline && width >= " [ ] Apply to all ".len() {
            " Apply to "
        } else {
            " "
        };
        line.push_span(format!(" {check}{label}"));
        line.push_span(key("a"));
        if full {
            line.push_span("ll remaining conflicts");
        } else if !inline || width >= " [x] all  O S C".len() {
            line.push_span("ll");
        }

        if inline {
            line.push_span("  ");
        } else {
            actions.push(line);
            line = Line::default();
        }
    }

    if line.spans.is_empty() && width > 5 {
        line.push_span(" ");
    }
    let remaining = width.saturating_sub(line.width());
    let full = remaining >= "Overwrite Skip Cancel".len();
    let gap = if remaining >= "Overwrite   Skip   Cancel".len() {
        "   "
    } else {
        " "
    };
    line.push_span(key("O"));
    if full {
        line.push_span("verwrite");
    }
    line.push_span(gap);
    line.push_span(key("S"));
    if full {
        line.push_span("kip");
    }
    line.push_span(gap);
    line.push_span(key("C"));
    if full {
        line.push_span("ancel");
    }
    actions.push(line);
    actions
}
