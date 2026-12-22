//! Writing a file so that it is never seen half written.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

use crate::application::ports::Sink;

/// Replaces `path` with `bytes`: they go to a temporary file in the same
/// folder, which is then renamed over `path`. A crash leaves either the old
/// file or the new one, never a mix. Creates the folder when needed.
///
/// # Errors
///
/// When the folder cannot be created or the file cannot be written or
/// renamed. The temporary file is removed on failure.
pub fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = AtomicFile::create(path)?;
    file.write_all(bytes)?;
    Box::new(file).commit()
}

/// A file written in place of `path` (FR-50): what is written goes to a
/// temporary file in the same folder, with the permissions the file at
/// `path` has, and takes its place, by a rename, only on
/// [`Sink::commit`]. Dropped before that, it leaves nothing behind.
#[derive(Debug)]
pub struct AtomicFile {
    path: PathBuf,
    temporary: PathBuf,
    file: Option<BufWriter<File>>,
}

impl AtomicFile {
    /// Starts writing in place of `path`, creating its folder when needed.
    ///
    /// # Errors
    ///
    /// When the folder or the temporary file cannot be created.
    pub fn create(path: &Path) -> io::Result<Self> {
        let folder = folder_of(path);
        fs::create_dir_all(folder)?;
        let mut name = path.file_name().unwrap_or_default().to_os_string();
        name.push(format!(".{}.tmp", std::process::id()));
        let temporary = folder.join(name);
        let file = File::create(&temporary)?;
        let made = Self {
            path: path.to_owned(),
            temporary,
            file: Some(BufWriter::new(file)),
        };
        // Only where permissions are modes: on Windows they are a read-only
        // flag alone, which would only keep the temporary file from being
        // removed, and a read-only file cannot be replaced there anyway.
        if cfg!(unix)
            && let Ok(existing) = fs::metadata(path)
        {
            fs::set_permissions(&made.temporary, existing.permissions())?;
        }
        Ok(made)
    }

    fn writer(&mut self) -> io::Result<&mut BufWriter<File>> {
        self.file
            .as_mut()
            .ok_or_else(|| io::Error::other("the file was already put in place"))
    }

    /// Writes the data out to the disk and puts it in place.
    fn finish(&mut self) -> io::Result<()> {
        let file = self.writer()?;
        file.flush()?;
        file.get_ref().sync_all()?;
        self.file = None;
        fs::rename(&self.temporary, &self.path)?;
        // The rename itself is safe on the disk once the folder is; a folder
        // that cannot be synced still holds the new file.
        if let Ok(folder) = File::open(folder_of(&self.path)) {
            folder.sync_all().ok();
        }
        Ok(())
    }
}

impl Write for AtomicFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.writer()?.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.writer()?.flush()
    }
}

impl Sink for AtomicFile {
    fn commit(mut self: Box<Self>) -> io::Result<()> {
        self.finish()
    }
}

impl Drop for AtomicFile {
    /// What was not put in place goes; once it was, there is nothing
    /// left at the temporary path.
    fn drop(&mut self) {
        self.file = None;
        fs::remove_file(&self.temporary).ok();
    }
}

/// Whether the file at `path` can be written (FR-47): opening it to write
/// changes nothing in it.
#[must_use]
pub fn can_write(path: &Path) -> bool {
    fs::OpenOptions::new().write(true).open(path).is_ok()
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

    fn names_in(folder: &Path) -> io::Result<Vec<std::ffi::OsString>> {
        let mut names = fs::read_dir(folder)?
            .map(|entry| entry.map(|entry| entry.file_name()))
            .collect::<io::Result<Vec<_>>>()?;
        names.sort();
        Ok(names)
    }

    #[test]
    fn nothing_shows_until_it_is_committed() -> io::Result<()> {
        let folder = TempPath::new();
        let path = folder.0.join("data.csv");
        fs::create_dir_all(&folder.0)?;
        fs::write(&path, b"old")?;
        let mut file = AtomicFile::create(&path)?;
        file.write_all(b"new ")?;
        file.write_all(b"data")?;
        file.flush()?;
        assert_eq!(fs::read(&file.temporary)?, b"new data", "flushed");
        assert_eq!(fs::read(&path)?, b"old");
        Box::new(file).commit()?;
        assert_eq!(fs::read(&path)?, b"new data");
        assert_eq!(names_in(&folder.0)?, ["data.csv"]);
        Ok(())
    }

    #[test]
    fn dropped_uncommitted_it_leaves_the_file_as_it_was() -> io::Result<()> {
        let folder = TempPath::new();
        let path = folder.0.join("data.csv");
        fs::create_dir_all(&folder.0)?;
        fs::write(&path, b"old")?;
        let mut file = AtomicFile::create(&path)?;
        file.write_all(b"half")?;
        drop(file);
        assert_eq!(fs::read(&path)?, b"old");
        assert_eq!(names_in(&folder.0)?, ["data.csv"]);
        Ok(())
    }

    #[test]
    #[cfg(unix)]
    fn keeps_the_permissions_of_the_file_it_replaces() -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let folder = TempPath::new();
        let path = folder.0.join("data.csv");
        fs::create_dir_all(&folder.0)?;
        fs::write(&path, b"old")?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640))?;
        write_atomically(&path, b"new")?;
        assert_eq!(fs::metadata(&path)?.permissions().mode() & 0o777, 0o640);
        Ok(())
    }

    #[test]
    fn a_failed_commit_leaves_nothing_behind() -> io::Result<()> {
        let folder = TempPath::new();
        let path = folder.0.join("taken");
        let mut file = AtomicFile::create(&path)?;
        file.write_all(b"data")?;
        fs::create_dir_all(path.join("inside"))?;
        assert!(Box::new(file).commit().is_err());
        assert_eq!(names_in(&folder.0)?, ["taken"]);
        Ok(())
    }

    /// On Linux the folder decides whether a file can be replaced, and the
    /// new one keeps the old one's permissions; Windows refuses to replace
    /// a read-only file, and the save leaves everything as it was.
    #[test]
    fn a_read_only_file_stays_read_only() -> io::Result<()> {
        let folder = TempPath::new();
        let path = folder.0.join("data.csv");
        fs::create_dir_all(&folder.0)?;
        fs::write(&path, b"old")?;
        let mut permissions = fs::metadata(&path)?.permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&path, permissions)?;
        let saved = write_atomically(&path, b"new");
        if cfg!(unix) {
            saved?;
            assert_eq!(fs::read(&path)?, b"new");
        } else {
            assert!(saved.is_err());
            assert_eq!(fs::read(&path)?, b"old");
        }
        assert!(fs::metadata(&path)?.permissions().readonly());
        assert_eq!(names_in(&folder.0)?, ["data.csv"]);
        Ok(())
    }

    /// The file a document is read from stays mapped while it is saved
    /// over (FR-50): the save replaces it, and what was mapped still reads
    /// as it was. On Windows this is what a rename onto an open file has
    /// to allow.
    #[test]
    fn replaces_a_file_that_is_open_and_mapped() -> io::Result<()> {
        use crate::application::ports::ByteSource;
        use crate::infrastructure::mapped_file::MappedFile;

        let folder = TempPath::new();
        let path = folder.0.join("data.csv");
        fs::create_dir_all(&folder.0)?;
        fs::write(&path, b"a,b\n1,2\n")?;
        let mapped = MappedFile::open(&path)?;
        write_atomically(&path, b"a,b\n3,4\n")?;
        assert_eq!(fs::read(&path)?, b"a,b\n3,4\n");
        assert_eq!(mapped.bytes(), b"a,b\n1,2\n");
        assert_eq!(names_in(&folder.0)?, ["data.csv"]);
        Ok(())
    }

    #[test]
    fn tells_a_file_that_can_be_written() -> io::Result<()> {
        let folder = TempPath::new();
        fs::create_dir_all(&folder.0)?;
        let path = folder.0.join("data.csv");
        assert!(!can_write(&path), "no such file");
        fs::write(&path, b"data")?;
        assert!(can_write(&path));
        assert_eq!(fs::read(&path)?, b"data", "left as it was");
        let mut permissions = fs::metadata(&path)?.permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&path, permissions)?;
        assert!(!can_write(&path));
        Ok(())
    }

    #[test]
    fn the_folder_of_a_path() {
        assert_eq!(folder_of(Path::new("/a/b.toml")), Path::new("/a"));
        assert_eq!(folder_of(Path::new("b.toml")), Path::new("."));
    }
}
