# Control remoto de Promsole para agentes de IA

Fecha: 2026-11-30

## Intención

El usuario trabaja dentro de Promsole con Claude Code abierto en una pestaña. Quiere poder
pedirle en lenguaje natural cosas como:

> "Hoy voy a trabajar en `~/Development/acme/workspace/nav.code-workspace`. Ábreme una
> terminal en la ruta de cada proyecto y levanta los servidores: el frontend con `npm run dev` y
> los mfe con `pnpm build:ce` y `pnpm preview:ce`."

y que **Promsole** abra las pestañas en esas carpetas y ejecute los comandos, cada uno en su
propia pestaña, como bloques normales que el usuario ve y puede usar después.

La IA (Claude Code) ya entiende el pedido y sabe leer el `.code-workspace`. Lo que falta es
que Promsole se pueda controlar desde afuera: hoy ningún proceso puede decirle "abre una
pestaña aquí y ejecuta esto".

## Objetivos

- Un comando `promsole ctl …` que, ejecutado desde una terminal de Promsole, controla la
  instancia de Promsole que está corriendo: crear pestañas, ejecutar comandos en ellas,
  listarlas, leer su salida y cerrarlas.
- Agrupar las pestañas creadas en un **workspace de Promsole** con nombre (por ejemplo
  "nav"), usando los workspaces que la app ya tiene.
- Una skill para Claude Code que le enseña a usar `promsole ctl` para este tipo de pedidos.
- Funciona en macOS y Windows (la app ya se distribuye en ambos).

## No objetivos

- Que Promsole llame a una API de IA o tenga su propio agente (fue la opción 2, descartada).
- Un servidor MCP (opción 3). Se puede agregar más adelante encima de este control.
- Que Promsole entienda archivos `.code-workspace`: los lee la IA.
- Dividir paneles, mover pestañas entre ventanas, cambiar temas o configuración por control.
- Controlar Promsole desde otra máquina.

## Anti-objetivos (sería un fracaso aunque funcione)

- Que cualquier proceso o usuario de la red pueda ejecutar comandos a través de Promsole.
- Que abrir pestañas por control saque al usuario de la pestaña donde está hablando con
  Claude Code.
- Que los comandos se ejecuten "a escondidas": todo lo que se ejecuta por control aparece
  como un bloque normal en una pestaña visible.

## Enfoques considerados

1. **Control remoto + skill para Claude Code** *(elegido por el usuario)*. Promsole escucha
   en una conexión local privada y el binario `promsole` gana el subcomando `ctl`. La IA que
   el usuario ya usa lo invoca desde su herramienta de shell. No necesita API key ni costo
   extra y sirve con cualquier agente o script.
2. **Agente dentro de Promsole**: lenguaje natural en la línea de comandos y llamadas
   directas a la API de Claude. Exige API key, un cliente HTTP nuevo y un ciclo de agente
   propio; repite lo que Claude Code ya hace.
3. **Servidor MCP en Promsole**: herramientas nativas para Claude Code. Es más fontanería;
   queda como posible capa sobre el enfoque 1.

## Diseño

### Transporte (decisión del implementador, Claude)

- Al arrancar, la app abre un `TcpListener` en `127.0.0.1` con puerto 0 (el sistema elige
  uno libre) y genera un token aleatorio de 32 bytes en hex. La aleatoriedad sale de
  `/dev/urandom` en Unix y de `std::collections::hash_map::RandomState` + tiempo + pid en
  Windows (sin crates nuevos).
- Escribe `{"port": N, "token": "…", "pid": P}` en `data_dir()/control-<pid>.json` con
  permisos `0600` en Unix. Lo borra al cerrar la app (si queda uno viejo, el cliente lo
  detecta porque la conexión falla). Un archivo por instancia: así Claude Code en una
  pestaña controla siempre la ventana donde está corriendo, aunque haya otra instancia
  abierta, y cerrar una no deja sin control a la otra (*decisión de Claude*).
- Por qué TCP y no socket Unix: `std` no ofrece sockets Unix en Windows y no queremos
  dependencias nuevas. El token impide que otro proceso que no pueda leer el archivo envíe
  órdenes; solo escucha en loopback.
- Protocolo: una línea JSON por petición y una línea JSON por respuesta, y se cierra la
  conexión. Toda petición lleva `"token"`. Token inválido → respuesta de error y cierre.
- Un hilo acepta conexiones, parsea la petición y la manda por un `mpsc` al hilo de la UI
  junto con un canal de respuesta; luego llama `ctx.request_repaint()`. La app procesa las
  peticiones pendientes en `logic()` (donde ya corre `pump_all`) y responde por el canal.
  El hilo de la conexión espera la respuesta con un tiempo límite (5 s, o 120 s si el
  pedido necesita confirmación; ver "Confirmación en Promsole").
- Además se escribe `data_dir()/control.json` con el mismo contenido, apuntando a la última
  instancia abierta; solo lo usa un cliente que corre fuera de Promsole (sin
  `PROMSOLE_CONTROL`). Al cerrar, una instancia borra `control.json` solo si apunta a ella.

### Cómo encuentra el cliente a la app

- Cada shell que lanza Promsole recibe dos variables de entorno en `Shell::spawn`:
  - `PROMSOLE_CLI`: ruta absoluta del ejecutable actual (`std::env::current_exe()`).
  - `PROMSOLE_CONTROL`: ruta de `control-<pid>.json` de esta instancia.
- Claude Code, al correr dentro de una pestaña de Promsole, hereda ambas, y su herramienta
  de shell también. La skill usa `"$PROMSOLE_CLI" ctl …` en vez de `promsole ctl …`, porque
  dentro del `.app` el binario no está en el `PATH` y un `promsole` instalado por npm podría
  ser el lanzador de JS en vez del binario real.
- Sin `PROMSOLE_CONTROL`, el cliente usa `data_dir()/control.json`.
- Las pestañas restauradas al reabrir la app también reciben las variables (todas pasan por
  `Shell::spawn`).

### Modo cliente del binario

- En `main()`, si `args[1] == "ctl"`, se ejecuta el cliente y se sale con su código **sin
  abrir ventana** (antes de `eframe::run_native`). En Windows el binario de release usa
  `windows_subsystem = "windows"`, así que la salida por consola no se vería: el cliente
  debe llamar `AttachConsole(ATTACH_PARENT_PROCESS)` (`u32::MAX`) declarándola a mano con
  `extern "system"` contra `kernel32` (sin crates nuevos) antes de escribir. El uso
  principal es macOS; en Windows basta con que compile y funcione en lo básico.
- Salida: JSON en una línea en stdout (fácil de leer para la IA). Errores: mensaje en stderr
  y código de salida distinto de 0.

### Comandos

| Comando | Qué hace | Respuesta |
|---|---|---|
| `ctl tab --cwd <dir> [--run <cmd>] [--title <nombre>] [--workspace <nombre>] [--focus]` | Crea una pestaña en `<dir>` (debe existir; si no, error). Si hay `--run`, ejecuta el comando ahí. | `{"ok":true,"tab":<id>}` |
| `ctl run --tab <id> <cmd…>` | Ejecuta un comando en el panel enfocado de esa pestaña. Si ya hay un comando corriendo, error (no se escribe encima de un servidor activo). | `{"ok":true}` |
| `ctl list` | Lista las pestañas. | `{"ok":true,"tabs":[{"id","title","cwd","workspace","running","last_exit"}]}` |
| `ctl read --tab <id> [--lines N]` | Comando actual o último del panel enfocado, si sigue corriendo o su código de salida, y las últimas `N` líneas de su salida (por defecto 40, máximo 500). | `{"ok":true,"command","running","exit","output"}` |
| `ctl close --tab <id>` | Cierra la pestaña (mata su shell, igual que cerrarla con el mouse). | `{"ok":true}` |
| `ctl install-skill` | Copia la skill a `~/.claude/skills/promsole/SKILL.md` (no necesita la app abierta). | texto con la ruta |

Detalles:

- **IDs de pestaña**: se usa `Tab.id` (u64 de la sesión actual). No sobreviven al reabrir la
  app; `ctl list` es la forma de volver a encontrarlas.
- **Foco**: por defecto `ctl tab` **no** cambia la pestaña activa, para que el usuario siga en
  la de Claude Code. Hay que ajustar `new_tab_in` (hoy siempre activa la pestaña nueva y pone
  `focus_input`) con un parámetro o una variante. Con `--focus`, sí se activa.
- **Título**: `--title` llena `Tab.custom_title`. Sin título, se usa el nombre por defecto
  que la app ya calcula.
- **Workspaces por nombre**: los workspaces existen solo con 2 o más pestañas. Regla:
  - Si existe un workspace con ese nombre, la pestaña se agrega a él.
  - Si no existe, la app recuerda `nombre → id de la pestaña` en un mapa pendiente.
  - Cuando llega una segunda pestaña con el mismo nombre, se crea el workspace con ambas y
    ese nombre (usando `crate::workspaces::group` y luego asignando `name`).
  - El mapa pendiente se descarta si esa primera pestaña se cierra.
  - El workspace nuevo no se activa salvo con `--focus`.
- **Ejecutar**: se usa `Pane::run`, que ya encola el comando hasta que el shell está listo.
  El comando queda en el historial como cualquier otro (`record_history`).
- **Comandos con `&&`**: el cliente pasa el texto tal cual al shell del panel; la IA puede
  mandar `pnpm build:ce && pnpm preview:ce` en un solo `--run`.
- Después de cada cambio se marca `dirty` para que la sesión se guarde como siempre.

### Skill para Claude Code

- Vive en el repo en `skills/promsole/SKILL.md`, embebida en el binario con
  `include_str!` para `ctl install-skill`.
- Contenido: cuándo usarla (el usuario pide abrir terminales, levantar servidores, preparar
  un workspace de VS Code o de carpetas en Promsole), cómo comprobar que está dentro de
  Promsole (`$PROMSOLE_CLI` definido), los comandos con ejemplos, y una receta:
  1. Leer el `.code-workspace` y resolver cada `folders[].path` relativo a la carpeta del
     archivo.
  2. `ctl list` para ver qué pestañas ya existen. Al reabrir Promsole al día siguiente, el
     workspace "nav" y sus pestañas vuelven, pero sus servidores no (solo `claude` se
     relanza solo). Por eso, por cada carpeta (*decisión de Claude*):
     - si ya hay una pestaña en ese workspace con ese `cwd` y sin comando corriendo, usar
       `ctl run --tab <id> "<comando>"` en ella;
     - si ya hay una con el comando corriendo, dejarla y avisarlo;
     - si no hay ninguna, `ctl tab --cwd … --title <nombre de la carpeta> --workspace
       <nombre del archivo sin extensión> --run "<comando>"`.
  3. Una pestaña por carpeta: si el usuario pide varios comandos para una carpeta (como
     `pnpm build:ce` y `pnpm preview:ce`), van encadenados con `&&` en un solo comando, en
     el orden pedido.
  4. Esperar unos segundos y usar `ctl read` para confirmar que cada servidor arrancó o
     informar el error.
- Si el usuario no dio un comando para una carpeta, la skill indica abrir la pestaña sin
  `--run` y no inventar uno.

### Seguridad

- Solo loopback y token en un archivo legible solo por el usuario.
- **Promsole pide confirmación propia** (*decisión del usuario*). Se eligió frente a confiar
  solo en el permiso de Claude Code porque, si el usuario aprueba `ctl` de forma permanente
  en Claude Code, `ctl tab --run "<lo que sea>"` cabría en esa regla y se ejecutaría
  cualquier cosa sin preguntar.
- Todo lo ejecutado aparece como bloque visible.

### Confirmación en Promsole

- **Qué pide confirmación**: todo `ctl tab` (con o sin `--run`), `ctl run`, y `ctl close`
  cuando la pestaña tiene un comando corriendo (cerrar mata ese proceso). `ctl tab` sin
  `--run` también la pide porque abrir una terminal ejecuta el rc del shell y `git status`/
  `git diff` en esa carpeta, que pueden correr código del repositorio (p. ej.
  `core.fsmonitor`); el cuadro dice "Abrir una pestaña" y no muestra bloque de comando. No
  la piden `ctl list`, `ctl read` ni `ctl close` de una pestaña sin nada corriendo
  (*decisión revisada en la revisión final*).
- **Cuadro**: un `Overlay` nuevo, con el estilo flotante de los selectores tipo Telescope.
  Tiene prioridad sobre cualquier otro overlay abierto y muestra:
  - qué se va a hacer: "Ejecutar `npm run dev`" o "Cerrar la pestaña (está corriendo
    `pnpm preview:ce`)";
  - dónde: la carpeta (y la pestaña o el workspace si ya existen);
  - el texto completo del comando, en monoespaciada, sin recortar (puede tener `&&`);
  - botones **Permitir** (Enter) y **Rechazar** (Esc).
- **Varios pedidos seguidos** (el caso de `nav`: 3 pestañas casi a la vez): se encolan. El
  cuadro muestra "1 de 3" y un tercer botón **Permitir los 3**, que aprueba solo los que
  están en la cola en ese momento (*decisión de Claude*: evita tres clics sin abrir una
  puerta permanente). No existe "permitir siempre".
- **Rechazar**: la petición no tiene ningún efecto (si era `ctl tab --run`, no se crea la
  pestaña). El cliente recibe `{"ok":false,"error":"rechazado"}` y sale con código 2.
- **Espera**: el cliente espera la decisión hasta 120 s. Si se agota, el pedido sale de la
  cola, el cliente recibe `{"ok":false,"error":"sin respuesta"}` y sale con código 3. Los
  pedidos que no necesitan confirmación mantienen el límite de 5 s.
- **Atención**: al llegar un pedido se llama `ctx.request_repaint()` y, si la ventana no
  tiene el foco, `ViewportCommand::RequestUserAttention` (rebote del ícono en el Dock).
- **Origen**: el cuadro indica que el pedido viene "por control remoto" (no hay forma fiable
  de saber qué programa lo hizo; no se inventa "Claude").
- La skill indica a Claude que avise al usuario que debe aprobar en Promsole y que, ante
  "rechazado", no reintente y pregunte qué hacer.

## Qué se toca

- `src/main.rs`: rama `ctl` antes de abrir la ventana; `mod control;`.
- `src/control.rs` (nuevo): servidor (hilo, token, `control.json`), tipos de petición y
  respuesta, cliente (`ctl`), parseo de argumentos.
- `src/app.rs`: recibir el canal en `App::new`, procesar peticiones en `logic()`, variante de
  `new_tab_in` sin activar, mapa de workspaces pendientes, borrar `control.json` al salir.
- `src/shell.rs`: `PROMSOLE_CLI` y `PROMSOLE_CONTROL` en `Shell::spawn`.
- `src/overlays.rs` (y `Overlay` en `src/app.rs`): cuadro de confirmación con cola.
- `skills/promsole/SKILL.md` (nuevo).
- `README.md`: sección corta "Controlar Promsole desde Claude Code".

## Pruebas

- Unitarias: parseo de argumentos de `ctl`, (de)serialización del protocolo, validación del
  token, regla de workspaces pendientes (lógica pura en `workspaces.rs` o `control.rs`).
- Unitarias: qué pedidos requieren confirmación, cola ("1 de N", "Permitir los N" aprueba
  solo los encolados en ese momento), expiración a los 120 s.
- Manual: con la app abierta, `"$PROMSOLE_CLI" ctl tab --cwd ~ --run "ls" --workspace prueba`
  dos veces → aparece el cuadro de confirmación; al permitir, dos pestañas en el workspace
  "prueba", sin cambiar la pestaña activa; `ctl read` devuelve la salida de `ls`; rechazar
  no crea la pestaña y el cliente sale con código 2; `ctl close` cierra.
- Prueba de punta a punta: pedirle a Claude Code, dentro de Promsole, el escenario de
  `nav.code-workspace`.

## Queda a criterio del implementador

- Nombres internos, estructura de `control.rs` y formato exacto de errores.
- Cómo se calcula el título por defecto y el valor de `title` en `ctl list`.
- Si `ctl read` usa el bloque en curso o el último terminado cuando no hay ninguno corriendo
  (lo razonable: el en curso si existe, si no el último).
