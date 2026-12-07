# Estilo «Estructurado» para los bloques (reemplaza el estilo Neovim)

Referencia: captura del usuario (haddacloud-mfe create sms). NO se toca mfe-cli; todo es visual en Promsole.

## Decisiones del usuario
- 1A: bloques con estilo de la imagen.
- 2B: reemplaza el estilo actual (sin opción).
- Salida: A, detección heurística de patrones → tarjetas/lista/banner, con botón para ver el texto original.

## Fases
### F1 – Tarjeta y cabecera (src/pane_ui.rs `draw_block`, src/theme.rs)
- Cada bloque = tarjeta redondeada (radio 10, borde 1px `th.border()`, fondo `th.surface()`), margen 8px laterales, 8px entre tarjetas, padding 14px.
- Cabecera fila 1: `~/ruta` color ámbar (`th.warning()` = ansi[3]) + ` · rama` en `th.muted()`; a la derecha estado:
  - en curso: punto ● ámbar pulsante + `en curso · 33.7s` (muted).
  - éxito: `✓` verde + duración faint; fallo: `✗ salida N · dur` en error.
- Fila 2: `> comando` (`>` en faint, comando en foreground).
- Separador punteado/sutil entre cabecera y salida.
- Bloques terminados con éxito y salida vacía → fila compacta colapsada: `✓ comando ……… 7ms` (sin tarjeta grande, misma tarjeta de alto mínimo o fila con borde).
- Fallido: borde de la tarjeta en `th.error()` mezclado; seleccionado: borde `th.accent`; hover: fondo levemente más claro.
- Se conservan: menú contextual, selección, enlaces ⌘+clic, box chars, "… N líneas anteriores".

### F2 – Parser heurístico (nuevo src/structured.rs, puro, con tests)
Entrada: líneas de texto plano. Salida: `Vec<Segment>`:
- `Section(String)` – encabezado: línea corta en MAYÚSCULAS o terminada en `:` sola.
- `KeyValues(Vec<(String,String)>)` – ≥2 líneas seguidas `clave: valor`/`clave → valor`/`clave = valor` (clave con letra, ≤40 chars, sin `/` ni `://`; valor ≤60).
- `Items(Vec<Item{status: Ok|Fail|Progress, text, range}>)` – líneas que empiezan con ✓✔√✅ / ✗✘✖❌ / spinners ⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏◐◓◑◒.
- `Warning{title, detail: Vec<String>}` – línea que empieza con ⚠ ▲ `warning`/`warn`/`WARN`/`aviso` (+ líneas indentadas siguientes).
- `Text(Range<usize>)` – resto (se pinta con colores ANSI originales).
- `is_structured(&segments)` = hay al menos un segmento no-Text.

### F3 – Render estructurado (src/pane_ui.rs)
- Si `is_structured`, dibujar segmentos: grilla de tarjetas para KeyValues (etiqueta muted pequeña, valor foreground), lista con iconos, banner ámbar (fondo mix bg/ámbar 0.12, borde ámbar 0.35, ▲), Text con galley ANSI de su rango de líneas.
- Spinner animado para Progress mientras el bloque está en curso.
- Botón «Texto original» / «Vista estructurada» en la cabecera (campo `raw_view` en Block, no persistido).

## Verificación
- `cargo build` y `cargo test` verdes.
- `scripts/demo-estructurado.sh` imprime salida tipo mfe (cd previos, pares clave:valor, ✓, ◐, ⚠).
- Captura: `TS_DATA_DIR=$(mktemp -d) cargo run -- --run "cd ~" --run "bash scripts/demo-estructurado.sh" --screenshot /tmp/x.png` → revisión con vision_analyze por el agente principal.
- Repetir con un tema claro.
