//! Platform trash backends never implement permanent deletion.
use std::path::Path;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

pub(super) fn move_to_trash(path: &Path) -> Result<(), String> {
    #[cfg(test)]
    super::faults::check("trash", path).map_err(|error| error.to_string())?;

    #[cfg(windows)]
    {
        windows::recycle(path)
    }
    #[cfg(target_os = "linux")]
    {
        linux::trash(path)
    }
    #[cfg(target_os = "macos")]
    {
        use objc2_foundation::{NSFileManager, NSURL};

        objc2::rc::autoreleasepool(|_| {
            let url = NSURL::from_file_path(path).ok_or("Invalid file URL")?;
            NSFileManager::defaultManager()
                .trashItemAtURL_resultingItemURL_error(&url, None)
                .map_err(|error| error.to_string())
        })
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        let _ = path;
        Err("System trash is not supported on this platform".into())
    }
}
