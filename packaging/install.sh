#!/usr/bin/env bash
# Instala Gnirehtet elmendezz en el sistema (binario + APKs + icono + entrada de menú).
# Uso: sudo ./packaging/install.sh
# Variables: PREFIX (def. /usr/local), DESTDIR (para staging/empaquetado),
#            BINARIO / APK_MODERNO / APK_LEGACY para rutas alternativas.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(dirname "$SCRIPT_DIR")"
PREFIX="${PREFIX:-/usr/local}"
DESTDIR="${DESTDIR:-}"

if [[ -z "$DESTDIR" && $EUID -ne 0 ]]; then
    echo "Necesito root para instalar en $PREFIX (reintentando con sudo)..."
    exec sudo "$0" "$@"
fi

BIN_SRC="${BINARIO:-$ROOT/dist/gnirehtet}"
[[ -x "$BIN_SRC" ]] || BIN_SRC="$ROOT/target/release/gnirehtet"
APK_MODERNO="${APK_MODERNO:-$ROOT/dist/gnirehtet.apk}"
[[ -f "$APK_MODERNO" ]] || APK_MODERNO="$ROOT/android/app/build/outputs/apk/debug/gnirehtet-debug.apk"
APK_LEGACY="${APK_LEGACY:-$ROOT/dist/gnirehtet-legacy.apk}"
[[ -f "$APK_LEGACY" ]] || APK_LEGACY="$ROOT/android/app-legacy/build/outputs/apk/debug/gnirehtet-legacy-debug.apk"

[[ -x "$BIN_SRC" ]] || { echo "ERROR: no encuentro el binario en $BIN_SRC (compila con: cargo build --release)"; exit 1; }

install -Dm755 "$BIN_SRC" "$DESTDIR$PREFIX/bin/gnirehtet"
install -dm755 "$DESTDIR$PREFIX/share/gnirehtet-elmendezz"
install -Dm644 "$APK_MODERNO" "$DESTDIR$PREFIX/share/gnirehtet-elmendezz/gnirehtet.apk"
if [[ -f "$APK_LEGACY" ]]; then
    install -Dm644 "$APK_LEGACY" "$DESTDIR$PREFIX/share/gnirehtet-elmendezz/gnirehtet-legacy.apk"
else
    echo "AVISO: sin APK legacy ($APK_LEGACY); los Android viejos no tendrán app que instalar"
fi

# Icono (PNG por tamaños + SVG escalable)
for d in "$SCRIPT_DIR"/icons/hicolor/*/apps/*.png; do
    size_dir="$(basename "$(dirname "$(dirname "$d")")")"
    install -Dm644 "$d" "$DESTDIR$PREFIX/share/icons/hicolor/$size_dir/apps/gnirehtet-elmendezz.png"
done
install -Dm644 "$ROOT/assets/icon.svg" "$DESTDIR$PREFIX/share/icons/hicolor/scalable/apps/gnirehtet-elmendezz.svg"

# Entrada de menú/aplicaciones
install -Dm644 "$SCRIPT_DIR/gnirehtet-elmendezz.desktop" "$DESTDIR$PREFIX/share/applications/gnirehtet-elmendezz.desktop"

if [[ -z "$DESTDIR" ]]; then
    update-desktop-database "$PREFIX/share/applications" >/dev/null 2>&1 || true
    gtk-update-icon-cache -q "$PREFIX/share/icons/hicolor" >/dev/null 2>&1 || true
fi

echo "Instalado: $PREFIX/bin/gnirehtet"
echo "Lánzalo desde el menú de aplicaciones o con: gnirehtet"
echo "Adaptador virtual (PC->teléfono): sudo gnirehtet run -v   (en Linux requiere root)"
