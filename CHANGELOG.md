# Changelog

What changed in each version of csview. `REQUIREMENTS.md` says what csview does
today; this file is the record of how it got there.

Versions follow [Semantic Versioning](https://semver.org):

- **Major**: something that worked stops working, or works differently: a
  command-line option removed or given a new meaning, a shortcut taken away or
  moved to another key, a file saved differently.
- **Minor**: something new, with nothing old changed.
- **Patch**: a fix, and nothing to learn.

Work is recorded under `## Unreleased` as it lands. A release renames that
heading to `## X.Y.Z — YYYY-MM-DD` and is tagged `vX.Y.Z`; its release on
GitHub carries the Linux binary, the Windows binary and the Windows installer,
and takes the section under the version as its notes (NFR-13).

## 1.0.0 — 2026-12-22

The first release: a desktop viewer and editor for CSV files too large for a
spreadsheet, on Linux and Windows.

- Opens files of tens of millions of rows at once: the file is mapped, not
  loaded, and indexed in the background while the first screen shows.
- Detects the delimiter, the quoting, the header and the encoding, and saves in
  the same dialect, through a new file that replaces the old one only when it
  is complete.
- Filters by value, by condition or by regular expression, ignoring case and
  accents; sorts by several columns, each by its type; finds a text anywhere
  in the file.
- Edits cells, column titles, rows and columns, with undo and redo, copy and
  paste as TSV with other programs, and the shortcuts of Google Sheets.
- Tabs, recent files, new untitled files, files changed on disk, read-only
  files, zoom, light and dark themes, in English and Brazilian Portuguese.
- `install.sh` on Linux; an installer for the current user on Windows, which
  puts csview in the Start menu and in Open with for CSV and TSV files.
