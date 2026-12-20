//! Files dropped on the window.

use std::path::{Path, PathBuf};

/// What to do with a drop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dropped {
    /// Open this file: the first regular file dropped. Tabs open the rest
    /// once there are tabs.
    Open(PathBuf),
    /// Nothing dropped was a regular file (a folder, say); this is the first.
    NotAFile(PathBuf),
}

/// What to do with `paths`, given which are regular files. `None` for a
/// drop of nothing.
pub fn choose(paths: &[PathBuf], is_file: impl Fn(&Path) -> bool) -> Option<Dropped> {
    let first = paths.first()?;
    Some(paths.iter().find(|path| is_file(path)).map_or_else(
        || Dropped::NotAFile(first.clone()),
        |path| Dropped::Open(path.clone()),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(names: &[&str]) -> Vec<PathBuf> {
        names.iter().map(PathBuf::from).collect()
    }

    fn is_file(path: &Path) -> bool {
        path.extension().is_some()
    }

    #[test]
    fn opens_the_first_file() {
        assert_eq!(
            choose(&paths(&["folder", "a.csv", "b.csv"]), is_file),
            Some(Dropped::Open(PathBuf::from("a.csv")))
        );
    }

    #[test]
    fn a_drop_of_folders_names_the_first() {
        assert_eq!(
            choose(&paths(&["one", "two"]), is_file),
            Some(Dropped::NotAFile(PathBuf::from("one")))
        );
    }

    #[test]
    fn nothing_dropped() {
        assert_eq!(choose(&[], is_file), None);
    }
}
