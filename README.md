# csview

<img width="1200" alt="The csview window: tabs, a toolbar, a grid of sales sorted by amount and city, with the active cell and a selection" src="docs/og.png" />

A desktop viewer and editor for CSV files too big for a spreadsheet. `csview
sales.csv` opens a window on a file of tens of millions of rows at once, and
lets you filter, sort, find and edit it with the keys you already know from
Google Sheets.

It does one job, and leaves out everything a spreadsheet carries that a CSV
file cannot hold: no formulas, no formatting, no sheets, no charts. What is
left is fast because of how it reads: the file is mapped into memory rather
than loaded, indexed in the background while the first screen is already up,
and only the rows on screen are ever decoded. Editing never rewrites the file
until you save, and saving writes a new file that replaces the old one only
once it is complete, in the same dialect it was read in.

One Rust binary of about 4.4 MB, for Linux and Windows. It uses the system's
own webview to draw: no browser bundled, no frontend build, and nothing fetched
from the network.

## Why another CSV tool

A CSV file of a few gigabytes is ordinary: an export from a database, a log, a
year of transactions. Spreadsheets refuse it past a million rows, or take
minutes and gigabytes of memory to open it; text editors open it as text,
with no columns to sort or filter; the command line answers one question at a
time. csview sits between them: it opens the file instantly whatever its size,
shows it as a grid, and answers the next question as fast as you can ask it,
while the interface never stops responding.

## Features

- **Opens anything, at once.** The first screen shows in milliseconds,
  however big the file. Indexing runs in the background, with its progress in
  the status bar, and you can scroll, select and search while it runs.
- **Reads the file as it is.** The delimiter (comma, semicolon, tab, pipe or
  another), the quoting, whether the first row is a header, and the encoding
  (UTF-8 with or without BOM, Windows-1252, Latin-1) are detected, and can be
  set by hand for each file, by default in the settings, or on the command
  line. Quoted line breaks and ragged rows are kept as they are.
- **Column types.** Each column is found to be text, a number or a date, in
  Brazilian or American conventions (`1.234,56` or `1,234.56`; day or month
  first), and columns with a few repeated values are offered as a list of
  options. A type can also be set by hand.
- **Filters** on any column, by its values (with how many rows hold each) or by
  a condition: contains, starts with, equals, greater than, between, empty, a
  regular expression. Filters ignore case and accents unless told not to:
  `acao` finds `Ação`.
- **Sorting** by several columns, each by its own type, from the column menu;
  the sort criteria are shown above the grid, where a click turns one around
  and a drag changes their order.
- **Find** (`Ctrl+F`) highlights every match and walks them, "3 of 128";
  **Go to row** (`Ctrl+G`) jumps by row number.
- **Editing**: cells, column titles, rows and columns (insert, delete,
  duplicate, move), copy, cut and paste as TSV with other programs, a block
  pasted over a larger selection fills it, all with undo and redo. Edits are
  kept over the file, not in it, until you save.
- **Saving** in the file's own dialect and encoding, or as another one with
  Save as. A character the file's encoding cannot hold is never lost quietly:
  csview asks what to do.
- **Changes on disk**: a file changed by another program offers to reload,
  and asks first when you have edits of your own.
- **Columns** resized by dragging or fitted to their contents with a double
  click, hidden, and the first one frozen; count and sum of the selected cells
  in the status bar.
- **Tabs**, recent files with their size and when they were last opened, new
  untitled files (`Ctrl+N`), read-only files and `--readonly`, zoom per file,
  drag and drop.
- **Light and dark themes** (Sereno), following the system or chosen, and the
  interface in English or Brazilian Portuguese.
- **The keys of Google Sheets**: arrows, `Ctrl`+arrows to the edge of the
  data, `Shift` to select, `F2` or typing to edit, `Ctrl+Space` and
  `Shift+Space` for whole columns and rows. `F1` lists every shortcut.

## Screenshots

| Filtering a column by its values                                                                                      | Finding across the file, accents ignored                                                                  |
| --------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------- |
| <img alt="The column menu filtering the city column by values, with the count of each" src="docs/shots/filter.png" /> | <img alt="Find highlighting every Belém for belem, 3 of 3,332,992" src="docs/shots/find.png" />           |
| **Editing a cell, its column's options offered**                                                                      | **The column title menu: insert, duplicate, hide, freeze**                                                |
| <img alt="A name cell being edited, with the column's names offered in a list" src="docs/shots/edit.png" />           | <img alt="The menu of the city column's title, the whole column selected" src="docs/shots/columns.png" /> |

## The numbers

Measured with the project's own tools (see "Development") on a file of 20
million rows and 1.2 GB, made by its generator with quoted fields, line breaks
inside fields, accented text and ragged rows; on a laptop with an Intel Core
i7-1355U and 16 GB of memory, the file in the system's cache.

| What                                   | Time      |
| -------------------------------------- | --------- |
| First screen of 100 rows               | 2.6 ms    |
| Index of all 20 million rows           | 2.0 s     |
| A screen from the middle of the file   | 0.08 ms   |
| Types and option lists of every column | 4.1 s     |
| Sorting all rows by one column         | 2.9–8.8 s |
| Sorting by two columns                 | 5.8 s     |
| A screen of sorted rows                | < 10 ms   |

The index of those 20 million rows takes 0.15 MB: a checkpoint every 1,024
rows, from which a row is reached by a short scan. The targets csview is held
to are in `REQUIREMENTS.md` (section 4): any size up to 5 GB and about 50
million rows, the first screen in under 300 ms, and scrolling that never
freezes.

## Install

### Download

Every release carries ready builds, the newest always at the same addresses:

| System  | Download                                                                                                            | What it is                                    |
| ------- | ------------------------------------------------------------------------------------------------------------------- | --------------------------------------------- |
| Windows | [csview-setup-x64.exe](https://github.com/marcos-venicius/csview/releases/latest/download/csview-setup-x64.exe)     | The installer: the usual way on Windows       |
| Windows | [csview-windows-x64.exe](https://github.com/marcos-venicius/csview/releases/latest/download/csview-windows-x64.exe) | The program alone, to run from anywhere       |
| Linux   | [csview-linux-x64](https://github.com/marcos-venicius/csview/releases/latest/download/csview-linux-x64)             | The program alone, for x64 with WebKitGTK 4.1 |

All the versions, and what changed in each, are on the
[releases page](https://github.com/marcos-venicius/csview/releases).

### Windows

Windows 10 or 11, on x64 or on ARM64. The window is WebView2, which comes with
Windows; there is nothing else to install.

Run the installer. It installs for you alone, with no administrator, under
`%LOCALAPPDATA%\Programs\csview`, with a Start menu entry, an uninstaller, and
csview in the Open with menu of CSV and TSV files. Windows lets no installer
pick the default app: choose csview once with "Always" and a double click
opens it from then on. Uninstall it from Settings, under Apps, like any other.

### Linux

**The downloaded program** needs WebKitGTK 4.1, which most desktops already
have (it is what GNOME's own apps use). Make it executable and put it on your
`PATH`:

```sh
sudo apt install libwebkit2gtk-4.1-0
chmod +x csview-linux-x64
mv csview-linux-x64 ~/.local/bin/csview
csview sales.csv
```

That is the program alone: no launcher entry and no Open with. For those,
install from source.

**From source**, in one step. To build, WebKitGTK's development files, and
Rust through [rustup](https://rustup.rs): the repository pins its version,
which rustup fetches by itself.

```sh
sudo apt install libwebkit2gtk-4.1-dev libsoup-3.0-dev libdbus-1-dev pkg-config
git clone https://github.com/marcos-venicius/csview.git
cd csview
./install.sh
```

`install.sh` builds in release mode and installs the binary, its icon and a
desktop entry under `~/.local`, or wherever `PREFIX` says. csview is then in
the launcher and in the Open with menu of CSV and TSV files. `./uninstall.sh`
takes it all away again, keeping your settings.

### Building by hand

On either system, with Rust installed:

```sh
cargo build --release
target/release/csview sales.csv
```

## Usage

```
csview [options] [file ...]

  --delimiter <c>         Use this delimiter: , ; \t | or another character
  --encoding <name>       Use this encoding: utf-8, windows-1252 or latin-1
  --no-header             The first row is data, not a header
  --readonly              Open without allowing edits
  -f, --foreground        Stay attached to the terminal
  -h, --help              Show this help
  -V, --version           Show the version
```

`csview sales.csv` opens the file and hands the terminal back at once: the
window stays open when the terminal closes. Several files open in tabs of one
window. With no file, csview opens on its start screen: open a file, start a
new one, drop one on the window, or pick one of the recent files.

Mistakes on the command line are reported before the window opens, with a
non-zero exit code. The options given there win over the settings, and a
file's own choices, made in its File options panel, win over both.

Settings are kept in `~/.config/csview/config.toml`, and the recent files,
their zoom and the window's size in `~/.local/state/csview/`; on Windows, under
`%APPDATA%\csview` and `%LOCALAPPDATA%\csview`.

## Keyboard shortcuts

`F1` in the window, and `csview --help`, list all of them. The ones used most:

| Keys                             | Does                                           |
| -------------------------------- | ---------------------------------------------- |
| Arrows, `Tab`, `PgUp` / `PgDn`   | Move the active cell                           |
| `Ctrl`+arrows                    | Go to the edge of the data                     |
| `Ctrl+Home` / `Ctrl+End`         | First or last cell                             |
| `Shift`+arrows                   | Extend the selection                           |
| `Shift+Space` / `Ctrl+Space`     | Select whole rows / whole columns              |
| `Ctrl+A`                         | Select all                                     |
| `F2`, `Enter` or typing          | Edit the cell                                  |
| `Alt+Enter` / `Ctrl+Enter`       | New line in the cell                           |
| `Delete`                         | Clear the cells                                |
| `Ctrl+C` / `Ctrl+X` / `Ctrl+V`   | Copy, cut, paste                               |
| `Ctrl+Alt+=` / `Ctrl+Alt+-`      | Insert / delete rows (or columns, if selected) |
| `Ctrl+D`                         | Duplicate the selected rows                    |
| `Ctrl+Z` / `Ctrl+Shift+Z`        | Undo / redo                                    |
| `Alt+↓`                          | Column menu: filter, sort, type                |
| `Ctrl+Shift+L`                   | Clear filters                                  |
| `Ctrl+F` / `Ctrl+G`              | Find / go to row                               |
| `Ctrl+N` / `Ctrl+O`              | New file / open a file                         |
| `Ctrl+S` / `Ctrl+Shift+S`        | Save / save as                                 |
| `Ctrl+R`                         | Reload from disk                               |
| `Ctrl+T` / `Ctrl+W` / `Ctrl+Tab` | New tab / close tab / next tab                 |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0`   | Zoom in / out / back to 100%                   |
| `Ctrl+,`                         | Settings                                       |

## How it works

csview is one Rust binary on [tao](https://github.com/tauri-apps/tao) and
[wry](https://github.com/tauri-apps/wry): a native window holding the system's
webview (WebKitGTK on Linux, WebView2 on Windows), which draws the page. The
page's HTML, CSS, JS and fonts are compiled into the binary and served to the
webview over a `csview://` scheme of its own. Rust does all the work; the page
only draws what Rust sends it and forwards what you do.

```
presentation    the window, the webview, the messages to and from the page,
     |          and the page itself
application     use cases: open, filter, sort, find, edit, save, settings;
     |          background work, its progress and cancellation
domain          the model and its rules: dialect, row index, edits, filter and
     ^          sort, types. No I/O, no UI
infrastructure  the memory-mapped file, the atomic writer, the settings files,
                the file watcher
```

- **Mapped, not loaded.** The file is mapped into memory, so the operating
  system reads only the pages that are touched, and a 5 GB file costs little
  more memory than a small one.
- **A sparse index.** A field in quotes can hold a line break, so a row
  cannot be found by looking for line ends from the middle of the file. One
  pass in the background, from start to end, notes where every 1,024th row
  starts; reaching any row is then a jump to the checkpoint before it and a
  scan of at most 1,023 rows. The scrollbar starts from an estimate and
  settles when the pass ends.
- **A virtual grid.** The page holds only the rows and columns in view, plus
  a margin, and asks Rust for the next ones as you scroll; twenty million rows
  scroll like twenty.
- **Edits on top.** Changes are kept as a layer over the mapped file: cells
  changed, rows and columns added, removed or moved. Undo walks that layer
  back. Nothing touches the file until you save.
- **Saving is atomic.** The file is written in full to a new file beside the
  old one, in the same dialect and encoding, synced to the disk, and only then
  renamed over it: a crash leaves the old file or the new one, never half of
  each.
- **Everything slow runs in the background**: indexing, the column types,
  filters, sorts, value counts, copying a huge selection and saving, each with
  its progress in the status bar, and each cancelled by the next change.

## Dependencies

Each one carries its reason in `Cargo.toml`:

| Crate                               | Why                                                           |
| ----------------------------------- | ------------------------------------------------------------- |
| `tao`, `wry`                        | The window and the webview inside it.                         |
| `csv-core`                          | Splits bytes into records and fields, with no allocation.     |
| `memmap2`                           | Maps the file into memory.                                    |
| `encoding_rs`                       | Decodes Windows-1252 and Latin-1 files.                       |
| `regex`                             | The regular expression filter.                                |
| `unicode-normalization`             | Separates letters from accents, so filters can ignore them.   |
| `notify`                            | Tells when an open file changes on disk.                      |
| `serde`, `serde_json`, `toml`       | The page's messages, the translations and the settings files. |
| `libc` (Linux)                      | Hands the terminal back at once.                              |
| `gtk` (Linux)                       | The desktop's file chooser, clipboard and window size.        |
| `windows-sys` (Windows)             | The file dialogs, the clipboard and the console.              |
| `winresource` (Windows, build only) | Puts the icon into the `.exe`.                                |

## Development

`REQUIREMENTS.md` says what csview does, `CLAUDE.md` how to work on it, and
`progress.csv` what is done and what is left. Every change is tested, its tests
proven by mutation testing, and formatted and linted at pinned versions;
`scripts/check.sh` runs all of it, and the same checks run on every pull
request, on Linux and on Windows. `CHANGELOG.md` records what changed in each
version.

The performance numbers above come from two development tools:

```sh
cargo run --release --example generate -- 20000000 target/perf/20m.csv
cargo run --release --example measure -- target/perf/20m.csv
```

The npm packages are for development only, and nothing from them reaches the
binary:

| Package                       | Why                                                                       |
| ----------------------------- | ------------------------------------------------------------------------- |
| `@biomejs/biome`              | Formats and lints the JS, CSS, HTML, JSON, Markdown and SVG.              |
| `@stryker-mutator/core`       | Mutation testing of the page's JS modules (see `CLAUDE.md`).              |
| `@stryker-mutator/tap-runner` | Lets Stryker run the `node --test` suite, so no test framework is needed. |

## License

MIT; see `LICENSE`.
