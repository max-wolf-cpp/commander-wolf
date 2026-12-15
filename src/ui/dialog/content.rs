use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use crate::app::AppState;
use crate::dialogs::DialogKind;
use crate::directory_edit::DirectoryEditChange;
use crate::file_operations::{FileOperationBatchRequest, FileOperationKind};
use crate::theme::Theme;

pub(super) struct DialogContent {
    pub title: &'static str,
    pub body: Vec<Line<'static>>,
    pub actions: Vec<Line<'static>>,
    pub kind: DialogKind,
}

pub(super) fn build(state: &AppState, theme: &Theme, inner: Option<Rect>) -> DialogContent {
    let colors = theme.dialog_colors(state.dialog_kind);
    let shortcut = theme.dialog_shortcut_color(state.dialog_kind, colors.accent);
    let key = |text: &'static str| {
        if inner.is_none() {
            Span::raw(format!("[{text}]"))
        } else {
            dialog_key(text, shortcut)
        }
    };

    if let Some(conflict_state) = &state.file_conflict
        && let Some(conflict) = conflict_state.current()
    {
        return super::conflict::build(
            conflict_state,
            conflict,
            state.dialog_kind,
            colors,
            inner,
            &key,
        );
    }

    if state.directory_edit.awaiting_confirmation {
        return directory_edit_content(state, theme, &key);
    }

    if let Some(request) = state
        .confirmation
        .as_ref()
        .filter(|request| request.is_delete_confirmation())
    {
        return delete_content(state, request, inner, &key);
    }

    DialogContent {
        title: "Confirmation",
        body: vec![Line::from(" Confirm operation?"), Line::from("")],
        actions: vec![Line::from(vec![
            Span::raw(" "),
            key("Y"),
            Span::raw("es   "),
            key("N"),
            Span::raw("o   "),
            key("C"),
            Span::raw("ancel"),
        ])],
        kind: state.dialog_kind,
    }
}

fn directory_edit_content(
    state: &AppState,
    theme: &Theme,
    key: &impl Fn(&'static str) -> Span<'static>,
) -> DialogContent {
    let mut body = state
        .directory_edit
        .changes()
        .into_iter()
        .map(|change| directory_change_line(change, theme, state.dialog_kind))
        .collect::<Vec<_>>();
    body.push(Line::from(""));
    let actions = vec![Line::from(vec![
        Span::raw(" "),
        key("Y"),
        Span::raw("es   "),
        key("N"),
        Span::raw("o   "),
        key("C"),
        Span::raw("ancel"),
    ])];

    DialogContent {
        title: "Confirmation",
        body,
        actions,
        kind: state.dialog_kind,
    }
}

fn delete_content(
    state: &AppState,
    request: &FileOperationBatchRequest,
    inner: Option<Rect>,
    key: &impl Fn(&'static str) -> Span<'static>,
) -> DialogContent {
    let trash = request.kind() == Some(FileOperationKind::Trash);
    let source = match request.operations.as_slice() {
        [operation] => operation.source(),
        _ => None,
    };
    let target = match source {
        Some(path) => delete_target_noun(state, request.source_panel, path).to_owned(),
        None => format!("{} selected entries", request.operations.len()),
    };
    let mut body = vec![Line::from(if trash {
        format!(" Move {target} to Trash?")
    } else {
        format!(" Delete {target} permanently?")
    })];
    if let Some(path) = source {
        body.push(target_line(path, inner.map(|area| area.width)));
    }
    if !trash {
        body.push(Line::from(" This action cannot be undone."));
    }
    body.push(Line::from(""));

    DialogContent {
        title: if trash {
            "Move to Trash"
        } else {
            "Permanent deletion"
        },
        body,
        actions: removal_actions(key, if trash { ("T", "rash") } else { ("D", "elete") }),
        kind: state.dialog_kind,
    }
}

fn target_line(path: &std::path::Path, width: Option<u16>) -> Line<'static> {
    let text = path.to_string_lossy();
    let shown = if let Some(width) = width
        && usize::from(width) <= Line::raw(text.as_ref()).width()
    {
        let tail = crate::ui::chrome::visible_tail(&text, usize::from(width.saturating_sub(2)));
        format!(" …{tail}")
    } else {
        format!(" {text}")
    };
    Line::from(Span::styled(
        shown,
        Style::default().add_modifier(Modifier::BOLD),
    ))
}

fn removal_actions(
    key: &impl Fn(&'static str) -> Span<'static>,
    (shortcut, label): (&'static str, &'static str),
) -> Vec<Line<'static>> {
    vec![Line::from(vec![
        Span::raw(" "),
        key(shortcut),
        Span::raw(label),
        Span::raw("   "),
        key("C"),
        Span::raw("ancel"),
    ])]
}

pub(super) fn trash_failure(
    theme: &Theme,
    path: &std::path::Path,
    reason: &str,
    width: u16,
) -> DialogContent {
    let kind = DialogKind::Error;
    let shortcut = theme.dialog_shortcut_color(kind, theme.dialog_colors(kind).accent);
    DialogContent {
        title: "Trash unavailable",
        body: vec![
            Line::from(" Cannot move this item to Trash."),
            target_line(path, Some(width)),
            Line::from(format!(" {reason}")),
            Line::from(" Delete this item permanently? This action cannot be undone."),
            Line::from(""),
        ],
        actions: removal_actions(
            &|text| dialog_key(text, shortcut),
            ("D", "elete permanently"),
        ),
        kind,
    }
}

fn delete_target_noun(
    state: &AppState,
    panel: crate::workspace::PanelId,
    source: &std::path::Path,
) -> &'static str {
    state
        .workspace
        .panel(panel)
        .entries
        .iter()
        .find(|entry| entry.path == source)
        .map_or("entry", |entry| {
            if entry.is_directory {
                "directory"
            } else {
                "file"
            }
        })
}

fn directory_change_line(
    change: DirectoryEditChange,
    theme: &Theme,
    kind: DialogKind,
) -> Line<'static> {
    let (operation, color, description) = match change {
        DirectoryEditChange::Create { name } => ("CREATE", theme.directory_edit_create, name),
        DirectoryEditChange::Rename {
            source,
            destination,
        } => (
            "RENAME",
            theme.directory_edit_rename,
            format!("{source} → {destination}"),
        ),
        DirectoryEditChange::Trash { name } => ("TRASH", theme.dialog_warning, name),
        DirectoryEditChange::Delete { name } => ("DELETE", theme.directory_edit_delete, name),
    };

    Line::from(vec![
        Span::raw(" "),
        Span::styled(
            operation,
            Style::default()
                .fg(theme.dialog_text_color(kind).unwrap_or(color))
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(format!(" {description}")),
    ])
}

fn dialog_key(text: &'static str, accent: ratatui::style::Color) -> Span<'static> {
    Span::styled(
        text,
        Style::default().fg(accent).add_modifier(Modifier::BOLD),
    )
}
