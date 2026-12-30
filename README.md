# Gnirehtet · elmendezz

Reverse tethering over `adb`: the phone uses the Internet connection of the
PC it is plugged into over USB. No root required.

Fork of [Gnirehtet](https://github.com/Genymobile/gnirehtet) (Genymobile,
Apache License 2.0 — see `LICENSE` and `NOTICE`; the license allows
redistributing modified versions, including renaming the package).

## What changed compared to the original

- **The PC side is entirely Rust**: the relay (inherited from `relay-rust`),
  the CLI and a **desktop GUI** (`eframe`/`egui`) in a single `gnirehtet`
  binary. With no arguments it opens the GUI.
- **Auto-connect/reconnect supervisor**: watches adb devices every 2 s. When
  a device is activated ("Connect" in the GUI, or `run`/`autorun` on the
  CLI) it installs the right app, opens the tunnel and starts the client;
  if the cable/adb drops, it repeats the whole process when the device
  comes back (backoff 5–30 s). The Android app also reconnects its tunnel
  to the relay by itself and forces an immediate reconnect when the
  underlying network changes (Wi-Fi ↔ mobile data).
- **Android app with a GUI** (notification only before):
  - `app/` — **modern**, package `com.elmendezz.gnirehtet`, API 26+,
    Compose + **Material 3 / Material You** (dynamic color on API 31+):
    status, connect/disconnect, upload/download statistics, connection
    time and a DNS/routes selector. At the lateral center-right there is an
    **animated blob** (it spins and morphs continuously, filled with the
    secondary color), no outline. The legacy app has a spinning icon.
  - `app-legacy/` — **separate app for old Android**, package
    `com.elmendezz.gnirehtet.legacy`, API 21–25, plain framework Views
    (no AndroidX/Compose): the same basic features, lightweight.
  - The VPN kernel (`core/`) is Java because the `VpnService` API requires
    it; everything else (relay, CLI, PC GUI) is Rust.
- Target SDK 34 in the modern app (correct `specialUse` foreground-service
  permission and type for Android 14), notification that opens the GUI.

## Virtual adapter (the PC accesses the phone)

With `-v` / `--virt` (or the GUI checkbox) the PC creates a virtual
interface (`gnirehtet0` on Linux, Wintun on Windows) with IP **10.0.0.3**
and a route `10.0.0.0/24` toward it. The phone listens on **10.0.0.2**, so
any program on the PC can access the phone (`ping 10.0.0.2`, or a server
running on the phone at `http://10.0.0.2:PORT`) **even with no Wi-Fi or
mobile data on the phone**: all traffic goes over the USB cable.
The relay diverts packets destined to 10.0.0.3 to the virtual interface and
injects the PC's packets toward the phone through the same tunnel.

```
gnirehtet run -v        # needs root/sudo on Linux, administrator on Windows
```

## Windows (all Rust)

```powershell
cargo build --release   # with Rust's MSVC toolchain for Windows
# copy wintun.dll (dist/windows/) next to gnirehtet.exe and run it as administrator
.\gnirehtet.exe run -v  # Wintun virtual adapter + GUI with `.\gnirehtet.exe`
```

The adapter uses the signed Wintun driver (WireGuard) loaded from
`wintun.dll` next to the exe; the IP/route are configured with `netsh` by
the Rust binary. See `dist/windows/README-WINDOWS.txt`.

## Usage

### GUI (recommended)

```
cargo run --release            # or ./gnirehtet with no arguments
```

Click "Connect" on your device and keep the relay active. The supervisor
keeps the connection up (reconnecting after cable/adb drops).

### CLI (compatible with the original gnirehtet)

```
gnirehtet gui
gnirehtet run [serial] [-d DNS] [-r ROUTES] [-p PORT]
gnirehtet autorun
gnirehtet install|uninstall|reinstall|start|stop|restart|tunnel|relay [serial]
```

If no serial is given and exactly one adb device is online, that one is
used. The APK to install is chosen automatically by the device SDK
(modern ≥26, legacy <26). APK search paths: `GNIREHTET_APK` /
`GNIREHTET_APK_LEGACY`, next to the binary, in
`<prefix>/share/gnirehtet-elmendezz/`, or built with Gradle
(`android/app/build/outputs/apk/debug/gnirehtet-debug.apk`, etc.).

## System installation

Linux (Debian/Ubuntu): `sudo apt install ./dist/gnirehtet-elmendezz_3.0.0_amd64.deb`
(or `sudo ./packaging/install.sh`, which uses `/usr/local`). It installs
the binary to `bin/gnirehtet`, the APKs to `share/gnirehtet-elmendezz/`,
the icon to `share/icons/hicolor/` and a "Gnirehtet elmendezz" menu entry.
Uninstall: `sudo apt remove gnirehtet-elmendezz` or `packaging/uninstall.sh`.

Windows: Inno Setup installer in `packaging/windows/gnirehtet.iss`
(build it on Windows with Inno Setup, next to `gnirehtet.exe` and `wintun.dll`).

The app icon (PC and Android) is generated with `packaging/generate-icons.py`
(vector source in `assets/icon.svg`); on Windows the `.ico` is embedded
into the exe via `build.rs`.

## Build

Requirements: stable Rust, JDK 21, Android SDK platform 34.

```bash
# PC (relay + CLI + GUI)
cargo build --release

# Android (both apps)
cd android
./gradlew :app:assembleDebug :app-legacy:assembleDebug
```

## Notes

- Only TCP/UDP IPv4 traffic is relayed (same as the original; ICMP does not pass).
- Tested on a Galaxy A03 (SM-A032F, Android 14): with the phone's Wi-Fi
  disabled, browsing goes out over the USB cable through the PC.
