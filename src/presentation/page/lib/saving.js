// Saving, apart from the DOM: what the question about closing files with
// unsaved changes says (FR-12).

/**
 * The question about closing `files`, the names of those with unsaved
 * changes: its text, the files listed under it (none when there is one,
 * named in the text), and its buttons.
 * @param {(key: string, values?: object) => string} t
 * @param {string[]} files
 */
export function closeQuestion(t, files) {
  const one = files.length === 1;
  return {
    text: one ? t("close.text_one", { file: files[0] }) : t("close.text"),
    list: one ? [] : files,
    save: t(one ? "close.save_one" : "close.save"),
    discard: t(one ? "close.discard_one" : "close.discard"),
  };
}
