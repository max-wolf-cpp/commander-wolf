use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};

use super::*;
use crate::app::{Action, update};
use crate::finder::{FinderEntryKind, FinderResult};
use crate::workspace::SelectionMotion;

fn opened(columns: u16) -> AppState {
    let mut state = AppState::new(
        PathBuf::from("."),
        "test".into(),
        TerminalSize { columns, rows: 24 },
        WorkspaceOptions::default(),
    );
    state.workspace.icon_mode = IconMode::Unicode;
    update(&mut state, Action::FinderOpen);
    state
}

fn searching(columns: u16, pattern: &str) -> AppState {
    let mut state = opened(columns);
    state.finder.pattern = pattern.into();
    update(&mut state, Action::FinderSubmit);
    state
}

fn stream_result(state: &mut AppState, path: &str) {
    let generation = state.finder.generation;
    update(
        state,
        Action::FinderResultsAdded {
            generation,
            results: vec![FinderResult {
                absolute_path: path.into(),
                relative_path: path.into(),
                kind: FinderEntryKind::File,
                is_hidden: false,
            }],
        },
    );
}

fn render_tick(state: &AppState, theme: &Theme, tick: usize) -> Buffer {
    let size = state.terminal_size;
    let mut terminal = Terminal::new(TestBackend::new(size.columns, size.rows)).unwrap();
    terminal
        .draw(|frame| draw_with_finder_tick(frame, state, theme, tick))
        .unwrap();
    terminal.backend().buffer().clone()
}

fn row_text(buffer: &Buffer, area: ratatui::layout::Rect, offset: u16) -> String {
    (area.x..area.right())
        .map(|x| buffer[(x, area.y + offset)].symbol())
        .collect()
}

#[test]
fn empty_results_distinguish_a_new_query_an_error_a_stop_and_a_completed_scan() {
    let mut state = opened(100);
    let theme = Theme::emergency_monochrome();
    let pane = finder::resolve_layout(state.terminal_size.area()).results_inner;
    let message = |state: &AppState| row_text(&render_tick(state, &theme, 0), pane, 0);
    assert!(message(&state).trim().is_empty());
    assert!(state.finder.pattern.is_empty());

    update(&mut state, Action::FinderSubmit);
    assert_eq!(
        message(&state).trim(),
        state.finder.error.as_deref().unwrap()
    );
    update(&mut state, Action::FinderPushCharacter('*'));
    update(&mut state, Action::FinderSubmit);
    update(&mut state, Action::FinderCancel);
    assert_eq!(message(&state).trim(), "Search stopped");

    update(&mut state, Action::FinderEnterInsert);
    update(&mut state, Action::FinderSubmit);
    let generation = state.finder.generation;
    update(
        &mut state,
        Action::FinderCompleted {
            generation,
            skipped: 0,
            truncated: false,
            cancelled: false,
        },
    );
    assert_eq!(message(&state).trim(), "No results");
}

#[test]
fn narrow_input_keeps_invalid_patterns_visible_below_the_error() {
    let mut state = opened(40);
    let theme = Theme::emergency_monochrome();
    let layout = finder::resolve_layout(state.terminal_size.area());
    state.finder.pattern = "[файл".into();
    let buffer = render_tick(&state, &theme, 0);
    assert!(row_text(&buffer, layout.results_inner, 0).trim().is_empty());

    update(&mut state, Action::FinderSubmit);
    let buffer = render_tick(&state, &theme, 0);
    assert!(state.finder.error.is_some());
    assert_eq!(row_text(&buffer, layout.input_inner, 0).trim(), "> [файл");
}

#[test]
fn result_rows_keep_icons_directory_slashes_and_selection_contrast() {
    let mut state = searching(100, "*");
    stream_result(&mut state, "src/main.rs");
    stream_result(&mut state, "src/tests");
    state.finder.results[1].kind = FinderEntryKind::Directory;
    stream_result(&mut state, "main.rs");
    stream_result(&mut state, "src/.настройки");
    state.finder.results[3].is_hidden = true;
    let mut theme = Theme::emergency_monochrome();
    theme.inactive_title = Color::Gray;
    theme.directory = Color::Blue;
    theme.hidden = Color::DarkGray;
    theme.selected_text = Color::Black;
    theme.selected = Color::Cyan;
    let pane = finder::resolve_layout(state.terminal_size.area()).results_inner;

    let buffer = render_tick(&state, &theme, 0);
    assert_eq!(row_text(&buffer, pane, 0).trim(), "🗎 main.rs  src");
    assert_eq!(row_text(&buffer, pane, 1).trim(), "🗀 tests/  src");
    assert_eq!(row_text(&buffer, pane, 2).trim(), "🗎 main.rs");
    for x in [pane.x + 1, pane.x + 3, pane.x + 12] {
        assert_eq!(buffer[(x, pane.y)].fg, theme.selected_text);
        assert_eq!(buffer[(x, pane.y)].bg, theme.selected);
    }
    assert_eq!(buffer[(pane.x + 3, pane.y + 1)].fg, theme.directory);
    assert_eq!(buffer[(pane.x + 11, pane.y + 1)].fg, theme.hidden);
    assert!(
        buffer[(pane.x + 3, pane.y)]
            .modifier
            .contains(Modifier::BOLD)
    );
    assert!(
        buffer[(pane.x + 8, pane.y + 1)]
            .modifier
            .contains(Modifier::BOLD)
    );
    assert_eq!(row_text(&buffer, pane, 3).trim(), "🗎 .настройки  src");
    assert_eq!(buffer[(pane.x + 3, pane.y + 3)].fg, theme.hidden);

    state.workspace.icon_mode = IconMode::None;
    let buffer = render_tick(&state, &theme, 0);
    assert_eq!(row_text(&buffer, pane, 1).trim(), "tests/  src");
}

#[test]
fn selection_brightens_only_the_current_parent_and_keeps_both_names_bold() {
    let mut state = searching(100, "*.lua");
    stream_result(&mut state, "visual/init.lua");
    stream_result(&mut state, "workspace/init.lua");
    let pane = finder::resolve_layout(state.terminal_size.area()).results_inner;
    let mut theme = Theme::emergency_monochrome();
    theme.text = Color::Rgb(205, 214, 244);
    theme.selected_text = theme.text;
    theme.inactive_title = Color::Rgb(166, 173, 200);
    theme.hidden = Color::Rgb(108, 112, 134);
    let muted = Color::Rgb(127, 132, 156);

    for selected in 0..2 {
        if selected == 1 {
            update(
                &mut state,
                Action::FinderSelect {
                    motion: SelectionMotion::Next,
                    count: None,
                },
            );
        }

        let buffer = render_tick(&state, &theme, 0);
        for row in 0..2 {
            let y = pane.y + row;
            let icon = &buffer[(pane.x + 1, y)];
            let name = &buffer[(pane.x + 3, y)];
            let path = &buffer[(pane.x + 13, y)];
            assert!(!icon.modifier.contains(Modifier::BOLD));
            assert!(name.modifier.contains(Modifier::BOLD));
            assert_eq!(name.fg, theme.text);
            assert!(!path.modifier.contains(Modifier::BOLD));
            assert_eq!(
                path.fg,
                if selected == row {
                    theme.inactive_title
                } else {
                    muted
                }
            );
        }
    }
}

#[test]
fn narrow_rows_keep_nearest_folders_and_preserve_unicode_names_and_extensions() {
    let mut state = searching(70, "*.rs");
    state.workspace.icon_mode = IconMode::None;
    let path = "src/app/update/tests/finder.rs";
    stream_result(&mut state, path);
    stream_result(&mut state, "src/e\u{301}工程abcdefghij.rs");
    let theme = Theme::emergency_monochrome();
    let pane = finder::resolve_layout(state.terminal_size.area()).results_inner;
    let buffer = render_tick(&state, &theme, 0);
    assert_eq!(
        row_text(&buffer, pane, 0).trim(),
        "finder.rs  …/update/tests"
    );
    assert_eq!(state.finder.selected_result().unwrap().relative_path, path);

    state.terminal_size.columns = 40;
    let pane = finder::resolve_layout(state.terminal_size.area()).results_inner;
    let buffer = render_tick(&state, &theme, 0);
    assert_eq!(buffer[(pane.x + 1, pane.y + 1)].symbol(), "e\u{301}");
    assert!(row_text(&buffer, pane, 1).ends_with("abcd….rs"));
}

#[test]
fn searching_starts_the_scanner_on_the_first_line_and_spins_beside_the_count() {
    let state = searching(100, "ui.cpp");
    let mut theme = Theme::emergency_monochrome();
    theme.mode_search = Color::Rgb(200, 100, 80);
    theme.hidden = Color::Rgb(20, 20, 20);
    let layout = finder::resolve_layout(state.terminal_size.area());
    let results = layout.results_inner;
    let y = results.y;
    let start = results.x;
    let input = layout.input_inner;

    for (tick, spinner, scanner) in [
        (0, "⠋", "■·········"),
        (1, "⠋", "◼■········"),
        (2, "⠙", "▪◼■·······"),
        (9, "⠼", "·······▪◼■"),
        (10, "⠴", "········■◼"),
        (11, "⠴", "·······■◼▪"),
        (18, "⠏", "■◼▪·······"),
        (20, "⠋", "▪◼■·······"),
    ] {
        let buffer = render_tick(&state, &theme, tick);
        let text = buffer_text(&buffer);
        let track: String = (start..start + 10)
            .map(|x| buffer[(x, y)].symbol())
            .collect();
        assert_eq!(track, scanner);
        assert_eq!(buffer[(input.right() - 3, input.y)].symbol(), spinner);
        assert_eq!(buffer[(input.right() - 1, input.y)].symbol(), "0");
        assert!(!text.contains("Searching"));
        assert!(text.contains("> ui.cpp"));
    }

    let buffer = render_tick(&state, &theme, 2);
    assert_eq!(buffer[(start, y)].fg, Color::Rgb(47, 32, 29));
    assert_eq!(buffer[(start + 1, y)].fg, Color::Rgb(92, 52, 44));
    assert_eq!(buffer[(start + 2, y)].fg, theme.mode_search);
    assert_eq!(buffer[(start + 3, y)].fg, theme.hidden);
}

#[test]
fn scanner_follows_streamed_results_until_the_search_stops() {
    let mut state = searching(100, "*.rs");
    let theme = Theme::emergency_monochrome();
    let generation = state.finder.generation;
    let results = finder::resolve_layout(state.terminal_size.area()).results_inner;

    stream_result(&mut state, "src/main.rs");
    let buffer = render_tick(&state, &theme, 2);
    let text = buffer_text(&buffer);
    assert!(text.contains("main.rs  src"));
    assert_eq!(buffer[(results.x + 2, results.y + 1)].symbol(), "■");
    assert!(text.contains("⠙ 1 / 1"));

    stream_result(&mut state, "src/ui.rs");
    let buffer = render_tick(&state, &theme, 4);
    let text = buffer_text(&buffer);
    assert!(text.contains("ui.rs  src"));
    assert_eq!(text.matches('■').count(), 1);
    assert_eq!(buffer[(results.x + 4, results.y + 2)].symbol(), "■");
    assert!(text.contains("⠹ 1 / 2"));

    for (action, expected) in [
        (Action::FinderCancel, "1 / 2 · stopped"),
        (
            Action::FinderCompleted {
                generation,
                skipped: 0,
                truncated: false,
                cancelled: true,
            },
            "1 / 2 · stopped",
        ),
        (
            Action::FinderCompleted {
                generation,
                skipped: 0,
                truncated: false,
                cancelled: false,
            },
            "1 / 2",
        ),
        (
            Action::FinderCompleted {
                generation,
                skipped: 0,
                truncated: true,
                cancelled: false,
            },
            "1 / 2 · truncated",
        ),
    ] {
        let mut stopped = state.clone();
        update(&mut stopped, action);
        let buffer = render_tick(&stopped, &theme, 3);
        assert_eq!(buffer, render_tick(&stopped, &theme, 4));
        let text = buffer_text(&buffer);
        assert!(!text.contains('■'));
        let input = finder::resolve_layout(state.terminal_size.area()).input_inner;
        assert!(row_text(&buffer, input, 0).ends_with(expected));
    }
}

#[test]
fn live_count_tracks_navigation_and_new_matches_before_completion() {
    let mut state = searching(100, "explorer.exe");
    let theme = Theme::emergency_monochrome();
    for index in 1..=13 {
        stream_result(&mut state, &format!("dir{index:02}/explorer.exe"));
    }
    update(
        &mut state,
        Action::FinderSelect {
            motion: SelectionMotion::Next,
            count: Some(7),
        },
    );
    assert!(buffer_text(&render_tick(&state, &theme, 0)).contains("⠋ 8 / 13"));

    stream_result(&mut state, "dir14/explorer.exe");
    assert!(buffer_text(&render_tick(&state, &theme, 2)).contains("⠙ 8 / 14"));
    let generation = state.finder.generation;
    update(
        &mut state,
        Action::FinderCompleted {
            generation,
            skipped: 87,
            truncated: false,
            cancelled: false,
        },
    );
    let text = buffer_text(&render_tick(&state, &theme, 2));
    assert!(text.contains("8 / 14 · skipped 87"));
    assert!(!text.contains('⠙'));
}

#[test]
fn a_full_results_pane_lends_its_last_row_to_the_scanner_during_search() {
    let mut state = searching(100, "*.rs");
    state.terminal_size.rows = 10;
    let theme = Theme::emergency_monochrome();
    let results = finder::resolve_layout(state.terminal_size.area()).results_inner;
    assert_eq!(results.height, 3);
    for name in ["first.rs", "second.rs", "third.rs", "z.rs"] {
        stream_result(&mut state, name);
    }

    let buffer = render_tick(&state, &theme, 0);
    let text = buffer_text(&buffer);
    assert!(text.contains("first.rs"));
    assert!(text.contains("second.rs"));
    assert!(!text.contains("third.rs"));
    assert_eq!(buffer[(results.x, results.bottom() - 1)].symbol(), "■");
    assert!(text.contains("⠋ 1 / 4"));

    update(&mut state, Action::FinderCancel);
    let text = buffer_text(&render_tick(&state, &theme, 0));
    assert!(text.contains("third.rs"));
    assert!(!text.contains('■'));
}

#[test]
fn search_navigation_and_resize_keep_the_selection_above_the_scanner() {
    let mut state = searching(100, "*.rs");
    state.finder_options.scroll_offset = 0;
    for name in ["a.rs", "b.rs", "c.rs", "d.rs", "e.rs"] {
        stream_result(&mut state, name);
    }
    let resize = |rows| {
        let size = TerminalSize { columns: 100, rows };
        Action::Resize {
            size,
            panel_rows: 0,
            finder_rows: finder::visible_rows(size.area()),
            tree_rows: 0,
        }
    };
    let select = |motion| Action::FinderSelect {
        motion,
        count: None,
    };
    let theme = Theme::emergency_monochrome();

    update(&mut state, resize(12));
    update(&mut state, select(SelectionMotion::ViewportBottom));
    assert_eq!(
        state.finder.selected_result().unwrap().relative_path,
        "c.rs"
    );
    update(&mut state, select(SelectionMotion::Last));
    let buffer = render_tick(&state, &theme, 0);
    let pane = finder::resolve_layout(state.terminal_size.area()).results_inner;
    assert_eq!(buffer[(pane.x, pane.bottom() - 1)].symbol(), "■");
    assert!(buffer_text(&buffer).contains("e.rs"));
    assert!(buffer_text(&buffer).contains("⠋ 5 / 5"));

    update(&mut state, select(SelectionMotion::ViewportTop));
    update(&mut state, Action::FinderCenterSelection);
    assert_eq!(state.finder.viewport.scroll, 1);
    update(&mut state, resize(8));
    let text = buffer_text(&render_tick(&state, &theme, 0));
    assert!(text.contains("c.rs"));
    assert!(!text.contains('■'));
    assert!(text.contains("⠋ 3 / 5"));
}

#[test]
fn a_single_results_row_prioritizes_the_first_match() {
    let mut state = searching(100, "*.rs");
    state.terminal_size.rows = 8;
    let theme = Theme::emergency_monochrome();
    let results = finder::resolve_layout(state.terminal_size.area()).results_inner;
    assert_eq!(results.height, 1);
    assert_eq!(
        render_tick(&state, &theme, 0)[(results.x, results.y)].symbol(),
        "■"
    );

    stream_result(&mut state, "first.rs");
    let text = buffer_text(&render_tick(&state, &theme, 0));
    assert!(text.contains("first.rs"));
    assert!(!text.contains('■'));
    assert!(text.contains("⠋ 1 / 1"));
}

#[test]
fn finder_activity_fits_long_unicode_queries_and_icon_free_terminals() {
    let mut state = searching(40, "目录/資料/long-pattern.rs");
    let mut theme = Theme::emergency_monochrome();
    theme.mode_search = Color::Indexed(6);
    let buffer = render_tick(&state, &theme, 2);
    let input = finder::resolve_layout(state.terminal_size.area()).input_inner;
    assert_eq!(buffer[(input.right() - 3, input.y)].symbol(), "⠙");
    assert_eq!(buffer[(input.right() - 3, input.y)].fg, theme.mode_search);
    assert_eq!(buffer[(input.right() - 1, input.y)].symbol(), "0");
    assert!(buffer_text(&buffer).contains("pattern.rs"));

    state.workspace.icon_mode = IconMode::None;
    state.finder.pattern = "*".into();
    let text = buffer_text(&render_tick(&state, &theme, 2));
    assert!(text.contains("+*#......."));
    assert!(text.contains("/ 0"));
    stream_result(&mut state, "file.rs");
    assert!(buffer_text(&render_tick(&state, &theme, 2)).contains("/ 1 / 1"));
}

#[test]
fn long_input_keeps_the_cursor_after_whole_graphemes_and_the_final_count_visible() {
    let mut state = opened(40);
    state.finder.pattern = "abc目录/文件/e\u{301}tail.rs".into();
    let theme = Theme::emergency_monochrome();
    let input = finder::resolve_layout(state.terminal_size.area()).input_inner;
    let mut terminal = Terminal::new(TestBackend::new(40, 24)).unwrap();
    terminal.draw(|frame| draw(frame, &state, &theme)).unwrap();
    let buffer = terminal.backend().buffer();
    assert_eq!(buffer[(input.x, input.y)].symbol(), "文");
    assert!(row_text(buffer, input, 0).ends_with("/e\u{301}tail.rs "));
    assert_eq!(
        terminal.backend().cursor_position(),
        (input.right() - 1, input.y).into()
    );

    update(&mut state, Action::FinderSubmit);
    stream_result(&mut state, "abc目录/文件/e\u{301}tail.rs");
    let generation = state.finder.generation;
    update(
        &mut state,
        Action::FinderCompleted {
            generation,
            skipped: 0,
            truncated: false,
            cancelled: false,
        },
    );
    let buffer = render_tick(&state, &theme, 0);
    assert_eq!(row_text(&buffer, input, 0), "e\u{301}tail.rs 1 / 1");
}

#[test]
fn narrow_input_compacts_the_live_position_before_falling_back_to_the_total() {
    let theme = Theme::emergency_monochrome();
    for (columns, expected) in [(10, "1/2"), (6, "2")] {
        let mut state = searching(columns, "*.rs");
        stream_result(&mut state, "first.rs");
        stream_result(&mut state, "second.rs");
        let input = finder::resolve_layout(state.terminal_size.area()).input_inner;
        let buffer = render_tick(&state, &theme, 0);
        assert_eq!(row_text(&buffer, input, 0), expected);
    }
}

#[test]
fn compact_stop_label_leaves_space_for_the_query_tail() {
    let mut state = searching(40, "**/каталог/文件");
    stream_result(&mut state, "каталог/文件");
    update(&mut state, Action::FinderCancel);
    let input = finder::resolve_layout(state.terminal_size.area()).input_inner;
    let buffer = render_tick(&state, &Theme::emergency_monochrome(), 0);
    assert_eq!(buffer[(input.x, input.y)].symbol(), "件");
    assert!(row_text(&buffer, input, 0).ends_with(" 1/1 stopped"));
}

#[test]
fn narrow_results_keep_the_scanner_inside_the_frame() {
    let theme = Theme::emergency_monochrome();
    for columns in [4, 6, 8, 10, 20] {
        let state = searching(columns, "*");
        let results = finder::resolve_layout(state.terminal_size.area()).results_inner;
        let buffer = render_tick(&state, &theme, 11);
        let text = buffer_text(&buffer);
        assert_eq!(text.matches('■').count(), usize::from(!results.is_empty()));
        if !results.is_empty() {
            assert!((results.x..results.right()).any(|x| buffer[(x, results.y)].symbol() == "■"));
        }
    }
}

#[test]
fn finder_modal_is_immutable_and_safe_in_a_small_terminal() {
    let mut state = AppState::new(
        PathBuf::from("."),
        "test".into(),
        TerminalSize {
            columns: 20,
            rows: 5,
        },
        WorkspaceOptions::default(),
    );
    state.finder.open(PanelId::Left, PathBuf::from("目录"));
    state.finder.pattern = "*.rs".into();
    let before = state.clone();
    let mut terminal = Terminal::new(TestBackend::new(20, 5)).unwrap();
    terminal
        .draw(|frame| draw(frame, &state, &Theme::emergency_monochrome()))
        .unwrap();
    assert_eq!(state, before);
    assert!(
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .any(|cell| cell.symbol() == ">")
    );
}

#[test]
fn finder_draws_results_input_and_existing_preview_with_static_titles() {
    let mut state = AppState::new(
        PathBuf::from("."),
        "test".into(),
        TerminalSize {
            columns: 100,
            rows: 30,
        },
        WorkspaceOptions::default(),
    );
    state
        .finder
        .open(PanelId::Left, PathBuf::from("root-must-not-be-a-title"));
    state.preview.title = "selected-name-must-not-be-a-title.rs".into();
    state.preview.kind = PreviewKind::Text;
    state.preview.text = LoadState::Ready(TextPreview {
        highlighting: Ok(Vec::new()),
        lines: vec!["finder preview marker".into(), "x".repeat(200)],
        truncated: false,
    });
    let mut theme = Theme::emergency_monochrome();
    theme.float_background = Rgb {
        red: 1,
        green: 2,
        blue: 3,
    }
    .into();
    theme.preview_background = Rgb {
        red: 4,
        green: 5,
        blue: 6,
    }
    .into();
    let finder_layout = finder::resolve_layout(state.terminal_size.area());
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();

    terminal.draw(|frame| draw(frame, &state, &theme)).unwrap();

    let buffer = terminal.backend().buffer();
    let content = buffer_text(buffer);
    assert!(content.contains("Results"));
    assert!(content.contains("Find Files"));
    assert!(content.contains("Preview"));
    assert!(content.contains("finder preview marker"));
    assert!(!content.contains("root-must-not-be-a-title"));
    assert!(!content.contains("selected-name-must-not-be-a-title.rs"));
    for area in [
        finder_layout.preview.media,
        finder_layout.preview.separator,
        finder_layout.preview.metadata,
    ] {
        for y in area.y..area.bottom() {
            assert_eq!(buffer[(area.x, y)].symbol(), " ");
            assert_eq!(buffer[(area.right() - 1, y)].symbol(), " ");
        }
    }
    assert_eq!(
        buffer[(
            finder_layout.preview.separator.x + 1,
            finder_layout.preview.separator.y
        )]
            .symbol(),
        "─"
    );
    assert_eq!(
        buffer[(
            finder_layout.preview.metadata.x,
            finder_layout.preview.metadata.y
        )]
            .bg,
        theme.float_background
    );
}
