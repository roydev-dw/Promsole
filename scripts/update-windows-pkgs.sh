#!/usr/bin/env bash
# Regenera los manifiestos de Scoop y winget para una versión de Promsole.
# Uso: scripts/update-windows-pkgs.sh <version>   (p. ej. 0.1.0)
# No hace push: deja los archivos listos para revisar con git diff.
set -euo pipefail

if [ "$#" -ne 1 ]; then
  echo "Uso: $0 <version>" >&2
  exit 1
fi

VERSION="$1"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
REPO="roydev-dw/promsole-releases"
TAG="v${VERSION}"
ASSET="Promsole-${VERSION}-windows-x64.zip"
URL="https://github.com/${REPO}/releases/download/${TAG}/${ASSET}"
WINGET_DIR="$ROOT/packaging/winget/manifests/r/roydev-dw/Promsole/${VERSION}"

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
EXE_PATH="$(unzip -Z1 "$TMP/$ASSET" | grep -Ei '(^|/)promsole\.exe$' | head -n 1 || true)"
if [ -z "$EXE_PATH" ]; then
  echo "Error: no se encontró promsole.exe dentro de $ASSET" >&2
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
  "description": "Terminal moderna inspirada en Warp con estilo Neovim",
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
    ["$EXE_NAME", "Promsole"]
  ],
  "checkver": {
    "github": "https://github.com/$REPO"
  },
  "autoupdate": {
    "architecture": {
      "64bit": {
        "url": "https://github.com/$REPO/releases/download/v\$version/Promsole-\$version-windows-x64.zip"
      }
    }
  }
}
EOF
} > "$ROOT/packaging/scoop/promsole.json"

# --- winget (esquema 1.28.0, multi-archivo) ---------------------------------
mkdir -p "$WINGET_DIR"
cat > "$WINGET_DIR/roydev-dw.Promsole.yaml" <<EOF
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.version.1.28.0.schema.json
PackageIdentifier: roydev-dw.Promsole
PackageVersion: $VERSION
DefaultLocale: en-US
ManifestType: version
ManifestVersion: 1.28.0
EOF

cat > "$WINGET_DIR/roydev-dw.Promsole.installer.yaml" <<EOF
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.installer.1.28.0.schema.json
PackageIdentifier: roydev-dw.Promsole
PackageVersion: $VERSION
InstallerType: zip
NestedInstallerType: portable
NestedInstallerFiles:
  - RelativeFilePath: $RELATIVE_PATH
    PortableCommandAlias: promsole
Installers:
  - Architecture: x64
    InstallerUrl: $URL
    InstallerSha256: $SHA_UPPER
    ReleaseDate: $RELEASE_DATE
ManifestType: installer
ManifestVersion: 1.28.0
EOF

cat > "$WINGET_DIR/roydev-dw.Promsole.locale.en-US.yaml" <<EOF
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.defaultLocale.1.28.0.schema.json
PackageIdentifier: roydev-dw.Promsole
PackageVersion: $VERSION
PackageLocale: en-US
Publisher: roydev-dw
PublisherUrl: https://github.com/roydev-dw
PackageName: Promsole
PackageUrl: https://github.com/$REPO
License: MIT
LicenseUrl: https://github.com/$REPO/blob/main/LICENSE
ShortDescription: A modern Warp-inspired terminal with a Neovim look
ReleaseNotesUrl: https://github.com/$REPO/releases/tag/$TAG
Tags:
  - terminal
  - terminal-emulator
  - rust
  - egui
ManifestType: defaultLocale
ManifestVersion: 1.28.0
EOF

echo "Listo: packaging/scoop/promsole.json y $WINGET_DIR/*.yaml"
echo "Sin push. Revisa el resultado con git diff."
