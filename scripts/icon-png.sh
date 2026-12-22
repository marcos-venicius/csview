#!/usr/bin/env bash
#
# Draws assets/csview.png, the 256 by 256 icon the desktop entry names
# (NFR-04a), from assets/csview.svg. Run it again whenever the SVG changes;
# both are kept in the repository, so installing needs neither this script
# nor a browser.
#
# Chrome, headless, takes the picture on a transparent background: the
# icon's rounded corners stay see-through.
#
# Usage: scripts/icon-png.sh
set -euo pipefail
export LC_ALL=C.UTF-8

root=$(git rev-parse --show-toplevel)
cd "${root}"

chrome=$(command -v google-chrome || command -v chromium || true)
if [[ -z ${chrome} ]]; then
  echo "icon-png: needs google-chrome or chromium" >&2
  exit 1
fi

work=target/icon
mkdir -p "${work}"
cat >"${work}/index.html" <<HTML
<!doctype html>
<html>
  <body style="margin: 0; background: transparent">
    <img src="file://${root}/assets/csview.svg" width="256" height="256" style="display: block" />
  </body>
</html>
HTML

"${chrome}" --headless --disable-gpu --hide-scrollbars --force-device-scale-factor=1 \
  --default-background-color=00000000 --window-size=256,256 \
  --screenshot="${root}/assets/csview.png" "file://${root}/${work}/index.html" 2>/dev/null
echo "icon-png: wrote assets/csview.png"
