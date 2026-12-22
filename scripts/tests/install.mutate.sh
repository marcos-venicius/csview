#!/usr/bin/env bash
#
# Mutation testing for install.sh and uninstall.sh (NFR-04).
#
# Shell has no standard mutation tool, so the mutants are listed here by hand,
# as for the commit-msg hook: each one replaces a piece of a script that occurs
# exactly once with a broken version, and scripts/tests/install.test.sh must
# fail against every mutated copy. A mutant whose text no longer occurs in its
# script is reported as stale, so a change to the scripts cannot quietly retire
# one.
#
# Left out as equivalent: anchoring the Exec line's pattern (`^Exec=`) or
# not. No other line of linux/csview.desktop holds "Exec=", so both rewrite
# the same line.
#
# Usage: scripts/tests/install.mutate.sh
# Exit status: 0 when every mutant is killed, 1 otherwise.

set -euo pipefail
export LC_ALL=C.UTF-8

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "${here}/../.." && pwd)
suite=${here}/install.test.sh
tmp=$(mktemp -d)
trap 'rm -rf "${tmp}"' EXIT

# One block per mutant: the script, the text to find, then what replaces it.
IFS= read -r -d '' spec <<'MUTANTS' || true
==== install.sh
set -eu
---- replace
set -u
==== install.sh
PREFIX="${PREFIX:-${HOME}/.local}"
---- replace
PREFIX="${PREFIX:-${HOME}/local}"
==== install.sh
cd "$(dirname "$0")"
---- replace

==== install.sh
cargo build --release
---- replace
cargo build
==== install.sh
install -m 755 target/release/csview
---- replace
install -m 644 target/release/csview
==== install.sh
install -m 644 assets/csview.png
---- replace
install -m 600 assets/csview.png
==== install.sh
install -m 644 assets/csview.png "${ICONDIR}/256x256/apps/csview.png"
---- replace
install -m 644 assets/csview.svg "${ICONDIR}/256x256/apps/csview.png"
==== install.sh
install -m 644 assets/csview.svg
---- replace
install -m 600 assets/csview.svg
==== install.sh
Exec=${BINDIR}/csview %F
---- replace
Exec=csview %F
==== install.sh
Exec=${BINDIR}/csview %F
---- replace
Exec=${BINDIR}/csview %f
==== install.sh
chmod 644 "${APPDIR}/csview.desktop"
---- replace
chmod 600 "${APPDIR}/csview.desktop"
==== install.sh
  update-desktop-database "${APPDIR}" || true
---- replace
  true
==== install.sh
  update-desktop-database "${APPDIR}" || true
---- replace
  update-desktop-database "${APPDIR}"
==== install.sh
  gtk-update-icon-cache -q -t -f "${ICONDIR}" || true
---- replace
  true
==== install.sh
  gtk-update-icon-cache -q -t -f "${ICONDIR}" || true
---- replace
  gtk-update-icon-cache -q -t -f "${ICONDIR}"
==== install.sh
if command -v update-desktop-database >/dev/null 2>&1; then
---- replace
if true; then
==== install.sh
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
---- replace
if true; then
==== install.sh
  *":${BINDIR}:"*) ;;
---- replace
  *":${BINDIR}:"*) echo "Note: on the PATH" ;;
==== install.sh
  *) echo "Note: ${BINDIR}
---- replace
  *) echo "${BINDIR}
==== install.sh
echo "Installed ${BINDIR}/csview"
---- replace
echo "Installed csview"
==== uninstall.sh
PREFIX="${PREFIX:-${HOME}/.local}"
---- replace
PREFIX="${PREFIX:-${HOME}/local}"
==== uninstall.sh
  "${BINDIR}/csview" \
---- replace
  \
==== uninstall.sh
  "${APPDIR}/csview.desktop" \
---- replace
  \
==== uninstall.sh
  "${ICONDIR}/256x256/apps/csview.png" \
---- replace
  \
==== uninstall.sh
  "${ICONDIR}/scalable/apps/csview.svg"
---- replace
  "${ICONDIR}/scalable/apps"
==== uninstall.sh
rm -f \
---- replace
rm \
==== uninstall.sh
  update-desktop-database "${APPDIR}" || true
---- replace
  true
==== uninstall.sh
  update-desktop-database "${APPDIR}" || true
---- replace
  update-desktop-database "${APPDIR}"
==== uninstall.sh
  gtk-update-icon-cache -q -t -f "${ICONDIR}" || true
---- replace
  true
==== uninstall.sh
  gtk-update-icon-cache -q -t -f "${ICONDIR}" || true
---- replace
  gtk-update-icon-cache -q -t -f "${ICONDIR}"
==== uninstall.sh
echo "Removed csview from ${PREFIX}"
---- replace
echo "Removed csview"
MUTANTS

scripts=()
finds=()
replaces=()
section=
while IFS= read -r line; do
  case ${line} in
    '==== '*)
      scripts+=("${line#==== }")
      finds+=("")
      replaces+=("")
      section='find'
      ;;
    '---- replace')
      section='replace'
      ;;
    *)
      last=$((${#scripts[@]} - 1))
      if [[ ${section} == find ]]; then
        finds[last]+=${finds[last]:+$'\n'}${line}
      else
        replaces[last]+=${replaces[last]:+$'\n'}${line}
      fi
      ;;
  esac
done <<<"${spec}"

killed=0
survived=0
stale=0
for index in "${!scripts[@]}"; do
  script=${scripts[index]}
  find=${finds[index]}
  replace=${replaces[index]}
  original=$(<"${root}/${script}")
  rest=${original#*"${find}"}
  if [[ ${rest} == "${original}" || ${rest} == *"${find}"* ]]; then
    echo "stale: ${script}: the text to find does not occur exactly once:"
    printf '  %s\n' "${find}"
    stale=$((stale + 1))
    continue
  fi
  mutated=${tmp}/${script}
  printf '%s\n' "${original/"${find}"/"${replace}"}" >"${mutated}"
  case ${script} in
    install.sh) under=(INSTALL="${mutated}") ;;
    *) under=(UNINSTALL="${mutated}") ;;
  esac
  if env "${under[@]}" "${suite}" -q >/dev/null 2>&1; then
    echo "survived: ${script}: ${find} -> ${replace}"
    survived=$((survived + 1))
  else
    killed=$((killed + 1))
  fi
done

echo "install mutants: ${killed} killed, ${survived} survived, ${stale} stale"
[[ ${survived} -eq 0 && ${stale} -eq 0 ]]
