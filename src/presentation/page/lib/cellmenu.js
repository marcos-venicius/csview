// The menu a right click on the grid opens (FR-36, FR-44), without the
// DOM: its items, their labels and keys, and which can be used.

/** The items, in order; `null` is a line between groups. */
export const CELL_MENU = [
  "cut",
  "copy",
  "paste",
  null,
  "insert_rows",
  "insert_rows_below",
  "duplicate_rows",
  "delete_rows",
];

/** What still works with no row shown: adding rows. */
const WITHOUT_ROWS = new Set(["paste", "insert_rows", "insert_rows_below"]);

/** The items about whole rows, whose labels say how many. */
const ON_ROWS = new Set(["insert_rows", "insert_rows_below", "duplicate_rows", "delete_rows"]);

/**
 * The menu's items for a selection of `rows` rows, written `count`, in a
 * file that cannot change when `locked`: each with its action, label and
 * keys, and whether it is off. With no row shown (`rows` 0), only what adds
 * rows is on, for one row. A line between groups is `null`.
 * @param {(key: string, values?: object) => string} t
 * @param {number} rows
 * @param {string} count
 * @param {boolean} locked
 * @param {Record<string, string[]>} shortcuts
 */
export function cellMenu(t, rows, count, locked, shortcuts) {
  return CELL_MENU.map(
    (action) =>
      action && {
        action,
        label: labelOf(t, action, Math.max(rows, 1), count),
        keys: (shortcuts[action] ?? []).join(" / "),
        disabled: locked ? action !== "copy" : rows === 0 && !WITHOUT_ROWS.has(action),
      },
  );
}

function labelOf(t, action, rows, count) {
  if (!ON_ROWS.has(action)) {
    return t(`cellmenu.${action}`);
  }
  return rows === 1 ? t(`cellmenu.${action}_one`) : t(`cellmenu.${action}`, { count });
}
