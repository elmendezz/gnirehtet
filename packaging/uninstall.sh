#!/usr/bin/env bash
# Uninstalls Gnirehtet elmendezz from the system. Usage: sudo ./packaging/uninstall.sh
set -euo pipefail

PREFIX="${PREFIX:-/usr/local}"
DESTDIR="${DESTDIR:-}"

if [[ -z "$DESTDIR" && $EUID -ne 0 ]]; then
    exec sudo "$0" "$@"
fi

rm -f "$DESTDIR$PREFIX/bin/gnirehtet"
rm -rf "$DESTDIR$PREFIX/share/gnirehtet-elmendezz"
rm -f "$DESTDIR$PREFIX/share/applications/gnirehtet-elmendezz.desktop"
for d in "$DESTDIR$PREFIX"/share/icons/hicolor/*/apps/gnirehtet-elmendezz.*; do
    rm -f "$d"
done

if [[ -z "$DESTDIR" ]]; then
    update-desktop-database "$PREFIX/share/applications" >/dev/null 2>&1 || true
    gtk-update-icon-cache -q "$PREFIX/share/icons/hicolor" >/dev/null 2>&1 || true
fi

echo "Uninstalled Gnirehtet elmendezz from $PREFIX"
