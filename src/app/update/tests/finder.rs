use super::*;

fn start_finder(state: &mut AppState) -> u64 {
    update(state, Action::FinderOpen);
    state.finder.pattern = "*".into();
    update(state, Action::FinderSubmit);
    state.finder.generation
}

fn files(generation: u64, paths: &[&str]) -> Action {
    Action::FinderResultsAdded {
        generation,
        results: paths
            .iter()
            .map(|&path| FinderResult {
                absolute_path: path.into(),
                relative_path: path.into(),
                kind: FinderEntryKind::File,
                is_hidden: false,
            })
            .collect(),
    }
}

#[test]
fn finder_streams_current_generation_sorts_navigates_and_reveals() {
    let mut state = state();
    state.workspace.preview_visible = true;
    let right_before = state.workspace.panel(PanelId::Right).clone();

    let effects = update(&mut state, Action::FinderOpen);
    assert_eq!(state.finder.mode, FinderMode::Insert);
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::ClearMediaSurface))
    );

    for character in "*.png".chars() {
        update(&mut state, Action::FinderPushCharacter(character));
    }
    let effects = update(&mut state, Action::FinderSubmit);
    assert!(matches!(
        effects.as_slice(),
        [
            Effect::ClearMediaSurface,
            Effect::CancelDocumentPreview,
            Effect::StartFinderSearch(_)
        ]
    ));
    assert_eq!(state.finder.mode, FinderMode::Searching);

    let generation = state.finder.generation;
    update(&mut state, files(generation + 1, &["stale.png"]));
    assert!(state.finder.results.is_empty());

    let preview_effects = update(&mut state, files(generation, &["z.png"]));
    assert!(preview_effects.iter().any(|effect| matches!(
        effect,
        Effect::PreparePreviewMedia { path, .. } if path == &PathBuf::from("z.png")
    )));
    assert_eq!(state.preview.path, Some(PathBuf::from("z.png")));

    let later_effects = update(&mut state, files(generation, &["a.png"]));
    assert!(later_effects.is_empty());
    assert_eq!(state.finder.mode, FinderMode::Searching);
    assert_eq!(state.preview.path, Some(PathBuf::from("z.png")));

    update(
        &mut state,
        Action::FinderCompleted {
            generation,
            skipped: 2,
            truncated: false,
            cancelled: false,
        },
    );
    assert_eq!(state.finder.mode, FinderMode::Normal);
    assert_eq!(state.finder.results[0].relative_path, "a.png");
    assert_eq!(state.finder.selected, 1);
    assert_eq!(state.preview.path, Some(PathBuf::from("z.png")));
    let preview_effects = update(
        &mut state,
        Action::FinderSelect {
            motion: SelectionMotion::First,
            count: None,
        },
    );
    assert!(preview_effects.iter().any(|effect| matches!(
        effect,
        Effect::PreparePreviewMedia { path, .. } if path == &PathBuf::from("a.png")
    )));
    update(
        &mut state,
        Action::FinderSelect {
            motion: SelectionMotion::Last,
            count: None,
        },
    );
    assert_eq!(state.finder.selected, 1);
    assert!(matches!(
        update(&mut state, Action::FinderOpenSelected).as_slice(),
        [Effect::RevealFinderResult { path, .. }] if path == &PathBuf::from("z.png")
    ));

    let effects = update(
        &mut state,
        Action::FinderRevealLoaded {
            generation,
            panel: PanelId::Left,
            directory: PathBuf::from("found"),
            entries: vec![DirectoryEntry {
                path: PathBuf::from("found/z.png"),
                name: "z.png".into(),
                is_directory: false,
                is_parent: false,
                is_hidden: false,
                size: None,
                modified: None,
            }],
            selected: 0,
        },
    );
    assert_eq!(state.finder.mode, FinderMode::Closed);
    assert_eq!(state.workspace.active().directory, PathBuf::from("found"));
    assert_eq!(state.workspace.panel(PanelId::Right), &right_before);
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::PreparePreviewMedia { path, .. } if path == &PathBuf::from("found/z.png")
    )));
}

#[test]
fn searching_keeps_the_selected_preview_across_batches_and_final_sorting() {
    let mut state = state();
    let generation = start_finder(&mut state);
    let next = Action::FinderSelect {
        motion: SelectionMotion::Next,
        count: None,
    };
    assert!(update(&mut state, next.clone()).is_empty());
    assert!(update(&mut state, Action::FinderOpenSelected).is_empty());
    assert_eq!(state.finder.mode, FinderMode::Searching);

    update(&mut state, files(generation, &["b.png", "z.png"]));
    let effects = update(&mut state, next);
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::PreparePreviewMedia { path, .. } if path == &PathBuf::from("z.png")
    )));
    let preview_generation = state.preview.generation;
    assert!(update(&mut state, files(generation, &["a.png"])).is_empty());
    assert_eq!(state.finder.selected, 1);
    assert_eq!(state.finder.mode, FinderMode::Searching);

    for stop in [
        Action::FinderCancel,
        Action::FinderCompleted {
            generation,
            skipped: 0,
            truncated: false,
            cancelled: false,
        },
    ] {
        let mut stopped = state.clone();
        update(&mut stopped, stop);
        assert_eq!(stopped.finder.mode, FinderMode::Normal);
        assert_eq!(stopped.finder.selected, 2);
        assert_eq!(
            stopped.finder.selected_result().unwrap().relative_path,
            "z.png"
        );
        assert_eq!(stopped.preview.path, Some(PathBuf::from("z.png")));
        assert_eq!(stopped.preview.generation, preview_generation);
    }
}

#[test]
fn enter_stops_the_worker_and_reveals_the_selected_path_before_completion() {
    let mut state = state();
    let generation = start_finder(&mut state);
    update(&mut state, files(generation, &["z.png", "a.png"]));
    update(
        &mut state,
        Action::FinderSelect {
            motion: SelectionMotion::Last,
            count: None,
        },
    );

    assert_eq!(
        update(&mut state, Action::FinderOpenSelected),
        vec![
            Effect::CancelFinderSearch,
            Effect::RevealFinderResult {
                generation,
                panel: PanelId::Left,
                path: "a.png".into(),
            }
        ]
    );
    assert_eq!(state.finder.mode, FinderMode::Normal);
    assert_eq!(state.finder.selected, 0);
    update(&mut state, files(generation, &["late.png"]));
    assert_eq!(state.finder.results.len(), 2);
    update(
        &mut state,
        Action::FinderRevealFailed {
            generation,
            message: "disappeared".into(),
        },
    );
    assert_eq!(state.finder.error.as_deref(), Some("disappeared"));
    assert_eq!(
        state.finder.selected_result().unwrap().relative_path,
        "a.png"
    );
}

#[test]
fn reopening_the_finder_ignores_late_results_and_completion_from_the_previous_scan() {
    let mut state = state();
    let previous = start_finder(&mut state);
    update(&mut state, Action::FinderCancel);
    update(&mut state, Action::FinderCancel);
    let current = start_finder(&mut state);

    update(&mut state, files(previous, &["old.rs"]));
    update(
        &mut state,
        Action::FinderCompleted {
            generation: previous,
            skipped: 0,
            truncated: false,
            cancelled: true,
        },
    );
    update(&mut state, files(current, &["new.rs"]));
    assert_eq!(state.finder.mode, FinderMode::Searching);
    assert_eq!(state.finder.results.len(), 1);
    assert_eq!(
        state.finder.selected_result().unwrap().relative_path,
        "new.rs"
    );
}

#[test]
fn finder_cancel_keeps_streamed_results_and_failed_reveal_stays_open() {
    let mut state = state();
    let generation = start_finder(&mut state);
    update(
        &mut state,
        Action::FinderResultsAdded {
            generation,
            results: vec![FinderResult {
                is_hidden: false,
                absolute_path: PathBuf::from("entry"),
                relative_path: "entry".into(),
                kind: FinderEntryKind::Directory,
            }],
        },
    );

    assert_eq!(
        update(&mut state, Action::FinderCancel),
        vec![Effect::CancelFinderSearch]
    );
    assert_eq!(state.finder.mode, FinderMode::Normal);
    assert_eq!(state.finder.results.len(), 1);

    update(
        &mut state,
        Action::FinderRevealFailed {
            generation,
            message: "disappeared".into(),
        },
    );
    assert!(state.finder.is_open());
    assert_eq!(state.finder.error.as_deref(), Some("disappeared"));
}
