use chrono::Local;
use log::*;
use std::collections::VecDeque;
use std::io::{self, Write};
use std::sync::Mutex;

static LOGGER: SimpleLogger = SimpleLogger;
const THRESHOLD: LevelFilter = LevelFilter::Info;

/// Últimas líneas de log, para pintarlas en la GUI.
pub static LOG_LINES: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
const MAX_LINES: usize = 500;

pub fn push_line(line: String) {
    if let Ok(mut q) = LOG_LINES.lock() {
        q.push_back(line);
        while q.len() > MAX_LINES {
            q.pop_front();
        }
    }
}

pub fn snapshot() -> Vec<String> {
    LOG_LINES
        .lock()
        .map(|q| q.iter().cloned().collect())
        .unwrap_or_default()
}

pub struct SimpleLogger;

/// Solo nuestros targets: sin esto, winit/zbus (eframe) inundan el log de la GUI.
fn target_allowed(target: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "gnirehtet",
        "relaylib",
        "Main",
        "Relay",
        "TunnelServer",
        "TcpConnection",
        "UdpConnection",
        "Client",
        "Router",
        "Packetizer",
    ];
    PREFIXES.iter().any(|p| target.starts_with(p))
}

impl Log for SimpleLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= THRESHOLD && target_allowed(metadata.target())
    }

    fn log(&self, record: &Record) {
        if self.enabled(record.metadata()) {
            let date = Local::now();
            let formatted_date = date.format("%Y-%m-%d %H:%M:%S%.3f");
            let msg = format!(
                "{} {} {}: {}",
                formatted_date,
                record.level(),
                record.target(),
                record.args()
            );
            if record.level() == Level::Error {
                eprintln!("{}", msg);
            } else {
                println!("{}", msg);
            }
            push_line(msg);
        }
    }

    fn flush(&self) {
        let _ = io::stdout().flush();
        let _ = io::stderr().flush();
    }
}

pub fn init() -> Result<(), SetLoggerError> {
    set_max_level(THRESHOLD);
    set_logger(&LOGGER)
}
