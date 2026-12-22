// The website's decisions that need no page (FR-70 to FR-72): which language
// and theme it opens in, the text of each part in a language, and how far a
// picture tilts toward the pointer. docs/dom/site.js does the rest.

/** The languages the site is written in, the first one the fallback. */
export const LANGUAGES = ["en-US", "pt-BR"];

/** The app's themes, by the names it gives them; "system" follows the desktop. */
export const THEMES = ["system", "sereno-light", "sereno-dark"];

/** The most a picture tilts, in degrees, with the pointer at its edge. */
export const MAX_TILT = 6;

/**
 * The language the site opens in (FR-72): the one chosen before, if it is
 * one of the site's, else pt-BR when the browser puts Portuguese before
 * English, else en-US.
 * @param {string | null} saved
 * @param {readonly string[]} preferred the browser's languages, in order
 */
export function pickLanguage(saved, preferred) {
  if (LANGUAGES.includes(saved)) {
    return saved;
  }
  for (const language of preferred) {
    const base = language.toLowerCase().split("-")[0];
    if (base === "pt") {
      return "pt-BR";
    }
    if (base === "en") {
      return "en-US";
    }
  }
  return LANGUAGES[0];
}

/**
 * The theme chosen before, if it is still one of the app's; null leaves
 * the desktop's choice in charge.
 * @param {string | null} saved
 */
export function pickTheme(saved) {
  return THEMES.includes(saved) && saved !== "system" ? saved : null;
}

/**
 * The text of the part named `key`: the language's, or `original`, the
 * English the page is written in, when the language has none.
 * @param {Record<string, string> | null} texts
 * @param {string} key
 * @param {string} original
 */
export function textOf(texts, key, original) {
  return texts?.[key] ?? original;
}

/**
 * How a picture `width` by `height` pixels tilts with the pointer `x`, `y`
 * pixels from its top left corner (FR-71): it leans away from the pointer,
 * up to `MAX_TILT` degrees at an edge, and its sheen follows the pointer,
 * as percentages of its size. A pointer outside it counts as at its edge.
 */
export function tilt(x, y, width, height) {
  const across = Math.min(Math.max(x / width, 0), 1);
  const down = Math.min(Math.max(y / height, 0), 1);
  return {
    rotateX: round((0.5 - down) * 2 * MAX_TILT),
    rotateY: round((across - 0.5) * 2 * MAX_TILT),
    sheenX: round(across * 100),
    sheenY: round(down * 100),
  };
}

/** The systems the install section has a tab for, the first one the fallback. */
export const PLATFORMS = ["linux", "windows"];

/**
 * The install tab the site opens on (NFR-12): Windows for a browser that
 * says it runs there, else Linux. A wrong guess costs one click.
 * @param {string} userAgent
 */
export function platformOf(userAgent) {
  return userAgent.includes("Windows") ? "windows" : PLATFORMS[0];
}

/** `value` to two decimal places, with no negative zero. */
function round(value) {
  const rounded = Math.round(value * 100) / 100;
  return rounded === 0 ? 0 : rounded;
}
