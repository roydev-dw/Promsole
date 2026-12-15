# <img src="assets/icon-256.png" width="96" alt=""> Void

Terminal moderna para macOS y Windows inspirada en Warp, con estilo Neovim: bloques de comandos, pestañas y workspaces, selectores de carpetas, ramas y versiones de Node, 49 temas e interfaz en español. Hecha en Rust con [egui](https://github.com/emilk/egui).

Antes se llamaba **Promsole**. El nombre y la identidad visual se inspiran en la subclase de Vacío del Caminante del Vacío de Destiny 2: un fondo casi negro con matiz violeta y una sola energía, la Nova, que marca dónde está tu atención. La historia de la paleta está en [DESIGN.md](DESIGN.md).

## Si tenías Promsole

- **Homebrew:** se migra solo con `brew update && brew upgrade`. Si Homebrew avisa que el tap no es de confianza, ejecuta antes `brew trust roydev-dw/tap`.
- **Scoop:** `scoop update promsole` sigue funcionando y te mueve a Void; cuando quieras, cambia con `scoop uninstall promsole; scoop install void-rift`.
- **npm:** instala `npm i -g void-rift` (el paquete `promsole` quedó obsoleto).
- Tu configuración, historial y pestañas se migran solos la primera vez que abres Void.
- macOS volverá a pedirte permiso para las notificaciones, porque cambió el identificador de la app.

## Funciones

- **Bloques de comandos**: cada comando muestra su carpeta, rama git, hora, duración y código de salida, con historial navegable, búsqueda y sugerencias.
- **Aviso al terminar un comando**: notificación de macOS con sonido, rebote del ícono en el Dock y un punto en la pestaña (verde si salió bien, rojo si falló) hasta que la miras. Se activa o desactiva, y se fija la duración mínima, en Configuración → Funciones → Avisos.
- **Paneles divididos** con un shell real (zsh o bash) en cada uno; muévete entre ellos con ⌘⌥ + flechas.
- **Pestañas con nombre y color** propios. Arrastra una pestaña sobre el centro de otra tarjeta de la barra lateral para formar un **workspace**; suéltala en los bordes para reordenar.
- **Selectores estilo Telescope** para carpetas, ramas y versiones de Node desde los chips de contexto: escribe para filtrar, ↑/↓ para navegar, Enter para elegir y Esc para cerrar.
- **Resaltado de comandos existentes** en la línea de entrada: builtins, ejecutables, rutas, flags y strings se distinguen por colores.
- **Sugerencias del historial** con la flecha derecha para aceptarlas, más autocompletado con Tab.
- **49 temas** (9 propios, entre ellos **Voidwalker**, el predeterminado, y 40 importados), con adaptación de los colores de los programas al tema y contraste mínimo configurable.
- **Mouse en programas de pantalla completa** como Claude Code, vim o htop.
- **Sesión que vuelve**: al reabrir se recuperan pestañas, paneles, bloques e historial, y se reanuda `claude --continue` si Claude Code estaba corriendo.
- **Atajos de teclado**: ⌘T nueva pestaña, ⌘D dividir, ⌘P paleta de comandos, ⌘F buscar, ⌘K limpiar bloques, ⌘, configuración y ⌘/ lista de atajos (entre muchos otros).

## Instalación

### macOS con Homebrew

```sh
brew install --cask roydev-dw/tap/void-rift
```

Ese comando agrega el tap y la instala en un solo paso. Si Homebrew avisa que el tap no es de confianza, ejecuta antes `brew trust roydev-dw/tap`. Para actualizar: `brew update && brew upgrade --cask roydev-dw/tap/void-rift`.

El cask descarga el zip del release, instala `Void.app` y le quita la cuarentena para que puedas abrirla sin problemas. La app está firmada de forma ad-hoc, no con un certificado de Apple: si la descargas a mano, macOS puede pedirte que la abras desde «Configuración del sistema → Privacidad y seguridad».

### Windows con Scoop

```powershell
scoop bucket add roydev-dw https://github.com/roydev-dw/scoop-bucket
scoop install roydev-dw/void-rift
```

Para actualizar: `scoop update void-rift`.

### Windows con winget (pronto)

```powershell
winget install roydev-dw.VoidRift
```

El paquete está en revisión en el catálogo de Microsoft.

### npm, pnpm, yarn o bun (pronto, macOS y Windows)

```sh
pnpm add -g void-rift   # o: npm i -g void-rift
void-rift               # abre la app
```

El paquete descarga la app del release de GitHub. Con pnpm la descarga ocurre la primera vez que ejecutas `void-rift`.

### Windows a mano

Descarga `Void-x.y.z-windows-x64.zip` desde la pestaña [Releases](https://github.com/roydev-dw/void-rift-releases/releases), descomprímelo y ejecuta `void-rift.exe`. Como la app no está firmada, es posible que aparezca SmartScreen: elige **Más información → Ejecutar de todas formas**.

> El soporte de Windows es nuevo: si algo no funciona, abre un [issue](https://github.com/roydev-dw/void-rift-releases/issues).

### Desde el código

Necesitas Rust estable. Ejecuta `cargo build --release` y después `./bundle.sh`, que genera `dist/Void.app`. Si ya tienes un binario (por ejemplo, el universal de macOS), puedes pasarle la ruta con `BIN=ruta/al/binario ./bundle.sh`.

## Controlar Void desde Claude Code

Void puede recibir órdenes de Claude Code (u otro programa) para abrir pestañas, ejecutar comandos y leer su salida, con `void-rift ctl …`. Dentro de cada pestaña de Void, la variable `VOID_CLI` apunta al binario y `VOID_CONTROL` al archivo de conexión.

Para instalar la skill en Claude Code, abre **Configuración → Funciones → Claude Code** y pulsa **Instalar** (ahí mismo ves si está instalada o desactualizada y puedes actualizarla). También se puede desde la terminal:

```sh
/Applications/Void.app/Contents/MacOS/void-rift ctl install-skill
```

Esto crea `~/.claude/skills/void-rift/SKILL.md`. Después, desde `claude` dentro de una pestaña de Void, puedes pedir por ejemplo: «abre el workspace `nav.code-workspace` en Void: en frontend corre `npm run dev` y en los mfe `pnpm build:ce && pnpm preview:ce`». Claude abre una pestaña por carpeta, agrupadas en el workspace «nav», y luego lee su salida para decirte si arrancaron. Tú sigues en tu pestaña.

Comandos: `ctl tab`, `ctl run`, `ctl list`, `ctl read`, `ctl close` e `install-skill`. La respuesta es una línea JSON en stdout (también ante un error de uso: `{"ok":false,"error":"…"}`); el código de salida es 0 si todo salió bien, 1 si hubo un error, 2 si el usuario rechazó y 3 si no hubo respuesta a tiempo.

- `ctl tab` responde `{"ok":true,"tab":N}` con el id de la pestaña nueva. La carpeta se guarda con su ruta canónica.
- `ctl list` responde `{"ok":true,"tabs":[…]}`; cada pestaña trae `id`, `title`, `cwd`, `workspace` (o `null`), `running` (el comando que está corriendo, o `null`) y `last_exit` (código de salida del último comando terminado, o `null`).
- `ctl read` responde `command` (o `null`), `running` (`true`/`false`), `exit` (`null` mientras corre) y `output` (las últimas líneas; 40 por defecto, máximo 500 con `--lines`).

### Confirmación en Void

Piden aprobación en un cuadro de Void: todo `ctl tab` (con o sin `--run`: abrir una terminal ya ejecuta el rc de tu shell y `git` en esa carpeta), `ctl run` y `ctl close` de una pestaña con un comando corriendo. `ctl list` y `ctl read` no la piden, ni `ctl close` de una pestaña sin nada corriendo. El cuadro muestra la carpeta, la pestaña y el workspace, y el comando completo (los tabs y las tiradas largas de espacios se ven marcados; si el comando no entra, la barra de desplazamiento queda visible y se indica cuántas líneas faltan). Puedes **Permitir** (Enter), **Rechazar** (Esc) o, si hay varios pedidos en cola, **Permitir los N**, que aprueba solo los N que muestra el botón. Para que no apruebes algo sin verlo, Enter y los botones de permitir no responden hasta que el pedido lleva un momento (menos de medio segundo) a la vista con la ventana de Void enfocada; si llega mientras estás en otra app, esa espera empieza cuando vuelves. No existe «permitir siempre». Si no respondes en 120 segundos, el pedido se descarta. Se rechazan sin preguntar los comandos con caracteres de control (salvo saltos de línea y tabs) o invisibles (de ancho cero, de dirección del texto y blancos especiales como el espacio de no separación o el espacio ideográfico; solo valen el espacio común, el tab y el salto de línea), y los `--title` o `--workspace` con cualquiera de esos caracteres (incluidos saltos de línea y tabs) o de más de 80 caracteres.

> **No apruebes `ctl` de forma permanente en Claude Code.** Si lo haces, `ctl tab --run "<lo que sea>"` cabría en esa regla. El cuadro de Void es la segunda barrera; mantén también el permiso de Claude Code por llamada.

El servidor solo escucha en `127.0.0.1` y exige un token guardado en un archivo legible solo por tu usuario.

## Desarrollo

```sh
cargo test
```

### Flags de depuración

- `--screenshot archivo.png`: abre la ventana, dibuja unos 120 cuadros, guarda una captura y se cierra. No sobrescribe la sesión guardada.
- `--run "comando"`: deja un comando en cola en el primer panel (se puede repetir).
- `--open-picker node|dir|branch`: abre ese selector automáticamente después de unos 60 cuadros (con `--screenshot` se ve el popup en la imagen).
- `--open-settings cuenta|apariencia|funciones|atajos|privacidad|acerca`: abre Configuración directamente en esa sección. Ejemplo: `TS_DATA_DIR=/tmp/tsf ./target/release/void-rift --screenshot /tmp/tsf/cuenta.png --open-settings cuenta`.
- `--settings-scroll N` (o `TS_SETTINGS_SCROLL=N`): fija el desplazamiento vertical inicial, en píxeles, del ScrollArea de Configuración (sólo en el primer cuadro). Ejemplo: `TS_DATA_DIR=/tmp/st ./target/release/void-rift --open-settings apariencia --settings-scroll 2000 --screenshot /tmp/st/texto.png`.
- `--window-size AxB`: fija el tamaño inicial de la ventana en píxeles lógicos (mínimo 480x320). Ejemplo: `TS_DATA_DIR=/tmp/st ./target/release/void-rift --open-settings acerca --window-size 560x400 --screenshot /tmp/st/acerca.png`.
- `--theme-filter oscuros|claros`: fija el filtro inicial de temas en Configuración > Apariencia. Ejemplo: `TS_DATA_DIR=/tmp/st ./target/release/void-rift --open-settings apariencia --theme-filter claros --screenshot /tmp/st/claros.png`.
- `--fake-update X.Y.Z`: simula que hay una versión nueva (sin consultar la red) para ver el aviso. Ejemplo: `TS_DATA_DIR=/tmp/upd ./target/release/void-rift --fake-update 9.9.9 --screenshot /tmp/upd/toast.png`.
- `--fake-limits`: muestra en la línea de estado el uso del plan de Claude con datos de muestra (sin red ni credenciales). Ejemplo: `TS_DATA_DIR=/tmp/lim ./target/release/void-rift --fake-limits --screenshot /tmp/lim/lim.png`.
- `--fake-restart X.Y.Z`: simula que esa versión ya quedó instalada en disco y falta reiniciar (aviso «instalada» con «Reiniciar ahora», sin tocar nada). Ejemplo: `TS_DATA_DIR=/tmp/rst ./target/release/void-rift --fake-restart 9.9.9 --screenshot /tmp/rst/toast.png`.
- `--auto-restart-test`: revisa el bundle en disco desde el inicio y, al detectar una versión más nueva en su Info.plist, se reinicia solo (prueba del relanzamiento en macOS).
- `--open-bell`: abre el popup de la campanita de novedades después de unos 60 cuadros (con `--screenshot` se ve en la imagen). Se combina con `--fake-update X.Y.Z`. Ejemplo: `TS_DATA_DIR=/tmp/bell ./target/release/void-rift --fake-update 9.9.9 --open-bell --screenshot /tmp/bell/bell.png`.
- `--hover-tooltip`: deja el puntero sobre el chip de carpeta de la línea de estado para que el tooltip «Cambiar directorio» salga en la captura. Ejemplo: `TS_DATA_DIR=/tmp/tip ./target/release/void-rift --hover-tooltip --screenshot /tmp/tip/tip.png`.
- `--screensaver`: muestra el protector de pantalla «Singularidad» de inmediato (con `--screenshot` no se descarta con la entrada). Ejemplo: `TS_DATA_DIR=/tmp/ss ./target/release/void-rift --screensaver --screenshot /tmp/ss/protector.png`. Se configura en Configuración → Apariencia → Protector de pantalla (hay un botón «Probar ahora»).
- `--split`: divide la pestaña inicial hacia la derecha al arrancar (útil con `--screenshot`).
- `--demo-workspace`: crea 3 pestañas y agrupa las 2 últimas en un workspace «Espacio 1» activo. Ejemplo: `TS_DATA_DIR=/tmp/wsdemo ./target/release/void-rift --demo-workspace --screenshot /tmp/wsdemo/ws.png`. Si ya hay workspaces guardados en esa carpeta de datos, no los duplica.
- `--demo-workspace-single`: crea 2 pestañas y deja la última sola en un workspace «Espacio 1» activo (un workspace puede tener una sola pestaña). Ejemplo: `TS_DATA_DIR=/tmp/wsone ./target/release/void-rift --demo-workspace-single --screenshot /tmp/wsone/ws.png`.
- `--open-new-menu`: abre el menú del botón + de la barra lateral («Nueva pestaña» / «Nuevo workspace») después de unos 60 cuadros (con `--screenshot` se ve en la imagen).
- `--open-plus-menu`: igual que `--open-new-menu`; el menú incluye «Reabrir pestaña cerrada» y «Pestañas cerradas» (historial en `closed_tabs.json` del directorio de datos, máx. 30). `--open-closed-submenu` además deja abierto el submenú. Ejemplo: `TS_DATA_DIR=/tmp/hist ./target/release/void-rift --screenshot /tmp/hist/sub.png --open-closed-submenu`.
- `--demo-approval 1|2|3|long|close|multi|open` (solo en builds de depuración): encola pedidos de control remoto falsos para ver el cuadro de confirmación. Ejemplo: `TS_DATA_DIR=$(mktemp -d) cargo run -- --demo-approval multi --screenshot /tmp/aprobar.png`.
- `--open-overlay palette|themes|history|rename|rename-workspace`: abre ese overlay después de unos 70 cuadros. `rename-workspace` renombra el workspace de la pestaña activa (sin workspaces, abre con «Espacio 1» e índice 0; combínalo con `--demo-workspace` para uno real). Ejemplo: `TS_DATA_DIR=/tmp/rw ./target/release/void-rift --demo-workspace --open-overlay rename-workspace --screenshot /tmp/rw/rw.png`.
- `--open-overlay start-command` abre el editor «Comando de inicio» de la pestaña activa (precargado con su comando guardado o el último ejecutado).
- `--pointer "140,106 ;; 205,106,click ;; wait ;; 100,112,right"`: puntero simulado, un paso por cuadro (en puntos de la ventana) una vez pasados 5 s de arranque, para que los shells estén listos. Cada paso es `x,y` (mover), `x,y,click`, `x,y,right` o `wait`; la captura espera a que terminen los pasos. Sirve para menús contextuales, hovers y botones. Ejemplo con la sesión de un workspace en `$TS_DATA_DIR`: `--pointer "100,112 ;; 100,112,right"` abre el menú de la primera tarjeta.
- `--overlay-text "texto"`: rellena el campo de los overlays de renombrar (pestaña y workspace), por ejemplo con un texto largo para probar el scroll horizontal. Ejemplo: `TS_DATA_DIR=/tmp/rw ./target/release/void-rift --open-overlay rename-workspace --overlay-text "~/proyectos/Backend/haddacloud-api-gateway-graphql-muy-largo" --screenshot /tmp/rw/largo.png`.
- `--keys "Left Home End Backspace x"`: desde el cuadro 80 inyecta esas teclas, una por cuadro (nombres de tecla de egui como `Left`, `Home`, `Enter`; un carácter suelto se escribe como texto). Se usa con `--open-overlay` o `--open-picker`. Ejemplo: `TS_DATA_DIR=/tmp/rw ./target/release/void-rift --open-overlay rename-workspace --overlay-text "~/proyectos/Backend/haddacloud-api-gateway-graphql-muy-largo" --keys "Home Right Right" --screenshot /tmp/rw/caret.png`.
- `--export-config archivo.json` / `--import-config archivo.json`: exportan o importan los ajustes sin ventana ni diálogos, por el mismo código que Configuración → Cuenta → Configuración (el import crea antes `settings.respaldo-AAAAMMDD-HHMMSS.json` en la carpeta de datos). Salen con código 0 o 1 y escriben el mensaje en la salida. Ejemplo: `TS_DATA_DIR=/tmp/cfg ./target/release/void-rift --export-config /tmp/cfg/ajustes.json`.
- `TS_DATA_DIR=/ruta`: usa otra carpeta de datos.

## Créditos

- Tipografías [Inter](https://rsms.me/inter/) y [JetBrains Mono](https://www.jetbrains.com/lp/mono/), ambas bajo licencia OFL, y los íconos de [Symbols Nerd Font](https://www.nerdfonts.com/) (v3.4.0, licencia MIT), para que Neovim, eza o starship muestren sus íconos sin instalar nada; las licencias están en `assets/fonts/`.
- Temas importados de [iTerm2-Color-Schemes](https://github.com/mbadolato/iTerm2-Color-Schemes), licencia MIT.

## Licencia

MIT. Mira el archivo [LICENSE](LICENSE).
