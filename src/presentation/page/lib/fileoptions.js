// The form of how to read a file, apart from the DOM: the settings screen
// and the file's own panel both show it. Options are those
// application/options.rs reads: a key left out is left to detection.

import { DELIMITERS } from "./format.js";

/** The delimiters' names, by character. */
const NAMES = new Map([...DELIMITERS].map(([character, name]) => [name, character]));

/**
 * Whether `text` can separate fields: one ASCII character, not the quote
 * nor a line break, as domain/dialect.rs says.
 * @param {string} text
 */
export function isDelimiter(text) {
  return text.length === 1 && text.charCodeAt(0) < 128 && !'"\r\n'.includes(text);
}

/**
 * The form options fill in: each choice "auto" when none was made, and a
 * delimiter without a name in "other".
 * @param {{header?: boolean, delimiter?: string, encoding?: string}} options
 */
export function formOf(options) {
  const { header, delimiter, encoding } = options;
  const named = DELIMITERS.get(delimiter);
  return {
    header: header === undefined ? "auto" : header ? "yes" : "no",
    delimiter: delimiter === undefined ? "auto" : (named ?? "other"),
    other: delimiter !== undefined && !named ? delimiter : "",
    encoding: encoding ?? "auto",
  };
}

/**
 * The options a form makes, or null while its other delimiter is none.
 * @param {{header: string, delimiter: string, other: string, encoding: string}} form
 */
export function optionsOf(form) {
  const options = {};
  if (form.header !== "auto") {
    options.header = form.header === "yes";
  }
  if (form.delimiter === "other") {
    if (!isDelimiter(form.other)) {
      return null;
    }
    options.delimiter = form.other;
  } else if (form.delimiter !== "auto") {
    options.delimiter = NAMES.get(form.delimiter);
  }
  if (form.encoding !== "auto") {
    options.encoding = form.encoding;
  }
  return options;
}
