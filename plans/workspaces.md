# Plan: Workspaces (grupos de pestañas) en Promsole

Pedido: arrastrar una pestaña sobre otra crea un workspace; al seleccionar el workspace, el área principal muestra arriba una fila de pestañas con las pestañas del workspace.

## Modelo
- `Workspace { id: u64, name: String, color: Option<usize>, tabs: Vec<u64> /* Tab.id en orden */, active: usize /* índice dentro de tabs */ }` en src/model.rs; `App.workspaces: Vec<Workspace>`.
- Una pestaña pertenece a lo sumo a un workspace. Las pestañas sueltas siguen como hoy.
- La lista lateral muestra "items": pestaña suelta o workspace, en el orden de `app.tabs` (un workspace aparece en la posición de su primera pestaña).
- Persistencia: `SavedSession.workspaces: Vec<SavedWorkspace { name, color, tab_indices: Vec<usize>, active }>` con `#[serde(default)]`.

## Interacción
- Arrastrar pestaña A y soltarla SOBRE el centro de la tarjeta B (zona media 50 % de alto) → crea workspace "Espacio N" con [B, A] (o agrega A al workspace de B). Soltar en el borde superior/inferior (25 %) → reordenar como hoy (línea indicadora). Mientras se arrastra sobre el centro, la tarjeta destino se resalta con borde accent.
- Tarjeta de workspace en la barra lateral: icono de capas, nombre, "N pestañas", rama/ruta de la pestaña activa; clic = activarlo (muestra su pestaña activa). Doble clic = renombrar. Menú contextual: Renombrar, Color, Desagrupar (las pestañas vuelven a quedar sueltas), Cerrar workspace (cierra sus pestañas, con confirmación si hay comandos corriendo… o sin confirmación si no hay mecanismo).
- Fila de pestañas arriba del área principal (sólo cuando la pestaña activa pertenece a un workspace): pestañas horizontales estilo tabline de Neovim/bufferline (fuente mono, la activa con fondo y subrayado accent, × en hover, botón + que crea una pestaña nueva dentro del workspace). Clic cambia de pestaña. Arrastrar una pestaña de la fila FUERA (hacia la barra lateral) la saca del workspace (opcional; si no, menú contextual "Sacar del workspace").
- Cerrar la última pestaña de un workspace lo elimina. Workspace con 1 pestaña: se disuelve automáticamente.
- ⌘1…⌘9 se aplican a los items de la barra lateral.

## Verificación
build sin warnings, tests (lógica pura de agrupar/desagrupar/mover/cerrar/persistir), captura con flag de depuración para crear un workspace al inicio.
