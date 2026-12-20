import assert from "node:assert/strict";
import { test } from "node:test";

import { formOf, isDelimiter, optionsOf } from "./fileoptions.js";

test("delimiters", () => {
  for (const text of [",", ";", "\t", "|", "=", " ", "a", "\x7f"]) {
    assert.equal(isDelimiter(text), true, JSON.stringify(text));
  }
  for (const text of ["", ";;", '"', "\r", "\n", "\x80", "é", "€"]) {
    assert.equal(isDelimiter(text), false, JSON.stringify(text));
  }
});

test("nothing chosen is all automatic", () => {
  const form = formOf({});
  assert.deepEqual(form, { header: "auto", delimiter: "auto", other: "", encoding: "auto" });
  assert.deepEqual(optionsOf(form), {});
});

test("every choice, there and back", () => {
  const cases = [
    [{ header: true }, { header: "yes" }],
    [{ header: false }, { header: "no" }],
    [{ delimiter: "," }, { delimiter: "comma" }],
    [{ delimiter: ";" }, { delimiter: "semicolon" }],
    [{ delimiter: "\t" }, { delimiter: "tab" }],
    [{ delimiter: "|" }, { delimiter: "pipe" }],
    [{ delimiter: "=" }, { delimiter: "other", other: "=" }],
    [{ encoding: "utf-8" }, { encoding: "utf-8" }],
    [{ encoding: "windows-1252" }, { encoding: "windows-1252" }],
  ];
  for (const [options, changed] of cases) {
    const form = formOf(options);
    assert.deepEqual(form, { ...formOf({}), ...changed }, JSON.stringify(options));
    assert.deepEqual(optionsOf(form), options);
  }
});

test("an other delimiter that is none makes no options", () => {
  const form = { ...formOf({}), delimiter: "other" };
  assert.equal(optionsOf({ ...form, other: "" }), null);
  assert.equal(optionsOf({ ...form, other: '"' }), null);
  assert.deepEqual(optionsOf({ ...form, other: ":" }), { delimiter: ":" });
  // A delimiter typed and then not chosen counts for nothing.
  assert.deepEqual(optionsOf({ ...form, delimiter: "auto", other: '"' }), {});
});
