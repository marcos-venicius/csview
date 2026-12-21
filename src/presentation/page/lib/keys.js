// Keyboard shortcuts as the shortcut table writes them ("Ctrl+Shift+Z"):
// reading one, matching it against a key event, and showing it in a tooltip.

const MODIFIERS = ["Ctrl", "Shift", "Alt"];

/** Key names as the table writes them, from KeyboardEvent.key. */
const NAMES = new Map([
  ["Escape", "Esc"],
  [" ", "Space"],
  ["ArrowUp", "↑"],
  ["ArrowDown", "↓"],
  ["ArrowLeft", "←"],
  ["ArrowRight", "→"],
  ["PageUp", "PgUp"],
  ["PageDown", "PgDn"],
]);

/** The keys the table names, which are no character typed. */
const NAMED = new Set(NAMES.values());

/**
 * A combination such as "Ctrl+Shift+Z" or "Ctrl++".
 * @param {string} combo
 * @returns {{ctrl: boolean, shift: boolean, alt: boolean, key: string}}
 */
export function parse(combo) {
  const parts = combo.split("+");
  const held = new Set();
  while (parts.length > 1 && MODIFIERS.includes(parts[0])) {
    held.add(parts.shift());
  }
  const key = parts.join("+");
  return {
    ctrl: held.has("Ctrl"),
    shift: held.has("Shift"),
    alt: held.has("Alt"),
    key: key.length === 1 ? key.toUpperCase() : key,
  };
}

/**
 * The key an event is for, as KeyboardEvent.key names it. WebKitGTK names
 * some keys "Unidentified" when a modifier is held: Tab with Shift is GTK's
 * ISO_Left_Tab, which it does not map back to "Tab". Its physical key, in
 * `code`, is still right, and names it for the keys that matter here.
 * @param {{key: string, code?: string}} event
 */
export function keyOf(event) {
  return event.key === "Unidentified" && event.code ? event.code : event.key;
}

/**
 * The key of an event, named as the table names it.
 * @param {string} key KeyboardEvent.key
 */
export function keyName(key) {
  if (NAMES.has(key)) {
    return NAMES.get(key);
  }
  return key.length === 1 ? key.toUpperCase() : key;
}

/**
 * Whether a key event is the combination. A sign or a digit ("Ctrl++",
 * "Ctrl+0") is the character typed, which takes Shift on some keyboards and
 * not on others, so Shift does not count for it.
 * @param {{key: string, ctrlKey: boolean, shiftKey: boolean, altKey: boolean}} event
 * @param {string} combo
 */
export function matches(event, combo) {
  const wanted = parse(combo);
  // A key with a name, or with letters in it ("F1", "L"), is the same key
  // with Shift or without.
  const typed = !NAMED.has(wanted.key) && wanted.key.toLowerCase() === wanted.key.toUpperCase();
  return (
    event.ctrlKey === wanted.ctrl &&
    (typed || event.shiftKey === wanted.shift) &&
    event.altKey === wanted.alt &&
    keyName(keyOf(event)) === wanted.key
  );
}

/**
 * A button's tooltip: its label and, when it has any, its keys.
 * @param {string} label
 * @param {string[] | undefined} keys
 */
export function tooltip(label, keys) {
  return keys && keys.length > 0 ? `${label} (${keys.join(" / ")})` : label;
}
