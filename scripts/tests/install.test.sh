#!/usr/bin/env bash
#
# Tests for install.sh and uninstall.sh (NFR-04).
#
# Each case copies what the scripts read into a scratch repository, with a
# stand-in binary, and runs them there against a scratch PREFIX. cargo and the
# desktop's cache tools are stubs on the PATH that only note they ran, so
# nothing is built and nothing outside the scratch folder changes.
# INSTALL and UNINSTALL override the scripts under test, which is how
# install.mutate.sh runs this suite against mutated copies.
#
# Usage: scripts/tests/install.test.sh [-q]

set -euo pipefail
export LC_ALL=C.UTF-8

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "${here}/../.." && pwd)
install_script=${INSTALL:-${root}/install.sh}
uninstall_script=${UNINSTALL:-${root}/uninstall.sh}
quiet=${1:-}
tmp=$(mktemp -d)
trap 'rm -rf "${tmp}"' EXIT

passed=0
failed=0

check() {
  local name=$1
  shift
  if "$@" >/dev/null 2>&1; then
    passed=$((passed + 1))
    if [[ ${quiet} != -q ]]; then
      echo "ok - ${name}"
    fi
  else
    failed=$((failed + 1))
    if [[ ${quiet} != -q ]]; then
      echo "not ok - ${name}"
    fi
  fi
}

# A scratch repository at $1 with the scripts under test, the files they
# install and a binary that stands in for the built one.
repository() {
  local repo=$1
  mkdir -p "${repo}/target/release" "${repo}/linux" "${repo}/assets"
  cp "${install_script}" "${repo}/install.sh"
  cp "${uninstall_script}" "${repo}/uninstall.sh"
  cp "${root}/linux/csview.desktop" "${repo}/linux/"
  cp "${root}/assets/csview.png" "${root}/assets/csview.svg" "${repo}/assets/"
  printf '#!/bin/sh\necho csview\n' >"${repo}/target/release/csview"
  chmod 600 "${repo}/target/release/csview"
}

# Stubs at $1 for cargo and the cache tools, each noting its arguments in
# $1/calls.
stubs() {
  local bin=$1 tool
  mkdir -p "${bin}"
  for tool in cargo update-desktop-database gtk-update-icon-cache; do
    printf '#!/bin/sh\necho "%s $*" >>"%s/calls"\n' "${tool}" "${bin}" >"${bin}/${tool}"
    chmod 755 "${bin}/${tool}"
  done
}

# has_mode <file> <mode>: whether <file>'s permissions are <mode>.
has_mode() {
  local actual
  actual=$(stat -c %a "$1")
  [[ ${actual} == "$2" ]]
}

# one_exec <entry>: whether the desktop entry has a single Exec line.
one_exec() {
  local count
  count=$(grep -c '^Exec=' "$1")
  [[ ${count} == 1 ]]
}

# same_but_exec <entry> <other>: whether the two entries differ in their Exec
# lines alone.
same_but_exec() {
  grep -v '^Exec=' "$1" >"${tmp}/a" || true
  grep -v '^Exec=' "$2" >"${tmp}/b" || true
  cmp -s "${tmp}/a" "${tmp}/b"
}

# lacks <pattern> <text>: whether <text> does not hold <pattern>.
lacks() {
  ! grep -q "$1" <<<"$2"
}

# fails <command...>: whether the command fails.
fails() {
  ! "$@"
}

# shell: sh, by its path, for a PATH that does not hold it.
shell=$(command -v sh)

# --- An install into PREFIX, from another folder ---------------------------

repo=${tmp}/repo
bin=${tmp}/stubs
prefix=${tmp}/prefix
repository "${repo}"
stubs "${bin}"
out=$(cd "${tmp}" && PATH="${bin}:/usr/bin:/bin" PREFIX="${prefix}" sh "${repo}/install.sh")
apps=${prefix}/share/applications
icons=${prefix}/share/icons/hicolor
entry=${apps}/csview.desktop

check "builds in release mode" grep -qx 'cargo build --release' "${bin}/calls"
check "builds before installing: the binary is the one built" \
  cmp -s "${repo}/target/release/csview" "${prefix}/bin/csview"
check "the binary can be run" has_mode "${prefix}/bin/csview" 755
check "the PNG icon is installed" cmp -s "${repo}/assets/csview.png" "${icons}/256x256/apps/csview.png"
check "the SVG icon is installed" cmp -s "${repo}/assets/csview.svg" "${icons}/scalable/apps/csview.svg"
check "the PNG icon is readable" has_mode "${icons}/256x256/apps/csview.png" 644
check "the SVG icon is readable" has_mode "${icons}/scalable/apps/csview.svg" 644
check "the desktop entry is readable" has_mode "${entry}" 644
check "the entry runs the binary by its absolute path, with every file" \
  grep -qx "Exec=${prefix}/bin/csview %F" "${entry}"
check "the entry has one Exec line" one_exec "${entry}"
check "the rest of the entry is kept" same_but_exec "${repo}/linux/csview.desktop" "${entry}"
check "the entry opens CSV and TSV files" grep -qx 'MimeType=text/csv;text/tab-separated-values;' "${entry}"
check "the entry names the icon installed" grep -qx 'Icon=csview' "${entry}"
if command -v desktop-file-validate >/dev/null 2>&1; then
  check "the entry installed is valid" desktop-file-validate "${entry}"
fi
check "the desktop database is refreshed" grep -qx "update-desktop-database ${apps}" "${bin}/calls"
check "the icon cache is refreshed" grep -qx "gtk-update-icon-cache -q -t -f ${icons}" "${bin}/calls"
check "it says where the binary went" grep -qx "Installed ${prefix}/bin/csview" <<<"${out}"
check "it says when the binary is not on the PATH" grep -q "Note: ${prefix}/bin is not on your PATH" <<<"${out}"

# --- Already on the PATH, and the default PREFIX ---------------------------

home=${tmp}/home
mkdir -p "${home}/.local/bin"
out=$(HOME="${home}" PATH="${home}/.local/bin:${bin}:/usr/bin:/bin" sh "${repo}/install.sh")
check "PREFIX defaults to ~/.local" test -x "${home}/.local/bin/csview"
check "the default entry names the binary in ~/.local" \
  grep -qx "Exec=${home}/.local/bin/csview %F" "${home}/.local/share/applications/csview.desktop"
check "no note when the binary is on the PATH" lacks "Note:" "${out}"

# --- Without the cache tools -----------------------------------------------

bare=${tmp}/bare
mkdir -p "${bare}"
cp "${bin}/cargo" "${bare}/cargo"
for tool in sed install chmod mkdir dirname cat rm; do
  found=$(command -v "${tool}")
  ln -s "${found}" "${bare}/${tool}"
done
check "installs without the cache tools" \
  env PATH="${bare}" PREFIX="${tmp}/bare-prefix" "${shell}" "${repo}/install.sh"
check "and the entry is still there" test -f "${tmp}/bare-prefix/share/applications/csview.desktop"
errors=$(env PATH="${bare}" PREFIX="${tmp}/bare-prefix" "${shell}" "${repo}/install.sh" 2>&1 >/dev/null)
check "and says nothing of the tools missing" test -z "${errors}"
errors=$(env PATH="${bare}" PREFIX="${tmp}/bare-prefix" "${shell}" "${repo}/uninstall.sh" 2>&1 >/dev/null)
check "nor does the uninstall" test -z "${errors}"

# --- A cache tool that fails -----------------------------------------------

failing=${tmp}/failing
stubs "${failing}"
for tool in update-desktop-database gtk-update-icon-cache; do
  printf '#!/bin/sh\nexit 1\n' >"${failing}/${tool}"
done
check "a cache tool failing does not fail the install" \
  env PATH="${failing}:/usr/bin:/bin" PREFIX="${tmp}/failing-prefix" sh "${repo}/install.sh"
check "nor the uninstall" \
  env PATH="${failing}:/usr/bin:/bin" PREFIX="${tmp}/failing-prefix" sh "${repo}/uninstall.sh"

# --- A build that fails ----------------------------------------------------

broken=${tmp}/broken
stubs "${broken}"
printf '#!/bin/sh\nexit 101\n' >"${broken}/cargo"
check "a build that fails stops the install" \
  fails env PATH="${broken}:/usr/bin:/bin" PREFIX="${tmp}/broken-prefix" sh "${repo}/install.sh"
check "and installs nothing" test ! -e "${tmp}/broken-prefix"

# --- Uninstalling ----------------------------------------------------------

touch "${prefix}/bin/other" "${apps}/other.desktop"
: >"${bin}/calls"
out=$(cd "${tmp}" && PATH="${bin}:/usr/bin:/bin" PREFIX="${prefix}" sh "${repo}/uninstall.sh")
check "the binary is removed" test ! -e "${prefix}/bin/csview"
check "the desktop entry is removed" test ! -e "${entry}"
check "the PNG icon is removed" test ! -e "${icons}/256x256/apps/csview.png"
check "the SVG icon is removed" test ! -e "${icons}/scalable/apps/csview.svg"
check "other files stay" test -e "${prefix}/bin/other" -a -e "${apps}/other.desktop"
check "uninstalling refreshes the desktop database" grep -qx "update-desktop-database ${apps}" "${bin}/calls"
check "uninstalling refreshes the icon cache" grep -qx "gtk-update-icon-cache -q -t -f ${icons}" "${bin}/calls"
check "it says where it removed csview from" grep -qx "Removed csview from ${prefix}" <<<"${out}"
check "uninstalling twice is fine" env PATH="${bin}:/usr/bin:/bin" PREFIX="${prefix}" sh "${repo}/uninstall.sh"
HOME="${home}" PATH="${bin}:/usr/bin:/bin" sh "${repo}/uninstall.sh" >/dev/null
check "uninstall defaults to ~/.local" test ! -e "${home}/.local/bin/csview"

if [[ ${quiet} != -q || ${failed} -gt 0 ]]; then
  echo "install: ${passed} passed, ${failed} failed"
fi
[[ ${failed} -eq 0 ]]
