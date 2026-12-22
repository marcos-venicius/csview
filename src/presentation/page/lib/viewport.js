// The grid's geometry, without the DOM: which rows and columns are on
// screen, and the custom vertical scrollbar. The grid scrolls by rows, not
// pixels, because 50 million rows are taller than any element WebKit draws.
// `top` is the number of rows above the viewport, with a fractional part
// for a row cut in half; `visible` is the viewport's height in rows.

/** Height of a row, in pixels. */
export const ROW_HEIGHT = 27;

/** The smallest the scrollbar's thumb gets, in pixels. */
export const MIN_THUMB = 24;

/** The largest `top` can be: the last row at the bottom of the viewport. */
export function maxTop(total, visible) {
  return Math.max(0, total - visible);
}

/** `top`, kept between the first row and the last screenful. */
export function clampTop(top, total, visible) {
  return Math.min(Math.max(0, top), maxTop(total, visible));
}

/**
 * The rows on screen: the first one, how many, and how much of the first
 * one is scrolled out of view (a fraction of a row).
 */
export function visibleRows(top, visible, total) {
  const first = Math.floor(top);
  const end = Math.min(Math.ceil(top + visible), total);
  return { first, count: Math.max(0, end - first), offset: top - first };
}

/** The `top` that brings `row` fully on screen, moving as little as possible. */
export function ensureVisible(top, row, visible) {
  // The lowest `top` that still shows the row whole, at the bottom.
  const lowest = row + 1 - Math.floor(visible);
  return Math.min(row, Math.max(top, lowest));
}

/** The thumb's size and position on a track `track` pixels long. */
export function thumb(top, total, visible, track) {
  if (total <= visible) {
    return { size: track, position: 0 };
  }
  const size = Math.min(track, Math.max(MIN_THUMB, (track * visible) / total));
  const range = track - size;
  return { size, position: (range * top) / maxTop(total, visible) };
}

/** The `top` for the thumb at `position` pixels down the track. */
export function topFromThumb(position, total, visible, track) {
  const { size } = thumb(0, total, visible, track);
  const range = track - size;
  if (range <= 0) {
    return 0;
  }
  const fraction = Math.min(Math.max(position / range, 0), 1);
  return fraction * maxTop(total, visible);
}

/**
 * How many rows a wheel event moves, from its delta and its unit, with the
 * rows drawn at `zoom` (1 for 100%).
 */
export function wheelRows(delta, mode, pageRows, zoom) {
  switch (mode) {
    case 1: // lines
      return delta;
    case 2: // pages
      return delta * pageRows;
    default: // pixels
      return delta / (ROW_HEIGHT * zoom);
  }
}

/**
 * How many pixels, at 100%, a wheel event moves what it scrolls, from its
 * delta and its unit, drawn at `zoom` (1 for 100%): a line is a row's
 * height, a page `pageWidth`, the size on screen (the columns' width for
 * the grid scrolled sideways, the edit bar's height for its text).
 */
export function wheelPixels(delta, mode, pageWidth, zoom) {
  switch (mode) {
    case 1: // lines
      return delta * ROW_HEIGHT;
    case 2: // pages
      return delta * pageWidth;
    default: // pixels
      return delta / zoom;
  }
}

/** Where each column starts, and the total width at the end. */
export function columnOffsets(widths) {
  const offsets = [0];
  for (const width of widths) {
    offsets.push(offsets.at(-1) + width);
  }
  return offsets;
}

/**
 * The columns that show between `left` and `left + width` pixels: from
 * `first` up to, not including, `end`.
 */
export function visibleColumns(offsets, left, width) {
  const columns = offsets.length - 1;
  const found = offsets.slice(1).findIndex((end) => end > left);
  const first = found === -1 ? columns : found;
  let end = first;
  while (end < columns && offsets[end] < left + width) {
    end += 1;
  }
  return { first, end };
}

/**
 * The scroll position that brings `column` fully on screen, out from under
 * the column `frozen` (FR-41), -1 for none, which stays on screen itself.
 */
export function ensureColumnVisible(offsets, column, left, width, frozen = -1) {
  if (column === frozen) {
    return left;
  }
  // The column frozen is the first one shown, those before it hidden: it
  // covers the screen up to its end, none of it with none frozen.
  const covered = offsets[frozen + 1];
  // Its end on screen, then its start, which wins for a column wider than
  // the screen.
  return Math.max(
    Math.min(offsets[column] - covered, Math.max(left, offsets[column + 1] - width)),
    0,
  );
}

/**
 * The row at `y` pixels below the top of the viewport, kept within the
 * rows there are, as a drag that leaves the grid still points at one.
 */
export function rowAt(top, y, total) {
  return Math.min(Math.max(Math.floor(top + y / ROW_HEIGHT), 0), Math.max(total - 1, 0));
}

/** The column at `x` pixels from the left edge of all columns, likewise kept. */
export function columnAt(offsets, x) {
  const columns = offsets.length - 1;
  const found = offsets.slice(1).findIndex((end) => end > x);
  return found === -1 ? Math.max(columns - 1, 0) : found;
}

/**
 * The column at `x` pixels from the grid's left edge, scrolled `left`
 * pixels: the column `frozen` (FR-41), -1 for none, covers its own width.
 */
export function columnOnScreen(offsets, x, left, frozen) {
  // The column frozen is the first one shown: it ends where it covers.
  if (frozen >= 0 && x < offsets[frozen + 1]) {
    return frozen;
  }
  return columnAt(offsets, x + left);
}
