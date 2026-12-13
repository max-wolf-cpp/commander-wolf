use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};
use unicode_width::UnicodeWidthStr;

use crate::app::{AppMode, AppState};
use crate::dialogs::DialogDisplay;
use crate::finder::FinderMode;
use crate::icons::IconMode;
use crate::status_line::{ModePosition, StatusMode, UiStyle};
use crate::theme::Theme;

struct StatusLayout {
    mode: Rect,
    separator: Rect,
    information: Rect,
}

pub fn draw(frame: &mut Frame<'_>, area: Rect, state: &AppState, theme: &Theme) {
    match state.status_line_options.style {
        UiStyle::Framed => draw_plain(frame, area, state, theme),
        UiStyle::Borderless | UiStyle::Compact => draw_compact(frame, area, state, theme),
    }
}

pub(super) fn current_mode(state: &AppState) -> StatusMode {
    if state.finder.is_open() {
        return match state.finder.mode {
            FinderMode::Insert => StatusMode::Insert,
            FinderMode::Searching => StatusMode::Search,
            FinderMode::Normal | FinderMode::Closed => StatusMode::Normal,
        };
    }

    match state.mode {
        AppMode::Normal => StatusMode::Normal,
        AppMode::Insert => StatusMode::Insert,
        AppMode::Command => StatusMode::Command,
        AppMode::Confirm if state.dialog_options.display == DialogDisplay::CommandLine => {
            StatusMode::Command
        }
        AppMode::Confirm => StatusMode::Normal,
        AppMode::Search => StatusMode::Search,
        AppMode::Visual => StatusMode::Visual,
    }
}

fn draw_plain(frame: &mut Frame<'_>, area: Rect, state: &AppState, theme: &Theme) {
    let background = Style::default().bg(theme.status_background);
    frame.render_widget(Block::default().style(background), area);
    if area.is_empty() {
        return;
    }

    let mode = current_mode(state);
    let mode_width = (mode.label().len() as u16).min(area.width);
    let selection = selection_label(state, mode, area.width);
    let separator = separator(state.workspace.icon_mode);
    let separator = if !selection.is_empty()
        && usize::from(mode_width) + separator.width() + selection.len() > usize::from(area.width)
    {
        " "
    } else {
        separator
    };
    let layout = status_layout(
        area,
        mode_width,
        separator,
        state.status_line_options.mode_position,
    );
    let mode_style = bold_if(background.fg(theme.mode_color(mode)), theme.status_bold);
    frame.render_widget(Paragraph::new(mode.label()).style(mode_style), layout.mode);

    let information_style = background.fg(theme.inactive_title);
    if layout.separator.width > 0 {
        frame.render_widget(
            Paragraph::new(separator).style(information_style),
            layout.separator,
        );
    }

    if layout.information.width > 0 {
        frame.render_widget(
            information(state, theme, selection, layout.information.width, false)
                .style(information_style),
            layout.information,
        );
    }
}

fn draw_compact(frame: &mut Frame<'_>, area: Rect, state: &AppState, theme: &Theme) {
    if area.is_empty() {
        return;
    }

    let background = Style::default().bg(theme.compact_status_background);
    frame.render_widget(Block::default().style(background), area);
    let mode = current_mode(state);
    let mode_background = theme.compact_mode_background_color(mode);
    let selection = selection_label(state, mode, area.width);
    let mut label = format!(" {} ", mode.label());
    let mut glyph = if theme.decorations {
        match state.status_line_options.mode_position {
            ModePosition::Left => theme.compact_mode_separator_left.as_str(),
            ModePosition::Right => theme.compact_mode_separator_right.as_str(),
        }
    } else {
        ""
    };
    let tight = !selection.is_empty()
        && label.len() + glyph.width() + 1 + selection.len() > usize::from(area.width);
    if tight {
        label = mode.label().to_owned();
        glyph = " ";
    }

    let layout = status_layout(
        area,
        label.len() as u16,
        glyph,
        state.status_line_options.mode_position,
    );

    frame.render_widget(
        Paragraph::new(label).style(bold_if(
            Style::default()
                .fg(theme.compact_mode_text_color(mode))
                .bg(mode_background),
            theme.status_bold,
        )),
        layout.mode,
    );

    if layout.separator.width > 0 {
        frame.render_widget(
            Paragraph::new(glyph).style(background.fg(mode_background)),
            layout.separator,
        );
    }

    if layout.information.width > 0 {
        frame.render_widget(
            information(state, theme, selection, layout.information.width, !tight)
                .style(background.fg(theme.inactive_title)),
            layout.information,
        );
    }
}

fn status_layout(
    area: Rect,
    label_width: u16,
    glyph: &str,
    position: ModePosition,
) -> StatusLayout {
    let mode_width = label_width.min(area.width);
    let remaining = area.width - mode_width;
    let separator_width = glyph.width().min(usize::from(remaining)) as u16;
    let information_width = remaining - separator_width;
    let (mode_x, separator_x, information_x) = match position {
        ModePosition::Left => (
            area.x,
            area.x + mode_width,
            area.right() - information_width,
        ),
        ModePosition::Right => (
            area.right() - mode_width,
            area.x + information_width,
            area.x,
        ),
    };

    StatusLayout {
        mode: Rect::new(mode_x, area.y, mode_width, 1),
        separator: Rect::new(separator_x, area.y, separator_width, 1),
        information: Rect::new(information_x, area.y, information_width, 1),
    }
}

fn separator(icons: IconMode) -> &'static str {
    if icons == IconMode::None {
        " | "
    } else {
        " · "
    }
}

fn selection_label(state: &AppState, mode: StatusMode, width: u16) -> String {
    let count = state.selection_count();
    if count == 0 {
        return String::new();
    }

    let available = usize::from(width).saturating_sub(mode.label().len() + 1);
    let mut label = count.to_string();
    if label.len() + " selected".len() <= available {
        label.push_str(" selected");
    } else if label.len() > available {
        // A clipped number would misrepresent the size of a file operation.
        label.clear();
    }

    label
}

fn information<'a>(
    state: &'a AppState,
    theme: &Theme,
    selection: String,
    width: u16,
    padded: bool,
) -> Line<'a> {
    let left = state.status_line_options.mode_position == ModePosition::Left;
    let separator = separator(state.workspace.icon_mode);
    let hidden = if state.workspace.show_hidden {
        "Hidden: on"
    } else {
        "Hidden: off"
    };
    let protocol = state.protocol_label.as_str();
    if selection.is_empty() {
        let padding = if padded && left { " " } else { "" };
        return Line::raw(format!("{padding}{protocol}{separator}{hidden}"));
    }

    let mut line = Line::default();
    if padded {
        line.push_span(" ");
    }
    line.push_span(Span::styled(
        selection,
        bold_if(Style::default().fg(theme.text), theme.status_bold),
    ));

    for detail in [hidden, protocol] {
        if detail.is_empty()
            || line.width() + separator.width() + detail.width() > usize::from(width)
        {
            continue;
        }
        line.push_span(separator);
        line.push_span(detail);
    }

    if !left {
        line.spans.reverse();
        line = line.right_aligned();
    }

    line
}

fn bold_if(style: Style, enabled: bool) -> Style {
    if enabled {
        style.add_modifier(Modifier::BOLD)
    } else {
        style
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use ratatui::{Terminal, backend::TestBackend};

    use crate::app::{Action, update};
    use crate::terminal::TerminalSize;
    use crate::workspace::{DirectoryEntry, PanelId, WorkspaceOptions};

    use super::*;

    fn state() -> AppState {
        AppState::new(
            PathBuf::from("."),
            "Kitty".into(),
            TerminalSize {
                columns: 80,
                rows: 24,
            },
            WorkspaceOptions::default(),
        )
    }

    fn render_status(state: &AppState, theme: &Theme, width: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, 1)).unwrap();
        terminal
            .draw(|frame| draw(frame, frame.area(), state, theme))
            .unwrap();
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect()
    }

    fn with_files(count: usize) -> AppState {
        let mut state = state();
        state.workspace.active_mut().entries = (0..count)
            .map(|i| DirectoryEntry {
                path: i.to_string().into(),
                name: i.to_string(),
                is_directory: false,
                is_parent: false,
                is_hidden: false,
                size: None,
                modified: None,
            })
            .collect();
        state
    }

    #[test]
    fn hidden_indicator_is_rendered_in_every_footer_style() {
        let mut state = state();
        let theme = Theme::emergency_monochrome();
        for style in [UiStyle::Framed, UiStyle::Borderless, UiStyle::Compact] {
            state.status_line_options.style = style;
            for position in [ModePosition::Left, ModePosition::Right] {
                state.status_line_options.mode_position = position;
                for show in [false, true] {
                    state.workspace.show_hidden = show;
                    let text = render_status(&state, &theme, 80);
                    assert!(text.contains(if show { "Hidden: on" } else { "Hidden: off" }));
                    assert!(!text.contains("selected"));
                }
            }
        }
    }

    #[test]
    fn counter_appears_with_the_first_mark_and_disappears_with_the_last() {
        let mut state = with_files(2);
        state.workspace.icon_mode = IconMode::None;
        state.workspace.show_hidden = true;
        let theme = Theme::emergency_monochrome();
        let original = render_status(&state, &theme, 80);
        assert_eq!(original.trim(), "NORMAL | Kitty | Hidden: on");

        update(&mut state, Action::ToggleMark);
        assert_eq!(
            render_status(&state, &theme, 80).trim(),
            "NORMAL | 1 selected | Hidden: on | Kitty"
        );
        update(&mut state, Action::ToggleActivePanel);
        assert_eq!(render_status(&state, &theme, 80), original);
        update(&mut state, Action::ToggleActivePanel);
        update(&mut state, Action::ToggleMark);
        assert_eq!(render_status(&state, &theme, 80), original);
    }

    #[test]
    fn mode_and_count_take_priority_in_every_footer_style_and_position() {
        let mut state = with_files(12);
        state.workspace.show_hidden = false;
        state.workspace.icon_mode = IconMode::Unicode;
        update(&mut state, Action::VisualBegin);
        update(
            &mut state,
            Action::MoveSelection {
                delta: 1,
                count: 11,
            },
        );
        let theme = Theme::emergency_monochrome();

        for style in [UiStyle::Framed, UiStyle::Borderless, UiStyle::Compact] {
            state.status_line_options.style = style;
            for position in [ModePosition::Left, ModePosition::Right] {
                state.status_line_options.mode_position = position;
                for width in [80, 120] {
                    let text = render_status(&state, &theme, width);
                    assert!(text.contains("12 selected"));
                    assert!(text.contains("Hidden: off"));
                    assert!(text.contains("Kitty"));
                    assert_eq!(
                        text.find("VISUAL").unwrap() < text.find("12 selected").unwrap(),
                        position == ModePosition::Left
                    );
                }

                let left = position == ModePosition::Left;
                assert_eq!(
                    render_status(&state, &theme, 18),
                    if left {
                        "VISUAL 12 selected"
                    } else {
                        "12 selected VISUAL"
                    }
                );
                assert_eq!(
                    render_status(&state, &theme, 9),
                    if left { "VISUAL 12" } else { "12 VISUAL" }
                );
                let narrow = render_status(&state, &theme, 8);
                assert!(!narrow.contains('1'));
            }
        }
    }

    #[test]
    fn application_and_finder_states_map_to_public_modes() {
        let mut state = state();
        assert_eq!(current_mode(&state), StatusMode::Normal);
        state.mode = AppMode::Command;
        assert_eq!(current_mode(&state), StatusMode::Command);
        state.mode = AppMode::Insert;
        assert_eq!(current_mode(&state), StatusMode::Insert);
        state.mode = AppMode::Search;
        assert_eq!(current_mode(&state), StatusMode::Search);
        state.mode = AppMode::Visual;
        assert_eq!(current_mode(&state), StatusMode::Visual);
        state.mode = AppMode::Confirm;
        assert_eq!(current_mode(&state), StatusMode::Normal);
        state.dialog_options.display = DialogDisplay::CommandLine;
        assert_eq!(current_mode(&state), StatusMode::Command);
        state.finder.open(PanelId::Left, PathBuf::from("."));
        assert_eq!(current_mode(&state), StatusMode::Insert);
        state.finder.mode = FinderMode::Searching;
        assert_eq!(current_mode(&state), StatusMode::Search);
    }
}
