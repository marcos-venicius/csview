#!/usr/bin/env bash
#
# Runs every check listed under "Definition of done" in CLAUDE.md, stopping at
# the first that fails.
#
# Mutation runs are scoped to what changed against HEAD: staged, unstaged and
# untracked files. Each tool only runs when files of its kind changed.
#
# Usage: scripts/check.sh [--no-mutants]

set -euo pipefail
export LC_ALL=C.UTF-8

root=$(git rev-parse --show-toplevel)
cd "${root}"

mutants=yes
case ${1:-} in
  '') ;;
  --no-mutants) mutants=no ;;
  *)
    echo "usage: scripts/check.sh [--no-mutants]" >&2
    exit 2
    ;;
esac

step() {
  printf '\n==> %s\n' "$*"
}

need() {
  if ! command -v "$1" >/dev/null; then
    echo "check: $1 is not installed ($2)" >&2
    exit 1
  fi
}

# Shell files: the hooks (no extension) and every *.sh in the repository.
shell_files() {
  local file shebang
  git ls-files --cached --others --exclude-standard -- '.githooks/*' '*.sh' |
    while IFS= read -r file; do
      if [[ ! -f ${file} ]]; then
        continue
      fi
      shebang=$(head -c 2 -- "${file}")
      if [[ ${shebang} == '#!' ]]; then
        echo "${file}"
      fi
    done
}

# Every file changed against HEAD, untracked ones included.
changed_files() {
  git diff HEAD --name-only
  git ls-files --others --exclude-standard
}

# A unified diff of the changes against HEAD, untracked files included as new
# files, for `cargo mutants --in-diff`.
changes_diff() {
  local file
  git diff HEAD
  git ls-files --others --exclude-standard | while IFS= read -r file; do
    git diff --no-index -- /dev/null "${file}" || true
  done
}

need cargo "https://rustup.rs"
need npx "install Node.js"
need shfmt "sudo apt install shfmt"
need shellcheck "sudo apt install shellcheck"

step "rustfmt"
cargo fmt --check

step "clippy"
cargo clippy --all-targets --locked -- -D warnings

step "cargo test"
cargo test --locked

step "biome"
npx --no-install biome ci --error-on-warnings .

js_tests=()
listed=$(git ls-files --cached --others --exclude-standard -- '*.test.js')
if [[ -n ${listed} ]]; then
  mapfile -t js_tests <<<"${listed}"
fi
if ((${#js_tests[@]} > 0)); then
  step "node --test"
  node --test "${js_tests[@]}"
fi

listed=$(shell_files)
mapfile -t scripts <<<"${listed}"
step "shfmt"
shfmt --diff "${scripts[@]}"
step "shellcheck"
shellcheck "${scripts[@]}"

step "commit-msg hook tests"
.githooks/tests/commit-msg.test.sh -q

step "install tests"
scripts/tests/install.test.sh -q

if [[ ${mutants} == no ]]; then
  printf '\ncheck: all passed (mutation runs skipped)\n'
  exit 0
fi

changed=$(changed_files)

if grep -q '^\.githooks/' <<<"${changed}"; then
  step "mutation: commit-msg hook"
  .githooks/tests/mutate.sh
fi

if grep -qE '^(install\.sh|uninstall\.sh|linux/|scripts/tests/install)' <<<"${changed}"; then
  step "mutation: install scripts"
  scripts/tests/install.mutate.sh
fi

if grep -q '\.rs$' <<<"${changed}"; then
  step "mutation: cargo mutants (changed code)"
  need cargo-mutants "cargo install --locked cargo-mutants"
  mkdir -p target
  changes_diff >target/changes.diff
  # Exit status 3 means some mutants made the tests hang (an endless loop,
  # say): a mutant that never lets the tests pass is caught. But cargo-mutants
  # also exits with 3 when a mutant survived alongside those timeouts, so the
  # list of mutants that survived decides, not the status alone.
  # Each test binary runs with at most 1 GiB of memory (the tests need under
  # 200 MiB): a mutant that allocates without end, such as an iterator that
  # never ends being collected, gets its tests killed, which catches it,
  # before it takes the whole machine's memory.
  need systemd-run "a systemd user session"
  runner="systemd-run --user --scope --quiet -p MemoryMax=1G -p MemorySwapMax=0 --"
  # cargo-mutants builds its copy of the tree in TMPDIR, which takes several
  # GiB; /tmp is often a small tmpfs with a quota, so the copy goes under
  # target/ instead.
  mkdir -p target/mutants-tmp
  status=0
  TMPDIR="${PWD}/target/mutants-tmp" \
    CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER="${runner}" \
    cargo mutants --in-diff target/changes.diff || status=$?
  if ((status != 0 && status != 3)); then
    exit "${status}"
  fi
  if [[ -s mutants.out/missed.txt ]]; then
    echo "check: mutants survived:" >&2
    cat mutants.out/missed.txt >&2
    exit 2
  fi
fi

js_changed=()
while IFS= read -r file; do
  # page/dom/ is the page's DOM glue, kept thin and checked by running
  # csview, and docs/dom/ the website's, checked in a browser (CLAUDE.md,
  # "Tests and mutation testing").
  if [[ -f ${file} && ${file} == *.js && ${file} != *.test.js && ${file} != */page/dom/* &&
    ${file} != docs/dom/* ]]; then
    js_changed+=("${file}")
  fi
done <<<"${changed}"
if ((${#js_changed[@]} > 0)); then
  step "mutation: stryker (changed code)"
  if [[ ! -f stryker.config.json ]]; then
    echo "check: JS changed but Stryker is not configured yet" >&2
    exit 1
  fi
  npx --no-install stryker run --mutate "$(
    IFS=,
    echo "${js_changed[*]}"
  )"
fi

printf '\ncheck: all passed\n'
