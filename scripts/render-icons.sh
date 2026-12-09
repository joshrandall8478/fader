#!/usr/bin/env bash
# Re-render every raster icon from the SVG sources in assets/icons/.
#
#   assets/icons/fader.svg        -> png/fader-{48..1024}.png   (Linux, window icon)
#   assets/icons/fader-small.svg  -> png/fader-{16,24,32}.png   (hand-simplified for tiny sizes)
#   assets/icons/fader-macos.svg  -> macos/fader.icns           (Apple icon grid + shadow)
#
# Needs one SVG renderer: resvg (preferred) or rsvg-convert. Building the
# .icns uses iconutil on macOS, or Python 3 with Pillow anywhere else.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
icons="$root/assets/icons"

render() { # <svg> <size> <out.png>
    if command -v resvg >/dev/null; then
        resvg --width "$2" --height "$2" "$1" "$3"
    elif command -v rsvg-convert >/dev/null; then
        rsvg-convert --width "$2" --height "$2" --output "$3" "$1"
    else
        echo "error: install resvg or rsvg-convert (librsvg)" >&2
        exit 1
    fi
}

mkdir -p "$icons/png" "$icons/macos"

for size in 16 24 32; do
    render "$icons/fader-small.svg" "$size" "$icons/png/fader-$size.png"
done
for size in 48 64 128 256 512 1024; do
    render "$icons/fader.svg" "$size" "$icons/png/fader-$size.png"
done
echo "rendered PNGs into assets/icons/png/"

# macOS .icns: an .iconset directory with the names iconutil expects.
iconset="$(mktemp -d)/fader.iconset"
mkdir -p "$iconset"
for base in 16 32 128 256 512; do
    render "$icons/fader-macos.svg" "$base" "$iconset/icon_${base}x${base}.png"
    render "$icons/fader-macos.svg" "$((base * 2))" "$iconset/icon_${base}x${base}@2x.png"
done

if command -v iconutil >/dev/null; then
    iconutil --convert icns --output "$icons/macos/fader.icns" "$iconset"
elif command -v python3 >/dev/null && python3 -c 'import PIL' 2>/dev/null; then
    python3 - "$iconset" "$icons/macos/fader.icns" <<'PY'
import sys
from pathlib import Path
from PIL import Image

iconset, out = Path(sys.argv[1]), sys.argv[2]
images = [Image.open(p) for p in sorted(iconset.glob("*.png"))]
images.sort(key=lambda im: im.width)
# Pillow picks the exact-size image for each ICNS slot from append_images.
images[-1].save(out, format="ICNS", append_images=images[:-1])
PY
else
    echo "warning: neither iconutil nor Pillow found; macos/fader.icns not updated" >&2
    exit 0
fi
echo "wrote assets/icons/macos/fader.icns"
