#!/bin/sh
# Genera los PNG de un iconset a partir del SVG del ícono y los empaqueta en
# assets/Promsole.icns. También genera assets/icon-256.png para el ícono de
# ventana (se incluye con include_bytes! en src/main.rs).
set -eu
cd "$(dirname "$0")/.."

SVG="assets/logo/final/9-escalones/icono-macos.svg"
ICONSET_DIR="$(mktemp -d)"
ICONSET="$ICONSET_DIR/Promsole.iconset"
trap 'rm -rf "$ICONSET_DIR"' EXIT
mkdir -p "$ICONSET"

for cmd in rsvg-convert iconutil sips; do
    if ! command -v "$cmd" >/dev/null 2>&1; then
        echo "Falta $cmd en el PATH" >&2
        exit 1
    fi
done

gen() {
    rsvg-convert -w "$2" -h "$2" -f png "$SVG" -o "$ICONSET/$1"
}

gen icon_16x16.png 16
gen icon_16x16@2x.png 32
gen icon_32x32.png 32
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

iconutil -c icns "$ICONSET" -o assets/Promsole.icns

# El mismo dibujo a 256px, embebido en el binario para la ventana y el Dock.
rsvg-convert -w 256 -h 256 -f png "$SVG" -o assets/icon-256.png
sips -g hasAlpha assets/icon-256.png | tail -n 1

echo "Listo: assets/Promsole.icns y assets/icon-256.png"
