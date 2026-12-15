use std::fs;
use std::io;
use std::path::Path;

use crate::file_operations::{FileOperation, FileOperationKind};
use crate::filesystem::is_real_directory;

use super::merge::{is_merge_pair, validate_merge_paths};

pub(super) fn validate_operation(
    operation: &FileOperation,
    protected_directory: &Path,
) -> Result<(), String> {
    if let Some(source) = operation.source() {
        let metadata = fs::symlink_metadata(source)
            .map_err(|error| format!("Unable to inspect source '{}': {error}", source.display()))?;
        if is_real_directory(&metadata) {
            validate_directory(operation, source, protected_directory)?;
        }
    }

    if let FileOperation::MergeDirectory {
        source,
        destination,
        ..
    } = operation
    {
        if !is_merge_pair(source, destination)? {
            return Err(format!(
                "Cannot merge '{}' into '{}': the source or destination is no longer a directory",
                source.display(),
                destination.display()
            ));
        }

        return validate_merge_paths(source, destination);
    }

    if let Some(destination) = destination(operation) {
        match fs::symlink_metadata(destination) {
            Ok(_) if !operation.overwrites() => {
                return Err(format!(
                    "Destination already exists: '{}'",
                    destination.display()
                ));
            }
            Ok(metadata) if is_real_directory(&metadata) => {
                return Err(format!(
                    "Cannot replace directory '{}'",
                    destination.display()
                ));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!(
                    "Unable to inspect destination '{}': {error}",
                    destination.display()
                ));
            }
        }
    }

    Ok(())
}

pub(super) fn destination(operation: &FileOperation) -> Option<&Path> {
    match operation {
        FileOperation::Copy { destination, .. }
        | FileOperation::Move { destination, .. }
        | FileOperation::MergeDirectory { destination, .. }
        | FileOperation::Rename { destination, .. }
        | FileOperation::CreateDirectory { destination }
        | FileOperation::CreateFile { destination }
        | FileOperation::CreateArchive { destination, .. }
        | FileOperation::ExtractArchive { destination, .. } => Some(destination),
        FileOperation::Trash { .. } | FileOperation::Delete { .. } => None,
    }
}

fn validate_directory(
    operation: &FileOperation,
    source: &Path,
    protected_directory: &Path,
) -> Result<(), String> {
    let source = fs::canonicalize(source)
        .map_err(|error| format!("Unable to resolve source '{}': {error}", source.display()))?;
    let protected = fs::canonicalize(protected_directory).map_err(|error| {
        format!(
            "Unable to resolve protected panel directory '{}': {error}",
            protected_directory.display()
        )
    })?;

    if matches!(
        operation.kind(),
        FileOperationKind::Move
            | FileOperationKind::Trash
            | FileOperationKind::Delete
            | FileOperationKind::Rename
    ) && protected.starts_with(&source)
    {
        return Err(format!(
            "Cannot {:?} directory '{}' because the other panel is open inside it",
            operation.kind(),
            source.display()
        ));
    }

    let Some(destination) = operation.conflict_destination() else {
        return Ok(());
    };

    let parent = destination
        .parent()
        .ok_or_else(|| format!("Destination '{}' has no parent", destination.display()))?;
    let parent = fs::canonicalize(parent).map_err(|error| {
        format!(
            "Unable to resolve destination parent '{}': {error}",
            parent.display()
        )
    })?;
    if parent.starts_with(&source) {
        return Err(format!(
            "Cannot {:?} directory '{}' into its own subdirectory '{}'",
            operation.kind(),
            source.display(),
            destination.display()
        ));
    }

    Ok(())
}
