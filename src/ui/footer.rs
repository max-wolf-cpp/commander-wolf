use ratatui::Frame;
use ratatui::style::Style;
use ratatui::widgets::{Block, Borders};

use crate::app::AppState;
use crate::theme::Theme;

use super::{AppLayout, chrome, command_line, completion, status_line};

pub(super) fn draw(frame: &mut Frame<'_>, layout: AppLayout, state: &AppState, theme: &Theme) {
    if !layout.bottom_frame.is_empty() {
        let mode = status_line::current_mode(state);
        frame.render_widget(
            Block::default()
                .style(Style::default().bg(theme.status_background))
                .borders(Borders::ALL)
                .border_set(theme.footer_border_set())
                .border_style(Style::default().fg(theme.framed_footer_border_color(mode))),
            layout.bottom_frame,
        );
    }

    if !layout.bottom_separator.is_empty() {
        let area = layout.bottom_separator;
        let background = Style::default().bg(theme.status_background);
        if state.status_line_options.style == crate::status_line::UiStyle::Compact {
            let edge = theme
                .footer_border_set()
                .horizontal_top
                .repeat(usize::from(area.width));
            frame.render_widget(
                ratatui::widgets::Paragraph::new(edge).style(background.fg(theme.status_border)),
                area,
            );
        } else {
            chrome::draw_separator(frame, area, theme, background.fg(theme.line_number));
        }
    }

    status_line::draw(frame, layout.status_line, state, theme);
    command_line::draw(frame, layout.command_line, state, theme);

    if !layout.bottom_spacer.is_empty() {
        frame.render_widget(
            Block::default().style(Style::default().bg(theme.status_background)),
            layout.bottom_spacer,
        );
    }

    completion::draw(frame, layout.command_line, state, theme);
}
