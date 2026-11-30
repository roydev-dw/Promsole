# Plan: funciones de la interfaz de Promsole

Plan histórico de la interfaz de Promsole. Las funciones de esta lista ya están implementadas.

## Funciones

- Barra superior con semáforos, iconos de cuadrícula y llave, buscador central, botón `+` y avatar.
- Barra lateral de pestañas vertical con buscador, filas con icono, nombre, ruta, rama,
  diferencias (`+195 -8`) y contador; la fila activa se resalta.
- Fila de chips sobre el editor: versión de Node, carpeta, rama, hora y cambios.
- Selectores de versiones de nvm, directorios y ramas, con búsqueda y navegación con ↑/↓.
- Configuración como pestaña, con navegación lateral y páginas.
- Interfaz en español latinoamericano.

## Fases (historial)

1. Traducción de las cadenas visibles al español latinoamericano.
2. Barra de título y barra lateral de pestañas verticales.
3. Chips de contexto y selectores.
4. Configuración como pestaña.

## Verificación

- `cargo build --release` sin errores y `cargo test --release` correcto.
- Capturas con `TS_DATA_DIR=<tmp> cargo run --release -- --screenshot <png> --run "ls"`.
