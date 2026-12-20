// What the grid, the edit bar and the status bar show, without the DOM.
// Data is shown as it is in the file (FR-18); only the interface's own
// numbers follow the interface language.

const DELIMITERS = new Map([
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

/** A column's starting width, from its title and some of its values. */
export function columnWidth(title, values) {
  const longest = Math.max(title.length * 1.1, ...values.map((value) => cellText(value).length));
  return Math.round(Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, longest * 7.4 + 20)));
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
  const rows = doc.complete
    ? t(doc.rows === 1 ? "status.rows_one" : "status.rows", { rows: count(doc.rows) })
    : t("status.indexing", { percent: doc.percent, rows: count(doc.estimatedRows) });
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
  return { rows, cell, ragged, delimiter, encoding: t(`encoding.${doc.encoding}`) };
}

/** The edit bar's reference for a cell: its column's letter and its row. */
export function cellReference(count, doc, active) {
  const column = doc.columns[active.column];
  return column ? `${column.letter} · ${count(active.row + 1)}` : "";
}

/** How many lines the edit bar shows for a value: its own, up to five. */
export function editbarRows(value) {
  return Math.min(5, value.split(/\r\n|\r|\n/).length);
}

/** The width of the row number column, for its longest number. */
export function numbersWidth(longest) {
  return Math.max(48, longest.length * 8 + 20);
}
