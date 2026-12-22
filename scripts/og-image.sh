#!/usr/bin/env bash
#
# Draws docs/og.png, the picture a link to the site shows when shared
# (FR-74): the csview window from the top of docs/index.html, on the site's
# dark palette, 1200 by 630 pixels. Run it again whenever that window or the
# site's styles change.
#
# It copies the window from between the page's "og-image" markers into a page
# of its own under target/, and has Chrome, headless, take its picture.
#
# Usage: scripts/og-image.sh

set -euo pipefail
export LC_ALL=C.UTF-8

root=$(git rev-parse --show-toplevel)
cd "${root}"

chrome=$(command -v google-chrome || command -v chromium || true)
if [[ -z ${chrome} ]]; then
  echo "og-image: needs google-chrome or chromium" >&2
  exit 1
fi

window=$(sed -n '/og-image: start/,/og-image: end/p' docs/index.html)
if [[ -z ${window} ]]; then
  echo "og-image: no og-image markers in docs/index.html" >&2
  exit 1
fi

work=target/og
mkdir -p "${work}"
page="${work}/index.html"

cat >"${page}" <<EOF
<!doctype html>
<html lang="en-US" data-theme="sereno-dark">
  <head>
    <meta charset="utf-8" />
    <base href="file://${root}/docs/" />
    <link rel="stylesheet" href="style.css" />
    <style>
      html, body { width: 1200px; height: 630px; margin: 0; overflow: hidden; }
      body {
        position: relative;
        display: flex;
        flex-direction: column;
        align-items: center;
        gap: 26px;
        padding-top: 46px;
        box-sizing: border-box;
        background:
          radial-gradient(600px 360px at 22% 18%, color-mix(in srgb, var(--accent) 30%, transparent), transparent),
          radial-gradient(600px 360px at 82% 8%, color-mix(in srgb, #1f6feb 24%, transparent), transparent),
          var(--bg);
      }
      .og-head { display: flex; align-items: center; gap: 18px; }
      .og-head img { width: 54px; height: 54px; }
      .og-head b { font-size: 44px; letter-spacing: -0.03em; }
      .og-head span { color: var(--soft); font-size: 24px; margin-left: 10px; }
      .og-window {
        width: 1060px;
        transform: perspective(1400px) rotateX(9deg);
        transform-origin: top center;
      }
      .window { font-size: 14px; }
    </style>
  </head>
  <body>
    <div class="og-head">
      <img src="csview.svg" alt="" />
      <b>csview</b>
      <span>Huge CSV files, opened in an instant</span>
    </div>
    <div class="og-window">
${window}
    </div>
  </body>
</html>
EOF

"${chrome}" --headless=new --disable-gpu --hide-scrollbars --no-first-run \
  --user-data-dir="${root}/${work}/profile" --allow-file-access-from-files \
  --window-size=1200,630 --force-device-scale-factor=1 \
  --screenshot="${root}/docs/og.png" "file://${root}/${page}" 2>/dev/null

echo "og-image: wrote docs/og.png"
