use std::borrow::Cow;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Margin, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::app::AppState;
use crate::finder::{FinderEntryKind, FinderMode, FinderResult, FinderState};
use crate::icons::{EntryIconKind, IconMode, resolve_for_theme};
use crate::theme::Theme;
use crate::workspace::PanelStyle;

use super::layout::{PreviewLayout, preview_layout as resolve_preview_layout};
use activity::SearchActivity;

mod activity;

const FINDER_MEDIA_PERCENT: u16 = 70;
// Leave a wide character and a gap before optional input indicators.
const QUERY_TAIL_CELLS: usize = 3;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FinderLayout {
    pub modal: Rect,
    pub results: Rect,
    pub results_inner: Rect,
    pub input: Rect,
    pub input_inner: Rect,
    pub preview: PreviewLayout,
}

pub fn modal_area(area: Rect) -> Rect {
    let width = if area.width >= 20 {
        (area.width.saturating_mul(4) / 5).max(20)
    } else {
        area.width
    }
    .min(area.width);
    let height = if area.height >= 5 {
        (area.height.saturating_mul(4) / 5).max(5)
    } else {
        area.height
    }
    .min(area.height);

    Rect::new(
        area.x + area.width.saturating_sub(width) / 2,
        area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    )
}

pub fn resolve_layout(area: Rect) -> FinderLayout {
    let modal = modal_area(area);
    let [left, right] =
        Layout::horizontal([Constraint::Ratio(1, 2), Constraint::Ratio(1, 2)]).areas(modal);
    let [results, input] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(3)]).areas(left);

    FinderLayout {
        modal,
        results,
        results_inner: results.inner(Margin {
            horizontal: 1,
            vertical: 1,
        }),
        input,
        input_inner: input.inner(Margin {
            horizontal: 1,
            vertical: 1,
        }),
        preview: resolve_preview_layout(right, FINDER_MEDIA_PERCENT, PanelStyle::Framed),
    }
}

pub fn visible_rows(area: Rect) -> usize {
    usize::from(resolve_layout(area).results_inner.height)
}

pub fn preview_layout(area: Rect) -> PreviewLayout {
    resolve_layout(area).preview
}

pub fn draw(frame: &mut Frame<'_>, state: &AppState, theme: &Theme, tick: usize) {
    let layout = resolve_layout(frame.area());
    let background = Style::default().bg(theme.float_background);
    super::floating::clear(frame, layout.modal, theme.float_background);
    let title_style = Style::default()
        .fg(theme.active_title)
        .add_modifier(if theme.title_bold {
            Modifier::BOLD
        } else {
            Modifier::empty()
        });

    for (area, title) in [(layout.results, "Results"), (layout.input, "Find Files")] {
        super::chrome::draw_titled_block(
            frame,
            area,
            Block::default()
                .style(background)
                .borders(Borders::ALL)
                .border_set(theme.border_set())
                .border_style(Style::default().fg(theme.active_border)),
            title,
            title_style,
            background,
        );
    }

    let activity = (state.finder.mode == FinderMode::Searching && state.finder.error.is_none())
        .then(|| SearchActivity::new(tick, state.workspace.icon_mode == IconMode::None));
    draw_results(
        frame,
        layout.results_inner,
        state,
        theme,
        background,
        activity,
    );
    draw_input(frame, layout.input_inner, state, theme, activity);

    super::preview::draw_with_chrome(
        frame,
        layout.preview,
        state,
        theme,
        super::preview::PreviewChrome {
            title: "Preview",
            panel_style: PanelStyle::Framed,
            background_color: theme.float_background,
            border_color: theme.active_border,
            title_color: theme.active_title,
        },
    );
}

fn draw_results(
    frame: &mut Frame<'_>,
    inner: Rect,
    state: &AppState,
    theme: &Theme,
    background: Style,
    activity: Option<SearchActivity>,
) {
    if inner.is_empty() {
        return;
    }

    let pane_rows = usize::from(inner.height);
    let result_rows = state.finder.result_rows(pane_rows);
    let scanner = activity
        .filter(|_| result_rows < pane_rows)
        .map(|activity| activity.scanner(usize::from(inner.width), theme));
    let first = state.finder.viewport.scroll.min(state.finder.results.len());
    let last = first
        .saturating_add(result_rows)
        .min(state.finder.results.len());
    let mut items = state.finder.results[first..last]
        .iter()
        .enumerate()
        .map(|(visible, result)| {
            result_item(
                result,
                first + visible == state.finder.selected,
                usize::from(inner.width),
                state,
                theme,
                background,
            )
        })
        .collect::<Vec<_>>();
    if let Some(line) = scanner {
        items.push(ListItem::new(line));
    } else if items.is_empty() {
        items.push(ListItem::new(empty_results(&state.finder, theme)));
    }

    frame.render_widget(List::new(items).style(background), inner);
}

fn empty_results<'a>(finder: &'a FinderState, theme: &Theme) -> Line<'a> {
    if let Some(error) = &finder.error {
        return Line::styled(error.as_str(), theme.error);
    }

    if finder.mode == FinderMode::Insert {
        return Line::default();
    }

    if finder.cancelled {
        return Line::styled("Search stopped", theme.inactive_title);
    }

    Line::styled("No results", theme.inactive_title)
}

fn result_item<'a>(
    result: &'a FinderResult,
    selected: bool,
    width: usize,
    state: &AppState,
    theme: &Theme,
    background: Style,
) -> ListItem<'a> {
    let path = result.relative_path.as_str();
    let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
    let icon_kind = match result.kind {
        FinderEntryKind::File => EntryIconKind::File,
        FinderEntryKind::Directory => EntryIconKind::Directory,
    };
    let icon = resolve_for_theme(state.workspace.icon_mode, name, icon_kind, theme);
    let (icon_color, name_color) = if result.is_hidden {
        (theme.hidden, theme.hidden)
    } else {
        (
            icon.themed_display_color(icon_kind, theme),
            icon.file_label_color(name, icon_kind, theme, state.workspace.color_file_names),
        )
    };

    let mut spans = Vec::with_capacity(7);
    spans.extend([
        Span::raw(" "),
        Span::styled(icon.glyph, icon_color),
        Span::raw(icon.spacer()),
    ]);
    let mut line = Line::from(spans);
    let directory = result.kind == FinderEntryKind::Directory;
    let name_width = width.saturating_sub(line.width() + usize::from(directory));
    let name_style = Style::default().fg(name_color).add_modifier(Modifier::BOLD);
    line.push_span(Span::styled(
        fit_name(name, name_width, directory),
        name_style,
    ));
    if directory {
        line.push_span(Span::styled("/", name_style));
    }

    let parent_width = width.saturating_sub(line.width() + 2);
    if !parent.is_empty() && parent_width > 0 {
        let parent_color = if selected {
            theme.inactive_title
        } else {
            super::blend_color(theme.hidden, theme.inactive_title, 1.0 / 3.0)
        };
        line.push_span("  ");
        line.push_span(Span::styled(fit_parent(parent, parent_width), parent_color));
    }

    if selected && theme.selected_text != theme.text {
        for span in &mut line.spans {
            span.style = span.style.fg(theme.selected_text);
        }
    }

    ListItem::new(line).style(if selected {
        Style::default().fg(theme.selected_text).bg(theme.selected)
    } else {
        background.fg(theme.text)
    })
}

fn fit_name(name: &str, width: usize, directory: bool) -> Cow<'_, str> {
    if width == 0 {
        return Cow::Borrowed("");
    }
    if name.width() <= width {
        return Cow::Borrowed(name);
    }

    let extension = name
        .rfind('.')
        .filter(|&dot| !directory && dot > 0 && name[dot..].width() < width)
        .map_or("", |dot| &name[dot..]);
    let mut remaining = width - 1 - extension.width();
    let mut label = String::new();
    for grapheme in name.graphemes(true) {
        let cells = grapheme.width();
        if cells > remaining {
            break;
        }
        label.push_str(grapheme);
        remaining -= cells;
    }
    label.push('…');
    label.push_str(extension);
    Cow::Owned(label)
}

fn fit_parent(parent: &str, width: usize) -> Cow<'_, str> {
    if parent.width() <= width {
        return Cow::Borrowed(parent);
    }

    let tail = visible_tail(parent, width - 1);
    let suffix = tail.find('/').map_or(tail, |slash| &tail[slash..]);
    Cow::Owned(format!("…{suffix}"))
}

fn visible_tail(text: &str, mut width: usize) -> &str {
    for (index, grapheme) in text.grapheme_indices(true).rev() {
        let cells = grapheme.width();
        if cells > width {
            return &text[index + grapheme.len()..];
        }
        width -= cells;
    }
    text
}

fn draw_input(
    frame: &mut Frame<'_>,
    inner: Rect,
    state: &AppState,
    theme: &Theme,
    activity: Option<SearchActivity>,
) {
    if inner.is_empty() {
        return;
    }

    let prompt = format!("> {}", state.finder.pattern);
    let available = usize::from(inner.width);
    let inserting = state.finder.mode == FinderMode::Insert;
    let mut status = finder_status(&state.finder, available);
    let inline_error = state.finder.error.is_some() && !state.finder.results.is_empty();
    if inserting && !inline_error && prompt.width() + 1 + status.width() > available {
        status.clear();
    }

    let detail_width = available.saturating_sub(QUERY_TAIL_CELLS);
    if !state.pending_keys.is_empty()
        && status.width() + 2 + state.pending_keys.width() <= detail_width
    {
        status.push_str("  ");
        status.push_str(&state.pending_keys);
    }

    let label = Span::styled(status, theme.inactive_title);
    let mut right = Line::default();
    if let Some(activity) = activity
        && detail_width >= label.width() + 2
    {
        right.push_span(activity.spinner(theme));
        right.push_span(" ");
    }
    right.push_span(label);

    // The gap before the status also holds the insertion cursor.
    let right_width = if inserting {
        // An error beside existing matches must still leave room to edit the pattern.
        let reserved = 1 + prompt.width().min(available / 2);
        right.width().min(available.saturating_sub(reserved))
    } else {
        right.width().min(available)
    };
    let gap = usize::from(inserting || right_width > 0);
    let left_width = available.saturating_sub(right_width + gap);
    let visible = visible_tail(&prompt, left_width);
    let left = Rect::new(inner.x, inner.y, left_width as u16, 1);
    let right_area = Rect::new(
        inner.right() - right_width as u16,
        inner.y,
        right_width as u16,
        1,
    );
    frame.render_widget(Line::styled(visible, theme.text), left);
    frame.render_widget(right, right_area);

    if inserting {
        frame.set_cursor_position((inner.x + visible.width() as u16, inner.y));
    }
}

fn finder_status(finder: &FinderState, available: usize) -> String {
    if let Some(error) = &finder.error {
        return format!("Error: {error}");
    }

    let total = finder.results.len();
    match finder.mode {
        FinderMode::Insert => return "INSERT".to_owned(),
        FinderMode::Closed => return String::new(),
        FinderMode::Searching if total == 0 => return "0".to_owned(),
        FinderMode::Searching | FinderMode::Normal => {}
    }

    let current = if total == 0 { 0 } else { finder.selected + 1 };
    let detail_width = available.saturating_sub(QUERY_TAIL_CELLS);
    let outcome = if finder.cancelled && total > 0 {
        "stopped"
    } else if finder.truncated {
        "truncated"
    } else {
        ""
    };
    let mut value = format!("{current} / {total}");
    if value.len() > available
        || (!outcome.is_empty() && value.len() + 3 + outcome.len() > detail_width)
    {
        value = format!("{current}/{total}");
        if value.len() > available {
            return total.to_string();
        }
    }

    if !outcome.is_empty() && value.len() + 1 + outcome.len() <= detail_width {
        let separator = if value.len() + 3 + outcome.len() <= detail_width {
            " · "
        } else {
            " "
        };
        value.push_str(separator);
        value.push_str(outcome);
    }

    if finder.skipped > 0 {
        let skipped = format!(" · skipped {}", finder.skipped);
        if value.width() + skipped.width() <= detail_width {
            value.push_str(&skipped);
        }
    }

    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modal_is_bounded_and_reports_consistent_result_rows() {
        for area in [Rect::new(0, 0, 10, 3), Rect::new(0, 0, 100, 40)] {
            let modal = modal_area(area);
            assert!(modal.width <= area.width);
            assert!(modal.height <= area.height);
            assert_eq!(
                visible_rows(area),
                usize::from(resolve_layout(area).results_inner.height)
            );
        }
        assert_eq!(
            modal_area(Rect::new(0, 0, 200, 100)),
            Rect::new(20, 10, 160, 80)
        );
    }

    #[test]
    fn finder_uses_three_independent_titled_regions() {
        let layout = resolve_layout(Rect::new(0, 0, 100, 40));
        assert_eq!(layout.results.x, layout.input.x);
        assert_eq!(layout.results.width, layout.input.width);
        assert_eq!(layout.results.bottom(), layout.input.top());
        assert_eq!(layout.input.bottom(), layout.modal.bottom());
        assert_eq!(layout.preview.panel.top(), layout.modal.top());
        assert_eq!(layout.preview.panel.bottom(), layout.modal.bottom());
        assert_eq!(layout.results.right(), layout.preview.panel.left());
        let content_height = layout
            .preview
            .inner
            .height
            .saturating_sub(layout.preview.separator.height);
        assert_eq!(
            layout.preview.media.height,
            (u32::from(content_height) * 70 / 100) as u16
        );
    }
}
