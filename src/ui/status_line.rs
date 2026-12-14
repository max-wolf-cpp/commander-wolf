use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Block;
use unicode_width::UnicodeWidthStr;

use crate::app::{AppMode, AppState};
use crate::dialogs::DialogDisplay;
use crate::file_time::{TimeFormat, format_utc};
use crate::finder::FinderMode;
use crate::icons::IconMode;
use crate::status_line::{ModePosition, StatusMode, UiStyle};
use crate::theme::Theme;
use crate::workspace::{DirectoryEntry, PanelSort, SortKey, SortOrder};

use super::file_info::{SizeFormat, attribute_spans, format_size};

const MAX_SIZE_WIDTH: usize = "9.99 KiB".len();
const DATE_TIME_WIDTH: usize = "DD.MM.YY HH:MM".len();
const ATTRIBUTE_WIDTH: usize = "RHSA".len();

struct StatusLayout {
    mode: Rect,
    separator: Rect,
    information: Rect,
}

pub fn draw(frame: &mut Frame<'_>, area: Rect, state: &AppState, theme: &Theme) {
    if area.is_empty() {
        return;
    }

    let options = state.status_line_options;
    let background = match options.style {
        UiStyle::Framed => theme.status_background,
        UiStyle::Compact | UiStyle::Borderless => theme.compact_status_background,
    };
    let muted = Style::default().bg(background).fg(theme.inactive_title);
    frame.render_widget(Block::default().style(muted), area);

    let mode = current_mode(state);
    let position = options.mode_position;
    let separator = separator(state.workspace.icon_mode);
    let panel = state.workspace.active();
    let width = usize::from(area.width);

    // Reserve the widest possible count plus a space, even before the first mark.
    // This keeps both ends fixed when the count gains a digit or VISUAL starts.
    let parent = usize::from(panel.entries.first().is_some_and(|entry| entry.is_parent));
    let count_space = (panel.entries.len() - parent)
        .checked_ilog10()
        .map_or(0, |power| power as usize + 2);
    let file_space = width.saturating_sub(mode.label().len() + count_space + 1);
    let file = panel
        .selected_entry()
        .filter(|_| options.show_file_info)
        .map(|entry| file_summary(entry, theme, separator, file_space))
        .unwrap_or_default();

    let file_width = file.width();
    let reserve = file_width + usize::from(file_width != 0) + count_space;
    let mode_width = width
        .saturating_sub(reserve)
        .max(mode.label().len())
        .min(width);
    let mut primary = Rect {
        width: mode_width as u16,
        ..area
    };
    if position == ModePosition::Right {
        primary.x = area.right() - primary.width;
    }

    let used = draw_primary(frame, primary, state, theme, mode);
    let available = width.saturating_sub(used + 1);
    let summary = with_selection(
        file,
        state.selection_count(),
        available,
        separator,
        position,
        theme,
    );
    let summary = match position {
        ModePosition::Left => summary.right_aligned(),
        ModePosition::Right => summary,
    };
    frame.render_widget(summary, area);
}

fn draw_primary(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &AppState,
    theme: &Theme,
    mode: StatusMode,
) -> usize {
    let options = state.status_line_options;
    let (layout, padded) = match options.style {
        UiStyle::Framed => (
            draw_plain(frame, area, theme, mode, options.mode_position),
            false,
        ),
        UiStyle::Borderless | UiStyle::Compact => {
            draw_compact(frame, area, theme, mode, options.mode_position)
        }
    };
    let sort = sort_label(state.workspace.active().sort, state.workspace.icon_mode);
    let line = information(state, &sort, layout.information.width, padded);
    let used = usize::from(layout.mode.width + layout.separator.width) + line.width();
    frame.render_widget(line, layout.information);
    used
}

fn with_selection(
    mut file: Line<'static>,
    count: usize,
    available: usize,
    separator: &'static str,
    position: ModePosition,
    theme: &Theme,
) -> Line<'static> {
    if count == 0 {
        return file;
    }

    let mut selection = count.to_string();
    let file_width = file.width();
    let gap = available.saturating_sub(file_width);
    if selection.len() + usize::from(file_width != 0) > gap {
        return file;
    }

    let divider = if file_width == 0 {
        ""
    } else if selection.len() + separator.width() <= gap {
        separator
    } else {
        " "
    };
    let full_details = if file_width == 0 {
        0
    } else {
        MAX_SIZE_WIDTH + DATE_TIME_WIDTH + ATTRIBUTE_WIDTH + 3 * separator.width()
    };
    if selection.len() + " selected".len() + full_details <= available {
        selection.push_str(" selected");
    }

    let label = Span::styled(
        selection,
        bold_if(Style::default().fg(theme.text), theme.status_bold),
    );
    match position {
        ModePosition::Left => {
            let mut line = Line::from(label);
            line.push_span(divider);
            line.spans.append(&mut file.spans);
            line
        }
        ModePosition::Right => {
            file.push_span(divider);
            file.push_span(label);
            file
        }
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

fn draw_plain(
    frame: &mut Frame<'_>,
    area: Rect,
    theme: &Theme,
    mode: StatusMode,
    position: ModePosition,
) -> StatusLayout {
    let layout = status_layout(area, mode.label().len() as u16, "", position);
    let style = bold_if(
        Style::default().fg(theme.mode_color(mode)),
        theme.status_bold,
    );
    frame.render_widget(Span::styled(mode.label(), style), layout.mode);
    layout
}

fn draw_compact(
    frame: &mut Frame<'_>,
    area: Rect,
    theme: &Theme,
    mode: StatusMode,
    position: ModePosition,
) -> (StatusLayout, bool) {
    let mode_background = theme.compact_mode_background_color(mode);
    let mut label = format!(" {} ", mode.label());
    let mut glyph = if theme.decorations {
        match position {
            ModePosition::Left => theme.compact_mode_separator_left.as_str(),
            ModePosition::Right => theme.compact_mode_separator_right.as_str(),
        }
    } else {
        ""
    };
    let tight = label.len() + glyph.width() > usize::from(area.width);
    if tight {
        label = mode.label().to_owned();
        glyph = "";
    }

    let layout = status_layout(area, label.len() as u16, glyph, position);
    let style = Style::default()
        .fg(theme.compact_mode_text_color(mode))
        .bg(mode_background);
    frame.render_widget(
        Span::styled(label, bold_if(style, theme.status_bold)),
        layout.mode,
    );
    frame.render_widget(Span::styled(glyph, mode_background), layout.separator);
    (layout, !tight)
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

fn information<'a>(state: &'a AppState, sort: &'a str, width: u16, padded: bool) -> Line<'a> {
    let separator = separator(state.workspace.icon_mode);
    let mut prefix = match state.status_line_options.style {
        UiStyle::Framed => separator,
        _ if padded => " ",
        _ => "",
    };
    let fit = |gap| {
        terminal_fields(
            state,
            sort,
            usize::from(width).saturating_sub(gap),
            separator.width(),
        )
    };
    let mut fields = fit(prefix.width());
    if prefix.width() > 1 && fields[0].is_empty() {
        let compact = fit(1);
        if !compact[0].is_empty() || (fields[2].is_empty() && !compact[2].is_empty()) {
            prefix = " ";
            fields = compact;
        }
    }

    let mut line = Line::default();
    for field in fields {
        if !field.is_empty() {
            if !line.spans.is_empty() {
                line.push_span(separator);
            }
            line.push_span(field);
        }
    }
    if line.spans.is_empty() {
        return line;
    }

    match state.status_line_options.mode_position {
        ModePosition::Left => {
            line.spans.insert(0, Span::raw(prefix));
            line
        }
        ModePosition::Right => {
            line.push_span(prefix);
            line.right_aligned()
        }
    }
}

fn sort_label(sort: PanelSort, icons: IconMode) -> String {
    let key = match sort.by {
        SortKey::Name => "Name",
        SortKey::Date => "Date",
        SortKey::Size => "Size",
    };
    let direction = match (icons, sort.order) {
        (IconMode::None, SortOrder::Ascending) => "asc",
        (IconMode::None, SortOrder::Descending) => "desc",
        (_, SortOrder::Ascending) => "↑",
        (_, SortOrder::Descending) => "↓",
    };
    format!("Sort: {key} {direction}")
}

fn terminal_fields<'a>(
    state: &'a AppState,
    sort: &'a str,
    width: usize,
    gap: usize,
) -> [&'a str; 3] {
    let hidden = if state.workspace.show_hidden {
        "Hidden: on"
    } else {
        "Hidden: off"
    };
    // The media label ends with a separate cell-size field. Keep the protocol intact.
    let full = state.protocol_label.as_str();
    let protocol = full.rsplit_once(" · ").map_or(full, |(name, _)| name);
    let compact = sort.trim_start_matches("Sort: ");
    for (media, visibility) in [(full, hidden), (protocol, hidden), ("", hidden), ("", "")] {
        let used = [media, visibility]
            .into_iter()
            .filter(|field| !field.is_empty())
            .map(|field| field.width() + gap)
            .sum::<usize>();
        for label in [sort, compact] {
            if used + label.width() <= width {
                return [media, visibility, label];
            }
        }
    }
    ["", "", ""]
}

fn file_summary(
    entry: &DirectoryEntry,
    theme: &Theme,
    separator: &'static str,
    width: usize,
) -> Line<'static> {
    let entry = (!entry.is_parent).then_some(entry);
    let modified = entry.and_then(|item| item.modified);
    let format = if width >= DATE_TIME_WIDTH {
        TimeFormat::DateAndMinutes
    } else {
        TimeFormat::Date
    };
    let date = modified
        .and_then(|time| format_utc(time, format))
        .unwrap_or_else(|| "-".into());
    if date.len() > width {
        return Line::default();
    }
    if modified.is_some() && width < DATE_TIME_WIDTH {
        return Line::from(Span::styled(date, theme.text));
    }

    let size = match entry {
        Some(DirectoryEntry {
            is_directory: true, ..
        }) => "<DIR>".into(),
        Some(DirectoryEntry {
            size: Some(bytes), ..
        }) => format_size(*bytes, SizeFormat::Status),
        _ => "-".into(),
    };
    let mut line = Line::default();
    let with_size = size.len() + separator.width() + date.len() <= width;
    if with_size {
        let style = Style::default().fg(theme.text).add_modifier(Modifier::BOLD);
        line.push_span(Span::styled(size, style));
        line.push_span(separator);
    }
    line.push_span(Span::styled(date, theme.text));

    if with_size && line.width() + separator.width() + ATTRIBUTE_WIDTH <= width {
        let flags = entry.map(|item| item.attributes).unwrap_or_default();
        line.push_span(separator);
        line.spans.extend(attribute_spans(flags, theme));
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
    use crate::workspace::{PanelId, WorkspaceOptions};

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
                ..Default::default()
            })
            .collect();
        state
    }

    #[test]
    fn file_info_tracks_the_active_cursor_and_switches_independently_of_panels() {
        use std::time::{Duration, UNIX_EPOCH};

        let mut state = with_files(2);
        state.workspace.icon_mode = IconMode::None;
        let files = &mut state.workspace.active_mut().entries;
        files[0].size = Some(700 << 20);
        files[0].modified = Some(UNIX_EPOCH + Duration::from_secs(1_709_219_226));
        files[0].attributes.archive = true;
        files[1].is_directory = true;
        files[1].modified = Some(UNIX_EPOCH);
        files[1].attributes.hidden = true;
        state.workspace.panel_mut(PanelId::Right).entries = vec![DirectoryEntry {
            is_parent: true,
            is_directory: true,
            ..Default::default()
        }];
        let theme = Theme::emergency_monochrome();
        let original = render_status(&state, &theme, 80);
        assert!(original.ends_with("700 MiB | 29.02.24 15:07 | ---A"));
        assert!(original.starts_with("NORMAL | Kitty | Hidden: on"));

        update(&mut state, Action::SetPanelInfo(false));
        assert_eq!(render_status(&state, &theme, 80), original);
        state.workspace.active_mut().selected = 1;
        assert!(render_status(&state, &theme, 80).ends_with("<DIR> | 01.01.70 00:00 | -H--"));
        update(&mut state, Action::ToggleActivePanel);
        assert!(render_status(&state, &theme, 80).ends_with("- | - | ----"));
        update(&mut state, Action::SetStatusInfo(false));
        assert_eq!(
            render_status(&state, &theme, 80).trim(),
            "NORMAL | Kitty | Hidden: on | Sort: Name asc"
        );
        update(&mut state, Action::SetStatusInfo(true));
        assert!(!state.workspace.show_panel_info);
        assert!(render_status(&state, &theme, 80).ends_with("- | - | ----"));
    }

    #[test]
    fn sort_indicator_follows_the_active_panel_even_without_file_info() {
        let mut state = with_files(2);
        let theme = Theme::emergency_monochrome();
        state.protocol_label = "Kitty · 12x30 px".into();
        state.workspace.icon_mode = IconMode::Unicode;
        update(&mut state, Action::SetStatusInfo(false));
        update(
            &mut state,
            Action::SetPanelSort(PanelSort {
                by: SortKey::Date,
                order: SortOrder::Descending,
            }),
        );
        assert_eq!(
            render_status(&state, &theme, 100).trim(),
            "NORMAL · Kitty · 12x30 px · Hidden: on · Sort: Date ↓"
        );
        update(&mut state, Action::ToggleActivePanel);
        assert!(
            render_status(&state, &theme, 100)
                .trim_end()
                .ends_with("Sort: Name ↑")
        );
        update(
            &mut state,
            Action::SetPanelSort(PanelSort {
                by: SortKey::Size,
                order: SortOrder::Ascending,
            }),
        );
        assert!(
            render_status(&state, &theme, 100)
                .trim_end()
                .ends_with("Sort: Size ↑")
        );
        update(&mut state, Action::ReversePanelSort);
        state.workspace.icon_mode = IconMode::None;
        assert!(
            render_status(&state, &theme, 100)
                .trim_end()
                .ends_with("Sort: Size desc")
        );
        update(&mut state, Action::ToggleActivePanel);
        assert!(
            render_status(&state, &theme, 100)
                .trim_end()
                .ends_with("Sort: Date desc")
        );
    }

    #[test]
    fn file_and_terminal_details_coexist_in_each_layout_and_mode_position() {
        let mut state = with_files(1);
        state.workspace.icon_mode = IconMode::Unicode;
        state.protocol_label = "HalfBlock TrueColor · 8x16 px estimated".into();
        let entry = &mut state.workspace.active_mut().entries[0];
        entry.size = Some(2191);
        entry.modified = Some(std::time::UNIX_EPOCH);
        entry.attributes.archive = true;
        let theme = Theme::emergency_monochrome();
        let file = "2.14 KiB · 01.01.70 00:00 · ---A";

        for style in [UiStyle::Framed, UiStyle::Borderless, UiStyle::Compact] {
            state.status_line_options.style = style;
            for position in [ModePosition::Left, ModePosition::Right] {
                state.status_line_options.mode_position = position;
                for selected in [false, true] {
                    state.workspace.show_hidden = !selected;
                    let panel = state.workspace.active_mut();
                    panel.marked.clear();
                    if selected {
                        panel.marked.insert("0".into());
                    }
                    for enabled in [false, true] {
                        update(&mut state, Action::SetStatusInfo(enabled));
                        let line = render_status(&state, &theme, 132);
                        assert!(
                            line.contains("HalfBlock TrueColor · 8x16 px estimated"),
                            "{line}"
                        );
                        assert!(
                            line.contains(if selected {
                                "Hidden: off"
                            } else {
                                "Hidden: on"
                            }),
                            "{line}"
                        );
                        assert_eq!(line.contains("1 selected"), selected, "{line}");
                        assert!(line.contains(" · Sort: Name ↑"), "{line}");
                        assert_eq!(line.contains(file), enabled, "{line}");
                        if enabled {
                            match position {
                                ModePosition::Left => assert!(line.ends_with(file), "{line}"),
                                ModePosition::Right => assert!(line.starts_with(file), "{line}"),
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_narrow_status_line_keeps_whole_terminal_fields_beside_file_details() {
        let mut state = with_files(1);
        state.workspace.icon_mode = IconMode::Unicode;
        state.protocol_label = "HalfBlock TrueColor · 8x16 px estimated".into();
        let entry = &mut state.workspace.active_mut().entries[0];
        entry.size = Some(2191);
        entry.modified = Some(std::time::UNIX_EPOCH);
        entry.attributes.archive = true;
        let theme = Theme::emergency_monochrome();
        let file = "2.14 KiB · 01.01.70 00:00 · ---A";

        for (width, prefix) in [
            (
                116,
                "NORMAL · HalfBlock TrueColor · 8x16 px estimated · Hidden: on · Sort: Name ↑",
            ),
            (
                96,
                "NORMAL · HalfBlock TrueColor · Hidden: on · Sort: Name ↑",
            ),
            (76, "NORMAL · Hidden: on · Sort: Name ↑"),
            (66, "NORMAL · Hidden: on · Name ↑"),
            (60, "NORMAL · Sort: Name ↑"),
            (45, "NORMAL"),
        ] {
            let text = render_status(&state, &theme, width);
            assert_eq!(text.strip_suffix(file).unwrap().trim_end(), prefix);
        }
    }

    #[test]
    fn status_file_info_drops_flags_then_size_then_time_without_clipping() {
        use std::time::{Duration, UNIX_EPOCH};

        let mut state = with_files(1);
        state.workspace.icon_mode = IconMode::Unicode;
        state.protocol_label = "HalfBlock TrueColor · 8x16 px estimated".into();
        let entry = &mut state.workspace.active_mut().entries[0];
        entry.size = Some(5325);
        entry.modified = Some(UNIX_EPOCH + Duration::from_secs(1_709_219_226));
        entry.attributes.read_only = true;
        entry.attributes.archive = true;
        let theme = Theme::emergency_monochrome();

        for style in [UiStyle::Framed, UiStyle::Borderless, UiStyle::Compact] {
            state.status_line_options.style = style;
            for position in [ModePosition::Left, ModePosition::Right] {
                state.status_line_options.mode_position = position;
                for (width, expected) in [
                    (40, "5.2 KiB · 29.02.24 15:07 · R--A"),
                    (39, "5.2 KiB · 29.02.24 15:07"),
                    (33, "5.2 KiB · 29.02.24 15:07"),
                    (32, "29.02.24 15:07"),
                    (23, "29.02.24 15:07"),
                    (22, "29.02.24"),
                    (17, "29.02.24"),
                    (16, ""),
                ] {
                    let line = render_status(&state, &theme, width);
                    assert!(line.contains("NORMAL"), "{style:?} {width} {line}");
                    let (before, after) = line
                        .split_once("Name ↑")
                        .or_else(|| line.split_once("NORMAL"))
                        .unwrap();
                    let details = if position == ModePosition::Left {
                        after
                            .trim_start()
                            .trim_start_matches(theme.compact_mode_separator_left.as_str())
                    } else {
                        before
                            .trim_end()
                            .trim_end_matches(theme.compact_mode_separator_right.as_str())
                    };
                    assert_eq!(details.trim(), expected, "{style:?} {width} {position:?}");
                }
            }
        }
    }

    #[test]
    fn narrow_file_info_preserves_the_complete_selection_count_and_modification_date() {
        let mut state = with_files(12);
        state.workspace.active_mut().entries[0].modified = Some(std::time::UNIX_EPOCH);
        state.workspace.active_mut().entries[0].size = Some(5325);
        let panel = state.workspace.active_mut();
        panel
            .marked
            .extend(panel.entries.iter().map(|entry| entry.path.clone()));
        let theme = Theme::emergency_monochrome();
        for style in [UiStyle::Framed, UiStyle::Borderless, UiStyle::Compact] {
            state.status_line_options.style = style;
            state.status_line_options.mode_position = ModePosition::Left;
            assert_eq!(
                render_status(&state, &theme, 24),
                "NORMAL 12 01.01.70 00:00"
            );
            assert!(render_status(&state, &theme, 96).contains("12 selected"));
            for width in [46, 38, 33, 26, 19] {
                let text = render_status(&state, &theme, width);
                assert!(text.contains("12") && !text.contains("selected"), "{text}");
            }
            state.status_line_options.mode_position = ModePosition::Right;
            assert_eq!(
                render_status(&state, &theme, 24),
                "01.01.70 00:00 12 NORMAL"
            );
            assert_eq!(render_status(&state, &theme, 9), "12 NORMAL");
            assert!(!render_status(&state, &theme, 8).contains('1'));
        }
    }

    #[test]
    fn hidden_indicator_is_rendered_in_every_footer_style() {
        let mut state = with_files(1);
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
    fn marking_and_visual_selection_leave_terminal_and_file_columns_in_place() {
        let theme = Theme::emergency_monochrome();
        let file = "2.14 KiB · 01.01.70 00:00 · ---A";
        let column = |text: &str, field: &str| text.split_once(field).unwrap().0.width();

        for style in [UiStyle::Framed, UiStyle::Borderless, UiStyle::Compact] {
            for position in [ModePosition::Left, ModePosition::Right] {
                for width in [76, 116] {
                    let terminal = if width == 76 {
                        "Kitty · Hidden: on · Name ↑"
                    } else {
                        "Kitty · 12x30 px · Hidden: on · Sort: Name ↑"
                    };
                    let mut state = with_files(3);
                    state.status_line_options.style = style;
                    state.status_line_options.mode_position = position;
                    state.workspace.icon_mode = IconMode::Unicode;
                    state.protocol_label = "Kitty · 12x30 px".into();
                    let entry = &mut state.workspace.active_mut().entries[0];
                    entry.size = Some(2191);
                    entry.modified = Some(std::time::UNIX_EPOCH);
                    entry.attributes.archive = true;
                    let original = render_status(&state, &theme, width);

                    state
                        .workspace
                        .active_mut()
                        .marked
                        .extend(["1".into(), "2".into()]);
                    let marked = render_status(&state, &theme, width);
                    update(&mut state, Action::VisualBegin);
                    let visual = render_status(&state, &theme, width);

                    for (text, count) in [(&marked, 2), (&visual, 3)] {
                        for field in [terminal, file] {
                            assert_eq!(column(text, field), column(&original, field), "{text}");
                        }
                        let suffix = if width == 116 { " selected" } else { "" };
                        let group = match position {
                            ModePosition::Left => format!("{count}{suffix} · {file}"),
                            ModePosition::Right => format!("{file} · {count}{suffix}"),
                        };
                        assert!(text.contains(&group), "{text}");
                    }
                }
            }
        }
    }

    #[test]
    fn adding_a_digit_to_the_count_only_fills_unused_cells() {
        let theme = Theme::emergency_monochrome();
        let mut state = with_files(10);
        state.protocol_label = "Kitty · 12x30 px".into();
        state.workspace.icon_mode = IconMode::Unicode;
        let entry = &mut state.workspace.active_mut().entries[0];
        entry.size = Some(2191);
        entry.modified = Some(std::time::UNIX_EPOCH);

        for style in [UiStyle::Framed, UiStyle::Borderless, UiStyle::Compact] {
            state.status_line_options.style = style;
            for position in [ModePosition::Left, ModePosition::Right] {
                state.status_line_options.mode_position = position;
                for width in 9..=100 {
                    state.workspace.active_mut().marked.clear();
                    let original = render_status(&state, &theme, width);
                    for count in [9, 10] {
                        state
                            .workspace
                            .active_mut()
                            .marked
                            .extend((0..count).map(|i| i.to_string().into()));
                        let text = render_status(&state, &theme, width);
                        assert!(text.contains(&count.to_string()), "{text}");
                        assert!(
                            original
                                .chars()
                                .zip(text.chars())
                                .all(|(old, new)| old == ' ' || old == new),
                            "{style:?} {position:?} width {width}: {original:?} -> {text:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn counter_appears_with_the_first_mark_and_disappears_with_the_last() {
        let mut state = with_files(2);
        state.status_line_options.show_file_info = false;
        state.workspace.icon_mode = IconMode::None;
        state.workspace.show_hidden = true;
        let theme = Theme::emergency_monochrome();
        let original = render_status(&state, &theme, 80);
        assert_eq!(
            original.trim(),
            "NORMAL | Kitty | Hidden: on | Sort: Name asc"
        );

        update(&mut state, Action::ToggleMark);
        let marked = render_status(&state, &theme, 80);
        assert!(marked.starts_with(original.trim_end()));
        assert!(marked.ends_with("1 selected"));
        update(&mut state, Action::ToggleActivePanel);
        assert_eq!(render_status(&state, &theme, 80), original);
        update(&mut state, Action::ToggleActivePanel);
        update(&mut state, Action::ToggleMark);
        assert_eq!(render_status(&state, &theme, 80), original);
    }

    #[test]
    fn mode_and_count_take_priority_in_every_footer_style_and_position() {
        let mut state = with_files(12);
        state.status_line_options.show_file_info = false;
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
                let compact = render_status(&state, &theme, 19);
                assert!(
                    compact.contains("VISUAL") && compact.contains("Name ↑"),
                    "{compact}"
                );
                assert!(if left {
                    compact.ends_with("12")
                } else {
                    compact.starts_with("12")
                });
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
