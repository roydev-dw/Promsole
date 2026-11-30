# Plan: Promsole con estilo visual Neovim (LazyVim/NvChad)

Decisiones del usuario:
1. Estilo LazyVim/NvChad: UI en fuente monoespaciada, bordes finos, esquinas rectas (o redondeadas sólo en flotantes), barra de estado tipo lualine, popups flotantes tipo Telescope.
2. Pestañas a la izquierda como árbol tipo neo-tree (lista monoespaciada con iconos, sin tarjetas).
3. Chips de abajo → barra de estado tipo lualine (segmentos de color con separadores).
4. Instalar todo junto al final (incluye lo pendiente: temas aplicados al contenido, commits fdcff66..ad05d6d).

Se mantiene toda la funcionalidad actual (pestañas, paneles, selectores, configuración, historial, temas).

## Fases
- **F1 Base** (secuencial): fuente monoespaciada para la UI (JetBrains Mono, OFL), primitivas de estilo en `src/widgets.rs` (ventana flotante con borde y título incrustado, segmento de statusline, separador), colores de statusline en `src/theme.rs`. Commit.
- **F2 en paralelo** (archivos disjuntos, sólo llaman primitivas de F1):
  - A `src/sidebar.rs` + `src/titlebar.rs`: árbol neo-tree + barra superior plana tipo winbar/tabline.
  - B `src/pane_ui.rs`: lualine (reemplaza chips), separadores `│` entre paneles, bloques planos, input tipo cmdline.
  - C `src/context.rs` + `src/overlays.rs`: Telescope (prompt + resultados con títulos en el borde) para directorios, ramas, node, paleta, historial, temas, renombrar.
  - D `src/settings_page.rs`: estilo lazy.nvim / NvChad.
- **F3** revisión visual con capturas de todas las vistas, ajustes, instalar.

## Verificación por fase
`cargo build --release`, `cargo test --release`, capturas con `--screenshot`, `--open-picker`, `--open-settings`, revisión visual por el planificador.
