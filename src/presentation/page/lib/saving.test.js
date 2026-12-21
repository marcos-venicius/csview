import assert from "node:assert/strict";
import { test } from "node:test";

import { closeQuestion } from "./saving.js";

const t = (key, values) => (values ? `${key} ${JSON.stringify(values)}` : key);

test("one file is named in the question", () => {
  assert.deepEqual(closeQuestion(t, ["a.csv"]), {
    text: 'close.text_one {"file":"a.csv"}',
    list: [],
    save: "close.save_one",
    discard: "close.discard_one",
  });
});

test("several files are listed under it", () => {
  assert.deepEqual(closeQuestion(t, ["a.csv", "b.csv"]), {
    text: "close.text",
    list: ["a.csv", "b.csv"],
    save: "close.save",
    discard: "close.discard",
  });
});
