{
  lib,
  stdenv,
  rustPlatform,
  autoPatchelfHook,
  makeWrapper,
  pkg-config,
  openssl,
  gtk3,
  glib,
  desktop-file-utils,
  wrapGAppsHook4,
  alsa-lib,
  dbus,
  libpulseaudio,
  pipewire,
  libglvnd,
  libgbm,
  mesa,
  wayland,
  libx11,
  libxcursor,
  libxi,
  libxrandr,
  libxxf86vm,
  libxkbcommon,
  libxcb,
  vulkan-loader,
  mold ? null,
  apple-sdk ? null,
  darwin ? null,
}:

rustPlatform.buildRustPackage rec {
  pname = "cubiclauncher";
  version = "40.0.0-beta.4";

  src = lib.cleanSource ./../..;

  # Actualizar con el hash que informe `nix build` al cambiar Cargo.lock.
  cargoHash = "sha256-uuAu+9v1/6fNftnWBDlkjD5eLhgCrZCPVTbB9JBftyk=";

  cargoBuildFlags = [ "--package" "cubiclauncher" "--bin" "cubiclauncher" ];
  doCheck = false;

  nativeBuildInputs = [
    pkg-config
    makeWrapper
  ]
  ++ lib.optionals stdenv.hostPlatform.isLinux [
    autoPatchelfHook
    wrapGAppsHook4
  ]
  ++ lib.optionals
    (stdenv.hostPlatform.isLinux && stdenv.hostPlatform.isx86_64 && mold != null)
    [ mold ];

  buildInputs = [
    openssl
  ]
  ++ lib.optionals stdenv.hostPlatform.isLinux [
    gtk3
    glib
    alsa-lib
    dbus
    libpulseaudio
    pipewire
    libglvnd
    libgbm
    mesa
    wayland
    libx11
    libxcursor
    libxi
    libxrandr
    libxxf86vm
    libxkbcommon
    libxcb
    vulkan-loader
  ]
  ++ lib.optionals (stdenv.hostPlatform.isDarwin && apple-sdk != null) [
    apple-sdk
  ]
  ++ lib.optionals (
    stdenv.hostPlatform.isDarwin
    && apple-sdk == null
    && darwin != null
  ) (
    with darwin.apple_sdk.frameworks;
    [
      Cocoa
      CoreFoundation
      Security
    ]
  );

  dontAutoPatchelf = true;

  installPhase = ''
    runHook preInstall

    mkdir -p "$out/bin" "$out/share/cubiclauncher/assets"
    install -Dm755 "target/${stdenv.hostPlatform.rust.rustcTarget}/release/cubiclauncher" "$out/bin/cubiclauncher"
    cp -R assets/. "$out/share/cubiclauncher/assets/"
    rm -rf "$out/share/cubiclauncher/assets/windows" \
           "$out/share/cubiclauncher/assets/macos" \
           "$out/share/cubiclauncher/assets/app-icons" \
           "$out/share/cubiclauncher/assets/i18n"

    ${lib.optionalString stdenv.hostPlatform.isLinux ''
      mkdir -p "$out/share/applications"
      install -Dm644 packaging/linux/cubiclauncher.desktop \
        "$out/share/applications/cubiclauncher.desktop"
      for size in 32 128 256 512; do
        case "$size" in
          32) src=assets/app-icons/32x32.png ;;
          128) src=assets/app-icons/128x128.png ;;
          256) src=assets/app-icons/128x128@2x.png ;;
          512) src=assets/app-icons/icon.png ;;
        esac
        install -Dm644 "$src" "$out/share/icons/hicolor/''${size}x''${size}/apps/cubiclauncher.png"
      done
      ${lib.getExe' desktop-file-utils "desktop-file-edit"} \
        --set-key Exec --set-value "$out/bin/cubiclauncher" \
        --set-key Icon --set-value "$out/share/icons/hicolor/128x128/apps/cubiclauncher.png" \
        "$out/share/applications/cubiclauncher.desktop"
    ''}

    runHook postInstall
  '';

  preFixup = lib.optionalString stdenv.hostPlatform.isLinux ''
    gappsWrapperArgs+=(--prefix LD_LIBRARY_PATH : "${lib.makeLibraryPath [
      libx11
      libxcursor
      libxi
      libxrandr
      libxxf86vm
      libxkbcommon
      libxcb
      wayland
      vulkan-loader
      libglvnd
      libgbm
      mesa
      alsa-lib
      libpulseaudio
      pipewire
      dbus
    ]}")
    gappsWrapperArgs+=(--set VK_ICD_FILENAMES "$(ls ${mesa}/share/vulkan/icd.d/*.json | paste -sd: -)")
  '';

  meta = {
    description = "Launcher de Minecraft de código abierto construido con Rust y GPUI";
    homepage = "https://github.com/CubicLauncherDevs/CubicLauncher";
    license = lib.licenses.gpl3Only;
    maintainers = [ ];
    mainProgram = "cubiclauncher";
    platforms = lib.platforms.linux ++ lib.platforms.darwin;
  };
}
