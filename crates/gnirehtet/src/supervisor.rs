//! Supervisor: vigila los dispositivos por adb cada 2 s.
//! Para cada dispositivo que el usuario ha activado («Conectar» en la GUI, o todos en
//! `autorun` de la CLI): si aparece/conecta, instala el APK correcto (moderno/legacy según
//! su SDK), abre el túnel `adb reverse` y arranca el cliente; si desaparece, marca el
//! estado y al volver a aparecer repite todo el proceso. Los fallos reintentan con
//! backoff (5 s, 10 s, 15 s… hasta 30 s). La reconexión del túnel ya abierto la hace la
//! propia app Android (PersistentRelayTunnel), así que esto cubre cortes de cable/adb.

use crate::adb;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct DeviceInfo {
    pub serial: String,
    pub state: String,
    pub model: String,
    pub product: String,
    pub android: Option<String>,
    pub sdk: Option<u32>,
    pub wanted: bool,
    pub started: bool,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub devices: Vec<DeviceInfo>,
    pub port: u16,
    pub dns: String,
    pub routes: String,
    pub auto_connect: bool,
    pub relay_running: bool,
}

#[derive(Debug)]
struct Inner {
    devices: Vec<DeviceInfo>,
    wanted: HashSet<String>,
    started: HashSet<String>,
    last_attempt: HashMap<String, Instant>,
    attempts: HashMap<String, u32>,
    port: u16,
    dns: String,
    routes: String,
    auto_connect: bool,
    relay_running: bool,
}

pub struct Shared {
    inner: Mutex<Inner>,
}

impl Shared {
    pub fn new(port: u16) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(Inner {
                devices: Vec::new(),
                wanted: HashSet::new(),
                started: HashSet::new(),
                last_attempt: HashMap::new(),
                attempts: HashMap::new(),
                port,
                dns: String::new(),
                routes: String::new(),
                auto_connect: true,
                relay_running: false,
            }),
        })
    }

    pub fn snapshot(&self) -> Snapshot {
        let g = self.inner.lock().unwrap();
        Snapshot {
            devices: g.devices.clone(),
            port: g.port,
            dns: g.dns.clone(),
            routes: g.routes.clone(),
            auto_connect: g.auto_connect,
            relay_running: g.relay_running,
        }
    }

    pub fn set_port(&self, port: u16) {
        self.inner.lock().unwrap().port = port;
    }
    pub fn set_dns(&self, v: String) {
        self.inner.lock().unwrap().dns = v;
    }
    pub fn set_routes(&self, v: String) {
        self.inner.lock().unwrap().routes = v;
    }
    pub fn set_auto_connect(&self, v: bool) {
        self.inner.lock().unwrap().auto_connect = v;
    }
    pub fn set_relay_running(&self, v: bool) {
        self.inner.lock().unwrap().relay_running = v;
    }

    pub fn activate(&self, serial: &str) {
        let mut g = self.inner.lock().unwrap();
        g.wanted.insert(serial.to_string());
        g.last_attempt.remove(serial);
        g.attempts.remove(serial);
    }

    pub fn deactivate(&self, serial: &str) {
        let mut g = self.inner.lock().unwrap();
        g.wanted.remove(serial);
        g.started.remove(serial);
    }

    pub fn is_wanted(&self, serial: &str) -> bool {
        self.inner.lock().unwrap().wanted.contains(serial)
    }

    pub fn mark_started(&self, serial: &str, started: bool, message: &str) {
        let mut g = self.inner.lock().unwrap();
        if started {
            g.started.insert(serial.to_string());
        } else {
            g.started.remove(serial);
        }
        for d in g.devices.iter_mut() {
            if d.serial == serial {
                d.started = started;
                d.message = message.to_string();
            }
        }
    }

    pub fn set_message(&self, serial: &str, message: &str) {
        let mut g = self.inner.lock().unwrap();
        for d in g.devices.iter_mut() {
            if d.serial == serial {
                d.message = message.to_string();
            }
        }
    }
}

pub fn spawn_supervisor(shared: Arc<Shared>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || loop {
        tick(&shared);
        std::thread::sleep(Duration::from_secs(2));
    })
}

fn backoff_delay(attempts: u32) -> Duration {
    let secs = ((attempts + 1) * 5).min(30) as u64;
    Duration::from_secs(secs)
}

fn tick(shared: &Arc<Shared>) {
    let found = match adb::list_devices() {
        Ok(d) => d,
        Err(e) => {
            log::warn!("Supervisor: no se pudo listar dispositivos: {}", e);
            return;
        }
    };

    // Actualiza la lista pública de dispositivos.
    {
        let mut g = shared.inner.lock().unwrap();
        let mut next: Vec<DeviceInfo> = Vec::new();
        for dev in &found {
            let prev = g.devices.iter().find(|d| d.serial == dev.serial);
            let (android, sdk, message) = match prev {
                Some(p) => (p.android.clone(), p.sdk, p.message.clone()),
                None => (None, None, String::new()),
            };
            next.push(DeviceInfo {
                serial: dev.serial.clone(),
                state: dev.state.clone(),
                model: dev.model.clone(),
                product: dev.product.clone(),
                android,
                sdk,
                wanted: g.wanted.contains(&dev.serial),
                started: g.started.contains(&dev.serial),
                message,
            });
        }
        g.devices = next;
    }

    // Enriquece todos los dispositivos en línea con su versión de Android/SDK (una vez).
    {
        let to_fill: Vec<String> = {
            let g = shared.inner.lock().unwrap();
            g.devices
                .iter()
                .filter(|d| d.state == "device" && d.sdk.is_none())
                .map(|d| d.serial.clone())
                .collect()
        };
        for serial in to_fill {
            let sdk = adb::device_sdk(&serial);
            let android = adb::device_android_version(&serial);
            let mut g = shared.inner.lock().unwrap();
            for d in g.devices.iter_mut() {
                if d.serial == serial {
                    d.sdk = sdk;
                    d.android = android.clone();
                }
            }
        }
    }

    let (wanted, port, dns, routes, auto) = {
        let g = shared.inner.lock().unwrap();
        (g.wanted.clone(), g.port, g.dns.clone(), g.routes.clone(), g.auto_connect)
    };
    if !auto {
        return;
    }

    for serial in &wanted {
        let online = found.iter().any(|d| &d.serial == serial && d.is_online());
        if !online {
            let was_started = {
                let mut g = shared.inner.lock().unwrap();
                g.started.remove(serial)
            };
            if was_started {
                log::warn!("Supervisor: {} se desconectó; se reintentará al volver", serial);
            }
            shared.set_message(serial, "desconectado por adb, esperando reconexión…");
            continue;
        }

        // Enriquece con versión de Android/SDK si aún no los tenemos.
        {
            let needs = {
                let g = shared.inner.lock().unwrap();
                g.devices.iter().any(|d| &d.serial == serial && d.sdk.is_none())
            };
            if needs {
                let sdk = adb::device_sdk(serial);
                let android = adb::device_android_version(serial);
                let mut g = shared.inner.lock().unwrap();
                for d in g.devices.iter_mut() {
                    if &d.serial == serial {
                        d.sdk = sdk;
                        d.android = android.clone();
                    }
                }
            }
        }

        let already = shared.inner.lock().unwrap().started.contains(serial);
        if already {
            continue;
        }

        // Backoff entre intentos fallidos.
        {
            let g = shared.inner.lock().unwrap();
            if let (Some(last), Some(n)) = (g.last_attempt.get(serial), g.attempts.get(serial)) {
                if last.elapsed() < backoff_delay(*n) {
                    continue;
                }
            }
        }

        match try_start(shared, serial, port, &dns, &routes) {
            Ok(msg) => {
                log::info!("Supervisor: {}", msg);
                shared.mark_started(serial, true, "cliente iniciado, túnel activo");
            }
            Err(e) => {
                let n = {
                    let mut g = shared.inner.lock().unwrap();
                    let n = {
                        let n = g.attempts.entry(serial.clone()).or_insert(0);
                        *n += 1;
                        *n
                    };
                    g.last_attempt.insert(serial.clone(), Instant::now());
                    n
                };
                shared.set_message(serial, &format!("error (intento {}), reintentando…", n));
                log::error!("Supervisor: {}: {}", serial, e);
            }
        }
    }
}

fn try_start(shared: &Arc<Shared>, serial: &str, port: u16, dns: &str, routes: &str) -> Result<String, String> {
    let ready = adb::ensure_ready(serial, port)?;
    let dns_opt = (!dns.trim().is_empty()).then(|| dns.trim());
    let routes_opt = (!routes.trim().is_empty()).then(|| routes.trim());
    adb::start_client(serial, dns_opt, routes_opt)?;
    let _ = shared;
    Ok(format!("{} iniciado ({})", serial, ready))
}

/// CLI `autorun`: activa todos los dispositivos que vayan apareciendo.
pub fn activate_all_discovered(shared: &Arc<Shared>) {
    if let Ok(devs) = adb::list_devices() {
        for d in devs {
            if d.is_online() {
                shared.activate(&d.serial);
            }
        }
    }
}
