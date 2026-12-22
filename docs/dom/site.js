// The website's page glue (FR-70 to FR-72): the theme and language
// switchers, the pictures that tilt toward the pointer and the parts that
// appear as the page scrolls. Every decision is in ../lib/site.js; this file
// only reads the page and writes it. The page is whole without it: English,
// the desktop's palette, everything shown.

import { pickLanguage, pickTheme, platformOf, THEMES, textOf, tilt } from "../lib/site.js";

const THEME_KEY = "csview.site.theme";
const LANGUAGE_KEY = "csview.site.language";
const root = document.documentElement;

/** `key` from storage, or null where storage is turned off. */
function stored(key) {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

/** Keeps `value` under `key`, or forgets it with null, where storage allows. */
function store(key, value) {
  try {
    if (value === null) {
      localStorage.removeItem(key);
    } else {
      localStorage.setItem(key, value);
    }
  } catch {
    // The choice still applies to this page; it just will not outlive it.
  }
}

// ------------------------------------------------------------------ theme

const themeButton = document.getElementById("theme");
const themeMenu = document.getElementById("theme-menu");
const themeItems = [...themeMenu.querySelectorAll("button")];

function showTheme() {
  const current = root.dataset.theme ?? "system";
  for (const item of themeItems) {
    item.setAttribute("aria-checked", String(item.value === current));
  }
}

function setTheme(name) {
  const theme = pickTheme(name);
  if (theme === null) {
    delete root.dataset.theme;
  } else {
    root.dataset.theme = theme;
  }
  store(THEME_KEY, theme);
  showTheme();
}

function closeThemes() {
  themeMenu.hidden = true;
  themeButton.setAttribute("aria-expanded", "false");
}

themeButton.addEventListener("click", () => {
  if (!themeMenu.hidden) {
    closeThemes();
    return;
  }
  themeMenu.hidden = false;
  themeButton.setAttribute("aria-expanded", "true");
  themeItems[Math.max(THEMES.indexOf(root.dataset.theme ?? "system"), 0)].focus();
});
themeMenu.addEventListener("click", (event) => {
  const item = event.target.closest("button");
  if (item) {
    setTheme(item.value);
    closeThemes();
    themeButton.focus();
  }
});
themeMenu.addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    closeThemes();
    themeButton.focus();
    return;
  }
  const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
  if (step) {
    event.preventDefault();
    const at = themeItems.indexOf(document.activeElement);
    themeItems[(at + step + themeItems.length) % themeItems.length].focus();
  }
});
document.addEventListener("click", (event) => {
  if (!themeMenu.hidden && !event.target.closest(".theme-picker")) {
    closeThemes();
  }
});
showTheme();

// --------------------------------------------------------------- language

// The page's own English, read once, for going back to it.
const parts = [...document.querySelectorAll("[data-i18n]")].map((node) => ({
  node,
  key: node.dataset.i18n,
  text: node.textContent,
}));
const labels = [...document.querySelectorAll("[data-i18n-label]")].map((node) => ({
  node,
  key: node.dataset.i18nLabel,
  text: node.getAttribute("aria-label"),
}));
const alts = [...document.querySelectorAll("[data-i18n-alt]")].map((node) => ({
  node,
  key: node.dataset.i18nAlt,
  text: node.getAttribute("alt"),
}));
const loaded = new Map();

/** The texts of `language`, fetched once; null for the page's own English. */
async function textsOf(language) {
  if (language === "en-US") {
    return null;
  }
  if (!loaded.has(language)) {
    const response = await fetch(`i18n/${language}.json`);
    loaded.set(language, response.ok ? await response.json() : null);
  }
  return loaded.get(language);
}

async function setLanguage(language, remember) {
  const texts = await textsOf(language);
  for (const { node, key, text } of parts) {
    node.textContent = textOf(texts, key, text);
  }
  for (const { node, key, text } of labels) {
    const label = textOf(texts, key, text);
    node.setAttribute("aria-label", label);
    if (node.hasAttribute("title")) {
      node.title = label;
    }
  }
  for (const { node, key, text } of alts) {
    node.alt = textOf(texts, key, text);
  }
  root.lang = language;
  for (const button of document.querySelectorAll("[data-language]")) {
    button.setAttribute("aria-pressed", String(button.dataset.language === language));
  }
  if (remember) {
    store(LANGUAGE_KEY, language);
  }
}

for (const button of document.querySelectorAll("[data-language]")) {
  button.addEventListener("click", () => setLanguage(button.dataset.language, true));
}
setLanguage(pickLanguage(stored(LANGUAGE_KEY), navigator.languages ?? []), false);

// -------------------------------------------------------------- platform

// The install section's tabs, Linux or Windows (NFR-12), opened on the
// visitor's system. Arrow keys move between them, as in any tab list.
const platformTabs = [...document.querySelectorAll("[data-platform]")];

function showPlatform(tab) {
  for (const other of platformTabs) {
    const chosen = other === tab;
    other.setAttribute("aria-selected", String(chosen));
    other.tabIndex = chosen ? 0 : -1;
    document.getElementById(other.getAttribute("aria-controls")).hidden = !chosen;
  }
}

for (const tab of platformTabs) {
  tab.addEventListener("click", () => showPlatform(tab));
  tab.addEventListener("keydown", (event) => {
    const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
    if (step) {
      const at = platformTabs.indexOf(tab);
      const next = platformTabs[(at + step + platformTabs.length) % platformTabs.length];
      showPlatform(next);
      next.focus();
    }
  });
}
const visitorTab = platformTabs.find(
  (tab) => tab.dataset.platform === platformOf(navigator.userAgent),
);
if (visitorTab) {
  showPlatform(visitorTab);
}

// ---------------------------------------------------------------- motion

const still = window.matchMedia("(prefers-reduced-motion: reduce)");

// Pictures lean toward the pointer, a sheen under it (FR-71).
for (const picture of document.querySelectorAll(".tilt")) {
  picture.addEventListener("pointermove", (event) => {
    if (still.matches || event.pointerType !== "mouse") {
      return;
    }
    const box = picture.getBoundingClientRect();
    const lean = tilt(event.clientX - box.left, event.clientY - box.top, box.width, box.height);
    picture.style.setProperty("--rotate-x", `${lean.rotateX}deg`);
    picture.style.setProperty("--rotate-y", `${lean.rotateY}deg`);
    picture.style.setProperty("--sheen-x", `${lean.sheenX}%`);
    picture.style.setProperty("--sheen-y", `${lean.sheenY}%`);
    picture.classList.add("leaning");
  });
  picture.addEventListener("pointerleave", () => {
    picture.classList.remove("leaning");
    picture.style.removeProperty("--rotate-x");
    picture.style.removeProperty("--rotate-y");
  });
}

// The cards' light follows the pointer over all of them, so that it spills
// from the card under it onto the borders of the others.
for (const group of document.querySelectorAll(".cards")) {
  const cards = [...group.querySelectorAll(".card")];
  group.addEventListener("pointermove", (event) => {
    for (const card of cards) {
      const box = card.getBoundingClientRect();
      card.style.setProperty("--spot-x", `${event.clientX - box.left}px`);
      card.style.setProperty("--spot-y", `${event.clientY - box.top}px`);
    }
  });
}

// Parts appear as they scroll into view. Without the observer, or with
// motion turned down, they are simply there.
const hidden = document.querySelectorAll(".reveal");
if (!still.matches && "IntersectionObserver" in window) {
  const observer = new IntersectionObserver(
    (entries) => {
      for (const entry of entries) {
        if (entry.isIntersecting) {
          entry.target.classList.add("shown");
          observer.unobserve(entry.target);
        }
      }
    },
    { rootMargin: "0px 0px -8% 0px" },
  );
  root.classList.add("revealing");
  for (const part of hidden) {
    observer.observe(part);
  }
}
