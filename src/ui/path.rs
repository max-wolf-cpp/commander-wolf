//! Display-only path shortening. Keep the original path for operations and metadata.
use std::borrow::Cow;

use unicode_width::UnicodeWidthStr;

use super::chrome::{fit_name, visible_tail};

pub(super) fn fit(path: &str, width: usize) -> Cow<'_, str> {
    if path.width() <= width {
        return Cow::Borrowed(path);
    }
    if let Some((head, tail)) = sections(path, width) {
        return Cow::Owned(format!("{head}…{tail}"));
    }
    let separator = separators_for(path);
    let name = path
        .trim_end_matches(separator)
        .rsplit(separator)
        .next()
        .unwrap_or(path);
    if name.is_empty() {
        return Cow::Borrowed(visible_tail(path, width));
    }
    fit_name(name, width, false)
}

fn separators_for(path: &str) -> impl Fn(char) -> bool + Copy + use<> {
    // Backslashes can be literal characters in a Unix filename.
    let windows = cfg!(windows) || path.starts_with(r"\\") || path.as_bytes().get(1) == Some(&b':');
    move |c| c == '/' || (windows && c == '\\')
}

fn root(path: &str) -> &str {
    // Preserve the share name as part of a UNC root, including verbatim UNC.
    let separator = separators_for(path);
    let mut separators = path.match_indices(separator);
    let end = if path.starts_with(r"\\?\UNC\") {
        separators.nth(5)
    } else if path.starts_with(r"\\") || path.starts_with("//") {
        separators.nth(3)
    } else if path.starts_with(separator) || path.as_bytes().get(1) == Some(&b':') {
        separators.next()
    } else {
        None
    };
    end.map_or("", |(pos, _)| &path[..=pos])
}

/// Return complete components on each side so conflict dialogs can preserve highlights.
pub(super) fn sections(path: &str, width: usize) -> Option<(&str, &str)> {
    let room = width.checked_sub(1)?;
    let separator = separators_for(path);
    let mut separators = path.trim_end_matches(separator).rmatch_indices(separator);
    let (last, _) = separators.next()?;
    let mut required = &path[last..];
    if required.width() > room {
        return None;
    }
    if let Some((parent, _)) = separators.next()
        && path[parent..].width() <= room
    {
        required = &path[parent..];
    }

    let mut head = root(path);
    let spare = room - required.width();
    if head.width() > spare {
        head = "";
    } else if !head.is_empty()
        && let Some((first, _)) = path[head.len()..].match_indices(separator).next()
        && path[..=head.len() + first].width() <= spare
    {
        head = &path[..=head.len() + first];
    }
    let tail = visible_tail(path, room - head.width());
    let start = tail.find(separator)?;
    Some((head, &tail[start..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortens_by_component_and_keeps_the_nearest_folder_before_the_root() {
        let path = "D:/Repositories/very-long-owner/commander-wolf/src/ui/panel.rs";
        let expected = "D:/Repositories/…/commander-wolf/src/ui/panel.rs";
        assert_eq!(fit(path, expected.width()), expected);
        assert_eq!(fit(path, 16), "D:/…/ui/panel.rs");
        assert_eq!(fit(path, 13), "…/ui/panel.rs");
        assert_eq!(fit(path, 10), "…/panel.rs");
        assert_eq!(fit(path, 8), "panel.rs");
        assert_eq!(fit(path, 6), "pa….rs");
        assert_eq!(fit(path, path.width()), path);
        assert_eq!(fit("/home/a/long/path/src/main.rs", 15), "/…/src/main.rs");
        assert_eq!(fit("src/app/update/tests", 14), "…/update/tests");
        assert_eq!(
            fit(r"\\host\share\verylong\src\f", 20),
            r"\\host\share\…\src\f"
        );
    }

    #[test]
    fn compact_paths_fit_tiny_widths_without_splitting_graphemes() {
        for original in [
            "",
            "/",
            "D:/",
            "a/long/e\u{301}東京/👩‍💻.rs",
            r"C:\a\b\c\",
            "alpha/final.txt",
            "a/b/",
        ] {
            for width in 0..=original.width() + 1 {
                let shortened = fit(original, width);
                assert!(
                    shortened.width() <= width,
                    "{original} {width}: {shortened}"
                );
                if shortened.contains('👩') {
                    assert!(shortened.contains("👩‍💻"));
                }
                assert!(!shortened.starts_with('\u{301}'));
            }
        }
    }
}
