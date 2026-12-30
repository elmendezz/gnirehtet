//! Operaciones adb compartidas por la CLI, el supervisor y la GUI.
//! Paquete moderno: com.elmendezz.gnirehtet (API 26+)
//! Paquete legacy:  com.elmendezz.gnirehtet.legacy (API 21-25)

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const MODERN_PKG: &str = "com.elmendezz.gnirehtet";
pub const LEGACY_PKG: &str = "com.elmendezz.gnirehtet.legacy";
pub const BRIDGE_CLASS: &str = "com.elmendezz.gnirehtet.BridgeActivity";
pub const REQUIRED_VERSION_CODE: &str = "100";
/// API 26 es el mínimo de la app moderna.
pub const MODERN_MIN_SDK: u32 = 26;

#[derive(Debug, Clone)]
pub struct Device {
    pub serial: String,
    pub state: String,
    pub model: String,
    pub product: String,
}

impl Device {
    pub fn is_online(&self) -> bool {
        self.state == "device"
    }
}

pub fn adb_path() -> String {
    env::var("ADB").unwrap_or_else(|_| "adb".to_string())
}

fn adb_args(serial: Option<&str>, args: &[&str]) -> Vec<String> {
    let mut v = Vec::new();
    if let Some(s) = serial {
        v.push("-s".into());
        v.push(s.into());
    }
    v.extend(args.iter().map(|s| s.to_string()));
    v
}

/// Ejecuta adb y devuelve su salida. Err(String) incluye la salida para poder mostrarla en la GUI.
pub fn run_adb(serial: Option<&str>, args: &[&str]) -> Result<String, String> {
    let adb = adb_path();
    let full = adb_args(serial, args);
    match Command::new(&adb).args(&full).output() {
        Ok(out) => {
            let mut text = String::from_utf8_lossy(&out.stdout).to_string();
            let err_text = String::from_utf8_lossy(&out.stderr).to_string();
            if !err_text.trim().is_empty() {
                text.push_str(&err_text);
            }
            if out.status.success() {
                Ok(text.trim().to_string())
            } else {
                Err(format!(
                    "adb {} -> {}: {}",
                    full.join(" "),
                    out.status,
                    text.trim()
                ))
            }
        }
        Err(e) => Err(format!("No se pudo ejecutar '{}': {}", adb, e)),
    }
}

pub fn list_devices() -> Result<Vec<Device>, String> {
    let out = run_adb(None, &["devices", "-l"])?;
    let mut devices = Vec::new();
    for line in out.lines().skip(1) {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let serial = match parts.next() {
            Some(s) => s.to_string(),
            None => continue,
        };
        let state = parts.next().unwrap_or("").to_string();
        let mut model = String::new();
        let mut product = String::new();
        for token in parts {
            if let Some(v) = token.strip_prefix("model:") {
                model = v.replace('_', " ");
            } else if let Some(v) = token.strip_prefix("product:") {
                product = v.to_string();
            }
        }
        devices.push(Device {
            serial,
            state,
            model,
            product,
        });
    }
    Ok(devices)
}

pub fn device_sdk(serial: &str) -> Option<u32> {
    run_adb(Some(serial), &["shell", "getprop", "ro.build.version.sdk"])
        .ok()
        .and_then(|s| s.trim().parse().ok())
}

pub fn device_android_version(serial: &str) -> Option<String> {
    run_adb(Some(serial), &["shell", "getprop", "ro.build.version.release"])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn is_legacy_sdk(sdk: Option<u32>) -> bool {
    matches!(sdk, Some(s) if s < MODERN_MIN_SDK)
}

pub fn package_for_sdk(sdk: Option<u32>) -> &'static str {
    if is_legacy_sdk(sdk) { LEGACY_PKG } else { MODERN_PKG }
}

pub fn package_for_serial(serial: &str) -> &'static str {
    package_for_sdk(device_sdk(serial))
}

fn ancestors_of(base: &Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    let mut cur = Some(base);
    for _ in 0..6 {
        match cur {
            Some(p) => {
                v.push(p.to_path_buf());
                cur = p.parent();
            }
            None => break,
        }
    }
    v
}

pub fn apk_candidates(legacy: bool) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    let env_key = if legacy { "GNIREHTET_APK_LEGACY" } else { "GNIREHTET_APK" };
    if let Ok(p) = env::var(env_key) {
        if !p.is_empty() {
            v.push(PathBuf::from(p));
        }
    }
    let plain = if legacy { "gnirehtet-legacy.apk" } else { "gnirehtet.apk" };
    let module = if legacy { "app-legacy" } else { "app" };
    let built_debug = if legacy {
        "gnirehtet-legacy-debug.apk"
    } else {
        "gnirehtet-debug.apk"
    };
    let built_release = if legacy {
        "gnirehtet-legacy.apk"
    } else {
        "gnirehtet.apk"
    };

    let mut bases: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            bases.extend(ancestors_of(dir));
        }
    }
    if let Ok(cwd) = env::current_dir() {
        bases.extend(ancestors_of(&cwd));
    }
    for base in bases {
        v.push(base.join(plain));
        // Instalación de sistema: /usr/local/share/gnirehtet-elmendezz/ o /usr/share/...
        v.push(
            base.join("share")
                .join("gnirehtet-elmendezz")
                .join(plain),
        );
        v.push(base.join("android").join(module).join("build/outputs/apk/debug").join(built_debug));
        v.push(base.join("android").join(module).join("build/outputs/apk/release").join(built_release));
    }
    v
}

pub fn find_apk(legacy: bool) -> Result<PathBuf, String> {
    for c in apk_candidates(legacy) {
        if c.exists() {
            return Ok(c);
        }
    }
    let what = if legacy { "legacy (API<26)" } else { "moderna (API>=26)" };
    Err(format!(
        "No encuentro el APK {} ({}). Compila la app Android o coloca el APK junto al binario, o define GNIREHTET_APK{}",
        what,
        apk_candidates(legacy)
            .iter()
            .take(3)
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(", "),
        if legacy { "_LEGACY" } else { "" }
    ))
}

pub fn installed_version_code(serial: &str, pkg: &str) -> Option<String> {
    let out = run_adb(Some(serial), &["shell", "dumpsys", "package", pkg]).ok()?;
    let idx = out.find("    versionCode=")?;
    let rest = &out[idx + 16..];
    let end = rest.find(' ')?;
    Some(rest[..end].to_string())
}

pub fn must_install(serial: &str, pkg: &str) -> Result<bool, String> {
    match installed_version_code(serial, pkg) {
        Some(code) => Ok(code != REQUIRED_VERSION_CODE),
        None => Ok(true),
    }
}

pub fn install_apk(serial: &str, legacy: bool) -> Result<String, String> {
    let apk = find_apk(legacy)?;
    let apk_str = apk.to_string_lossy().to_string();
    log::info!("Instalando cliente {} en {}…", if legacy { "legacy" } else { "moderno" }, serial);
    run_adb(Some(serial), &["install", "-r", &apk_str])
}

pub fn uninstall_pkg(serial: &str, pkg: &str) -> Result<String, String> {
    run_adb(Some(serial), &["uninstall", pkg])
}

pub fn tunnel(serial: &str, port: u16) -> Result<String, String> {
    run_adb(serial_and(&serial), &["reverse", "localabstract:gnirehtet", &format!("tcp:{}", port)])
}

fn serial_and<'a>(s: &'a str) -> Option<&'a str> {
    Some(s)
}

pub fn start_client(serial: &str, dns_servers: Option<&str>, routes: Option<&str>) -> Result<String, String> {
    let pkg = package_for_serial(serial);
    let action = format!("{}.START", pkg);
    let component = format!("{}/{}", pkg, BRIDGE_CLASS);
    let mut args: Vec<String> = vec![
        "shell".into(),
        "am".into(),
        "start".into(),
        "-a".into(),
        action,
        "-n".into(),
        component,
    ];
    if let Some(dns) = dns_servers.filter(|s| !s.trim().is_empty()) {
        args.push("--esa".into());
        args.push("dnsServers".into());
        args.push(dns.to_string());
    }
    if let Some(routes) = routes.filter(|s| !s.trim().is_empty()) {
        args.push("--esa".into());
        args.push("routes".into());
        args.push(routes.to_string());
    }
    let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    run_adb(Some(serial), &refs)
}

pub fn stop_client(serial: &str) -> Result<String, String> {
    // El paquete instalado puede ser el moderno o el legacy según el dispositivo;
    // se intenta el que toca según su SDK (si no está, adb no falla de forma grave).
    let pkg = package_for_serial(serial);
    let action = format!("{}.STOP", pkg);
    let component = format!("{}/{}", pkg, BRIDGE_CLASS);
    run_adb(
        Some(serial),
        &["shell", "am", "start", "-a", &action, "-n", &component],
    )
}

/// Deja el dispositivo listo: instala/actualiza el APK que toca y abre el túnel `adb reverse`.
pub fn ensure_ready(serial: &str, port: u16) -> Result<String, String> {
    let sdk = device_sdk(serial);
    let legacy = is_legacy_sdk(sdk);
    let pkg = package_for_sdk(sdk);
    if must_install(serial, pkg)? {
        install_apk(serial, legacy)?;
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    tunnel(serial, port)?;
    Ok(format!(
        "{} ({}): SDK {}, paquete {}",
        serial,
        if legacy { "legacy" } else { "moderno" },
        sdk.map(|s| s.to_string()).unwrap_or_else(|| "?".into()),
        pkg
    ))
}
