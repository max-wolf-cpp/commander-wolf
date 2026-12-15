use super::*;
use crate::file_operations::OperationStatus;
use crate::test_support::TempDirectory;
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;

#[test]
fn delete_requires_explicit_confirmation_and_keeps_the_saved_source() {
    let mut state = state();
    assert!(update(&mut state, Action::RequestDelete).is_empty());
    assert_eq!(state.mode, AppMode::Confirm);
    assert_eq!(state.dialog_kind, DialogKind::Warning);
    assert!(matches!(
        state.confirmation.as_ref().map(|value| value.operations.as_slice()),
        Some([FileOperation::Trash { source }]) if source == &PathBuf::from("a.png")
    ));

    state.workspace.active_mut().selected = 1;
    assert!(update(&mut state, Action::ConfirmDelete).is_empty());
    assert_eq!(state.mode, AppMode::Confirm);
    let effects = update(&mut state, Action::ConfirmTrash);
    assert_eq!(state.mode, AppMode::Normal);
    assert!(matches!(
        effects.last(),
        Some(Effect::PerformFileOperationBatch(FileOperationBatchRequest {
            operations,
            ..
        })) if matches!(operations.as_slice(), [FileOperation::Trash { source }] if source == &PathBuf::from("a.png"))
    ));

    update(&mut state, Action::RequestDelete);
    assert!(update(&mut state, Action::CancelConfirmation).is_empty());
    assert_eq!(state.mode, AppMode::Normal);
    assert!(state.confirmation.is_none());
}

#[test]
fn explicit_removals_override_the_default_and_confirm_independently() {
    let mut state = state();
    state.delete_options.delete_to_trash = false;
    state.delete_options.confirm_trash = false;
    assert!(update(&mut state, Action::RequestDelete).is_empty());
    assert_eq!(state.dialog_kind, DialogKind::Error);
    assert!(update(&mut state, Action::AcceptConfirmation).is_empty());
    assert!(update(&mut state, Action::ConfirmTrash).is_empty());
    assert!(matches!(update(&mut state, Action::ConfirmDelete).last(),
        Some(Effect::PerformFileOperationBatch(request)) if matches!(request.operations.as_slice(), [FileOperation::Delete { .. }])));

    assert!(matches!(update(&mut state, Action::RequestTrash).last(),
        Some(Effect::PerformFileOperationBatch(request)) if matches!(request.operations.as_slice(), [FileOperation::Trash { .. }])));
    state.delete_options.delete_to_trash = true;
    state.delete_options.confirm_trash = true;
    state.delete_options.confirm_delete = false;
    assert!(
        matches!(update(&mut state, Action::RequestPermanentDelete).last(),
        Some(Effect::PerformFileOperationBatch(request)) if matches!(request.operations.as_slice(), [FileOperation::Delete { .. }]))
    );
    assert!(update(&mut state, Action::RequestDelete).is_empty());
    assert_eq!(state.dialog_kind, DialogKind::Warning);
}

#[test]
fn parent_entry_is_rejected_for_every_selected_file_operation() {
    let mut state = state();
    state.workspace.active_mut().entries[0].is_parent = true;

    for action in [
        Action::CopyToOther,
        Action::MoveToOther,
        Action::RequestDelete,
        Action::RequestPermanentDelete,
        Action::RequestTrash,
        Action::Rename("new".into()),
    ] {
        assert!(update(&mut state, action).is_empty());
        assert!(
            state
                .notification
                .as_ref()
                .is_some_and(|notification| notification.message.contains("'..'"))
        );
    }
}

#[test]
fn copy_builds_resolved_paths_and_selection_policy() {
    let mut state = state();
    state.workspace.panel_mut(PanelId::Left).directory = PathBuf::from("left");
    state.workspace.panel_mut(PanelId::Left).entries[0].path = PathBuf::from("left/a.png");
    state.workspace.panel_mut(PanelId::Right).directory = PathBuf::from("right");

    let effects = update(&mut state, Action::CopyToOther);
    assert!(matches!(
        effects.as_slice(),
        [Effect::PerformFileOperationBatch(FileOperationBatchRequest {
            operations,
            refresh,
            ..
        })] if matches!(operations.as_slice(), [FileOperation::Copy { source, destination, .. }]
                if source == &PathBuf::from("left/a.png")
                    && destination == &PathBuf::from("right/a.png"))
            && refresh[0].selection.preferred.as_ref() == Some(&PathBuf::from("left/a.png"))
    ));
}

#[test]
fn copy_and_move_conflicts_wait_for_a_choice_and_apply_overwrite_to_the_batch() {
    let root = std::env::temp_dir().join(format!(
        "commander-wolf-copy-dialog-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let left = root.join("left");
    let right = root.join("right");
    std::fs::create_dir_all(&left).unwrap();
    std::fs::create_dir_all(&right).unwrap();
    for name in ["a.txt", "b.txt"] {
        std::fs::write(left.join(name), "new").unwrap();
        std::fs::write(right.join(name), "old").unwrap();
    }

    let mut state = state();
    state.workspace.panel_mut(PanelId::Left).directory = left.clone();
    state.workspace.panel_mut(PanelId::Right).directory = right.clone();
    state.workspace.panel_mut(PanelId::Left).entries = ["a.txt", "b.txt"]
        .into_iter()
        .map(|name| DirectoryEntry {
            path: left.join(name),
            name: name.into(),
            is_directory: false,
            is_parent: false,
            is_hidden: false,
            ..Default::default()
        })
        .collect();

    update(&mut state, Action::ToggleMark);
    state.workspace.active_mut().selected = 1;
    update(&mut state, Action::ToggleMark);

    let effects = update(&mut state, Action::CopyToOther);
    assert!(
        !effects
            .iter()
            .any(|effect| matches!(effect, Effect::PerformFileOperationBatch(_)))
    );
    assert_eq!(state.mode, AppMode::Confirm);
    assert_eq!(state.dialog_kind, DialogKind::Warning);
    assert_eq!(state.file_conflict.as_ref().unwrap().conflicts.len(), 2);

    let mut cancelled = state.clone();
    update(&mut cancelled, Action::CancelConfirmation);
    assert!(cancelled.file_conflict.is_none());
    assert_eq!(cancelled.workspace.active().marked.len(), 2);

    let mut skipped = state.clone();
    update(&mut skipped, Action::ToggleFileConflictApplyToAll);
    let effects = update(&mut skipped, Action::SkipFileConflict);
    assert!(
        !effects
            .iter()
            .any(|effect| matches!(effect, Effect::PerformFileOperationBatch(_)))
    );
    assert!(skipped.workspace.active().marked.is_empty());
    assert_eq!(skipped.mode, AppMode::Normal);

    update(&mut state, Action::ToggleFileConflictApplyToAll);
    let effects = update(&mut state, Action::OverwriteFileConflict);
    assert!(matches!(
        effects.as_slice(),
        [Effect::PerformFileOperationBatch(request)]
            if request.operations.len() == 2
                && request.operations.iter().all(FileOperation::overwrites)
    ));
    assert!(state.file_conflict.is_none());
    assert_eq!(state.mode, AppMode::Normal);

    let effects = update(&mut state, Action::MoveToOther);
    assert!(
        !effects
            .iter()
            .any(|effect| matches!(effect, Effect::PerformFileOperationBatch(_)))
    );
    assert_eq!(
        state
            .file_conflict
            .as_ref()
            .and_then(|conflict| conflict.request.kind()),
        Some(FileOperationKind::Move)
    );

    update(&mut state, Action::ToggleFileConflictApplyToAll);
    let effects = update(&mut state, Action::OverwriteFileConflict);
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::PerformFileOperationBatch(request)
            if request.operations.len() == 2
                && request.operations.iter().all(|operation| matches!(
                    operation,
                    FileOperation::Move { overwrite: true, .. }
                ))
    )));
    assert!(state.file_conflict.is_none());

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn copy_and_move_merge_matching_directories_without_prompt() {
    for action in [Action::CopyToOther, Action::MoveToOther] {
        let root = TempDirectory::new();
        let left = root.join("left");
        let right = root.join("right");
        let source = left.join("folder");
        let destination = right.join("folder");
        fs::create_dir_all(source.join("nested/empty")).unwrap();
        fs::create_dir_all(destination.join("nested")).unwrap();
        fs::write(source.join("nested/source.txt"), b"source").unwrap();
        fs::write(destination.join("nested/destination.txt"), b"destination").unwrap();

        let mut state = transfer_folder_state(&left, &right);
        let moving = action == Action::MoveToOther;
        let effects = update(&mut state, action);
        assert!(state.file_conflict.is_none());
        execute_transfer(effects);

        assert!(destination.join("nested/empty").is_dir());
        assert_eq!(
            fs::read(destination.join("nested/source.txt")).unwrap(),
            b"source"
        );
        assert_eq!(
            fs::read(destination.join("nested/destination.txt")).unwrap(),
            b"destination"
        );
        assert_eq!(source.exists(), !moving);
    }
}

#[test]
fn nested_move_conflicts_allow_cancel_skip_and_overwrite_all_remaining() {
    let root = TempDirectory::new();
    let left = root.join("left");
    let right = root.join("right");
    let source = left.join("folder/nested");
    let destination = right.join("folder/nested");
    fs::create_dir_all(&source).unwrap();
    fs::create_dir_all(&destination).unwrap();
    let names = ["a.txt", "b.txt", "c.txt"];
    for name in names {
        fs::write(source.join(name), b"new").unwrap();
        fs::write(destination.join(name), b"old").unwrap();
    }
    fs::write(source.join("source.txt"), b"source").unwrap();
    fs::write(destination.join("destination.txt"), b"destination").unwrap();

    let mut state = transfer_folder_state(&left, &right);
    let effects = update(&mut state, Action::MoveToOther);
    assert!(!effects.iter().any(is_transfer_effect));
    let conflicts = &state.file_conflict.as_ref().unwrap().conflicts;
    assert_eq!(conflicts.len(), names.len());
    for name in names {
        assert!(conflicts.iter().any(|conflict| {
            conflict.source == source.join(name) && conflict.destination == destination.join(name)
        }));
    }

    let effects = update(&mut state, Action::CancelConfirmation);
    assert!(!effects.iter().any(is_transfer_effect));
    assert!(state.file_conflict.is_none());
    for name in names {
        assert_eq!(fs::read(source.join(name)).unwrap(), b"new");
        assert_eq!(fs::read(destination.join(name)).unwrap(), b"old");
    }
    assert!(!destination.join("source.txt").exists());

    let effects = update(&mut state, Action::MoveToOther);
    assert!(!effects.iter().any(is_transfer_effect));
    let conflict = state.file_conflict.as_ref().unwrap().current().unwrap();
    let skipped = conflict.source.clone();
    let effects = update(&mut state, Action::SkipFileConflict);
    assert!(!effects.iter().any(is_transfer_effect));
    update(&mut state, Action::ToggleFileConflictApplyToAll);
    let effects = update(&mut state, Action::OverwriteFileConflict);
    assert!(state.file_conflict.is_none());
    execute_transfer(effects);

    for name in names {
        if source.join(name) == skipped {
            assert_eq!(fs::read(source.join(name)).unwrap(), b"new");
            assert_eq!(fs::read(destination.join(name)).unwrap(), b"old");
        } else {
            assert!(!source.join(name).exists());
            assert_eq!(fs::read(destination.join(name)).unwrap(), b"new");
        }
    }
    assert!(!source.join("source.txt").exists());
    assert_eq!(fs::read(destination.join("source.txt")).unwrap(), b"source");
    assert_eq!(
        fs::read(destination.join("destination.txt")).unwrap(),
        b"destination"
    );
}

fn transfer_folder_state(left: &Path, right: &Path) -> AppState {
    let mut state = state();
    let source_panel = state.workspace.panel_mut(PanelId::Left);
    source_panel.directory = left.to_path_buf();
    source_panel.entries = vec![DirectoryEntry {
        path: left.join("folder"),
        name: "folder".into(),
        is_directory: true,
        is_parent: false,
        is_hidden: false,
        ..Default::default()
    }];
    state.workspace.panel_mut(PanelId::Right).directory = right.to_path_buf();
    state
}

fn is_transfer_effect(effect: &Effect) -> bool {
    matches!(effect, Effect::PerformFileOperationBatch(_))
}

fn execute_transfer(effects: Vec<Effect>) {
    let request = effects
        .into_iter()
        .find_map(|effect| match effect {
            Effect::PerformFileOperationBatch(request) => Some(request),
            _ => None,
        })
        .expect("file operation batch expected");
    let outcome = crate::filesystem::execute_batch_with_progress(
        &request,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    assert_eq!(
        outcome.status,
        OperationStatus::Success,
        "{}",
        outcome.message
    );
    assert!(outcome.filesystem_changed);
}

#[test]
fn changed_operation_refreshes_both_panels_and_partial_is_visible() {
    let mut state = state();
    let Effect::PerformFileOperationBatch(request) =
        update(&mut state, Action::CopyToOther).pop().unwrap()
    else {
        panic!("operation expected")
    };

    let effects = update(
        &mut state,
        Action::FileOperationBatchCompleted {
            request,
            outcome: FileOperationOutcome::changed_failure("data copied, source remained"),
        },
    );
    assert!(matches!(effects.as_slice(), [Effect::RefreshPanels { .. }]));
    assert!(state.notification.as_ref().is_some_and(|notification| {
        notification.level == crate::app::NotificationLevel::Error
            && notification.message.contains("source remained")
    }));
}

#[test]
fn completed_operation_remains_successful_when_refresh_fails_and_preview_resynchronizes() {
    let mut state = state();
    state.workspace.preview_visible = true;
    let requests = refresh_requests(&state, None, None);
    let left_snapshot = DirectorySnapshot {
        directory: PathBuf::from("."),
        entries: vec![DirectoryEntry {
            path: PathBuf::from("renamed.png"),
            name: "renamed.png".into(),
            is_directory: false,
            is_parent: false,
            is_hidden: false,
            ..Default::default()
        }],
        selected: 0,
    };
    let outcome = FileOperationOutcome::success("Rename completed");
    let results = [
        PanelRefreshResult {
            request: requests[0].clone(),
            result: Ok(left_snapshot),
        },
        PanelRefreshResult {
            request: requests[1].clone(),
            result: Err("permission denied".into()),
        },
    ];

    let effects = update(
        &mut state,
        Action::PanelsRefreshed {
            results,
            context: RefreshContext::Operation {
                kind: FileOperationKind::Rename,
                outcome,
            },
        },
    );

    assert!(state.notification.as_ref().is_some_and(|notification| {
        notification.message.contains("Rename completed")
            && notification.message.contains("filesystem changed")
            && notification.message.contains("right panel")
    }));
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::PreparePreviewMedia { path, .. } if path == &PathBuf::from("renamed.png")
    )));
}

#[test]
fn destructive_operation_cleans_preview_before_filesystem_effect() {
    let mut state = state();
    state.workspace.preview_visible = true;
    state.preview.playback = PlaybackState::Playing;

    let effects = update(&mut state, Action::MoveToOther);
    assert!(matches!(effects.first(), Some(Effect::StopPreviewPlayback)));
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::ClearMediaSurface))
    );
    assert!(matches!(
        effects.last(),
        Some(Effect::PerformFileOperationBatch(_))
    ));
}
