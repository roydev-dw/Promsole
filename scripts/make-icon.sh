#!/bin/sh
# Genera los PNG de un iconset a partir del SVG del ícono y los empaqueta en
# assets/Void.icns. También genera assets/icon-256.png para el ícono de ventana
# (se incluye con include_bytes! en src/main.rs) y assets/icon.ico para Windows.
set -eu
cd "$(dirname "$0")/.."

SVG="assets/logo/void/icono-macos.svg"
# Versión simplificada (sin arco de lente, trazos más gruesos) para 16 y 32 px,
# donde el detalle del original se vuelve una mancha.
SVG_SMALL="assets/logo/void/icono-pequeno.svg"
ICONSET_DIR="$(mktemp -d)"
ICONSET="$ICONSET_DIR/Void.iconset"
trap 'rm -rf "$ICONSET_DIR"' EXIT
mkdir -p "$ICONSET"

for cmd in rsvg-convert iconutil sips python3; do
    if ! command -v "$cmd" >/dev/null 2>&1; then
        echo "Falta $cmd en el PATH" >&2
        exit 1
    fi
done

gen() {
    rsvg-convert -w "$2" -h "$2" -f png "${3:-$SVG}" -o "$ICONSET/$1"
}

gen icon_16x16.png 16 "$SVG_SMALL"
gen icon_16x16@2x.png 32 "$SVG_SMALL"
gen icon_32x32.png 32 "$SVG_SMALL"
gen icon_32x32@2x.png 64
gen icon_128x128.png 128
gen icon_128x128@2x.png 256
gen icon_256x256.png 256
gen icon_256x256@2x.png 512
gen icon_512x512.png 512
gen icon_512x512@2x.png 1024

echo "Canal alfa de los PNG (esperado: yes):"
for f in "$ICONSET"/*.png; do
    printf '%s ' "$(basename "$f")"
    sips -g hasAlpha "$f" | tail -n 1
done

iconutil -c icns "$ICONSET" -o assets/Void.icns

# El mismo dibujo a 256px, embebido en el binario para la ventana y el Dock.
rsvg-convert -w 256 -h 256 -f png "$SVG" -o assets/icon-256.png
sips -g hasAlpha assets/icon-256.png | tail -n 1

# Ícono de Windows: 16/24/32 con la versión simplificada, el resto con la completa.
# Pillow empaqueta cada tamaño tal cual (append_images) en vez de reescalar uno.
for s in 16 24 32; do rsvg-convert -w $s -h $s -f png "$SVG_SMALL" -o "$ICONSET_DIR/w$s.png"; done
for s in 48 64 128 256; do rsvg-convert -w $s -h $s -f png "$SVG" -o "$ICONSET_DIR/w$s.png"; done
python3 - "$ICONSET_DIR" <<'PY'
import sys
from PIL import Image
d = sys.argv[1]
imgs = [Image.open(f"{d}/w{s}.png") for s in (256, 128, 64, 48, 32, 24, 16)]
imgs[0].save("assets/icon.ico", format="ICO", append_images=imgs[1:],
             sizes=[i.size for i in imgs])
PY

echo "Listo: assets/Void.icns, assets/icon-256.png y assets/icon.ico"
