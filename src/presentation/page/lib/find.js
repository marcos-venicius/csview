// Find and go to row decisions, apart from the DOM (FR-31, FR-32): what is
// sent to presentation/finds.rs, and what the find bar and the go-to-row
// box say.

/**
 * What to look for, as presentation/finds.rs reads it, or null when the
 * text is empty.
 * @param {string} text
 * @param {{regex: boolean, sensitive: boolean}} options
 */
export function queryOf(text, options) {
  if (text === "") {
    return null;
  }
  return { text, regex: options.regex, sensitive: options.sensitive };
}

/**
 * What the find bar says of the search: how far it has got, how many cells
 * match and which one is active.
 * @param {(key: string, values?: object) => string} t
 * @param {(value: number) => string} count number formatter
 * @param {{percent: number, complete: boolean, total: number} | null} find
 * @param {number | null} index the active match, from 1, if any
 */
export function findLabel(t, count, find, index) {
  if (!find) {
    return "";
  }
  if (!find.complete) {
    return t("find.searching", { percent: find.percent });
  }
  if (find.total === 0) {
    return t("find.none");
  }
  if (index !== null) {
    return t("find.position", { index: count(index), total: count(find.total) });
  }
  return t(find.total === 1 ? "find.total_one" : "find.total", { total: count(find.total) });
}

/**
 * The row (from 0) that the go-to-row box asks for, or null when what was
 * typed is not a row number from 1 to `rows`. Group separators and spaces
 * are allowed: "1.234", "1,234", "1 234".
 * @param {string} typed
 * @param {number} rows
 */
export function rowAsked(typed, rows) {
  const digits = typed.replace(/[\s.,]/g, "");
  if (!/^\d+$/.test(digits)) {
    return null;
  }
  const row = Number(digits);
  return row >= 1 && row <= rows ? row - 1 : null;
}

/**
 * What the status bar says after going to row `asked` (from 0): nothing
 * when it is shown, or that it is hidden and which row was gone to instead.
 * @param {(key: string, values?: object) => string} t
 * @param {(value: number) => string} count number formatter
 * @param {number} asked
 * @param {{position: number, row: number} | null} shown
 */
export function wentToNotice(t, count, asked, shown) {
  if (!shown) {
    return t("goto.hidden_none", { row: count(asked + 1) });
  }
  if (shown.row !== asked) {
    return t("goto.hidden", { row: count(asked + 1), shown: count(shown.row + 1) });
  }
  return "";
}
