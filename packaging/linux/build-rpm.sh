#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

version="${VERSION:-$(grep -m1 '^version' crates/ui/Cargo.toml | cut -d'"' -f2)}"
rpm_version="${version//-/\~}"
topdir="$root/dist/linux/rpm"
rm -rf "$topdir"
mkdir -p "$topdir"/{BUILD,RPMS,SOURCES,SPECS,SRPMS}

cat > "$topdir/SPECS/cubiclauncher.spec" <<EOF
Name: cubiclauncher
Version: ${rpm_version}
Release: 1
Summary: Open source Minecraft launcher
License: GPL-3.0-only
URL: https://github.com/CubicLauncherDevs/CubicLauncher
AutoReqProv: no

%description
CubicLauncher, launcher de Minecraft de codigo abierto.

%install
mkdir -p %{buildroot}/usr/bin
mkdir -p %{buildroot}/usr/share/cubiclauncher
mkdir -p %{buildroot}/usr/share/applications
mkdir -p %{buildroot}/usr/share/icons/hicolor/32x32/apps
mkdir -p %{buildroot}/usr/share/icons/hicolor/128x128/apps
mkdir -p %{buildroot}/usr/share/icons/hicolor/256x256/apps
mkdir -p %{buildroot}/usr/share/icons/hicolor/512x512/apps
mkdir -p %{buildroot}/usr/share/licenses/cubiclauncher

install -m755 ${root}/target/release/cubic-ui %{buildroot}/usr/bin/cubiclauncher
cp -R ${root}/assets %{buildroot}/usr/share/cubiclauncher/assets
rm -rf %{buildroot}/usr/share/cubiclauncher/assets/windows \\
       %{buildroot}/usr/share/cubiclauncher/assets/macos \\
       %{buildroot}/usr/share/cubiclauncher/assets/app-icons \\
       %{buildroot}/usr/share/cubiclauncher/assets/i18n
install -m644 ${root}/packaging/linux/cubiclauncher.desktop %{buildroot}/usr/share/applications/cubiclauncher.desktop
install -m644 ${root}/assets/app-icons/32x32.png %{buildroot}/usr/share/icons/hicolor/32x32/apps/cubiclauncher.png
install -m644 ${root}/assets/app-icons/128x128.png %{buildroot}/usr/share/icons/hicolor/128x128/apps/cubiclauncher.png
install -m644 ${root}/assets/app-icons/128x128@2x.png %{buildroot}/usr/share/icons/hicolor/256x256/apps/cubiclauncher.png
install -m644 ${root}/assets/app-icons/icon.png %{buildroot}/usr/share/icons/hicolor/512x512/apps/cubiclauncher.png
install -m644 ${root}/LICENSE %{buildroot}/usr/share/licenses/cubiclauncher/LICENSE

%files
/usr/bin/cubiclauncher
/usr/share/cubiclauncher/assets
/usr/share/applications/cubiclauncher.desktop
/usr/share/icons/hicolor/32x32/apps/cubiclauncher.png
/usr/share/icons/hicolor/128x128/apps/cubiclauncher.png
/usr/share/icons/hicolor/256x256/apps/cubiclauncher.png
/usr/share/icons/hicolor/512x512/apps/cubiclauncher.png
/usr/share/licenses/cubiclauncher/LICENSE
EOF

rpmbuild --define "_topdir $topdir" -bb "$topdir/SPECS/cubiclauncher.spec"
cp "$topdir"/RPMS/*/cubiclauncher-*.rpm "$root/dist/linux/"
