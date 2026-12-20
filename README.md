# csview

A desktop viewer and editor for very large CSV files, for Linux. `csview file.csv` opens a
window and hands the terminal back; it also runs from the desktop like any other app.
What it must do is in `REQUIREMENTS.md`; how to work on it is in `CLAUDE.md`.

## Building

```sh
cargo build --release
target/release/csview file.csv
```

`csview --help` lists the options and the keyboard shortcuts.

## Development tooling

The Rust dependencies carry their reasons in `Cargo.toml`. The npm packages are for
development only, and nothing from them reaches the binary:

| Package                       | Why                                                                       |
| ----------------------------- | ------------------------------------------------------------------------- |
| `@biomejs/biome`              | Formats and lints the JS, CSS, HTML, JSON, Markdown and SVG.              |
| `@stryker-mutator/core`       | Mutation testing of the page's JS modules (see `CLAUDE.md`).              |
| `@stryker-mutator/tap-runner` | Lets Stryker run the `node --test` suite, so no test framework is needed. |

`scripts/check.sh` runs every check; see "Definition of done" in `CLAUDE.md`.
