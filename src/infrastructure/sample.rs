//! Reading the start of a file, to look at it before opening it.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

/// Up to `len` bytes from the start of the file at `path`.
///
/// # Errors
///
/// When the file cannot be opened or read.
pub fn read_start(path: &Path, len: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(u64::try_from(len).unwrap_or(u64::MAX))
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::infrastructure::test_support::TempPath;

    #[test]
    fn reads_up_to_the_limit() -> io::Result<()> {
        let path = TempPath::new();
        fs::write(&path.0, b"id,name\n1,Ana\n")?;
        assert_eq!(read_start(&path.0, 7)?, b"id,name");
        assert_eq!(read_start(&path.0, 1000)?, b"id,name\n1,Ana\n");
        assert_eq!(read_start(&path.0, 0)?, b"");
        Ok(())
    }

    #[test]
    fn a_missing_file_is_an_error() {
        let path = TempPath::new();
        assert!(read_start(&path.0, 10).is_err());
    }
}
