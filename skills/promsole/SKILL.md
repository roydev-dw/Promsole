---
name: promsole
description: Abre pestañas y terminales en Promsole, levanta servidores o comandos de larga duración y prepara un workspace (de VS Code, `.code-workspace`, o de varias carpetas) dentro de Promsole. Úsala cuando el usuario pida abrir terminales o pestañas, levantar servidores o dejar listo un workspace en Promsole.
---

# Controlar Promsole

Promsole es la terminal del usuario. Con `promsole ctl` puedes abrir pestañas, ejecutar comandos en ellas y leer su salida, sin que el usuario salga de su pestaña.

## Antes de empezar

1. Comprueba que estás dentro de Promsole: `echo "$PROMSOLE_CLI"` debe imprimir una ruta. Si está vacía, no estás en una pestaña de Promsole: dilo y pregunta al usuario cómo seguir.
2. Usa siempre `"$PROMSOLE_CLI" ctl …` (con comillas, la ruta puede tener espacios), nunca `promsole` a secas.
3. Cada comando imprime una línea JSON. Códigos de salida: 0 ok, 1 error, 2 `rechazado`, 3 `sin respuesta`.

## Comandos

- Abrir pestaña (`--run` opcional y no vacío; no cambia la pestaña activa salvo con `--focus`). Responde `{"ok":true,"tab":N}` con el id de la pestaña nueva:
  `"$PROMSOLE_CLI" ctl tab --cwd "/ruta/frontend" --title frontend --workspace nav --run "npm run dev"`
- Ejecutar en una pestaña existente (falla si ya hay un comando corriendo o si la pestaña no tiene un shell activo):
  `"$PROMSOLE_CLI" ctl run --tab 3 "npm run dev"`
- Listar pestañas: `{"ok":true,"tabs":[…]}`, cada una con `id`, `title`, `cwd` (ruta canónica), `workspace` (nombre o `null`), `running` (el comando que está corriendo, o `null` si no hay ninguno) y `last_exit` (código de salida del último comando terminado, o `null`):
  `"$PROMSOLE_CLI" ctl list`
- Leer la salida del último comando (40 líneas por defecto, máximo 500). Responde `command` (el comando, o `null` si la pestaña no ejecutó nada), `running` (`true` si sigue corriendo), `exit` (código de salida, `null` mientras corre) y `output` (las últimas líneas):
  `"$PROMSOLE_CLI" ctl read --tab 3 --lines 60`
- Cerrar una pestaña:
  `"$PROMSOLE_CLI" ctl close --tab 3`
- Instalar esta skill (lo hace el usuario): `"$PROMSOLE_CLI" ctl install-skill`

`--cwd` acepta `~` y rutas relativas; el cliente las convierte en absolutas y Promsole guarda la ruta canónica (sin `..` ni enlaces simbólicos), la misma que después muestra `ctl list`. Para comparar con `ctl list`, compara rutas canónicas (por ejemplo con `realpath`). Los comandos no pueden tener caracteres de control (salvo saltos de línea y tabs) ni invisibles (de ancho cero, de dirección del texto o blancos especiales como el espacio de no separación; usa solo espacios comunes). `--title` y `--workspace` tampoco pueden tenerlos (ni saltos de línea ni tabs) y tienen como máximo 80 caracteres.

## Aprobación del usuario

Piden confirmación en un cuadro dentro de Promsole: **todo `ctl tab`** (con o sin `--run`: abrir una terminal ya ejecuta el rc del shell y `git` en esa carpeta), **`ctl run`** y **`ctl close` de una pestaña con un comando corriendo**. `ctl list`, `ctl read` y `ctl close` de una pestaña sin nada corriendo no la piden. **Avisa al usuario antes** de lanzar los que la piden: "Te va a aparecer un cuadro en Promsole, apruébalo". Si abres varias pestañas seguidas, se encolan ("1 de 3") y el usuario puede aprobarlas juntas. El pedido espera hasta 120 s.

- Si la respuesta es `rechazado` (código 2): **no reintentes**. Pregunta al usuario qué quiere hacer.
- Si es `sin respuesta` (código 3): el usuario no aprobó a tiempo; pregunta si reintentas.
- No pidas al usuario que apruebe `ctl` de forma permanente en Claude Code.

## Receta: preparar un workspace

1. Si te dan un `.code-workspace`, léelo y resuelve cada `folders[].path` relativo a la carpeta del archivo. El nombre del workspace es el del archivo sin extensión (`nav.code-workspace` -> `nav`).
2. Ejecuta `ctl list` para ver qué pestañas existen. Al reabrir Promsole, las pestañas y workspaces vuelven pero sus servidores no. Por cada carpeta:
   - si ya hay una pestaña en ese workspace con ese `cwd` y sin comando corriendo, usa `ctl run --tab <id> "<comando>"`;
   - si ya tiene el comando corriendo, déjala y avísalo al usuario;
   - si no hay ninguna, `ctl tab --cwd … --title <nombre de la carpeta> --workspace <nombre del workspace> --run "<comando>"`.
3. Una pestaña por carpeta. Si el usuario pide varios comandos para una carpeta (por ejemplo `pnpm build:ce` y `pnpm preview:ce`), encadénalos con `&&` en un solo comando, en el orden pedido.
4. Espera unos segundos y usa `ctl read --tab <id>` en cada pestaña para confirmar que el servidor arrancó o informar el error.

## Reglas

- No inventes comandos que el usuario no dio. Si no te indicó un comando para una carpeta, abre la pestaña sin `--run`.
- Si el cliente no se conecta ("Promsole no está abierto", o un error de conexión local), primero comprueba que `$PROMSOLE_CLI` y `$PROMSOLE_CONTROL` tienen valor (`echo "$PROMSOLE_CLI $PROMSOLE_CONTROL"`): si están vacías, no estás corriendo dentro de una pestaña de Promsole; dilo al usuario. Si tienen valor, puede ser el sandbox de Claude Code bloqueando las conexiones locales: dilo al usuario y pídele permiso para ejecutar `ctl` fuera del sandbox; no intentes otros caminos.
