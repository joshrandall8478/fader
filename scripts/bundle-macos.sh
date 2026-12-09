#!/usr/bin/env bash
# Build Fader.app (and optionally a .dmg) on macOS.
#
#   scripts/bundle-macos.sh            # native build (Apple Silicon -> arm64)
#   scripts/bundle-macos.sh --universal  # arm64 + x86_64 fat binary
#   scripts/bundle-macos.sh --dmg      # also wrap the app in a disk image
#
# Output goes to target/bundle/. The app is ad-hoc signed so it runs on the
# machine that built it; distributing it needs a Developer ID signature and
# notarisation, which this script does not do.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

universal=0
dmg=0
for arg in "$@"; do
    case "$arg" in
        --universal) universal=1 ;;
        --dmg) dmg=1 ;;
        -h|--help) sed -n '2,11p' "$0"; exit 0 ;;
        *) echo "unknown option: $arg" >&2; exit 2 ;;
    esac
done

if [[ "$(uname)" != "Darwin" ]]; then
    echo "error: bundle-macos.sh must run on macOS" >&2
    exit 1
fi

version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
out="target/bundle"
app="$out/Fader.app"

if (( universal )); then
    rustup target add aarch64-apple-darwin x86_64-apple-darwin
    cargo build --release --locked --target aarch64-apple-darwin
    cargo build --release --locked --target x86_64-apple-darwin
    bin="$(mktemp -d)/fader"
    lipo -create -output "$bin" \
        target/aarch64-apple-darwin/release/fader \
        target/x86_64-apple-darwin/release/fader
else
    cargo build --release --locked
    bin="target/release/fader"
fi

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin" "$app/Contents/MacOS/fader"
cp assets/icons/macos/fader.icns "$app/Contents/Resources/fader.icns"
sed "s/@VERSION@/$version/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"
printf 'APPL????' > "$app/Contents/PkgInfo"

codesign --force --deep --sign - "$app"
echo "built $app ($(lipo -archs "$app/Contents/MacOS/fader"))"

if (( dmg )); then
    image="$out/Fader-$version.dmg"
    staging="$(mktemp -d)"
    cp -R "$app" "$staging/"
    ln -s /Applications "$staging/Applications"
    rm -f "$image"
    hdiutil create -volname Fader -srcfolder "$staging" -ov -format UDZO "$image" >/dev/null
    echo "built $image"
fi
