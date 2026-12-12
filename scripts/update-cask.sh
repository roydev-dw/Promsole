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
TEMPLATE="$ROOT/packaging/homebrew/void-rift.rb"
if [ ! -f "$TEMPLATE" ]; then
  echo "No se encontró la plantilla: $TEMPLATE" >&2
  exit 1
fi
if [ ! -d "$TAP" ]; then
  echo "No se encontró el tap: $TAP" >&2
  exit 1
fi

URL="https://github.com/roydev-dw/void-rift-releases/releases/download/v${VERSION}/Void-${VERSION}-macos.zip"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

echo "Descargando $URL"
curl -fL --retry 3 -o "$TMP/Void-${VERSION}-macos.zip" "$URL"
SHA="$(shasum -a 256 "$TMP/Void-${VERSION}-macos.zip" | awk '{print $1}')"

mkdir -p "$TAP/Casks"
sed -e "s/__VERSION__/${VERSION}/g" \
    -e "s/__SHA256__/${SHA}/g" \
    "$TEMPLATE" > "$TAP/Casks/void-rift.rb"

echo "Actualizado $TAP/Casks/void-rift.rb (sha256 $SHA)"

# Migración desde el cask anterior: `brew update` renombra promsole -> void-rift
# en las instalaciones existentes gracias a cask_renames.json.
python3 - "$TAP/cask_renames.json" <<'PY'
import json, os, sys
p = sys.argv[1]
d = json.load(open(p)) if os.path.exists(p) else {}
d["promsole"] = "void-rift"
with open(p, "w") as f:
    json.dump(d, f, indent=2)
    f.write("\n")
PY
if [ -f "$TAP/Casks/promsole.rb" ]; then
  git -C "$TAP" rm -qf Casks/promsole.rb 2>/dev/null || rm -f "$TAP/Casks/promsole.rb"
fi
echo "cask_renames.json: promsole -> void-rift; Casks/promsole.rb eliminado"
if git -C "$TAP" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  echo "--- git status ---"
  git -C "$TAP" status --short -- Casks cask_renames.json
  echo "--- git diff ---"
  if git -C "$TAP" ls-files --error-unmatch Casks/void-rift.rb >/dev/null 2>&1; then
    git -C "$TAP" diff -- Casks/void-rift.rb || true
  else
    # Cask nuevo (sin seguimiento): lo mostramos como diff contra /dev/null.
    git diff --no-index -- /dev/null "$TAP/Casks/void-rift.rb" || true
  fi
else
  echo "--- diff contra la plantilla ---"
  diff -u "$TEMPLATE" "$TAP/Casks/void-rift.rb" || true
fi
echo "Sin push. Revísalo y haz el commit en el tap."
