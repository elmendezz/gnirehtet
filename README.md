# Gnirehtet · elmendezz

Reverse tethering por `adb`: el teléfono usa la conexión a Internet del PC
al que está enchufado por USB. Sin root.

Fork de [Gnirehtet](https://github.com/Genymobile/gnirehtet) (Genymobile,
Apache License 2.0 — ver `LICENSE` y `NOTICE`; la licencia permite
redistribuir versiones modificadas, incluido renombrar el paquete).

## Qué cambia respecto al original

- **PC entero en Rust**: el relay (heredado de `relay-rust`), la CLI y una
  **GUI de escritorio** (`eframe`/`egui`) en un único binario `gnirehtet`.
  Sin argumentos se abre la GUI.
- **Supervisor de auto-conexión/reconexión**: vigila los dispositivos por
  adb cada 2 s. Al activar un dispositivo («Conectar» en la GUI, o `run`/
  `autorun` en CLI) instala la app correcta, abre el túnel y arranca el
  cliente; si el cable/adb se corta, al volver a aparecer repite todo el
  proceso (backoff 5–30 s). La app Android además reconecta sola el túnel
  con el relay y fuerza la reconexión inmediata cuando cambia la red
  subyacente (Wi-Fi ↔ datos).
- **App Android con GUI** (antes solo notificación):
  - `app/` — **moderna**, paquete `com.elmendezz.gnirehtet`, API 26+,
    Compose + **Material 3 / Material You** (color dinámico en API 31+):
    estado, conectar/desconectar, estadísticas de subida/bajada, tiempo
    de conexión y selector de DNS/rutas. En el centro lateral derecho hay un
    **blob animado** (gira y cambia de forma sin parar) con la cabeza de
    Android en el centro; la versión legacy incluye un icono girando.
  - `app-legacy/` — **separada para Android viejos**, paquete
    `com.elmendezz.gnirehtet.legacy`, API 21–25, solo Views del framework
    (sin AndroidX/Compose): misma funcionalidad básica, ligera.
  - El núcleo VPN (`core/`) es Java porque la API `VpnService` lo exige;
    todo lo demás (relay, CLI, GUI de PC) es Rust.
- Target SDK 34 en la app moderna (permiso y tipo de foreground service
  `specialUse` correctos para Android 14), notificación que abre la GUI.

## Adaptador virtual (la PC accede al teléfono)

Con `-v` / `--virt` (o la casilla en la GUI) el PC crea una interfaz virtual
(`gnirehtet0` en Linux, Wintun en Windows) con la IP **10.0.0.3** y una ruta
`10.0.0.0/24` hacia ella. El teléfono escucha en **10.0.0.2**, así que
cualquier programa del PC puede acceder al móvil (`ping 10.0.0.2`, o un
servidor que corra en el teléfono en `http://10.0.0.2:PUERTO`) **aunque el
móvil no tenga Wi-Fi ni datos**: todo el tráfico va por el cable USB.
El relay desvía los paquetes destinados a 10.0.0.3 a la interfaz virtual y
inyecta los de la PC hacia el teléfono dentro del mismo túnel.

```
gnirehtet run -v        # requiere root/sudo en Linux, administrador en Windows
```

## Windows (todo Rust)

```powershell
cargo build --release   # con el toolchain MSVC de Rust para Windows
# copia wintun.dll (dist/windows/) junto a gnirehtet.exe y ejecútalo como administrador
.\gnirehtet.exe run -v  # adaptador virtual Wintun + GUI con `.\gnirehtet.exe`
```

El adaptador usa el driver firmado Wintun (WireGuard) cargado desde
`wintun.dll` junto al exe; la IP/ruta se configuran con `netsh` por el
binario Rust. Ver `dist/windows/LEEME-WINDOWS.txt`.

## Uso

### GUI (recomendado)

```
cargo run --release            # o ./gnirehtet sin argumentos
```

Pulsa «Conectar» en tu dispositivo y deja el relay activo. El supervisor
mantiene la conexión (reconectar tras desconexiones de cable/adb).

### CLI (compatible con el gnirehtet original)

```
gnirehtet gui
gnirehtet run [serial] [-d DNS] [-r RUTAS] [-p PUERTO]
gnirehtet autorun
gnirehtet install|uninstall|reinstall|start|stop|restart|tunnel|relay [serial]
```

Si no se pasa serial y hay un solo dispositivo adb, se usa ese. El APK a
instalar se elige solo según el SDK del dispositivo (moderno ≥26,
legacy <26). Rutas de búsqueda del APK: `GNIREHTET_APK` /
`GNIREHTET_APK_LEGACY`, junto al binario, o compilándolo con Gradle
(`android/app/build/outputs/apk/debug/gnirehtet-debug.apk`, etc.).

## Instalación en el sistema

Linux (Debian/Ubuntu): `sudo apt install ./dist/gnirehtet-elmendezz_3.0.0_amd64.deb`
(o `sudo ./packaging/install.sh`, que usa `/usr/local`). Instala el binario
en `bin/gnirehtet`, las APKs en `share/gnirehtet-elmendezz/`, el icono en
`share/icons/hicolor/` y una entrada de menú «Gnirehtet elmendezz».
Desinstalar: `sudo apt remove gnirehtet-elmendezz` o `packaging/uninstall.sh`.

Windows: instalador Inno Setup en `packaging/windows/gnirehtet.iss`
(compilarlo en Windows con Inno Setup, junto a `gnirehtet.exe` y `wintun.dll`).

El icono de la app (PC y Android) se genera con `packaging/generate-icons.py`
(fuente vectorial en `assets/icon.svg`); en Windows el `.ico` va embebido
en el exe vía `build.rs`.

## Compilación

Requisitos: Rust estable, JDK 21, Android SDK platform 34.

```bash
# PC (relay + CLI + GUI)
cargo build --release

# Android (ambas apps)
cd android
./gradlew :app:assembleDebug :app-legacy:assembleDebug
```

## Notas

- Solo se retransmite TCP/UDP IPv4 (igual que el original; ICMP no pasa).
- Probado en un Galaxy A03 (SM-A032F, Android 14): con el Wi-Fi del
  teléfono desactivado, la navegación sale por el cable USB hacia el PC.
