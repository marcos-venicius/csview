import assert from "node:assert/strict";
import { test } from "node:test";

import { diskBar } from "./diskbar.js";

const t = (key) => `<${key}>`;

test("nothing to say about a file as it was read", () => {
  assert.equal(diskBar(t, null, false), null);
  assert.equal(diskBar(t, null, true), null);
});

test("a file changed with no changes here offers to reload", () => {
  assert.deepEqual(diskBar(t, "changed", false), {
    text: "<disk.changed>",
    buttons: [{ action: "reload", label: "<disk.reload>" }],
    close: true,
  });
});

test("a file changed over changes here asks which to keep", () => {
  assert.deepEqual(diskBar(t, "changed", true), {
    text: "<disk.changed_modified>",
    buttons: [
      { action: "reload-discard", label: "<disk.reload_discard>" },
      { action: "keep", label: "<disk.keep>" },
    ],
    close: false,
  });
});

test("a file gone says so, with or without changes", () => {
  const gone = { text: "<disk.gone>", buttons: [], close: true };
  assert.deepEqual(diskBar(t, "gone", false), gone);
  assert.deepEqual(diskBar(t, "gone", true), gone);
});
