# Plan: funciones de otras terminales

Lista acordada con Gustavo (2 dic 2026). Cada fase es una versión publicada (Homebrew), en su propia rama `feat/<nombre>`.

## Estado inicial (revisado en el código)

- **Acciones de bloque**: ya existen. Copiar, copiar comando (⌘⇧C), copiar salida (⌘⌥⇧C), reingresar (⌘I) y volver a ejecutar; menú contextual en `pane_ui.rs` ~750, atajos en `app.rs`. Falta **compartir**.
- **Saltar entre prompts ⌘↑/⌘↓**: ya existe como `SelectPrevBlock`/`SelectNextBlock` (OSC 133 en `shell.rs`/`stream.rs`). Solo hay que verificar que haga scroll al bloque.
- **OSC**: `stream.rs::Performer::osc_dispatch` ya maneja 4/10/11/12/7/133. vt100 no soporta OSC 8 ni OSC 52, así que se interceptan ahí.

## Fase 1 → 0.1.14: enlaces y portapapeles
1. **⌘+clic en enlaces**:
   - URLs `http(s)://` detectadas en el texto visible: se abren con `open`.
   - `ruta:línea[:col]` relativa al cwd del panel, si el archivo existe: se abre en el editor (configuración `editor_command`, por defecto `code -g {file}:{line}`; si falla, `open`).
   - Hipervínculos **OSC 8** (`ESC ]8;;url ST texto ESC ]8;; ST`): se guardan rangos por celda en `stream.rs`.
   - Al pasar el mouse con ⌘: subrayado y cursor de mano.
2. **OSC 52**: `ESC ]52;c;<base64> ST` copia al portapapeles. Solo escritura; no se responde a lecturas (`?`). Se descartan payloads de más de 1 MB. Configuración `allow_osc52` activada por defecto.
3. **Compartir bloque**: "Copiar como Markdown", que copia el comando y la salida en un bloque de código.

Verificación:
- Tests unitarios de detección de URL y `archivo:línea` y del parser OSC 8/52.
- `printf '\e]52;c;%s\a' $(printf hola|base64)` y luego `pbpaste` devuelve `hola`.
- `printf '\e]8;;https://example.com\aenlace\e]8;;\a\n'`.

## Fase 2 → 0.1.15: modo copia con teclado
- Se entra con ⌘⇧Espacio, o con `v` estando en modo NORMAL. La barra de estado muestra «COPIA».
- Movimiento: h/j/k/l, w/b/e, 0/^/$, gg/G, Ctrl-u/Ctrl-d, sobre el scrollback.
- Selección: `v` (caracteres) y `V` (líneas). `y` copia y sale. `Esc` o `q` salen. `/` busca (opcional, reutilizando el buscador si existe).
- Verificación: tests de movimiento del cursor sobre una grilla simulada.

## Fase 3 → 0.1.16: terminal desplegable (estilo Quake)
- Atajo global configurable, desactivado por defecto; al activarlo se sugiere ⌥Espacio. Crate `global-hotkey` (multiplataforma; dependencia nueva).
- Al presionarlo, la ventana aparece arriba de la pantalla activa, ocupando todo el ancho y un 40 % del alto configurable; vuelve a presionarlo para ocultarla. Opción para ocultarla al perder el foco.
- Verificación: manual en macOS, con check de compilación para Windows.

## Fase 4 → 0.1.17: flujos guardados (snippets con parámetros)
- Guardados en `workflows.json` (nombre, comando con `{{param}}`, descripción).
- Aparecen en la paleta ⌘P. Al elegir uno se abre un formulario con un campo por parámetro y luego se **inserta** el comando en el prompt, sin ejecutarlo.
- Se pueden crear desde el menú de bloque con «Guardar como flujo».
- Página en Configuración para editarlos y borrarlos.

## Reglas
- Interfaz en español latinoamericano con tuteo.
- `cargo test` debe pasar, y también `cargo check` para Windows (ver skill promsole-release).
- Publicar con la skill `promsole-release` y verificar que el release no quede como borrador y que la descarga pública dé 200.
