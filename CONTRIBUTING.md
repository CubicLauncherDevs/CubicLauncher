# Contribuir a CubicLauncher

Gracias por interesarte en mejorar CubicLauncher. Este documento resume cómo colaborar sin romper el build ni el estilo del proyecto.

## Requisitos

- [Rust](https://www.rust-lang.org/tools/install) estable con edición 2024, junto con Cargo, `rustfmt` y Clippy
- En Linux: dependencias de compilación de GPUI (X11, Wayland, Vulkan/Mesa, GTK 3, ALSA/PulseAudio, `pkg-config`, `mold`). En NixOS alcanza con el devShell de `flake.nix`.

## Instalación local

```bash
git clone https://github.com/CubicLauncherDevs/CubicLauncher.git
cd CubicLauncher
nix develop            # opcional; en NixOS/Nix trae las dependencias de GPUI
cargo build --bin cubiclauncher
```

## Comandos antes de commitear

Siempre corré estos comandos antes de subir cambios:

```bash
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
cargo test --workspace
```

> En NixOS/Nix, ejecutá los comandos Rust dentro de `nix develop` para obtener
> `pkg-config`, las bibliotecas de GTK/X11/Wayland/Vulkan y `rustfmt` del proyecto.

Los tests de los crates están en `crates/<crate>/src/tests/`, siguiendo la
estructura de los módulos que verifican. Los tests de `services/` pueden ir en un
módulo `#[cfg(test)]` junto al código (ver `src/services/storage.rs`). Consultá
[TESTING.md](TESTING.md) para agregar tests, ejecutar una suite específica o
realizar las verificaciones manuales.

## Convenciones de código

### Commits

#### Formato

```
<tipo>(<alcance opcional>): <descripción breve>

[cuerpo opcional con explicación del cambio]

[breaking change / referencia a issue si aplica]
```

El `alcance` es opcional y suele ser el componente, módulo o archivo afectado
(por ejemplo `sidebar`, `settings`, `crates/aqua`).

#### Tipos

Usá uno de los siguientes tipos, alineados con las labels de PR del proyecto:

| Tipo | Uso |
|------|-----|
| `feat` | Nueva funcionalidad visible para el usuario. |
| `fix` | Corrección de un bug. |
| `refactor` | Cambio interno sin alterar comportamiento observable. |
| `perf` | Mejora de rendimiento. |
| `style` | Cambios de formato, espacios o presentación visual sin cambiar la lógica. |
| `docs` | Cambios en documentación (`README`, `CONTRIBUTING`, comentarios). |
| `test` | Nuevos o modificados tests. |
| `chore` | Tareas de mantenimiento, dependencias, CI, scripts. |
| `i18n` | Nuevas traducciones o claves de idioma. |
| `core` | Cambios en los crates del workspace (`aqua`, `zellkern`, `launchwerk`, etc.). |

#### Reglas generales

- Los mensajes de commit van en **español**, en infinitivo o imperativo.
- La primera línea no debe superar los **72 caracteres**.
- Describí el **qué** se cambia, no el **cómo**. El cómo va en el cuerpo si es
  necesario.
- Hacé un commit por cambio lógico. Evitar mensajes genéricos tipo
  `Varios arreglos` o `WIP`.
- Si el cambio rompe compatibilidad, marcá el breaking change con `!` después del
  tipo/alcance o escribí `BREAKING CHANGE:` en el cuerpo.

#### Ejemplos

```
feat(sidebar): agregar indicador lateral para instancias ancladas
```

```
fix(launcher): corregir crash al eliminar instancia en ejecución
```

```
refactor(instance_view): simplificar renderizado de badges
```

```
docs(CONTRIBUTING): agregar normativa de commits
```

```
chore(deps): actualizar gpui a 0.3.0
```

```
i18n(es-ES): agregar claves de estado de instancia
```

```
core(aqua): publicar metadatos de versión al finalizar la descarga

BREAKING CHANGE: DownloadManager::prepare ya no expone el canal de progreso.
```

### UI (GPUI)

- Elementos con el builder de GPUI (`div()`, `.flex()`, `.child()`, `px()`,
  `svg()`, `img()`).
- El estado de la app vive en `CubicApp` (`src/app.rs` + `src/app/`) y en las
  `Entity` hijas; las vistas sin estado propio reciben un `*State` por referencia
  y callbacks tipados de `src/callbacks.rs`.
- Usá `services::tasks::spawn` / `spawn_blocking` para trabajo pesado y
  `cx.spawn(...)` para volver al hilo de UI; no bloquees el hilo de render.
- Colores, radios, espaciados, fuentes y tamaños salen de `tokens` (el
  `ThemeSnapshot` activo), no de literales.
- Las animaciones usan `Animation`/`AnimationExt`, no temporizadores manuales.
- Los textos visibles pasan por `services::i18n::t()` / `t_params`.
- Si falta un control, extendé uno de `src/components/` antes de crear otro.

### Backend y crates

- Seguí `cargo fmt` y resolvé todos los warnings de `cargo clippy`.
- La lógica de negocio va en `src/services/` o en el crate correspondiente;
  `CubicApp` y las vistas orquestan, no implementan.
- Los crates de `crates/` no dependen de GPUI; si algo necesita `gpui`, va en
  `src/`.
- Los errores de servicios se propagan como `Result<T, String>`; los crates usan
  errores tipados con `thiserror`.

### Internacionalización

Las traducciones se manejan en el repositorio
[CubicLauncherDevs/Translations](https://github.com/CubicLauncherDevs/Translations),
que publica los idiomas en `https://i18n.cubiclauncher.org`. El launcher solo
bundlea localmente `es-ES` y `en-US` como fallback:

- `assets/i18n/es-ES.json`
- `assets/i18n/en-US.json`

#### Agregar una clave nueva (es-ES / en-US)

Si agregás un texto nuevo en la UI, agregá la clave en ambos archivos
bundleados. `services::i18n` aplana ambos JSON al arrancar y usa `en-US` como
fallback para las claves ausentes.

#### Editar o agregar traducciones de otros idiomas

En el repo [Translations](https://github.com/CubicLauncherDevs/Translations):

1. Editá los archivos `src/locales/*.json` (por ejemplo `fr-FR.json`).
2. Incrementá el campo `version` de cada idioma modificado.
3. Añadí la entrada correspondiente a `src/changelog.json` (tipo
   `locale.updated` o `locale.added`).
4. Build y deploy del Worker: `bun run build && bun run deploy`.

> Para rellenar claves faltantes respecto a `en-US`, podés usar
> `bun run sync-locales` en el repo de Translations.

## AI Slop Reduction Policy

Si usás agentes o asistentes de IA, el código generado cumple las mismas reglas
que el escrito a mano. [AGENTS.md](AGENTS.md) contiene la AI Slop Reduction
Policy:

- Reutilizá lógica existente antes de crear helpers, componentes o servicios.
- Comentarios solo para decisiones no obvias; nada de comentarios que repiten
  el código ni de TODO/fix sueltos.
- Sin abstracciones sin uso real, código defensivo inventado, duplicación ni
  parches (`#[allow(...)]`, sleeps, `unwrap` defensivo) para hacer pasar el build.
- Implementá solo lo pedido y no reformatees archivos ajenos al cambio.

## Labels de Pull Request

Cuando abras un PR, asignale al menos una de estas labels para que el changelog
quede organizado:

| Label | Uso |
|-------|-----|
| `breaking` | Cambio que rompe compatibilidad con versiones anteriores. |
| `feature` | Nueva funcionalidad visible para el usuario. |
| `core` | Cambios en los crates del workspace (`aqua`, `zellkern`, `launchwerk`, etc.). |
| `ui` | Cambios puramente visuales en las vistas GPUI. |
| `i18n` | Nuevas traducciones o cambios en archivos de idioma. |
| `bug` / `fix` / `patch` | Corrección de errores o hotfix. |
| `perf` | Mejoras de rendimiento. |
| `test` | Nuevos tests o modificaciones de tests. |
| `docs` | Cambios en documentación. |
| `chore` / `refactor` / `deps` / `ci` | Tareas de mantenimiento. |
| `ignore-for-release` | Cambios que no deben aparecer en el changelog. |

## Flujo de release

CubicLauncher usa un flujo de release en dos etapas:

1. **Crear el tag**: al pushear un tag `v*` (p. ej. `v40.0.0`), el workflow
   `Build Release Draft` compila la app en todas las plataformas y sube los
   binarios a un **Release Draft** de GitHub.
2. **Publicar manualmente**: cuando el draft esté listo, ejecutá el workflow
   manual `Publish Release` desde GitHub Actions con el tag. Solo en ese momento
   el release se vuelve público.

Para prereleases (`v*-alpha*`, `v*-beta*`, `v*-rc*`) el proceso es el mismo,
pero el release se marca como prerelease. El workflow manual `Build Prerelease
Draft` (desde `develop`) deja los binarios como artefactos de la ejecución o los
publica como prerelease.

## Licencia de las contribuciones

Al enviar un cambio aceptás que se distribuya bajo la licencia [GPL-3.0-only](LICENSE), la misma que usa todo el proyecto, junto con los términos adicionales de [NOTICE](NOTICE). No se aceptan contribuciones bajo licencias incompatibles.

## Flujo de trabajo

1. Abrí un issue primero si el cambio es grande o puede discutirse.
2. Trabajá en una rama propia.
3. Hacé commits pequeños y descriptivos.
4. Actualizá este archivo si cambian las reglas del proyecto.
5. Abrí un PR y asegurate de que pasen los checks de CI (`cargo fmt --all --check`,
   `cargo clippy --workspace -- -D warnings`, `cargo test --workspace` y los hashes
   de Nix).
6. Una vez mergeado a `develop`, el equipo decide cuándo publicar un
   nuevo tag y ejecutar el release correspondiente.
