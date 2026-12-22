// Changing whole columns (FR-38, FR-39), without the DOM: which columns an
// action is on, the menu a right click on a title opens, and where a title
// dragged drops its columns.

/** The items of a title's menu, in order; `null` is a line between groups. */
export const TITLE_MENU = [
  "insert_columns",
  "insert_columns_right",
  "duplicate_columns",
  "delete_columns",
  null,
  "rename",
];

/** The shortcut each item shares with the rows' (FR-38). */
const KEYS = { insert_columns: "insert_rows", delete_columns: "delete_rows" };

/** The items whose labels say how many columns. */
const ON_COLUMNS = new Set([
  "insert_columns",
  "insert_columns_right",
  "duplicate_columns",
  "delete_columns",
]);

/**
 * The columns `selected` takes whole, from `first`, `count` of them, or
 * null when it does not take whole columns.
 * @param {{left: number, right: number}} selected
 * @param {string | null} whole how the selection spans, as selection.js says
 */
export function wholeColumns(selected, whole) {
  return whole === "columns"
    ? { first: selected.left, count: selected.right - selected.left + 1 }
    : null;
}

/**
 * The columns an action on the title of `column` is on: those selected
 * whole, when it is one of them, otherwise that column alone.
 */
export function columnsAt(selected, whole, column) {
  const columns = wholeColumns(selected, whole);
  return columns && column >= columns.first && column < columns.first + columns.count
    ? columns
    : { first: column, count: 1 };
}

/**
 * The title menu's items for `count` columns, `written` as the interface
 * writes numbers, in a file that cannot change when `locked`, whose titles
 * can be renamed when `titled`: each with its action, label and keys, and
 * whether it is off. A line between groups is `null`.
 * @param {(key: string, values?: object) => string} t
 * @param {number} count
 * @param {string} written
 * @param {boolean} locked
 * @param {boolean} titled
 * @param {Record<string, string[]>} shortcuts
 */
export function titleMenu(t, count, written, locked, titled, shortcuts) {
  return TITLE_MENU.map(
    (action) =>
      action && {
        action,
        label: labelOf(t, action, count, written),
        keys: (shortcuts[KEYS[action]] ?? []).join(" / "),
        disabled: locked || (action === "rename" && (!titled || count > 1)),
      },
  );
}

function labelOf(t, action, count, written) {
  if (!ON_COLUMNS.has(action)) {
    return t(`menu.${action}`);
  }
  return count === 1 ? t(`titlemenu.${action}_one`) : t(`titlemenu.${action}`, { count: written });
}

/**
 * Where a title dragged to `x`, in the columns' pixels at 100%, drops its
 * columns: before the column whose middle is past `x`, or after the last.
 * @param {number[]} offsets where each column starts, and the end
 * @param {number} x
 */
export function dropAt(offsets, x) {
  const column = offsets.slice(1).findIndex((end, index) => x < (offsets[index] + end) / 2);
  return column === -1 ? offsets.length - 1 : column;
}

/**
 * Whether moving the `count` columns from `first` before the column at
 * `to` moves them at all: not when it drops them where they are.
 */
export function moves(first, count, to) {
  return to < first || to > first + count;
}
