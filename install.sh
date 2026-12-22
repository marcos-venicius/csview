#!/usr/bin/env sh
# Builds csview, puts the binary on your PATH and registers it with the
# desktop, so that it shows in the launcher and a CSV or TSV file opens in it
# from a file manager (NFR-04).
#
# Usage: ./install.sh            (PREFIX defaults to ~/.local)
#        PREFIX=/opt/csview ./install.sh
set -eu

PREFIX="${PREFIX:-${HOME}/.local}"
BINDIR="${PREFIX}/bin"
DATADIR="${PREFIX}/share"
APPDIR="${DATADIR}/applications"
ICONDIR="${DATADIR}/icons/hicolor"

cd "$(dirname "$0")"

echo "Building..."
cargo build --release

mkdir -p "${BINDIR}"
install -m 755 target/release/csview "${BINDIR}/csview"
echo "Installed ${BINDIR}/csview"

# The icon goes in before the desktop entry that names it: an entry pointing
# at an icon the theme does not have yet shows blank, and some shells keep
# that blank for the session.
mkdir -p "${ICONDIR}/256x256/apps" "${ICONDIR}/scalable/apps"
install -m 644 assets/csview.png "${ICONDIR}/256x256/apps/csview.png"
install -m 644 assets/csview.svg "${ICONDIR}/scalable/apps/csview.svg"

# Exec gets the absolute path rather than the bare command: a file manager
# does not read a login shell's PATH.
mkdir -p "${APPDIR}"
sed "s|^Exec=.*|Exec=${BINDIR}/csview %F|" linux/csview.desktop >"${APPDIR}/csview.desktop"
chmod 644 "${APPDIR}/csview.desktop"
echo "Installed the desktop entry and the icon"

# The system already knows text/csv and text/tab-separated-values: only the
# caches are refreshed. None is essential (without them the entry shows at
# the next login), so each is optional and allowed to fail.
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "${APPDIR}" || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f "${ICONDIR}" || true
fi

echo
echo "Right-click a CSV file and choose Open With to pick csview once."

case ":${PATH}:" in
  *":${BINDIR}:"*) ;;
  *) echo "Note: ${BINDIR} is not on your PATH, so 'csview file.csv' in a terminal will not work yet." ;;
esac
