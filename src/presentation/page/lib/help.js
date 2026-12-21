// The shortcut help (FR-58), without the DOM: the shortcuts by where they
// work, and the search over them, which ignores case, accents and spaces
// and marks what matched.

/**
 * The shortcut table grouped by where the shortcuts work, each group in
 * the table's order, the groups in the order they first come.
 * @param {[string, string[], string][]} table action, keys and context
 * @returns {{context: string, shortcuts: [string, string[]][]}[]}
 */
export function helpGroups(table) {
  const groups = [];
  for (const [action, keys, context] of table) {
    let group = groups.find((each) => each.context === context);
    if (!group) {
      group = { context, shortcuts: [] };
      groups.push(group);
    }
    group.shortcuts.push([action, keys]);
  }
  return groups;
}

/**
 * `text` as searched (no case, no accents, no spaces), with where in
 * `text` each of its characters comes from.
 * @param {string} text
 */
export function foldedWithPlaces(text) {
  let folded = "";
  const from = [];
  let place = 0;
  for (const character of text) {
    const kept = character
      .normalize("NFD")
      .replace(/\p{M}/gu, "")
      .toLowerCase()
      .replace(/\s/gu, "");
    folded += kept;
    for (let i = 0; i < kept.length; i += 1) {
      from.push(place);
    }
    place += character.length;
  }
  return { folded, from };
}

/**
 * Where in `text` the search `query` matches, as the part of `text` to mark;
 * null when it does not, or when the query is blank.
 * @param {string} text
 * @param {string} query
 * @returns {{start: number, end: number} | null}
 */
export function matchRange(text, query) {
  const wanted = foldedWithPlaces(query).folded;
  if (wanted === "") {
    return null;
  }
  const { folded, from } = foldedWithPlaces(text);
  const at = folded.indexOf(wanted);
  if (at === -1) {
    return null;
  }
  const last = from[at + wanted.length - 1];
  return { start: from[at], end: last + String.fromCodePoint(text.codePointAt(last)).length };
}

/**
 * The shortcuts shown for `query`: every one with nothing marked when it is
 * blank; otherwise those whose text or keys match, with what matched, and
 * the groups left with none dropped.
 * @param {{context: string, shortcuts: {label: string, keys: string[]}[]}[]} groups
 * @param {string} query
 */
export function searchHelp(groups, query) {
  const searching = foldedWithPlaces(query).folded !== "";
  return groups
    .map(({ context, shortcuts }) => ({
      context,
      rows: shortcuts
        .map(({ label, keys }) => ({
          label,
          keys,
          mark: matchRange(label, query),
          keyMarks: keys.map((combo) => matchRange(combo, query) !== null),
        }))
        .filter((row) => !searching || row.mark !== null || row.keyMarks.includes(true)),
    }))
    .filter((group) => !searching || group.rows.length > 0);
}
