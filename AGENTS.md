# AGENTS.md

AI Slop Reduction Policy: reglas para agentes de IA que trabajan en CubicLauncher.
Aplican a todo el workspace Rust: la app de escritorio en `src/` (GPUI) y las
bibliotecas internas en `crates/`.

El objetivo es código que parezca escrito por alguien del proyecto: conciso,
coherente con lo que ya existe y fácil de mantener. Nada de código inflado,
genérico o artificial.

## 1. La regla base

Antes de escribir código, mirá cómo lo resuelve el proyecto hoy. Si existe una
función, servicio, store o componente que ya hace eso, usalo o extendelo. Si la
lógica existente casi sirve, adaptala; no escribas una segunda versión paralela.

Cada línea tiene que justificarse: resuelve parte del problema pedido o evita un
bug real. Lo que no cumple ninguna de las dos, no va.

## 2. Comentarios

Los comentarios explican **por qué**, no **qué**.

- Nada de `// Obtiene el usuario`, `// Recorre la lista`, `// Retorna el resultado`
  ni encabezados por bloque que repiten el nombre de la función.
- Un comentario es válido cuando documenta una decisión no obvia: un workaround
  de GPUI o del backend de plataforma (X11/Wayland/Windows), un límite impuesto
  por una API externa, una invariante que el tipo no expresa, un orden de
  operaciones que no se puede cambiar.
- No dejes comentarios de proceso: `// TODO agregar`, `// fix`, `// cambio de IA`,
  `// aquí antes había X`. Si algo es temporal, se arregla o se abre un issue.
- No comentes código para desactivarlo. Se borra (Git lo recuerda).
- Doc comments de Rust solo en APIs públicas con comportamiento no evidente;
  diffs comentados línea por línea no van.

## 3. Lo que no queremos

- **Abstracciones sin uso real**: helpers, wrappers, factories, interfaces o
  archivos nuevos para una sola llamada. Tres líneas repetidas son mejores que
  una abstracción prematura.
- **Código defensivo inventado**: `try/catch` o `Option`/`Result` para casos que
  el framework ya garantiza. Validá en los bordes (inputs del usuario, respuestas
  de APIs externas, descargas), no en el interior de tu propio código.
- **Duplicación**: si copiás un bloque y le cambiás dos nombres, extraelo o
  reutilizá lo existente.
- **Código muerto**: ramas inalcanzables, flags que nadie lee, re-exports para
  "compatibilidad", renombrar a `_var` para callar un warning. Si no se usa, se
  elimina.
- **Sobreingeniería**: opciones de configuración, capas, eventos o estados
  nuevos para requisitos hipotéticos. Implementá lo pedido.
- **Parches**: `setTimeout` mágicos, reintentos, sleeps, `any`, `as unknown as`,
  `@ts-ignore`, `#[allow(dead_code)]` o `#[allow(clippy::...)]` como forma de
  hacer pasar el build. Si necesitás uno, justificá en el resumen y acotalo al
  mínimo.
- **Archivos y bloques gigantes**: si tu cambio agranda mucho una función o
  componente existente, primero dividí por responsabilidad siguiendo los
  patrones del directorio.
- **Reescrituras innecesarias**: no reformatees archivos enteros, no reordenes
  imports ajenos ni toques código que no se relaciona con la tarea.

## 4. Convenciones del proyecto

Leé [CONTRIBUTING.md](CONTRIBUTING.md) antes de empezar. Lo imprescindible:

### Arquitectura

La app es un único binario Rust con interfaz nativa en [GPUI](https://gpui.rs).
No hay frontend JS, IPC ni comandos: la UI y los servicios viven en el mismo
proceso y se comunican por estado compartido y canales de Tokio.

- `src/app.rs` + `src/app/`: `CubicApp`, la única `Entity` raíz que posee el
  estado global y despacha acciones. Cada submódulo (`create`, `market`,
  `modpack`, `instance`, `instance_editor`, `render`, `run`, `profile`) agrupa
  un área.
- `src/views/`: pantallas y paneles. Algunos son `Entity` con `impl Render`
  (`SettingsView`, `ServersView`, `WorldsView`, `ProfileView`); otros son
  `render(props) -> AnyElement` con un `*State` prestado.
- `src/components/`: widgets reutilizables (`Button`, `Modal`, `Select`,
  `TextInput`, `Collapsible`, `Tooltip`, etc.). Si falta un control, extendé
  uno existente antes de crear otro.
- `src/layouts/`: layout principal y sidebar (expandida/compacta).
- `src/theme/`: `Tokens` y `ThemeSnapshot`; los colores y medidas salen del
  tema activo, nunca hardcodeados.
- `src/services/`: lógica de negocio y acceso a disco/red (instancias, launch,
  versiones, cuentas, market, modpacks, tema, i18n, migración).
- `src/callbacks.rs`: alias de callbacks que usan componentes y vistas.
- `src/assets/mod.rs`: `AssetSource` de GPUI (fuentes, íconos, imágenes).
- `crates/`: bibliotecas sin dependencia de GPUI — `aqua` (descargas de
  versiones, assets y JRE), `zellkern` (manifiestos, loaders y `LaunchConfig`),
  `launchwerk` (lanzamiento y auth), `cubrinth` (`.mrpack`), `communicator`
  (Discord RPC) y `ablage` (almacén direccionado por contenido).
- `crates/vendor/`: forks locales de GPUI y sus backends, aplicados con
  `[patch.crates-io]` en `Cargo.toml`. Solo se tocan para cambios específicos
  del launcher (ver `capture_scene_bgra` para el efecto de tema), y deben
  justificarse en el resumen.

### UI (GPUI)

- Elementos con el builder de GPUI (`div()`, `.flex()`, `.child()`, `px()`,
  `svg()`, `img()`). Las animaciones usan `Animation`/`AnimationExt`, no
  temporizadores manuales.
- El estado de la app vive en `CubicApp` y en las `Entity` hijas; las vistas
  sin estado propio reciben un `*State` por referencia y callbacks tipados
  (`Callback`, `Callback1<T>`, `RefCallback<T>`, etc.).
- Para lógica asíncrona usá `services::tasks::spawn`/`spawn_blocking` y
  `cx.spawn(...)` para volver al hilo de UI; no bloquees el hilo de render.
- Colores, radios, espaciados, fuentes y tamaños salen de `tokens` (el
  `ThemeSnapshot` activo), no de literales.
- Textos visibles pasan por `services::i18n::t()` (o `t_params`) con clave en
  `assets/i18n/es-ES.json` **y** `assets/i18n/en-US.json`.
- Los estilos y helpers de layout van en `src/components/` o `src/layouts/`,
  no duplicados dentro de cada vista.

### Backend y crates

- `cargo fmt --all` y `cargo clippy --workspace -- -D warnings` limpios.
- La lógica de negocio va en `src/services/` o en el crate correspondiente;
  `CubicApp` y las vistas orquestan, no implementan.
- Los errores de servicios se propagan como `Result<T, String>` con mensajes
  traducibles o errores tipados (`thiserror`) en los crates; la UI decide cómo
  mostrarlos.
- No dupliques lógica entre crates ni entre `services/` y `crates/`: revisá
  `crates/` antes de escribir algo de descarga, versiones, lanzamiento, auth o
  modpacks.
- Los crates de `crates/` no dependen de GPUI; si algo necesita `gpui`, va en
  `src/`.

## 5. Verificación antes de entregar

En este host NixOS los comandos de Rust corren con `nix develop --command ...`:

```bash
nix develop --command cargo fmt --all
nix develop --command cargo clippy --workspace -- -D warnings
nix develop --command cargo test --workspace
```

Agregá o ajustá tests cuando cambies lógica no trivial. Los tests de cada crate
van en `crates/<crate>/src/tests/`; los de `services/` pueden ir en un módulo
`#[cfg(test)]` junto al código (ver `services/storage.rs`). No declares un
cambio terminado si el lint o los tests que tocan tu código fallan.

## 6. Créditos

Un agente de IA nunca aparece como contribuidor del repositorio: no agrega su
nombre a `CONTRIBUTING.md`, `README.md`, la sección de colaboradores de GitHub,
`package.json` ni equivalentes. Los commits y PRs los firma la persona que los
envía.

## 7. Al responder

- Describí qué cambiaste y por qué, en pocas líneas. Sin listas de pasos
  obvios ni relleno.
- Mencioná decisiones no evidentes (por qué un workaround, por qué una API
  existente no servía) y qué verificaste.
- Si el pedido es ambiguo, resolvé lo que no dependa de la respuesta y preguntá
  lo mínimo necesario.
- No agregues archivos de documentación ni scripts que nadie pidió.
