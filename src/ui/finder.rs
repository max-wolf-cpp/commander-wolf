use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Margin, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph};

use crate::app::AppState;
use crate::finder::{FinderEntryKind, FinderMode, FinderResult, FinderState};
use crate::icons::{EntryIconKind, IconMode, resolve_for_theme};
use crate::theme::Theme;
use crate::workspace::PanelStyle;

use super::layout::{PreviewLayout, preview_layout as resolve_preview_layout};
use activity::SearchActivity;

mod activity;

const FINDER_MEDIA_PERCENT: u16 = 70;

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

    // In a one-row pane the first match takes priority over the scanner.
    let scanner = activity
        .filter(|_| inner.height > 1 || state.finder.results.is_empty())
        .map(|activity| activity.scanner(usize::from(inner.width), theme));
    let result_rows = usize::from(inner.height) - usize::from(scanner.is_some());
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
                state,
                theme,
                background,
            )
        })
        .collect::<Vec<_>>();
    if let Some(line) = scanner {
        items.push(ListItem::new(line));
    } else if items.is_empty() {
        let message = match state.finder.error.as_deref() {
            Some(error) => Line::styled(error, background.fg(theme.error)),
            None => Line::styled("No results", background.fg(theme.inactive_title)),
        };
        items.push(ListItem::new(message));
    }

    frame.render_widget(List::new(items).style(background), inner);
}

fn result_item<'a>(
    result: &'a FinderResult,
    selected: bool,
    state: &AppState,
    theme: &Theme,
    background: Style,
) -> ListItem<'a> {
    let icon_kind = match result.kind {
        FinderEntryKind::File => EntryIconKind::File,
        FinderEntryKind::Directory => EntryIconKind::Directory,
    };
    let icon = resolve_for_theme(
        state.workspace.icon_mode,
        result.relative_path.as_str(),
        icon_kind,
        theme,
    );
    let mut spans = vec![
        Span::raw(" "),
        Span::styled(
            icon.glyph,
            Style::default().fg(if result.is_hidden {
                theme.hidden
            } else {
                icon.themed_display_color(icon_kind, theme)
            }),
        ),
        Span::raw(icon.spacer()),
        Span::styled(
            state
                .workspace
                .icon_mode
                .label(&result.relative_path, icon_kind),
            Style::default().fg(if result.is_hidden {
                theme.hidden
            } else {
                icon.file_label_color(
                    &result.relative_path,
                    icon_kind,
                    theme,
                    state.workspace.color_file_names,
                )
            }),
        ),
    ];
    if selected && theme.selected_text != theme.text {
        for span in &mut spans {
            span.style = span.style.fg(theme.selected_text);
        }
    }

    ListItem::new(Line::from(spans)).style(if selected {
        Style::default().fg(theme.selected_text).bg(theme.selected)
    } else {
        background.fg(theme.text)
    })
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

    let prompt = Line::styled(format!("> {}", state.finder.pattern), theme.text);
    let available = usize::from(inner.width);
    let mut status = finder_status(&state.finder);
    if !state.pending_keys.is_empty() {
        status.push_str("  ");
        status.push_str(&state.pending_keys);
    }

    let label = Span::styled(status, theme.inactive_title);
    let mut right = Line::default();
    if let Some(activity) = activity
        && available >= label.width() + 2
    {
        right.push_span(activity.spinner(theme));
        right.push_span(" ");
    }
    right.push_span(label);

    // Keep the running count visible even when a long pattern fills the input.
    let prompt_width = if activity.is_some() {
        available.saturating_sub(right.width() + 1)
    } else {
        prompt.width().min(available)
    };
    let scroll = prompt.width().saturating_sub(prompt_width);
    let cursor = prompt.width().min(available - 1) as u16;
    let left = Rect::new(inner.x, inner.y, prompt_width as u16, 1);
    let status_width = (available - prompt_width).min(right.width()) as u16;
    let status_area = Rect::new(inner.right() - status_width, inner.y, status_width, 1);
    frame.render_widget(Paragraph::new(prompt).scroll((0, scroll as u16)), left);
    frame.render_widget(right, status_area);

    if state.finder.mode == FinderMode::Insert {
        frame.set_cursor_position((inner.x + cursor, inner.y));
    }
}

fn finder_status(finder: &FinderState) -> String {
    if let Some(error) = &finder.error {
        return format!("Error: {error}");
    }

    match finder.mode {
        FinderMode::Insert => "INSERT".to_owned(),
        FinderMode::Searching => finder.results.len().to_string(),
        FinderMode::Normal => {
            let mut value = format!(
                "{} / {}",
                if finder.results.is_empty() {
                    0
                } else {
                    finder.selected + 1
                },
                finder.results.len(),
            );
            if finder.truncated {
                value.push_str(" · truncated");
            }
            if finder.skipped > 0 {
                value.push_str(&format!(" · skipped {}", finder.skipped));
            }

            value
        }
        FinderMode::Closed => String::new(),
    }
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
