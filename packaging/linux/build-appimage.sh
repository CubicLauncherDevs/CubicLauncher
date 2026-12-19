#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

version="${VERSION:-$(grep -m1 '^version' crates/ui/Cargo.toml | cut -d'"' -f2 | cut -d- -f1)}"
appdir="$root/dist/linux/CubicLauncher.AppDir"

rm -rf "$appdir"
mkdir -p "$appdir/usr/bin" "$appdir/usr/share/cubiclauncher" "$appdir/usr/share/applications"

install -m755 target/release/cubic-ui "$appdir/usr/bin/cubiclauncher"
cp -R assets "$appdir/usr/share/cubiclauncher/assets"
rm -rf "$appdir/usr/share/cubiclauncher/assets/windows" \
       "$appdir/usr/share/cubiclauncher/assets/macos" \
       "$appdir/usr/share/cubiclauncher/assets/app-icons" \
       "$appdir/usr/share/cubiclauncher/assets/i18n"

install -m644 packaging/linux/cubiclauncher.desktop "$appdir/usr/share/applications/cubiclauncher.desktop"
install -m644 assets/app-icons/icon.png "$appdir/cubiclauncher.png"
ln -sf cubiclauncher.png "$appdir/.DirIcon"

cat > "$appdir/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
export XDG_DATA_DIRS="${HERE}/usr/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
exec "${HERE}/usr/bin/cubiclauncher" "$@"
EOF
chmod +x "$appdir/AppRun"

if command -v linuxdeploy >/dev/null 2>&1; then
  linuxdeploy --appdir "$appdir" \
    --executable "$appdir/usr/bin/cubiclauncher" \
    --desktop-file "$appdir/usr/share/applications/cubiclauncher.desktop" \
    --icon-file "$appdir/cubiclauncher.png"
fi

if command -v appimagetool >/dev/null 2>&1; then
  ARCH=x86_64 appimagetool "$appdir" "$root/dist/linux/CubicLauncher-${version}-x86_64.AppImage"
else
  echo "appimagetool no está instalado; AppDir listo en $appdir" >&2
  exit 1
fi
