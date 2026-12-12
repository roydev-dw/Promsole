#!/usr/bin/env bash
# Regenera los manifiestos de Scoop y winget para una versión de Void (void-rift).
# Uso: scripts/update-windows-pkgs.sh <version>   (p. ej. 0.1.0)
# No hace push: deja los archivos listos para revisar con git diff.
set -euo pipefail

if [ "$#" -ne 1 ]; then
  echo "Uso: $0 <version>" >&2
  exit 1
fi

VERSION="$1"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
REPO="roydev-dw/void-rift-releases"
TAG="v${VERSION}"
ASSET="Void-${VERSION}-windows-x64.zip"
URL="https://github.com/${REPO}/releases/download/${TAG}/${ASSET}"
WINGET_DIR="$ROOT/packaging/winget/manifests/r/roydev-dw/VoidRift/${VERSION}"

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

echo "Descargando $URL"
curl -fL --retry 3 -o "$TMP/$ASSET" "$URL"
SHA="$(shasum -a 256 "$TMP/$ASSET" | awk '{print $1}')"
SHA_UPPER="$(printf '%s' "$SHA" | tr '[:lower:]' '[:upper:]')"

# Si el release publica SHA256SUMS.txt, comprobamos que el hash coincida.
if curl -fsSL --retry 2 -o "$TMP/SHA256SUMS.txt" "https://github.com/${REPO}/releases/download/${TAG}/SHA256SUMS.txt"; then
  EXPECTED="$(grep -F "  $ASSET" "$TMP/SHA256SUMS.txt" | awk '{print $1}' | tr '[:upper:]' '[:lower:]' || true)"
  if [ -n "$EXPECTED" ] && [ "$EXPECTED" != "$SHA" ]; then
    echo "Error: el sha256 de $ASSET no coincide con SHA256SUMS.txt" >&2
    exit 1
  fi
fi

# El exe puede estar en la raíz del zip o en una subcarpeta.
EXE_PATH="$(unzip -Z1 "$TMP/$ASSET" | grep -Ei '(^|/)void-rift\.exe$' | head -n 1 || true)"
if [ -z "$EXE_PATH" ]; then
  echo "Error: no se encontró void-rift.exe dentro de $ASSET" >&2
  exit 1
fi
EXE_DIR="$(dirname "$EXE_PATH")"
EXE_NAME="$(basename "$EXE_PATH")"
EXTRACT_DIR=""
RELATIVE_PATH="$(printf '%s' "$EXE_PATH" | tr '/' '\\')"
if [ "$EXE_DIR" != "." ]; then
  EXTRACT_DIR="$EXE_DIR"
fi

# Usamos la fecha de publicación del release; si falla la API, la de hoy.
RELEASE_DATE="$(curl -fsSL --retry 2 "https://api.github.com/repos/${REPO}/releases/tags/${TAG}" \
  | python3 -c 'import json,sys; print((json.load(sys.stdin).get("published_at") or "")[:10])' 2>/dev/null || true)"
if [ -z "$RELEASE_DATE" ]; then
  RELEASE_DATE="$(date -u +%F)"
fi

echo "sha256: $SHA"
echo "exe en el zip: $EXE_PATH (release date: $RELEASE_DATE)"

# --- Scoop ------------------------------------------------------------------
mkdir -p "$ROOT/packaging/scoop"
{
  cat <<EOF
{
  "version": "$VERSION",
  "description": "Terminal de bloques simple para el día a día, inspirada en Warp",
  "homepage": "https://github.com/$REPO",
  "license": "MIT",
  "architecture": {
    "64bit": {
      "url": "$URL",
      "hash": "$SHA"
    }
  },
EOF
  if [ -n "$EXTRACT_DIR" ]; then
    printf '  "extract_dir": "%s",\n' "$EXTRACT_DIR"
  fi
  cat <<EOF
  "bin": "$EXE_NAME",
  "shortcuts": [
    ["$EXE_NAME", "Void"]
  ],
  "checkver": {
    "github": "https://github.com/$REPO"
  },
  "autoupdate": {
    "architecture": {
      "64bit": {
        "url": "https://github.com/$REPO/releases/download/v\$version/Void-\$version-windows-x64.zip"
      }
    }
  }
}
EOF
} > "$ROOT/packaging/scoop/void-rift.json"

# Manifest de transición: `scoop update promsole` instala el mismo zip de Void
# y mantiene el comando `promsole` como alias hasta que el usuario migre.
python3 - "$ROOT/packaging/scoop" "$EXE_NAME" <<'PY'
import json, sys
d, exe = sys.argv[1], sys.argv[2]
m = json.load(open(f"{d}/void-rift.json"))
m["bin"] = [[exe, "promsole"], exe]
m["notes"] = "Promsole ahora se llama Void. Cuando quieras: scoop uninstall promsole; scoop install void-rift"
json.dump(m, open(f"{d}/promsole.json", "w"), indent=2, ensure_ascii=False)
open(f"{d}/promsole.json", "a").write("\n")
PY

# --- winget (esquema 1.28.0, multi-archivo) ---------------------------------
mkdir -p "$WINGET_DIR"
cat > "$WINGET_DIR/roydev-dw.VoidRift.yaml" <<EOF
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.version.1.28.0.schema.json
PackageIdentifier: roydev-dw.VoidRift
PackageVersion: $VERSION
DefaultLocale: en-US
ManifestType: version
ManifestVersion: 1.28.0
EOF

cat > "$WINGET_DIR/roydev-dw.VoidRift.installer.yaml" <<EOF
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.installer.1.28.0.schema.json
PackageIdentifier: roydev-dw.VoidRift
PackageVersion: $VERSION
InstallerType: zip
NestedInstallerType: portable
NestedInstallerFiles:
  - RelativeFilePath: $RELATIVE_PATH
    PortableCommandAlias: void-rift
Installers:
  - Architecture: x64
    InstallerUrl: $URL
    InstallerSha256: $SHA_UPPER
    ReleaseDate: $RELEASE_DATE
ManifestType: installer
ManifestVersion: 1.28.0
EOF

cat > "$WINGET_DIR/roydev-dw.VoidRift.locale.en-US.yaml" <<EOF
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.defaultLocale.1.28.0.schema.json
PackageIdentifier: roydev-dw.VoidRift
PackageVersion: $VERSION
PackageLocale: en-US
Publisher: roydev-dw
PublisherUrl: https://github.com/roydev-dw
PackageName: Void
PackageUrl: https://github.com/$REPO
License: MIT
LicenseUrl: https://github.com/$REPO/blob/main/LICENSE
ShortDescription: A simple block-based terminal for everyday use, inspired by Warp
ReleaseNotesUrl: https://github.com/$REPO/releases/tag/$TAG
Tags:
  - terminal
  - terminal-emulator
  - rust
  - egui
ManifestType: defaultLocale
ManifestVersion: 1.28.0
EOF

echo "Listo: packaging/scoop/void-rift.json, packaging/scoop/promsole.json (transición) y $WINGET_DIR/*.yaml"
echo "Sin push. Revisa el resultado con git diff."
