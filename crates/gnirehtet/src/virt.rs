//! PC virtual adapter: a TUN/Wintun interface `10.0.0.3/24`.
//!
//! The phone listens on `10.0.0.2` (its VpnService address). With the route
//! `10.0.0.0/24` pointing at this interface, any program on the PC can
//! access the phone (pings, servers running on the phone at 10.0.0.2)
//! even with no Wi-Fi or mobile data on the phone: traffic goes over the USB cable
//! (adb tunnel + relay), just like the phone's Internet access.
//!
//! Needs privileges: root/CAP_NET_ADMIN on Linux, administrator when
//! installing the Wintun driver on Windows (first time).

use std::sync::mpsc;
use std::thread;

pub const PC_IP: &str = "10.0.0.3";
pub const PHONE_IP: &str = "10.0.0.2";
pub const SUBNET: &str = "10.0.0.0/24";

/// Canales hacia/desde el relay:
/// - `to_relay`: packets read from the virtual adapter (PC -> phone)
/// - `from_relay`: packets from the phone destined to the PC's virtual IP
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
        Err("virtual adapter not supported on this system".into())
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
                log::debug!("virt({}): channel closed", label2);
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
        .map_err(|e| format!("could not run {}: {}", program, e))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{} {} failed ({})", program, args.join(" "), status))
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
        .map_err(|e| format!("could not open /dev/net/tun: {} (permission denied?)", e))?;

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
                "TUNSETIFF failed ({}): needs root or CAP_NET_ADMIN (try sudo)",
                std::io::Error::last_os_error()
            ));
        }
    }

    // Addressing and route (iproute2). If the interface already existed, the error is tolerated.
    let _ = run_cmd("ip", &["addr", "flush", "dev", TUN_NAME]);
    run_cmd("ip", &["addr", "add", &format!("{}/24", PC_IP), "dev", TUN_NAME])?;
    run_cmd("ip", &["link", "set", "dev", TUN_NAME, "up"])?;
    let _ = run_cmd("ip", &["route", "del", SUBNET, "dev", TUN_NAME]);
    run_cmd("ip", &["route", "add", SUBNET, "dev", TUN_NAME])?;

    log::info!("Virtual adapter {} created: {} (phone at {})", TUN_NAME, PC_IP, PHONE_IP);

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
        .map_err(|e| format!("could not run {}: {}", program, e))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{} {} failed ({})", program, args.join(" "), status))
    }
}

#[cfg(target_os = "windows")]
fn start_virt_windows() -> Result<VirtChannels, String> {
    use std::sync::Arc;

    const ADAPTER_NAME: &str = "gnirehtet";
    // Stable GUID so Windows reuses the same interface between runs.
    let guid = u128::from_ne_bytes([
        0x3f, 0x9a, 0x71, 0x2c, 0x8e, 0x4d, 0x11, 0xed, 0x9a, 0x5c, 0x3a, 0x7d, 0x21, 0xf0, 0x6b, 0x44,
    ]);

    // wintun.dll (WireGuard's signed driver) next to the exe if present; otherwise system search.
    let wintun = unsafe {
        let beside_exe = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("wintun.dll")));
        match beside_exe {
            Some(path) if path.exists() => wintun::load_from_path(path.to_str().unwrap_or("wintun.dll")),
            _ => wintun::load(),
        }
    }
    .map_err(|e| format!("could not load wintun.dll: {} (it must sit next to gnirehtet.exe)", e))?;

    let adapter = match wintun::Adapter::open(&wintun, ADAPTER_NAME) {
        Ok(a) => a,
        Err(_) => wintun::Adapter::create(&wintun, "gnirehtet", ADAPTER_NAME, Some(guid))
            .map_err(|e| format!("Adapter::create Wintun: {:?} (running as administrator?)", e))?,
    };
    let session = Arc::new(
        adapter
            .start_session(wintun::MIN_RING_CAPACITY)
            .map_err(|e| format!("start_session Wintun: {:?}", e))?,
    );
    // The adapter must live as long as the process (sessions hang off it).
    std::mem::forget(adapter);

    // IP + route toward the phone. Needs administrator the first time.
    let _ = run_cmd("netsh", &["interface", "ipv4", "delete", "address", &format!("name={}", ADAPTER_NAME), PC_IP]);
    run_cmd("netsh", &["interface", "ipv4", "set", "address", &format!("name={}", ADAPTER_NAME), "static", PC_IP, "255.255.255.0"])?;
    let _ = run_cmd("netsh", &["interface", "ipv4", "delete", "route", SUBNET, "interface=gnirehtet"]);
    run_cmd("netsh", &["interface", "ipv4", "add", "route", SUBNET, &format!("interface={}", ADAPTER_NAME)])?;

    log::info!("Wintun virtual adapter {} created: {} (phone at {})", ADAPTER_NAME, PC_IP, PHONE_IP);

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
