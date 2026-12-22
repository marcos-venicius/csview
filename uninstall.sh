#!/usr/bin/env sh
# Undoes install.sh. Set PREFIX to the same value it was installed with.
set -eu

PREFIX="${PREFIX:-${HOME}/.local}"
BINDIR="${PREFIX}/bin"
DATADIR="${PREFIX}/share"
APPDIR="${DATADIR}/applications"
ICONDIR="${DATADIR}/icons/hicolor"

rm -f \
  "${BINDIR}/csview" \
  "${APPDIR}/csview.desktop" \
  "${ICONDIR}/256x256/apps/csview.png" \
  "${ICONDIR}/scalable/apps/csview.svg"

echo "Removed csview from ${PREFIX}"

# The same caches as install.sh, optional for the same reason.
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "${APPDIR}" || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f "${ICONDIR}" || true
fi

# Settings and recent files stay, and so does the user's own choice of
# default application, in ~/.config/mimeapps.list: they are the user's.
echo "Your settings and recent files are kept. If csview was the default for CSV files, clear it in mimeapps.list."
