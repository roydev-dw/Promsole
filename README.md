# <img src="assets/icon-256.png" width="96" alt=""> Promsole

Terminal moderna para macOS inspirada en Warp, con estilo Neovim: bloques de comandos, pestañas y workspaces, selectores de carpetas, ramas y versiones de Node, 48 temas e interfaz en español. Hecha en Rust con [egui](https://github.com/emilk/egui).

## Funciones

- **Bloques de comandos**: cada comando muestra su carpeta, rama git, hora, duración y código de salida, con historial navegable, búsqueda y sugerencias.
- **Paneles divididos** con un shell real (zsh o bash) en cada uno; muévete entre ellos con ⌘⌥ + flechas.
- **Pestañas con nombre y color** propios. Arrastra una pestaña sobre el centro de otra tarjeta de la barra lateral para formar un **workspace**; suéltala en los bordes para reordenar.
- **Selectores estilo Telescope** para carpetas, ramas y versiones de Node desde los chips de contexto: escribe para filtrar, ↑/↓ para navegar, Enter para elegir y Esc para cerrar.
- **Resaltado de comandos existentes** en la línea de entrada: builtins, ejecutables, rutas, flags y strings se distinguen por colores.
- **Sugerencias del historial** con la flecha derecha para aceptarlas, más autocompletado con Tab.
- **48 temas** (8 propios y 40 importados), con adaptación de los colores de los programas al tema y contraste mínimo configurable.
- **Mouse en programas de pantalla completa** como Claude Code, vim o htop.
- **Sesión que vuelve**: al reabrir se recuperan pestañas, paneles, bloques e historial, y se reanuda `claude --continue` si Claude Code estaba corriendo.
- **Atajos de teclado**: ⌘T nueva pestaña, ⌘D dividir, ⌘P paleta de comandos, ⌘F buscar, ⌘K limpiar bloques, ⌘, configuración y ⌘/ lista de atajos (entre muchos otros).

## Instalación

### macOS con Homebrew

```sh
brew install --cask roydev-dw/tap/promsole
```

Ese comando agrega el tap y la instala en un solo paso. Si Homebrew avisa que el tap no es de confianza, ejecuta antes `brew trust roydev-dw/tap`. Para actualizar: `brew upgrade --cask roydev-dw/tap/promsole`.

El cask descarga el zip del release, instala `Promsole.app` y le quita la cuarentena para que puedas abrirla sin problemas. La app está firmada de forma ad-hoc, no con un certificado de Apple: si la descargas a mano, macOS puede pedirte que la abras desde «Configuración del sistema → Privacidad y seguridad».

### Windows con Scoop

```powershell
scoop bucket add promsole https://github.com/roydev-dw/scoop-bucket
scoop install promsole/promsole
```

Para actualizar: `scoop update promsole`.

### Windows con winget (pronto)

```powershell
winget install roydev-dw.Promsole
```

El paquete está en revisión en el catálogo de Microsoft.

### npm, pnpm, yarn o bun (pronto, macOS y Windows)

```sh
pnpm add -g promsole   # o: npm i -g promsole
promsole               # abre la app
```

El paquete descarga la app del release de GitHub. Con pnpm la descarga ocurre la primera vez que ejecutas `promsole`.

### Windows a mano

Descarga `Promsole-x.y.z-windows-x64.zip` desde la pestaña [Releases](https://github.com/roydev-dw/Promsole/releases), descomprímelo y ejecuta `promsole.exe`. Como la app no está firmada, es posible que aparezca SmartScreen: elige **Más información → Ejecutar de todas formas**.

> El soporte de Windows es nuevo: si algo no funciona, abre un [issue](https://github.com/roydev-dw/Promsole/issues).

### Desde el código

Necesitas Rust estable. Ejecuta `cargo build --release` y después `./bundle.sh`, que genera `dist/Promsole.app`. Si ya tienes un binario (por ejemplo, el universal de macOS), puedes pasarle la ruta con `BIN=ruta/al/binario ./bundle.sh`.

## Desarrollo

```sh
cargo test
```

### Flags de depuración

- `--screenshot archivo.png`: abre la ventana, dibuja unos 120 cuadros, guarda una captura y se cierra. No sobrescribe la sesión guardada.
- `--run "comando"`: deja un comando en cola en el primer panel (se puede repetir).
- `--open-picker node|dir|branch`: abre ese selector automáticamente después de unos 60 cuadros (con `--screenshot` se ve el popup en la imagen).
- `--open-settings cuenta|apariencia|funciones|atajos|privacidad|acerca`: abre Configuración directamente en esa sección. Ejemplo: `TS_DATA_DIR=/tmp/tsf ./target/release/promsole --screenshot /tmp/tsf/cuenta.png --open-settings cuenta`.
- `--settings-scroll N` (o `TS_SETTINGS_SCROLL=N`): fija el desplazamiento vertical inicial, en píxeles, del ScrollArea de Configuración (sólo en el primer cuadro). Ejemplo: `TS_DATA_DIR=/tmp/st ./target/release/promsole --open-settings apariencia --settings-scroll 2000 --screenshot /tmp/st/texto.png`.
- `--theme-filter oscuros|claros`: fija el filtro inicial de temas en Configuración > Apariencia. Ejemplo: `TS_DATA_DIR=/tmp/st ./target/release/promsole --open-settings apariencia --theme-filter claros --screenshot /tmp/st/claros.png`.
- `--fake-update X.Y.Z`: simula que hay una versión nueva (sin consultar la red) para ver el aviso. Ejemplo: `TS_DATA_DIR=/tmp/upd ./target/release/promsole --fake-update 9.9.9 --screenshot /tmp/upd/toast.png`.
- `--split`: divide la pestaña inicial hacia la derecha al arrancar (útil con `--screenshot`).
- `--demo-workspace`: crea 3 pestañas y agrupa las 2 últimas en un workspace «Espacio 1» activo. Ejemplo: `TS_DATA_DIR=/tmp/wsdemo ./target/release/promsole --demo-workspace --screenshot /tmp/wsdemo/ws.png`. Si ya hay workspaces guardados en esa carpeta de datos, no los duplica.
- `--demo-workspace-single`: crea 2 pestañas y deja la última sola en un workspace «Espacio 1» activo (un workspace puede tener una sola pestaña). Ejemplo: `TS_DATA_DIR=/tmp/wsone ./target/release/promsole --demo-workspace-single --screenshot /tmp/wsone/ws.png`.
- `--open-new-menu`: abre el menú del botón + de la barra lateral («Nueva pestaña» / «Nuevo workspace») después de unos 60 cuadros (con `--screenshot` se ve en la imagen).
- `TS_DATA_DIR=/ruta`: usa otra carpeta de datos.

## Créditos

- Tipografías [Inter](https://rsms.me/inter/) y [JetBrains Mono](https://www.jetbrains.com/lp/mono/), ambas bajo licencia OFL; las licencias están en `assets/fonts/`.
- Temas importados de [iTerm2-Color-Schemes](https://github.com/mbadolato/iTerm2-Color-Schemes), licencia MIT.

## Licencia

MIT. Mira el archivo [LICENSE](LICENSE).
