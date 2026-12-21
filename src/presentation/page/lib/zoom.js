// The grid's zoom on the page (FR-57): the levels are Rust's
// (application/zoom.rs); here, what the status bar shows of one and how a
// Ctrl + wheel turns into steps.

/** Pixels of wheel that make one step: about one notch of a mouse wheel. */
export const WHEEL_STEP = 50;

/**
 * The status bar's text for the zoom: nothing at 100%.
 * @param {(key: string, values?: object) => string} t
 * @param {number} percent
 */
export function zoomText(t, percent) {
  return percent === 100 ? "" : t("status.zoom", { percent });
}

/**
 * The step a Ctrl + wheel event makes ("in", "out" or null), and the wheel
 * left over for the next event. A wheel that counts in lines or pages steps
 * at each event; one that counts in pixels, as a touchpad does, steps once
 * it has gone [`WHEEL_STEP`] pixels one way.
 * @param {number} rest the pixels left over
 * @param {number} delta WheelEvent.deltaY
 * @param {number} mode WheelEvent.deltaMode
 */
export function wheelZoom(rest, delta, mode) {
  const total = mode === 0 ? rest + delta : Math.sign(delta) * WHEEL_STEP;
  if (total <= -WHEEL_STEP) {
    return { change: "in", rest: 0 };
  }
  if (total >= WHEEL_STEP) {
    return { change: "out", rest: 0 };
  }
  return { change: null, rest: total };
}
