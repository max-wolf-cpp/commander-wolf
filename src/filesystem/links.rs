use std::fs;
use std::io::{self, ErrorKind};
use std::path::Path;

use crate::workspace::{LinkInfo, LinkStatus};

pub(super) fn inspect(path: &Path, metadata: &fs::Metadata) -> Option<LinkInfo> {
    if !super::is_link(metadata) {
        return None;
    }
    // A Windows reparse point can be a cloud placeholder rather than a link.
    let target = match fs::read_link(path) {
        Ok(target) => target,
        Err(_) if metadata.file_type().is_symlink() => {
            return Some(LinkInfo {
                target: None,
                status: LinkStatus::Unavailable,
            });
        }
        Err(_) => return None,
    };
    // Stat the link path so the OS resolves relative targets from their parent.
    // Keep the stored destination intact, even when resolution fails.
    let status = match fs::metadata(path) {
        Ok(_) => LinkStatus::Valid,
        Err(error) if is_broken(&error) => LinkStatus::Broken,
        Err(_) => LinkStatus::Unavailable,
    };
    Some(LinkInfo {
        target: Some(target),
        status,
    })
}

fn is_broken(error: &io::Error) -> bool {
    #[cfg(unix)]
    if error.raw_os_error() == Some(libc::ELOOP) {
        return true;
    }
    #[cfg(windows)]
    if error.raw_os_error()
        == Some(windows_sys::Win32::Foundation::ERROR_CANT_RESOLVE_FILENAME as i32)
    {
        return true;
    }
    matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn denied_access_does_not_imply_a_broken_link() {
        assert!(!is_broken(&io::Error::from(ErrorKind::PermissionDenied)));
        assert!(is_broken(&io::Error::from(ErrorKind::NotFound)));
    }

    #[cfg(any(unix, windows))]
    #[test]
    #[cfg_attr(
        windows,
        ignore = "requires Windows Developer Mode or symlink privilege"
    )]
    fn relative_link_keeps_its_destination_after_the_target_disappears() {
        let root = crate::test_support::TempDirectory::new();
        let link = root.join("shortcut");
        let target = root.join("target.txt");
        fs::write(&target, "content").unwrap();
        #[cfg(windows)]
        std::os::windows::fs::symlink_file("target.txt", &link).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("target.txt", &link).unwrap();

        for (status, kind) in [
            (LinkStatus::Valid, "Symbolic link"),
            (LinkStatus::Broken, "Broken symbolic link"),
        ] {
            if status == LinkStatus::Broken {
                fs::remove_file(&target).unwrap();
            }
            let snapshot = crate::filesystem::load_snapshot(&root.0, Some(&link), 0).unwrap();
            let info = snapshot.entries[snapshot.selected].link.as_ref().unwrap();
            assert_eq!(info.status, status);
            assert_eq!(info.target.as_deref(), Some(Path::new("target.txt")));
            let metadata = crate::filesystem::metadata::load(&link).unwrap();
            assert_eq!(metadata.target.as_deref(), Some("target.txt"));
            assert_eq!(metadata.file_type, kind);
            assert_eq!(metadata.path, link.to_string_lossy());
        }
    }
}
