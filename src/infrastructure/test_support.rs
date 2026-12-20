//! Helpers shared by the infrastructure tests.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A path under the system's temporary folder, unique to this test run,
/// removed (file or folder) when dropped.
#[derive(Debug)]
pub struct TempPath(pub PathBuf);

impl TempPath {
    pub fn new() -> Self {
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
