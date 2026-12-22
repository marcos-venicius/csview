// The page's DOM glue: it draws what Rust sends and forwards what the user
// does. Kept thin on purpose (CLAUDE.md, "Architecture"): anything that can
// be decided without the DOM lives in ../lib/, where it is tested.

import { cellMenu } from "../lib/cellmenu.js";
import { canHide, titleAfterInsert, titleDue, titleMenu, wholeColumns } from "../lib/columns.js";
import { fileSize, numberFormat } from "../lib/format.js";
import { translator } from "../lib/i18n.js";
import { keyOf, matches, tooltip } from "../lib/keys.js";
import { CONFIRM_ABOVE, cellCount, copySize, rangeOf, sumFormat } from "../lib/selection.js";
import { cycle } from "../lib/tabs.js";
import { CellEditor } from "./celleditor.js";
import { CellMenu } from "./cellmenu.js";
import { ColumnMenu } from "./columnmenu.js";
import { CopyConfirm } from "./copyconfirm.js";
import { DiscardQuestion } from "./discard.js";
import { DiskBar } from "./diskbar.js";
import { dropdowns } from "./dropdown.js";
import { FileOptionsPanel } from "./fileoptions.js";
import { FindBar } from "./findbar.js";
import { GoToRow } from "./gotorow.js";
import { Grid } from "./grid.js";
import { HelpScreen } from "./help.js";
import { RecentList } from "./recent.js";
import { CloseQuestion, SaveAsQuestion } from "./saving.js";
import { scroller } from "./scroller.js";
import { SettingsScreen } from "./settings.js";
import { SortBar } from "./sortbar.js";
import { TabStrip } from "./tabs.js";
import { TitleEditor } from "./titleeditor.js";
import { UnheldQuestion } from "./unheld.js";

/** The shortcut table (presentation/shortcuts.rs): `[action, keys]` in order. */
const shortcutList = JSON.parse(document.getElementById("shortcuts").textContent);
const shortcuts = Object.fromEntries(shortcutList.map(([action, keys]) => [action, keys]));
/** The interface text, replaced when the user picks another language. */
let current = translator(JSON.parse(document.getElementById("strings").textContent));
const t = (key, values) => current(key, values);

/** Sends a message to Rust (see presentation/ipc.rs). */
function send(message) {
  window.ipc.postMessage(JSON.stringify(message));
}

// Every list to choose from is csview's own (FR-66); the file options
// forms, made later from their template, do the same for theirs.
dropdowns(document.body);

const language = () => document.documentElement.lang;
const grid = new Grid(t, numberFormat(language()), sumFormat(language()), send);
const strip = new TabStrip(t, send, () => grid.flush());
const settings = new SettingsScreen(send);
const help = new HelpScreen();
const recent = new RecentList(t, send);
const menu = new ColumnMenu(t, (value) => grid.count(value), send);
const fileOptions = new FileOptionsPanel(send);
const sortBar = new SortBar(t, send);
const findBar = new FindBar(t, grid, send);
const goTo = new GoToRow(t, grid, send);
const copyConfirm = new CopyConfirm();
const editor = new CellEditor(grid, send);
grid.editor = editor;
const unheld = new UnheldQuestion(t, send, () => grid.refresh());
const titles = new TitleEditor(t, send);
const contextMenu = new CellMenu();
// The system's menu (reload, inspect…) never opens: a right click opens
// only the menus csview has on purpose, in the grid and the tabs, which
// handle it before it gets here (FR-67).
document.addEventListener("contextmenu", (event) => event.preventDefault());
/** Does `action` of a menu: the item had the keyboard, the grid takes it back. */
function fromMenu(action) {
  document.getElementById("body").focus();
  action();
}
const discard = new DiscardQuestion(t);
/** Reads the file shown again from disk, its changes dropped when `discard` (FR-53). */
function reload(discardChanges) {
  if (grid.doc) {
    editor.commit(null, false);
    send({ type: "reload", tab: shown, discard: discardChanges });
  }
}
const diskBar = new DiskBar(t, (action) => {
  if (action === "keep") {
    send({ type: "keep-disk", tab: shown });
  } else {
    reload(action === "reload-discard");
  }
});
const saveAs = new SaveAsQuestion(send);
const closing = new CloseQuestion(t, send);
help.draw(t, shortcutList);
// Every box that scrolls, by code (dom/scroller.js); a dialog's body reads
// the keys of the dialog, which has the keyboard while nothing in it does.
for (const body of document.querySelectorAll(".dialog-body")) {
  scroller(body, body.closest(".dialog"));
}
for (const id of ["start", "values-list", "cell-options"]) {
  scroller(document.getElementById(id));
}
/** Renames the title of `column` of the file shown, over its header (FR-35). */
function renameTitle(column) {
  if (!grid.doc?.header || grid.doc.edits.lock !== "open") {
    return;
  }
  const node = document.querySelector(`#header-inner [data-column="${column}"]`);
  if (node) {
    titles.start(shown, column, grid.doc.columns[column].title, node);
  }
}
grid.renameTitle = renameTitle;

/** The title to open for typing once the columns just asked for are there. */
let pendingTitle = null;
/** Whether the next tab shown is the new file the user just asked for. */
let newFileAsked = false;

/** Opens the title of `column` for typing, scrolled on screen first. */
function openTitle(column) {
  grid.activate({ row: grid.active.row, column });
  // Once the header is drawn with the column in it, which scrolling to it
  // may take a few frames to do.
  const tab = shown;
  let frames = 30;
  const tryOpen = () => {
    if (tab !== shown) {
      return;
    }
    if (document.querySelector(`#header-inner [data-column="${column}"]`)) {
      renameTitle(column);
    } else if (--frames > 0) {
      requestAnimationFrame(tryOpen);
    }
  };
  requestAnimationFrame(tryOpen);
}
menu.rename = renameTitle;
grid.contextMenu = (x, y) => {
  const selected = grid.selected();
  const rows =
    grid.total === 0
      ? 0
      : selected.toEnd
        ? grid.total - selected.top
        : selected.bottom - selected.top + 1;
  const locked = grid.doc.edits.lock !== "open";
  contextMenu.show(x, y, cellMenu(t, rows, grid.count(rows), locked, shortcuts), (action) =>
    fromMenu(() => actions[action]?.()),
  );
};
/** Changes whole columns of the file shown, `count` from `first` (FR-38). */
function changeColumns(type, first, count, more = {}) {
  if (grid.doc) {
    editor.commit(null, false);
    // The first column inserted has its title typed at once (FR-38).
    if (type === "insert-columns" && grid.doc.header) {
      const { length } = grid.doc.columns;
      pendingTitle = titleAfterInsert(shown, first, count, Boolean(more.right), length);
    }
    send({ type, tab: shown, first, count, ...more });
  }
}
grid.titleMenu = (x, y, columns) => {
  const locked = grid.doc.edits.lock !== "open";
  const { first, count } = columns;
  const look = {
    hidden: grid.doc.columns.some((column) => column.hidden),
    frozen: grid.doc.frozen,
    hideable: canHide(grid.doc.columns, first, count),
  };
  const titled = Boolean(grid.doc.header);
  const items = titleMenu(t, count, grid.count(count), locked, titled, shortcuts, look);
  contextMenu.show(x, y, items, (action) =>
    fromMenu(() => {
      if (action === "rename") {
        renameTitle(first);
      } else if (action === "hide_columns") {
        send({ type: "hide-columns", tab: shown, first, count });
      } else if (action === "unhide_columns") {
        send({ type: "show-columns", tab: shown });
      } else if (action === "freeze") {
        send({ type: "freeze", tab: shown, frozen: !look.frozen });
      } else if (action === "insert_columns_right") {
        changeColumns("insert-columns", first, count, { right: true });
      } else {
        changeColumns(action.replace("_", "-"), first, count);
      }
    }),
  );
};
grid.moveColumns = (first, count, to) => changeColumns("move-columns", first, count, { to });
grid.openMenu = (column, header) => {
  settings.hide();
  help.hide();
  menu.openFor(shown, grid.doc, column, header);
};

/** The id of the tab on screen: replies for any other are stale. */
let shown = 0;

/**
 * The copy asked of Rust: its tab, how many columns it has, to count its
 * cells, and whether it goes on in the background, which Esc stops.
 */
let copying = null;

function notice(text) {
  document.getElementById("status-notice").textContent = text;
}

/**
 * Copies the selection, asking first when it is very large (FR-44); `cut`
 * clears it once copied.
 */
function copySelection(cut = false) {
  if (!grid.doc) {
    return;
  }
  const selected = grid.selected();
  const tab = shown;
  const go = () => {
    copying = { tab, columns: selected.right - selected.left + 1, running: false };
    send({ type: cut ? "cut" : "copy", tab, range: rangeOf(selected) });
  };
  const cells = cellCount(selected);
  if (cells <= CONFIRM_ABOVE) {
    go();
    return;
  }
  const size = fileSize(t, language(), copySize(grid.doc, selected, grid.total));
  copyConfirm.ask(
    t("copy.confirm_title", { cells: grid.count(cells) }),
    t("copy.confirm_text", { size }),
    go,
  );
}

/**
 * Sends `type` for the cells selected, with `more`, once the grid has the
 * keyboard: a paste, or a change to whole rows (FR-36, FR-44).
 */
function onSelection(type, more = {}, onColumns = null) {
  if (grid.doc && document.activeElement === document.getElementById("body")) {
    // With whole columns selected, the action is on them (FR-38).
    const columns = onColumns && wholeColumns(grid.selected(), grid.selection.whole);
    if (columns) {
      changeColumns(onColumns, columns.first, columns.count);
      return;
    }
    send({ type, tab: shown, range: rangeOf(grid.selected()), ...more });
  }
}

/** Clears the cells selected (FR-33), once the grid has the keyboard. */
function clearCells() {
  if (grid.doc && document.activeElement === document.getElementById("body")) {
    send({ type: "clear", tab: shown, range: rangeOf(grid.selected()) });
  }
}

/** Asks Rust to take back the last change, or make it again with `redo`. */
function undo(redo) {
  if (grid.doc) {
    editor.commit(null, false);
    send({ type: redo ? "redo" : "undo", tab: shown });
  }
}

/** Whether the tab shown holds a new file, not saved yet (FR-65). */
let untitled = false;

/** Saves the file shown over itself or, `as`, asks how to save it elsewhere. */
function save(as) {
  if (!grid.doc) {
    return;
  }
  editor.commit(null, false);
  // A new file has nowhere to be saved over: it is saved as (FR-65).
  if (as || untitled) {
    saveAs.ask(shown, grid.doc);
  } else {
    send({ type: "save", tab: shown });
  }
}

/** Asks Rust to draw the grid of the file shown larger, smaller or at 100%. */
function zoom(change) {
  if (grid.doc) {
    send({ type: "zoom", tab: shown, change });
  }
}

/** What each action does, for the actions the page handles so far. */
const actions = {
  open: () => send({ type: "pick" }),
  save: () => save(false),
  save_as: () => save(true),
  reload: () => reload(false),
  new_tab: () => strip.add(),
  close_tab: () => strip.close(strip.active),
  next_tab: () => strip.select(cycle(strip.active, strip.list.length, 1)),
  previous_tab: () => strip.select(cycle(strip.active, strip.list.length, -1)),
  column_menu: () => grid.openActiveMenu(),
  select_row: () => grid.selectRows(),
  select_column: () => grid.selectColumns(),
  select_all: () => grid.selectAll(),
  clear_selection: () => grid.collapse(),
  zoom_in: () => zoom("in"),
  zoom_out: () => zoom("out"),
  zoom_reset: () => zoom("reset"),
  copy: () => copySelection(false),
  cut: () => {
    if (grid.doc?.edits.lock === "open") {
      copySelection(true);
    }
  },
  paste: () => onSelection("paste"),
  insert_rows: () => onSelection("insert-rows", {}, "insert-columns"),
  insert_rows_below: () => onSelection("insert-rows", { below: true }),
  duplicate_rows: () => onSelection("duplicate-rows"),
  delete_rows: () => onSelection("delete-rows", {}, "delete-columns"),
  edit: () => {
    if (document.activeElement === document.getElementById("body")) {
      editor.start();
    }
  },
  clear_cells: clearCells,
  undo: () => undo(false),
  redo: () => undo(true),
  find: () => {
    if (grid.doc) {
      menu.hide();
      goTo.hide();
      findBar.show(shown);
    }
  },
  go_to_row: () => {
    if (grid.doc) {
      menu.hide();
      goTo.openFor(shown, grid.doc);
    }
  },
  clear_filters: () => {
    if (grid.doc?.filters.length) {
      send({ type: "filter", tab: shown, filters: [] });
    }
  },
  // Ctrl+N opens it in a new tab; the start screen's button in its own.
  new_file: (button) => {
    newFileAsked = true;
    send({ type: "new-file", here: Boolean(button?.closest("#start")) });
  },
  file_options: () => {
    if (grid.doc && !untitled) {
      menu.hide();
      fileOptions.openFor(shown, strip.list[strip.active]?.name ?? "", grid.doc.options);
    }
  },
  settings: () => {
    help.hide();
    menu.hide();
    fileOptions.hide();
    settings.toggle();
  },
  help: () => {
    settings.hide();
    menu.hide();
    fileOptions.hide();
    help.toggle();
  },
};

/** What still works while a modal screen is open: opening the other one. */
const overModal = new Set(["settings", "help"]);

/** What acts on the grid's cells, and leaves a text field's keys alone. */
const onCells = new Set([
  "select_row",
  "select_column",
  "select_all",
  "clear_selection",
  "copy",
  "cut",
  "paste",
  "insert_rows",
  "duplicate_rows",
  "delete_rows",
  "edit",
  "clear_cells",
  "undo",
  "redo",
]);

/** Whether `element` takes typing, so that its own keys come first. */
function typing(element) {
  return element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement;
}

/** The start screen, for a tab with no file. */
function showStart() {
  diskBar.draw(null, false);
  document.getElementById("grid").hidden = true;
  document.getElementById("editbar").hidden = true;
  document.getElementById("start").hidden = false;
  for (const part of document.querySelectorAll("#status span, #status .status-button")) {
    part.textContent = "";
  }
  document.getElementById("status").classList.remove("working");
  document.getElementById("status-text").textContent = t("status.no_file");
  document.getElementById("clear-filters").disabled = true;
  document.getElementById("file-options-button").disabled = true;
  document.getElementById("find-button").disabled = true;
  document.getElementById("undo-button").disabled = true;
  document.getElementById("redo-button").disabled = true;
  document.getElementById("save-button").disabled = true;
  sortBar.draw(0, null);
}

function translate() {
  for (const element of document.querySelectorAll("[data-i18n]")) {
    element.textContent = t(element.dataset.i18n);
  }
  for (const element of document.querySelectorAll("[data-i18n-label]")) {
    element.setAttribute("aria-label", t(element.dataset.i18nLabel));
  }
  for (const element of document.querySelectorAll("[data-i18n-placeholder]")) {
    element.placeholder = t(element.dataset.i18nPlaceholder);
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
    actions[button.dataset.action]?.(button);
  }
});

document.addEventListener("keydown", (event) => {
  const modal =
    settings.open ||
    help.open ||
    menu.open ||
    fileOptions.open ||
    goTo.open ||
    copyConfirm.open ||
    unheld.open ||
    discard.open ||
    saveAs.open ||
    closing.open;
  if (copying?.running && keyOf(event) === "Escape" && !modal) {
    event.preventDefault();
    send({ type: "cancel-copy", tab: copying.tab });
    copying = null;
    notice(t("copy.cancelled"));
    return;
  }
  for (const [action, run] of Object.entries(actions)) {
    if (modal && !overModal.has(action)) {
      continue;
    }
    if (onCells.has(action) && typing(document.activeElement)) {
      continue;
    }
    if ((shortcuts[action] ?? []).some((combo) => matches(event, combo))) {
      event.preventDefault();
      run();
      return;
    }
  }
});

/** What Rust calls (see presentation/window.rs). */
window.csview = {
  /** The tab strip (presentation/sheet.rs, `strip`) and the tab shown. */
  tabs(list, active) {
    strip.draw(list, active);
  },
  /**
   * Show a tab: `{ id, file, untitled, view, zoom }`. A tab with a file has its
   * description follow; one without shows the start screen.
   */
  show(tab) {
    menu.hide();
    fileOptions.hide();
    goTo.hide();
    copyConfirm.hide();
    saveAs.hide();
    // The search was in the tab left: it stops there.
    findBar.hide();
    shown = tab.id;
    untitled = tab.untitled;
    // A new file's one column has its title typed at once (FR-65).
    pendingTitle = newFileAsked && untitled ? { tab: tab.id, column: 0, columns: 1 } : null;
    newFileAsked = false;
    grid.reset(tab.id, tab.view);
    grid.setZoom(tab.zoom);
    if (tab.file) {
      notice("");
    } else {
      showStart();
    }
  },
  /** Tab `tab`'s description, sent again as indexing goes on. */
  document(tab, doc) {
    if (tab === shown) {
      grid.setDocument(doc);
      document.getElementById("clear-filters").disabled = doc.filters.length === 0;
      document.getElementById("file-options-button").disabled = untitled;
      document.getElementById("find-button").disabled = false;
      document.getElementById("undo-button").disabled = !doc.edits.undo;
      document.getElementById("redo-button").disabled = !doc.edits.redo;
      const lock = doc.edits.lock;
      diskBar.draw(doc.edits.disk, doc.edits.modified);
      document.getElementById("save-button").disabled =
        (!doc.edits.modified && !untitled) || lock !== "open";
      document.getElementById("cell-content").readOnly = lock !== "open";
      const status = document.getElementById("status-lock");
      if (lock === "readonly") {
        status.textContent = t("save.readonly");
      } else if (lock === "open") {
        status.textContent = "";
      }
      sortBar.draw(tab, doc);
      findBar.update(tab, doc);
      const column = titleDue(pendingTitle, tab, doc);
      if (column >= 0) {
        pendingTitle = null;
        openTitle(column);
      }
    }
  },
  /** Tab `tab`'s grid is drawn at `percent` from now on. */
  zoom(tab, percent) {
    if (tab === shown) {
      grid.setZoom(percent);
    }
  },
  /** The count and the sum of the selection (presentation/view.rs). */
  measured(tab, measured) {
    if (tab === shown) {
      grid.setMeasured(measured);
    }
  },
  /** How far a copy in the background has got. */
  copying(tab, progress) {
    if (copying && tab === copying.tab) {
      copying.running = true;
      if (tab === shown) {
        notice(t("copy.copying", { percent: progress.percent }));
      }
    }
  },
  /** The copy is on the clipboard: `rows` rows. */
  copied(tab, rows) {
    if (copying && tab === copying.tab) {
      const cells = rows * copying.columns;
      copying = null;
      notice(t(cells === 1 ? "copy.done_one" : "copy.done", { cells: grid.count(cells) }));
    }
  },
  /** The count of a column's values, for its menu (presentation/view.rs). */
  values(tab, counts) {
    menu.setCounts(tab, counts);
  },
  /** Rows the grid of tab `tab` asked for. */
  rows(tab, first, rows, numbers, generation, found) {
    if (tab === shown) {
      grid.setRows(first, rows, numbers, generation, found);
    }
  },
  /** Where a step of the search went (presentation/window.rs, `find_step`). */
  found(tab, found) {
    findBar.found(tab, found);
  },
  /** The search's text cannot be looked for: why. */
  findFailed(reason) {
    findBar.failed(reason);
  },
  /** How far the save of tab `tab` has got. */
  saving(tab, progress) {
    if (tab === shown) {
      document.getElementById("status-lock").textContent = t("save.saving", {
        percent: progress.percent,
      });
    }
  },
  /** Tab `tab`'s file was saved, as `name`. */
  saved(tab, name) {
    if (tab === shown) {
      notice(t("save.done", { file: name }));
    }
  },
  /** Asks what to do with the unsaved changes of the files being closed. */
  closeAsk(asked) {
    closing.ask(asked.files);
  },
  /** Characters the file's encoding cannot hold were typed in a cell. */
  unheld(tab, asked) {
    if (tab === shown) {
      unheld.ask(tab, asked);
    } else {
      grid.refresh();
    }
  },
  /** Reading tab `tab`'s file again would drop its unsaved changes. */
  reopenAsk(tab) {
    if (tab === shown) {
      discard.ask(() => fileOptions.reopenAnyway());
    }
  },
  /** Reading tab `tab` again from disk would drop its changes: asks first. */
  reloadAsk(tab) {
    if (tab === shown) {
      discard.ask(() => reload(true), "discard.reload_text", "discard.reload");
    }
  },
  /** A change was undone or made again at `cell`: the active cell goes there. */
  changedAt(tab, cell) {
    if (tab === shown) {
      grid.activate(cell);
    }
  },
  /** Where the row asked for is shown (presentation/window.rs, `go_to_row`). */
  wentTo(tab, row, place) {
    goTo.wentTo(tab, row, place);
  },
  /** Something failed: say so in the status bar, until the next file. */
  failed(message) {
    notice(message);
  },
  /** The recent files, for the start screen (presentation/view.rs). */
  recent(list) {
    recent.draw(list);
  },
  /** What the settings are (presentation/view.rs, `settings`). */
  settings(state) {
    settings.draw(state);
  },
  /** The theme changed: a palette's name, or null to follow the system. */
  theme(name) {
    if (name) {
      document.documentElement.dataset.theme = name;
    } else {
      delete document.documentElement.dataset.theme;
    }
  },
  /** The language changed: its tag and every text in it. */
  language(tag, texts) {
    menu.hide();
    fileOptions.hide();
    goTo.hide();
    copyConfirm.hide();
    current = translator(texts);
    document.documentElement.lang = tag;
    grid.count = numberFormat(tag);
    grid.sum = sumFormat(tag);
    translate();
    strip.render();
    help.draw(t, shortcutList);
    recent.draw();
    findBar.render();
    if (document.getElementById("grid").hidden) {
      showStart();
    } else {
      grid.schedule();
    }
  },
  /** Files are being dragged over the window, or no longer are. */
  dragging(over) {
    document.body.toggleAttribute("data-dragging", over);
    document.getElementById("start-heading").textContent = t(
      over ? "start.drop_here" : "start.heading",
    );
  },
};

// The delimiter and the encoding open the file's options (FR-13, FR-14).
for (const id of ["status-delimiter", "status-encoding"]) {
  document.getElementById(id).addEventListener("click", () => actions.file_options());
}

translate();
send({ type: "ready" });
