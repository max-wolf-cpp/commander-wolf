use super::*;

fn info_state(columns: u16) -> AppState {
    use crate::workspace::{FileAttributes, PanelColumns};
    use std::time::{Duration, UNIX_EPOCH};

    let mut state = AppState::new(
        ".".into(),
        "HalfBlock".into(),
        TerminalSize { columns, rows: 24 },
        WorkspaceOptions {
            columns: PanelColumns {
                size: false,
                modified: false,
            },
            ..WorkspaceOptions::default()
        },
    );
    for (index, panel) in state.workspace.panels.iter_mut().enumerate() {
        panel.entries = [("Cargo.toml", 2191), ("main.rs", 1425)]
            .into_iter()
            .map(|(name, size)| DirectoryEntry {
                name: name.into(),
                path: name.into(),
                size: Some(size),
                modified: Some(UNIX_EPOCH + Duration::from_secs(1_709_219_226)),
                created: Some(UNIX_EPOCH),
                attributes: FileAttributes {
                    read_only: name == "main.rs",
                    archive: true,
                    ..Default::default()
                },
                ..Default::default()
            })
            .collect();
        panel.selected = index;
        panel.marked.insert("main.rs".into());
    }
    state
}

fn info_rows(state: &AppState, theme: &Theme) -> [Vec<String>; 2] {
    let size = state.terminal_size;
    let mut terminal = Terminal::new(TestBackend::new(size.columns, size.rows)).unwrap();
    terminal.draw(|frame| draw(frame, state, theme)).unwrap();
    let buf = terminal.backend().buffer();
    let layout = resolve_layout_with_styles(
        size.area(),
        None,
        state.preview_options.media_percent,
        state.status_line_options.style,
        state.workspace.panel_style,
    );
    // Inspect the same cells when the info is hidden to catch leftover content.
    let rows = layout.panel_info_height(true);
    [layout.left_inner, layout.right_inner].map(|inner| {
        (inner.bottom() - rows..inner.bottom())
            .map(|y| {
                (inner.x..inner.right())
                    .map(|x| buf[(x, y)].symbol())
                    .collect()
            })
            .collect()
    })
}

#[test]
fn panel_titles_keep_the_drive_and_current_directory_in_every_layout() {
    let mut state = info_state(108);
    let path = "D:/Repositories/very-long-owner-and-project-name/crates/wolf";
    state.workspace.active_mut().directory = path.into();
    for style in [
        PanelStyle::Framed,
        PanelStyle::Borderless,
        PanelStyle::Compact,
    ] {
        state.workspace.panel_style = style;
        let mut terminal = Terminal::new(TestBackend::new(108, 24)).unwrap();
        terminal
            .draw(|frame| draw(frame, &state, &Theme::emergency_monochrome()))
            .unwrap();
        let buffer = terminal.backend().buffer();
        let row: String = (0..54).map(|x| buffer[(x, 0)].symbol()).collect();
        assert!(row.contains("D:/Repositories/…/crates/wolf"), "{row}");
        assert_eq!(state.workspace.active().directory, PathBuf::from(path));
    }
}

#[test]
fn links_have_distinct_markers_and_use_the_existing_info_rows() {
    use crate::workspace::{LinkInfo, LinkStatus};
    let theme = Theme::emergency_monochrome();
    for (status, label, marker) in [
        (LinkStatus::Valid, "Target", "[link]"),
        (LinkStatus::Broken, "Broken", "[broken]"),
        (LinkStatus::Unavailable, "Unknown", "[link?]"),
    ] {
        let mut state = info_state(120);
        state.workspace.icon_mode = IconMode::None;
        state.workspace.active_mut().entries[0].link = Some(Box::new(LinkInfo {
            status,
            target: Some("../path with spaces/file.rs".into()),
        }));
        let [left, _] = info_rows(&state, &theme);
        assert!(left[1].contains(&format!("{label} ../path with spaces/file.rs")));
        assert!(left[1].contains("---A"));
        assert!(left[2].contains("29.02.24") && left[2].contains("01.01.70"));
        let mut terminal = Terminal::new(TestBackend::new(120, 24)).unwrap();
        terminal.draw(|frame| draw(frame, &state, &theme)).unwrap();
        assert!(buffer_text(terminal.backend().buffer()).contains(&format!("{marker} Cargo.toml")));
        state.workspace.columns.size = true;
        terminal.draw(|frame| draw(frame, &state, &theme)).unwrap();
        let row: String = (0..60)
            .map(|x| terminal.backend().buffer()[(x, 1)].symbol())
            .collect();
        assert!(row.contains("Cargo.toml"), "{row}");
        assert!(
            row.find("Cargo.toml").unwrap() < row.find(marker).unwrap(),
            "{row}"
        );
        state.terminal_size.columns = 44;
        let [left, _] = info_rows(&state, &theme);
        assert!(left[1].contains("---A"));
        assert!(left[2].contains("29.02.24") && left[3].contains("01.01.70"));
    }
}

#[test]
fn panel_info_follows_each_cursor_even_with_list_columns_hidden() {
    let mut state = info_state(120);
    let theme = Theme::emergency_monochrome();
    let [left, right] = info_rows(&state, &theme);
    assert_eq!(
        left[1].trim(),
        "Size        2,191 B          Modified  29.02.24 15:07:06"
    );
    assert_eq!(
        left[2].trim(),
        "Attributes  ---A             Created   01.01.70 00:00:00"
    );
    assert!(right[1].contains("1,425 B"));
    assert!(right[2].contains("R--A"));

    state.workspace.active_mut().selected = 1;
    assert_eq!(info_rows(&state, &theme), [right.clone(), right]);
    state.workspace.show_panel_info = false;
    assert!(
        info_rows(&state, &theme)
            .iter()
            .flatten()
            .all(|row| row.trim().is_empty())
    );
}

#[test]
fn panel_info_follows_separator_style_and_keeps_one_cell_of_padding() {
    use crate::theme::SeparatorStyle;
    let mut state = info_state(120);
    let mut theme = Theme::emergency_monochrome();
    for panels in [
        PanelStyle::Framed,
        PanelStyle::Borderless,
        PanelStyle::Compact,
    ] {
        state.workspace.panel_style = panels;
        for (separator, glyph) in [
            (SeparatorStyle::Simple, "-"),
            (SeparatorStyle::Double, "═"),
            (SeparatorStyle::Dashed, "┄"),
            (SeparatorStyle::Off, " "),
        ] {
            theme.separator_style = separator;
            for rows in info_rows(&state, &theme) {
                let rule = glyph.repeat(rows[0].chars().count() - 2);
                assert_eq!(rows[0], format!(" {rule} "));
                assert!(rows[1].contains("Modified"));
                assert!(rows[2].contains("Created"));
            }
        }
    }
}

#[test]
fn narrow_panel_info_stacks_dates_and_handles_directories_and_unknown_values() {
    let mut state = info_state(44);
    let theme = Theme::emergency_monochrome();
    let [left, right] = info_rows(&state, &theme);
    assert_eq!(left[1].trim(), "2,191 B       ---A");
    assert_eq!(left[2].trim(), "Mod 29.02.24 15:07");
    assert_eq!(left[3].trim(), "Cre 01.01.70 00:00");
    assert!(right[1].contains("R--A"));

    state.workspace.panels[0].entries[0] = DirectoryEntry {
        is_directory: true,
        ..Default::default()
    };
    state.workspace.panels[1].entries[1].is_parent = true;
    let [dir, parent] = info_rows(&state, &theme);
    assert!(dir[1].contains("<DIR>"));
    assert_eq!(dir[3].trim(), "Cre -");
    assert_eq!(parent[1].trim(), "-             ----");
    state.workspace.panels[1].entries.clear();
    assert_eq!(info_rows(&state, &theme)[1], parent);
}

fn panel_rows(width: u16, size: bool, modified: bool) -> Vec<String> {
    use crate::workspace::{LineNumberMode, PanelColumns};
    use std::time::{Duration, UNIX_EPOCH};

    let mut state = AppState::new(
        ".".into(),
        "test".into(),
        TerminalSize {
            columns: width,
            rows: 20,
        },
        WorkspaceOptions {
            columns: PanelColumns { size, modified },
            line_numbers: LineNumberMode::Relative,
            ..WorkspaceOptions::default()
        },
    );
    let timestamp = UNIX_EPOCH + Duration::from_secs(1_709_219_220);
    for panel in &mut state.workspace.panels {
        panel.entries = [
            ("..", None),
            ("src", None),
            ("cafe\u{301}-資料-very-long-filename.rs", Some(1280)),
            ("zero", Some(0)),
            ("large", Some(u64::MAX)),
            ("unknown", None),
        ]
        .into_iter()
        .map(|(name, bytes)| DirectoryEntry {
            name: name.into(),
            path: name.into(),
            is_directory: matches!(name, ".." | "src"),
            is_parent: name == "..",
            is_hidden: false,
            size: bytes,
            modified: (!matches!(name, ".." | "unknown")).then_some(timestamp),
            ..Default::default()
        })
        .collect();
        panel.selected = 2;
    }

    let mut terminal = Terminal::new(TestBackend::new(width, 20)).unwrap();
    terminal
        .draw(|frame| draw(frame, &state, &Theme::emergency_monochrome()))
        .unwrap();
    terminal
        .backend()
        .buffer()
        .content()
        .chunks(usize::from(width))
        .skip(1)
        .take(6)
        .map(|row| row.iter().map(|cell| cell.symbol()).collect())
        .collect()
}

#[test]
fn file_columns_align_in_both_panels_and_preserve_unicode_extensions() {
    use unicode_segmentation::UnicodeSegmentation;

    let rows = panel_rows(120, true, true);
    assert!(rows[0].contains("..") && !rows[0].contains("<DIR>"));
    assert!(!rows[0].contains("29.02.24"));
    assert!(
        rows[2].contains("cafe\u{301}-資") && rows[2].contains("料") && rows[2].contains("….rs"),
        "{rows:?}"
    );
    for (row, value) in rows[1..5]
        .iter()
        .zip(["<DIR>", "1.25 KiB", "0 B", "16.00 EiB"])
    {
        let pair = format!("{value}  29.02.24 15:07");
        assert_eq!(row.matches(&pair).count(), 2, "{row}");
        assert_eq!(
            row.graphemes(true)
                .enumerate()
                .filter_map(|(i, c)| (c == ":").then_some(i))
                .collect::<Vec<_>>(),
            [55, 115],
            "{row}"
        );
    }
    assert_eq!(
        rows[5].split_whitespace().filter(|s| *s == "-").count(),
        4,
        "{rows:?}"
    );
}

#[test]
fn file_columns_shrink_independently_and_leave_room_for_names() {
    for (size, modified) in [(true, false), (false, true), (false, false)] {
        let rows = panel_rows(120, size, modified);
        assert_eq!(rows[2].contains("1.25 KiB"), size);
        assert_eq!(rows[1].contains("<DIR>"), size);
        assert_eq!(rows[2].contains("29.02.24 15:07"), modified);
        if !size && !modified {
            assert!(rows[2].contains("very-long-filename.rs"));
        }
    }

    let narrow = panel_rows(80, true, true);
    assert!(
        narrow[2].contains("….rs") && narrow[2].contains("1.2K  29.02.24"),
        "{narrow:?}"
    );
    assert!(!narrow[2].contains("15:07"));
    let tiny = panel_rows(48, true, true);
    assert!(tiny[2].contains("….rs") && tiny[3].contains("zero"));
    assert!(!tiny[1].contains("<DIR>") && !tiny[1].contains("29.02.24"));
}

#[test]
fn file_presentation_is_consistent_across_lists_and_icon_modes() {
    use crate::directory_tree::TreeEntry;
    use crate::finder::{FinderEntryKind, FinderResult};
    use ratatui::layout::Margin;
    let mut theme = Theme::emergency_monochrome();
    theme.file_color_policy = crate::theme::FileColorPolicy::DeviconsRgb;
    theme.directory = Rgb::parse("#89B4FA").unwrap().into();
    theme.hidden = Rgb::parse("#6C7086").unwrap().into();
    let file_color = crate::icons::resolve(
        IconMode::NerdFont,
        "main.rs",
        crate::icons::EntryIconKind::File,
    )
    .color
    .unwrap();
    let entries = [
        ("main.rs", false, false),
        ("Source", true, false),
        (".hidden.rs", false, true),
    ]
    .map(|(name, is_directory, is_hidden)| DirectoryEntry {
        name: name.into(),
        path: name.into(),
        is_directory,
        is_hidden,
        ..Default::default()
    });
    for mode in [IconMode::NerdFont, IconMode::Unicode, IconMode::None] {
        for colored in [false, true] {
            for context in ["panel", "directory", "archive", "finder", "tree", "edit"] {
                let mut state = AppState::new(
                    ".".into(),
                    "test".into(),
                    TerminalSize {
                        columns: 100,
                        rows: 40,
                    },
                    WorkspaceOptions {
                        icon_mode: mode,
                        color_file_names: colored,
                        ..WorkspaceOptions::default()
                    },
                );
                state.workspace.panels[0].entries = entries.to_vec();
                let panel_layout = resolve_layout_with_preview(
                    state.terminal_size.area(),
                    Some(PanelId::Right),
                    state.preview_options.media_percent,
                );
                let area = match context {
                    "directory" | "archive" => {
                        state.workspace.preview_visible = true;
                        if context == "directory" {
                            state.preview.directory = LoadState::Ready(DirectoryPreview {
                                entries: entries
                                    .iter()
                                    .map(|entry| DirectoryPreviewEntry {
                                        link: None,
                                        name: entry.name.clone(),
                                        is_directory: entry.is_directory,
                                        is_hidden: entry.is_hidden,
                                    })
                                    .collect(),
                                truncated: false,
                            });
                        } else {
                            state.preview.archive = LoadState::Ready(ArchivePreview {
                                entries: entries
                                    .iter()
                                    .map(|entry| ArchivePreviewEntry {
                                        path: entry.name.clone(),
                                        is_directory: entry.is_directory,
                                    })
                                    .collect(),
                                truncated: false,
                            });
                        }
                        panel_layout.preview.unwrap().media
                    }
                    "finder" => {
                        state.finder.open(PanelId::Left, ".".into());
                        state.finder.results = entries
                            .iter()
                            .map(|entry| FinderResult {
                                absolute_path: entry.path.clone(),
                                relative_path: entry.name.clone(),
                                is_hidden: entry.is_hidden,
                                kind: if entry.is_directory {
                                    FinderEntryKind::Directory
                                } else {
                                    FinderEntryKind::File
                                },
                            })
                            .collect();
                        finder::resolve_layout(state.terminal_size.area()).results_inner
                    }
                    "tree" => {
                        state.directory_tree.open = true;
                        state.directory_tree.entries = entries
                            .iter()
                            .map(|entry| TreeEntry {
                                name: entry.name.clone(),
                                path: entry.path.clone(),
                                is_directory: entry.is_directory,
                                is_hidden: entry.is_hidden,
                                depth: 1,
                                expanded: false,
                                loading: false,
                            })
                            .collect();
                        finder::modal_area(state.terminal_size.area()).inner(Margin::new(1, 1))
                    }
                    "edit" => {
                        state
                            .directory_edit
                            .begin(PanelId::Left, ".".into(), &entries, 0);
                        panel_layout.left_inner
                    }
                    _ => panel_layout.left_inner,
                };
                let mut terminal = Terminal::new(TestBackend::new(100, 40)).unwrap();
                terminal.draw(|frame| draw(frame, &state, &theme)).unwrap();
                let buffer = terminal.backend().buffer();
                let find = |text: &str| {
                    for y in area.y..area.bottom() {
                        for x in area.x..area.right() {
                            let row: String =
                                (x..area.right()).map(|x| buffer[(x, y)].symbol()).collect();
                            if row.starts_with(text) {
                                return (x, y);
                            }
                        }
                    }
                    panic!("missing {text} in {context}, {mode:?}");
                };
                let file = find("main.rs");
                if mode != IconMode::None {
                    let icon =
                        crate::icons::resolve(mode, "main.rs", crate::icons::EntryIconKind::File);
                    assert_eq!(buffer[(file.0 - 2, file.1)].symbol(), icon.glyph);
                    assert_eq!(buffer[(file.0 - 2, file.1)].fg, file_color.into());
                }
                assert_eq!(
                    buffer[file].fg,
                    if colored {
                        file_color.into()
                    } else {
                        theme.text
                    },
                    "{context}, {mode:?}"
                );
                let folder = find(if mode == IconMode::None || context == "edit" {
                    "Source/"
                } else {
                    "Source"
                });
                assert_eq!(buffer[folder].fg, theme.directory);
                if context != "archive" {
                    assert_eq!(buffer[find(".hidden.rs")].fg, theme.hidden);
                }
                if mode == IconMode::None && context == "panel" {
                    assert_eq!(file.0, area.x + 2);
                }
                if mode == IconMode::None && context == "edit" {
                    use ratatui::backend::Backend;
                    assert_eq!(file.0, area.x);
                    let cursor = terminal.backend_mut().get_cursor_position().unwrap();
                    assert_eq!(cursor.x, area.x + "main.rs".len() as u16);
                }
            }
        }
    }
}

#[test]
fn view_does_not_mutate_application_state() {
    let state = AppState::new(
        PathBuf::from("."),
        "test".into(),
        TerminalSize {
            columns: 80,
            rows: 24,
        },
        WorkspaceOptions::default(),
    );
    let before = state.clone();
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal
        .draw(|frame| draw(frame, &state, &Theme::emergency_monochrome()))
        .unwrap();
    assert_eq!(state, before);
}

#[test]
fn active_and_inactive_panels_use_distinct_styles_and_only_active_selection() {
    let mut state = AppState::new(
        PathBuf::from("."),
        "test".into(),
        TerminalSize {
            columns: 80,
            rows: 24,
        },
        WorkspaceOptions::default(),
    );
    for panel in [PanelId::Left, PanelId::Right] {
        state.workspace.panel_mut(panel).directory = PathBuf::from("long unicode 目录");
        state.workspace.panel_mut(panel).entries = vec![DirectoryEntry {
            path: PathBuf::from("文件.txt"),
            name: "文件.txt".into(),
            is_directory: false,
            is_parent: false,
            is_hidden: false,
            ..Default::default()
        }];
    }
    state.workspace.icon_mode = IconMode::Unicode;
    let active = Rgb {
        red: 1,
        green: 2,
        blue: 3,
    };
    let inactive = Rgb {
        red: 4,
        green: 5,
        blue: 6,
    };
    let selected = Rgb {
        red: 7,
        green: 8,
        blue: 9,
    };
    let mut theme = Theme::emergency_monochrome();
    theme.active_border = active.into();
    theme.inactive_border = inactive.into();
    theme.selected = selected.into();
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|frame| draw(frame, &state, &theme)).unwrap();
    let buffer = terminal.backend().buffer();
    assert_eq!(buffer[(0, 1)].fg, active.into());
    assert_eq!(buffer[(40, 1)].fg, inactive.into());
    assert_eq!(buffer[(1, 1)].bg, selected.into());
    assert_eq!(buffer[(41, 1)].bg, theme.base);
    assert!(buffer.content().iter().any(|cell| cell.symbol() == "🗎"));

    theme.borderless_active_title_background = Rgb {
        red: 10,
        green: 11,
        blue: 12,
    }
    .into();
    theme.borderless_inactive_title_background = Rgb {
        red: 13,
        green: 14,
        blue: 15,
    }
    .into();
    theme.borderless_preview_title_background = Rgb {
        red: 16,
        green: 17,
        blue: 18,
    }
    .into();
    theme.borderless_title_left = "".into();
    theme.borderless_title_right = "".into();
    state.workspace.icon_mode = IconMode::NerdFont;
    state.workspace.panel_style = crate::workspace::PanelStyle::Borderless;
    let borderless = resolve_layout_with_styles(
        state.terminal_size.area(),
        None,
        state.preview_options.media_percent,
        state.status_line_options.style,
        state.workspace.panel_style,
    );
    terminal.draw(|frame| draw(frame, &state, &theme)).unwrap();
    let buffer = terminal.backend().buffer();
    assert_eq!(buffer[(0, 0)].symbol(), "");
    assert_eq!(buffer[(0, 0)].fg, theme.borderless_active_title_background);
    assert_eq!(buffer[(1, 0)].bg, theme.borderless_active_title_background);
    assert_eq!(buffer[(borderless.left_panel.right() - 1, 0)].symbol(), "");
    assert_eq!(buffer[(borderless.panel_gap.x, 0)].symbol(), " ");
    assert_eq!(buffer[(borderless.right_panel.x, 0)].symbol(), "");
    assert_eq!(
        buffer[(borderless.right_panel.x + 1, 0)].bg,
        theme.borderless_inactive_title_background
    );

    state.workspace.preview_visible = true;
    state.preview.title = "preview.png".into();
    terminal.draw(|frame| draw(frame, &state, &theme)).unwrap();
    let buffer = terminal.backend().buffer();
    assert_eq!(
        buffer[(borderless.right_panel.x + 1, 0)].bg,
        theme.borderless_preview_title_background
    );
    assert_eq!(
        buffer[(borderless.right_panel.x + 1, 1)].bg,
        theme.preview_background
    );

    state.workspace.preview_visible = false;
    state.workspace.panel_style = crate::workspace::PanelStyle::Compact;
    terminal.draw(|frame| draw(frame, &state, &theme)).unwrap();
    let buffer = terminal.backend().buffer();
    assert_eq!(buffer[(borderless.panel_gap.x, 0)].symbol(), " ");
    assert_eq!(buffer[(borderless.panel_gap.x, 1)].symbol(), "│");
    assert_eq!(
        buffer[(borderless.panel_gap.x, 1)].fg,
        theme.inactive_border
    );
}
