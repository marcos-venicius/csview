// The page's DOM glue: it draws what Rust sends and forwards what the user
// does. Kept thin on purpose (CLAUDE.md, "Architecture"): anything that can
// be decided without the DOM lives in ../lib/, where it is tested.

import { numberFormat } from "../lib/format.js";
import { translator } from "../lib/i18n.js";
import { matches, tooltip } from "../lib/keys.js";
import { Grid } from "./grid.js";

const strings = JSON.parse(document.getElementById("strings").textContent);
const shortcuts = JSON.parse(document.getElementById("shortcuts").textContent);
const t = translator(strings);

/** Sends a message to Rust (see presentation/ipc.rs). */
function send(message) {
  window.ipc.postMessage(JSON.stringify(message));
}

const grid = new Grid(t, numberFormat(document.documentElement.lang), send);

/** What each action does, for the actions the page handles so far. */
const actions = {
  open: () => send({ type: "pick" }),
};

function translate() {
  for (const element of document.querySelectorAll("[data-i18n]")) {
    element.textContent = t(element.dataset.i18n);
  }
  for (const element of document.querySelectorAll("[data-i18n-label]")) {
    element.setAttribute("aria-label", t(element.dataset.i18nLabel));
  }
  for (const button of document.querySelectorAll("button[data-action]")) {
    const action = button.dataset.action;
    const label = t(`action.${action}`);
    if (button.dataset.label) {
      const keys = shortcuts[action] ?? [];
      button.replaceChildren(label, ...keys.map((combo) => kbd(combo)));
    } else {
      button.setAttribute("aria-label", label);
      button.title = tooltip(label, shortcuts[action]);
    }
  }
}

function kbd(text) {
  const element = document.createElement("kbd");
  element.textContent = text;
  return element;
}

document.addEventListener("click", (event) => {
  const button = event.target.closest("button[data-action]");
  if (button && !button.disabled) {
    actions[button.dataset.action]?.();
  }
});

document.addEventListener("keydown", (event) => {
  for (const [action, run] of Object.entries(actions)) {
    if ((shortcuts[action] ?? []).some((combo) => matches(event, combo))) {
      event.preventDefault();
      run();
      return;
    }
  }
});

/** What Rust calls (see presentation/window.rs). */
window.csview = {
  /** A new file is open: forget the last one. Its description follows. */
  opened() {
    grid.reset();
    document.getElementById("status-notice").textContent = "";
  },
  /** The open file's description, sent again as indexing goes on. */
  document(doc) {
    grid.setDocument(doc);
  },
  /** Rows the grid asked for. */
  rows(first, rows) {
    grid.setRows(first, rows);
  },
  /** Something failed: say so in the status bar, until the next file. */
  failed(message) {
    document.getElementById("status-notice").textContent = message;
  },
  /** Files are being dragged over the window, or no longer are. */
  dragging(over) {
    document.body.toggleAttribute("data-dragging", over);
    document.getElementById("start-heading").textContent = t(
      over ? "start.drop_here" : "start.heading",
    );
  },
};

translate();
send({ type: "ready" });
