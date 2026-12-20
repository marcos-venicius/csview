//! Writing a file so that it is never seen half written.

use std::fs;
use std::io;
use std::path::Path;

/// Replaces `path` with `bytes`: they go to a temporary file in the same
/// folder, which is then renamed over `path`. A crash leaves either the old
/// file or the new one, never a mix. Creates the folder when needed.
///
/// # Errors
///
/// When the folder cannot be created or the file cannot be written or
/// renamed. The temporary file is removed on failure.
pub fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let folder = folder_of(path);
    fs::create_dir_all(folder)?;
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.tmp", std::process::id()));
    let temporary = folder.join(name);
    let written = fs::write(&temporary, bytes).and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        fs::remove_file(&temporary).ok();
    }
    written
}

/// The folder `path` is in; the current one for a bare file name.
fn folder_of(path: &Path) -> &Path {
    path.parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::test_support::TempPath;

    #[test]
    fn writes_into_a_new_folder() -> io::Result<()> {
        let folder = TempPath::new();
        let path = folder.0.join("a").join("b.toml");
        write_atomically(&path, b"one")?;
        assert_eq!(fs::read(&path)?, b"one");
        Ok(())
    }

    #[test]
    fn replaces_an_existing_file_and_leaves_nothing_behind() -> io::Result<()> {
        let folder = TempPath::new();
        let path = folder.0.join("state.toml");
        write_atomically(&path, b"old")?;
        write_atomically(&path, b"new")?;
        assert_eq!(fs::read(&path)?, b"new");
        let names: Vec<_> = fs::read_dir(&folder.0)?
            .map(|entry| entry.map(|entry| entry.file_name()))
            .collect::<io::Result<_>>()?;
        assert_eq!(names, ["state.toml"]);
        Ok(())
    }

    #[test]
    fn a_failed_rename_removes_the_temporary_file() -> io::Result<()> {
        let folder = TempPath::new();
        // A non-empty folder where the file should go: the rename fails.
        let path = folder.0.join("taken");
        fs::create_dir_all(path.join("inside"))?;
        assert!(write_atomically(&path, b"data").is_err());
        let names: Vec<_> = fs::read_dir(&folder.0)?
            .map(|entry| entry.map(|entry| entry.file_name()))
            .collect::<io::Result<_>>()?;
        assert_eq!(names, ["taken"]);
        Ok(())
    }

    #[test]
    fn the_folder_of_a_path() {
        assert_eq!(folder_of(Path::new("/a/b.toml")), Path::new("/a"));
        assert_eq!(folder_of(Path::new("b.toml")), Path::new("."));
    }
}
