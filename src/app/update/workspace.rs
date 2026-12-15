use super::playback::stop_video;
use super::preview::prepare_selected;
use crate::app::{Action, AppMode, AppState, Effect, Notification};
use crate::file_operations::normalize_from;
use crate::workspace::{PanelId, PanelSort};

pub(super) fn update(state: &mut AppState, action: Action) -> Vec<Effect> {
    match action {
        Action::Initialize => [PanelId::Left, PanelId::Right]
            .into_iter()
            .map(|panel| Effect::LoadDirectory {
                panel,
                path: state.initial_path.clone(),
                preferred: None,
            })
            .collect(),
        Action::DirectoryLoaded {
            panel,
            directory,
            entries,
            selected,
        } => {
            state.search.clear_visuals_for(panel);
            let scroll_offset = state.workspace.scroll_offset;
            state.workspace.panel_mut(panel).replace_directory(
                directory,
                entries,
                selected,
                scroll_offset,
            );

            if panel == state.workspace.active_panel {
                prepare_selected(state)
            } else {
                Vec::new()
            }
        }
        Action::DirectoryLoadFailed { panel: _, message } => {
            state.notification = Some(Notification::error(message));
            Vec::new()
        }
        Action::ToggleActivePanel => {
            let mut effects = stop_video(state);
            effects.push(Effect::ClearMediaSurface);

            state.workspace.active_panel = state.workspace.active_panel.other();

            effects.extend(prepare_selected(state));
            effects
        }
        Action::OpenParent => open_ancestor(state, 1),
        Action::OpenAncestor { levels } => open_ancestor(state, levels),
        Action::OpenRoot => open_ancestor(state, usize::MAX),
        Action::SyncPanels => {
            let other = state.workspace.active_panel.other();
            let directory = &state.workspace.active().directory;
            if state.workspace.panel(other).directory == *directory {
                return Vec::new();
            }

            vec![Effect::LoadDirectory {
                panel: other,
                path: directory.clone(),
                preferred: None,
            }]
        }
        Action::OpenSelected => {
            let selected = state.workspace.active().selected_entry().cloned();
            selected
                .filter(|entry| entry.is_directory)
                .map_or_else(Vec::new, |entry| open_selected_directory(state, entry))
        }
        Action::ChangeDirectory(path) => {
            let panel = state.workspace.active_panel;
            let path = normalize_from(
                &state.workspace.active().directory,
                std::path::Path::new(&path),
            );
            vec![Effect::LoadDirectory {
                panel,
                path,
                preferred: None,
            }]
        }
        Action::SetPanelSort(sort) => set_panel_sort(state, sort),
        Action::ReversePanelSort => {
            let sort = state.workspace.active().sort.reversed();
            set_panel_sort(state, sort)
        }
        Action::ToggleHidden => {
            let mut effects = stop_video(state);

            state.workspace.show_hidden = !state.workspace.show_hidden;
            let show = state.workspace.show_hidden;
            let scroll_offset = state.workspace.scroll_offset;
            for panel in &mut state.workspace.panels {
                panel.set_show_hidden(show, scroll_offset);
            }

            state.search.clear_visuals_for(PanelId::Left);
            state.search.clear_visuals_for(PanelId::Right);
            state.visual_selection.clear();
            state.mode = AppMode::Normal;
            state.pending_keys.clear();

            effects.extend(prepare_selected(state));
            effects
        }
        _ => unreachable!("dispatcher routed an unsupported action to workspace"),
    }
}

fn open_ancestor(state: &mut AppState, levels: usize) -> Vec<Effect> {
    let mut target = state.workspace.active().directory.as_path();
    let mut child = None;

    // Walk path components only. The last step identifies the row to focus.
    for parent in target.ancestors().skip(1).take(levels) {
        if parent.as_os_str().is_empty() {
            break;
        }

        child = Some(target);
        target = parent;
    }

    let Some(child) = child else {
        return Vec::new();
    };

    let load = Effect::LoadDirectory {
        panel: state.workspace.active_panel,
        path: target.to_path_buf(),
        preferred: Some(child.to_path_buf()),
    };
    let mut effects = stop_video(state);
    effects.push(load);
    effects
}

fn set_panel_sort(state: &mut AppState, sort: PanelSort) -> Vec<Effect> {
    let panel_id = state.workspace.active_panel;
    let scroll_offset = state.workspace.scroll_offset;
    let panel = state.workspace.active_mut();
    if panel.sort == sort {
        return Vec::new();
    }

    // A contiguous visual range may become disjoint after sorting.
    if let Some(range) = state.visual_selection.range(panel_id, panel.selected) {
        panel.marked.extend(
            panel
                .entries
                .iter()
                .enumerate()
                .filter(|(index, entry)| range.contains(index) && !entry.is_parent)
                .map(|(_, entry)| entry.path.clone()),
        );
        state.visual_selection.clear();
        state.mode = AppMode::Normal;
        state.pending_keys.clear();
    }
    panel.set_sort(sort, scroll_offset);
    state.search.clear_visuals_for(panel_id);
    Vec::new()
}

pub(super) fn open_selected_directory(
    state: &mut AppState,
    entry: crate::workspace::DirectoryEntry,
) -> Vec<Effect> {
    let panel = state.workspace.active_panel;
    let current = state.workspace.active().directory.clone();

    let mut effects = stop_video(state);
    effects.push(Effect::LoadDirectory {
        panel,
        path: entry.path,
        preferred: entry.is_parent.then_some(current),
    });
    effects
}
