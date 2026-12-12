# Product

<!-- impeccable:product-schema 1 -->

## Platform

desktop (macOS y Windows; app nativa en Rust + egui, no web)

## Users

Desarrolladores que usan la terminal todos los días para levantar proyectos y ejecutar comandos: varios proyectos abiertos a la vez, git, Node y agentes de código como Claude Code. No es para quien quiere hacer todo desde la consola al estilo Neovim. La interfaz está en español.

## Product Purpose

Una terminal inspirada en Warp y otras terminales, adaptada al trabajo diario: mantiene el historial, recupera las pestañas después de cerrar y agrupa pestañas en workspaces. Cubre lo que faltaba en Warp o era difícil de usar. Cada comando es un bloque con su carpeta, rama, hora, duración y código de salida. El éxito es que el usuario tenga lo que necesita en el día a día sin configurar nada.

## Positioning

Simple y sin grandes configuraciones, pero con lo que se usa a diario: historial persistente, pestañas que vuelven al reabrir y workspaces con pestañas adentro. Además es local y privada (no envía datos a ningún servidor), está en español y se integra con Claude Code, con aprobación del usuario en cada acción.

## Operating Context

Sesiones largas frente a la terminal, a menudo de noche. Varios proyectos abiertos en paralelo, programas de pantalla completa (vim, htop, Claude Code), notificaciones cuando termina un comando largo. Se instala con Homebrew, Scoop, winget o npm.

## Capabilities and Constraints

- Bloques de comandos, paneles divididos, pestañas con nombre y color, workspaces, paleta de comandos, búsqueda, sugerencias del historial.
- 48+ temas con adaptación de los colores de los programas y contraste mínimo configurable.
- Control por CLI (`void-rift ctl`) y skill para Claude Code.
- Restricción: interfaz de terminal, densa; el contenido (la salida de los comandos) manda sobre la interfaz.
- Desde la 0.2.0 la app se llama **Void** y sus identificadores técnicos (paquetes, binario, carpeta de datos, bundle id) son `void-rift`; los datos de Promsole se migran solos al primer arranque.

## Brand Commitments

- Nombre: **Void**. Inspirado en la subclase de Vacío del Hechicero (Caminante del Vacío) de Destiny 2.
- El juego es inspiración, no material: no usar logos, emblemas ni arte oficial de Bungie.
- Voz: directa, en español, sin exclamaciones ni marketing.

## Evidence on Hand

- README con funciones e instalación.
- Capturas y releases en `roydev-dw/void-rift-releases`.
- No hay testimonios, métricas de uso ni benchmarks: no inventarlos.

## Product Principles

1. Simple por defecto: funciona bien sin configurar nada.
2. El contenido manda: la interfaz se queda en silencio y solo resalta dónde está la atención.
3. No se pierde nada: historial, pestañas y workspaces sobreviven al cierre.
4. Local y privado por defecto.
5. Sin sorpresas: las acciones de agentes se aprueban de forma explícita.

## Accessibility & Inclusion

Contraste WCAG AA (4.5:1) para el texto sobre el fondo en el tema por defecto; contraste mínimo configurable para la salida de los programas.
