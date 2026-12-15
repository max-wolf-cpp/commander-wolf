use super::*;

#[test]
fn directory_edit_exit_has_save_discard_and_cancel_paths() {
    let mut edit_state = state();
    update(&mut edit_state, Action::EditBegin);
    assert_eq!(edit_state.mode, AppMode::Insert);
    assert!(edit_state.directory_edit.active);

    edit_state.directory_edit.lines[0].text = "renamed.png".into();
    update(&mut edit_state, Action::EditRequestExit);
    assert_eq!(edit_state.mode, AppMode::Confirm);
    assert_eq!(edit_state.dialog_kind, DialogKind::Info);

    update(&mut edit_state, Action::CancelConfirmation);
    assert_eq!(edit_state.mode, AppMode::Insert);
    assert_eq!(edit_state.directory_edit.lines[0].text, "renamed.png");

    update(&mut edit_state, Action::EditRequestExit);
    let effects = update(&mut edit_state, Action::AcceptConfirmation);
    assert!(
        matches!(effects.as_slice(), [Effect::ApplyDirectoryEdit(request)] if matches!(request.operations.as_slice(), [FileOperation::Rename { .. }]))
    );

    let mut state = state();
    update(&mut state, Action::EditBegin);
    state.directory_edit.lines[0].text = "discarded.png".into();
    update(&mut state, Action::EditRequestExit);
    update(&mut state, Action::RejectConfirmation);
    assert_eq!(state.mode, AppMode::Normal);
    assert!(!state.directory_edit.active);
}

#[test]
fn cleared_lines_keep_the_editor_review_and_follow_the_file_removal_setting() {
    for trash in [true, false] {
        let mut state = state();
        state.delete_options.delete_to_trash = trash;
        state.delete_options.confirm_delete = false;
        state.delete_options.confirm_trash = false;
        update(&mut state, Action::EditBegin);
        state.directory_edit.lines[0].text.clear();
        assert!(update(&mut state, Action::EditRequestExit).is_empty());
        assert!(state.directory_edit.awaiting_confirmation);
        let effects = update(&mut state, Action::AcceptConfirmation);
        let [Effect::ApplyDirectoryEdit(request)] = effects.as_slice() else {
            panic!("expected an editor save");
        };
        let expected = if trash {
            FileOperationKind::Trash
        } else {
            FileOperationKind::Delete
        };
        assert_eq!(request.operations.len(), 1);
        assert_eq!(request.operations[0].kind(), expected);
    }
}

#[test]
fn unchanged_directory_edit_exits_without_confirmation() {
    let mut state = state();
    update(&mut state, Action::EditBegin);

    update(&mut state, Action::EditRequestExit);

    assert_eq!(state.mode, AppMode::Normal);
    assert!(!state.directory_edit.active);
    assert!(!state.directory_edit.awaiting_confirmation);
    assert!(state.confirmation.is_none());
}

#[test]
fn command_line_edit_confirmation_clears_previous_notifications() {
    let mut state = state();
    state.dialog_options.display = crate::dialogs::DialogDisplay::CommandLine;
    update(&mut state, Action::EditBegin);
    update(&mut state, Action::EditInsertCharacter('x'));
    state.notification = Some(Notification::info("Previous message"));
    update(&mut state, Action::EditRequestExit);
    assert_eq!(state.mode, AppMode::Confirm);
    assert!(state.notification.is_none());
}
