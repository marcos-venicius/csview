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
use csview::application::scan::Overlay;
use csview::application::settings::Language;
use csview::domain::detect::Overrides;
use csview::domain::index::STRIDE;
use csview::domain::sort::{Criterion, Direction};
use csview::infrastructure::mapped_file::MappedFile;
use csview::presentation::choices::collation;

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
    measure_sorts(&document);
    Ok(())
}

/// Sorts by every column on its own, then by the first two together, and
/// reads a screen of the sorted rows.
fn measure_sorts(document: &Document) {
    let profiles = document.profiles().unwrap_or_default();
    let criterion = |column: usize, direction| Criterion {
        column,
        direction,
        collation: collation(profiles[column].kind, Language::PtBr),
    };
    let mut sorts: Vec<Vec<Criterion>> = (0..profiles.len())
        .map(|column| vec![criterion(column, Direction::Ascending)])
        .collect();
    if profiles.len() > 3 {
        sorts.push(vec![
            criterion(2, Direction::Ascending),
            criterion(3, Direction::Descending),
        ]);
    }
    for criteria in sorts {
        let columns: Vec<usize> = criteria.iter().map(|criterion| criterion.column).collect();
        let start = Instant::now();
        let sorting = document.sort(None, criteria, Overlay::default());
        while !sorting.progress().complete {
            thread::sleep(Duration::from_millis(5));
        }
        let sorted = start.elapsed();
        let order = sorting.order().unwrap_or_default();
        let screen: Vec<(usize, usize)> = order
            .iter()
            .skip(order.len() / 2)
            .take(SCREEN)
            .map(|&row| (row as usize, 1))
            .collect();
        let read = Instant::now();
        let rows = document.rows_in(&screen).map_or(0, |rows| rows.len());
        println!(
            "sort by {columns:?}:  {sorted:?}; a screen of {rows} sorted rows in {:?}",
            read.elapsed()
        );
    }
}
