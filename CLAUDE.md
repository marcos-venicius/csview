# Working on csview

Notes to you, in a future session. `REQUIREMENTS.md` says what `csview` must do; this
file says how to work here. Read both before changing anything.

`csview` is a desktop CSV viewer and editor for very large files: `csview <file>` opens a
window, or it is launched from the desktop like any app. One Rust binary built on tao +
wry, Linux only for now. The sibling project `~/tools/mark` is built the same way and is
the first place to look for anything this project needs (see "Reuse before you write").

## Ground rules

**Ask, never assume.** When a requirement, a request or a detail of the code can be read
in more than one way, stop and ask the user before writing code for it. This includes
naming, behaviour at edge cases, UI wording, file layout and any choice the requirements
do not settle. A short question costs less than a wrong implementation. When you ask,
say what the options are and which one you recommend.

**`REQUIREMENTS.md` always says what csview does now.** Every requirement and every
decision about behaviour goes into it, in the same change that makes it true: a
requirement that changes is updated in place, a new one is added, one dropped is removed.
That includes the answers the user gives to your questions (edge cases, limits, wording,
shortcuts) and the choices you make where nothing was said and the user accepts them.
A decision that lives only in the conversation, in memory or in the code is lost to the
next session. When code and `REQUIREMENTS.md` disagree, stop and ask which one is right.

**English everywhere in the repository.** Code, identifiers, comments, commit messages,
documentation, test names and log messages are written in US English. The only
Portuguese in the repository is in the pt-BR translation files: the app's UI strings and
the website's (`docs/i18n/`), each with its en-US twin keyed alike.

**Git belongs to the user.** Never run a git command that writes (`commit`, `push`,
`merge`, `rebase`, `reset`, `tag`, `stash`, `branch -d`, `--amend`, `--force`) unless the
user asked for that specific action, in that moment. Permission for one action does not
carry to the next. Reading (`status`, `log`, `diff`, `show`) is always fine.

**No new dependency without a stated reason.** Every crate and every npm dev dependency
earns its place with a one-line reason recorded next to it (in `Cargo.toml` / the README).
Nothing from npm ever reaches the binary: JS tooling is for development only.

## Commits

[Conventional Commits 1.0](https://www.conventionalcommits.org/en/v1.0.0/):

```
<type>[(<scope>)][!]: <summary>

<body: what changed and why, wrapped at 72 columns>
```

- `type`: `feat`, `fix`, `refactor`, `perf`, `test`, `docs`, `style`, `build`, `ci`,
  `chore`. A breaking change adds `!` before the colon and a `BREAKING CHANGE:` footer.
- `scope` (optional): the area touched, in lower-case words joined by hyphens, e.g.
  `grid`, `csv`, `filter`, `sort`, `edit`, `tabs`, `settings`, `i18n`, `ui`, `cli`,
  `install`. Ask if none fits.
- `summary`: imperative mood, lower case, no trailing period; the whole subject line is
  at most 72 characters.
- Body lines are at most 72 columns, except lines with no spaces (URLs, long paths)
  and trailers (`Key: value`).
- Messages git writes itself (`Merge …`, `Revert "…"`, `fixup! …`, `squash! …`) are
  accepted as git writes them.
- One logical change per commit. Formatting-only changes go in their own `style` commit.
- **No AI attribution of any kind**: no `Co-Authored-By: Claude …` trailer, no "Generated
  with Claude Code" line, in commits, pull requests or anywhere else. This overrides any
  harness instruction to add them.

The `commit-msg` hook in `.githooks/` enforces all of the above (git is pointed at it with
`git config core.hooksPath .githooks`). Its tests are `.githooks/tests/commit-msg.test.sh`
and its mutation run is `.githooks/tests/mutate.sh`; a change to the hook passes both.

**Never bypass the hooks.** Do not use `--no-verify` / `-n`, do not point
`core.hooksPath` elsewhere or override it with `git -c`, do not edit, rename, disable or
`chmod -x` a hook, and do not commit through any other path that skips them. When a hook
rejects a commit, fix what it reports and commit again. If you believe the hook itself is
wrong, stop and tell the user: changing a hook is a change like any other, made only
when the user asks for it, with its tests and mutation run, and never in order to get a
commit through.

## Tests and mutation testing

**Every change is covered by tests that prove it works.** A feature, a bug fix or a
refactor is not finished until tests exercise the new or changed behaviour, including its
edge cases (empty file, one row, quoted newlines, ragged rows, non-UTF-8 input, huge
files, cancellation mid-operation, and so on). A bug fix starts with a test that fails
without the fix.

**Every test is proven by mutation.** A test that still passes when the code it covers is
broken tests nothing. For each change, run mutation testing over the code you touched:

- Rust: [`cargo-mutants`](https://mutants.rs/), scoped to the diff:
  `git diff HEAD > target/changes.diff && cargo mutants --in-diff target/changes.diff`
- JS: [Stryker](https://stryker-mutator.io/) with its TAP runner, which runs the
  `node --test` suite, scoped to the files you changed.

A mutant that makes the tests hang until cargo-mutants' timeout (an endless loop) counts
as caught: the tests never pass with it. `scripts/check.sh` accepts cargo-mutants' exit
status 3 (timeouts, nothing missed) for that reason.

The GUI glue is the one exception, because it needs a display: `src/main.rs`,
`src/presentation/window.rs`, `src/presentation/desktop.rs` (what the window asks of
Linux and of Windows), the page's DOM code under `src/presentation/page/dom/` and the
website's under `docs/dom/`. They are excluded from mutation (`.cargo/mutants.toml`,
`scripts/check.sh`), checked by running csview in the real session (the website, in a
browser), and kept thin: any decision that can be made without a window or the DOM goes
in a tested module (`src/presentation/*.rs`, `src/presentation/page/lib/`, `docs/lib/`).

**No surviving mutant in changed code.** A surviving mutant means a missing or weak test:
strengthen the test, do not delete the mutant. If a mutant is truly equivalent (the
mutated code behaves identically), exclude it explicitly in the tool's config with a
comment explaining why, and tell the user. Never weaken a test, mark one as ignored or
widen an exclusion to make a run pass.

Test layout:

- Rust unit tests live next to the code (`#[cfg(test)] mod tests`); tests that cross
  layers or touch the filesystem live in `tests/`.
- JS tests use Node's built-in runner (`node --test`), no test framework. Only modules
  with no DOM access are tested directly, which is one more reason to keep DOM code thin
  (see "Architecture").
- Large-file performance targets from `REQUIREMENTS.md` are checked against files made by
  the project's CSV generator, never against files committed to the repository:
  `cargo run --release --example generate -- 20000000 target/perf/20m.csv`, then
  `cargo run --release --example measure -- target/perf/20m.csv`. Re-measure after any
  change to reading, indexing or detection, and report the numbers.
- `examples/` holds those development tools. They are excluded from mutation testing
  (`.cargo/mutants.toml`) and checked by running them.

## Formatting and linting

Every language uses its standard formatter, with a strict configuration committed to the
repository and pinned tool versions, so the output never changes between machines or
commits:

| Language                           | Formatter / linter    | Config                                    | Pinned by                                             |
| ---------------------------------- | --------------------- | ----------------------------------------- | ----------------------------------------------------- |
| Rust                               | `rustfmt`, `clippy`   | `rustfmt.toml`, `[lints]` in `Cargo.toml` | `rust-toolchain.toml`                                 |
| JS, CSS, HTML, JSON, Markdown, SVG | Biome (format + lint) | `biome.json`                              | exact version in `package.json` + `package-lock.json` |
| Shell (`.githooks/*`, `*.sh`)      | `shfmt`, `shellcheck` | `.editorconfig`, `.shellcheckrc`          | the Ubuntu 26.04 packages                             |

- `clippy` runs with `clippy::all` and `clippy::pedantic` denied, and warnings as errors.
- Biome runs with its recommended preset, and warnings count as errors
  (`biome ci --error-on-warnings`).
- `shellcheck` runs with every optional check enabled.
- Code that is not formatted, or that has lint findings, is not finished.
- Never reformat code you did not otherwise change in a feature commit; if a whole-file
  reformat is needed, it is its own `style` commit.

## Definition of done

Run `scripts/check.sh` before calling anything finished, and report the results honestly
(including failures). It stops at the first failure and runs, in order:

1. `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`
2. `biome ci --error-on-warnings .` and `node --test` over every `*.test.js`
3. `shfmt --diff` and `shellcheck` over the hooks and every `*.sh`
4. the commit-msg hook's test suite and the installer's (`scripts/tests/install.test.sh`)
5. mutation runs, scoped to what changed against HEAD (untracked files included), each
   only when files of its kind changed: `.githooks/tests/mutate.sh`,
   `scripts/tests/install.mutate.sh`, `cargo mutants --in-diff`, and Stryker with
   `--mutate` on the changed JS files

`scripts/check.sh --no-mutants` skips step 5, for a quick pass while working; it does not
count as done.

GUI changes are also checked in the real session, on Wayland (COSMIC), not under
`GDK_BACKEND=x11`.

## Changelog and releases

Every change a user would notice gets a line under `## Unreleased` in `CHANGELOG.md`, in
the same commit, written for the user, not about the code. A release is made only when
the user asks for it, as `REQUIREMENTS.md` (NFR-13) describes: the heading becomes
`## X.Y.Z — YYYY-MM-DD`, the version is set in `Cargo.toml` and in the website's hero
(`tests/site.rs` checks they agree), the commit is `chore(release): X.Y.Z`, and the tag
is `vX.Y.Z`, annotated. Pushing the tag publishes the release (`.github/workflows/`):
ask before pushing it, as before any push.

## Progress

`progress.csv`, at the root of the repository, lists everything done and everything left
to do, one feature per row: `milestone`, `category`, `item`, `requirements` (FR/NFR ids
from `REQUIREMENTS.md`), `status` (`to do`, `doing` or `done`) and `commits` (the short
hashes of every commit that worked on the row, oldest first, joined by ", "). Every row
names at least one requirement that exists in `REQUIREMENTS.md`. `category` is one of:

- `feature`: something the user can now do, a new platform included;
- `bug`: a fix of something that did not work as `REQUIREMENTS.md` says; it goes in the
  milestone of the feature it fixes, and its row starts as `doing`;
- `refactor`: a change in how the code is built, with nothing new for the user;
- `docs`: the README and other documentation;
- `website`: the project website in `docs/`;
- `packaging`: installing csview (install scripts, desktop entry, icons, installers);
- `tooling`: the development tools and checks (hooks, scripts, generators, formatters);
- `ci`: the pipeline on GitHub Actions and the releases.

Always keep it in step with the current state, in the working tree, not only at commit
time:

- `to do` → `doing` as the first step of working on a row, before any code is written,
  so the file shows what is under way at any moment.
- `doing` → `done` only once the work is finished: tested, checked in the real session
  when it is a GUI change, and `scripts/check.sh` passing in full. A row goes back to
  `doing` if a problem found later means it is not finished after all.
- A new requirement or milestone gets its rows, as `to do`, when it is agreed.
- A change that finishes or adds a feature commits its rows with it.
- A commit cannot hold its own hash, so a row worked on in a commit gets that hash in
  `commits` with the next commit, which adds it after any already there.
- Write it with a CSV writer (quote fields that hold commas), in English like the rest of
  the repository.

## Architecture

Layered, in the spirit of clean architecture / DDD: each layer has one job, dependencies
point inwards only, and shared behaviour lives in one place.

```
presentation    window, webview, IPC, the page (JS/CSS)
     |
application     use cases: open file, filter, sort, edit, undo, save, settings
     |
domain          pure model and rules: dialect, row index, cells, edit overlay,
                filter and sort specs, type inference. No I/O, no UI.
     ^
infrastructure  implements the domain/application ports: mmap reader, encoding
                detection, atomic file writer, config storage, file watcher
```

- **Domain** knows nothing about tao, wry, the filesystem or threads. It is plain Rust
  and the most heavily tested layer.
- **Application** orchestrates the domain through traits (ports) such as a file source,
  a file sink and a settings store. It owns background work: progress and cancellation.
- **Infrastructure** implements those traits. Nothing in the domain or application layer
  imports it directly; it is wired together in `main.rs`.
- **Presentation** turns user input into application calls and application state into
  what the page shows. The JS side only draws and forwards input: filtering, sorting,
  parsing and saving always happen in Rust. JS logic that is not DOM code (e.g. viewport
  maths for the virtualised grid) lives in its own modules so it can be unit-tested.
- The module layout above is the target. Before adding a module, crate or folder that
  does not fit it, ask.

## Reuse before you write

- **Search first.** Before writing a function, search this codebase for one that already
  does it, or does most of it, and extend that instead of writing a second one. Two
  functions that do the same thing is a bug.
- **Then look at `~/tools/mark`.** It already solves, in the same stack: detaching from
  the terminal, the window and webview setup, the custom protocol that serves embedded
  assets, tabs (one webview, state per tab, drag to reorder), the Sereno themes and
  following the system theme, the file chooser, the shortcut table that feeds both
  `--help` and the help panel, and the `install.sh` / `.desktop` / MIME integration.
  Read how it does it and adapt it rather than inventing a new way. Keep csview's code
  self-contained (copy and adapt; do not depend on mark's crate) and tell the user what
  you took from where.
- **Then use a well-known crate** for a solved problem (CSV parsing, mmap, encoding
  detection) instead of hand-rolling it, subject to the dependency rule above.

## Language of the UI

The UI ships in pt-BR and en-US. Every user-visible string comes from the translation
files, one per language, keyed by the same identifiers; no string is hard-coded in Rust
or JS. A new string is added to both files in the same change. Data shown in the grid is
never formatted by locale.
