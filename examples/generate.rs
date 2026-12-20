//! Writes a large CSV file for measuring csview, with the awkward parts real
//! files have: quoted fields holding the delimiter, line breaks and doubled
//! quotes, accented text, and a few ragged rows.
//!
//! Usage: cargo run --release --example generate -- <rows> <output> [delimiter]
//!
//! The same arguments always produce the same file.

use std::env;
use std::error::Error;
use std::fs::File;
use std::io::{BufWriter, Write};

const NAMES: [&str; 8] = [
    "Ana",
    "Bia",
    "João",
    "Márcia",
    "Zé",
    "Conceição",
    "Luís",
    "Íris",
];
const CITIES: [&str; 6] = [
    "São Paulo, SP",
    "Belém, PA",
    "Rio de Janeiro, RJ",
    "Curitiba; PR",
    "Goiânia | GO",
    "Florianópolis, SC",
];

/// splitmix64: small, fast and deterministic.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        let index = usize::try_from(self.below(items.len() as u64)).unwrap_or_default();
        items[index]
    }
}

/// Quotes `field` when it holds the delimiter, a quote or a line break.
fn quoted(field: &str, delimiter: char) -> String {
    if field.contains([delimiter, '"', '\n', '\r']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_owned()
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let (Some(rows), Some(output)) = (args.first(), args.get(1)) else {
        return Err("usage: generate <rows> <output> [delimiter]".into());
    };
    let rows: u64 = rows.parse()?;
    let delimiter = args.get(2).and_then(|d| d.chars().next()).unwrap_or(',');
    let mut out = BufWriter::with_capacity(1 << 20, File::create(output)?);
    let mut random = Random(rows);
    let d = delimiter;

    writeln!(out, "id{d}name{d}city{d}amount{d}date{d}notes")?;
    for id in 0..rows {
        let name = random.pick(&NAMES);
        let city = quoted(random.pick(&CITIES), d);
        let amount = format!("{}.{:02}", random.below(100_000), random.below(100));
        let date = format!(
            "2026-{:02}-{:02}",
            1 + random.below(12),
            1 + random.below(28)
        );
        let notes = match random.below(50) {
            0 => quoted("first line\nsecond line", d),
            1 => quoted("said \"hello\" twice", d),
            _ => format!("note {}", random.below(1_000_000)),
        };
        if id % 1000 == 999 {
            // A ragged row: the last column is missing.
            writeln!(out, "{id}{d}{name}{d}{city}{d}{amount}{d}{date}")?;
        } else {
            writeln!(out, "{id}{d}{name}{d}{city}{d}{amount}{d}{date}{d}{notes}")?;
        }
    }
    out.flush()?;
    Ok(())
}
