// The column menu's decisions, apart from the DOM: which conditions a column
// offers, the filter rule a form makes and the form a rule makes, the filter
// by values, and the type the user chose. Rules are those presentation/
// filters.rs reads.

/** The orders of number and date conditions, as filters.rs names them. */
const ORDERS = ["gt", "lt", "ge", "le", "eq", "ne", "between"];
/** The text conditions, as filters.rs names them. */
const TEXTS = ["contains", "not-contains", "equals", "not-equals", "starts-with", "ends-with"];

/**
 * The conditions a column of type `type` offers, in the menu's order: a
 * number or date column's own first, then every text one. Each is
 * "<kind>" or "<kind>:<test>".
 * @param {"text" | "number" | "date"} type
 * @returns {string[]}
 */
export function conditionsFor(type) {
  const own = type === "text" ? [] : ORDERS.map((order) => `${type}:${order}`);
  return [...own, ...TEXTS.map((test) => `text:${test}`), "empty", "not-empty", "regex"];
}

/**
 * What a condition needs typed: no value, one, or two (a range).
 * @param {string} condition
 * @returns {0 | 1 | 2}
 */
export function boundsOf(condition) {
  if (condition === "empty" || condition === "not-empty") {
    return 0;
  }
  return condition.endsWith(":between") ? 2 : 1;
}

/**
 * Whether case and accents can count for a condition: text and regex.
 * @param {string} condition
 */
export function caseMatters(condition) {
  return condition === "regex" || condition.startsWith("text:");
}

/**
 * The rule a filled-in form makes: null, no filter, when the condition
 * needs a value and none was typed.
 * @param {{condition: string, value: string, to: string, sensitive: boolean,
 *   format: "brazilian" | "american" | null}} form `format` is the one the
 *   user chose for the column, if any
 */
export function ruleOf(form) {
  if (boundsOf(form.condition) > 0 && form.value.trim() === "") {
    return null;
  }
  const [kind, test] = form.condition.split(":");
  switch (kind) {
    case "text":
      return { kind, test, text: form.value, sensitive: form.sensitive };
    case "regex":
      return { kind, pattern: form.value, sensitive: form.sensitive };
    case "number":
    case "date":
      return {
        kind,
        order: test,
        value: form.value,
        to: test === "between" ? form.to : null,
        format: form.format,
      };
    default:
      return { kind };
  }
}

/**
 * The form a rule fills in, to change it; a column with no condition gets
 * its first one.
 * @param {object | undefined} rule
 * @param {"text" | "number" | "date"} type
 */
export function formOf(rule, type) {
  const blank = { condition: conditionsFor(type)[0], value: "", to: "", sensitive: false };
  switch (rule?.kind) {
    case "text":
      return {
        ...blank,
        condition: `text:${rule.test}`,
        value: rule.text,
        sensitive: rule.sensitive,
      };
    case "regex":
      return { ...blank, condition: "regex", value: rule.pattern, sensitive: rule.sensitive };
    case "number":
    case "date":
      return {
        ...blank,
        condition: `${rule.kind}:${rule.order}`,
        value: rule.value,
        to: rule.to ?? "",
      };
    case "empty":
    case "not-empty":
      return { ...blank, condition: rule.kind };
    default:
      return blank;
  }
}

/**
 * The filter on a column, if any.
 * @param {{column: number, rule: object}[]} filters
 * @param {number} column
 */
export function ruleFor(filters, column) {
  return filters.find((filter) => filter.column === column)?.rule;
}

/**
 * The filters with the one on `column` replaced by `rule`, or taken out
 * with null; in column order.
 * @param {{column: number, rule: object}[]} filters
 * @param {number} column
 * @param {object | null} rule
 */
export function withRule(filters, column, rule) {
  const others = filters.filter((filter) => filter.column !== column);
  const all = rule ? [...others, { column, rule }] : others;
  return all.sort((a, b) => a.column - b.column);
}

/**
 * Which tab the menu opens on: the one of the filter in place, else by
 * values for a column with fixed options, else by condition.
 * @param {object | undefined} rule
 * @param {{options: string[] | null}} column
 * @returns {"values" | "condition"}
 */
export function initialTab(rule, column) {
  if (rule) {
    return rule.kind === "values" ? "values" : "condition";
  }
  return column.options ? "values" : "condition";
}

/**
 * The values ticked when the list opens: those of a filter by values in
 * place, or all.
 * @param {object | undefined} rule
 * @param {[string, number][]} values the column's values and their counts
 * @returns {{checked: Set<string>, blanks: boolean}}
 */
export function initialChecks(rule, values) {
  if (rule?.kind === "values") {
    return { checked: new Set(rule.values), blanks: rule.blanks };
  }
  return { checked: new Set(values.map(([value]) => value)), blanks: true };
}

/**
 * The filter the ticked values make: none when every value is ticked,
 * blanks included where there are any.
 * @param {{values: [string, number][], blanks: number}} counts
 * @param {Set<string>} checked
 * @param {boolean} blanks whether blank cells are ticked
 */
export function valuesRule(counts, checked, blanks) {
  const kept = counts.values.map(([value]) => value).filter((value) => checked.has(value));
  if (kept.length === counts.values.length && (blanks || counts.blanks === 0)) {
    return null;
  }
  return { kind: "values", values: kept, blanks };
}

/**
 * A text with case and accents left out, as the values search compares.
 * @param {string} text
 */
export function folded(text) {
  return text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
}

/**
 * The values the search leaves in the list.
 * @param {[string, number][]} values
 * @param {string} query
 */
export function searched(values, query) {
  const wanted = folded(query.trim());
  return values.filter(([value]) => folded(value).includes(wanted));
}

/**
 * How the interface's language writes numbers and dates.
 * @param {string} language its tag
 */
export function languageFormat(language) {
  return language === "pt-BR" ? "brazilian" : "american";
}

/**
 * The type the menu shows for a column: "auto" when the user chose none.
 * @param {{type: string | null, chosen: boolean, format: string | null}} column
 * @param {string} language the interface's language tag
 */
export function typeForm(column, language) {
  return {
    kind: column.chosen ? column.type : "auto",
    format: column.format ?? languageFormat(language),
  };
}

/**
 * The choice the type form makes, as presentation/choices.rs reads it:
 * null to read the column as found.
 * @param {{kind: string, format: string}} form
 */
export function typeChoice(form) {
  return form.kind === "auto" ? null : { kind: form.kind, format: form.format };
}

/**
 * The type a column's values are read as, with the form's choice.
 * @param {{kind: string}} form
 * @param {{detected: string | null}} column
 * @returns {"text" | "number" | "date"}
 */
export function typeOf(form, column) {
  return form.kind === "auto" ? (column.detected ?? "text") : form.kind;
}

/**
 * The format a number or date rule carries: the chosen one, or null to read
 * the column as found.
 * @param {{kind: string, format: string}} form
 */
export function ruleFormat(form) {
  return form.kind === "number" || form.kind === "date" ? form.format : null;
}

/**
 * The translation key of an example of what a condition's bounds look like
 * in the column's format, or null for one that takes any text.
 * @param {string} condition
 * @param {{kind: string, format: string}} form
 * @param {{format: string | null}} column
 * @param {string} language the interface's language tag
 */
export function exampleKey(condition, form, column, language) {
  const kind = condition.split(":")[0];
  if (kind !== "number" && kind !== "date") {
    return null;
  }
  const format = form.kind === "auto" ? (column.format ?? languageFormat(language)) : form.format;
  return `menu.example.${kind}.${format}`;
}

/**
 * Whether two lists of filters, or two type choices, are the same, whatever
 * the order of their keys: Rust sends them back with the keys sorted.
 * @param {unknown} a
 * @param {unknown} b
 */
export function same(a, b) {
  return canonical(a) === canonical(b);
}

/** JSON with the keys of every object in order. */
function canonical(value) {
  return JSON.stringify(value, (_key, inner) =>
    inner && typeof inner === "object" && !Array.isArray(inner)
      ? Object.fromEntries(Object.entries(inner).sort())
      : inner,
  );
}
