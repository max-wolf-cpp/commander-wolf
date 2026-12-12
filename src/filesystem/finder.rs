use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::finder::{FinderEntryKind, FinderOptions, FinderResult, GlobMatcher};

const BATCH_SIZE: usize = 64;
const BATCH_INTERVAL: Duration = Duration::from_millis(40);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FinderWalkOutcome {
    pub skipped: usize,
    pub truncated: bool,
    pub cancelled: bool,
}

pub fn walk(
    root: &Path,
    matcher: &GlobMatcher,
    options: FinderOptions,
    cancelled: &AtomicBool,
    publish: impl FnMut(Vec<FinderResult>) -> bool,
) -> Result<FinderWalkOutcome, String> {
    walk_with_clock(root, matcher, options, cancelled, publish, Instant::now)
}

fn walk_with_clock(
    root: &Path,
    matcher: &GlobMatcher,
    options: FinderOptions,
    cancelled: &AtomicBool,
    mut publish: impl FnMut(Vec<FinderResult>) -> bool,
    mut now: impl FnMut() -> Instant,
) -> Result<FinderWalkOutcome, String> {
    let root = resolve_root(root)?;

    let mut outcome = FinderWalkOutcome::default();
    let mut directories = vec![root.clone()];
    let mut batch = Vec::with_capacity(1);
    let mut matched = 0usize;

    let mut last_publish = None;
    let mut publish_if_ready = |batch: &mut Vec<FinderResult>| {
        if batch.is_empty() {
            return true;
        }

        let current = now();
        let due = last_publish.is_none_or(|last| current.duration_since(last) >= BATCH_INTERVAL);
        if !due && batch.len() < BATCH_SIZE {
            return true;
        }

        last_publish = Some(current);
        publish(std::mem::take(batch))
    };

    while let Some(directory) = directories.pop() {
        if cancelled.load(Ordering::Relaxed) || !publish_if_ready(&mut batch) {
            outcome.cancelled = true;
            break;
        }

        let entries = match read_directory(&directory) {
            Ok(entries) => entries,
            Err(_) if directory != root => {
                outcome.skipped += 1;
                continue;
            }
            Err(error) => {
                return Err(format!(
                    "Unable to read finder root '{}': {error}",
                    root.display()
                ));
            }
        };
        for entry in entries {
            // Sparse matches must reach the UI even while subsequent entries are filtered out.
            if cancelled.load(Ordering::Relaxed) || !publish_if_ready(&mut batch) {
                outcome.cancelled = true;
                break;
            }

            let entry = match entry {
                Ok(entry) => entry,
                Err(_) => {
                    outcome.skipped += 1;
                    continue;
                }
            };

            let name = entry.file_name();
            let Some((kind, is_hidden)) =
                classify_entry(&entry, &name, options.show_hidden, &mut outcome)
            else {
                continue;
            };

            let path = entry.path();
            let relative = match path.strip_prefix(&root) {
                Ok(relative) => relative,
                Err(_) => {
                    outcome.skipped += 1;
                    continue;
                }
            };

            let relative_path = relative
                .components()
                .map(|component| component.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            let is_directory = kind == FinderEntryKind::Directory;
            let matched_entry =
                matcher.matches(&relative_path, &name.to_string_lossy(), is_directory);
            // A directory can be a result even when all of its children are excluded.
            let descend = is_directory && !matcher.excludes_descendants(&relative_path);

            if matched_entry {
                if matched == options.max_results {
                    outcome.truncated = true;
                    break;
                }

                batch.push(FinderResult {
                    is_hidden,
                    absolute_path: path.clone(),
                    relative_path,
                    kind,
                });
                matched += 1;
                if !publish_if_ready(&mut batch) {
                    outcome.cancelled = true;
                    break;
                }
            }

            if descend {
                directories.push(path);
            }
        }

        if outcome.cancelled || outcome.truncated {
            break;
        }
    }

    if !batch.is_empty() && !publish(batch) {
        outcome.cancelled = true;
    }

    Ok(outcome)
}

fn read_directory(directory: &Path) -> std::io::Result<fs::ReadDir> {
    #[cfg(test)]
    super::faults::check("finder_read_dir", directory)?;
    fs::read_dir(directory)
}

fn resolve_root(root: &Path) -> Result<PathBuf, String> {
    let base = std::env::current_dir()
        .map_err(|error| format!("Unable to resolve the finder root: {error}"))?;
    let root = crate::file_operations::normalize_from(&base, root);
    let root_metadata = fs::metadata(&root).map_err(|error| {
        format!(
            "Unable to inspect finder root '{}': {error}",
            root.display()
        )
    })?;
    if !root_metadata.is_dir() {
        return Err(format!(
            "Finder root is not a directory: '{}'",
            root.display()
        ));
    }

    fs::read_dir(&root)
        .map_err(|error| format!("Unable to read finder root '{}': {error}", root.display()))?;

    Ok(root)
}

fn classify_entry(
    entry: &fs::DirEntry,
    name: &OsStr,
    show_hidden: bool,
    outcome: &mut FinderWalkOutcome,
) -> Option<(FinderEntryKind, bool)> {
    let metadata = match entry.metadata() {
        Ok(metadata) => metadata,
        Err(_) => {
            outcome.skipped += 1;
            return None;
        }
    };
    if super::is_link(&metadata) {
        outcome.skipped += 1;
        return None;
    }

    let is_hidden = super::directory::is_hidden(name, &metadata);
    if !show_hidden && is_hidden {
        return None;
    }

    let kind = if metadata.is_dir() {
        FinderEntryKind::Directory
    } else if metadata.is_file() {
        FinderEntryKind::File
    } else {
        outcome.skipped += 1;
        return None;
    };

    Some((kind, is_hidden))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::AtomicBool;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let suffix = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "commander-wolf-finder-{}-{suffix}",
                std::process::id()
            ));
            fs::create_dir_all(&path).unwrap();

            Self(path)
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn collect(root: &Path, pattern: &str, show_hidden: bool, max: usize) -> Vec<FinderResult> {
        let mut results = Vec::new();
        walk(
            root,
            &GlobMatcher::parse(pattern).unwrap(),
            FinderOptions {
                show_hidden,
                max_results: max,
                ..FinderOptions::default()
            },
            &AtomicBool::new(false),
            |batch| {
                results.extend(batch);
                true
            },
        )
        .unwrap();
        results.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));

        results
    }

    #[test]
    fn recursively_streams_files_and_directories_and_prunes_hidden_trees() {
        let root = TestDirectory::new();
        fs::create_dir_all(root.0.join("Source/Nested")).unwrap();
        fs::create_dir_all(root.0.join(".git")).unwrap();
        fs::write(root.0.join("Source/Nested/Command.cpp"), "x").unwrap();
        fs::write(root.0.join(".git/hidden.cpp"), "x").unwrap();
        fs::write(root.0.join(".secret.cpp"), "x").unwrap();

        let visible = collect(&root.0, "*.cpp", false, 100);
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].relative_path, "Source/Nested/Command.cpp");
        assert_eq!(collect(&root.0, "*.cpp", true, 100).len(), 3);
        assert!(
            collect(&root.0, "*.cpp", true, 100)
                .iter()
                .find(|entry| entry.relative_path == ".secret.cpp")
                .unwrap()
                .is_hidden
        );
        assert_eq!(collect(&root.0, "*/Nested/", false, 100).len(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn windows_hidden_and_system_files_follow_show_hidden() {
        use std::os::windows::fs::OpenOptionsExt;

        let root = TestDirectory::new();
        for (name, attributes) in [("hidden.txt", 0x2), ("system.txt", 0x4)] {
            fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .attributes(attributes)
                .open(root.0.join(name))
                .unwrap();
        }

        assert!(collect(&root.0, "*.txt", false, 100).is_empty());
        let results = collect(&root.0, "*.txt", true, 100);
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|result| result.is_hidden));
    }

    #[test]
    fn subtree_exclusions_preserve_the_directory_and_unrelated_matches() {
        let root = TestDirectory::new();
        for dir in ["target/nested", "target-old", "src/target"] {
            fs::create_dir_all(root.0.join(dir)).unwrap();
            fs::write(root.0.join(dir).join("file.rs"), "x").unwrap();
        }
        let paths = |pattern| {
            collect(&root.0, pattern, false, 100)
                .into_iter()
                .map(|result| result.relative_path)
                .collect::<Vec<_>>()
        };

        assert_eq!(
            paths("*.rs;target/;!target/**"),
            [
                "src/target",
                "src/target/file.rs",
                "target",
                "target-old/file.rs"
            ]
        );
        assert_eq!(paths("*.rs;!**/target/**"), ["target-old/file.rs"]);
        assert_eq!(paths("*.rs;!target/*"), paths("*.rs"));
        assert_eq!(paths("*.rs;!target/"), paths("*.rs"));
    }

    #[test]
    fn only_whole_subtree_exclusions_avoid_opening_an_unreadable_directory() {
        let root = TestDirectory::new();
        let target = root.0.join("target");
        fs::create_dir(&target).unwrap();
        let skipped = |pattern| {
            walk(
                &root.0,
                &GlobMatcher::parse(pattern).unwrap(),
                FinderOptions::default(),
                &AtomicBool::new(false),
                |_| true,
            )
            .unwrap()
            .skipped
        };

        crate::filesystem::faults::with(
            move |step, path| {
                if step == "finder_read_dir" && path == target {
                    return Err(std::io::ErrorKind::PermissionDenied.into());
                }
                Ok(())
            },
            || {
                assert_eq!(skipped("*.rs;!target/"), 1);
                assert_eq!(skipped("*.rs;!target/*.tmp"), 1);
                assert_eq!(skipped("*.rs;!target/**"), 0);
                assert_eq!(skipped("!target/**"), 0);
            },
        );
    }

    #[test]
    fn first_match_can_stop_the_walk_before_descending() {
        let root = TestDirectory::new();
        fs::create_dir(root.0.join("nested")).unwrap();
        fs::write(root.0.join("first.txt"), "x").unwrap();
        fs::write(root.0.join("nested/later.txt"), "x").unwrap();

        let cancelled = AtomicBool::new(false);
        let outcome = walk(
            &root.0,
            &GlobMatcher::parse("*.txt").unwrap(),
            FinderOptions::default(),
            &cancelled,
            |batch| {
                assert_eq!(batch.len(), 1);
                assert_eq!(batch[0].relative_path, "first.txt");
                cancelled.store(true, Ordering::Relaxed);
                true
            },
        )
        .unwrap();

        assert!(outcome.cancelled);
    }

    #[test]
    fn dense_matches_fill_batches_after_the_first_result_and_flush_the_remainder() {
        let root = TestDirectory::new();
        for index in 0..BATCH_SIZE + 2 {
            fs::write(root.0.join(format!("{index}.txt")), "x").unwrap();
        }

        let start = Instant::now();
        let mut sizes = Vec::new();
        walk_with_clock(
            &root.0,
            &GlobMatcher::parse("*.txt").unwrap(),
            FinderOptions::default(),
            &AtomicBool::new(false),
            |batch| {
                sizes.push(batch.len());
                true
            },
            || start,
        )
        .unwrap();

        assert_eq!(sizes, [1, BATCH_SIZE, 1]);
    }

    #[test]
    fn sparse_matches_are_published_while_scanning_unrelated_entries() {
        let root = TestDirectory::new();
        fs::write(root.0.join("a.txt"), "x").unwrap();
        fs::write(root.0.join("b.txt"), "x").unwrap();
        fs::create_dir_all(root.0.join("nested/deep")).unwrap();
        for index in 0..8 {
            fs::write(root.0.join(format!("nested/{index}.bin")), "x").unwrap();
        }
        fs::write(root.0.join("nested/deep/last.txt"), "x").unwrap();

        let mut current = Instant::now();
        let mut batches = Vec::new();
        walk_with_clock(
            &root.0,
            &GlobMatcher::parse("*.txt").unwrap(),
            FinderOptions::default(),
            &AtomicBool::new(false),
            |batch| {
                batches.push(batch);
                true
            },
            || {
                current += BATCH_INTERVAL / 4;
                current
            },
        )
        .unwrap();

        assert_eq!(batches.len(), 3);
        assert!(batches.iter().all(|batch| batch.len() == 1));
        assert_eq!(batches[2][0].relative_path, "nested/deep/last.txt");
    }

    #[test]
    fn cancellation_and_result_limit_stop_without_discarding_batches() {
        let root = TestDirectory::new();
        for index in 0..20 {
            fs::write(root.0.join(format!("{index}.txt")), "x").unwrap();
        }

        let cancellation = AtomicBool::new(false);
        let mut published = 0;
        let outcome = walk(
            &root.0,
            &GlobMatcher::parse("*.txt").unwrap(),
            FinderOptions {
                max_results: 3,
                ..FinderOptions::default()
            },
            &cancellation,
            |batch| {
                published += batch.len();
                true
            },
        )
        .unwrap();

        assert_eq!(published, 3);
        assert!(outcome.truncated);
    }

    #[test]
    fn missing_root_reports_an_error() {
        let root = TestDirectory::new();
        let error = walk(
            &root.0.join("missing"),
            &GlobMatcher::parse("*").unwrap(),
            FinderOptions::default(),
            &AtomicBool::new(false),
            |_| true,
        )
        .unwrap_err();
        assert!(error.contains("finder root"));
    }

    #[test]
    #[cfg_attr(
        windows,
        ignore = "requires Windows Developer Mode or symlink privilege"
    )]
    fn platform_directory_symlinks_are_never_traversed() {
        let root = TestDirectory::new();
        let target = root.0.join("target");
        fs::create_dir(&target).unwrap();
        fs::write(target.join("inside.txt"), "x").unwrap();
        let link = root.0.join("link");
        #[cfg(windows)]
        let linked = std::os::windows::fs::symlink_dir(&target, &link).is_ok();
        #[cfg(unix)]
        let linked = std::os::unix::fs::symlink(&target, &link).is_ok();
        assert!(
            linked,
            "environment requires directory symlink creation privilege"
        );

        let results = collect(&root.0, "link;link/**", true, 100);
        assert!(results.is_empty());
    }
}
