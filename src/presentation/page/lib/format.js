// What the grid, the edit bar and the status bar show, without the DOM.
// Data is shown as it is in the file (FR-18); only the interface's own
// numbers follow the interface language.

/** The delimiters with a name, by name in the translation files. */
export const DELIMITERS = new Map([
  [",", "comma"],
  [";", "semicolon"],
  ["\t", "tab"],
  ["|", "pipe"],
]);

/** A cell's value on one line: each line break shows as ↵. */
export function cellText(value) {
  return value.replace(/\r\n|\r|\n/g, " ↵ ");
}

/** Width limits of a column, in pixels. */
export const MIN_WIDTH = 64;
export const MAX_WIDTH = 360;

/** What a title holds besides its text, in pixels: padding, border, the menu button. */
const TITLE_AROUND = 8 + 4 + 1 + 22 + 4;

/**
 * Pixels per character of a title, in bold: words measured in the app take
 * 6.5 to 8.7, so this leaves room for all but runs of the widest letters.
 */
const TITLE_CHARACTER = 9;

/** The icon of fixed options before a title, and its gap. */
const OPTIONS_ICON = 13 + 4;

/** Pixels per character of a sorted title's mark ("↓1"), and its gap. */
const MARK_CHARACTER = 8;
const MARK_GAP = 4;

/**
 * A column's starting width, from its title, with its menu button, its icon
 * of fixed options and the mark of its sort (`mark`, as "↓1", or "" when it
 * is not sorted), and some of its values, at most `most` pixels: a column
 * fitted to its values (FR-40) may be wider.
 * @param {{title: string, options?: string[] | null}} column
 */
export function columnWidth(column, values, most = MAX_WIDTH, mark = "") {
  const title =
    column.title.length * TITLE_CHARACTER +
    TITLE_AROUND +
    (column.options ? OPTIONS_ICON : 0) +
    (mark ? [...mark].length * MARK_CHARACTER + MARK_GAP : 0);
  const longest = Math.max(0, ...values.map((value) => cellText(value).length));
  return Math.round(Math.min(most, Math.max(MIN_WIDTH, title, longest * 7.4 + 20)));
}

/** A number in the interface language's style (1.234 in pt-BR). */
export function numberFormat(language) {
  const format = new Intl.NumberFormat(language);
  return (value) => format.format(value);
}

/**
 * The status bar's texts for an open file.
 * @param {(key: string, values?: object) => string} t
 * @param {(value: number) => string} count number formatter
 * @param {object} doc the document message from Rust (presentation/view.rs)
 * @param {{row: number, column: number} | null} active
 */
export function statusTexts(t, count, doc, active) {
  let rows;
  if (doc.filter) {
    const total = doc.complete ? count(doc.rows) : `~${count(doc.estimatedRows)}`;
    rows = t("status.filtered", { shown: count(doc.filter.rows), rows: total });
  } else if (doc.complete) {
    rows = t(doc.rows === 1 ? "status.rows_one" : "status.rows", { rows: count(doc.rows) });
  } else {
    rows = t("status.indexing", { percent: doc.percent, rows: count(doc.estimatedRows) });
  }
  const column = active ? doc.columns[active.column] : undefined;
  const cell = column
    ? t("status.cell", { row: count(active.row + 1), letter: column.letter, title: column.title })
    : "";
  const ragged =
    doc.raggedRows === 0
      ? ""
      : t(doc.raggedRows === 1 ? "status.ragged_one" : "status.ragged", {
          count: count(doc.raggedRows),
        });
  const name = DELIMITERS.get(doc.delimiter);
  const delimiter = t("status.delimiter", {
    name: name ? t(`delimiter.${name}`) : doc.delimiter,
  });
  // A running filter is said first, then a sort; once the rows are counted,
  // the column types may still be worked out.
  const filtering = doc.filter && !doc.filter.complete;
  let busy = "";
  if (filtering) {
    busy = t("status.filtering", { percent: doc.filter.percent });
  } else if (doc.sorting) {
    busy = t("status.sorting", { percent: doc.sorting.percent });
  } else if (doc.complete && !doc.profileComplete) {
    busy = t("status.types", { percent: doc.profilePercent });
  }
  return {
    busy,
    working: filtering || Boolean(doc.sorting) || !(doc.complete && doc.profileComplete),
    rows,
    cell,
    ragged,
    delimiter,
    encoding: t(`encoding.${doc.encoding}`),
  };
}

/**
 * What the header's icon says of a column with fixed options, or "" for a
 * column without them (or not analyzed yet).
 */
export function optionsLabel(t, count, column) {
  return column.options ? t("column.options", { count: count(column.options.length) }) : "";
}

/**
 * How many rows the grid shows: those a filter found so far, or the file's
 * rows, as many as indexing expects while it goes on.
 */
export function shownRows(doc) {
  if (doc.filter) {
    return doc.filter.rows;
  }
  return doc.complete ? doc.rows : Math.max(doc.rows, doc.estimatedRows);
}

/** The edit bar's reference for a cell: its column's letter and its row. */
export function cellReference(count, doc, active) {
  const column = doc.columns[active.column];
  return column ? `${column.letter} · ${count(active.row + 1)}` : "";
}

/** The width of the row number column, for its longest number. */
export function numbersWidth(longest) {
  return Math.max(48, longest.length * 8 + 20);
}

/** File size units, a thousand times apart, as the desktop's file manager counts. */
const SIZE_UNITS = ["b", "kb", "mb", "gb", "tb"];

/**
 * A file's size for people: "1,2 GB" in pt-BR, "1.2 GB" in en-US.
 * @param {(key: string, values?: object) => string} t
 * @param {string} language the interface language's tag
 * @param {number} bytes
 */
export function fileSize(t, language, bytes) {
  let size = bytes;
  let unit = 0;
  // Rounded to one decimal before the unit is chosen, so that 999,950 bytes
  // reads "1 MB" rather than "1,000 kB".
  while (unit < SIZE_UNITS.length - 1 && Math.round(size * 10) / 10 >= 1000) {
    size /= 1000;
    unit += 1;
  }
  // Bytes are whole, so only the larger units ever show the decimal.
  const digits = new Intl.NumberFormat(language, { maximumFractionDigits: 1 });
  return t(`size.${SIZE_UNITS[unit]}`, { size: digits.format(size) });
}

/**
 * When a file was opened, in the interface language.
 * @param {string} language the interface language's tag
 * @param {number} seconds since the Unix epoch
 * @param {string} [timeZone] the system's when left out
 */
export function openedAt(language, seconds, timeZone) {
  const format = new Intl.DateTimeFormat(language, {
    dateStyle: "medium",
    timeStyle: "short",
    timeZone,
  });
  return format.format(new Date(seconds * 1000));
}

/**
 * The line under a recent file's name: its size, when known, and when it
 * was opened.
 * @param {(key: string, values?: object) => string} t
 * @param {string} language
 * @param {{size: number | null, opened: number}} file
 * @param {string} [timeZone]
 */
export function recentDetails(t, language, file, timeZone) {
  const opened = openedAt(language, file.opened, timeZone);
  return file.size === null
    ? opened
    : t("recent.details", { size: fileSize(t, language, file.size), opened });
}
