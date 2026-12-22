#!/usr/bin/env bash
#
# Draws csview's icons from assets/csview.svg (NFR-04a): assets/csview.png,
# the 256 by 256 picture the Linux desktop entry names, and assets/csview.ico,
# the one Windows shows for csview.exe, its installer and its Start Menu
# entry (NFR-12). Run it again whenever the SVG changes; all three are kept
# in the repository, so building and installing need neither this script nor
# a browser.
#
# Chrome, headless, takes each picture on a transparent background: the
# icon's rounded corners stay see-through. The .ico holds one PNG for each
# size Windows asks for, packed by hand: the format is a 6-byte header and a
# 16-byte entry per picture, ahead of the pictures themselves.
#
# Usage: scripts/icons.sh
set -euo pipefail
export LC_ALL=C.UTF-8

root=$(git rev-parse --show-toplevel)
cd "${root}"

chrome=$(command -v google-chrome || command -v chromium || true)
if [[ -z ${chrome} ]]; then
  echo "icons: needs google-chrome or chromium" >&2
  exit 1
fi

work=target/icon
mkdir -p "${work}"

# Draws the SVG at size $1 into the file $2.
draw() {
  local size=$1 out=$2
  cat >"${work}/index.html" <<HTML
<!doctype html>
<html>
  <body style="margin: 0; background: transparent">
    <img src="file://${root}/assets/csview.svg" width="${size}" height="${size}" style="display: block" />
  </body>
</html>
HTML
  "${chrome}" --headless --disable-gpu --hide-scrollbars --force-device-scale-factor=1 \
    --default-background-color=00000000 --window-size="${size},${size}" \
    --screenshot="${out}" "file://${root}/${work}/index.html" 2>/dev/null
}

# Writes $1 as a little-endian number of $2 bytes.
little() {
  local value=$1 bytes=$2 i
  for ((i = 0; i < bytes; i++)); do
    # shellcheck disable=SC2059 # the format is the byte, built here
    printf "\\x$(printf '%02x' $(((value >> (8 * i)) & 255)))"
  done
}

draw 256 "${root}/assets/csview.png"
echo "icons: wrote assets/csview.png"

sizes=(16 24 32 48 64 128 256)
for size in "${sizes[@]}"; do
  draw "${size}" "${work}/${size}.png"
done

{
  little 0 2
  little 1 2
  little "${#sizes[@]}" 2
  offset=$((6 + 16 * ${#sizes[@]}))
  for size in "${sizes[@]}"; do
    length=$(wc -c <"${work}/${size}.png")
    # Width and height take one byte each, where 0 means 256.
    little $((size % 256)) 1
    little $((size % 256)) 1
    little 0 1
    little 0 1
    little 1 2
    little 32 2
    little "${length}" 4
    little "${offset}" 4
    offset=$((offset + length))
  done
  for size in "${sizes[@]}"; do
    cat "${work}/${size}.png"
  done
} >"${root}/assets/csview.ico"
echo "icons: wrote assets/csview.ico"
