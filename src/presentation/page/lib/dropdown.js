// The dropdown's decisions (FR-66), with no DOM: what a key does, which
// option a step or a typed letter reaches, and where the list goes. It works
// as a select does: closed, ↑ and ↓ change the value, Enter, Space or Alt+↓
// open the list, a letter jumps to the next option that starts with it;
// open, ↑ and ↓ move, Home and End go to the ends, Enter or Space choose,
// Esc closes with nothing changed, and Tab chooses and moves on.

/**
 * @typedef {{label: string, disabled: boolean}} Option
 */

/**
 * What a key does to a dropdown, open or closed: "open", "step-down",
 * "step-up", "first", "last", "choose", "cancel", "choose-and-leave",
 * "jump", or null for a key it leaves alone.
 * @param {string} key KeyboardEvent.key
 * @param {{alt: boolean, ctrl: boolean, open: boolean}} state
 * @returns {string | null}
 */
export function actionOf(key, { alt, ctrl, open }) {
  if (ctrl) {
    return null;
  }
  if (!open) {
    if (key === "Enter" || key === " " || (key === "ArrowDown" && alt)) {
      return "open";
    }
  } else if (key === "Enter" || key === " ") {
    return "choose";
  } else if (key === "Escape") {
    return "cancel";
  } else if (key === "Tab") {
    return "choose-and-leave";
  } else if (key === "Home") {
    return "first";
  } else if (key === "End") {
    return "last";
  }
  if (alt) {
    return null;
  }
  if (key === "ArrowDown") {
    return "step-down";
  }
  if (key === "ArrowUp") {
    return "step-up";
  }
  return [...key].length === 1 && key.trim() !== "" ? "jump" : null;
}

/**
 * The option `by` steps from `from` (one up or down), past disabled ones,
 * stopping at the ends; `from` itself when there is none further.
 * @param {Option[]} options
 * @param {number} from
 * @param {1 | -1} by
 * @returns {number}
 */
export function stepped(options, from, by) {
  for (let at = from + by; at >= 0 && at < options.length; at += by) {
    if (!options[at].disabled) {
      return at;
    }
  }
  return from;
}

/**
 * The first option that can be chosen, or the last; -1 when none can.
 * @param {Option[]} options
 * @param {"first" | "last"} end
 * @returns {number}
 */
export function endOf(options, end) {
  const usable = (option) => !option.disabled;
  return end === "first" ? options.findIndex(usable) : options.findLastIndex(usable);
}

/**
 * The next option after `from` whose label starts with `letter`, coming
 * round past the last, ignoring case; -1 when none does.
 * @param {Option[]} options
 * @param {number} from
 * @param {string} letter
 * @returns {number}
 */
export function jumped(options, from, letter) {
  const wanted = letter.toLocaleLowerCase();
  for (let step = 1; step <= options.length; step++) {
    const at = (from + step) % options.length;
    const option = options[at];
    if (!option.disabled && option.label.trim().toLocaleLowerCase().startsWith(wanted)) {
      return at;
    }
  }
  return -1;
}

/**
 * Where the list goes: under the trigger, or over it when it does not fit
 * below and there is more room above. Its top is kept inside the window.
 * @param {{top: number, bottom: number}} trigger the trigger's box
 * @param {number} height the list's height
 * @param {number} window the window's height
 * @param {number} gap pixels between the trigger and the list
 * @returns {{top: number, above: boolean}}
 */
export function placed(trigger, height, window, gap) {
  const below = window - trigger.bottom - gap;
  const above = trigger.top - gap;
  if (height > below && above > below) {
    return { top: Math.max(gap, trigger.top - gap - height), above: true };
  }
  return { top: trigger.bottom + gap, above: false };
}
