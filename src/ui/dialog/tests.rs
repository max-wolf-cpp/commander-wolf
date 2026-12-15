use super::*;
use crate::dialogs::DialogKind;
use crate::dialogs::{FileConflict, FileConflictState};
use crate::directory_edit::EditLine;
use crate::file_operations::FileOperation;
use crate::file_operations::{FileOperationBatchRequest, PanelRefreshRequest, RefreshSelection};
use crate::preview::FileMetadata;
use crate::terminal::TerminalSize;
use crate::theme::Rgb;
use crate::workspace::{DirectoryEntry, PanelId, WorkspaceOptions};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::text::Line;

#[test]
fn file_conflict_surfaces_operation_title_actions_and_accented_shortcuts() {
    let mut state = conflict_fixture();

    let text = command_line_text(&state);
    assert!(text.starts_with("Copy conflict: a | New"));
    assert!(text.contains(" | a | Existing"));
    assert!(text.contains(" | to/a | "));
    assert!(text.ends_with("[O]verwrite   [S]kip   [C]ancel"));
    assert!(text.contains("[ ] Apply to [a]ll remaining conflicts"));
    assert!(!text.contains("1 / 2"));
    state.file_conflict.as_mut().unwrap().toggle_apply_to_all();
    assert!(command_line_text(&state).contains("[x] Apply to [a]ll remaining conflicts"));

    let accent = ratatui::style::Color::Rgb(250, 179, 135);
    let mut theme = Theme::emergency_monochrome();
    theme.dialog_warning = accent;
    let dialog = super::content::build(&state, &theme, Some(Rect::new(0, 0, 76, 22)));
    let keys: Vec<_> = dialog
        .actions
        .iter()
        .flat_map(|line| &line.spans)
        .filter(|span| {
            span.style.fg == Some(accent) && span.style.add_modifier.contains(Modifier::BOLD)
        })
        .map(|span| span.content.as_ref())
        .collect();
    assert_eq!(keys, ["a", "O", "S", "C"]);
    for span in dialog.actions.iter().flat_map(|line| &line.spans) {
        if !keys.contains(&span.content.as_ref()) {
            assert_eq!(span.style, Style::default());
        }
    }

    state.mode = AppMode::Confirm;
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal.draw(|frame| draw(frame, &state, &theme)).unwrap();
    let buffer = terminal.backend().buffer();
    let title_y = (0..24).find(|&y| buffer[(7, y)].symbol() == "C").unwrap();
    assert_eq!(buffer[(2, title_y)].fg, accent);
    assert_eq!(buffer[(7, title_y)].fg, accent);
    assert!(buffer[(7, title_y)].modifier.contains(Modifier::BOLD));
    assert_eq!(buffer[(4, title_y + 1)].symbol(), "a");
    assert!(buffer[(4, title_y + 1)].modifier.contains(Modifier::BOLD));
    assert!(rendered_dialog(&state, 80, 24).contains("[x] Apply to all remaining conflicts"));

    let conflict_state = state.file_conflict.as_mut().unwrap();
    conflict_state.request.operations.truncate(1);
    let (_, lines, _, _) = content(&state, &theme);
    assert!(!command_line_text(&state).contains("Apply to"));
    assert!(lines.iter().all(|line| {
        !line
            .spans
            .iter()
            .any(|span| span.content.contains("Apply to"))
    }));

    let conflict_state = state.file_conflict.as_mut().unwrap();
    conflict_state.request.operations = vec![FileOperation::Move {
        source: "a".into(),
        destination: "to/a".into(),
        overwrite: false,
    }];
    assert_eq!(content(&state, &theme).0, "Move conflict");
    assert!(command_line_text(&state).starts_with("Move conflict"));
}

#[test]
fn conflict_dialog_fits_paths_metadata_and_all_controls() {
    let paths = [
        r"E:\Repositories\MaxWolf\ConfigVault\WindowsTerminal\Microsoft.PowerShell_profile.ps1"
            .to_owned(),
        format!(
            "E:/{}長い名前/профиль с пробелами.txt",
            "long-directory/".repeat(18)
        ),
    ];
    for path in paths {
        for columns in [40, 80, 120] {
            for batch in [false, true] {
                let mut state = conflict_fixture();
                state.mode = AppMode::Confirm;
                let conflict_state = state.file_conflict.as_mut().unwrap();
                if !batch {
                    conflict_state.request.operations.truncate(1);
                }
                let conflict = &mut conflict_state.conflicts[0];
                conflict.destination = path.clone().into();
                conflict.new_metadata.size = "1.58 KiB (1,621 bytes)".into();
                conflict.new_metadata.modified = "2026-10-11 19:01:35 UTC".into();
                conflict.existing_metadata.modified = "2026-05-21 17:10:33 UTC".into();

                let text = rendered_dialog(&state, columns, 40);
                assert!(text.contains("New"), "{columns}, {batch}: {text}");
                assert!(
                    text.contains("1.58 KiB (1,621 bytes)"),
                    "{columns}, {batch}: {text}"
                );
                assert!(
                    text.contains("2026-10-11 19:01:35 UTC"),
                    "{columns}, {batch}: {text}"
                );
                assert!(
                    text.contains("2026-05-21 17:10:33 UTC"),
                    "{columns}, {batch}: {text}"
                );
                assert!(text.contains("Existing"), "{columns}, {batch}: {text}");
                assert!(
                    text.contains("Overwrite   Skip   Cancel"),
                    "{columns}, {batch}: {text}"
                );
                if batch {
                    assert!(text.contains("Apply to all"), "{columns}: {text}");
                    assert!(text.contains("remaining"), "{columns}: {text}");
                    assert!(text.contains("conflicts"), "{columns}: {text}");
                }
                if columns == 120 && path.is_ascii() {
                    assert!(text.contains(&path), "{columns}: {text}");
                }
            }
        }
    }
}

#[test]
fn narrow_conflict_shortens_metadata_only_at_complete_values() {
    let mut state = conflict_fixture();
    state.mode = AppMode::Confirm;
    let metadata = &mut state.file_conflict.as_mut().unwrap().conflicts[0].new_metadata;
    metadata.size = "3.20 KiB (3,277 bytes)".into();
    metadata.modified = "2026-12-12 10:24:00 UTC".into();

    for (columns, expected) in [(26, "New 3.20 KiB"), (34, "New 3.20 KiB 2026-12-12")] {
        let text = rendered_dialog(&state, columns, 9);
        let row = text.lines().find(|row| row.contains("New")).unwrap();
        let details = row.trim_matches(|c| !char::is_alphanumeric(c));
        assert_eq!(
            details.split_whitespace().collect::<Vec<_>>().join(" "),
            expected,
            "{text}"
        );
    }
}

#[test]
fn nested_conflict_compares_the_current_pair_and_counts_only_conflicts() {
    use crate::app::{Action, update};
    use crate::file_operations::DirectoryTransfer;

    let mut state = conflict_fixture();
    state.mode = AppMode::Confirm;
    let batch = state.file_conflict.as_mut().unwrap();
    let mut second = batch.conflicts[0].clone();
    second.source = "D:/Work/wolf/themes/colors.lua".into();
    second.destination = "D:/Backup/wolf/themes/colors.lua".into();
    second.new_metadata.size = "214 B (214 bytes)".into();
    second.new_metadata.modified = "2026-12-12 10:24:00 UTC".into();
    second.existing_metadata.size = "153 B (153 bytes)".into();
    second.existing_metadata.modified = "2026-12-10 18:03:00 UTC".into();
    let mut entries = batch.request.operations.clone();
    entries.push(FileOperation::Copy {
        source: second.source.clone(),
        destination: second.destination.clone(),
        overwrite: false,
    });
    batch.request.operations = vec![FileOperation::MergeDirectory {
        source: "D:/Work/wolf".into(),
        destination: "D:/Backup/wolf".into(),
        transfer: DirectoryTransfer::Copy,
        entries,
    }];
    batch.conflicts.push(second);

    assert!(rendered_dialog(&state, 80, 24).contains("1 / 2"));
    update(&mut state, Action::SkipFileConflict);
    update(&mut state, Action::ToggleFileConflictApplyToAll);
    let text = rendered_dialog(&state, 80, 24);
    assert!(
        text.lines()
            .any(|row| row.contains("colors.lua") && row.contains("2 / 2"))
    );
    let rows: Vec<_> = text.lines().collect();
    for (label, size, date, folder) in [
        (
            "New",
            "214 B (214 bytes)",
            "2026-12-12 10:24:00 UTC",
            "Work",
        ),
        (
            "Existing",
            "153 B (153 bytes)",
            "2026-12-10 18:03:00 UTC",
            "Backup",
        ),
    ] {
        let index = rows.iter().position(|row| row.contains(label)).unwrap();
        assert!(rows[index].contains(size) && rows[index].contains(date));
        assert!(rows[index + 1].contains(&format!("D:/{folder}/wolf/themes/colors.lua")));
    }
    let mut theme = Theme::emergency_monochrome();
    theme.dialog_warning = ratatui::style::Color::Yellow;
    let (_, lines, _, _) = content(&state, &theme);
    for folder in ["Work", "Backup"] {
        assert!(lines.iter().flat_map(|line| &line.spans).any(|span| {
            span.content == folder
                && span.style.fg == Some(theme.dialog_warning)
                && span.style.add_modifier.contains(Modifier::BOLD)
        }));
    }

    let short = rendered_dialog(&state, 40, 5);
    for detail in [
        "colors.lua",
        "2 / 2",
        "[x] Apply to all",
        "Overwrite   Skip   Cancel",
    ] {
        assert!(short.contains(detail), "{short}");
    }
    let tiny = rendered_dialog(&state, 80, 3);
    for detail in [
        "colors.lua",
        "2 / 2",
        "[x] all",
        "Overwrite   Skip   Cancel",
    ] {
        assert!(tiny.contains(detail), "{tiny}");
    }
    let compact = rendered_dialog(&state, 19, 5);
    assert!(
        compact.contains("colors.lua") && compact.contains("2/2"),
        "{compact}"
    );
    assert!(
        compact.contains("[x] all") && compact.contains("O S C"),
        "{compact}"
    );

    let command = command_line_text(&state);
    assert!(command.contains("colors.lua  2 / 2"));
    assert!(command.contains("D:/Work/wolf/themes/colors.lua"));
    assert!(command.contains("D:/Backup/wolf/themes/colors.lua"));
    assert!(command.contains("[x] Apply to [a]ll remaining conflicts"));
}

#[test]
fn long_shared_paths_keep_the_distinguishing_folder_visible() {
    let mut state = conflict_fixture();
    state.mode = AppMode::Confirm;
    let path = |folder: &str| {
        format!(
            "D:/{}/{}-{folder}/{}/cafe\u{301}.lua",
            "same/".repeat(40),
            "資料".repeat(24),
            "common/".repeat(35)
        )
    };
    let conflict = &mut state.file_conflict.as_mut().unwrap().conflicts[0];
    conflict.source = path("Work").into();
    conflict.destination = path("Backup").into();
    for (width, rows) in [(40, 9), (80, 24), (120, 36)] {
        let text = rendered_dialog(&state, width, rows);
        for part in [
            "cafe\u{301}.lua",
            "-Work/",
            "-Backup/",
            "…",
            "Overwrite   Skip   Cancel",
        ] {
            assert!(text.contains(part), "{text}");
        }
    }
}

#[test]
fn constrained_dialog_keeps_choices_visible_ahead_of_long_details() {
    for rows in [5, 6, 10, 14] {
        let mut state = conflict_fixture();
        state.mode = AppMode::Confirm;
        state.file_conflict.as_mut().unwrap().conflicts[0].destination =
            format!("root/{}file.txt", "very-long-directory/".repeat(100)).into();
        let text = rendered_dialog(&state, 40, rows);
        assert!(text.contains("file.txt"), "{rows}: {text}");
        assert!(text.contains("[ ] Apply to all"), "{rows}: {text}");
        assert!(text.contains("Overwrite   Skip   Cancel"), "{rows}: {text}");

        let mut request = state.file_conflict.take().unwrap().request;
        request.operations = vec![FileOperation::Delete {
            source: format!("root/{}file.txt", "very-long-directory/".repeat(100)).into(),
        }];
        state.confirmation = Some(request);
        let text = rendered_dialog(&state, 40, rows);
        assert!(text.contains("Delete   Cancel"), "{rows}: {text}");
    }
}

#[test]
fn confirmation_kinds_distinguish_info_and_warning_dialogs() {
    let mut state = AppState::new(
        ".".into(),
        "test".into(),
        TerminalSize {
            columns: 80,
            rows: 24,
        },
        WorkspaceOptions::default(),
    );
    state.dialog_kind = DialogKind::Info;
    assert_eq!(
        content(&state, &Theme::emergency_monochrome()).3,
        DialogKind::Info
    );

    state.dialog_kind = DialogKind::Warning;
    assert_eq!(
        content(&state, &Theme::emergency_monochrome()).3,
        DialogKind::Warning
    );

    state.dialog_kind = DialogKind::Error;
    assert_eq!(
        content(&state, &Theme::emergency_monochrome()).3,
        DialogKind::Error
    );
}

#[test]
fn directory_edit_confirmation_lists_colored_changes_and_actions() {
    let mut state = AppState::new(
        ".".into(),
        "test".into(),
        TerminalSize {
            columns: 80,
            rows: 24,
        },
        WorkspaceOptions::default(),
    );
    state.directory_edit.begin(
        PanelId::Left,
        "root".into(),
        &[
            DirectoryEntry {
                path: "root/README.md".into(),
                name: "README.md".into(),
                is_directory: false,
                is_parent: false,
                is_hidden: false,
                ..Default::default()
            },
            DirectoryEntry {
                path: "root/compile_commands.json".into(),
                name: "compile_commands.json".into(),
                is_directory: false,
                is_parent: false,
                is_hidden: false,
                ..Default::default()
            },
        ],
        0,
    );
    state.directory_edit.lines[0].text = "README1.md".into();
    state.directory_edit.lines.remove(1);
    state.directory_edit.lines.push(EditLine {
        text: "test.txt".into(),
        original: None,
    });
    state.directory_edit.awaiting_confirmation = true;
    state.dialog_kind = DialogKind::Info;

    let mut theme = Theme::emergency_monochrome();
    theme.mode_insert = Rgb::parse("#A6E3A1").unwrap().into();
    theme.error = Rgb::parse("#F38BA8").unwrap().into();
    theme.dialog_warning = Rgb::parse("#FAB387").unwrap().into();
    theme.directory_edit_create = Rgb::parse("#010203").unwrap().into();
    theme.directory_edit_rename = Rgb::parse("#040506").unwrap().into();
    theme.directory_edit_delete = Rgb::parse("#070809").unwrap().into();
    let (title, lines, height, kind) = content(&state, &theme);

    assert_eq!(title, "Confirmation");
    assert_eq!(
        command_line_text(&state),
        "Confirmation: CREATE test.txt | RENAME README.md → README1.md | TRASH compile_commands.json | [Y]es   [N]o   [C]ancel"
    );
    assert_eq!(kind, DialogKind::Info);
    assert_eq!(height, 7);
    let rendered = lines
        .iter()
        .map(|line| {
            line.spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>()
        })
        .collect::<Vec<_>>();
    assert_eq!(
        rendered,
        vec![
            " CREATE test.txt",
            " RENAME README.md → README1.md",
            " TRASH compile_commands.json",
            "",
            " Yes   No   Cancel",
        ]
    );
    assert_eq!(
        lines[0].spans[1].style.fg,
        Some(theme.directory_edit_create)
    );
    assert_eq!(
        lines[1].spans[1].style.fg,
        Some(theme.directory_edit_rename)
    );
    assert_eq!(lines[2].spans[1].style.fg, Some(theme.dialog_warning));
    let accent = theme.dialog_color(state.dialog_kind);
    for span in [&lines[4].spans[1], &lines[4].spans[3], &lines[4].spans[5]] {
        assert_eq!(span.style.fg, Some(accent));
        assert!(span.style.add_modifier.contains(Modifier::BOLD));
    }
}

#[test]
fn delete_confirmation_names_the_target_and_distinguishes_trash_from_permanent_deletion() {
    let mut state = AppState::new(
        ".".into(),
        "test".into(),
        TerminalSize {
            columns: 80,
            rows: 24,
        },
        WorkspaceOptions::default(),
    );
    let target = std::path::PathBuf::from("root/archive");
    state.workspace.panel_mut(PanelId::Left).entries = vec![DirectoryEntry {
        path: target.clone(),
        name: "archive".into(),
        is_directory: true,
        is_parent: false,
        is_hidden: false,
        ..Default::default()
    }];
    let refresh = [PanelId::Left, PanelId::Right].map(|panel| PanelRefreshRequest {
        panel,
        directory: "root".into(),
        selection: RefreshSelection {
            preferred: None,
            fallback_index: 0,
        },
    });
    state.confirmation = Some(FileOperationBatchRequest {
        operations: vec![FileOperation::Delete {
            source: target.clone(),
        }],
        source_panel: PanelId::Left,
        protected_directory: "other".into(),
        refresh,
    });
    state.dialog_kind = DialogKind::Warning;
    let mut theme = Theme::emergency_monochrome();
    theme.dialog_warning = Rgb::parse("#FAB387").unwrap().into();
    theme.dialog_error = Rgb::parse("#F38BA8").unwrap().into();
    state.confirmation.as_mut().unwrap().operations[0] = FileOperation::Trash {
        source: target.clone(),
    };
    assert_eq!(
        command_line_text(&state),
        "Move to Trash: Move directory to Trash? | root/archive | [T]rash   [C]ancel"
    );
    let (_, lines, height, kind) = content(&state, &theme);
    assert_eq!(kind, DialogKind::Warning);
    assert_eq!(height, 6);
    assert_eq!(lines[3].spans[1].style.fg, Some(theme.dialog_warning));
    state.confirmation.as_mut().unwrap().operations[0] = FileOperation::Delete { source: target };
    state.dialog_kind = DialogKind::Error;

    let (title, lines, height, kind) = content(&state, &theme);
    let rendered = lines
        .iter()
        .map(|line| {
            line.spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>()
        })
        .collect::<Vec<_>>();
    assert_eq!(title, "Permanent deletion");
    assert_eq!(
        command_line_text(&state),
        "Permanent deletion: Delete directory permanently? | root/archive | This action cannot be undone. | [D]elete   [C]ancel"
    );
    assert_eq!(kind, DialogKind::Error);
    assert_eq!(height, 7);
    assert_eq!(
        rendered,
        vec![
            " Delete directory permanently?",
            " root/archive",
            " This action cannot be undone.",
            "",
            " Delete   Cancel",
        ]
    );
    for span in [&lines[4].spans[1], &lines[4].spans[4]] {
        assert_eq!(span.style.fg, Some(theme.dialog_error));
        assert!(span.style.add_modifier.contains(Modifier::BOLD));
    }

    state.workspace.panel_mut(PanelId::Left).entries[0].is_directory = false;
    assert_eq!(
        command_line_text(&state),
        "Permanent deletion: Delete file permanently? | root/archive | This action cannot be undone. | [D]elete   [C]ancel"
    );
    assert_eq!(
        content(&state, &theme).1[0].spans[0].content,
        " Delete file permanently?"
    );
    state
        .confirmation
        .as_mut()
        .unwrap()
        .operations
        .push(FileOperation::Delete {
            source: "root/second".into(),
        });
    let (_, lines, height, _) = content(&state, &theme);
    assert_eq!(height, 6);
    assert_eq!(
        command_line_text(&state),
        "Permanent deletion: Delete 2 selected entries permanently? | This action cannot be undone. | [D]elete   [C]ancel"
    );
    assert_eq!(
        lines[0].spans[0].content,
        " Delete 2 selected entries permanently?"
    );
}

fn content(state: &AppState, theme: &Theme) -> (&'static str, Vec<Line<'static>>, u16, DialogKind) {
    let dialog = super::content::build(state, theme, Some(state.terminal_size.area()));
    let lines = dialog
        .body
        .into_iter()
        .chain(dialog.actions)
        .collect::<Vec<_>>();
    let height = u16::try_from(lines.len()).unwrap().saturating_add(2);
    (dialog.title, lines, height, dialog.kind)
}

fn conflict_fixture() -> AppState {
    let mut state = AppState::new(
        ".".into(),
        "test".into(),
        TerminalSize {
            columns: 80,
            rows: 24,
        },
        WorkspaceOptions::default(),
    );
    let metadata = FileMetadata {
        path: "a".into(),
        file_type: "Regular file".into(),
        size: "1 B (1 bytes)".into(),
        created: "Unavailable".into(),
        modified: "Unavailable".into(),
        permissions: "Read/write".into(),
        extension: None,
        hard_links: None,
        target: None,
    };
    let refresh = [PanelId::Left, PanelId::Right].map(|panel| PanelRefreshRequest {
        panel,
        directory: ".".into(),
        selection: RefreshSelection {
            preferred: None,
            fallback_index: 0,
        },
    });
    let request = FileOperationBatchRequest {
        operations: ["a", "b"]
            .into_iter()
            .map(|name| FileOperation::Copy {
                source: name.into(),
                destination: format!("to/{name}").into(),
                overwrite: false,
            })
            .collect(),
        source_panel: PanelId::Left,
        protected_directory: "to".into(),
        refresh,
    };
    state.file_conflict = Some(FileConflictState::new(
        request,
        vec![FileConflict {
            source: "a".into(),
            destination: "to/a".into(),
            new_metadata: metadata.clone(),
            existing_metadata: metadata,
        }],
    ));
    state.dialog_kind = DialogKind::Warning;
    state
}

fn rendered_dialog(state: &AppState, columns: u16, rows: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(columns, rows)).unwrap();
    terminal
        .draw(|frame| draw(frame, state, &Theme::emergency_monochrome()))
        .unwrap();
    terminal
        .backend()
        .buffer()
        .content
        .chunks(usize::from(columns))
        .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}
