use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::file_operations::progress::{OperationObserver, OperationProgress, TransferProgress};
use crate::file_operations::{
    FileOperation, FileOperationBatchRequest, FileOperationKind, FileOperationOutcome,
    FileOperationRequest, OperationStatus,
};

struct Reporter<'a> {
    cancel: &'a AtomicBool,
    notify: &'a mut dyn FnMut(OperationProgress),
    confirm_delete: &'a mut dyn FnMut() -> bool,
    progress: OperationProgress,
    root_limit: u64,
    operation_start: u64,
    count_work: bool,
    planned_bytes: Option<u64>,
}

struct RootWork {
    weight: u64,
    bytes: u64,
}

#[derive(Default)]
struct SequenceResults {
    succeeded: usize,
    deleted_permanently: usize,
    changed: bool,
    errors: Vec<String>,
    last_outcome: Option<FileOperationOutcome>,
}

pub fn execute_batch_with_progress(
    request: &FileOperationBatchRequest,
    cancel: &AtomicBool,
    notify: &mut dyn FnMut(OperationProgress),
) -> FileOperationOutcome {
    execute_batch_interactive(request, cancel, notify, &mut || false)
}

pub(crate) fn execute_batch_interactive(
    request: &FileOperationBatchRequest,
    cancel: &AtomicBool,
    notify: &mut dyn FnMut(OperationProgress),
    confirm_delete: &mut dyn FnMut() -> bool,
) -> FileOperationOutcome {
    let Some(kind) = request.kind() else {
        return FileOperationOutcome::failure("File operation batch is empty");
    };

    if request
        .operations
        .iter()
        .any(|operation| operation.kind() != kind)
    {
        return FileOperationOutcome::failure(
            "File operation batch contains mixed operation kinds",
        );
    }

    execute_sequence_with_progress(request, cancel, notify, confirm_delete, false)
}

pub(super) fn execute_sequence_with_progress(
    request: &FileOperationBatchRequest,
    cancel: &AtomicBool,
    notify: &mut dyn FnMut(OperationProgress),
    confirm_delete: &mut dyn FnMut() -> bool,
    stop_on_failure: bool,
) -> FileOperationOutcome {
    let Some(kind) = request.kind() else {
        return FileOperationOutcome::failure("File operation sequence is empty");
    };

    let mut reporter = Reporter {
        cancel,
        notify,
        confirm_delete,
        progress: OperationProgress::new(kind),
        root_limit: u64::MAX,
        operation_start: 0,
        count_work: true,
        planned_bytes: Some(0),
    };
    let weights = match reporter.scan_operations(&request.operations) {
        Ok(weights) => weights,
        Err(error) => return FileOperationOutcome::failure(error),
    };

    let mut results = SequenceResults::default();
    for (operation, work) in request.operations.iter().zip(weights) {
        if reporter.check_cancelled().is_err() {
            break;
        }

        let previously_copied = reporter.copied_bytes();
        reporter.begin_operation(operation, work.weight);

        let outcome = super::operations::execute_operation_observed(
            &FileOperationRequest {
                operation: operation.clone(),
                protected_directory: request.protected_directory.clone(),
                refresh: request.refresh.clone(),
            },
            &mut reporter,
        );

        if operation.kind() == FileOperationKind::Move && outcome.status == OperationStatus::Success
        {
            let copied = reporter.copied_bytes().saturating_sub(previously_copied);
            reporter.exclude_renamed_bytes(work.bytes.saturating_sub(copied));
        }
        if operation.kind() == FileOperationKind::Trash
            && reporter.progress.kind == FileOperationKind::Delete
            && outcome.status == OperationStatus::Success
        {
            results.deleted_permanently += 1;
        }
        results.record(outcome);
        if stop_on_failure && !results.errors.is_empty() {
            break;
        }

        if reporter.check_cancelled().is_err() {
            break;
        }

        reporter.progress.total_done = reporter.root_limit.min(reporter.progress.total);
        reporter.emit();
    }

    results.outcome(
        kind,
        request.operations.len(),
        cancel.load(Ordering::Relaxed),
    )
}

impl SequenceResults {
    fn record(&mut self, outcome: FileOperationOutcome) {
        self.changed |= outcome.filesystem_changed;
        if outcome.status == OperationStatus::Success {
            self.succeeded += 1;
        } else {
            self.errors.push(outcome.message.clone());
        }
        self.last_outcome = Some(outcome);
    }

    fn outcome(
        self,
        kind: FileOperationKind,
        total: usize,
        cancelled: bool,
    ) -> FileOperationOutcome {
        let succeeded = self.succeeded;
        if cancelled {
            return FileOperationOutcome {
                status: if self.changed {
                    OperationStatus::Partial
                } else {
                    OperationStatus::Failure
                },
                filesystem_changed: self.changed,
                message: format!(
                    "Cancelled: {succeeded}/{} operations completed. Completed changes were kept. {}",
                    total,
                    self.errors.join("; ")
                ),
            };
        }

        if total == 1 {
            return self
                .last_outcome
                .unwrap_or_else(|| FileOperationOutcome::failure("No operation was executed"));
        }

        if self.errors.is_empty() {
            if kind == FileOperationKind::Trash {
                let deleted = self.deleted_permanently;
                if deleted == 0 {
                    return FileOperationOutcome::success(format!(
                        "Moved {succeeded} entries to Trash"
                    ));
                }
                return FileOperationOutcome::success(format!(
                    "Moved {} to Trash, deleted {deleted} permanently",
                    succeeded - deleted
                ));
            }
            return FileOperationOutcome::success(format!(
                "Applied {succeeded} {kind:?} operation(s)"
            ));
        }

        FileOperationOutcome {
            status: if self.changed {
                OperationStatus::Partial
            } else {
                OperationStatus::Failure
            },
            filesystem_changed: self.changed,
            message: format!(
                "{kind:?} batch: {succeeded} succeeded, {} failed: {}",
                self.errors.len(),
                self.errors.join("; ")
            ),
        }
    }
}

fn scan(path: &Path, kind: FileOperationKind, reporter: &mut Reporter<'_>) -> Result<u64, String> {
    reporter.check_cancelled()?;
    reporter.progress.path = path.to_path_buf();
    reporter.emit();
    let metadata = fs::symlink_metadata(path).map_err(|error| error.to_string())?;
    if metadata.is_dir() && !super::is_link(&metadata) {
        let mut weight = 1u64;
        for entry in fs::read_dir(path).map_err(|error| error.to_string())? {
            let entry = entry.map_err(|error| error.to_string())?;
            weight = weight.saturating_add(scan(&entry.path(), kind, reporter)?);
        }
        Ok(weight)
    } else if metadata.is_file() && !super::is_link(&metadata) && kind != FileOperationKind::Delete
    {
        if matches!(kind, FileOperationKind::Copy | FileOperationKind::Move) {
            reporter.planned_bytes = reporter
                .planned_bytes
                .and_then(|n| n.checked_add(metadata.len()));
        }
        Ok(metadata.len().max(1))
    } else {
        Ok(1)
    }
}

impl Reporter<'_> {
    fn scan_operation(&mut self, operation: &FileOperation) -> Result<u64, String> {
        match operation {
            // The OS moves a directory to Trash as one entry.
            FileOperation::Trash { .. } => Ok(1),
            // A merge plan already excludes entries skipped in the conflict dialog.
            FileOperation::MergeDirectory { entries, .. } => {
                entries.iter().try_fold(1u64, |weight, entry| {
                    self.scan_operation(entry)
                        .map(|next| weight.saturating_add(next))
                })
            }
            _ => operation
                .source()
                .map_or(Ok(1), |path| scan(path, operation.kind(), self)),
        }
    }

    fn scan_operations(&mut self, operations: &[FileOperation]) -> Result<Vec<RootWork>, String> {
        self.progress.phase = "Scanning".into();
        let mut weights = Vec::with_capacity(operations.len());
        for operation in operations {
            let before = self.planned_bytes.unwrap_or_default();
            let weight = self.scan_operation(operation);
            if self.cancel.load(Ordering::Relaxed) {
                return Err("Cancelled before any filesystem changes".into());
            }

            // Unreadable entries still go through validation and produce their normal error.
            let weight = weight.unwrap_or_else(|_| {
                self.planned_bytes = None;
                1
            });
            let bytes = self.planned_bytes.map_or(0, |total| total - before);
            weights.push(RootWork { weight, bytes });
        }
        self.progress.total = weights
            .iter()
            .fold(0u64, |sum, work| sum.saturating_add(work.weight))
            .max(1);

        Ok(weights)
    }

    fn copied_bytes(&self) -> u64 {
        self.progress.transfer.map_or(0, |transfer| transfer.bytes)
    }

    // A batch can combine atomic moves with cross-device copies. Only the
    // filesystem can tell us which entries actually needed copying.
    fn exclude_renamed_bytes(&mut self, bytes: u64) {
        self.planned_bytes = self.planned_bytes.map(|total| total.saturating_sub(bytes));
        if let Some(transfer) = &mut self.progress.transfer {
            transfer.total = transfer.total.map(|total| total.saturating_sub(bytes));
        }
    }

    fn begin_operation(&mut self, operation: &FileOperation, weight: u64) {
        self.operation_start = self.progress.total_done;
        self.root_limit = self.progress.total_done.saturating_add(weight);
        self.count_work = true;
        self.progress.kind = operation.kind();
        self.phase(match operation.kind() {
            FileOperationKind::Delete => "Deleting",
            FileOperationKind::Trash => "Moving to Trash",
            FileOperationKind::Move => "Moving",
            FileOperationKind::Copy => "Copying",
            FileOperationKind::Rename => "Renaming",
            FileOperationKind::CreateArchive => "Archiving",
            FileOperationKind::ExtractArchive => "Extracting",
            _ => "Creating",
        });
        if let Some(path) = operation.source() {
            self.begin_file(path, 1);
        }
    }

    fn emit(&mut self) {
        (self.notify)(self.progress.clone());
    }
}

impl OperationObserver for Reporter<'_> {
    fn confirm_permanent_delete(&mut self, reason: &str) -> bool {
        self.progress.trash_error = Some(reason.to_owned());
        self.emit();
        let confirmed = (self.confirm_delete)();
        self.progress.trash_error = None;
        if confirmed && self.check_cancelled().is_ok() {
            self.progress.kind = FileOperationKind::Delete;
            return true;
        }
        false
    }

    fn set_total(&mut self, size: u64) {
        let previous = self.root_limit.saturating_sub(self.operation_start);
        let size = size.max(1);
        self.progress.total = self
            .progress
            .total
            .saturating_sub(previous)
            .saturating_add(size);
        self.root_limit = self.operation_start.saturating_add(size);
        self.emit();
    }

    fn check_cancelled(&self) -> Result<(), String> {
        if self.cancel.load(Ordering::Relaxed) {
            Err("Operation cancelled".into())
        } else {
            Ok(())
        }
    }

    fn begin_file(&mut self, path: &Path, size: u64) {
        self.progress.path = path.to_path_buf();
        self.progress.file_done = 0;
        self.progress.file_total = size.max(1);
        self.emit();
    }

    fn begin_transfer(&mut self, path: &Path, size: u64) {
        // Even a very large move can be an atomic rename. Only the copy path
        // starts a transfer, including a move that crossed filesystem boundaries.
        self.progress.transfer.get_or_insert(TransferProgress {
            bytes: 0,
            total: self.planned_bytes,
            bytes_per_second: None,
        });
        self.count_work = true;
        if self.progress.phase != "Copying" {
            self.progress.phase = "Copying".into();
        }
        self.begin_file(path, size.max(1));
    }

    fn transferred(&mut self, bytes: u64) {
        if let Some(transfer) = &mut self.progress.transfer {
            transfer.bytes = transfer.bytes.saturating_add(bytes);
            if transfer.total.is_some_and(|total| transfer.bytes > total) {
                // The source grew or the OS included extra streams.
                transfer.total = None;
            }
        }
        self.advance(bytes);
    }

    fn advance(&mut self, bytes: u64) {
        let delta = bytes.min(
            self.progress
                .file_total
                .saturating_sub(self.progress.file_done),
        );
        self.progress.file_done += delta;
        if self.count_work {
            self.progress.total_done = self
                .progress
                .total_done
                .saturating_add(delta)
                .min(self.root_limit)
                .min(self.progress.total);
        }
        self.emit();
    }

    fn finish_file(&mut self) {
        self.advance(
            self.progress
                .file_total
                .saturating_sub(self.progress.file_done),
        );
    }

    fn phase(&mut self, phase: &str) {
        self.progress.phase = phase.into();
        self.count_work = phase != "Removing source";
        self.emit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file_operations::{FileOperation, PanelRefreshRequest, RefreshSelection};
    use crate::workspace::PanelId;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TestDirectory(PathBuf);
    impl TestDirectory {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "commander-wolf-progress-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn request(root: &Path, operations: Vec<FileOperation>) -> FileOperationBatchRequest {
        FileOperationBatchRequest {
            operations,
            source_panel: PanelId::Left,
            protected_directory: root.into(),
            refresh: [PanelId::Left, PanelId::Right].map(|panel| PanelRefreshRequest {
                panel,
                directory: root.into(),
                selection: RefreshSelection {
                    preferred: None,
                    fallback_index: 0,
                },
            }),
        }
    }

    fn no_trash(step: &str, _: &Path) -> std::io::Result<()> {
        if step == "trash" {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "no trash here",
            ));
        }
        Ok(())
    }

    #[test]
    fn unavailable_trash_without_a_decision_preserves_the_directory_tree() {
        let root = TestDirectory::new();
        let source = root.0.join("tree");
        fs::create_dir(&source).unwrap();
        let child = source.join("child");
        fs::write(&child, "keep").unwrap();
        let request = request(
            &root.0,
            vec![FileOperation::Trash {
                source: source.clone(),
            }],
        );
        let mut prompts = Vec::new();
        let outcome = crate::filesystem::faults::with(no_trash, || {
            execute_batch_with_progress(&request, &AtomicBool::new(false), &mut |progress| {
                assert_ne!(progress.path, child);
                if progress.trash_error.is_some() {
                    assert_eq!(progress.total, 1);
                    prompts.push(progress.path);
                }
            })
        });
        assert_eq!(prompts, [source]);
        assert_eq!(outcome.status, OperationStatus::Failure);
        assert!(!outcome.filesystem_changed);
        assert!(outcome.message.contains("no trash here"));
        assert_eq!(fs::read(&child).unwrap(), b"keep");
    }

    #[test]
    fn permanent_fallback_is_per_item_and_cancel_keeps_the_rest() {
        let root = TestDirectory::new();
        let paths = ["first", "second", "third"].map(|name| root.0.join(name));
        for path in &paths {
            fs::write(path, "keep").unwrap();
        }
        let request = request(
            &root.0,
            paths
                .iter()
                .map(|path| FileOperation::Trash {
                    source: path.clone(),
                })
                .collect(),
        );
        let cancel = AtomicBool::new(false);
        let mut prompts = Vec::new();
        let mut decisions = 0;
        let outcome = crate::filesystem::faults::with(no_trash, || {
            execute_batch_interactive(
                &request,
                &cancel,
                &mut |progress| {
                    if let Some(reason) = progress.trash_error {
                        assert_eq!(reason, "no trash here");
                        prompts.push(progress.path);
                    }
                },
                &mut || {
                    decisions += 1;
                    if decisions == 1 {
                        return true;
                    }
                    cancel.store(true, Ordering::Relaxed);
                    false
                },
            )
        });
        assert_eq!(prompts, paths[..2]);
        assert_eq!(outcome.status, OperationStatus::Partial);
        assert!(!paths[0].exists());
        assert!(paths[1].exists() && paths[2].exists());
    }

    #[test]
    fn fallback_rechecks_the_target_after_the_confirmation() {
        let root = TestDirectory::new();
        let path = root.0.join("target");
        fs::write(&path, "old").unwrap();
        let request = request(
            &root.0,
            vec![FileOperation::Trash {
                source: path.clone(),
            }],
        );
        let outcome = crate::filesystem::faults::with(no_trash, || {
            execute_batch_interactive(&request, &AtomicBool::new(false), &mut |_| {}, &mut || {
                fs::write(&path, "replacement").unwrap();
                true
            })
        });
        assert_ne!(outcome.status, OperationStatus::Success);
        assert!(outcome.filesystem_changed);
        assert_eq!(fs::read(path).unwrap(), b"replacement");
    }

    #[test]
    fn totals_cover_nested_files_empty_files_and_multiple_roots() {
        let root = TestDirectory::new();
        let tree = root.0.join("tree");
        fs::create_dir(&tree).unwrap();
        fs::write(tree.join("empty"), []).unwrap();
        fs::write(tree.join("data"), vec![42; 512 * 1024]).unwrap();
        let other = root.0.join("other");
        fs::write(&other, "12345").unwrap();
        let request = request(
            &root.0,
            vec![
                FileOperation::Copy {
                    source: tree,
                    destination: root.0.join("copied-tree"),
                    overwrite: false,
                },
                FileOperation::Copy {
                    source: other,
                    destination: root.0.join("copied-other"),
                    overwrite: false,
                },
            ],
        );
        let mut updates = Vec::new();
        let outcome =
            execute_batch_with_progress(&request, &AtomicBool::new(false), &mut |progress| {
                updates.push(progress)
            });
        assert_eq!(outcome.status, OperationStatus::Success);
        let last = updates.last().unwrap();
        assert_eq!(last.total, 512 * 1024 + 7);
        let transfer = last.transfer.unwrap();
        assert_eq!(transfer.total, Some(512 * 1024 + 5));
        assert_eq!(transfer.bytes, 512 * 1024 + 5);
        assert_eq!(last.total_done, last.total);
        assert!(updates.iter().any(|progress| progress.file_done > 0));
        // Windows chooses native callback granularity, potentially copying a small file at once.
        #[cfg(not(windows))]
        assert!(
            updates
                .iter()
                .any(|progress| progress.file_done > 0 && progress.file_done < progress.file_total)
        );
        assert!(
            updates
                .windows(2)
                .all(|pair| pair[0].total_done <= pair[1].total_done)
        );
        assert!(
            updates
                .iter()
                .all(|progress| progress.total_done <= progress.total)
        );
    }

    #[test]
    fn cancelling_during_scan_changes_nothing_and_cancelling_a_batch_stops_remaining_roots() {
        let root = TestDirectory::new();
        let first = root.0.join("first");
        let second = root.0.join("second");
        fs::write(&first, "first").unwrap();
        fs::write(&second, "second").unwrap();
        let request = request(
            &root.0,
            vec![
                FileOperation::Delete {
                    source: first.clone(),
                },
                FileOperation::Delete {
                    source: second.clone(),
                },
            ],
        );
        let cancel = AtomicBool::new(false);
        let outcome = execute_batch_with_progress(&request, &cancel, &mut |_| {
            cancel.store(true, Ordering::Relaxed);
        });
        assert!(!outcome.filesystem_changed);
        assert!(first.exists() && second.exists());
        cancel.store(false, Ordering::Relaxed);
        let outcome = execute_batch_with_progress(&request, &cancel, &mut |progress| {
            if progress.total_done == 1 {
                cancel.store(true, Ordering::Relaxed);
            }
        });
        assert_eq!(outcome.status, OperationStatus::Partial);
        assert!(!first.exists() && second.exists());
        assert!(outcome.message.contains("Cancelled"));
    }

    #[test]
    fn cross_device_move_reports_only_copied_bytes_including_during_cleanup() {
        let root = TestDirectory::new();
        let source = root.0.join("source");
        let destination = root.0.join("destination");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("empty"), []).unwrap();
        fs::write(source.join("data"), "payload").unwrap();
        fs::write(root.0.join("local"), "atomic rename").unwrap();
        let request = request(
            &root.0,
            vec![
                FileOperation::Move {
                    source: root.0.join("local"),
                    destination: root.0.join("renamed"),
                    overwrite: false,
                },
                FileOperation::Move {
                    source: source.clone(),
                    destination: destination.clone(),
                    overwrite: false,
                },
            ],
        );
        let mut updates = Vec::new();
        let outcome = crate::filesystem::faults::with(
            |step, path| {
                if step == "move" && path.ends_with("destination") {
                    Err(std::io::ErrorKind::CrossesDevices.into())
                } else {
                    Ok(())
                }
            },
            || {
                execute_batch_with_progress(&request, &AtomicBool::new(false), &mut |update| {
                    updates.push(update)
                })
            },
        );
        assert_eq!(
            outcome.status,
            OperationStatus::Success,
            "{}",
            outcome.message
        );
        assert!(
            updates
                .iter()
                .any(|p| p.phase == "Copying" && p.transfer.is_some())
        );
        let mut cleanup = updates
            .iter()
            .filter(|p| p.phase == "Removing source")
            .peekable();
        assert!(cleanup.peek().is_some());
        assert!(cleanup.all(|p| {
            p.transfer
                .is_some_and(|t| t.total == Some(7) && t.bytes == 7)
        }));
        assert!(!source.exists());
        assert_eq!(fs::read(destination.join("data")).unwrap(), b"payload");
    }

    #[test]
    fn merge_totals_exclude_skipped_entries() {
        let root = TestDirectory::new();
        let source = root.0.join("source");
        let destination = root.0.join("destination");
        fs::create_dir(&source).unwrap();
        fs::create_dir(&destination).unwrap();
        fs::write(source.join("skipped"), "not in the plan").unwrap();
        fs::write(source.join("copied"), "abc").unwrap();
        let request = request(
            &root.0,
            vec![FileOperation::MergeDirectory {
                entries: vec![FileOperation::Copy {
                    source: source.join("copied"),
                    destination: destination.join("copied"),
                    overwrite: false,
                }],
                source,
                destination,
                transfer: crate::file_operations::DirectoryTransfer::Copy,
            }],
        );
        let mut last = None;
        let outcome = execute_batch_with_progress(&request, &AtomicBool::new(false), &mut |p| {
            last = p.transfer
        });
        assert_eq!(outcome.status, OperationStatus::Success);
        let transfer = last.unwrap();
        assert_eq!(transfer.bytes, 3);
        assert_eq!(transfer.total, Some(3));
    }

    #[test]
    fn same_device_moves_and_deletes_reach_complete_totals() {
        let root = TestDirectory::new();
        let source = root.0.join("source");
        let destination = root.0.join("destination");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("data"), "123").unwrap();
        for operation in [
            FileOperation::Move {
                source: source.clone(),
                destination: destination.clone(),
                overwrite: false,
            },
            FileOperation::Delete {
                source: destination.clone(),
            },
        ] {
            let mut last = None;
            let outcome = execute_batch_with_progress(
                &request(&root.0, vec![operation]),
                &AtomicBool::new(false),
                &mut |progress| last = Some(progress),
            );
            assert_eq!(outcome.status, OperationStatus::Success);
            let last = last.unwrap();
            assert_eq!(last.total_done, last.total);
            assert!(last.transfer.is_none());
        }
        assert!(!source.exists() && !destination.exists());
    }
}
