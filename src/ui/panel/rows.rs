use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::ListItem;
use unicode_width::UnicodeWidthStr;

use crate::icons::{EntryIconKind, IconMode, resolve_for_theme};
use crate::search::match_ranges;
use crate::theme::Theme;
use crate::ui::chrome::{fit_name, visible_prefix, visible_tail};
use crate::workspace::{DirectoryEntry, LineNumberMode, PanelState};

use super::PanelOverlay;
use super::columns::RowLayout;

pub(super) fn entry_item<'a>(
    entry: &'a DirectoryEntry,
    index: usize,
    panel: &PanelState,
    layout: RowLayout,
    active: bool,
    overlay: &PanelOverlay<'_>,
    theme: &Theme,
) -> ListItem<'a> {
    let icon_kind = entry_icon_kind(entry);
    let icon = resolve_for_theme(overlay.icon_mode, entry.name.as_str(), icon_kind, theme);
    let marked = panel.is_marked(&entry.path);
    let icon_color = if entry.is_hidden && entry.link.is_none() {
        theme.hidden
    } else {
        icon.themed_display_color(icon_kind, theme)
    };
    let link_label = layout.link_label(overlay.icon_mode, entry, icon.glyph);

    let mut spans = vec![
        line_number_span(layout.line_numbers, index, panel.selected, theme),
        Span::styled(
            if marked {
                if overlay.icon_mode == IconMode::None {
                    "*"
                } else {
                    "●"
                }
            } else {
                " "
            },
            Style::default().fg(theme.active_title),
        ),
        Span::raw(" "),
    ];
    if link_label.is_none() {
        spans.push(Span::styled(icon.glyph, icon_color));
        spans.push(Span::raw(icon.spacer()));
    }
    let suffix = overlay.icon_mode.directory_suffix(&entry.name, icon_kind);
    let prefix_width = spans.iter().map(Span::width).sum::<usize>();
    let name_width = layout
        .name_end
        .saturating_sub(prefix_width + suffix.width());
    let name = name_spans(
        &entry.name,
        entry.is_directory,
        name_width,
        overlay.search.1.highlighted_query(overlay.search.0),
        overlay.search.1.current_match == Some(index)
            && overlay.search.1.highlight_panel == Some(overlay.search.0),
        theme,
        if entry.is_hidden {
            theme.hidden
        } else {
            icon.file_label_color(&entry.name, icon_kind, theme, overlay.color_file_names)
        },
    );
    let padding = name_width.saturating_sub(name.iter().map(Span::width).sum());
    spans.extend(name);
    spans.push(Span::styled(
        suffix,
        Style::default().fg(if entry.is_hidden {
            theme.hidden
        } else {
            theme.directory
        }),
    ));

    layout.append(
        &mut spans,
        entry,
        padding,
        theme.inactive_title,
        link_label.map(|label| (label, icon_color)),
    );

    let selected = active && index == panel.selected;
    let inactive_selected = !active && index == panel.selected && theme.inactive_selected.is_some();
    let visually_selected = active
        && !entry.is_parent
        && overlay.visual_anchor.is_some_and(|anchor| {
            (anchor.min(panel.selected)..=anchor.max(panel.selected)).contains(&index)
        });
    apply_selection_colors(
        &mut spans,
        selected,
        inactive_selected,
        visually_selected,
        theme,
    );

    ListItem::new(Line::from(spans)).style(selection_style(
        selected,
        inactive_selected,
        visually_selected,
        theme,
    ))
}

fn apply_selection_colors(
    spans: &mut [Span<'_>],
    selected: bool,
    inactive_selected: bool,
    visually_selected: bool,
    theme: &Theme,
) {
    if visually_selected {
        // Visual range contrast takes precedence over devicons and search highlights.
        for span in spans {
            span.style = span
                .style
                .fg(theme.visual_selection_text)
                .bg(theme.visual_selection_background);
        }
    } else if selected && theme.selected_text != theme.text {
        for span in spans {
            if span.style.bg.is_none() {
                span.style = span.style.fg(theme.selected_text);
            }
        }
    } else if inactive_selected {
        for span in spans {
            if span.style.bg.is_none() {
                span.style = span
                    .style
                    .fg(theme.inactive_selected_text.unwrap_or(theme.text));
            }
        }
    }
}

fn selection_style(
    selected: bool,
    inactive_selected: bool,
    visually_selected: bool,
    theme: &Theme,
) -> Style {
    if visually_selected {
        Style::default()
            .fg(theme.visual_selection_text)
            .bg(theme.visual_selection_background)
    } else if selected {
        Style::default().fg(theme.selected_text).bg(theme.selected)
    } else if inactive_selected {
        Style::default()
            .fg(theme.inactive_selected_text.unwrap_or(theme.text))
            .bg(theme.inactive_selected.unwrap())
    } else {
        Style::default().fg(theme.text)
    }
}

fn entry_icon_kind(entry: &DirectoryEntry) -> EntryIconKind {
    if entry.is_parent {
        EntryIconKind::Parent
    } else {
        EntryIconKind::entry(
            entry.is_directory,
            entry.link.as_ref().map(|link| link.status),
        )
    }
}

pub(super) fn name_spans<'a>(
    name: &'a str,
    directory: bool,
    width: usize,
    query: Option<&str>,
    current: bool,
    theme: &Theme,
    base_color: Color,
) -> Vec<Span<'a>> {
    let base_style = Style::default().fg(base_color);
    let ranges = match_ranges(name, query.unwrap_or_default());
    let Some(&(first, last)) = ranges.first().filter(|_| width >= 3) else {
        return vec![Span::styled(fit_name(name, width, directory), base_style)];
    };

    let match_style = if current {
        Style::default()
            .fg(theme.search_current_match_text)
            .bg(theme.search_current_match_background)
    } else {
        Style::default()
            .fg(theme.search_match_text)
            .bg(theme.search_match_background)
    };

    // Keep a match in view even when normal filename shortening would hide it.
    let (left, right) = match_window(name, first, last, width);
    let mut spans = Vec::new();
    if left != 0 {
        spans.push(Span::styled("…", base_style));
    }

    let mut cursor = left;
    for (start, end) in ranges {
        if start >= right {
            break;
        }

        let end = end.min(right);
        if cursor < start {
            spans.push(Span::styled(&name[cursor..start], base_style));
        }
        spans.push(Span::styled(&name[start..end], match_style));
        cursor = end;
    }

    if cursor < right {
        spans.push(Span::styled(&name[cursor..right], base_style));
    }
    if right != name.len() {
        spans.push(Span::styled("…", base_style));
    }

    spans
}

fn match_window(name: &str, first: usize, last: usize, width: usize) -> (usize, usize) {
    if name.width() <= width {
        return (0, name.len());
    }

    let room = width.saturating_sub(1);
    let prefix = visible_prefix(name, room);
    if last <= prefix.len() || first == 0 {
        return (0, prefix.len());
    }

    let tail = visible_tail(name, room);
    if first >= name.len() - tail.len() {
        return (name.len() - tail.len(), name.len());
    }

    let middle = room.saturating_sub(1);
    let context = middle.saturating_sub(name[first..last].width()) / 2;
    let start = first - visible_tail(&name[..first], context).len();
    let end = start + visible_prefix(&name[start..], middle).len();
    (start, end)
}

pub(super) fn line_number(mode: LineNumberMode, index: usize, selected: usize) -> String {
    if mode == LineNumberMode::Off {
        return String::new();
    }

    let value = if mode == LineNumberMode::Relative && index != selected {
        index.abs_diff(selected)
    } else {
        index + 1
    };

    if index == selected {
        format!("{value:<4} ")
    } else {
        format!("{value:>4} ")
    }
}

pub(super) fn line_number_span(
    mode: LineNumberMode,
    index: usize,
    selected: usize,
    theme: &Theme,
) -> Span<'static> {
    Span::styled(
        line_number(mode, index, selected),
        Style::default().fg(if index == selected {
            theme.current_line_number
        } else {
            theme.line_number
        }),
    )
}
