#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

version="${VERSION:-$(grep -m1 '^version' crates/ui/Cargo.toml | cut -d'"' -f2)}"
deb_version="${version//-/\~}"
arch="${ARCH:-$(dpkg --print-architecture 2>/dev/null || echo amd64)}"
stage="$root/dist/linux/deb/cubiclauncher_${deb_version}_${arch}"

rm -rf "$stage"
mkdir -p "$stage/DEBIAN"
mkdir -p "$stage/usr/bin"
mkdir -p "$stage/usr/share/cubiclauncher"
mkdir -p "$stage/usr/share/applications"
mkdir -p "$stage/usr/share/icons/hicolor/32x32/apps"
mkdir -p "$stage/usr/share/icons/hicolor/128x128/apps"
mkdir -p "$stage/usr/share/icons/hicolor/256x256/apps"
mkdir -p "$stage/usr/share/icons/hicolor/512x512/apps"
mkdir -p "$stage/usr/share/licenses/cubiclauncher"

install -m755 target/release/cubic-ui "$stage/usr/bin/cubiclauncher"
cp -R assets "$stage/usr/share/cubiclauncher/assets"
install -m644 packaging/linux/cubiclauncher.desktop "$stage/usr/share/applications/cubiclauncher.desktop"
install -m644 assets/app-icons/32x32.png "$stage/usr/share/icons/hicolor/32x32/apps/cubiclauncher.png"
install -m644 assets/app-icons/128x128.png "$stage/usr/share/icons/hicolor/128x128/apps/cubiclauncher.png"
install -m644 assets/app-icons/128x128@2x.png "$stage/usr/share/icons/hicolor/256x256/apps/cubiclauncher.png"
install -m644 assets/app-icons/icon.png "$stage/usr/share/icons/hicolor/512x512/apps/cubiclauncher.png"
install -m644 LICENSE "$stage/usr/share/licenses/cubiclauncher/LICENSE"
# Los archivos de instaladores no necesitan ir dentro de la app.
rm -rf "$stage/usr/share/cubiclauncher/assets/windows" \
       "$stage/usr/share/cubiclauncher/assets/macos" \
       "$stage/usr/share/cubiclauncher/assets/app-icons" \
       "$stage/usr/share/cubiclauncher/assets/i18n"

cat > "$stage/DEBIAN/control" <<EOF
Package: cubiclauncher
Version: ${deb_version}
Section: games
Priority: optional
Architecture: ${arch}
Maintainer: CubicLauncherDevs
Installed-Size: $(du -sk "$stage/usr" | cut -f1)
Depends: libgtk-3-0, libx11-6, libxcursor1, libxi6, libxrandr2, libxkbcommon0, libwayland-client0, libvulkan1, libegl1
Description: Open source Minecraft launcher
EOF

dpkg-deb --build --root-owner-group "$stage" "$root/dist/linux/cubiclauncher_${deb_version}_${arch}.deb"
