use ratatui::buffer::Buffer;
use ratatui::style::Color;

use super::*;
use crate::app::{Action, update};
use crate::finder::{FinderEntryKind, FinderResult};

fn searching(columns: u16, pattern: &str) -> AppState {
    let mut state = AppState::new(
        PathBuf::from("."),
        "test".into(),
        TerminalSize { columns, rows: 24 },
        WorkspaceOptions::default(),
    );
    state.workspace.icon_mode = IconMode::Unicode;
    update(&mut state, Action::FinderOpen);
    state.finder.pattern = pattern.into();
    update(&mut state, Action::FinderSubmit);
    state
}

fn render_tick(state: &AppState, theme: &Theme, tick: usize) -> Buffer {
    let size = state.terminal_size;
    let mut terminal = Terminal::new(TestBackend::new(size.columns, size.rows)).unwrap();
    terminal
        .draw(|frame| draw_with_finder_tick(frame, state, theme, tick))
        .unwrap();
    terminal.backend().buffer().clone()
}

#[test]
fn searching_centers_the_scanner_and_spins_beside_the_count() {
    let state = searching(100, "ui.cpp");
    let mut theme = Theme::emergency_monochrome();
    theme.mode_search = Color::Rgb(200, 100, 80);
    theme.hidden = Color::Rgb(20, 20, 20);
    let layout = finder::resolve_layout(state.terminal_size.area());
    let results = layout.results_inner;
    let y = results.y + results.height / 2;
    let start = results.x + (results.width - 10) / 2;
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
fn streamed_results_replace_the_scanner_and_stopping_removes_the_spinner() {
    let mut state = searching(100, "*.rs");
    let theme = Theme::emergency_monochrome();
    let generation = state.finder.generation;
    update(
        &mut state,
        Action::FinderResultsAdded {
            generation,
            results: vec![FinderResult {
                absolute_path: "src/main.rs".into(),
                relative_path: "src/main.rs".into(),
                kind: FinderEntryKind::File,
                is_hidden: false,
            }],
        },
    );

    let text = buffer_text(&render_tick(&state, &theme, 2));
    assert!(text.contains("src/main.rs"));
    assert!(!text.contains('■'));
    assert!(text.contains("⠙ 1"));

    for action in [
        Action::FinderCancel,
        Action::FinderCompleted {
            generation,
            skipped: 0,
            truncated: false,
            cancelled: false,
        },
    ] {
        let mut stopped = state.clone();
        update(&mut stopped, action);
        let buffer = render_tick(&stopped, &theme, 3);
        assert_eq!(buffer, render_tick(&stopped, &theme, 4));
        assert!(buffer_text(&buffer).contains("1 / 1"));
    }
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
            let y = results.y + results.height / 2;
            assert!((results.x..results.right()).any(|x| buffer[(x, y)].symbol() == "■"));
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
