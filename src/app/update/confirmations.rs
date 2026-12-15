use super::directory_edit::{
    cancel_directory_edit_exit, discard_directory_edit, save_directory_edit,
};
use super::file_operations::begin_batch_operation;
use super::file_requests::targets_for_operation;
use super::preview::prepare_selected;
use super::refresh::refresh_requests;
use crate::app::{Action, AppMode, AppState, Effect, Notification};
use crate::dialogs::{DialogKind, FileConflict};
use crate::file_operations::{FileOperation, FileOperationBatchRequest, FileOperationKind};
use std::fs;

pub(super) fn update(state: &mut AppState, action: Action) -> Vec<Effect> {
    match action {
        Action::RequestDelete => request_delete(state, state.delete_options.delete_to_trash),
        Action::RequestTrash => request_delete(state, true),
        Action::RequestPermanentDelete => request_delete(state, false),
        Action::ConfirmTrash => confirm_removal(state, FileOperationKind::Trash),
        Action::ConfirmDelete => confirm_removal(state, FileOperationKind::Delete),
        Action::AcceptConfirmation => {
            if state.directory_edit.active && state.directory_edit.awaiting_confirmation {
                return save_directory_edit(state);
            }

            if state.file_conflict.is_some() {
                return resolve_file_conflict(state, true);
            }

            Vec::new()
        }
        Action::RejectConfirmation => {
            if state.directory_edit.active && state.directory_edit.awaiting_confirmation {
                discard_directory_edit(state)
            } else if state.file_conflict.is_some() {
                resolve_file_conflict(state, false)
            } else {
                cancel_delete(state)
            }
        }
        Action::OverwriteFileConflict => resolve_file_conflict(state, true),
        Action::SkipFileConflict => resolve_file_conflict(state, false),
        Action::ToggleFileConflictApplyToAll => {
            if let Some(conflict) = &mut state.file_conflict {
                conflict.toggle_apply_to_all();
            }
            Vec::new()
        }
        Action::CancelConfirmation => {
            if state.directory_edit.active && state.directory_edit.awaiting_confirmation {
                return cancel_directory_edit_exit(state);
            }

            if state.file_conflict.is_some() {
                return cancel_file_conflict(state);
            }

            cancel_delete(state)
        }
        _ => unreachable!("dispatcher routed an unsupported action to confirmations"),
    }
}

fn confirm_removal(state: &mut AppState, kind: FileOperationKind) -> Vec<Effect> {
    let Some(request) = state
        .confirmation
        .take_if(|request| request.kind() == Some(kind) && request.is_delete_confirmation())
    else {
        return Vec::new();
    };

    begin_batch_operation(state, request)
}

fn request_delete(state: &mut AppState, trash: bool) -> Vec<Effect> {
    let (kind, confirm) = if trash {
        (FileOperationKind::Trash, state.delete_options.confirm_trash)
    } else {
        (
            FileOperationKind::Delete,
            state.delete_options.confirm_delete,
        )
    };
    let targets = match targets_for_operation(state, kind) {
        Ok(targets) => targets,
        Err(error) => {
            state.notification = Some(Notification::error(error));
            return Vec::new();
        }
    };

    let active = state.workspace.active_panel;
    let other = active.other();
    let request = FileOperationBatchRequest {
        operations: targets
            .into_iter()
            .map(|entry| {
                if trash {
                    FileOperation::Trash { source: entry.path }
                } else {
                    FileOperation::Delete { source: entry.path }
                }
            })
            .collect(),
        source_panel: active,
        protected_directory: state.workspace.panel(other).directory.clone(),
        refresh: refresh_requests(state, None, None),
    };

    if !confirm {
        return begin_batch_operation(state, request);
    }

    state.mode = AppMode::Confirm;
    state.dialog_kind = if trash {
        DialogKind::Warning
    } else {
        DialogKind::Error
    };
    state.confirmation = Some(request);
    state.pending_keys.clear();
    if state.dialog_options.display == crate::dialogs::DialogDisplay::CommandLine {
        state.notification = None;
    }
    Vec::new()
}

pub(super) fn collect_file_conflicts(
    request: &mut FileOperationBatchRequest,
) -> Result<Vec<FileConflict>, String> {
    let mut conflicts = Vec::new();
    for operation in &mut request.operations {
        if let Some(merge) = crate::filesystem::plan_directory_merge(operation)? {
            *operation = merge;
        }

        collect_operation_conflicts(operation, &mut conflicts)?;
    }

    Ok(conflicts)
}

fn collect_operation_conflicts(
    operation: &FileOperation,
    conflicts: &mut Vec<FileConflict>,
) -> Result<(), String> {
    if let FileOperation::MergeDirectory { entries, .. } = operation {
        return entries
            .iter()
            .try_for_each(|entry| collect_operation_conflicts(entry, conflicts));
    }

    if operation.overwrites() {
        return Ok(());
    }

    let (Some(source), Some(destination)) = (operation.source(), operation.conflict_destination())
    else {
        return Ok(());
    };

    match fs::symlink_metadata(destination) {
        Ok(_) => conflicts.push(FileConflict {
            source: source.to_path_buf(),
            destination: destination.to_path_buf(),
            new_metadata: crate::filesystem::metadata::load(source)?,
            existing_metadata: crate::filesystem::metadata::load(destination)?,
        }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(format!(
                "Unable to inspect {:?} destination '{}': {error}",
                operation.kind(),
                destination.display()
            ));
        }
    }

    Ok(())
}

fn resolve_file_conflict(state: &mut AppState, overwrite: bool) -> Vec<Effect> {
    let Some(mut conflict) = state.file_conflict.take() else {
        return Vec::new();
    };

    let operation = conflict.request.kind();
    if !conflict.resolve_current(overwrite) {
        state.file_conflict = Some(conflict);
        return Vec::new();
    }

    let request = conflict.into_resolved_request();
    if request.operations.is_empty() {
        state
            .workspace
            .panel_mut(request.source_panel)
            .clear_marks();
        state.visual_selection.clear();
        state.mode = AppMode::Normal;
        state.pending_keys.clear();
        state.notification = Some(Notification::info(format!(
            "{} skipped",
            conflict_operation_name(operation)
        )));
        return prepare_selected(state);
    }

    begin_batch_operation(state, request)
}

fn cancel_file_conflict(state: &mut AppState) -> Vec<Effect> {
    let operation = state
        .file_conflict
        .as_ref()
        .and_then(|conflict| conflict.request.kind());
    state.file_conflict = None;
    state.mode = if state.visual_selection.panel.is_some() {
        AppMode::Visual
    } else {
        AppMode::Normal
    };
    state.pending_keys.clear();
    state.notification = Some(Notification::info(format!(
        "{} cancelled",
        conflict_operation_name(operation)
    )));

    prepare_selected(state)
}

fn conflict_operation_name(kind: Option<FileOperationKind>) -> &'static str {
    match kind {
        Some(FileOperationKind::Move) => "Move",
        _ => "Copy",
    }
}

fn cancel_delete(state: &mut AppState) -> Vec<Effect> {
    state.mode = if state.visual_selection.panel.is_some() {
        AppMode::Visual
    } else {
        AppMode::Normal
    };
    let trash = state.confirmation.take().and_then(|request| request.kind())
        == Some(FileOperationKind::Trash);
    state.notification = Some(Notification::info(if trash {
        "Move to Trash cancelled"
    } else {
        "Delete cancelled"
    }));
    Vec::new()
}
