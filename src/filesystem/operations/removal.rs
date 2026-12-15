use std::fs;
use std::io;
use std::path::Path;

use crate::file_operations::progress::OperationObserver;
use crate::file_operations::{FileOperation, FileOperationOutcome};

pub(super) fn trash_path_observed(
    source: &Path,
    protected_directory: &Path,
    observer: &mut dyn OperationObserver,
) -> FileOperationOutcome {
    if !source.is_absolute() || source.file_name().is_none() {
        return FileOperationOutcome::failure("Trash requires an absolute path to an entry");
    }
    let before = match fs::symlink_metadata(source) {
        Ok(metadata) => metadata,
        Err(error) => {
            return FileOperationOutcome::failure(format!(
                "Unable to inspect '{}': {error}",
                source.display()
            ));
        }
    };

    let Err(reason) = crate::filesystem::trash::move_to_trash(source) else {
        observer.finish_file();
        return FileOperationOutcome::success(format!("Moved '{}' to Trash", source.display()));
    };

    // The backend may have moved the item despite returning an error. Also
    // recheck after the user answers, since the prompt can stay open indefinitely.
    let unchanged = || fs::symlink_metadata(source).is_ok_and(|now| same_entry(&before, &now));
    let changed = || {
        FileOperationOutcome::changed_failure(format!(
            "The entry at '{}' changed or disappeared. Check Trash before retrying. {reason}",
            source.display()
        ))
    };
    if !unchanged() {
        return changed();
    }
    if observer.check_cancelled().is_err() || !observer.confirm_permanent_delete(&reason) {
        return FileOperationOutcome::failure(format!(
            "Unable to move '{}' to Trash: {reason}",
            source.display()
        ));
    }
    if !unchanged() {
        return changed();
    }
    super::execute_planned_operation(
        &FileOperation::Delete {
            source: source.to_owned(),
        },
        protected_directory,
        observer,
    )
}

fn same_entry(before: &fs::Metadata, now: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if (before.dev(), before.ino()) != (now.dev(), now.ino()) {
            return false;
        }
    }
    before.file_type() == now.file_type()
        && before.len() == now.len()
        && before.created().ok() == now.created().ok()
        && before.modified().ok() == now.modified().ok()
}

pub(super) fn delete_path_observed(
    source: &Path,
    observer: &mut dyn OperationObserver,
) -> FileOperationOutcome {
    let metadata = match fs::symlink_metadata(source) {
        Ok(metadata) => metadata,
        Err(error) => {
            return FileOperationOutcome::failure(format!(
                "Unable to inspect '{}': {error}",
                source.display()
            ));
        }
    };

    observer.phase("Deleting");
    let result = remove_source_observed(source, observer);

    match result {
        Ok(()) => {
            FileOperationOutcome::success(format!("Deleted '{}' permanently", source.display()))
        }
        Err(error) if metadata.is_dir() => FileOperationOutcome::changed_failure(format!(
            "Unable to delete '{}' completely: {error}; the directory tree may be partially changed",
            source.display()
        )),
        Err(error) => FileOperationOutcome::failure(format!(
            "Unable to delete '{}': {error}",
            source.display()
        )),
    }
}

pub(super) fn remove_source_observed(
    path: &Path,
    observer: &mut dyn OperationObserver,
) -> io::Result<()> {
    observer
        .check_cancelled()
        .map_err(|message| io::Error::new(io::ErrorKind::Interrupted, message))?;
    #[cfg(test)]
    crate::filesystem::faults::check("remove_source", path)?;

    let metadata = fs::symlink_metadata(path)?;
    if metadata.is_dir() && !crate::filesystem::is_link(&metadata) {
        for item in fs::read_dir(path)? {
            remove_source_observed(&item?.path(), observer)?;
        }

        observer
            .check_cancelled()
            .map_err(|message| io::Error::new(io::ErrorKind::Interrupted, message))?;
        observer.begin_file(path, 1);
        fs::remove_dir(path)?;
    } else {
        observer.begin_file(path, 1);
        #[cfg(windows)]
        if crate::filesystem::is_directory_link(&metadata) {
            fs::remove_dir(path)?;
        } else {
            fs::remove_file(path)?;
        }
        #[cfg(not(windows))]
        fs::remove_file(path)?;
    }

    observer.finish_file();

    Ok(())
}

pub(super) fn remove_path(path: &Path) -> io::Result<()> {
    #[cfg(test)]
    crate::filesystem::faults::check("cleanup", path)?;
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() && !crate::filesystem::is_link(&metadata) => {
            fs::remove_dir_all(path)
        }
        Ok(metadata) if crate::filesystem::is_directory_link(&metadata) => fs::remove_dir(path),
        Ok(_) => fs::remove_file(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}
