//! Measures csview's read core against the performance targets in
//! REQUIREMENTS.md (section 4) on a real file.
//!
//! Usage: cargo run --release --example measure -- <file.csv>

use std::env;
use std::error::Error;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use csview::application::document::Document;
use csview::domain::detect::Overrides;
use csview::domain::index::STRIDE;
use csview::infrastructure::mapped_file::MappedFile;

/// FR: the first screen shows in under 300 ms, whatever the size.
const FIRST_SCREEN_TARGET: Duration = Duration::from_millis(300);
/// Rows on one screen.
const SCREEN: usize = 100;

fn mebibytes(bytes: usize) -> f64 {
    f64::from(u32::try_from(bytes / 1024).unwrap_or(u32::MAX)) / 1024.0
}

fn main() -> Result<(), Box<dyn Error>> {
    let path = env::args().nth(1).ok_or("usage: measure <file.csv>")?;

    let start = Instant::now();
    let source = Arc::new(MappedFile::open(Path::new(&path))?);
    let document = Document::open(source, &Overrides::default())
        .map_err(|_| "the file holds binary data, not CSV")?;
    let first = document
        .rows(0, SCREEN)
        .ok_or("the first rows were not readable")?;
    let first_screen = start.elapsed();

    let progress = loop {
        let progress = document.progress();
        if progress.complete {
            break progress;
        }
        thread::sleep(Duration::from_millis(5));
    };
    let indexed = start.elapsed();
    while document.profiles().is_none() {
        thread::sleep(Duration::from_millis(5));
    }
    let typed = start.elapsed();

    let middle = progress.rows / 2;
    let jump = Instant::now();
    let rows = document
        .rows(middle, SCREEN)
        .ok_or("the middle rows were not readable")?;
    let jump = jump.elapsed();

    let size = mebibytes(progress.bytes_total);
    let seconds = indexed.as_secs_f64();
    let checkpoints = progress.rows / STRIDE + 1;
    let verdict = if first_screen < FIRST_SCREEN_TARGET {
        "ok"
    } else {
        "MISSED"
    };

    println!("file:              {path} ({size:.0} MiB)");
    println!("dialect:           {:?}", document.dialect());
    println!(
        "first screen:      {first_screen:?} for {} rows (target < {FIRST_SCREEN_TARGET:?}: {verdict})",
        first.len()
    );
    println!(
        "full index:        {indexed:?} for {} rows ({:.0} MiB/s)",
        progress.rows,
        size / seconds
    );
    println!("jump to the middle: {jump:?} for {} rows", rows.len());
    println!(
        "column profiles:   {typed:?} ({:.0} MiB/s)",
        size / typed.as_secs_f64()
    );
    for profile in document.profiles().unwrap_or_default() {
        println!("  {:?}, options: {:?}", profile.kind, profile.options);
    }
    println!("ragged rows:       {}", progress.ragged_rows);
    println!(
        "index size:        {checkpoints} checkpoints, {:.2} MiB",
        mebibytes(checkpoints * size_of::<usize>())
    );
    Ok(())
}
