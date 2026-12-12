---
name: Void
description: Terminal de bloques inspirada en el Vacío del Caminante del Vacío
colors:
  abismo: "#07040C"
  luz-residual: "#E4DEF2"
  nova: "#9D7BFF"
  umbral: "#140F22"
  umbral-alto: "#17112A"
  borde: "#1E1630"
  ceniza: "#887CA7"
  volatil: "#FF6B8E"
  devorar: "#7EDDB4"
  ambar: "#F0C987"
  eco: "#86D4EE"
typography:
  terminal:
    fontFamily: "JetBrains Mono"
    fontSize: "13px"
    fontWeight: 400
  interfaz:
    fontFamily: "JetBrains Mono"
    fontSize: "13px"
    fontWeight: 400
rounded:
  widget: "2px"
  ventana: "4px"
  popup: "6px"
components:
  pill-modo:
    backgroundColor: "{colors.nova}"
    textColor: "{colors.abismo}"
  pestana-activa:
    backgroundColor: "{colors.umbral-alto}"
    textColor: "{colors.luz-residual}"
  pestana-inactiva:
    backgroundColor: "{colors.umbral}"
    textColor: "{colors.ceniza}"
---

# Design System: Void

## Overview

**Creative North Star: "El Vacío consume, la Nova señala"**

El Caminante del Vacío no pelea con luz sino con su ausencia: el Vacío consume y lo que queda en pantalla es lo esencial. Void aplica esa lógica a la terminal. La interfaz se hunde en una oscuridad con matiz violeta, como el espacio entre estrellas, y una sola energía (la Nova, por la súper del Caminante) marca dónde está la atención. Si todo brillara, nada destacaría.

La inspiración es la subclase de Vacío de Destiny 2, nunca su material: no se usan emblemas, logos ni arte oficial de Bungie.

**Key Characteristics:**
- Fondo casi negro con tinte violeta, nunca negro puro.
- Una sola energía de acento (Nova) para cursor, prompt, selección y foco.
- Interfaz silenciosa: paneles y bordes salen del fondo y el texto, no de colores propios.
- Colores de estado con nombre del juego: Volátil para errores, Devorar para éxito, Eco para el cian.
- Ícono: una singularidad, un agujero negro con su disco de luz inclinado.

## Colors

Un vacío profundo con una sola chispa violeta; los estados se suavizan para convivir con él.

### Primary
- **Nova** (#9D7BFF): por la Bomba Nova. Cursor, prompt `❯`, pestaña activa, selección, pill de modo y enlaces. Contraste 6.4:1 sobre Abismo.

### Neutral
- **Abismo** (#07040C): fondo de la terminal. Casi negro, tono violeta 262°.
- **Umbral** (#140F22) y **Umbral alto** (#17112A): paneles, barra de pestañas y menús. En Voidwalker se derivan mezclando el fondo con la Nova (`surface()`, `surface2()` y `ACCENT_CHROME` en `src/theme.rs`), así la interfaz comparte el matiz del vacío.
- **Borde** (#1E1630): líneas finas entre paneles.
- **Luz residual** (#E4DEF2): texto principal, un blanco con leve matiz lila. 15.5:1.
- **Ceniza** (#887CA7): texto secundario, con un 25 % de Nova para conservar el matiz lila. 5.3:1.

### Estados y ANSI
- **Volátil** (#FF6B8E): errores. En el juego, el Vacío volátil explota.
- **Devorar** (#7EDDB4): éxito. Devorar cura al vencer a un enemigo.
- **Ámbar** (#F0C987): avisos y procesos en curso.
- **Eco** (#86D4EE): cian, por los Fragmentos "Eco de…".
- Paleta ANSI completa en el tema `Voidwalker` de `src/theme.rs`.

### Named Rules
**The One Nova Rule.** El violeta Nova aparece solo donde está la atención del usuario. Prueba: si en una captura hay más de tres zonas violetas que no son cursor, selección o foco, sobra acento.

**The No Pure Black Rule.** El fondo nunca es `#000000`; el vacío tiene matiz.

## Typography

**Fuente:** JetBrains Mono para la terminal y la interfaz (13 px por defecto, ajustable de 5 a 25). Inter queda como respaldo proporcional.

### Hierarchy
- **Terminal** (400, 13 px): salida de comandos y línea de entrada.
- **Interfaz** (400, 13 px): pestañas, barra de estado y menús; la jerarquía sale del color (Luz residual frente a Ceniza), no del peso.

## Elevation & Depth

Plano con capas tonales: los paneles se separan del fondo por un paso de luminosidad (Abismo → Umbral → Umbral alto) y una línea de Borde. Sombras mínimas solo en ventanas flotantes y popups.

## Shapes

Esquinas casi rectas, estilo Neovim: widgets 2 px, ventanas 4 px, popups 6 px.

## Components

- **Pestañas:** la activa sube a Umbral alto con texto Luz residual; las inactivas quedan en Ceniza.
- **Barra de estado:** pills con el mismo radio; el pill de modo usa Nova con texto Abismo.
- **Bloques de comando:** fondo seleccionado con 12 % de Nova sobre Abismo; los bloques con error, con 10 % de Volátil.

## Do's and Don'ts

### Do:
- **Do** derivar superficies y bordes del tema (en Voidwalker, del fondo hacia la Nova), como hace `Theme::surface()`.
- **Do** reservar Nova para cursor, prompt, selección, foco y modo. La hora de la barra de estado va en texto neutro.
- **Do** mantener el texto principal y secundario en contraste AA (4.5:1) sobre Abismo.

### Don't:
- **Don't** usar degradados violeta, brillos ni sombras de color en la interfaz.
- **Don't** usar negro puro como fondo.
- **Don't** copiar emblemas, íconos o arte oficial de Destiny 2.
