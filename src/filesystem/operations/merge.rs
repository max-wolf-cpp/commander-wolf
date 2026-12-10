use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use crate::file_operations::progress::OperationObserver;
use crate::file_operations::{
    DirectoryTransfer, FileOperation, FileOperationOutcome, OperationStatus,
};
use crate::filesystem::is_real_directory;

use super::execute_planned_operation;

pub(crate) fn plan_directory_merge(
    operation: &FileOperation,
) -> Result<Option<FileOperation>, String> {
    let (source, destination, transfer) = match operation {
        FileOperation::Copy {
            source,
            destination,
            ..
        } => (source, destination, DirectoryTransfer::Copy),
        FileOperation::Move {
            source,
            destination,
            ..
        } => (source, destination, DirectoryTransfer::Move),
        _ => return Ok(None),
    };

    if !is_merge_pair(source, destination)? {
        return Ok(None);
    }

    validate_merge_paths(source, destination)?;
    plan_merge(source, destination, transfer).map(Some)
}

fn plan_merge(
    source: &Path,
    destination: &Path,
    transfer: DirectoryTransfer,
) -> Result<FileOperation, String> {
    let mut entries = fs::read_dir(source)
        .and_then(|entries| {
            entries
                .map(|entry| entry.map(|entry| entry.file_name()))
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|error| {
            format!(
                "Unable to enumerate directory '{}': {error}",
                source.display()
            )
        })?;
    entries.sort_unstable();

    let mut operations = Vec::with_capacity(entries.len());
    for name in entries {
        let source = source.join(&name);
        let destination = destination.join(&name);
        let operation = if is_merge_pair(&source, &destination)? {
            plan_merge(&source, &destination, transfer)?
        } else {
            match transfer {
                DirectoryTransfer::Copy => FileOperation::Copy {
                    source,
                    destination,
                    overwrite: false,
                },
                DirectoryTransfer::Move => FileOperation::Move {
                    source,
                    destination,
                    overwrite: false,
                },
            }
        };
        operations.push(operation);
    }

    Ok(FileOperation::MergeDirectory {
        source: source.to_path_buf(),
        destination: destination.to_path_buf(),
        transfer,
        entries: operations,
    })
}

pub(super) fn merge_directory_observed(
    source: &Path,
    destination: &Path,
    transfer: DirectoryTransfer,
    entries: &[FileOperation],
    protected_directory: &Path,
    observer: &mut dyn OperationObserver,
) -> FileOperationOutcome {
    let mut changed = false;
    for entry in entries {
        let outcome = execute_planned_operation(entry, protected_directory, observer);
        changed |= outcome.filesystem_changed;
        if outcome.status != OperationStatus::Success {
            return merge_failure(outcome.message, changed);
        }
    }

    if transfer == DirectoryTransfer::Move {
        observer.phase("Removing source");
        if let Err(error) = observer.check_cancelled() {
            return merge_failure(error, changed);
        }

        // A skipped or newly created entry must stay in the original directory.
        match fs::remove_dir(source) {
            Ok(()) => changed = true,
            Err(error) if error.kind() == ErrorKind::DirectoryNotEmpty => {}
            Err(error) => {
                return merge_failure(
                    format!(
                        "Unable to remove source directory '{}': {error}",
                        source.display()
                    ),
                    changed,
                );
            }
        }
    }

    FileOperationOutcome {
        status: OperationStatus::Success,
        filesystem_changed: changed,
        message: if changed {
            format!(
                "Merged '{}' into '{}'",
                source.display(),
                destination.display()
            )
        } else {
            format!("No entries transferred from '{}'", source.display())
        },
    }
}

pub(super) fn is_merge_pair(source: &Path, destination: &Path) -> Result<bool, String> {
    Ok(is_directory_at(destination)? && is_directory_at(source)?)
}

fn is_directory_at(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(is_real_directory(&metadata)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(format!("Unable to inspect '{}': {error}", path.display())),
    }
}

pub(super) fn validate_merge_paths(source: &Path, destination: &Path) -> Result<(), String> {
    let canonicalize = |path: &Path| {
        fs::canonicalize(path)
            .map_err(|error| format!("Unable to resolve '{}': {error}", path.display()))
    };
    let from = canonicalize(source)?;
    let to = canonicalize(destination)?;
    if from.starts_with(&to) || to.starts_with(&from) {
        return Err(format!(
            "Cannot merge overlapping directories '{}' and '{}'",
            source.display(),
            destination.display()
        ));
    }

    Ok(())
}

fn merge_failure(message: String, changed: bool) -> FileOperationOutcome {
    if changed {
        FileOperationOutcome::changed_failure(message)
    } else {
        FileOperationOutcome::failure(message)
    }
}
