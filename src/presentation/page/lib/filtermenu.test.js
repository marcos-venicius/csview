import assert from "node:assert/strict";
import { test } from "node:test";

import {
  boundsOf,
  caseMatters,
  conditionsFor,
  exampleKey,
  folded,
  formOf,
  initialChecks,
  initialTab,
  languageFormat,
  ruleFor,
  ruleFormat,
  ruleOf,
  same,
  searched,
  typeChoice,
  typeForm,
  typeOf,
  valuesRule,
  withRule,
} from "./filtermenu.js";

const TEXT = [
  "text:contains",
  "text:not-contains",
  "text:equals",
  "text:not-equals",
  "text:starts-with",
  "text:ends-with",
  "empty",
  "not-empty",
  "regex",
];

test("a text column offers text, emptiness and regex", () => {
  assert.deepEqual(conditionsFor("text"), TEXT);
});

test("number and date columns offer their own first, then all the rest", () => {
  const orders = ["gt", "lt", "ge", "le", "eq", "ne", "between"];
  assert.deepEqual(conditionsFor("number"), [...orders.map((o) => `number:${o}`), ...TEXT]);
  assert.deepEqual(conditionsFor("date"), [...orders.map((o) => `date:${o}`), ...TEXT]);
});

test("bounds a condition needs", () => {
  assert.equal(boundsOf("empty"), 0);
  assert.equal(boundsOf("not-empty"), 0);
  assert.equal(boundsOf("text:contains"), 1);
  assert.equal(boundsOf("regex"), 1);
  assert.equal(boundsOf("number:gt"), 1);
  assert.equal(boundsOf("number:between"), 2);
  assert.equal(boundsOf("date:between"), 2);
});

test("case and accents count only for text and regex", () => {
  assert.equal(caseMatters("text:equals"), true);
  assert.equal(caseMatters("regex"), true);
  assert.equal(caseMatters("number:eq"), false);
  assert.equal(caseMatters("empty"), false);
  assert.equal(caseMatters("date:lt"), false);
});

const form = (condition, extra = {}) => ({
  condition,
  value: "x",
  to: "y",
  sensitive: true,
  format: "american",
  ...extra,
});

test("rules from forms", () => {
  assert.deepEqual(ruleOf(form("text:starts-with")), {
    kind: "text",
    test: "starts-with",
    text: "x",
    sensitive: true,
  });
  assert.deepEqual(ruleOf(form("regex", { sensitive: false })), {
    kind: "regex",
    pattern: "x",
    sensitive: false,
  });
  assert.deepEqual(ruleOf(form("number:gt")), {
    kind: "number",
    order: "gt",
    value: "x",
    to: null,
    format: "american",
  });
  assert.deepEqual(ruleOf(form("date:between", { format: null })), {
    kind: "date",
    order: "between",
    value: "x",
    to: "y",
    format: null,
  });
  assert.deepEqual(ruleOf(form("empty", { value: "" })), { kind: "empty" });
  assert.deepEqual(ruleOf(form("not-empty")), { kind: "not-empty" });
});

test("forms from rules, back to the same rules", () => {
  const rules = [
    { kind: "text", test: "ends-with", text: "a", sensitive: true },
    { kind: "regex", pattern: "^a", sensitive: false },
    { kind: "number", order: "between", value: "1", to: "2", format: null },
    { kind: "date", order: "lt", value: "2024-01-01", to: null, format: "brazilian" },
    { kind: "empty" },
    { kind: "not-empty" },
  ];
  for (const rule of rules) {
    const filled = { ...formOf(rule, "number"), format: rule.format ?? null };
    assert.deepEqual(ruleOf(filled), rule);
  }
});

test("a form with no rule, or a filter by values, starts on the first condition", () => {
  const blank = { condition: "date:gt", value: "", to: "", sensitive: false };
  assert.deepEqual(formOf(undefined, "date"), blank);
  assert.deepEqual(formOf({ kind: "values", values: [], blanks: true }, "date"), blank);
  assert.deepEqual(formOf(undefined, "text").condition, "text:contains");
  assert.deepEqual(formOf({ kind: "number", order: "eq", value: "1", to: null }, "number"), {
    ...blank,
    condition: "number:eq",
    value: "1",
  });
  assert.deepEqual(formOf({ kind: "empty" }, "text"), {
    condition: "empty",
    value: "",
    to: "",
    sensitive: false,
  });
});

const filters = [
  { column: 0, rule: { kind: "empty" } },
  { column: 3, rule: { kind: "not-empty" } },
];

test("the filter on a column", () => {
  assert.deepEqual(ruleFor(filters, 3), { kind: "not-empty" });
  assert.equal(ruleFor(filters, 1), undefined);
});

test("replacing, adding and taking out a column's filter", () => {
  const regex = { kind: "regex", pattern: "a", sensitive: false };
  assert.deepEqual(withRule(filters, 3, regex), [filters[0], { column: 3, rule: regex }]);
  assert.deepEqual(withRule(filters, 1, regex), [
    filters[0],
    { column: 1, rule: regex },
    filters[1],
  ]);
  assert.deepEqual(withRule(filters, 0, null), [filters[1]]);
  assert.deepEqual(withRule(filters, 5, null), filters);
  assert.equal(filters.length, 2, "the list given stays as it was");
});

test("the tab the menu opens on", () => {
  const plain = { options: null };
  const fixed = { options: ["a", "b"] };
  assert.equal(initialTab(undefined, plain), "condition");
  assert.equal(initialTab(undefined, fixed), "values");
  assert.equal(initialTab({ kind: "values" }, plain), "values");
  assert.equal(initialTab({ kind: "empty" }, fixed), "condition");
});

const counts = {
  values: [
    ["RJ", 2],
    ["SP", 5],
  ],
  blanks: 1,
};

test("ticks when the list opens", () => {
  assert.deepEqual(initialChecks(undefined, counts.values), {
    checked: new Set(["RJ", "SP"]),
    blanks: true,
  });
  assert.deepEqual(initialChecks({ kind: "empty" }, counts.values).blanks, true);
  assert.deepEqual(
    initialChecks({ kind: "values", values: ["SP", "MG"], blanks: false }, counts.values),
    { checked: new Set(["SP", "MG"]), blanks: false },
  );
});

test("the filter the ticks make", () => {
  assert.equal(valuesRule(counts, new Set(["RJ", "SP"]), true), null, "all ticked: no filter");
  assert.deepEqual(valuesRule(counts, new Set(["RJ", "SP"]), false), {
    kind: "values",
    values: ["RJ", "SP"],
    blanks: false,
  });
  assert.deepEqual(valuesRule(counts, new Set(["SP", "MG"]), true), {
    kind: "values",
    values: ["SP"],
    blanks: true,
  });
  assert.deepEqual(valuesRule(counts, new Set(), false), {
    kind: "values",
    values: [],
    blanks: false,
  });
  const noBlanks = { ...counts, blanks: 0 };
  assert.equal(valuesRule(noBlanks, new Set(["RJ", "SP"]), false), null, "no blank to leave out");
});

test("search ignores case and accents", () => {
  assert.equal(folded("São Ãé"), "sao ae");
  const values = [
    ["São Paulo", 1],
    ["Santos", 2],
    ["Rio", 3],
  ];
  assert.deepEqual(searched(values, " SAO "), [["São Paulo", 1]]);
  assert.deepEqual(searched(values, "s"), [
    ["São Paulo", 1],
    ["Santos", 2],
  ]);
  assert.deepEqual(searched(values, ""), values);
});

test("the type form", () => {
  const found = { type: "number", detected: "number", chosen: false, format: null };
  assert.deepEqual(typeForm(found, "pt-BR"), { kind: "auto", format: "brazilian" });
  assert.deepEqual(typeForm(found, "en-US"), { kind: "auto", format: "american" });
  const chosen = { type: "date", detected: "text", chosen: true, format: "american" };
  assert.deepEqual(typeForm(chosen, "pt-BR"), { kind: "date", format: "american" });
});

test("the choice the type form makes", () => {
  assert.equal(typeChoice({ kind: "auto", format: "brazilian" }), null);
  assert.deepEqual(typeChoice({ kind: "text", format: "brazilian" }), {
    kind: "text",
    format: "brazilian",
  });
});

test("the type the column is read as", () => {
  assert.equal(typeOf({ kind: "auto" }, { detected: "date" }), "date");
  assert.equal(typeOf({ kind: "auto" }, { detected: null }), "text");
  assert.equal(typeOf({ kind: "number" }, { detected: "date" }), "number");
});

test("the format a rule carries", () => {
  assert.equal(ruleFormat({ kind: "auto", format: "brazilian" }), null);
  assert.equal(ruleFormat({ kind: "text", format: "brazilian" }), null);
  assert.equal(ruleFormat({ kind: "number", format: "american" }), "american");
  assert.equal(ruleFormat({ kind: "date", format: "brazilian" }), "brazilian");
});

test("each language's format", () => {
  assert.equal(languageFormat("pt-BR"), "brazilian");
  assert.equal(languageFormat("en-US"), "american");
});

test("examples of bounds, in the column's format", () => {
  const auto = { kind: "auto", format: "american" };
  const found = { format: "brazilian" };
  const either = { format: null };
  assert.equal(exampleKey("text:contains", auto, found, "pt-BR"), null);
  assert.equal(exampleKey("regex", auto, found, "pt-BR"), null);
  assert.equal(exampleKey("empty", auto, found, "pt-BR"), null);
  assert.equal(exampleKey("number:gt", auto, found, "en-US"), "menu.example.number.brazilian");
  assert.equal(exampleKey("date:between", auto, either, "en-US"), "menu.example.date.american");
  assert.equal(exampleKey("date:eq", auto, either, "pt-BR"), "menu.example.date.brazilian");
  const chosen = { kind: "number", format: "american" };
  assert.equal(exampleKey("number:lt", chosen, found, "pt-BR"), "menu.example.number.american");
});

test("a condition with no value typed is no filter", () => {
  assert.equal(ruleOf(form("text:contains", { value: "" })), null);
  assert.equal(ruleOf(form("regex", { value: "  " })), null);
  assert.equal(ruleOf(form("number:between", { value: "", to: "2" })), null);
  assert.deepEqual(ruleOf(form("number:between", { value: "1", to: "" })).to, "");
  assert.deepEqual(ruleOf(form("text:equals", { value: " a" })).text, " a", "typed as typed");
  assert.deepEqual(ruleOf(form("not-empty", { value: "" })), { kind: "not-empty" });
});

test("the same filters, whatever the order of their keys", () => {
  const sent = [{ column: 1, rule: { kind: "values", values: ["a", "b"], blanks: true } }];
  const back = [{ rule: { blanks: true, kind: "values", values: ["a", "b"] }, column: 1 }];
  assert.equal(same(sent, back), true);
  assert.equal(same(sent, [{ ...back[0], column: 2 }]), false);
  assert.equal(same(sent, [{ ...back[0], rule: { ...back[0].rule, values: ["b", "a"] } }]), false);
  assert.equal(same(sent, []), false);
  assert.equal(same([], []), true);
  assert.equal(same(null, null), true);
  assert.equal(same(null, { kind: "text", format: "american" }), false);
  assert.equal(same({ a: 1 }, { a: "1" }), false);
  assert.equal(same({ a: [1] }, { a: { 0: 1 } }), false);
  assert.equal(same({ a: 1, b: 2 }, { a: 1 }), false);
  assert.equal(same({ a: 1 }, { a: 2 }), false);
  assert.equal(same([1, 23], [12, 3]), false);
  assert.equal(same({ b: { d: 1, c: 2 } }, { b: { c: 2, d: 1 } }), true, "nested keys too");
});
