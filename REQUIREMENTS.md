# csview — Requirements (v1)

A light, fast desktop CSV viewer and editor, built for very large files. It opens from the
command line or as an application. Clean, minimalist look in the style of Google Sheets.
Linux only in this version.

Both the application and the binary are called **`csview`**.

---

## 1. Stack and platform

- **NFR-01** A single Rust binary using **tao + wry** (the same base as `mark`). No bundled
  browser and no frontend build step: CSS, JS and fonts are compiled into the binary.
- **NFR-02** The grid is drawn in HTML/CSS and **virtualized** in JS. Rust handles reading,
  indexing, filtering, sorting and saving, and sends the page only the visible rows (plus
  a margin).
- **NFR-03** Target platforms: Linux, tested on Wayland (COSMIC), and Windows (NFR-12).
  macOS will not be ported by the maintainer: a port contributed by someone else is
  welcome, and no architectural decision should stand in its way.
- **NFR-04** Distribution: binary + `install.sh`, which builds csview and installs the
  binary, the `.desktop` file, the icon and the association with the `text/csv` MIME type
  (and `text/tab-separated-values`), so the app shows up in the launcher and in "Open
  with". It installs under `~/.local` unless `PREFIX` says otherwise, and the `.desktop`
  file runs the binary by its absolute path. `uninstall.sh` removes what it installed,
  keeping the settings and recent files.
- **NFR-04a** Icon: `assets/csview.svg` (256×256), a white comma on the `mark` blue
  (`#1f6feb`). It follows the rules of the `mark` icon: flat, no gradient or shadow, just
  one `<rect>` and one `<path>`. The PNG for the `.desktop` file and the `.ico` for
  Windows (NFR-12), which holds the sizes 16 to 256, are drawn from the SVG by
  `scripts/icons.sh` and kept in the repository, so building and installing need no
  image tool.
- **NFR-05** Every new dependency needs an explicit reason, as in `mark`.
- **NFR-05a** License: MIT, the same as `mark`, in `LICENSE` at the root and declared in
  `Cargo.toml`. The Windows `.exe` names it in its properties (NFR-12).
- **NFR-11** **Checks in the repository**, which every change passes (how to work with
  them is in `CLAUDE.md`):
  - a `commit-msg` hook that enforces Conventional Commits and refuses AI attribution,
    with its own tests and mutation run;
  - formatters and linters for every language, strict and at pinned versions: `rustfmt`
    and `clippy` for Rust, Biome for JS, CSS, HTML, JSON and Markdown, `shfmt` and
    `shellcheck` for shell;
  - `scripts/check.sh`, which runs all of them, the tests, and mutation testing scoped to
    what changed.
- **NFR-12** **Windows**, in the same form as `mark`:
  - csview runs on Windows 10 and later (x64, and ARM64 through emulation) with the same
    features. The `.exe` needs nothing but Windows itself: the C runtime is linked in, the
    WebView2 loader is static, it is a GUI-subsystem program, and it carries its icon
    (`assets/csview.ico`, drawn from the SVG), which its window shows in the title bar
    and the taskbar.
  - The page and its files (scripts, styles, fonts, images) come from the binary, at an
    address that differs by system: `csview://localhost/` on Linux, where WebKitGTK loads
    csview's own scheme, and `http://csview.localhost/` on Windows, where WebView2 does
    not load a scheme of its own and wry serves it as that host. The page's Content
    Security Policy names both origins (`csview:` and `http://csview.localhost`) in each
    directive that loads a file, and nothing else: missing the Windows one leaves a
    window with no styles and no scripts, which no Linux run shows. Tests check the
    address on each system and that the policy names both origins.
  - An Inno Setup installer, `csview-setup-x64.exe`, installs for the current user only,
    with no administrator prompt: under `%LOCALAPPDATA%\Programs\csview`, with a Start
    Menu entry, an uninstaller, and csview in "Open with" for `.csv` and `.tsv` files
    without taking over the default application, which the user picks once. The installer
    speaks English and Brazilian Portuguese, following Windows' language.
  - Started from a terminal, csview never holds it, being a GUI program (FR-01);
    `--help`, `--version` and the errors before the window opens are printed in the
    console it was started from. `--foreground` changes nothing there.
  - The settings are kept in `%APPDATA%\csview\config.toml` and the state (recent files,
    zoom, window size) in `%LOCALAPPDATA%\csview\` (FR-62).
  - The open and save dialogs are Windows' own, with the same CSV and TSV filter as on
    Linux. Copied cells stay on the clipboard once csview has closed, which Windows does
    by itself (FR-44).
  - The port is checked by the pipeline (NFR-13) on a Windows machine: the tests pass,
    it builds, runs `csview --version`, and reads the `.exe`'s headers for the runtime,
    the loader, the subsystem and the icon. The installer is built too, and the binary
    and the installer are kept with each run for 1 day, so that a pull request can be
    tried on Windows before it is merged.
  - The project website's install section offers Linux and Windows, Windows through the
    latest release's downloads.
- **NFR-13** **Continuous integration and releases**, in the same form as `mark`, on
  GitHub Actions:
  - On every push to `main`, the repository's checks (NFR-11) run on Linux, as
    `scripts/check.sh --no-mutants` (mutation testing, scoped to a change, stays a local
    step before committing), on Ubuntu 26.04, whose `shfmt` and `shellcheck` the
    repository pins, and the Windows build and its checks run on Windows. Both run on
    every pull request too. A change that only touches Markdown files at the
    root, `LICENSE`, `.gitignore` or the website (`docs/`) does not run the Windows
    build.
  - Versions follow Semantic Versioning, written in `Cargo.toml`. Changes are recorded in
    `CHANGELOG.md` under `## Unreleased` as they are made. A release, made only when the
    user asks for it, renames that heading to `## X.Y.Z — YYYY-MM-DD`, sets the version
    in `Cargo.toml` and on the website, commits `chore(release): X.Y.Z` and tags it
    `vX.Y.Z`.
  - Pushing the tag publishes the release on GitHub, marked as the latest: the pipeline
    refuses a tag that disagrees with the version the binary reports or that has no
    section in `CHANGELOG.md`, takes that section as the release notes, and attaches the
    Linux binary (`csview-linux-x64`, built on Ubuntu 24.04 so that it runs there and on
    newer systems with WebKitGTK 4.1), the Windows binary (`csview-windows-x64.exe`) and
    the Windows installer (`csview-setup-x64.exe`).

## 2. Command line

- **FR-01** `csview file.csv` opens a window with the file and frees the terminal right
  away. The window stays open even if the terminal is closed. Invalid arguments are
  reported before that, with a non-zero exit code. `--foreground` keeps the process
  attached to the terminal.
- **FR-02** `csview a.csv b.csv` opens the files in **tabs** in the same window.
- **FR-03** `csview` with no arguments opens the start screen: an "Open file" button, a
  "New file" button (FR-65), a drag-and-drop area and the list of **recent files** (the
  last 10).
- **FR-04** Flags:
  - `--delimiter <c>`: forces the delimiter (`,` `;` `\t` `|` or another character)
  - `--encoding <utf-8|windows-1252|latin-1>`: forces the encoding
  - `--no-header`: the first row is data, not a header
  - `--readonly`: opens without allowing edits
  - `--foreground`, `--help`, `--version`
- **FR-05** Reading from stdin (`csview -`) **is out of scope for v1**.

## 3. Tabs

They work as in `mark`:

- **FR-06** A window has several tabs, one per file, in a strip at the top, above the
  toolbar. `Ctrl+T` (or the `+` after the last tab) opens an empty tab with the start
  screen.
- **FR-07** Clicking a tab shows it. The `×`, the middle mouse button or `Ctrl+W` close
  it. Closing the last tab leaves the window open on the start screen.
- **FR-08** Tabs can be dragged to reorder them. Right-clicking offers: close, close
  others, close tabs to the right, close tabs to the left and close all.
- **FR-09** Opening (through the file picker or by dragging) a file that is already in a
  tab brings that tab to the front instead of opening a second one. Files dropped on the
  window open each in a tab, in the order dropped; anything dropped with them that is
  not a file (a folder) is left alone, and a drop with no file says so in the status
  bar.
- **FR-10** Running `csview` again in the terminal opens its own window.
- **FR-11** **Unlike `mark`:** each tab keeps its state alive in Rust (index, filters,
  sorting, pending edits, undo history, scroll position, selection, widths and
  frozen/hidden columns). Switching tabs does not reread the file.
- **FR-12** A tab with unsaved changes shows an indicator (`●`). Closing that tab, or the
  window while it has tabs in that state, asks for confirmation: Save / Discard / Cancel.

## 4. Performance and large files

| Metric               | Target                                                     |
| -------------------- | ---------------------------------------------------------- |
| Supported size       | up to 5 GB / ~50 million rows                              |
| First visible screen | < 300 ms, regardless of size                               |
| Scrolling            | 60 fps, without freezing during indexing or filtering      |
| Memory               | interface + sparse index; the file is never loaded in full |

- **NFR-06** The file is read through **mmap**. Only the part that will appear on screen
  is decoded.
- **NFR-07** The **row index is sparse**, with a checkpoint every N rows. To reach a row,
  the app jumps to the nearest checkpoint and scans from there.
- **NFR-08** Indexing runs **in the background, in a single pass from start to end**:
  since a quoted field can contain a line break, reading cannot start from the middle of
  the file. While indexing runs:
  - the first screen appears right away;
  - the status bar shows "Indexing… 42%";
  - the scrollbar uses an estimated row count and corrects itself when indexing finishes;
  - scrolling past the part already indexed waits for indexing to get there, without
    freezing the interface.
- **NFR-09** Filtering, sorting, distinct value counts and saving run in the background,
  with progress and cancellation. Changing the filter or the sort cancels the previous
  operation.
- **NFR-10** The project includes a generator of large test CSVs (with quoted fields,
  line breaks inside fields, accented characters and ragged rows) and measures the
  targets above.

## 5. CSV format

- **FR-13** **Automatic delimiter detection** among `,` `;` `\t` and `|`. It can be
  changed manually from the interface, which reopens the file with the new delimiter.
- **FR-14** **Automatic encoding detection**: UTF-8 (with or without BOM) and
  Windows-1252/Latin-1. It can be changed manually.
- **FR-15** **Header detected automatically**, with a "First row is header" option to
  toggle it. Without a header, columns are named A, B, C… as in Sheets.
- **FR-16** Full quoting support (RFC 4180): delimiter, doubled quotes and line breaks
  inside quoted fields. CRLF and LF.
- **FR-17** **Rows with a different number of columns:** missing cells show as empty and
  extra ones go into additional untitled columns. A discreet notice in the status bar says
  how many rows are ragged. Nothing is fixed automatically.
- **FR-18** **Values are never reformatted for display:** what is in the file is what
  appears. Inferred types (number, date), recognised in both Brazilian and American
  formats (`1.234,56` and `1,234.56`), are used only to:
  - right-align numbers;
  - enable numeric and date operators in filters;
  - sort numerically or chronologically.
- **FR-69** **Columns with fixed options.** A column whose values are a few, each used
  again and again (a status, a state, a category), is found in the same whole-file scan
  as the types (FR-18): it has at most 50 distinct non-blank values, and at least 10
  times as many non-blank cells as distinct values, so a short column of names, all
  different, is not one. It does not depend on the type: a number column can have fixed
  options too. Such a column shows an icon before its title, its filter opens on the
  values list (FR-21), and editing one of its cells offers the options in a list that
  follows what is typed, while any text is still accepted (FR-33).
- **FR-19** **Saving preserves the original dialect**: delimiter, encoding, BOM, line
  endings and quotes only where needed. "Save as" allows changing the delimiter and the
  encoding.
- **FR-20** A binary or non-CSV file is rejected with a clear message, without freezing.

## 6. Filters

- **FR-21** **Every column can be filtered.** Filters on different columns are combined
  with **AND**. There is no global search as a filter: to search across all columns there
  is Find (FR-31).
- **FR-22** The column menu (click the icon in the header or `Alt+↓`) offers:
  - **Filter by condition:**
    - text: contains, does not contain, equals, not equal, starts with, ends with, empty,
      not empty
    - numbers and dates (when the column is inferred as such): `>` `<` `≥` `≤` `=` `≠` and
      "between"
    - regex, as an advanced option
  - **Filter by values:** the checkbox list of distinct values with their counts, with a
    search inside the list and "select all/none". The list goes up to **10,000 distinct
    values**; above that, it shows a notice and suggests filtering by condition.
- **FR-23** By default, **filters ignore case and accents** ("acao" matches "Ação"). A
  setting in the menu makes them case- and accent-sensitive.
- **FR-24** Filtered columns show a highlighted filter icon in the header. There is a
  "Clear all filters" action.
- **FR-25** The status bar shows "1,234 of 10,000,000 rows" and the progress while the
  filter runs. Results appear as they are found.
- **FR-26** **Filters are view-only**: they never change the file and are not saved.

## 7. Sorting

- **FR-27** **Multi-column sorting.** The sort is a list of criteria (column + direction),
  applied in priority order: the 1st criterion decides, and where it ties, the 2nd
  decides, and so on. It works together with filters.
  - Sorting a column (ascending or descending, from the column menu) **appends that column
    as the next criterion** in the list.
  - Sorting again a column that is already in the list only changes its direction,
    without touching its priority.
  - The header of each sorted column shows the direction and the priority (`↑1`, `↓2`).
  - A strip above the grid shows the list ("Sorted by: State ↑ · City ↓"). There you can
    drag to change the priority, remove a criterion (`×`) and "Clear sort".
  - "Remove from sort" in the column menu removes only that column from the list.
- **FR-28** **Sorting is view-only**: it does not rewrite the file and is not saved.
  "Clear sort" goes back to the file's original order.
- **FR-29** Each criterion uses the inferred type of its column (FR-18): text (case- and
  accent-insensitive, using pt-BR collation), number or date. Empty values always go to
  the end, in either direction. When all criteria tie, the file's original order applies
  (stable sort).
- **FR-30** On large files, sorting runs in the background, with progress. Meanwhile, the
  grid keeps showing the previous order. Changing the list of criteria cancels the sort in
  progress and starts a new one.

## 8. Search and navigation

- **FR-31** **Find (`Ctrl+F`)**: highlights matches in all columns, without hiding rows.
  `Enter` and `Shift+Enter` go to the next and previous match. Shows "3 of 128". It also
  ignores case and accents by default. It respects filtering and sorting.
- **FR-32** **Go to row (`Ctrl+G`)**: jumps to a row by number.

## 9. Editing

All the operations below are unavailable in `--readonly` and on files without write
permission (FR-47).

**Cells and titles**

- **FR-33** Edit a cell: double-click, press `F2` or `Enter`, or start typing (which
  replaces the content). `Enter` confirms and moves down, `Tab` confirms and moves right,
  `Esc` cancels. `Delete` clears the content of the selected cells.
- **FR-34** The **edit bar** at the top shows the full content of the active cell
  (including line breaks) and also allows editing.
- **FR-35** To edit a title, double-click the header or use "Rename" in the column menu.
  `Enter` or leaving the field confirms, `Esc` cancels. Only a file read with a header has
  titles to rename. A rename is undone and redone like any edit.

**Rows**

- **FR-36** Insert a row above or below, delete the selected rows and duplicate a row:
  from the context menu and through shortcuts.
  - A right click on a cell or a row number opens a menu with cut, copy, paste, insert
    above, insert below, duplicate and delete, acting on the selection, or on the cell or
    row clicked when it is outside the selection. Each item shows its shortcut.
  - Shortcuts: `Ctrl+Alt+=` inserts above, `Ctrl+Alt+-` deletes the selected rows, `Ctrl+D`
    duplicates them. Insert below is only in the menu.
  - Insert adds as many empty rows as are selected. Duplicate adds a copy of each selected
    row, with its edits, right below the last one, at most 10,000 rows at once (more is
    refused with a notice). Delete asks no confirmation; undo brings the rows back.
  - With no row shown (a file of a header alone, or a filter that hides every row),
    inserting adds one row at the end of the file, and a right click on the empty grid
    opens the menu with only insert and paste on.
  - Row numbers and Go to row (FR-32) count the rows as they are now, renumbered after
    every insert and delete.
  - A row added has as many fields as the file has columns, and ends with the line break
    of the file's first line.
  - In a read-only file (FR-47) only copy is on.
- **FR-37** With a filter active, the new row goes right below the selected row and stays
  visible until the filter runs again. With a sort active, it stays where it was put until
  the sort runs again. A filter or sort still running when rows are added or deleted
  starts again.

**Columns**

- **FR-38** Insert a column to the left or right, delete, rename and duplicate a column.
  - A right click on a column title opens the column's menu of actions: insert left,
    insert right, duplicate, delete, rename, and (FR-41, FR-42) hide and freeze. The
    funnel menu keeps sorting, filtering and the column type, as before.
  - The actions work on the selected columns when the column clicked is one of them
    (selected by clicking titles, FR-43), otherwise on that column alone. Insert adds as
    many empty columns as are selected; duplicate puts a copy of each selected column,
    with its edits and its title, right after the last one. Delete asks no confirmation;
    undo brings the columns back, with their edits.
  - In a file with a header, inserting columns opens the title of the first one inserted
    for typing at once, as renaming does (FR-35).
  - With whole columns selected, `Ctrl+Alt+=` inserts columns to the left and
    `Ctrl+Alt+-` deletes them, as the shortcut table says; otherwise they act on rows.
  - A column added has an empty title. Filters, sort and chosen column types follow
    their columns as columns move; those of a deleted column are dropped. The selection
    is cleared when the columns change.
  - On save, every row is written in the new column order. A row shorter than the
    header (ragged) keeps the fields it has, moved with their columns, with empty fields
    only where a later field needs them; fields past the header's last column stay at the
    end of their row.
  - In a read-only file (FR-47) the actions that change the file are off.
- **FR-39** **Reorder columns by dragging the header.** The new order is written to the
  file on save. Dragging moves the selected columns when the dragged one is among them,
  otherwise that column alone; undo puts them back.
- **FR-40** **Resize the width** by dragging the header border. Double-clicking fits it to
  the visible content. Width is view-only and not remembered after the file is closed.
  With several whole columns selected, or everything (the corner of the grid, Ctrl+A),
  dragging the border of one of them gives them all the same width, and double-clicking
  fits each to its own visible content. Hidden columns are left out. A width is
  kept between 24 and 2000 pixels at 100% zoom; fitting looks at the title, with its
  icon, the mark of its sort ("↓1") and its menu button, and the rows on screen.
- **FR-41** **Freeze** the first row (the header, frozen by default) and the first column.
  View-only, and not remembered after the file is closed. "Freeze first column" in the
  title menu turns it on and off; what stays frozen is the first position, whichever
  column is there, as columns move. With the first columns hidden, the first one shown
  is frozen. A frozen column stays at the left edge as the grid scrolls sideways, over
  the columns scrolled under it.
- **FR-42** **Hide and unhide columns.** View-only: a hidden column **stays in the file**
  on save. Hidden columns are not remembered after the file is closed.
  - "Hide column" in the title menu hides the columns it acts on (FR-38). Where columns
    are hidden, two small arrows on the border between the titles next to them show it
    (one arrow, toward them, when they are the first or the last columns); clicking them
    shows those columns again. "Unhide columns" in the title menu, there when any column
    is hidden, shows them all.
  - At least one column stays shown: "Hide column" is off in the title menu when hiding
    would leave none, and any other way of hiding them all is refused with a message
    saying so.
  - A hidden column is left out of everything done on what is shown: find does not
    search it, copying a range that spans it copies only the columns shown, the count and
    sum of the selection leave it out, pasting, clearing and filling skip it, as with
    rows a filter hides, and moving with the keyboard steps over it. A filter already set
    on it keeps applying.
- Widths, hidden columns and the frozen column follow their columns as they move (FR-39),
  and stay as they were when the file is saved or read again (FR-53).

Column operations are built in two steps: M7a, what changes the file (FR-38, FR-39), and
M7b, what changes only the view (FR-40, FR-41, FR-42).

**Selection and clipboard**

- **FR-43** Range selection with the mouse and `Shift+arrows`. `Shift+Space` selects the
  row, `Ctrl+Space` selects the column and `Ctrl+A` selects everything. Clicking the row
  number or the column header selects the whole row or column.
- **FR-44** Copy (`Ctrl+C`) produces **TSV**, which pastes directly into Google Sheets and
  LibreOffice. Cut (`Ctrl+X`) copies and clears. Paste (`Ctrl+V`) pastes a block of cells
  starting at the active cell. Copying the whole selection of a huge file asks for
  confirmation above a limit (for example, 1 million cells).
  - Copy and paste work on the selected cells without opening the editor, for one cell or
    a range; paste reads the system clipboard, so text copied in another program pastes
    too.
  - Copied cells can still be pasted after csview closes. On Linux, where the clipboard
    is served by the program that copied, csview then stays running without a window
    until another program takes the clipboard over; Windows keeps a copy by itself.
  - Paste fills the rows shown, in the order shown, skipping the rows a filter hides.
  - One value pasted over a selection fills every selected cell, however many. A block
    pasted over a larger selection that holds it a whole number of times, in rows and in
    columns, is repeated to fill it; otherwise the block is pasted once.
  - A block that runs past the last row adds rows at the end. Columns past the last one
    are left out, and the status bar says so.
  - At most 1,000,000 cells are pasted at once (more is refused with a notice); filling
    one value has no limit.
  - Characters the file's encoding cannot hold are handled as for any edit (FR-33):
    the user chooses to write them as "?", save in UTF-8, or cancel.
  - A paste is a single step for undo.

**Behavior**

- **FR-45** **Undo and redo** (`Ctrl+Z` and `Ctrl+Shift+Z`/`Ctrl+Y`) with no limit during
  the session, per tab. They cover all editing operations. Filtering, sorting, width and
  hidden columns are not part of the history.
- **FR-46** If an edit makes a row stop matching the filter, it **stays visible until the
  filter is reapplied**, as in Sheets.
- **FR-47** A file without write permission opens in read-only mode, with a notice in the
  status bar.

## 10. Saving and external changes

- **FR-48** **Manual save** (`Ctrl+S`) and **Save as** (`Ctrl+Shift+S`). **There is no
  auto-save.**
- **FR-65** **New file.** `Ctrl+N` opens a new tab, always, even beside an empty one;
  the start screen's "New file" button starts it in that empty tab, so the "+" of the
  tab strip offers both opening a file and starting one. The tab holds a CSV with a
  header of one column with an empty title and no rows, ready for every edit an open
  file allows; that column's title opens for typing at once, as renaming does (FR-35). It is named "Untitled", and others open at the same time "Untitled 2",
  "Untitled 3" and so on, each taking the lowest number no open one has. Nothing is
  written to disk until it is saved: the first `Ctrl+S` works as Save as (FR-19), its
  dialog proposing UTF-8 with commas, and once saved the same tab holds the saved file,
  keeping where the user was, the zoom, the filters and the sort. Saving it from the
  question asked on closing (FR-12) asks only where, writing UTF-8 with commas. Until
  saved it has no file options to reopen with, nothing to reload and no zoom to
  remember. Closing it unsaved asks, as for any tab with changes (FR-12).
- **FR-49** Edits live in an in-memory layer on top of the original file, which is never
  touched before saving.
- **FR-50** On save, the app writes to a temporary file in the same folder and then swaps
  it in **atomically** (rename). On large files it shows the progress, and the grid stays
  usable while saving, but without editing. If saving fails, the original stays intact and
  the edits remain pending.
- **FR-51** The window title and the tab show whether there are unsaved changes.
- **FR-52** If the file changes on disk while it is open:
  - with no pending edits: a notice with "Reload";
  - with pending edits: asks whether to reload (losing the edits) or keep the edits (and
    saving then overwrites).
  - Both show as a bar at the top of the grid, which does not interrupt typing and stays
    until answered: "Reload" and × without pending edits; "Reload and lose the changes"
    and "Keep my changes" with them. Keeping the changes hides the bar until the file
    changes again, and saving then overwrites the file without asking.
  - If the file is deleted or renamed, the bar says it no longer exists. The tab keeps its
    data and its changes; saving writes the file again at the same path, and Save as
    still works.
  - A tab not shown when its file changes shows the bar once it is shown.
  - csview's own saves do not count as a change.
  - Reloading keeps the filters, the sort, the chosen types, the position and the zoom,
    as after a save (FR-48), and clears the undo history.
- **FR-53** `Ctrl+R` reloads from disk (asking for confirmation if there are pending
  edits).

## 11. Interface

- **FR-54** Google Sheets-style grid: row numbers on the left, column headers fixed at the
  top, active cell with a border in the accent color, thin grid lines, no zebra striping.
  Clean look, no frills.
- **FR-55** Layout, from top to bottom: tab strip → toolbar (open, save, undo, redo, find,
  clear filters, settings) → edit bar → grid → status bar.
- **FR-56** **Status bar:**
  - total rows ("Indexing…" while counting) and "X of Y" when a filter is active;
  - row and column of the active cell;
  - **count and sum** of the selection (sum only when there are numbers);
  - detected delimiter and encoding (clicking lets you change them);
  - ragged rows notice and read-only mode notice.
- **FR-57** **Zoom** with `Ctrl +`, `Ctrl -` and `Ctrl 0`. It adjusts the font size and
  the row height together, per tab, and the value is remembered between runs.
- **FR-58** Every button has a shortcut, and its tooltip shows which one. The shortcut
  list lives in a single place in the code and feeds both `--help` and a help panel
  (`F1`), as in `mark`.
- **FR-59** Fonts embedded in the binary, so the app looks the same on any machine.
- **FR-66** **Dropdowns in the app's style.** Every list to choose from (the file options,
  the column menu's type, format and condition, Save as's delimiter and encoding, and any
  added later) is csview's own control, drawn with the app's theme, never the system's
  native select. From the keyboard it works as a select does: closed, ↑ and ↓ change
  the value, Enter, Space or Alt+↓ open the list, and a typed letter jumps to the next
  option that starts with it; open, ↑ and ↓ move, Home and End go to the ends, Enter
  chooses, Esc closes with nothing changed, and Tab chooses and moves on. Every control
  of the app (buttons, fields, menus, lists, dialogs) shares one look, set out as a
  design system before it is applied.
- **FR-67** **No system context menu.** A right click opens only csview's own menus: on
  cells, row numbers and column titles in the grid (FR-36, FR-38) and on tabs.
  Everywhere else, text fields included, it opens nothing; cut, copy and paste in a
  field stay on their shortcuts.

## 12. Shortcuts (Google Sheets style, no Vim shortcuts)

- **FR-68** The shortcuts are those in the table below. They work with the keys as
  WebKitGTK reports them: a key it does not name, such as Tab held with Shift, is read
  by its physical key.

| Shortcut                                | Action                                          |
| --------------------------------------- | ----------------------------------------------- |
| Arrows                                  | Move the active cell                            |
| `Ctrl` + arrows                         | Go to the edge of the data                      |
| `Shift` + arrows                        | Extend the selection                            |
| `PgUp` / `PgDn`                         | One screen up/down                              |
| `Ctrl+Home` / `Ctrl+End`                | First / last cell                               |
| `Tab` / `Shift+Tab`                     | Right / left                                    |
| `Enter` / `F2`                          | Edit the cell; while editing, confirm           |
| `Esc`                                   | Cancel editing                                  |
| `Delete`                                | Clear the content of the selection              |
| `Ctrl+C` / `Ctrl+X` / `Ctrl+V`          | Copy / cut / paste                              |
| `Ctrl+Z` / `Ctrl+Shift+Z` or `Ctrl+Y`   | Undo / redo                                     |
| `Shift+Space` / `Ctrl+Space` / `Ctrl+A` | Select row / column / all                       |
| `Ctrl+Alt+=`                            | Insert row (or column, if a column is selected) |
| `Ctrl+Alt+-`                            | Delete selected rows (or columns)               |
| `Ctrl+D`                                | Duplicate selected rows                         |
| `Alt+↓`                                 | Open the column menu (filter and sort)          |
| `Ctrl+F`                                | Find                                            |
| `Ctrl+G`                                | Go to row                                       |
| `Ctrl+S` / `Ctrl+Shift+S`               | Save / save as                                  |
| `Ctrl+N`                                | New file                                        |
| `Ctrl+O`                                | Open file                                       |
| `Ctrl+R`                                | Reload from disk                                |
| `Ctrl+T` / `Ctrl+W`                     | New tab / close tab                             |
| `Ctrl+Tab` / `Ctrl+Shift+Tab`           | Next / previous tab                             |
| `Ctrl +` / `Ctrl -` / `Ctrl 0`          | Zoom                                            |
| `Ctrl+,`                                | Settings                                        |
| `F1`                                    | Shortcut help                                   |

## 13. Settings

- **FR-60** A settings screen (`Ctrl+,` or the toolbar button) with these options:
  - **Language:** pt-BR / en-US. By default it follows the system locale; if the locale is
    not recognized, it uses en-US.
  - **Theme:** Sereno Dark / Sereno Light / System. The default is **System**, which
    follows system theme changes in real time.
  - **How to read files**, the defaults for every file: "First row is header" (FR-15),
    delimiter (FR-13) and encoding (FR-14), each either detected automatically (the
    default) or fixed. A file's own choice, made in its "File options" panel and
    remembered with it in the recent list, comes first, then the command-line flags
    (FR-04), then these defaults, then detection.
- **FR-61** Changes take effect immediately, without restarting, in all tabs.
- **FR-62** Settings are stored in `~/.config/csview/config.toml`. Recent files, zoom and
  window size are stored in `~/.local/state/csview/`. Both follow `XDG_CONFIG_HOME` and
  `XDG_STATE_HOME` when set. On Windows, they are under `%APPDATA%\csview\` and
  `%LOCALAPPDATA%\csview\` (NFR-12).
- **FR-63** The Sereno palettes are the same as in Helix and `mark` (CSS variables from
  `mark/src/assets/style.css`). The accent color (active cell, selection) is each
  palette's `function` and `sel`.
- **FR-64** The language changes only the interface text; data is never formatted by
  locale (FR-18). All interface text comes from one translation file per language, and no
  text is hardcoded.

## 14. Project website and README

- **FR-70** A website that presents csview, in the spirit of `mark`'s (`~/tools/mark/docs`)
  but more modern: its features, examples and screenshots of the app.
  - It is static files in `docs/`, with no build step, served later by GitHub Pages from
    `main` → `/docs` once the repository `marcos-venicius/csview` is on GitHub (the
    owner's step). Nothing is
    fetched from elsewhere: no CDN, analytics or font service.
  - At the top, a window of csview rebuilt in HTML, which follows the theme chosen on the
    site; further down, real screenshots of the app, taken on the desktop.
  - No install section until the installer exists (NFR-04): it comes with that task.
  - The top of the page names the version and the size of the release binary (as
    `ls -l target/release/csview` gives it, in MB), both written by hand and updated
    with every version.
- **FR-71** Images on the site react to the mouse (tilt, distortion), and content appears
  as the page scrolls.
- **FR-72** The site offers the app's themes and languages, chosen on the site. It opens in
  pt-BR when the browser prefers Portuguese and in en-US otherwise; a switcher changes it,
  and the choice is kept in the browser.
- **FR-73** A detailed `README.md` that presents the project and makes the case for it, in
  English like the rest of the repository: what csview is and why it is light, its
  features, screenshots, the measured numbers, how to install, build and use it, its
  shortcuts and how it works.
- **FR-74** The site is easy to find and to share: a title and description for search
  engines, structured data about the app, a `robots.txt` and a sitemap, and Open Graph
  and Twitter card tags whose image is the csview window shown at the top of the page,
  saved as a picture (`docs/og.png`, 1200 × 630, on the dark palette, drawn by
  `scripts/og-image.sh` with headless Chrome and drawn again whenever that window
  changes). The site's address is `https://marcos-venicius.github.io/csview/`
  (GitHub Pages, repository `csview`), which the links that must be absolute use.

## 15. Out of scope for v1

- Formulas, cell formatting and conditional colors
- Multiple sheets, XLSX and ODS
- Charts
- Collaboration
- macOS: not ported by the maintainer; a contributed port is welcome (NFR-03)
- Reading from stdin
- Auto-save
- Vim-style shortcuts
- Global search as a filter (Find covers this use)

## 16. Open items

- [x] Application and binary name: `csview`
- [x] Icon: the white comma on the `mark` blue, in `assets/csview.svg`
- [x] Windows and releases: in the same form as `mark` (NFR-12, NFR-13)
