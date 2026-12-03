#!/usr/bin/env bash
# Actualiza el cask en un tap de Homebrew a partir del zip de un release.
# Uso: scripts/update-cask.sh <version> <ruta-al-repo-homebrew-tap>
# No hace push: deja el cambio listo para revisar con git diff.
set -euo pipefail

if [ "$#" -ne 2 ]; then
  echo "Uso: $0 <version> <ruta-al-repo-homebrew-tap>" >&2
  exit 1
fi

VERSION="$1"
TAP_ARG="$2"
case "$TAP_ARG" in
  /*) TAP="$TAP_ARG" ;;
  *)  TAP="$PWD/$TAP_ARG" ;;
esac

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TEMPLATE="$ROOT/packaging/homebrew/promsole.rb"
if [ ! -f "$TEMPLATE" ]; then
  echo "No se encontró la plantilla: $TEMPLATE" >&2
  exit 1
fi
if [ ! -d "$TAP" ]; then
  echo "No se encontró el tap: $TAP" >&2
  exit 1
fi

URL="https://github.com/roydev-dw/promsole-releases/releases/download/v${VERSION}/Promsole-${VERSION}-macos.zip"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

echo "Descargando $URL"
curl -fL --retry 3 -o "$TMP/Promsole-${VERSION}-macos.zip" "$URL"
SHA="$(shasum -a 256 "$TMP/Promsole-${VERSION}-macos.zip" | awk '{print $1}')"

mkdir -p "$TAP/Casks"
sed -e "s/__VERSION__/${VERSION}/g" \
    -e "s/__SHA256__/${SHA}/g" \
    "$TEMPLATE" > "$TAP/Casks/promsole.rb"

echo "Actualizado $TAP/Casks/promsole.rb (sha256 $SHA)"
if git -C "$TAP" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  echo "--- git status ---"
  git -C "$TAP" status --short -- Casks/promsole.rb
  echo "--- git diff ---"
  if git -C "$TAP" ls-files --error-unmatch Casks/promsole.rb >/dev/null 2>&1; then
    git -C "$TAP" diff -- Casks/promsole.rb || true
  else
    # Cask nuevo (sin seguimiento): lo mostramos como diff contra /dev/null.
    git diff --no-index -- /dev/null "$TAP/Casks/promsole.rb" || true
  fi
else
  echo "--- diff contra la plantilla ---"
  diff -u "$TEMPLATE" "$TAP/Casks/promsole.rb" || true
fi
echo "Sin push. Revísalo y haz el commit en el tap."
