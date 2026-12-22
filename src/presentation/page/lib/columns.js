// Columns, without the DOM: which columns an action is on, the menu a right
// click on a title opens, where a title dragged drops its columns (FR-38,
// FR-39), and how they are seen: widths, hidden and frozen (FR-40 to FR-42).

/** The narrowest and widest a column is set to, in pixels at 100%. */
export const MIN_WIDTH = 24;
export const MAX_WIDTH = 2000;

/** The items of a title's menu, in order; `null` is a line between groups. */
export const TITLE_MENU = [
  "insert_columns",
  "insert_columns_right",
  "duplicate_columns",
  "delete_columns",
  null,
  "rename",
  null,
  "hide_columns",
  "unhide_columns",
  "freeze",
];

/** The items that change only how the columns are seen, on in any file. */
const VIEW_ONLY = new Set(["hide_columns", "unhide_columns", "freeze"]);

/** The shortcut each item shares with the rows' (FR-38). */
const KEYS = { insert_columns: "insert_rows", delete_columns: "delete_rows" };

/** The items whose labels say how many columns. */
const ON_COLUMNS = new Set([
  "insert_columns",
  "insert_columns_right",
  "duplicate_columns",
  "delete_columns",
  "hide_columns",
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
 * can be renamed when `titled`, with `look` saying whether any column is
 * hidden, whether the first is frozen and whether these columns can be
 * hidden: each with its action, label and keys, and whether it is off.
 * "Unhide columns" is there only with columns hidden. A line between groups
 * is `null`.
 * @param {(key: string, values?: object) => string} t
 * @param {number} count
 * @param {string} written
 * @param {boolean} locked
 * @param {boolean} titled
 * @param {Record<string, string[]>} shortcuts
 * @param {{hidden: boolean, frozen: boolean, hideable: boolean}} look
 */
export function titleMenu(t, count, written, locked, titled, shortcuts, look) {
  return TITLE_MENU.filter((action) => action !== "unhide_columns" || look.hidden).map(
    (action) =>
      action && {
        action,
        label: labelOf(t, action, count, written, look),
        keys: (shortcuts[KEYS[action]] ?? []).join(" / "),
        disabled:
          (locked && !VIEW_ONLY.has(action)) ||
          (action === "rename" && (!titled || count > 1)) ||
          (action === "hide_columns" && !look.hideable),
      },
  );
}

function labelOf(t, action, count, written, look) {
  if (action === "freeze") {
    return t(look.frozen ? "titlemenu.unfreeze" : "titlemenu.freeze");
  }
  if (!ON_COLUMNS.has(action)) {
    return t(action === "rename" ? "menu.rename" : `titlemenu.${action}`);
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

/**
 * Each column's width, in pixels at 100%: none for one hidden, the width
 * the user set, or else what `measured` gives for it.
 * @param {{key: string, title: string, width: number | null, hidden: boolean}[]} columns
 * @param {(column: object) => number} measured
 */
export function widthsOf(columns, measured) {
  return columns.map((column) => (column.hidden ? 0 : (column.width ?? measured(column))));
}

/**
 * The column frozen: the first one shown when `frozen`, otherwise none
 * (-1).
 */
export function frozenColumn(columns, frozen) {
  return frozen ? columns.findIndex((column) => !column.hidden) : -1;
}

/**
 * The runs of columns hidden: the first of each, how many, and the column
 * shown whose left border shows them, or, for those past the last column
 * shown, the one whose right border does (`after`). With every column
 * hidden, there is none to show them.
 */
export function hiddenRuns(columns) {
  const lastShown = columns.findLastIndex((column) => !column.hidden);
  if (lastShown < 0) {
    return [];
  }
  const runs = [];
  columns.forEach((column, index) => {
    if (!column.hidden) {
      return;
    }
    const run = runs.at(-1);
    if (run && run.first + run.count === index) {
      run.count += 1;
    } else {
      runs.push({ first: index, count: 1 });
    }
  });
  return runs.map((run) => {
    const next = run.first + run.count;
    return next < columns.length
      ? { ...run, before: next, after: null }
      : { ...run, before: null, after: lastShown };
  });
}

/**
 * The columns a border of `column` resizes (FR-40): every column shown when
 * all is selected, as `whole` says, or the whole columns `selected` when it
 * is one of them, those hidden left out; otherwise it alone.
 * @param {{hidden: boolean}[]} columns
 */
export function resizedColumns(columns, selected, whole, column) {
  const taken =
    whole === "all" ? { first: 0, count: columns.length } : wholeColumns(selected, whole);
  if (!taken || column < taken.first || column >= taken.first + taken.count) {
    return [column];
  }
  const resized = [];
  for (let each = taken.first; each < taken.first + taken.count; each += 1) {
    if (!columns[each].hidden) {
      resized.push(each);
    }
  }
  return resized;
}

/**
 * The width a column of `start` pixels gets dragged `moved` screen pixels
 * at `zoom`: whole pixels at 100%, kept between the narrowest and widest.
 */
export function resized(start, moved, zoom) {
  return Math.min(Math.max(Math.round(start + moved / zoom), MIN_WIDTH), MAX_WIDTH);
}

/**
 * The column shown at `column` or the nearest after it, or else before it:
 * where the active cell goes when its column is hidden (FR-42).
 */
export function shownNear(columns, column) {
  const after = columns.findIndex((each, index) => index >= column && !each.hidden);
  if (after >= 0) {
    return after;
  }
  return columns.findLastIndex((each) => !each.hidden);
}

/**
 * Whether the `count` columns from `first` can be hidden: not when no other
 * column would stay shown (FR-42).
 */
export function canHide(columns, first, count) {
  return columns.some(
    (column, index) => !column.hidden && (index < first || index >= first + count),
  );
}

/** The positions of the columns hidden, in order. */
export function hiddenColumns(columns) {
  return columns.flatMap((column, index) => (column.hidden ? [index] : []));
}

/**
 * The title to open for typing once `count` columns are inserted beside
 * the `count` from `first` (FR-38): the first one inserted, left of them
 * or, `right`, after them. `columns` is how many the file had.
 * @returns {{tab: number, column: number, columns: number}}
 */
export function titleAfterInsert(tab, first, count, right, columns) {
  return { tab, column: right ? first + count : first, columns: columns + count };
}

/**
 * The column whose title opens for typing now that tab `tab` shows `doc`,
 * as `pending` waits for: once its columns are there, in a file with a
 * header. -1 while not yet, or not at all.
 * @param {{tab: number, column: number, columns: number} | null} pending
 * @param {number} tab
 * @param {{header: boolean, columns: object[]}} doc
 */
export function titleDue(pending, tab, doc) {
  if (pending === null || pending.tab !== tab || !doc.header) {
    return -1;
  }
  return doc.columns.length >= pending.columns ? pending.column : -1;
}
