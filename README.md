<p align="center">
  <img src="oldicon.png" width="120" alt="Logo de CubicLauncher" />
</p>

<h1 align="center">CubicLauncher</h1>

CubicLauncher es un launcher de código abierto para Minecraft: Java Edition. Está pensado para tener varias instalaciones del juego separadas, cada una con su propia versión, configuración y contenido, sin que se pisen entre sí.

Está hecho en Rust con una interfaz nativa en [GPUI](https://gpui.rs), y funciona en Windows, Linux y macOS.

[![CI](https://github.com/CubicLauncherDevs/CubicLauncher/actions/workflows/ci.yml/badge.svg?branch=develop)](https://github.com/CubicLauncherDevs/CubicLauncher/actions/workflows/ci.yml)
[![Última versión](https://img.shields.io/github/v/release/CubicLauncherDevs/CubicLauncher)](https://github.com/CubicLauncherDevs/CubicLauncher/releases/latest)
[![Descargas](https://img.shields.io/github/downloads/CubicLauncherDevs/CubicLauncher/total)](https://github.com/CubicLauncherDevs/CubicLauncher/releases)
[![Licencia](https://img.shields.io/badge/Licencia-GPL--3.0--only-blue)](LICENSE)

Sitio web: <https://cubiclauncher.org>

# Capturas

<p align="center">
  <img src=".github/screenshots/instancia.png" alt="Vista de una instancia con Fabric" width="49%" />
  <img src=".github/screenshots/inicio.png" alt="Pantalla de inicio sin instancia seleccionada" width="49%" />
</p>
<p align="center">
  <img src=".github/screenshots/crear-instancia.png" alt="Crear una instancia desde cero, desde un modpack, importar o migrar" width="49%" />
  <img src=".github/screenshots/descargar-versiones.png" alt="Descarga de versiones Vanilla, Fabric, Forge, NeoForge, Quilt y OptiFine" width="49%" />
</p>
<p align="center">
  <img src=".github/screenshots/explorar-contenido.png" alt="Explorar mods, resource packs y shaders en Modrinth y CurseForge" width="49%" />
  <img src=".github/screenshots/mods-instalados.png" alt="Administrar los mods instalados en una instancia" width="49%" />
</p>
<p align="center">
  <img src=".github/screenshots/perfil-cuentas.png" alt="Perfil de usuario, skins, capas y cuentas guardadas" width="49%" />
  <img src=".github/screenshots/ajustes.png" alt="Ajustes del launcher" width="49%" />
</p>

# Instalación

- Las versiones estables están en [GitHub Releases](https://github.com/CubicLauncherDevs/CubicLauncher/releases).
- Estado de las últimas compilaciones: <https://github.com/CubicLauncherDevs/CubicLauncher/actions>

| Plataforma | Archivo                                                  |
| ---------- | -------------------------------------------------------- |
| Windows    | Instalador NSIS (`.exe`)                                 |
| Linux      | AppImage, `.deb` y `.rpm`                                |
| macOS      | `.dmg` (Apple Silicon e Intel)                           |

## Arch Linux

El paquete [`cubiclauncher`](https://aur.archlinux.org/packages/cubiclauncher) está en el AUR:

```bash
yay -S cubiclauncher
```

También hay un [PKGBUILD](dist/arch/PKGBUILD) si prefieres compilarlo localmente. En Arch conviene usar este paquete en lugar del binario de las releases, porque este último se compila en Ubuntu y puede no ser compatible con las bibliotecas de tu sistema.

## Nix y NixOS

Con `flakes` y `nix-command` activados, configura la caché pública de
[Cachix](https://cubiclauncher.cachix.org) para descargar los binarios publicados
para Linux x86_64 y ARM64:

```bash
nix run nixpkgs#cachix -- use cubiclauncher
```

En NixOS, incorpora la configuración generada siguiendo las indicaciones del
comando y aplica los cambios con `sudo nixos-rebuild switch` antes de instalar.
Si tu configuración usa un flake en Git, agrega también los archivos generados
al repositorio con `git add` para que Nix pueda leerlos.

Elige la versión estable o la beta:

```bash
# Última versión estable publicada en la caché
nix profile add github:CubicLauncherDevs/CubicLauncher/latest-release

# Alternativa: última beta publicada en la caché
nix profile add github:CubicLauncherDevs/CubicLauncher/latest-beta

# Ejecutar sin instalar
nix run github:CubicLauncherDevs/CubicLauncher/latest-release
```

También puedes instalar un tag específico reemplazando `TAG` por el nombre
exacto de la versión en [Releases](https://github.com/CubicLauncherDevs/CubicLauncher/releases):

```bash
nix profile add github:CubicLauncherDevs/CubicLauncher/TAG
```

Nix usa Cachix automáticamente si está disponible el build de esa revisión y
arquitectura; de lo contrario, compila localmente. Los canales `latest-release`
y `latest-beta` se actualizan cuando termina correctamente su publicación en
la caché; si un canal aún no se publicó, su tag puede no existir.

El flake ofrece paquetes para `x86_64-linux`, `aarch64-linux` y `aarch64-darwin`;
la caché del proyecto se publica solo para Linux. Más detalles y comandos de
actualización en la [guía de Nix](dist/nix/README.md).

Para ver en qué otras distribuciones está disponible, revisa [Repology](https://repology.org/project/cubiclauncher/versions).

# Qué puede hacer

- Crear, configurar, importar y exportar instancias.
- Instalar Vanilla, Fabric, Forge, Quilt y NeoForge.
- Iniciar sesión con Microsoft, Yggdrasil o jugar sin conexión.
- Buscar e instalar mods, resource packs y shaders desde Modrinth y CurseForge, e importar modpacks.
- Administrar mundos y listas de servidores por instancia.
- Elegir la versión de Java y su proveedor (Azul Zulu, Eclipse Temurin, BellSoft Liberica y GraalVM), ajustar la memoria y ver la consola de registros.
- Cambiar tema e idioma, y mostrar la actividad en Discord.

## Migrar desde otro launcher

Puedes copiar tus instancias desde el launcher oficial, MultiMC y sus forks (PolyMC, Prism Launcher, PineconeMC, Freesm Launcher), X Minecraft Launcher (XMCL) y SKLauncher 4. Los originales no se tocan.

1. Ve a **Crear instancia → Local → Migrar**.
2. Elige el launcher de origen y pulsa **Buscar instalaciones**. Si usas una instalación portable o una ruta personalizada, usa **Elegir carpeta**.
3. Selecciona las instancias que quieras y pulsa **Migrar**.

Se copian mundos, mods, configuraciones, packs, capturas, servidores y opciones. Las versiones y loaders se instalan después desde la cola de descargas, y las cuentas hay que configurarlas de nuevo en CubicLauncher. Los componentes desconocidos y los parches del juego base no son compatibles, y no se admiten enlaces simbólicos dentro de los datos copiados.

# Cómo funciona

CubicLauncher es un único proceso: la interfaz GPUI y los servicios viven en el
mismo binario Rust. `CubicApp` posee el estado global y orquesta las vistas; los
servicios acceden a disco, red y procesos, y los crates internos concentran la
lógica de Minecraft. Cada instancia guarda su configuración en `instance.cub`,
mientras que los archivos compartidos (versiones, librerías, assets y JRE) viven
en el directorio `shared`.

- `~/.cubic/instances/<nombre>/`: datos de la instancia y su archivo `instance.cub`.
- `~/.cubic/shared/`: `versions`, `libraries`, `assets`, `natives` y `runtimes`.
- `~/.cubic/settings/settings.cub`: ajustes, cuentas y preferencias.
- `~/.cubic/settings/ui-state.json`: preferencias de la barra lateral.
- `~/.cubic/settings/options_profiles.cub`: perfiles de `options.txt`.
- `~/.cubic/themes/`: temas del usuario.
- `~/.cubic/logs/<instancia>.log`: salida de cada sesión de juego.

## Crates

| Crate | Responsabilidad |
| --- | --- |
| `aqua` | Descarga de versiones, assets, librerías, nativos y JRE. |
| `zellkern` | Manifiestos de Minecraft, loaders, resolución de comandos y `LaunchConfig`. |
| `launchwerk` | Lanzamiento del proceso Java y autenticación (Microsoft, Yggdrasil, offline). |
| `cubrinth` | Importación y exportación de modpacks `.mrpack`. |
| `communicator` | Cliente de Discord Rich Presence. |
| `ablage` | Almacén direccionado por contenido para cachés y metadatos. |

`crates/vendor/` contiene forks locales de GPUI y sus backends, aplicados con
`[patch.crates-io]` en `Cargo.toml`.

## Flujo general

```mermaid
flowchart TD
    subgraph ARRANQUE["1. Arranque"]
        A(["Inicio"]) --> B["main.rs: ubica assets y llama app::run"]
        B --> C["Carga settings.cub, idioma y tema activo"]
        C --> D["gpui_platform::application().run<br/>registra fuentes, i18n e íconos"]
        D --> E["Abre la ventana y crea CubicApp<br/>carga instancias, sidebar y preferencias"]
        E --> F["Watchers: instancias (notify) y descargas (watch)"]
    end

    F --> G{"Acción del usuario"}

    subgraph INSTANCIAS["2. Instancias"]
        G -->|"Crear"| H["CubicApp: validar nombre/versión<br/>crear carpeta e instance.cub"]
        G -->|"Importar / migrar"| I["import_instance_zip / import_mrpack<br/>o migration::migrate"]
        H --> J["services::versions::install_version"]
        I --> J
        J --> K["services::downloads<br/>cola visible en la sidebar"]
    end

    subgraph DESCARGAS["3. Descarga de versiones"]
        K --> O["aqua::DownloadManager<br/>provider configurado"]
        O --> P{"Tipo de versión"}
        P -->|"Vanilla"| Q["Manifiesto de Mojang"]
        P -->|"Fabric / Quilt"| R["Metadatos del loader + MC base"]
        P -->|"Forge / NeoForge"| S["JRE + MC base + instalador"]
        P -->|"OptiFine"| T["JRE + MC base + instalador"]
        P -->|"JRE (jre-N)"| U["JreBatch"]
        Q --> V["aqua descarga<br/>librerías · assets · JAR · nativos"]
        R --> V
        S --> V
        T --> V
        U --> V
        V --> N["Versión instalada"]
    end

    subgraph AUTH["4. Cuentas"]
        G -->|"Iniciar sesión"| X{"Proveedor"}
        X -->|"Microsoft"| Y["Device code"]
        X -->|"Yggdrasil"| Z["Servidor + authlib-injector"]
        X -->|"Sin conexión"| AA["Usuario local"]
        Y --> AB["Tokens cifrados (launchwerk::auth::SecureStorage)"]
        Z --> AB
        AA --> AC["Usuario en settings.cub"]
        AB --> F
        AC --> F
    end

    subgraph LANZAR["5. Lanzamiento"]
        N --> AD["CubicApp::begin_launch"]
        AD --> AE["services::launch::start_launch<br/>canal de LaunchEvent"]
        AE --> AF{"¿Faltan dependencias?"}
        AF -->|"Sí"| J
        AF -->|"No"| AG["Leer version.json y resolver herencia<br/>Vanilla → loader"]
        AG --> AH["Resolver Java requerido<br/>manifest → loader → overrides"]
        AH --> AI{"¿JRE disponible?"}
        AI -->|"No"| AK["JavaMissing: modal java_prompt"]
        AI -->|"Sí"| AL["Resolver cuenta y construir LaunchConfig<br/>RAM · JVM args · env · auth · quickPlay"]
        AL --> AM["Aplicar options.txt y minecraft.jar<br/>si están configurados"]
        AM --> AO["launchwerk::Launchwerk::prepare<br/>extraer natives + CommandBuilder (zellkern)"]
        AO --> AP["Lanzar proceso Java<br/>stdout/stderr → eventos Log y logs/<instancia>.log"]
        AP --> AQ["LaunchEvent::Started<br/>Discord Presence y playtime"]
    end

    subgraph EJECUCION["6. Ejecución y cierre"]
        AQ --> AR{"¿Cómo termina el proceso?"}
        AR -->|"Salida normal o kill"| AS["LaunchEvent::Exited<br/>estado Idle"]
        AR -->|"Error de lanzamiento"| AT["LaunchEvent::Failed<br/>estado Error"]
        AS --> F
        AT --> F
    end

    K -.->|"watch de downloads"| F
    AP -.->|"LaunchEvent::Log"| F
```

## Ciclo de lanzamiento

```mermaid
sequenceDiagram
    autonumber
    participant UI as CubicApp / InstanceView
    participant L as services::launch
    participant A as aqua
    participant Z as zellkern / launchwerk
    participant J as Java / Minecraft
    participant EV as mpsc LaunchEvent

    UI->>L: start_launch(nombre, dir, servidor)
    L->>L: Marcar instancia en ejecución
    L->>L: Verificar dependencias de la versión
    alt Faltan dependencias
        L->>A: install_version(loader, mc, versión)
        A-->>L: Progreso y archivos en shared
    end
    L->>L: Leer manifiesto y resolver Java
    alt JRE faltante
        L->>EV: JavaMissing { version }
        EV-->>UI: modal java_prompt
    else JRE disponible
        L->>L: Refrescar token y construir LaunchConfig
        L->>Z: Launchwerk::prepare(manifest, config, instancia)
        Z->>Z: Extraer natives + CommandBuilder
        Z->>J: Spawn del proceso Java
        J-->>L: stdout / stderr
        L->>EV: Log { line }
        EV-->>UI: estado, consola y ocultar al jugar
        J-->>L: El proceso termina
        L->>EV: Exited
        EV-->>UI: estado Idle y restaurar ventana
    end
```

# Ayuda y soporte

Si necesitas ayuda, puedes abrir un [issue](https://github.com/CubicLauncherDevs/CubicLauncher/issues). Si no es un error, probablemente sea más rápido preguntar en Discord.

[![Discord](https://img.shields.io/badge/Discord-CubicLauncher-5865F2?logo=discord&logoColor=white)](https://discord.gg/3xPwpUdPWT)

También tenemos un subreddit donde puedes dejar tus problemas y sugerencias:

[![Reddit](https://img.shields.io/badge/Reddit-r%2FCubicLauncher-FF4500?logo=reddit&logoColor=white)](https://www.reddit.com/r/CubicLauncher/)

Al reportar un error, incluye la versión del launcher, tu sistema operativo y los pasos para reproducirlo.

# Desarrollo

Si quieres contribuir, lee antes [CONTRIBUTING.md](CONTRIBUTING.md) y [TESTING.md](TESTING.md). Para charlar con el equipo, pasa por el Discord.

## Compilar

Necesitas:

- [Git](https://git-scm.com/)
- [Rust](https://www.rust-lang.org/tools/install) estable con edición 2024, junto con Cargo, rustfmt y Clippy
- Las dependencias de compilación de GPUI para tu plataforma (en Linux: X11, Wayland, Vulkan/Mesa, GTK 3, ALSA/PulseAudio, `pkg-config` y `mold`)

```bash
git clone https://github.com/CubicLauncherDevs/CubicLauncher.git
cd CubicLauncher
nix develop                     # opcional, recomendado en NixOS
cargo run --bin cubiclauncher
```

Si usas Nix, corre `nix develop` primero. El empaquetado se arma con los scripts
de `packaging/` (`build-deb.sh`, `build-rpm.sh`, `build-appimage.sh`,
`installer.nsi`, `build-dmg.sh`).

| Comando                                   | Qué hace                                      |
| ----------------------------------------- | --------------------------------------------- |
| `cargo run --bin cubiclauncher`           | Abre la app en modo desarrollo                |
| `cargo build --release -p cubiclauncher`  | Compila el binario de release                 |
| `cargo fmt --all --check`                 | Revisa el formato de Rust                     |
| `cargo clippy --workspace -- -D warnings` | Análisis estático de Rust                     |
| `cargo test --workspace`                  | Tests de todos los crates                     |

## Estructura

```text
src/          App GPUI (app, views, components, layouts, services, theme)
crates/       Bibliotecas internas del workspace de Rust
assets/       Fuentes, íconos, imágenes, temas e i18n empaquetados
packaging/    Scripts de empaquetado (deb, rpm, AppImage, NSIS, dmg)
dist/         Archivos para distribuciones (AUR, Nix)
.github/      CI y flujos de publicación
```

## Traducciones

Las traducciones se mantienen en el repositorio [Translations](https://github.com/CubicLauncherDevs/Translations). Ahí también está la información para colaborar.

## Versiones

El proceso de versionado y publicación está explicado en [VERSIONING.md](VERSIONING.md).

## Contribuir

Las reglas de código, commits y PR están en [CONTRIBUTING.md](CONTRIBUTING.md),
y la AI Slop Reduction Policy para agentes de IA en [AGENTS.md](AGENTS.md).

# Licencia

Todo el código del launcher, incluidos todos los crates del workspace, se distribuye bajo la licencia [GPL-3.0-only](LICENSE). Es software libre y de código abierto, sin cláusula de versiones posteriores.

Los forks y versiones modificadas deben conservar los avisos de [NOTICE](NOTICE): indicar que son una modificación, dar crédito a CubicLauncher y enlazar al repositorio original. La licencia sigue siendo GPL-3.0-only.

La participación en el proyecto se rige por el [Código de conducta](CODE_OF_CONDUCT.md).
