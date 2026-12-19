#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

version="${VERSION:-$(grep -m1 '^version' crates/ui/Cargo.toml | cut -d'"' -f2)}"
app="$root/dist/macos/CubicLauncher.app"

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"

cp "${BINARY:-target/release/cubic-ui}" "$app/Contents/MacOS/cubiclauncher"
chmod +x "$app/Contents/MacOS/cubiclauncher"

cp -R assets "$app/Contents/Resources/assets"
rm -rf "$app/Contents/Resources/assets/windows" \
       "$app/Contents/Resources/assets/macos" \
       "$app/Contents/Resources/assets/app-icons" \
       "$app/Contents/Resources/assets/i18n"

cp assets/app-icons/icon.icns "$app/Contents/Resources/icon.icns"
sed "s/__VERSION__/${version}/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"

mkdir -p dist/macos
dmg="$root/dist/macos/CubicLauncher-${version}-macos.dmg"
rm -f "$dmg"

if command -v create-dmg >/dev/null 2>&1; then
  create-dmg \
    --volname "CubicLauncher" \
    --background "assets/macos/dmg-background.png" \
    --window-pos 200 120 \
    --window-size 660 400 \
    --icon-size 100 \
    --icon "CubicLauncher.app" 170 190 \
    --app-drop-link 480 190 \
    --hide-extension "CubicLauncher.app" \
    "$dmg" \
    "$root/dist/macos"
else
  echo "create-dmg no está instalado; .app listo en $app" >&2
  exit 1
fi
