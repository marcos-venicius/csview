// The bar that says the file changed on disk (FR-52), without the DOM:
// what it says and which buttons it offers.

/**
 * The bar for a file that is `disk` on disk ("changed", "gone" or null),
 * with changes not saved when `modified`: its text, its buttons, each an
 * action and its label, and whether a × closes it (where "keep" does not
 * already), or null when there is nothing to say.
 * @param {(key: string) => string} t
 * @param {string | null} disk
 * @param {boolean} modified
 */
export function diskBar(t, disk, modified) {
  if (disk === "gone") {
    return { text: t("disk.gone"), buttons: [], close: true };
  }
  if (disk !== "changed") {
    return null;
  }
  if (modified) {
    return {
      text: t("disk.changed_modified"),
      buttons: [
        { action: "reload-discard", label: t("disk.reload_discard") },
        { action: "keep", label: t("disk.keep") },
      ],
      close: false,
    };
  }
  return {
    text: t("disk.changed"),
    buttons: [{ action: "reload", label: t("disk.reload") }],
    close: true,
  };
}
