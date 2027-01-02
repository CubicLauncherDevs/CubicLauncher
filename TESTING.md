# Testing

Lista de verificaciones para correr antes de mergear una PR o antes de lanzar una release.

## Organización de los tests

```text
src/services/*.rs          # Módulos #[cfg(test)] junto al código (modpack, storage, theme_v2, curseforge_modpack)

crates/<crate>/src/tests/  # Tests de aqua, communicator, cubrinth, launchwerk y zellkern
├── aqua/                  # Descargas, manifiestos, JRE, OptiFine y LegacyForge
├── communicator/          # Cliente Discord RPC
├── cubrinth/              # Instalación .mrpack
├── launchwerk/            # Autenticación
└── zellkern/              # Forge, LegacyForge, manifiestos, resolvers y seguridad de rutas
```

### Convenciones

- **Rust:** ubicar los tests en `src/tests/` del crate, reflejando la ruta del
  módulo de producción (por ejemplo, `downloaders/minecraft.rs` →
  `tests/minecraft_publication.rs`). Para los módulos definidos en `mod.rs`,
  usar el nombre del área como archivo, como `tests/forge.rs`.
- Registrar cada suite Rust desde el módulo que verifica mediante
  `#[cfg(test)]` y `#[path = "ruta/relativa/al/test.rs"]`. El archivo contiene
  directamente los tests y puede usar `use super::*;`. Así mantiene acceso a
  miembros privados y conserva los filtros existentes, como
  `downloaders::tests`. No hace falta un `mod tests` global en `lib.rs`.
- Los tests de `src/services/` pueden ir en un `mod tests` con `#[cfg(test)]` al
  final del archivo (ver `src/services/storage.rs`).
- Los doctests permanecen junto a la API que documentan. Los ejemplos de
  `crates/*/examples/` se ejecutan con `cargo run -p <crate> --example <nombre>`.

## Ejecutar tests

Desde la raíz del repositorio:

```bash
cargo test --workspace        # Todos los crates, incluidos doctests
cargo test -p aqua            # Un crate
cargo test -p cubiclauncher --lib services::modpack   # Un módulo de la app
cargo test -p cubiclauncher --lib services::storage   # Un módulo con tests inline
```

Los tests de manifiestos de `aqua` pueden requerir conexión a Internet.

El workflow `.github/workflows/ci.yml` se ejecuta en cada push y pull request
hacia `develop` y `main`, y agrupa las validaciones en jobs independientes:

| Job | Runner | Comandos |
| --- | --- | --- |
| Rust Format Check | ubuntu-latest | `cargo fmt --all --check` |
| Rust Checks | ubuntu-latest, windows-latest, macos-latest | `cargo clippy --workspace --locked -- -D warnings`, `cargo test --workspace --locked` |
| Nix Hashes | x86_64-linux, aarch64-linux, aarch64-darwin | `cargoDeps` del flake |
| CI Status | ubuntu-latest | Falla si cualquier job anterior no terminó en `success` |

Los jobs de Rust instalan las dependencias de X11/Wayland/GTK/Vulkan solo en
Linux; los runners de Windows y macOS ya incluyen las bibliotecas de
plataforma. El formato Rust se valida una sola vez porque no depende de la
plataforma, y cada job de Rust usa su propia caché por sistema operativo. Las
release y prerelease se construyen en `release.yml` y `prerelease.yml`,
separadas de esta validación.

## Checks automáticos (SIEMPRE)

```bash
cargo fmt --all --check
cargo clippy --workspace --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --release
```

## Build completo

```bash
cargo build --release -p cubiclauncher
# Empaquetado por plataforma (ver packaging/)
packaging/linux/build-deb.sh
packaging/linux/build-rpm.sh
packaging/linux/build-appimage.sh
```

En Windows el instalador se arma con `packaging/windows/installer.nsi` y en
macOS con `packaging/macos/build-dmg.sh` (binario universal con `lipo`).

## Flujos manuales a verificar

### Migración de launchers

- Abrir **Crear instancia → Migrar** y comprobar detección automática y selección manual para el launcher oficial, **MultiMC (Forks)**, **X Minecraft Launcher** y **SKLauncher**.
- Con carpetas de prueba, migrar perfiles oficiales Vanilla y Fabric/Forge con `gameDir` personalizado; revisar la indicación de carpetas compartidas y la resolución de `latest-release` / `latest-snapshot`.
- Migrar instancias de Prism/PolyMC con `minecraft` y `.minecraft`, iconos personalizados y memoria sobrescrita explícitamente.
- Comprobar que las instalaciones de Freesm Launcher (incluida la Flatpak `org.freesmlauncher.FreesmLauncher`) se detectan automáticamente y migran con el mismo formato que Prism.
- Seleccionar varias instancias con nombres repetidos; comprobar las sugerencias únicas y la validación de nombres editados.
- Comprobar progreso de copia, resumen por instancia y versiones añadidas a la cola; comparar los archivos de mundos, mods y opciones con los originales.
- Cancelar una copia grande y cerrar el asistente durante otra; verificar que no queda una instancia incompleta y que las ya terminadas permanecen.
- Probar archivos ilegibles, origen eliminado después de la vista previa, espacio insuficiente y componentes no compatibles; comprobar que se informa del fallo sin modificar el origen.

### Avatares y skins

- Verificar avatar Microsoft, Yggdrasil y offline en ambas barras laterales, lista de cuentas y cabecera del perfil. Comprobar que un fallo de descarga del avatar deja el avatar en caché o el predeterminado sin bloquear la UI.
- [ ] Subir una skin dibujada para el modelo delgado (Alex): el botón **Clásico** queda deshabilitado y el aviso explica que aparecerían franjas negras.
- [ ] Subir una skin clásica (Steve): se puede alternar entre Clásico y Delgado y guardar.
- [ ] Con una skin delgada ya activa en la cuenta, comprobar que no se puede pasar a Clásico sin volver a subir el archivo.
- [ ] Sin conexión (no se puede leer la imagen de la skin activa), comprobar que el selector sigue disponible y no bloquea de más.
- [ ] Probar la vista previa 3D y las capas en los proveedores disponibles (Microsoft, Ely, CubicAuth, CubView y catálogos).
- [ ] Cambiar temas con la vista de skins abierta y revisar que la textura, el fondo y las capas se actualicen.

### Instancias

- [ ] Crear instancia Vanilla y lanzarla.
- [ ] Crear instancia Fabric, descargarla y lanzarla.
- [ ] Crear instancia Forge, descargarla y lanzarla.
- [ ] Crear instancia Quilt, descargarla y lanzarla.
- [ ] En el drawer de la instancia → Instalación → Minecraft.jar, agregar dos mods JAR/ZIP con un archivo común; comprobar que el último prevalece y que moverlos o desactivarlos cambia el resultado.
- [ ] Reemplazar Minecraft.jar, cerrar y abrir el drawer y lanzar la instancia. Restaurar el JAR original y comprobar que la lista de mods se conserva.
- [ ] Lanzar otra instancia de la misma versión y comprobar que usa su JAR original. Reparar la versión y comprobar que la personalización de la primera instancia sigue presente.
- [ ] Exportar y reimportar en CubicLauncher una instancia con JAR personalizado y mods habilitados/deshabilitados; comprobar nombres, orden y lanzamiento.
- [ ] Intentar agregar un archivo inválido o modificar el JAR durante el arranque/ejecución: debe mostrar un error sin perder la configuración anterior. Forge/NeoForge con ModLauncher debe rechazar explícitamente una personalización activa.
- [ ] En el drawer de versiones, elegir Minecraft y descargar una versión OptiFine. Comprobar progreso, Java automático y marca de instalado.
- [ ] Crear o editar una instancia con OptiFine instalado y lanzarla. Comprobar versiones legacy (1.12.2) y modernas (1.20.1).
- [ ] Activar loaders inestables y comprobar versiones preliminares de OptiFine. Probar actualizar el catálogo y reintentar después de un error de red.

La prueba de integración de OptiFine descarga los clientes y los instaladores oficiales, ejecuta el parcheador y comprueba perfiles y bibliotecas en un directorio temporal:

```bash
# Requiere Internet y Java en PATH (o indicar OPTIFINE_TEST_JAVA).
cargo test -p aqua optifine_official_install_smoke -- --ignored --nocapture
```

### Personalizar la interfaz

- [ ] Abrir Ajustes → Personalizar → Interfaz y probar 90 %, 100 %, 110 % y 125 % con la ventana en su tamaño mínimo. Comprobar clics, menús, scroll y paneles.
- [ ] Cambiar entre densidad del tema, compacta y cómoda con listas largas abiertas. Cambiar el tema, incluyendo uno importado con fuentes propias.
- [ ] Reiniciar el launcher: la escala, la densidad y la fuente elegidas deben conservarse.
- [ ] Restablecer valores: recuperar 100 % y el espaciado original del tema.

### Cierre del launcher durante el juego

La opción «Ocultar el launcher al jugar» espera el mensaje `Setting user...`,
como PolyMC. En las betas antiguas de Minecraft (`b1.7.3`, `b1.8.1`, etc.), que
pueden no emitirlo, también se oculta tras dos segundos desde el arranque correcto
de Java, si el proceso sigue activo. La salida o terminación del juego tiene
prioridad sobre esa espera. La ventana principal se minimiza y vuelve a
activarse al salir del juego.

- [ ] Activar la opción y lanzar Vanilla y un modpack. La ventana debe ocultarse al aparecer el mensaje y regresar al salir del juego.
- [ ] Repetir con la opción desactivada.
- [ ] Lanzar `b1.7.3` y `b1.8.1` sin el mensaje `Setting user`: el launcher debe ocultarse tras la espera y reaparecer al cerrar el juego. Con la opción desactivada debe permanecer visible.
- [ ] Cerrar una beta antes de cumplirse los dos segundos o provocar un fallo al ejecutar Java: la espera no debe ocultar posteriormente la ventana principal.
- [ ] Comprobar un fallo al ejecutar Java y, en una versión moderna, una salida anterior a `Setting user`: la ventana debe permanecer disponible.
- [ ] Forzar un crash después del cierre de la ventana: la ventana principal debe reaparecer con el estado de error y la última línea del log.
- [ ] Terminar el proceso desde la consola y probar una salida inmediatamente después de `Setting user`: debe restaurarse una sola ventana principal.
- [ ] Lanzar dos instancias antes de que se cierre la ventana. Terminar ambas en distinto orden: la segunda debe seguir supervisada tras salir de la primera.
- [ ] En Windows, Linux y macOS, comprobar el foco y el estado maximizado al reaparecer.
- [ ] Repetir varios ciclos y observar memoria/CPU con el monitor del sistema: los handles y lectores de instancias terminadas deben liberarse.

### Capturas de las instancias

- [ ] Abrir una galería vacía y otra con cientos de PNG, incluidas capturas 4K, verticales y corruptas. Desplazarse rápido y volver al inicio; las miniaturas deben aparecer progresivamente y los originales abrirse sin alteraciones.
- [ ] Probar flechas, Inicio/Fin, Enter y Escape; redimensionar la ventana y cambiar tema/escala con la galería abierta. Comprobar que no se solapan filas.
- [ ] Borrar una captura y la última de la lista; cancelar y simular un error de borrado. Cambiar de instancia durante una lectura/borrado: no debe reaparecer contenido de la instancia anterior.
- [ ] Comparar RAM y CPU en producción con la misma galería al abrir, recorrer, minimizar y cerrar.

### Mundos de las instancias

- [ ] Abrir Mundos en una instancia vacía, Vanilla y con mods; comprobar iconos, búsqueda, orden y paginación de 50 elementos.
- [ ] Importar una carpeta y ZIP con `level.dat` en raíz o en una carpeta interior. Repetir la importación: debe crear otra carpeta sin sobrescribir.
- [ ] Exportar y volver a importar un mundo con dimensiones y datos de mods. Verificarlo en Minecraft.
- [ ] Renombrar un mundo con caracteres Unicode: comprobar el nombre dentro de Minecraft y que la carpeta no cambie.
- [ ] Restablecer el icono de un mundo: comprobar que desaparece de la lista y se elimina el archivo `icon.png`.
- [ ] Abrir datapacks de un mundo: debe abrirse la carpeta `datapacks` del mundo en el explorador del sistema.
- [ ] Duplicar y eliminar la copia tras confirmar; el original debe conservarse.
- [ ] Mostrar un mundo con `level.dat` dañado y `level.dat_old` válido; debe ofrecer abrir/exportar sin habilitar renombrar.
- [ ] Calcular tamaño bajo demanda; iniciar/cerrar Minecraft y comprobar bloqueo de operaciones y actualización del listado.
- [ ] Durante una copia o ZIP grande, comprobar progreso y respuesta de la interfaz. Intentar lanzar, renombrar o eliminar la instancia: debe rechazarlo hasta terminar la operación.
- [ ] Cambiar rápidamente entre instancias durante una carga/operación: las respuestas antiguas no deben aparecer en otra instancia. Volver y actualizar al terminar.

### Servidores de las instancias

- Ejecutar `cargo test -p zellkern server_launch_tests`.
- [ ] Abrir Servidores en una instancia sin `servers.dat`; añadir, editar, reordenar y eliminar entradas, incluidas direcciones duplicadas. Comprobar la lista dentro de Minecraft.
- [ ] Probar Preguntar/Aceptar/Rechazar paquetes de recursos y comprobar que se conservan iconos y campos de mods al editar nombres.
- [ ] Actualizar estado con servidores accesibles y sin respuesta; verificar descripción, jugadores, ping e iconos PNG.
- [ ] Probar dominios con SRV, IP, puertos personalizados e IPv6; comprobar la conexión con Vanilla y loaders, en una versión moderna y otra anterior a Quick Play.
- [ ] Conectar con el Java requerido sin instalar: instalar desde el diálogo y comprobar que el reintento conserva el servidor elegido.
- [ ] Cambiar rápidamente entre instancias, salir durante una consulta y actualizar varias veces; las respuestas anteriores no deben contaminar la lista actual.
- [ ] Iniciar Minecraft: la edición queda bloqueada, pero las consultas siguen disponibles. Al cerrar el juego se recarga la lista.
- [ ] Modificar `servers.dat` externamente con un formulario abierto: al guardar debe informar un conflicto. Un archivo corrupto debe informar el error sin sobrescribirlo.
- [ ] Verificar búsqueda y paginación con más de 50 servidores, navegación por teclado y diseño estrecho.
- [ ] Con 1000 entradas, consultar únicamente las visibles y la seleccionada; direcciones duplicadas deben compartir consulta. Comprobar como máximo 2 consultas activas.
- [ ] Volver a una página reciente: reutilizar estados durante 30 segundos e iconos durante 5 minutos. Renombrar/reordenar/cambiar paquetes de recursos conserva resultados; cambiar dirección invalida el icono. Actualizar fuerza las consultas.
- [ ] Escribir rápidamente en el buscador, cambiar de página y ocultar/cerrar la ventana: cancelar consultas antiguas sin respuestas tardías ni acumulación. Las cachés tienen un límite de 100 entradas y 512 KiB estimados de texto cada una, además de los recursos de hasta 51 filas activas; cerrar la pestaña libera ambos.

### CrashHandler del launcher

```bash
cargo test -p cubiclauncher --lib services::crash_report
# Disparadores solo en builds de desarrollo (en release se ignoran):
CUBIC_CRASH_TEST=early cargo run --bin cubiclauncher
CUBIC_CRASH_TEST=theme cargo run --bin cubiclauncher
CUBIC_CRASH_TEST=after-gpui cargo run --bin cubiclauncher
CUBIC_CRASH_TEST=worker cargo run --bin cubiclauncher
CUBIC_CRASH_TEST=recovered cargo run --bin cubiclauncher
CUBIC_CRASH_TEST=handler-fail cargo run --bin cubiclauncher -- --crash-handler
```

- [ ] `early`, `theme` y `after-gpui` abren el CrashHandler con el motivo y la etapa correctos, y dejan `crash-*.txt/.json` en `~/.cubic/crash-reports/launcher/` sin tokens ni rutas personales (buscar `token=`, correos y `$HOME`).
- [ ] `recovered` (panic capturado) y `worker` (panic en un hilo secundario) **no** abren el CrashHandler en desarrollo y la app sigue funcionando; al cerrar normalmente no queda reporte accionable.
- [ ] En release, un panic es fatal (`panic = "abort"`): el handler abre igual. Los disparadores `CUBIC_CRASH_TEST` no hacen nada en release.
- [ ] Señales: `kill -SEGV <pid>` y `kill -9 <pid>` abren el handler con motivo de terminación nativa; `kill -TERM`/`-INT` no. Sin `DISPLAY` ni `WAYLAND_DISPLAY` el launcher no abre su ventana y aparece el CrashHandler o, si GPUI también falla ahí, el diálogo del sistema con la ruta del reporte.
- [ ] `CUBIC_CRASH_TEST=handler-fail` con `--crash-handler` muestra el diálogo nativo básico y no entra en bucle ni abre una segunda ventana.
- [ ] Tema corrupto: crear un tema de usuario inválido y seleccionarlo en ajustes; ante un crash la ventana usa el tema oscuro integrado, no el corrupto.
- [ ] Con `~/.cubic/crash-reports/launcher` de solo lectura, el handler avisa que no pudo escribir el reporte pero copiar/guardar siguen funcionando.
- [ ] Cierre normal de la ventana, «Ocultar al jugar» y la actualización (AppImage) no generan reportes ni abren el handler.
- [ ] Con Minecraft abierto, matar el launcher (`kill -SEGV`): el juego sigue vivo; **Reiniciar CubicLauncher** abre una instancia nueva y cerrar el handler no mata el juego (la sesión de juego queda huérfana, limitación conocida).
- [ ] Tres crashes seguidos al arrancar: el handler muestra el aviso de bucle; el supervisor nunca reinicia solo. Lanzar el handler dos veces para el mismo reporte no duplica la ventana.
- [ ] Copiar error pega el `.txt` sanitizado completo. Guardar `.txt` y `.zip` escriben donde elige el diálogo; el zip contiene `crash.txt`, `incident.json` y `launcher-log.txt` sin datos de instancias ni credenciales.
- [ ] **Reportar problema en GitHub** muestra la vista previa (título, cuerpo, aviso del .zip) antes de abrir; el formulario llega prellenado con título y secciones. Con un mensaje larguísimo el enlace se recorta y el cuerpo completo queda en el portapapeles. Si no hay navegador, copiar enlace y contenido funciona.
- [ ] Un crash de Minecraft (exit code de Java, mods incompatibles) sigue apareciendo en la consola/diagnóstico de la instancia y **no** abre el CrashHandler.
- [ ] En el AppImage y en Windows/macOS: el supervisor reejecuta el mismo binario sin errores de ruta (montaje AppImage, `.app`, instalador NSIS) y **Reiniciar** vuelve a abrir el launcher.

### Consola y errores de lanzamiento

- [ ] Con "Abrir la consola al iniciar instancias" desactivado, lanzar sin el Java requerido: debe aparecer el modal de Java, sin iniciar el juego ni mostrar un error de crash.
- [ ] Con "Abrir la consola al iniciar instancias" activado, lanzar una instancia: la consola debe abrirse sola al arrancar el juego y recibir la salida en vivo; si después hay un crash, la misma ventana debe mostrar el banner/diagnóstico sin abrirse una segunda.
- [ ] Probar un fallo anterior a la creación del proceso (por ejemplo, ejecutable Java inválido): debe conservarse el error de la instancia.
- [ ] Forzar el cierre desde el launcher: no debe generarse un estado de crash.
- [ ] Provocar un crash real de un proceso iniciado: debe mostrarse el estado de error y conservarse el log en `~/.cubic/logs/<instancia>.log`. La salida normal no debe mostrarlo.
- [ ] Cerrar el juego desde su propio menú en una instancia con mods que retrasan el apagado (p. ej. Meteor/Baritone): el cliente registra `Stopping!` y el watchdog de apagado puede terminar el proceso con un código distinto de cero. No debe tratarse como crash.
- [ ] Volver a lanzar una instancia que se cerró por la fuerza y provocar un crash: debe detectarse como un nuevo crash.
- [ ] Verificar que la preferencia "Abrir la consola al iniciar instancias" persiste al reiniciar.

### Descarga de versiones

#### Recuperación de errores y concurrencia

```bash
cargo test -p aqua downloaders
cargo test -p cubiclauncher --lib services::storage
```

- Las descargas obligatorias deben fallar si se agotan todas sus URLs, sin
  finalizar el batch ni dejar abierto el canal de progreso. Los metadatos de
  Minecraft/Fabric/Quilt se publican al finalizar y reemplazan perfiles dañados.
- Probar reintentos después de interrumpir la descarga del cliente, bibliotecas
  y assets; un JSON existente no debe ocultar la instalación incompleta.
- Intentar purgar/cambiar `shared`, reinstalar una versión o eliminar un JRE
  durante un arranque, juego o descarga: debe rechazar la operación incompatible.
  Tras finalizar, debe volver a permitirse. Cambiar `shared` y lanzar de nuevo:
  debe usarse la ubicación nueva, sin reiniciar el launcher.
- Probar manifiestos inválidos, credenciales caducadas y Java no ejecutable:
  el error debe propagarse y la instancia debe permitir un nuevo intento.

#### Descarga y cola

- [ ] En el drawer de una instancia, cambiar la versión/loader y usar **Descargar** o **Repair**.
- [ ] Elegir entre Vanilla, Fabric, Forge, NeoForge, Quilt y OptiFine, con versiones de Minecraft release, snapshot y alpha.
- [ ] Comprobar que la cola de descargas de la sidebar se abre y se actualiza con progreso, etapas y errores.
- [ ] Crear una instancia desde el modal de creación con cada tipo de loader y verificar que la descarga arranca y termina.

### Mods / Resource Packs / Shaders

- [ ] Buscar mods en Modrinth y CurseForge.
- [ ] Agregar mods al basket y descargarlos.
- [ ] Verificar que aparezcan en la sección Mods de la instancia.
- [ ] Repetir para Resource Packs y Shaders si aplica.
- [ ] En Local, mostrar dos archivos del mismo proyecto y seleccionar cada uno sin errores de claves duplicadas. Eliminar uno debe conservar el otro y sus metadatos.
- [ ] Activar/desactivar un mod con otra versión instalada: solo debe renombrarse el archivo seleccionado, conservando la selección tras el refresco.
- [ ] Cambiar de Modrinth/CurseForge a Local con una petición pendiente: la respuesta tardía no debe reemplazar ni mezclarse con los archivos locales.

#### Paquetes de texturas en versiones anteriores a 1.6

- [ ] Crear o importar una instancia `b1.7.3` (Beta 1.7.3), instalar un texture pack y comprobar que el archivo queda en `<instancia>/texturepacks`, no en `resourcepacks`.
- [ ] Verificar que el pack aparezca en la sección de recursos, que "Abrir carpeta" abra `texturepacks` y que el juego lo muestre.
- [ ] Colocar un pack manualmente en `<instancia>/resourcepacks`: al listar, abrir la carpeta o lanzar el juego debe moverse a `texturepacks` sin sobrescribir archivos existentes.
- [ ] Repetir con una instancia moderna (`1.20.1` o similar): los packs deben seguir usando `resourcepacks` y no debe crearse `texturepacks`.
- [ ] Exportar la instancia legacy a ZIP y a mrpack: el pack de `texturepacks` debe conservarse.

#### Market y memoria

- La caché de JSON conserva hasta 4 MiB y 200 entradas (1 MiB por entrada) con
  TTL de 5 minutos; respuestas mayores siguen disponibles pero no se cachean.
- [ ] Recorrer más de 300 resultados y volver arriba: las páginas descartadas se recuperan sin reiniciar el scroll. Abrir/cerrar un detalle debe mantener la posición.
- [ ] Repetir apertura/cierre de la market y de sus selectores mientras hay consultas lentas, escaneos o resolución de dependencias. No deben quedar menús, listeners ni tarjetas desconectadas retenidas.
- [ ] Cerrar durante una descarga confirmada: la descarga debe continuar; su finalización no debe reactivar el estado desmontado. Volver a abrir y comprobar los archivos instalados.
- [ ] Comparar memoria del proceso después de varias sesiones equivalentes y tras expirar cachés.

### Autenticación

- Ejecutar `cargo test -p zellkern`, `cargo test -p launchwerk --features auth offline` para comprobar el UUID offline estándar, su persistencia y los argumentos de lanzamiento modernos/legacy.
- [ ] Cambiar entre usuarios guardados.
- [ ] Agregar cuenta offline.
- [ ] Con la misma cuenta offline, entrar a un mundo, obtener un avance y guardar. Cerrar Minecraft y el launcher, volver a abrirlos y comprobar que `--uuid` y los archivos de `stats`/`advancements` mantienen la identidad y el progreso. Repetir con un perfil antiguo cuyo UUID esté vacío y con otro que tenga un UUID válido guardado.
- [ ] (Si se puede) probar Microsoft / Yggdrasil.

### Modpacks y themes

#### Seguridad de importación CurseForge y ZIP

```bash
cargo test -p zellkern path_security
cargo test -p aqua traversal_loader_versions
cargo test -p cubiclauncher --lib services::curseforge_modpack
cargo test -p cubiclauncher --lib services::modpack
```

- Las regresiones usan directorios temporales y archivos testigo: traversal en
  `overrides`, nombres ZIP y versiones; rutas absolutas/Windows; nombres de
  dispositivo y ADS; metadatos reservados; symlinks y hardlinks; fallos parciales;
  recarga de `instance.cub` manipulado y cuarentena/eliminación confinada.
- La instalación valida el ZIP antes de descargar archivos, prepara el contenido
  en un staging privado y protege los metadatos del launcher. Los identificadores
  de versión se vuelven a validar en los consumidores de rutas y los temporales
  Forge/NeoForge no se derivan de esos identificadores.
- En Windows, verificar también junctions y almacenamiento en otra unidad; en
  Linux/macOS, verificar almacenamiento configurado mediante un symlink. La raíz
  configurada puede estar enlazada; los descendientes importados no pueden
  redirigir las operaciones fuera de ella.

#### Themes

- Ejecutar `cargo test -p cubiclauncher --lib services::theme_v2` para comprobar la conversión de temas V2 (secciones, tokens, herencia y assets).
- [ ] Arrastrar un `.mrpack` o `.zip` al launcher e importarlo.
- [ ] Cambiar de tema y verificar que se apliquen colores, radios, espaciados y fuentes del tema.
- [ ] Comprobar colores de logs, descargas, notificaciones y overlays con los temas claros/oscuros y un tema custom. Los botones primarios deben usar `--accent-text`.
- [ ] Importar un theme `.zip`, `.cbth`, `.json` o una carpeta, y exportarlo desde Ajustes.
- [ ] Comparar temas V1/V2 con fondos, fuentes e iconos: deben conservar su apariencia.
- [ ] Cambiar rápidamente A -> B -> A y simular un fallo de lectura: el tema anterior debe conservarse y las cargas tardías no deben mezclar fuentes o imágenes.
- [ ] Volver a seleccionar un tema ya cargado: no debe re-leer el JSON desde disco si el tema está cacheado.
- [ ] Reimportar el tema activo desde ajustes y arrastrando el archivo, reemplazando iconos y fondos sin cambiar sus nombres.
- [ ] Importar un reemplazo corrupto: la instalación anterior debe seguir intacta. Comprobar también paquetes antiguos exportados en Windows con separadores inversos.
- [ ] Comprobar avisos no bloqueantes en ajustes con más de 12 fuentes, `Inject.css` mayor de 256 KiB o un fondo de más de 40.000.000 píxeles.
- [ ] Verificar watcher e importaciones en Windows/macOS y con el directorio de temas enlazado o montado en otro disco.

### Ajustes generales

#### Actualización del launcher

- [ ] Comprobar el apartado de actualizaciones en Ajustes: el estado guardado y el
  control de búsqueda automática deben persistir al reiniciar.

#### Idiomas

`services::i18n` bundlea `es-ES` y `en-US`, aplanando ambos JSON al arrancar y
usando inglés como fallback. Los demás idiomas se descargan bajo demanda desde
`https://i18n.cubiclauncher.org/<code>` y se guardan en caché en disco.

- [ ] Cambiar entre idiomas incluidos y descargados y reiniciar sin Internet:
  debe conservarse el idioma elegido, con fallback para claves ausentes.
- [ ] Cambiar idioma y verificar traducciones de la interfaz y del modal de Java.

#### Ajustes de Minecraft y Java

- [ ] Cambiar idioma y verificar traducciones.
- [ ] Cambiar RAM min/max de una instancia.
- [ ] Cambiar versión de Java en una instancia.
- [ ] Activar/desactivar Discord Rich Presence y snapshots/alpha.
- [ ] Probar perfiles de `options.txt` (aplicar, respaldar y restaurar).

### UI / misc

- [ ] Sidebar responsive en tamaño reducido y modo compacto.
- [ ] Drawer de edición de instancia: cambiar icono, nombre, versión.
- [ ] Cerrar y reabrir el modal de crear instancia: no debe quedar estado sucio.
