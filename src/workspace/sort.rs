use std::cmp::Reverse;

use super::DirectoryEntry;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PanelSort {
    pub by: SortKey,
    pub order: SortOrder,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SortKey {
    #[default]
    Name,
    Date,
    Size,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SortOrder {
    #[default]
    Ascending,
    Descending,
}

impl PanelSort {
    pub fn reversed(self) -> Self {
        let order = match self.order {
            SortOrder::Ascending => SortOrder::Descending,
            SortOrder::Descending => SortOrder::Ascending,
        };
        Self { order, ..self }
    }

    pub(crate) fn sort(self, entries: &mut [DirectoryEntry]) {
        // Cache the case-folded names once per sort, including the original as a tie-breaker.
        let name = |entry: &DirectoryEntry| (entry.name.to_lowercase(), entry.name.clone());
        let group = |entry: &DirectoryEntry| (!entry.is_parent, !entry.is_directory);
        match (self.by, self.order) {
            (SortKey::Name, SortOrder::Ascending) => {
                entries.sort_by_cached_key(|e| (group(e), name(e)));
            }
            (SortKey::Name, SortOrder::Descending) => {
                entries.sort_by_cached_key(|e| (group(e), Reverse(name(e))));
            }
            (SortKey::Date, SortOrder::Ascending) => {
                entries
                    .sort_by_cached_key(|e| (group(e), e.modified.is_none(), e.modified, name(e)));
            }
            (SortKey::Date, SortOrder::Descending) => {
                entries.sort_by_cached_key(|e| (group(e), Reverse(e.modified), name(e)));
            }
            (SortKey::Size, SortOrder::Ascending) => {
                entries.sort_by_cached_key(|e| (group(e), e.size.is_none(), e.size, name(e)));
            }
            (SortKey::Size, SortOrder::Descending) => {
                entries.sort_by_cached_key(|e| (group(e), Reverse(e.size), name(e)));
            }
        }
    }
}

impl SortKey {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "name" => Ok(Self::Name),
            "date" => Ok(Self::Date),
            "size" => Ok(Self::Size),
            _ => Err(format!("expected 'name', 'date' or 'size', got '{value}'")),
        }
    }
}

impl SortOrder {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "asc" => Ok(Self::Ascending),
            "desc" => Ok(Self::Descending),
            _ => Err(format!("expected 'asc' or 'desc', got '{value}'")),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};

    use super::*;

    #[test]
    fn sorting_keeps_groups_and_puts_missing_metadata_last_in_both_directions() {
        use SortKey::*;
        use SortOrder::*;

        let entry = |name: &str, is_directory, size, seconds: Option<u64>| DirectoryEntry {
            name: name.into(),
            path: name.into(),
            is_directory,
            is_parent: name == "..",
            size,
            modified: seconds.map(|n| UNIX_EPOCH + Duration::from_secs(n)),
            ..Default::default()
        };
        let mut entries = [
            entry("b", false, Some(5), Some(10)),
            entry("Zoom", true, None, Some(5)),
            entry("d", false, None, None),
            entry("C", false, Some(20), Some(2)),
            entry("..", true, None, None),
            entry("alpha", true, None, Some(30)),
            entry("A", false, Some(5), Some(10)),
        ];
        for (by, order, expected) in [
            (Name, Ascending, ["..", "alpha", "Zoom", "A", "b", "C", "d"]),
            (
                Name,
                Descending,
                ["..", "Zoom", "alpha", "d", "C", "b", "A"],
            ),
            (Date, Ascending, ["..", "Zoom", "alpha", "C", "A", "b", "d"]),
            (
                Date,
                Descending,
                ["..", "alpha", "Zoom", "A", "b", "C", "d"],
            ),
            (
                Size,
                Descending,
                ["..", "alpha", "Zoom", "C", "A", "b", "d"],
            ),
            (Size, Ascending, ["..", "alpha", "Zoom", "A", "b", "C", "d"]),
        ] {
            PanelSort { by, order }.sort(&mut entries);
            assert_eq!(
                entries.each_ref().map(|e| e.name.as_str()),
                expected,
                "{by:?} {order:?}"
            );
        }
    }
}
