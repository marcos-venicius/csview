import assert from "node:assert/strict";
import { test } from "node:test";

import { translator } from "./i18n.js";

const t = translator({ hello: "Hello, {name}!", plain: "Plain", twice: "{a}{a}{b}" });

test("looks a key up", () => {
  assert.equal(t("plain"), "Plain");
});

test("a missing key shows itself", () => {
  assert.equal(t("nope"), "nope");
  assert.equal(t("toString"), "toString");
});

test("fills in values", () => {
  assert.equal(t("hello", { name: "Ana" }), "Hello, Ana!");
  assert.equal(t("twice", { a: 1, b: 0 }), "110");
});

test("leaves unknown placeholders alone", () => {
  assert.equal(t("hello"), "Hello, {name}!");
  assert.equal(t("hello", { other: "x", constructor: "y" }), "Hello, {name}!");
});
