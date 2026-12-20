#!/usr/bin/env bash
# Firma los instaladores de una release y genera los dos manifiestos de update:
#   latest.json  formato Tauri, para que las instalaciones viejas migren solas
#   native.json  formato de la app nativa (os/arch/kind + sha256 + firma)
# Se ejecuta en CI con dist/assets/ ya descargado. Minisign firma con la misma
# clave privada que usaba Tauri: la pública ya está embebida en los binarios viejos.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/../.."

if [[ -z "${MINISIGN_SECRET_KEY:-}" ]]; then
  echo "MINISIGN_SECRET_KEY no está definido" >&2
  exit 1
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
printf '%s' "$MINISIGN_SECRET_KEY" > "$work/key"
chmod 600 "$work/key"
sign_key="$work/key"
export MINISIGN_KEY_PASSWORD="${MINISIGN_SECRET_KEY_PASSWORD:-}"

# minisign solo acepta la contraseña por TTY. script(1) da la pty y la
# contraseña se pipea adentro; sin esto cada firma quedaría esperando input.
sign() {
  script -qec "bash -c 'printf \"%s\\n\" \"\$MINISIGN_KEY_PASSWORD\" | minisign -S -f -s \"$sign_key\" -m \"$1\"'" /dev/null >/dev/null 2>&1
  base64 -w0 "$1.minisig"
  rm -f "$1.minisig"
}

version="${GITHUB_REF_NAME:+${GITHUB_REF_NAME#v}}"
version="${version:-$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)}"
channel="stable"
[[ "${PRERELEASE:-false}" == "true" ]] && channel="prerelease"
notes_url="https://github.com/CubicLauncherDevs/CubicLauncher/releases/tag/v${version}"
base_url="https://github.com/CubicLauncherDevs/CubicLauncher/releases/download/v${version}"

asset_url() { echo "${base_url}/$(basename "$1")"; }
asset_size() { stat -c '%s' "$1"; }
asset_sha256() { sha256sum "$1" | cut -d' ' -f1; }

setup="dist/assets/CubicLauncher-Setup.exe"
appimage="$(ls dist/assets/*.AppImage 2>/dev/null | head -1 || true)"
deb="$(ls dist/assets/*.deb 2>/dev/null | head -1 || true)"
rpm="$(ls dist/assets/*.rpm 2>/dev/null | head -1 || true)"
dmg="$(ls dist/assets/*.dmg 2>/dev/null | head -1 || true)"

[[ -f "$setup" ]] || { echo "falta dist/assets/CubicLauncher-Setup.exe" >&2; exit 1; }

# --- latest.json (Tauri). Solo las claves que Tauri sabe instalar: Windows NSIS
# y AppImage. No se publican claves darwin-* porque Tauri espera un .app.tar.gz.
setup_sig="$(sign "$setup")"
platforms="{}"
add_platform() {
  platforms="$(jq -cn --argjson acc "$platforms" \
    --arg key "$1" --arg signature "$2" --arg url "$3" \
    '$acc + {($key): {signature: $signature, url: $url}}')"
}
add_platform windows-x86_64 "$setup_sig" "$(asset_url "$setup")"
add_platform windows-x86_64-nsis "$setup_sig" "$(asset_url "$setup")"
if [[ -n "$appimage" ]]; then
  appimage_sig="$(sign "$appimage")"
  add_platform linux-x86_64 "$appimage_sig" "$(asset_url "$appimage")"
  add_platform linux-x86_64-appimage "$appimage_sig" "$(asset_url "$appimage")"
fi

jq -n \
  --arg version "$version" \
  --arg notes "CubicLauncher $version" \
  --arg pub_date "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
  --argjson platforms "$platforms" \
  '{version: $version, notes: $notes, pub_date: $pub_date, platforms: $platforms}' \
  > dist/latest.json

# --- native.json
assets="[]"
add_asset() {
  local os="$1" arch="$2" kind="$3" file="$4" sig="$5"
  [[ -n "$file" && -f "$file" ]] || return 0
  assets="$(jq -cn --argjson acc "$assets" \
    --arg os "$os" --arg arch "$arch" --arg kind "$kind" \
    --arg url "$(asset_url "$file")" --argjson size "$(asset_size "$file")" \
    --arg sha256 "$(asset_sha256 "$file")" --arg signature "$sig" \
    '$acc + [{os: $os, arch: $arch, kind: $kind, url: $url, size: $size, sha256: $sha256, signature: $signature}]')"
}
add_asset windows x86_64 setup "$setup" "$setup_sig"
add_asset linux x86_64 appimage "$appimage" "${appimage_sig:-}"
add_asset linux x86_64 deb "$deb" "$( [[ -n "$deb" ]] && sign "$deb" || echo "" )"
add_asset linux x86_64 rpm "$rpm" "$( [[ -n "$rpm" ]] && sign "$rpm" || echo "" )"
add_asset macos universal dmg "$dmg" "$( [[ -n "$dmg" ]] && sign "$dmg" || echo "" )"

jq -n \
  --arg version "$version" \
  --arg channel "$channel" \
  --arg notes "$notes_url" \
  --argjson assets "$assets" \
  '{version: $version, channel: $channel, notes: $notes, assets: $assets}' \
  > dist/native.json

echo "--- latest.json"
cat dist/latest.json
echo "--- native.json"
cat dist/native.json
