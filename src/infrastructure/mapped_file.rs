//! A file mapped into memory, so that only the pages actually read are
//! loaded, however large the file is.

use std::fs::{self, File, Metadata};
use std::io;
use std::path::Path;

use memmap2::Mmap;

use crate::application::disk::Stamp;
use crate::application::ports::ByteSource;

/// A file's bytes, mapped read-only.
#[derive(Debug)]
pub struct MappedFile {
    /// `None` for an empty file, which cannot be mapped.
    map: Option<Mmap>,
    /// The file mapped, as the file system said when it was opened.
    stamp: Stamp,
}

impl MappedFile {
    /// Maps the file at `path`.
    ///
    /// # Errors
    ///
    /// When the file cannot be opened or mapped, or is not a regular file.
    pub fn open(path: &Path) -> io::Result<Self> {
        // Asked before opening: Windows will not open a folder as a file,
        // and would only say that access is denied.
        if !fs::metadata(path)?.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{} is not a regular file", path.display()),
            ));
        }
        let file = File::open(path)?;
        let metadata = file.metadata()?;
        let stamp = stamp_of(&metadata);
        if metadata.len() == 0 {
            return Ok(Self { map: None, stamp });
        }
        Ok(Self {
            map: Some(map(&file)?),
            stamp,
        })
    }

    /// The file mapped, as the file system said when it was opened: what a
    /// change on disk is told from (FR-52).
    #[must_use]
    pub fn stamp(&self) -> Stamp {
        self.stamp
    }
}

/// The file at `path` as the file system says it is now, or none when there
/// is no file there (FR-52).
#[must_use]
pub fn stamp(path: &Path) -> Option<Stamp> {
    fs::metadata(path)
        .ok()
        .filter(Metadata::is_file)
        .map(|metadata| stamp_of(&metadata))
}

fn stamp_of(metadata: &Metadata) -> Stamp {
    Stamp {
        id: file_id(metadata),
        len: metadata.len(),
        modified: metadata.modified().ok(),
    }
}

/// The file's identity on its device: a file saved through a rename is
/// another one, even with the same length and time. Where there is no
/// stable identity, the length and the time tell changes apart. One
/// function for both, so that no part of it goes uncompiled, and untested,
/// on the platform the tests run on.
fn file_id(metadata: &Metadata) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        metadata.ino()
    }
    #[cfg(not(unix))]
    {
        let _ = metadata;
        0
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

    use super::*;
    use crate::infrastructure::test_support::TempPath;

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
    fn the_file_mapped_is_stamped_as_the_disk_has_it() -> io::Result<()> {
        let path = TempPath::new();
        fs::write(&path.0, b"id\n1\n")?;
        let file = MappedFile::open(&path.0)?;
        assert_eq!(file.stamp().len, 5);
        assert!(file.stamp().modified.is_some());
        assert_eq!(stamp(&path.0), Some(file.stamp()), "unchanged");
        // Saved through a rename, as editors do: another file.
        let other = TempPath::new();
        fs::write(&other.0, b"id\n2\n")?;
        fs::rename(&other.0, &path.0)?;
        let now = stamp(&path.0).expect("a file");
        assert_eq!(now.len, 5);
        // Only Linux gives a file an identity; Windows goes by the length
        // and the time.
        if cfg!(unix) {
            assert_ne!(now.id, file.stamp().id);
        }
        fs::write(&path.0, b"")?;
        assert_eq!(MappedFile::open(&path.0)?.stamp(), stamp(&path.0).unwrap());
        assert_eq!(stamp(&path.0).map(|stamp| stamp.len), Some(0));
        fs::remove_file(&path.0)?;
        assert_eq!(stamp(&path.0), None);
        Ok(())
    }

    #[test]
    fn a_folder_has_no_stamp() -> io::Result<()> {
        let path = TempPath::new();
        fs::create_dir(&path.0)?;
        assert_eq!(stamp(&path.0), None);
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
