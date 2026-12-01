# AGENTS.md

AI Slop Reduction Policy: reglas para agentes de IA que trabajan en CubicLauncher.
Aplican a todo `src/` (Svelte 5 + TypeScript), `src-tauri/` (Rust + Tauri 2) y
`crates/`.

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
  de Tauri/WebKit/WebView2, un límite impuesto por una API externa, una
  invariante que el tipo no expresa, un orden de operaciones que no se puede
  cambiar.
- No dejes comentarios de proceso: `// TODO agregar`, `// fix`, `// cambio de IA`,
  `// aquí antes había X`. Si algo es temporal, se arregla o se abre un issue.
- No comentes código para desactivarlo. Se borra (Git lo recuerda).
- Doc comments de Rust solo en APIs públicas con comportamiento no evidente;
  diffs comentados línea por línea no van.
- En Svelte, `<!-- svelte-ignore regla -->` solo para casos reales de a11y ya
  revisados (ver `ProfileView.svelte:268`), nunca para silenciar el linter.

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

### Frontend (`src/`)

- Svelte 5 con runes (`$state`, `$derived`, `$props`, `$effect`). Nada de stores
  viejos ni de `export let`.
- `SvelteMap` / `SvelteSet` sin envolver en `$state(...)`.
- Calculá con `$derived` / `$derived.by` en lugar de `$state` + `$effect`.
- `key` en los `{#each}`; nada de `any`; íconos SVG tipados con
  `SVGAttributes<SVGSVGElement>`.
- Alias `#lib/...` para imports internos.
- Textos visibles siempre pasan por `t()` con clave en `src/lib/i18n/es-ES.json`
  **y** `en-US.json`.
- Indentación con tabs (`.prettierrc`). Lógica reutilizable va en
  `src/lib/utils/` o `src/lib/state/`, no dentro del componente.

### Backend (`src-tauri/`, `crates/`)

- `cargo fmt` y `cargo clippy -- -D warnings` limpios.
- Errores serializados como `{"code":"...","params":{...}}` para i18n.
- Seguí la separación existente: `commands/` (puente con el frontend),
  `services/` y `core/`. La lógica de negocio no va en un command.
- No dupliques lógica entre crates: revisá `crates/` antes de escribir algo que
  suene a descarga, autenticación o búsqueda de mods.

## 5. Verificación antes de entregar

En este host NixOS los comandos de Rust corren con `nix develop --command ...`:

```bash
bun run lint && bun run check && bun run format
nix develop --command cargo fmt --all
nix develop --command cargo clippy -- -D warnings
```

Agregá o ajustá tests cuando cambies lógica no trivial, en la suite que
corresponde (`tests/frontend/`, `src-tauri/src/tests/`). No declares un cambio
terminado si el lint o los tests que tocan tu código fallan.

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
