// Interface text: looks a key up in the strings Rust put in the page, and
// fills in each {name}. A missing key shows itself, as in Rust.

/**
 * @param {Record<string, string>} strings
 * @returns {(key: string, values?: Record<string, unknown>) => string}
 */
export function translator(strings) {
  return (key, values = {}) =>
    (Object.hasOwn(strings, key) ? strings[key] : key).replace(/\{(\w+)\}/g, (match, name) =>
      Object.hasOwn(values, name) ? String(values[name]) : match,
    );
}
