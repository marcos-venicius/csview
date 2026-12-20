//! A file mapped into memory, so that only the pages actually read are
//! loaded, however large the file is.

use std::fs::File;
use std::io;
use std::path::Path;

use memmap2::Mmap;

use crate::application::ports::ByteSource;

/// A file's bytes, mapped read-only.
#[derive(Debug)]
pub struct MappedFile {
    /// `None` for an empty file, which cannot be mapped.
    map: Option<Mmap>,
}

impl MappedFile {
    /// Maps the file at `path`.
    ///
    /// # Errors
    ///
    /// When the file cannot be opened or mapped, or is not a regular file.
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{} is not a regular file", path.display()),
            ));
        }
        if metadata.len() == 0 {
            return Ok(Self { map: None });
        }
        Ok(Self {
            map: Some(map(&file)?),
        })
    }
}

impl ByteSource for MappedFile {
    fn bytes(&self) -> &[u8] {
        self.map.as_deref().unwrap_or_default()
    }
}

#[allow(unsafe_code)]
fn map(file: &File) -> io::Result<Mmap> {
    // SAFETY: the mapping is read-only and private to this process. Another
    // process truncating or rewriting the file while it is open can still
    // change or invalidate the bytes under us; that is the usual price of
    // mmap, and FR-52 (reload when the file changes on disk) is how csview
    // answers it.
    unsafe { Mmap::map(file) }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// A path under the system's temporary folder, unique to this test run,
    /// removed when dropped.
    struct TempPath(PathBuf);

    impl TempPath {
        fn new() -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let name = format!("csview-test-{}-{n}", std::process::id());
            Self(std::env::temp_dir().join(name))
        }
    }

    impl Drop for TempPath {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0)
                .or_else(|_| fs::remove_file(&self.0))
                .ok();
        }
    }

    #[test]
    fn maps_the_file_contents() -> io::Result<()> {
        let path = TempPath::new();
        fs::write(&path.0, b"id,name\n1,Ana\n")?;
        let file = MappedFile::open(&path.0)?;
        assert_eq!(file.bytes(), b"id,name\n1,Ana\n");
        Ok(())
    }

    #[test]
    fn an_empty_file_has_no_bytes() -> io::Result<()> {
        let path = TempPath::new();
        fs::write(&path.0, b"")?;
        let file = MappedFile::open(&path.0)?;
        assert_eq!(file.bytes(), b"");
        Ok(())
    }

    #[test]
    fn a_missing_file_is_an_error() {
        let path = TempPath::new();
        let error = MappedFile::open(&path.0).err().map(|error| error.kind());
        assert_eq!(error, Some(io::ErrorKind::NotFound));
    }

    #[test]
    fn a_directory_is_an_error() -> io::Result<()> {
        let path = TempPath::new();
        fs::create_dir(&path.0)?;
        let error = MappedFile::open(&path.0).err();
        assert_eq!(
            error.as_ref().map(io::Error::kind),
            Some(io::ErrorKind::InvalidInput)
        );
        let message = error.map(|error| error.to_string()).unwrap_or_default();
        assert!(message.ends_with("is not a regular file"), "{message}");
        Ok(())
    }
}
