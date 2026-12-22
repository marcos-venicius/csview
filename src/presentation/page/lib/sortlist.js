// The sort list's decisions, apart from the DOM (FR-27): what each change
// makes of the list of criteria the page sends presentation/sorts.rs, and
// how a sorted column is marked.

/**
 * The list with `column` sorted `direction`: a column not in it comes last,
 * one already in it only changes direction, keeping its priority.
 * @param {{column: number, direction: string}[]} list
 * @param {number} column
 * @param {"ascending" | "descending"} direction
 */
export function sortedBy(list, column, direction) {
  if (list.some((criterion) => criterion.column === column)) {
    return list.map((criterion) =>
      criterion.column === column ? { column, direction } : criterion,
    );
  }
  return [...list, { column, direction }];
}

/**
 * The list without `column`.
 * @param {{column: number, direction: string}[]} list
 * @param {number} column
 */
export function unsorted(list, column) {
  return list.filter((criterion) => criterion.column !== column);
}

/**
 * The list with the criterion at `index` going the other way.
 * @param {{column: number, direction: string}[]} list
 * @param {number} index
 */
export function toggled(list, index) {
  return list.map((criterion, at) =>
    at === index
      ? {
          column: criterion.column,
          direction: criterion.direction === "ascending" ? "descending" : "ascending",
        }
      : criterion,
  );
}

/**
 * The list with the criterion at `from` moved to `to`.
 * @param {unknown[]} list
 * @param {number} from
 * @param {number} to
 */
export function moved(list, from, to) {
  const rest = list.filter((_, index) => index !== from);
  rest.splice(to, 0, list[from]);
  return rest;
}

/**
 * How a column's header and the sort strip show its criterion: its arrow,
 * and its priority from 1; null for a column not sorted.
 * @param {{column: number, direction: string}[]} list
 * @param {number} column
 */
export function markOf(list, column) {
  const index = list.findIndex((criterion) => criterion.column === column);
  if (index < 0) {
    return null;
  }
  return { arrow: list[index].direction === "ascending" ? "↑" : "↓", priority: index + 1 };
}

/** The mark after a sorted title, as "↓1", or "" for a column not sorted. */
export function markText(list, column) {
  const mark = markOf(list, column);
  return mark ? `${mark.arrow}${mark.priority}` : "";
}
