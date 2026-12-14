#!/usr/bin/env bash
# Automatiza la publicación de Void DESPUÉS de que el bump de versión, el commit
# y el tag v<version> ya estén hechos y subidos (eso sigue siendo manual).
#
# Uso: scripts/release.sh <version> [--dry-run | --publish]
#   --dry-run  (por defecto) corre todo lo local o de solo lectura (compilar,
#              empaquetar, firmar, verificar, bajar el artefacto de Windows) e
#              IMPRIME los comandos de publicación sin ejecutarlos.
#   --publish  además publica: changelog, release, tap, scoop, commit de manifiestos.
# Nunca ejecuta npm publish: imprime el comando al final (pide 2FA).
set -euo pipefail

REPO="roydev-dw/Promsole"
REL_REPO="roydev-dw/void-rift-releases"
TAP_REPO="roydev-dw/homebrew-tap"
SCOOP_REPO="roydev-dw/scoop-bucket"

VERSION=""
PUBLISH=0
for a in "$@"; do
  case "$a" in
    --dry-run) PUBLISH=0 ;;
    --publish) PUBLISH=1 ;;
    -*) echo "Opción desconocida: $a" >&2; exit 1 ;;
    *) VERSION="$a" ;;
  esac
done
if [ -z "$VERSION" ]; then
  echo "Uso: $0 <version> [--dry-run | --publish]" >&2
  exit 1
fi
TAG="v$VERSION"

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
OUT="$ROOT/dist/release-$VERSION"
MAC_ZIP="Void-$VERSION-macos.zip"
WIN_ZIP="Void-$VERSION-windows-x64.zip"

step() { printf '\n==> %s\n' "$*"; }
warn() { printf 'AVISO: %s\n' "$*" >&2; }
die() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }
# En dry-run imprime el comando; con --publish lo ejecuta.
run() {
  if [ "$PUBLISH" -eq 1 ]; then
    printf '+ %s\n' "$*"
    "$@"
  else
    printf '[dry-run] %s\n' "$*"
  fi
}

[ "$PUBLISH" -eq 1 ] && echo "MODO: PUBLICAR" || echo "MODO: dry-run (nada se publica)"

# ---------- 0. Requisitos ----------
step "Requisitos"
for c in gh git rustup lipo ditto codesign plutil shasum python3 unzip; do
  command -v "$c" >/dev/null || die "falta el comando: $c"
done
gh auth status >/dev/null 2>&1 || die "gh no está autenticado (gh auth login)"

# Ignora los zips y SHA256SUMS sueltos sin seguimiento.
DIRTY="$(git status --porcelain --untracked-files=no)"
if [ -n "$DIRTY" ]; then
  if [ "$PUBLISH" -eq 1 ]; then
    die "el árbol git tiene cambios sin commit:\n$DIRTY"
  fi
  warn "el árbol git tiene cambios sin commit (en --publish sería un error)"
fi

git ls-remote --exit-code --tags origin "refs/tags/$TAG" >/dev/null 2>&1 \
  || die "el tag $TAG no existe en origin (haz push del tag primero)"
TAG_COMMIT="$(git ls-remote origin "refs/tags/$TAG^{}" | awk '{print $1}')"
[ -n "$TAG_COMMIT" ] || TAG_COMMIT="$(git ls-remote origin "refs/tags/$TAG" | awk '{print $1}')"
if [ "$(git rev-parse HEAD)" != "$TAG_COMMIT" ]; then
  if [ "$PUBLISH" -eq 1 ]; then
    die "HEAD no es el commit del tag $TAG: se compilaría otro código"
  fi
  warn "HEAD no es el commit del tag $TAG (en --publish sería un error)"
fi

CARGO_VERSION="$(awk '/^\[package\]/{p=1;next} /^\[/{p=0} p&&/^version[[:space:]]*=/{split($0,a,"\"");print a[2];exit}' Cargo.toml)"
[ "$CARGO_VERSION" = "$VERSION" ] || die "Cargo.toml tiene versión $CARGO_VERSION, no $VERSION"
grep -q "^## $VERSION\$" CHANGELOG.md || die "CHANGELOG.md no tiene el encabezado '## $VERSION'"
echo "OK: gh, tag $TAG en origin, Cargo.toml $VERSION, CHANGELOG"

mkdir -p "$OUT"

# ---------- 1. Binario universal macOS ----------
step "Compilación universal (rustup stable)"
export RUSTC
RUSTC="$(rustup which rustc --toolchain stable)"
CARGO="$(rustup which cargo --toolchain stable)"
# Homebrew's cargo no trae el std de x86_64: hay que usar el de rustup.
# El rust-objcopy de rustup no encuentra libLLVM.dylib (sin rpath) y aborta con
# SIGABRT al quitar la info de depuración; con esta ruta sí la encuentra.
export DYLD_FALLBACK_LIBRARY_PATH="$("$RUSTC" --print sysroot)/lib${DYLD_FALLBACK_LIBRARY_PATH:+:$DYLD_FALLBACK_LIBRARY_PATH}"
for t in aarch64-apple-darwin x86_64-apple-darwin; do
  "$CARGO" build --profile dist --target "$t"
done
mkdir -p target/universal
lipo -create -output target/universal/void-rift \
  target/aarch64-apple-darwin/dist/void-rift target/x86_64-apple-darwin/dist/void-rift
# Red de seguridad: si cargo no pudo quitar los símbolos, lo hace strip del sistema.
strip -x target/universal/void-rift
LIPO="$(lipo -info target/universal/void-rift)"
echo "$LIPO"
case "$LIPO" in *x86_64*arm64*|*arm64*x86_64*) ;; *) die "el binario universal no tiene ambas arquitecturas" ;; esac

# ---------- 2. Bundle, versión, firma ----------
step "Bundle, Info.plist y firma"
BIN=target/universal/void-rift ./bundle.sh
PLIST_VER="$(plutil -extract CFBundleShortVersionString raw dist/Void.app/Contents/Info.plist)"
[ "$PLIST_VER" = "$VERSION" ] || die "Info.plist dice $PLIST_VER, esperaba $VERSION"
AUTH="$(codesign -dvv dist/Void.app 2>&1 | grep '^Authority' | head -1 || true)"
[ "$AUTH" = "Authority=Void Code Signing" ] || die "firma inesperada: '${AUTH:-ninguna}' (se esperaba 'Void Code Signing')"
echo "OK: Info.plist $PLIST_VER, $AUTH"

# ---------- 3. Zip macOS y verificación ----------
step "Zip macOS"
rm -f "$OUT/$MAC_ZIP"
(cd dist && ditto -c -k --keepParent Void.app "$OUT/$MAC_ZIP")
ZIP_LIPO="$(unzip -p "$OUT/$MAC_ZIP" 'Void.app/Contents/MacOS/void-rift' > "$OUT/.x" && lipo -info "$OUT/.x")"
rm -f "$OUT/.x"
echo "$ZIP_LIPO"
case "$ZIP_LIPO" in *x86_64*arm64*|*arm64*x86_64*) ;; *) die "el zip no contiene un binario universal" ;; esac

# ---------- 4. Artefacto de Windows ----------
step "Esperando el workflow release.yml del tag $TAG"
RUN_ID=""
for _ in 1 2 3 4 5 6 7 8 9 10; do
  RUN_ID="$(gh run list -R "$REPO" --workflow release.yml --branch "$TAG" -L 1 --json databaseId --jq '.[0].databaseId // empty')"
  [ -n "$RUN_ID" ] && break
  sleep 6
done
[ -n "$RUN_ID" ] || die "no hay ningún run de release.yml para $TAG"
echo "run $RUN_ID"
gh run watch "$RUN_ID" -R "$REPO" --exit-status >/dev/null
rm -rf "$OUT/win"
gh run download "$RUN_ID" -R "$REPO" -n release-windows -D "$OUT/win"
cp "$OUT/win/$WIN_ZIP" "$OUT/$WIN_ZIP"
echo "OK: $WIN_ZIP"

# ---------- 5. Sumas y notas ----------
step "SHA256SUMS y notas"
(cd "$OUT" && shasum -a 256 "$MAC_ZIP" "$WIN_ZIP" > SHA256SUMS.txt && cat SHA256SUMS.txt)
awk -v v="## $VERSION" '$0==v{f=1;next} /^## /{f=0} f' CHANGELOG.md | sed '/./,$!d' > "$OUT/notes.md"
[ -s "$OUT/notes.md" ] || die "las notas de $VERSION en CHANGELOG.md están vacías"
cat "$OUT/notes.md"

# ---------- 6. Publicación ----------
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

step "Changelog en $REL_REPO (lo lee el actualizador)"
if [ "$PUBLISH" -eq 1 ] && gh api "repos/$REL_REPO/contents/CHANGELOG.md" --jq .content 2>/dev/null | base64 -d 2>/dev/null | cmp -s - CHANGELOG.md; then
  echo "ya está al día, se omite"
else
  run git clone -q "git@github.com:$REL_REPO.git" "$WORK/rel"
  run cp CHANGELOG.md "$WORK/rel/CHANGELOG.md"
  run git -C "$WORK/rel" add CHANGELOG.md
  run git -C "$WORK/rel" commit -m "Novedades de Void $VERSION"
  run git -C "$WORK/rel" push origin HEAD:main
fi

step "Release $TAG en $REL_REPO"
if gh release view "$TAG" -R "$REL_REPO" >/dev/null 2>&1; then
  echo "el release ya existe, se omite"
else
  run gh release create "$TAG" -R "$REL_REPO" --title "Void $VERSION" \
    --notes-file "$OUT/notes.md" "$OUT/$MAC_ZIP" "$OUT/$WIN_ZIP" "$OUT/SHA256SUMS.txt"
fi

# update-cask.sh y update-windows-pkgs.sh descargan los zips del release: en
# dry-run no existe aún (o es el ya publicado), así que solo se imprimen.
step "Tap de Homebrew ($TAP_REPO)"
run git clone -q "git@github.com:$TAP_REPO.git" "$WORK/tap"
run scripts/update-cask.sh "$VERSION" "$WORK/tap"
run cp packaging/homebrew/README-tap.md "$WORK/tap/README.md"
run git -C "$WORK/tap" add -A
if [ "$PUBLISH" -eq 1 ] && git -C "$WORK/tap" diff --cached --quiet; then
  echo "el tap ya está al día, se omite"
else
  run git -C "$WORK/tap" commit -m "void-rift $VERSION"
  run git -C "$WORK/tap" push origin HEAD
fi

step "Scoop ($SCOOP_REPO)"
run scripts/update-windows-pkgs.sh "$VERSION"
run git clone -q "git@github.com:$SCOOP_REPO.git" "$WORK/scoop"
run mkdir -p "$WORK/scoop/bucket"
run cp packaging/scoop/void-rift.json packaging/scoop/promsole.json "$WORK/scoop/"
run cp packaging/scoop/void-rift.json packaging/scoop/promsole.json "$WORK/scoop/bucket/"
run git -C "$WORK/scoop" add -A
if [ "$PUBLISH" -eq 1 ] && git -C "$WORK/scoop" diff --cached --quiet; then
  echo "scoop ya está al día, se omite"
else
  run git -C "$WORK/scoop" commit -m "void-rift $VERSION"
  run git -C "$WORK/scoop" push origin HEAD
fi

step "Manifiestos en este repo"
run git add packaging
run git commit -m "Paquetes de Windows $VERSION"
run git push origin HEAD

# ---------- 7. Lo que queda para el usuario ----------
step "Resumen"
echo "Artefactos en: $OUT"
[ "$PUBLISH" -eq 1 ] || echo "Fue un dry-run: nada se publicó. Repite con --publish."
cat <<EOF

Pendiente (necesita tu 2FA, este script nunca lo ejecuta):
  (cd packaging/npm && npm publish --access public)
EOF
