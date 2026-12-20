//! Files dropped on the window.

use std::path::{Path, PathBuf};

/// What to do with a drop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dropped {
    /// Open these files, each in a tab, in the order they were dropped.
    /// Anything else dropped with them (a folder, say) is left alone.
    Open(Vec<PathBuf>),
    /// Nothing dropped was a regular file; this is the first thing dropped.
    NotAFile(PathBuf),
}

/// What to do with `paths`, given which are regular files. `None` for a
/// drop of nothing.
pub fn choose(paths: &[PathBuf], is_file: impl Fn(&Path) -> bool) -> Option<Dropped> {
    let first = paths.first()?;
    let files: Vec<PathBuf> = paths.iter().filter(|path| is_file(path)).cloned().collect();
    Some(if files.is_empty() {
        Dropped::NotAFile(first.clone())
    } else {
        Dropped::Open(files)
    })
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
    fn opens_every_file_in_order() {
        assert_eq!(
            choose(&paths(&["b.csv", "folder", "a.csv"]), is_file),
            Some(Dropped::Open(paths(&["b.csv", "a.csv"])))
        );
        assert_eq!(
            choose(&paths(&["a.csv"]), is_file),
            Some(Dropped::Open(paths(&["a.csv"])))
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
