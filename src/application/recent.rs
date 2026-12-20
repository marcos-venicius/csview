//! The files opened most recently, which the start screen offers again
//! (FR-03, FR-62).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::options::FileOptions;

/// How many files the list keeps.
pub const MAX_RECENT: usize = 10;

/// A file opened, and when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recent {
    /// The file, as it was opened.
    pub path: PathBuf,
    /// When it was last opened, in seconds since the Unix epoch.
    pub opened: u64,
    /// How the user chose to read it, if they did.
    #[serde(default, skip_serializing_if = "FileOptions::is_empty")]
    pub options: FileOptions,
}

/// `list` with `path` just opened at `now`: first, once, and no more than
/// [`MAX_RECENT`] files in all. How it was chosen to be read stays.
#[must_use]
pub fn remember(list: &[Recent], path: &Path, now: u64) -> Vec<Recent> {
    reopened(list, path, options(list, path), now)
}

/// `list` with `path` just opened at `now`, read as `options` says from now
/// on, as [`remember`] puts it.
#[must_use]
pub fn reopened(list: &[Recent], path: &Path, options: FileOptions, now: u64) -> Vec<Recent> {
    std::iter::once(Recent {
        path: path.to_owned(),
        opened: now,
        options,
    })
    .chain(list.iter().filter(|recent| recent.path != path).cloned())
    .take(MAX_RECENT)
    .collect()
}

/// How the user chose to read `path`: nothing chosen for a file not in
/// `list`.
#[must_use]
pub fn options(list: &[Recent], path: &Path) -> FileOptions {
    list.iter()
        .find(|recent| recent.path == path)
        .map(|recent| recent.options)
        .unwrap_or_default()
}

/// `list` without `path`: the user took it off the list. The file itself is
/// left alone.
#[must_use]
pub fn forget(list: &[Recent], path: &Path) -> Vec<Recent> {
    existing(list, |listed| listed != path)
}

/// `list` without the files that are no longer there, as `exists` tells.
#[must_use]
pub fn existing(list: &[Recent], exists: impl Fn(&Path) -> bool) -> Vec<Recent> {
    list.iter()
        .filter(|recent| exists(&recent.path))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recent(name: &str, opened: u64) -> Recent {
        Recent {
            path: PathBuf::from(name),
            opened,
            options: FileOptions::default(),
        }
    }

    const SEMICOLON: FileOptions = FileOptions {
        header: None,
        delimiter: Some(';'),
        encoding: None,
    };

    #[test]
    fn how_a_file_is_read_is_remembered_with_it() {
        let list = [recent("b.csv", 20), recent("a.csv", 10)];
        let list = reopened(&list, Path::new("a.csv"), SEMICOLON, 30);
        assert_eq!(names(&list), ["a.csv", "b.csv"]);
        assert_eq!(list[0].opened, 30);
        assert_eq!(options(&list, Path::new("a.csv")), SEMICOLON);
        assert_eq!(options(&list, Path::new("b.csv")), FileOptions::default());
        assert_eq!(options(&list, Path::new("c.csv")), FileOptions::default());
        // Opened again, it is read the same way.
        let list = remember(&list, Path::new("b.csv"), 40);
        let list = remember(&list, Path::new("a.csv"), 50);
        assert_eq!(list[0].opened, 50);
        assert_eq!(options(&list, Path::new("a.csv")), SEMICOLON);
        // Chosen otherwise, it is read the new way.
        let list = reopened(&list, Path::new("a.csv"), FileOptions::default(), 60);
        assert_eq!(options(&list, Path::new("a.csv")), FileOptions::default());
        assert_eq!(list.len(), 2);
    }

    #[test]
    fn written_with_how_it_is_read_only_when_chosen() {
        #[derive(Serialize, Deserialize)]
        struct List {
            recent: Vec<Recent>,
        }
        let list = List {
            recent: vec![
                recent("a.csv", 1),
                Recent {
                    options: SEMICOLON,
                    ..recent("b.csv", 2)
                },
            ],
        };
        let text = toml::to_string(&list).unwrap();
        assert_eq!(
            text,
            "[[recent]]\npath = \"a.csv\"\nopened = 1\n\n[[recent]]\npath = \"b.csv\"\nopened = 2\n\n[recent.options]\ndelimiter = \";\"\n"
        );
        let read: List = toml::from_str(&text).unwrap();
        assert_eq!(read.recent, list.recent);
    }

    fn names(list: &[Recent]) -> Vec<String> {
        list.iter()
            .map(|recent| recent.path.display().to_string())
            .collect()
    }

    #[test]
    fn the_file_just_opened_comes_first() {
        let list = remember(&[], Path::new("a.csv"), 10);
        assert_eq!(list, [recent("a.csv", 10)]);
        let list = remember(&list, Path::new("b.csv"), 20);
        assert_eq!(list, [recent("b.csv", 20), recent("a.csv", 10)]);
    }

    #[test]
    fn a_file_opened_again_moves_up_and_is_not_repeated() {
        let list = [recent("b.csv", 20), recent("a.csv", 10), recent("c.csv", 5)];
        assert_eq!(
            remember(&list, Path::new("a.csv"), 30),
            [recent("a.csv", 30), recent("b.csv", 20), recent("c.csv", 5)]
        );
    }

    #[test]
    fn the_list_keeps_the_last_ten() {
        let mut list = Vec::new();
        for at in 0..=MAX_RECENT as u64 {
            list = remember(&list, Path::new(&format!("{at}.csv")), at);
        }
        assert_eq!(list.len(), MAX_RECENT);
        assert_eq!(list[0], recent("10.csv", 10));
        assert_eq!(list[MAX_RECENT - 1], recent("1.csv", 1), "the oldest went");
    }

    #[test]
    fn one_file_can_be_taken_off_the_list() {
        let list = [recent("a.csv", 3), recent("b.csv", 2), recent("c.csv", 1)];
        assert_eq!(
            names(&forget(&list, Path::new("b.csv"))),
            ["a.csv", "c.csv"]
        );
        assert_eq!(forget(&list, Path::new("z.csv")), list);
    }

    #[test]
    fn files_no_longer_there_are_left_out() {
        let list = [
            recent("a.csv", 3),
            recent("gone.csv", 2),
            recent("b.csv", 1),
        ];
        let kept = existing(&list, |path| path != Path::new("gone.csv"));
        assert_eq!(names(&kept), ["a.csv", "b.csv"]);
        assert_eq!(existing(&list, |_| false), []);
    }
}
