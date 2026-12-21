// The column menu's DOM: a popover under a column's header to choose the
// column's type and filter it, by values or by a condition (FR-18, FR-21 to
// FR-24). It changes nothing until Apply (or Enter); Cancel, Esc or a click
// outside close it as it was. Every decision is in ../lib/filtermenu.js.

import {
  boundsOf,
  caseMatters,
  conditionsFor,
  exampleKey,
  formOf,
  initialChecks,
  initialTab,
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
} from "../lib/filtermenu.js";
import { markOf, sortedBy, unsorted } from "../lib/sortlist.js";
import { Modal } from "./modal.js";

const $ = (id) => document.getElementById(id);

/** The gap between the header and the menu, and the menu and the window's edge. */
const GAP = 4;

export class ColumnMenu extends Modal {
  /**
   * @param {(key: string, values?: object) => string} t
   * @param {(value: number) => string} count number formatter
   * @param {(message: object) => void} send message to Rust
   */
  constructor(t, count, send) {
    super("column-menu");
    this.t = t;
    this.count = count;
    this.send = send;
    this.listen();
  }

  /**
   * Opens the menu of column `column` of tab `tab`, as its description
   * `doc` has it, under `anchor`, its header.
   */
  openFor(tab, doc, column, anchor) {
    this.tab = tab;
    this.column = column;
    this.filters = doc.filters;
    this.sort = doc.sort;
    this.info = doc.columns[column];
    this.rule = ruleFor(doc.filters, column);
    this.language = document.documentElement.lang;
    this.type = typeForm(this.info, this.language);
    this.form = formOf(this.rule, typeOf(this.type, this.info));
    this.counts = null;
    this.checks = null;
    $("menu-title").textContent = this.info.title;
    $("menu-rename").hidden = !doc.header || doc.edits.lock !== "open";
    $("menu-clear").disabled = !this.rule;
    $("values-search").value = "";
    this.drawType();
    this.drawSort();
    this.drawConditions();
    this.select(initialTab(this.rule, this.info));
    this.drawValues();
    this.send({ type: "count-values", tab, column });
    this.show();
    this.place(anchor.getBoundingClientRect());
  }

  hide() {
    if (!this.open) {
      return;
    }
    super.hide();
    this.send({ type: "count-values", tab: this.tab, column: null });
  }

  /** The count of the column's values, as presentation/view.rs `values` makes it. */
  setCounts(tab, counts) {
    if (!this.open || tab !== this.tab || counts.column !== this.column) {
      return;
    }
    this.counts = counts;
    if (counts.complete && !counts.tooMany) {
      this.checks = initialChecks(this.rule, counts.values);
    }
    const waiting = document.activeElement === this.element.querySelector(".dialog");
    this.drawValues();
    // The search could not take the focus while the values were counted.
    if (waiting && this.tabShown() === "values") {
      this.initial().focus();
    }
  }

  /** The search, or the condition; the menu itself while the values are counted. */
  initial() {
    if (this.tabShown() === "condition") {
      return $("condition");
    }
    const search = $("values-search");
    return search.disabled ? this.element.querySelector(".dialog") : search;
  }

  /** Every control that shows, in order. */
  stops() {
    const controls = this.element.querySelectorAll("button, input, select");
    return [...controls].filter((control) => !control.disabled && control.offsetParent !== null);
  }

  /** Under the header, kept inside the window. */
  place(anchor) {
    const dialog = this.element.querySelector(".dialog");
    const left = Math.min(anchor.left, window.innerWidth - dialog.offsetWidth - GAP);
    const top = Math.min(anchor.bottom + GAP, window.innerHeight - dialog.offsetHeight - GAP);
    dialog.style.left = `${Math.max(GAP, left)}px`;
    dialog.style.top = `${Math.max(GAP, top)}px`;
  }

  tabShown() {
    return $("menu-values").hidden ? "condition" : "values";
  }

  select(tab) {
    for (const button of this.element.querySelectorAll(".segment")) {
      button.setAttribute("aria-selected", String(button.value === tab));
    }
    $("menu-values").hidden = tab !== "values";
    $("menu-condition").hidden = tab !== "condition";
  }

  /** The sort entries, named for the column's type, the one in place pressed. */
  drawSort() {
    const type = typeOf(this.type, this.info);
    const mark = markOf(this.sort, this.column);
    for (const button of [$("sort-ascending"), $("sort-descending")]) {
      button.textContent = this.t(`sort.${button.value}.${type}`);
      const arrow = button.value === "ascending" ? "↑" : "↓";
      button.setAttribute("aria-pressed", String(mark?.arrow === arrow));
    }
    $("sort-remove").hidden = mark === null;
  }

  drawType() {
    const detected = this.t(`type.${this.info.detected ?? "text"}`);
    $("menu-kind").options[0].textContent = this.t("type.auto", { type: detected });
    $("menu-kind").value = this.type.kind;
    $("menu-format").value = this.type.format;
    $("menu-format").hidden = this.type.kind === "auto" || this.type.kind === "text";
  }

  drawConditions() {
    const offered = conditionsFor(typeOf(this.type, this.info));
    if (!offered.includes(this.form.condition)) {
      this.form = { ...this.form, condition: offered[0] };
    }
    const select = $("condition");
    select.replaceChildren(
      ...offered.map((condition) => {
        const option = document.createElement("option");
        option.value = condition;
        option.textContent = this.t(`condition.${condition.replace(":", ".")}`);
        return option;
      }),
    );
    select.value = this.form.condition;
    this.drawBounds();
  }

  drawBounds() {
    const { condition } = this.form;
    const bounds = boundsOf(condition);
    const key = exampleKey(condition, this.type, this.info, this.language);
    const example = key ? this.t(key) : "";
    for (const [id, text, shown] of [
      ["condition-value", this.form.value, bounds >= 1],
      ["condition-to", this.form.to, bounds === 2],
    ]) {
      const input = $(id);
      input.hidden = !shown;
      input.value = text;
      input.placeholder = example;
    }
    $("condition-case").hidden = !caseMatters(condition);
    $("condition-sensitive").checked = this.form.sensitive;
  }

  drawValues() {
    const counts = this.counts;
    const ready = Boolean(counts?.complete && !counts.tooMany);
    $("values-all").disabled = !ready;
    $("values-none").disabled = !ready;
    $("values-search").disabled = !ready;
    if (!counts?.complete) {
      $("values-note").textContent = this.t("menu.counting", {
        percent: this.count(counts?.percent ?? 0),
      });
      $("values-list").replaceChildren();
      return;
    }
    if (counts.tooMany) {
      $("values-note").textContent = this.t("menu.too_many");
      $("values-list").replaceChildren();
      return;
    }
    const query = $("values-search").value;
    const shown = searched(counts.values, query);
    $("values-note").textContent =
      shown.length === 0 && counts.blanks === 0 ? this.t("menu.no_values") : "";
    const items = shown.map(([value, times]) =>
      this.item(value, times, this.checks.checked.has(value), (on) => {
        if (on) {
          this.checks.checked.add(value);
        } else {
          this.checks.checked.delete(value);
        }
      }),
    );
    if (counts.blanks > 0 && query.trim() === "") {
      const blanks = this.item(this.t("menu.blanks"), counts.blanks, this.checks.blanks, (on) => {
        this.checks.blanks = on;
      });
      blanks.classList.add("blanks");
      items.push(blanks);
    }
    $("values-list").replaceChildren(...items);
  }

  /** One value of the list: its box, its text and how many rows hold it. */
  item(text, times, checked, change) {
    const box = document.createElement("input");
    box.type = "checkbox";
    box.checked = checked;
    box.addEventListener("change", () => change(box.checked));
    const value = document.createElement("span");
    value.className = "value";
    value.textContent = text;
    const count = document.createElement("span");
    count.className = "count";
    count.textContent = this.count(times);
    const label = document.createElement("label");
    label.append(box, value, count);
    const item = document.createElement("li");
    item.append(label);
    return item;
  }

  /** Ticks or unticks every value the search shows. */
  tickAll(on) {
    const query = $("values-search").value;
    for (const [value] of searched(this.counts.values, query)) {
      if (on) {
        this.checks.checked.add(value);
      } else {
        this.checks.checked.delete(value);
      }
    }
    if (query.trim() === "") {
      this.checks.blanks = on;
    }
    this.drawValues();
  }

  /** The filter the menu makes, or the one in place when it cannot tell. */
  rulePicked() {
    if (this.tabShown() === "condition") {
      return ruleOf({ ...this.form, format: ruleFormat(this.type) });
    }
    if (!this.checks) {
      return this.rule ?? null;
    }
    return valuesRule(this.counts, this.checks.checked, this.checks.blanks);
  }

  apply() {
    const filters = withRule(this.filters, this.column, this.rulePicked());
    this.hide();
    // The filter first: when the type changes, it already carries the new format.
    if (!same(filters, this.filters)) {
      this.send({ type: "filter", tab: this.tab, filters });
    }
    this.applyType();
  }

  /** Sends the type chosen in the menu, when it changed. */
  applyType() {
    const choice = typeChoice(this.type);
    const before = typeChoice(typeForm(this.info, this.language));
    if (!same(choice, before)) {
      this.send({ type: "set-type", tab: this.tab, column: this.column, choice });
    }
  }

  sendSort(sort) {
    this.hide();
    this.send({ type: "sort", tab: this.tab, sort });
  }

  listen() {
    $("menu-rename").addEventListener("click", () => {
      const column = this.column;
      this.hide();
      this.rename?.(column);
    });
    for (const button of this.element.querySelectorAll(".segment")) {
      button.addEventListener("click", () => this.select(button.value));
    }
    $("menu-kind").addEventListener("change", (event) => {
      this.type = { ...this.type, kind: event.target.value };
      this.drawType();
      this.drawSort();
      this.drawConditions();
    });
    // A sort applies at once; a type chosen in the menu comes with it.
    for (const button of [$("sort-ascending"), $("sort-descending")]) {
      button.addEventListener("click", () => {
        this.applyType();
        this.sendSort(sortedBy(this.sort, this.column, button.value));
      });
    }
    $("sort-remove").addEventListener("click", () =>
      this.sendSort(unsorted(this.sort, this.column)),
    );
    $("menu-format").addEventListener("change", (event) => {
      this.type = { ...this.type, format: event.target.value };
      this.drawBounds();
    });
    $("condition").addEventListener("change", (event) => {
      this.form = { ...this.form, condition: event.target.value };
      this.drawBounds();
    });
    $("condition-value").addEventListener("input", (event) => {
      this.form = { ...this.form, value: event.target.value };
    });
    $("condition-to").addEventListener("input", (event) => {
      this.form = { ...this.form, to: event.target.value };
    });
    $("condition-sensitive").addEventListener("change", (event) => {
      this.form = { ...this.form, sensitive: event.target.checked };
    });
    $("values-search").addEventListener("input", () => this.drawValues());
    $("values-all").addEventListener("click", () => this.tickAll(true));
    $("values-none").addEventListener("click", () => this.tickAll(false));
    $("menu-apply").addEventListener("click", () => this.apply());
    $("menu-clear").addEventListener("click", () => {
      this.hide();
      this.send({
        type: "filter",
        tab: this.tab,
        filters: withRule(this.filters, this.column, null),
      });
    });
    this.element.addEventListener("keydown", (event) => {
      if (event.key === "Enter" && !event.target.closest("button")) {
        event.preventDefault();
        this.apply();
      }
    });
  }
}
