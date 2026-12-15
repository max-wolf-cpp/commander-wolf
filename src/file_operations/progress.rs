use std::path::{Path, PathBuf};

use super::FileOperationKind;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TransferProgress {
    pub bytes: u64,
    pub total: Option<u64>,
    pub bytes_per_second: Option<u64>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OperationProgress {
    pub kind: FileOperationKind,
    pub path: PathBuf,
    pub phase: String,
    pub file_done: u64,
    pub file_total: u64,
    pub total_done: u64,
    pub total: u64,
    pub transfer: Option<TransferProgress>,
    pub cancelling: bool,
    pub trash_error: Option<String>,
}

impl OperationProgress {
    pub fn new(kind: FileOperationKind) -> Self {
        Self {
            kind,
            path: PathBuf::new(),
            phase: "Preparing".into(),
            file_done: 0,
            file_total: 0,
            total_done: 0,
            total: 0,
            transfer: None,
            cancelling: false,
            trash_error: None,
        }
    }
}

// Filesystem mechanisms report progress without depending on UI or worker ownership.
pub trait OperationObserver {
    fn confirm_permanent_delete(&mut self, _reason: &str) -> bool {
        false
    }

    fn check_cancelled(&self) -> Result<(), String> {
        Ok(())
    }
    fn begin_file(&mut self, _path: &Path, _size: u64) {}
    fn begin_transfer(&mut self, path: &Path, size: u64) {
        self.begin_file(path, size.max(1));
    }
    fn transferred(&mut self, bytes: u64) {
        self.advance(bytes);
    }
    fn set_total(&mut self, _size: u64) {}
    fn advance(&mut self, _bytes: u64) {}
    fn finish_file(&mut self) {}
    fn phase(&mut self, _phase: &str) {}
}

pub struct NoopObserver;
impl OperationObserver for NoopObserver {}
