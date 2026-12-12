use ratatui::style::Style;
use ratatui::text::{Line, Span};

use crate::theme::Theme;
use crate::ui::blend_color;

const BRAILLE: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const ASCII: [&str; 4] = ["|", "/", "-", "\\"];

#[derive(Clone, Copy)]
pub(super) struct SearchActivity {
    tick: usize,
    ascii: bool,
}

impl SearchActivity {
    pub(super) fn new(tick: usize, ascii: bool) -> Self {
        Self { tick, ascii }
    }

    pub(super) fn scanner(self, space: usize, theme: &Theme) -> Line<'static> {
        let width = space.min(10);
        let end = width.saturating_sub(1);
        let phase = self.tick % (2 * end).max(1);
        let head = phase.min(2 * end - phase);
        let forward = self.tick == 0 || (1..=end).contains(&phase);
        let (square, near, far, dot) = if self.ascii {
            ("#", "*", "+", ".")
        } else {
            ("■", "◼", "▪", "·")
        };

        let accent = theme.mode_search;
        let muted = theme.hidden;
        let mut line = Line::default();
        for cell in 0..width {
            let behind = if forward {
                head.checked_sub(cell)
            } else {
                cell.checked_sub(head)
            };
            let (glyph, color) = match behind {
                Some(0) => (square, accent),
                Some(1) => (near, blend_color(muted, accent, 0.40)),
                Some(2) => (far, blend_color(muted, accent, 0.15)),
                _ => (dot, muted),
            };
            line.push_span(Span::styled(glyph, Style::default().fg(color)));
        }

        line
    }

    pub(super) fn spinner(self, theme: &Theme) -> Span<'static> {
        let frames: &[&str] = if self.ascii { &ASCII } else { &BRAILLE };
        let glyph = frames[(self.tick / 2) % frames.len()];
        Span::styled(glyph, Style::default().fg(theme.mode_search))
    }
}
