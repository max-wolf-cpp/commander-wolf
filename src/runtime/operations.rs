use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Instant;

mod transfer;
use transfer::TransferMeter;

use crate::app::{Action, Notification};
use crate::file_operations::progress::OperationProgress;
use crate::file_operations::{
    FileOperationBatchRequest, FileOperationOutcome, FileOperationRequest,
};

#[derive(Clone)]
pub(super) enum OperationJob {
    Single(FileOperationRequest),
    Batch(FileOperationBatchRequest),
    Edit(crate::directory_edit::DirectoryEditRequest),
}

#[derive(Default)]
pub(super) struct OperationsRuntime {
    running: Option<Running>,
}

struct Running {
    meter: TransferMeter,
    cancel: Arc<AtomicBool>,
    decision: mpsc::Sender<bool>,
    progress: Arc<Mutex<Option<OperationProgress>>>,
    result: mpsc::Receiver<Action>,
    handle: JoinHandle<()>,
    job: OperationJob,
}

impl OperationsRuntime {
    pub fn start(&mut self, job: OperationJob) -> Vec<Action> {
        self.start_with(job, |job, cancel, notify, confirm_delete| match job {
            OperationJob::Edit(request) => crate::filesystem::edit::execute_interactive(
                request,
                cancel,
                notify,
                confirm_delete,
            ),
            _ => crate::filesystem::execute_batch_interactive(
                &job.batch(),
                cancel,
                notify,
                confirm_delete,
            ),
        })
    }

    fn start_with(
        &mut self,
        job: OperationJob,
        worker: impl FnOnce(
            &OperationJob,
            &AtomicBool,
            &mut dyn FnMut(OperationProgress),
            &mut dyn FnMut() -> bool,
        ) -> FileOperationOutcome
        + Send
        + 'static,
    ) -> Vec<Action> {
        if self.running.is_some() {
            return vec![Action::Notify(Notification::error(
                "A file operation is already running",
            ))];
        }

        let request = job.batch();
        let Some(kind) = request.kind() else {
            return vec![job.completed(FileOperationOutcome::failure(
                "File operation batch is empty",
            ))];
        };

        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(Mutex::new(None));
        let worker_cancel = Arc::clone(&cancel);
        let worker_progress = Arc::clone(&progress);
        let (sender, result) = mpsc::channel();
        let (decision, answer) = mpsc::channel();
        let worker_job = job.clone();
        let handle = thread::Builder::new()
            .name("file-operation".into())
            .spawn(move || {
                let execute = || {
                    let mut notify = |update| {
                        let mut latest = worker_progress
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        *latest = Some(update);
                    };
                    let mut confirm_delete = || answer.recv().unwrap_or(false);
                    worker(&worker_job, &worker_cancel, &mut notify, &mut confirm_delete)
                };
                let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(execute))
                    .unwrap_or_else(|_| FileOperationOutcome::changed_failure(
                        "File operation worker failed; check the affected paths for partial changes",
                    ));
                let _ = sender.send(worker_job.completed(outcome));
            });

        match handle {
            Ok(handle) => {
                self.running = Some(Running {
                    meter: TransferMeter::default(),
                    cancel,
                    decision,
                    progress,
                    result,
                    handle,
                    job,
                });
                vec![Action::FileOperationProgressStarted(
                    OperationProgress::new(kind),
                )]
            }
            Err(error) => vec![job.completed(FileOperationOutcome::failure(format!(
                "Cannot start file operation worker: {error}"
            )))],
        }
    }

    pub fn cancel(&self) {
        if let Some(running) = &self.running {
            running.cancel.store(true, Ordering::Relaxed);
            let _ = running.decision.send(false);
        }
    }

    pub fn confirm_delete(&self) {
        if let Some(running) = &self.running {
            let _ = running.decision.send(true);
        }
    }

    pub fn poll(&mut self) -> Vec<Action> {
        let Some(running) = &mut self.running else {
            return Vec::new();
        };

        let mut actions = Vec::new();
        let update = running
            .progress
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        if let Some(progress) = running.meter.poll(update, Instant::now()) {
            actions.push(Action::FileOperationProgressUpdated(progress));
        }

        let outcome = match running.result.try_recv() {
            Ok(outcome) => Some(outcome),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(running.job.clone().completed(
                FileOperationOutcome::changed_failure(
                    "File operation worker disconnected; check the affected paths",
                ),
            )),
        };

        if let Some(outcome) = outcome {
            let running = self.running.take().unwrap();
            let _ = running.handle.join();
            actions.push(outcome);
        }

        actions
    }
}

impl OperationJob {
    fn batch(&self) -> FileOperationBatchRequest {
        match self {
            Self::Single(request) => FileOperationBatchRequest {
                operations: vec![request.operation.clone()],
                source_panel: request.refresh[0].panel,
                protected_directory: request.protected_directory.clone(),
                refresh: request.refresh.clone(),
            },
            Self::Batch(request) => request.clone(),
            Self::Edit(request) => FileOperationBatchRequest {
                operations: request.operations.clone(),
                source_panel: request.refresh[0].panel,
                protected_directory: request.protected_directory.clone(),
                refresh: request.refresh.clone(),
            },
        }
    }

    fn completed(self, outcome: FileOperationOutcome) -> Action {
        match self {
            Self::Single(request) => Action::FileOperationCompleted { request, outcome },
            Self::Batch(request) => Action::FileOperationBatchCompleted { request, outcome },
            Self::Edit(request) => Action::DirectoryEditCompleted {
                results: Box::new(crate::filesystem::refresh_panels(request.refresh.clone())),
                request,
                outcome,
            },
        }
    }
}

impl Drop for OperationsRuntime {
    fn drop(&mut self) {
        if let Some(running) = self.running.take() {
            running.cancel.store(true, Ordering::Relaxed);
            drop(running.decision);
            let _ = running.handle.join();
        }
    }
}

#[cfg(test)]
mod tests;
