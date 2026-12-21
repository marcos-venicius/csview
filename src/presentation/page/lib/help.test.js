import assert from "node:assert/strict";
import { test } from "node:test";

import { foldedWithPlaces, helpGroups, matchRange, searchHelp } from "./help.js";

test("the help lists the shortcuts by where they work", () => {
  const table = [
    ["move", ["↑"], "grid"],
    ["edit", ["F2"], "grid"],
    ["line_break", ["Alt+Enter"], "editing"],
    ["undo", ["Ctrl+Z"], "window"],
    ["copy", ["Ctrl+C"], "grid"],
  ];
  assert.deepEqual(helpGroups(table), [
    {
      context: "grid",
      shortcuts: [
        ["move", ["↑"]],
        ["edit", ["F2"]],
        ["copy", ["Ctrl+C"]],
      ],
    },
    { context: "editing", shortcuts: [["line_break", ["Alt+Enter"]]] },
    { context: "window", shortcuts: [["undo", ["Ctrl+Z"]]] },
  ]);
  assert.deepEqual(helpGroups([]), []);
});

test("searched text has no case, accents or spaces, and knows where it came from", () => {
  assert.deepEqual(foldedWithPlaces("Á b"), { folded: "ab", from: [0, 2] });
  assert.deepEqual(foldedWithPlaces("a😀b"), { folded: "a😀b", from: [0, 1, 1, 3] });
  assert.deepEqual(foldedWithPlaces(""), { folded: "", from: [] });
});

test("the part of the text that matched", () => {
  assert.deepEqual(matchRange("Limpar a seleção", "seleção"), { start: 9, end: 16 });
  assert.deepEqual(matchRange("Limpar a seleção", "SELECAO"), { start: 9, end: 16 });
  assert.deepEqual(
    matchRange("Limpar a seleção", "ra se"),
    { start: 5, end: 11 },
    "across a space",
  );
  assert.deepEqual(matchRange("Ctrl+Shift+Z", "shift + z"), { start: 5, end: 12 });
  assert.deepEqual(matchRange("Limpar", "L"), { start: 0, end: 1 });
  assert.deepEqual(matchRange("ação", "o"), { start: 3, end: 4 }, "to the last character");
  assert.deepEqual(matchRange("a😀", "😀"), { start: 1, end: 3 }, "a character in two units");
});

test("nothing matches a blank search or a missing text", () => {
  assert.equal(matchRange("Desfazer", ""), null);
  assert.equal(matchRange("Desfazer", "  "), null);
  assert.equal(matchRange("Desfazer", "refazer"), null);
});

const groups = [
  {
    context: "grid",
    shortcuts: [
      { label: "Editar a célula", keys: ["F2", "Enter"] },
      { label: "Copiar a seleção", keys: ["Ctrl+C"] },
    ],
  },
  { context: "window", shortcuts: [{ label: "Desfazer", keys: ["Ctrl+Z"] }] },
];

test("a blank search shows every shortcut, nothing marked", () => {
  const shown = searchHelp(groups, " ");
  assert.equal(shown.length, 2);
  assert.deepEqual(shown[0].rows[0], {
    label: "Editar a célula",
    keys: ["F2", "Enter"],
    mark: null,
    keyMarks: [false, false],
  });
  assert.equal(shown[0].rows.length, 2);
});

test("a search keeps what matches, by its text or its keys", () => {
  assert.deepEqual(searchHelp(groups, "celula"), [
    {
      context: "grid",
      rows: [
        {
          label: "Editar a célula",
          keys: ["F2", "Enter"],
          mark: { start: 9, end: 15 },
          keyMarks: [false, false],
        },
      ],
    },
  ]);
  assert.deepEqual(searchHelp(groups, "ctrl"), [
    {
      context: "grid",
      rows: [{ label: "Copiar a seleção", keys: ["Ctrl+C"], mark: null, keyMarks: [true] }],
    },
    {
      context: "window",
      rows: [{ label: "Desfazer", keys: ["Ctrl+Z"], mark: null, keyMarks: [true] }],
    },
  ]);
  assert.deepEqual(searchHelp(groups, "enter")[0].rows[0].keyMarks, [false, true]);
  assert.deepEqual(searchHelp(groups, "nada"), []);
});
