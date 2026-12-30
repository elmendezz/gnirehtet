//! Adaptador virtual del PC: una interfaz TUN/Wintun `10.0.0.3/24`.
//!
//! El teléfono escucha en `10.0.0.2` (dirección de su VpnService). Con la ruta
//! `10.0.0.0/24` apuntando a esta interfaz, cualquier programa del PC puede
//! acceder al teléfono (pings, servidores que corran en el móvil en 10.0.0.2)
//! aunque el móvil no tenga Wi-Fi ni datos: el tráfico va por el cable USB
//! (túnel adb + relay), igual que el acceso a Internet del teléfono.
//!
//! Requiere privilegios: root/CAP_NET_ADMIN en Linux, administrador al
//! instalar el driver Wintun en Windows (primera vez).

use std::sync::mpsc;
use std::thread;

pub const PC_IP: &str = "10.0.0.3";
pub const PHONE_IP: &str = "10.0.0.2";
pub const SUBNET: &str = "10.0.0.0/24";

/// Canales hacia/desde el relay:
/// - `to_relay`: paquetes leídos del adaptador virtual (PC -> teléfono)
/// - `from_relay`: paquetes del teléfono destinados a la IP virtual del PC
pub struct VirtChannels {
    pub to_relay: mpsc::Receiver<Vec<u8>>,
    pub from_relay: mpsc::Sender<Vec<u8>>,
}

pub fn start_virt() -> Result<VirtChannels, String> {
    #[cfg(target_os = "linux")]
    {
        start_virt_linux()
    }
    #[cfg(target_os = "windows")]
    {
        start_virt_windows()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Err("adaptador virtual no soportado en este sistema".into())
    }
}

fn spawn_bridge<R, W>(mut read_packet: R, write_packet: W, name: &str) -> VirtChannels
where
    R: FnMut() -> Option<Vec<u8>> + Send + 'static,
    W: FnMut(&[u8]) + Send + 'static,
{
    let (to_relay_tx, to_relay_rx) = mpsc::channel::<Vec<u8>>();
    let (from_relay_tx, from_relay_rx) = mpsc::channel::<Vec<u8>>();
    let label = name.to_string();

    thread::spawn(move || loop {
        match read_packet() {
            Some(packet) => {
                if to_relay_tx.send(packet).is_err() {
                    break;
                }
            }
            None => break,
        }
    });

    let mut write_packet = write_packet;
    let label2 = label;
    thread::spawn(move || loop {
        match from_relay_rx.recv() {
            Ok(packet) => write_packet(&packet),
            Err(_) => {
                log::debug!("virt({}): canal cerrado", label2);
                break;
            }
        }
    });

    VirtChannels {
        to_relay: to_relay_rx,
        from_relay: from_relay_tx,
    }
}

#[cfg(target_os = "linux")]
fn run_cmd(program: &str, args: &[&str]) -> Result<(), String> {
    let status = std::process::Command::new(program)
        .args(args)
        .status()
        .map_err(|e| format!("no se pudo ejecutar {}: {}", program, e))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{} {} falló ({})", program, args.join(" "), status))
    }
}

#[cfg(target_os = "linux")]
fn start_virt_linux() -> Result<VirtChannels, String> {
    use std::fs::OpenOptions;
    use std::io::{Read, Write};
    use std::os::unix::io::AsRawFd;

    const TUN_NAME: &str = "gnirehtet0";

    let mut tun = OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/net/tun")
        .map_err(|e| format!("no se pudo abrir /dev/net/tun: {} (¿sin permisos?)", e))?;

    // TUNSETIFF
    unsafe {
        let mut ifr: libc::ifreq = std::mem::zeroed();
        let name = TUN_NAME.as_bytes();
        for (i, &b) in name.iter().enumerate() {
            ifr.ifr_name[i] = b as libc::c_char;
        }
        ifr.ifr_ifru.ifru_flags = (libc::IFF_TUN | libc::IFF_NO_PI) as libc::c_short;
        let rc = libc::ioctl(tun.as_raw_fd(), libc::TUNSETIFF, &ifr);
        if rc != 0 {
            return Err(format!(
                "TUNSETIFF falló ({}): hace falta root o CAP_NET_ADMIN (prueba con sudo)",
                std::io::Error::last_os_error()
            ));
        }
    }

    // Direccionamiento y ruta (iproute2). Si la interfaz ya existía, se tolera el error.
    let _ = run_cmd("ip", &["addr", "flush", "dev", TUN_NAME]);
    run_cmd("ip", &["addr", "add", &format!("{}/24", PC_IP), "dev", TUN_NAME])?;
    run_cmd("ip", &["link", "set", "dev", TUN_NAME, "up"])?;
    let _ = run_cmd("ip", &["route", "del", SUBNET, "dev", TUN_NAME]);
    run_cmd("ip", &["route", "add", SUBNET, "dev", TUN_NAME])?;

    log::info!("Adaptador virtual {} creado: {} (teléfono en {})", TUN_NAME, PC_IP, PHONE_IP);

    let mut reader = tun.try_clone().map_err(|e| e.to_string())?;
    let mut writer = tun;

    Ok(spawn_bridge(
        move || {
            let mut buf = vec![0u8; 65535];
            match reader.read(&mut buf) {
                Ok(0) => None,
                Ok(n) => {
                    buf.truncate(n);
                    Some(buf)
                }
                Err(_) => None,
            }
        },
        move |packet: &[u8]| {
            let _ = writer.write_all(packet);
        },
        TUN_NAME,
    ))
}

#[cfg(target_os = "windows")]
fn run_cmd(program: &str, args: &[&str]) -> Result<(), String> {
    let status = std::process::Command::new(program)
        .args(args)
        .status()
        .map_err(|e| format!("no se pudo ejecutar {}: {}", program, e))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{} {} falló ({})", program, args.join(" "), status))
    }
}

#[cfg(target_os = "windows")]
fn start_virt_windows() -> Result<VirtChannels, String> {
    use std::sync::Arc;

    const ADAPTER_NAME: &str = "gnirehtet";
    // GUID estable para que Windows reutilice la misma interfaz entre ejecuciones.
    let guid = u128::from_ne_bytes([
        0x3f, 0x9a, 0x71, 0x2c, 0x8e, 0x4d, 0x11, 0xed, 0x9a, 0x5c, 0x3a, 0x7d, 0x21, 0xf0, 0x6b, 0x44,
    ]);

    // wintun.dll (driver firmado de WireGuard) junto al exe si existe; si no, búsqueda del sistema.
    let wintun = unsafe {
        let beside_exe = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("wintun.dll")));
        match beside_exe {
            Some(path) if path.exists() => wintun::load_from_path(path.to_str().unwrap_or("wintun.dll")),
            _ => wintun::load(),
        }
    }
    .map_err(|e| format!("no se pudo cargar wintun.dll: {} (debe estar junto a gnirehtet.exe)", e))?;

    let adapter = match wintun::Adapter::open(&wintun, ADAPTER_NAME) {
        Ok(a) => a,
        Err(_) => wintun::Adapter::create(&wintun, "gnirehtet", ADAPTER_NAME, Some(guid))
            .map_err(|e| format!("Adapter::create Wintun: {:?} (¿ejecutando como administrador?)", e))?,
    };
    let session = Arc::new(
        adapter
            .start_session(wintun::MIN_RING_CAPACITY)
            .map_err(|e| format!("start_session Wintun: {:?}", e))?,
    );
    // El adaptador debe vivir lo que viva el proceso (las sesiones cuelgan de él).
    std::mem::forget(adapter);

    // IP + ruta hacia el teléfono. Requiere administrador la primera vez.
    let _ = run_cmd("netsh", &["interface", "ipv4", "delete", "address", &format!("name={}", ADAPTER_NAME), PC_IP]);
    run_cmd("netsh", &["interface", "ipv4", "set", "address", &format!("name={}", ADAPTER_NAME), "static", PC_IP, "255.255.255.0"])?;
    let _ = run_cmd("netsh", &["interface", "ipv4", "delete", "route", SUBNET, "interface=gnirehtet"]);
    run_cmd("netsh", &["interface", "ipv4", "add", "route", SUBNET, &format!("interface={}", ADAPTER_NAME)])?;

    log::info!("Adaptador virtual Wintun {} creado: {} (teléfono en {})", ADAPTER_NAME, PC_IP, PHONE_IP);

    let reader_session = session.clone();
    Ok(spawn_bridge(
        move || {
            reader_session
                .receive_blocking()
                .ok()
                .map(|packet| packet.bytes().to_vec())
        },
        move |packet: &[u8]| {
            if packet.len() > u16::MAX as usize {
                return;
            }
            if let Ok(mut pkt) = session.allocate_send_packet(packet.len() as u16) {
                pkt.bytes_mut().copy_from_slice(packet);
                session.send_packet(pkt);
            }
        },
        ADAPTER_NAME,
    ))
}
