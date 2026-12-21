// Scrolling a list or a dialog's body by code (dom/scroller.js), without
// the DOM. WebKitGTK draws text a user can scroll heavier than the rest of
// the page, so nothing on the page is scrollable by WebKit itself.

/** How far an arrow key moves, in pixels. */
export const ARROW_STEP = 40;

/**
 * How far a key scrolls a box `page` pixels high: an arrow a step, PgUp and
 * PgDn a page but a step, Home and End all the way; null for any other key.
 * @param {string} key
 * @param {number} page
 */
export function scrollKeyDelta(key, page) {
  const most = Math.max(page - ARROW_STEP, ARROW_STEP);
  switch (key) {
    case "ArrowDown":
      return ARROW_STEP;
    case "ArrowUp":
      return -ARROW_STEP;
    case "PageDown":
      return most;
    case "PageUp":
      return -most;
    case "End":
      return Number.POSITIVE_INFINITY;
    case "Home":
      return Number.NEGATIVE_INFINITY;
    default:
      return null;
  }
}

/**
 * The scroll that shows a line from `top` to `top + height` (the caret's,
 * say) in a box `view` pixels high whose content starts and ends `padding`
 * pixels in: the same scroll when it shows already, otherwise the least
 * change that does.
 * @param {number} scrollTop
 * @param {number} top
 * @param {number} height
 * @param {number} view
 * @param {number} padding
 */
export function scrollToShow(scrollTop, top, height, view, padding) {
  const first = top - padding;
  const last = top + height + padding - view;
  if (first < scrollTop) {
    return Math.max(first, 0);
  }
  return Math.max(scrollTop, last);
}
