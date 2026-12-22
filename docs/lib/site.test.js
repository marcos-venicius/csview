import assert from "node:assert/strict";
import { test } from "node:test";

import {
  LANGUAGES,
  MAX_TILT,
  PLATFORMS,
  pickLanguage,
  pickTheme,
  platformOf,
  THEMES,
  textOf,
  tilt,
} from "./site.js";

test("the site opens in the language chosen before", () => {
  assert.equal(pickLanguage("pt-BR", ["en-US"]), "pt-BR");
  assert.equal(pickLanguage("en-US", ["pt-BR"]), "en-US");
});

test("with none chosen, it follows the browser's first known language", () => {
  assert.equal(pickLanguage(null, ["pt-BR", "en-US"]), "pt-BR");
  assert.equal(pickLanguage(null, ["pt"]), "pt-BR");
  assert.equal(pickLanguage(null, ["PT-pt"]), "pt-BR", "any Portuguese");
  assert.equal(pickLanguage(null, ["de-DE", "pt-BR"]), "pt-BR", "past one it lacks");
  assert.equal(pickLanguage(null, ["en-GB", "pt-BR"]), "en-US", "English first");
  assert.equal(pickLanguage("fr-FR", ["pt-BR"]), "pt-BR", "a choice it lacks is ignored");
  assert.equal(pickLanguage(null, ["de-DE"]), "en-US");
  assert.equal(pickLanguage(null, []), "en-US");
  assert.deepEqual(LANGUAGES, ["en-US", "pt-BR"]);
});

test("a theme chosen before applies while the app still has it", () => {
  assert.equal(pickTheme("sereno-dark"), "sereno-dark");
  assert.equal(pickTheme("sereno-light"), "sereno-light");
  assert.equal(pickTheme("system"), null, "the desktop decides");
  assert.equal(pickTheme("gruvbox-dark"), null, "mark's, not csview's");
  assert.equal(pickTheme(null), null);
  assert.deepEqual(THEMES, ["system", "sereno-light", "sereno-dark"]);
});

test("a part's text is the language's, or the page's own", () => {
  assert.equal(textOf({ title: "Título" }, "title", "Title"), "Título");
  assert.equal(textOf({}, "title", "Title"), "Title");
  assert.equal(textOf(null, "title", "Title"), "Title");
  assert.equal(textOf({ empty: "" }, "empty", "Not"), "", "an empty text is a text");
});

test("a picture leans away from the pointer, its sheen under it", () => {
  assert.deepEqual(tilt(50, 25, 100, 50), { rotateX: 0, rotateY: 0, sheenX: 50, sheenY: 50 });
  assert.deepEqual(tilt(0, 0, 100, 50), {
    rotateX: MAX_TILT,
    rotateY: -MAX_TILT,
    sheenX: 0,
    sheenY: 0,
  });
  assert.deepEqual(tilt(100, 50, 100, 50), {
    rotateX: -MAX_TILT,
    rotateY: MAX_TILT,
    sheenX: 100,
    sheenY: 100,
  });
  assert.deepEqual(tilt(75, 12.5, 100, 50), { rotateX: 3, rotateY: 3, sheenX: 75, sheenY: 25 });
  assert.deepEqual(tilt(1, 1, 3, 3), { rotateX: 2, rotateY: -2, sheenX: 33.33, sheenY: 33.33 });
  assert.deepEqual(tilt(-40, 900, 100, 50), tilt(0, 50, 100, 50), "outside: at the edge");
  assert.deepEqual(tilt(500, -3, 100, 50), tilt(100, 0, 100, 50));
  assert.equal(MAX_TILT, 6);
});

test("no tilt shows as minus zero", () => {
  assert.ok(Object.is(tilt(50, 25, 100, 50).rotateX, 0));
  assert.ok(Object.is(tilt(50, 25, 100, 50).rotateY, 0));
  // Just past the middle, a lean too small to keep rounds to a plain zero.
  assert.ok(Object.is(tilt(50.0001, 25.0001, 100, 50).rotateX, 0));
  assert.ok(Object.is(tilt(49.9999, 24.9999, 100, 50).rotateY, 0));
});

test("the install section opens on the visitor's system", () => {
  assert.deepEqual(PLATFORMS, ["linux", "windows"]);
  assert.equal(
    platformOf("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0"),
    "windows",
  );
  assert.equal(platformOf("Mozilla/5.0 (X11; Linux x86_64) Gecko/20100101 Firefox/133.0"), "linux");
  assert.equal(platformOf("Mozilla/5.0 (Macintosh; Intel Mac OS X 14_7) Safari/605.1.15"), "linux");
  assert.equal(platformOf(""), "linux");
});
