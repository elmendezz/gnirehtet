#!/usr/bin/env bash
# Construye el .deb de Gnirehtet elmendezz en dist/.
# Uso: ./packaging/build-deb.sh   (necesita dist/gnirehtet y las APKs en dist/)
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(dirname "$SCRIPT_DIR")"
VERSION="3.0.0"
ARCH="${DEB_ARCH:-amd64}"
PKG_NAME="gnirehtet-elmendezz_${VERSION}_${ARCH}"
STAGE="$ROOT/build/deb-stage"

rm -rf "$STAGE"
mkdir -p "$STAGE/DEBIAN" \
         "$STAGE/usr/bin" \
         "$STAGE/usr/share/gnirehtet-elmendezz" \
         "$STAGE/usr/share/applications"

PREFIX=/usr DESTDIR="$STAGE" "$SCRIPT_DIR/install.sh"

sed "s/^Version:.*/Version: $VERSION/; s/^Architecture:.*/Architecture: $ARCH/" \
    "$SCRIPT_DIR/control" > "$STAGE/DEBIAN/control"

mkdir -p "$ROOT/dist"
dpkg-deb --build --root-owner-group "$STAGE" "$ROOT/dist/$PKG_NAME.deb"
echo "Creado: dist/$PKG_NAME.deb"
echo "Instalar con: sudo apt install ./dist/$PKG_NAME.deb"
