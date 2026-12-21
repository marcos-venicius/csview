import assert from "node:assert/strict";
import { test } from "node:test";

import {
  barKey,
  editorKey,
  fieldTop,
  moved,
  nativeBreak,
  optionsAbove,
  stepped,
  suggestions,
  typedStart,
  unheldText,
} from "./editing.js";

// Key events as WebKitGTK sends them: their fields live on the prototype.
const press = (key, held = {}) =>
  Object.create({
    key,
    code: held.code ?? "",
    ctrlKey: held.ctrl === true,
    shiftKey: held.shift === true,
    altKey: held.alt === true,
  });

test("typing a character starts editing with it", () => {
  assert.equal(typedStart(press("a")), "a");
  assert.equal(typedStart(press("A", { shift: true })), "A");
  assert.equal(typedStart(press("é")), "é");
  assert.equal(typedStart(press("😀")), "😀");
  assert.equal(typedStart(press(" ")), " ");
  assert.equal(typedStart(press("1")), "1");
});

test("a shortcut or a key that types nothing does not", () => {
  assert.equal(typedStart(press("a", { ctrl: true })), null);
  assert.equal(typedStart(press("a", { alt: true })), null);
  assert.equal(typedStart(press(" ", { shift: true })), null, "Shift+Space selects the row");
  assert.equal(typedStart(press("Enter")), null);
  assert.equal(typedStart(press("F2")), null);
  assert.equal(typedStart(press("Dead")), null);
  assert.equal(typedStart(press("Unidentified", { code: "Tab" })), null);
});

const typed = { typed: true, listing: false };
const opened = { typed: false, listing: false };
const listing = { typed: false, listing: true };

test("Enter and Tab write the cell and move", () => {
  assert.equal(editorKey(press("Enter"), opened), "down");
  assert.equal(editorKey(press("Enter", { shift: true }), opened), "up");
  assert.equal(editorKey(press("Tab"), opened), "right");
  assert.equal(editorKey(press("Tab", { shift: true }), opened), "left");
  assert.equal(
    editorKey(press("Unidentified", { code: "Tab", shift: true }), opened),
    "left",
    "WebKitGTK's Shift+Tab",
  );
});

test("Esc gives up, Alt+Enter and Ctrl+Enter break the line", () => {
  assert.equal(editorKey(press("Escape"), typed), "cancel");
  assert.equal(editorKey(press("Enter", { alt: true }), opened), "break");
  assert.equal(editorKey(press("Enter", { ctrl: true }), opened), "break");
  assert.equal(editorKey(press("Enter", { ctrl: true, shift: true }), opened), "break");
});

test("the arrows move on only when editing started by typing", () => {
  assert.equal(editorKey(press("ArrowDown"), typed), "down");
  assert.equal(editorKey(press("ArrowUp"), typed), "up");
  assert.equal(editorKey(press("ArrowRight"), typed), "right");
  assert.equal(editorKey(press("ArrowLeft"), typed), "left");
  assert.equal(editorKey(press("ArrowLeft"), opened), null);
  assert.equal(editorKey(press("ArrowDown"), opened), null);
  // With a modifier they belong to the text field.
  assert.equal(editorKey(press("ArrowLeft", { shift: true }), typed), null);
  assert.equal(editorKey(press("ArrowLeft", { ctrl: true }), typed), null);
  assert.equal(editorKey(press("ArrowLeft", { alt: true }), typed), null);
  assert.equal(editorKey(press("a"), typed), null);
  assert.equal(editorKey(press("Home"), typed), null);
});

test("with options shown, up and down go through them", () => {
  assert.equal(editorKey(press("ArrowDown"), listing), "next");
  assert.equal(editorKey(press("ArrowUp"), listing), "previous");
  assert.equal(editorKey(press("ArrowDown"), { typed: true, listing: true }), "next");
  assert.equal(editorKey(press("ArrowLeft"), { typed: true, listing: true }), "left");
  assert.equal(editorKey(press("ArrowLeft"), listing), null);
});

test("the active cell moves within the grid", () => {
  const size = { rows: 3, columns: 2 };
  assert.deepEqual(moved({ row: 0, column: 0 }, "down", size), { row: 1, column: 0 });
  assert.deepEqual(moved({ row: 2, column: 0 }, "down", size), { row: 2, column: 0 });
  assert.deepEqual(moved({ row: 0, column: 0 }, "up", size), { row: 0, column: 0 });
  assert.deepEqual(moved({ row: 1, column: 1 }, "up", size), { row: 0, column: 1 });
  assert.deepEqual(moved({ row: 1, column: 0 }, "right", size), { row: 1, column: 1 });
  assert.deepEqual(moved({ row: 1, column: 1 }, "right", size), { row: 1, column: 1 });
  assert.deepEqual(moved({ row: 1, column: 1 }, "left", size), { row: 1, column: 0 });
  assert.deepEqual(moved({ row: 1, column: 0 }, "left", size), { row: 1, column: 0 });
  assert.deepEqual(moved({ row: 0, column: 0 }, "down", { rows: 0, columns: 0 }), {
    row: 0,
    column: 0,
  });
});

test("the options that hold what is typed", () => {
  const options = ["São Paulo", "Rio", "Paraná"];
  assert.deepEqual(suggestions(options, "", ""), options);
  assert.deepEqual(suggestions(options, "pa", "pa"), ["São Paulo", "Paraná"]);
  assert.deepEqual(suggestions(options, " SAO ", " SAO "), ["São Paulo"]);
  assert.deepEqual(suggestions(options, "x", "x"), []);
  assert.deepEqual(suggestions(null, "pa", "pa"), []);
});

test("an option typed in full leaves nothing to offer", () => {
  const options = ["SP", "RJ", "São Paulo"];
  assert.deepEqual(suggestions(options, "RJ", "RJ"), []);
  assert.deepEqual(suggestions(options, "rj", "rj"), ["RJ"], "not quite it");
  assert.deepEqual(suggestions(options, "SP", "SP"), [], "the only one that holds it");
  assert.deepEqual(
    suggestions(["Rio", "Rio Branco"], "Rio", "Rio"),
    ["Rio", "Rio Branco"],
    "typed in full, but others hold it too",
  );
  // Opened on the cell's value, every option is offered.
  assert.deepEqual(suggestions(options, "", "RJ"), options);
  assert.deepEqual(suggestions(["RJ"], "", "RJ"), []);
});

test("going through the options goes round", () => {
  assert.equal(stepped(-1, "next", 3), 0);
  assert.equal(stepped(0, "next", 3), 1);
  assert.equal(stepped(2, "next", 3), 0);
  assert.equal(stepped(-1, "previous", 3), 2);
  assert.equal(stepped(0, "previous", 3), 2);
  assert.equal(stepped(2, "previous", 3), 1);
  assert.equal(stepped(-1, "next", 0), -1);
  assert.equal(stepped(1, "previous", 0), -1);
});

test("the question names the characters and the encoding", () => {
  const t = (key, values) => `${key} ${JSON.stringify(values ?? {})}`;
  assert.equal(
    unheldText(t, { missing: "→✓", encoding: "windows-1252" }),
    'unheld.text {"characters":"→ ✓","encoding":"encoding.windows-1252 {}"}',
  );
});

test("the field stays on the cell while it fits", () => {
  assert.equal(fieldTop(54, 27, 600), 54);
  assert.equal(fieldTop(573, 27, 600), 573, "the last row that fits whole");
});

test("a field past the bottom goes up as far as it must", () => {
  assert.equal(fieldTop(580, 27, 600), 573);
  assert.equal(fieldTop(540, 108, 600), 492, "several lines");
  assert.equal(fieldTop(27, 900, 600), 0, "never above the rows");
});

test("the options go under the field unless only above has room", () => {
  const field = { top: 300, bottom: 327 };
  assert.equal(optionsAbove(field, 200, 600), false);
  assert.equal(optionsAbove(field, 273, 600), false, "exactly fits under");
  assert.equal(optionsAbove(field, 280, 600), true);
  assert.equal(optionsAbove(field, 300, 600), true, "exactly fits above");
  assert.equal(optionsAbove(field, 301, 600), false, "fits nowhere: under");
});

test("only the browser's own line breaks are refused", () => {
  assert.equal(nativeBreak("insertLineBreak"), true);
  assert.equal(nativeBreak("insertParagraph"), true);
  assert.equal(nativeBreak("insertText"), false);
  assert.equal(nativeBreak("insertFromPaste"), false);
  assert.equal(nativeBreak("deleteContentBackward"), false);
});

test("in the edit bar Enter breaks the line, Shift+Enter writes", () => {
  assert.equal(barKey(press("Enter")), "break");
  assert.equal(barKey(press("Enter", { shift: true })), "commit");
  assert.equal(barKey(press("Enter", { shift: true, ctrl: true })), "break");
  assert.equal(barKey(press("Enter", { shift: true, alt: true })), "break");
  assert.equal(barKey(press("Enter", { alt: true })), "break");
  assert.equal(barKey(press("Enter", { ctrl: true })), "break");
  assert.equal(barKey(press("Escape")), "cancel");
  assert.equal(barKey(press("Tab")), "right");
  assert.equal(barKey(press("Tab", { shift: true })), "left");
  assert.equal(barKey(press("Unidentified", { code: "Tab", shift: true })), "left");
  assert.equal(barKey(press("Tab", { ctrl: true })), null, "the next tab");
  assert.equal(barKey(press("Tab", { alt: true })), null);
  assert.equal(barKey(press("ArrowDown")), null);
  assert.equal(barKey(press("a")), null);
});
