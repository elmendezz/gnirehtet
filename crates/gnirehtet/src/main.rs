/*
 * Basado en Gnirehtet de Genymobile (relay-rust/src/main.rs), bajo Apache License 2.0.
 * Modificado por elmendezz: paquete renombrado a com.elmendezz.gnirehtet, APK moderno y
 * legacy según el SDK del dispositivo, comando `gui` (sin argumentos también abre la GUI)
 * y supervisor de auto-conexión/reconexión compartido entre CLI y GUI.
 */

#[macro_use]
extern crate log;

mod adb;
mod cli_args;
#[cfg(feature = "gui")]
mod gui;
mod logger;
mod supervisor;
mod virt;

use std::process::exit;
use std::thread;
use std::time::Duration;

const TAG: &str = "Main";

trait Command {
    fn command(&self) -> &'static str;
    fn accepted_parameters(&self) -> u8;
    fn description(&self) -> &'static str;
    fn execute(&self, args: &cli_args::CommandLineArguments) -> Result<(), String>;
}

const COMMANDS: &[&dyn Command] = &[
    &GuiCommand,
    &InstallCommand,
    &UninstallCommand,
    &ReinstallCommand,
    &RunCommand,
    &AutorunCommand,
    &StartCommand,
    &AutostartCommand,
    &StopCommand,
    &RestartCommand,
    &TunnelCommand,
    &RelayCommand,
];

struct GuiCommand;
struct InstallCommand;
struct UninstallCommand;
struct ReinstallCommand;
struct RunCommand;
struct AutorunCommand;
struct StartCommand;
struct AutostartCommand;
struct StopCommand;
struct RestartCommand;
struct TunnelCommand;
struct RelayCommand;

fn resolve_serial(serial: Option<&str>) -> Result<String, String> {
    if let Some(s) = serial {
        return Ok(s.to_string());
    }
    let devs = adb::list_devices()?;
    let online: Vec<_> = devs.iter().filter(|d| d.is_online()).collect();
    match online.len() {
        1 => Ok(online[0].serial.clone()),
        0 => Err("no hay ningún dispositivo adb en línea".into()),
        _ => Err(format!(
            "hay {} dispositivos conectados; indica el serial: {}",
            online.len(),
            online.iter().map(|d| d.serial.clone()).collect::<Vec<_>>().join(", ")
        )),
    }
}

impl Command for GuiCommand {
    fn command(&self) -> &'static str { "gui" }
    fn accepted_parameters(&self) -> u8 { cli_args::PARAM_PORT | cli_args::PARAM_VIRT }
    fn description(&self) -> &'static str { "Abre la interfaz gráfica (también es el comportamiento sin argumentos). -v crea el adaptador virtual." }
    fn execute(&self, args: &cli_args::CommandLineArguments) -> Result<(), String> {
        #[cfg(feature = "gui")]
        {
            gui::run_gui(args.port(), args.virt()).map_err(|e| e.to_string())
        }
        #[cfg(not(feature = "gui"))]
        {
            let _ = args;
            Err("esta build no incluye GUI (compila con --features gui)".into())
        }
    }
}

impl Command for InstallCommand {
    fn command(&self) -> &'static str { "install" }
    fn accepted_parameters(&self) -> u8 { cli_args::PARAM_SERIAL }
    fn description(&self) -> &'static str { "Instala el cliente adecuado (moderno/legacy según el SDK) y sale." }
    fn execute(&self, args: &cli_args::CommandLineArguments) -> Result<(), String> {
        let serial = resolve_serial(args.serial())?;
        let legacy = adb::is_legacy_sdk(adb::device_sdk(&serial));
        adb::install_apk(&serial, legacy).map(|_| ())
    }
}

impl Command for UninstallCommand {
    fn command(&self) -> &'static str { "uninstall" }
    fn accepted_parameters(&self) -> u8 { cli_args::PARAM_SERIAL }
    fn description(&self) -> &'static str { "Desinstala el cliente y sale." }
    fn execute(&self, args: &cli_args::CommandLineArguments) -> Result<(), String> {
        let serial = resolve_serial(args.serial())?;
        let pkg = adb::package_for_serial(&serial);
        adb::uninstall_pkg(&serial, pkg).map(|_| ())
    }
}

impl Command for ReinstallCommand {
    fn command(&self) -> &'static str { "reinstall" }
    fn accepted_parameters(&self) -> u8 { cli_args::PARAM_SERIAL }
    fn description(&self) -> &'static str { "Desinstala y vuelve a instalar el cliente." }
    fn execute(&self, args: &cli_args::CommandLineArguments) -> Result<(), String> {
        let serial = resolve_serial(args.serial())?;
        let _ = adb::uninstall_pkg(&serial, adb::package_for_serial(&serial));
        let legacy = adb::is_legacy_sdk(adb::device_sdk(&serial));
        adb::install_apk(&serial, legacy).map(|_| ())
    }
}

impl Command for RunCommand {
    fn command(&self) -> &'static str { "run" }
    fn accepted_parameters(&self) -> u8 {
        cli_args::PARAM_SERIAL | cli_args::PARAM_DNS_SERVERS | cli_args::PARAM_ROUTES | cli_args::PARAM_PORT | cli_args::PARAM_VIRT
    }
    fn description(&self) -> &'static str {
        "Reverse tethering para exactamente un dispositivo, con auto-reconexión (supervisor):\n  \
         instala si hace falta, abre el túnel, arranca el cliente y el relay.\n  \
         Al pulsar Ctrl+C detiene el cliente."
    }
    fn execute(&self, args: &cli_args::CommandLineArguments) -> Result<(), String> {
        let serial = resolve_serial(args.serial())?;
        let shared = supervisor::Shared::new(args.port());
        if let Some(d) = args.dns_servers() { shared.set_dns(d.to_string()); }
        if let Some(r) = args.routes() { shared.set_routes(r.to_string()); }
        shared.activate(&serial);
        let _sup = supervisor::spawn_supervisor(shared);
        let ctrlc_serial = serial.clone();
        ctrlc::set_handler(move || {
            info!(target: TAG, "Interrumpido, deteniendo el cliente…");
            let _ = adb::stop_client(&ctrlc_serial);
            exit(0);
        }).expect("error al instalar el manejador de Ctrl+C");
        cmd_relay(args.port(), args.virt())
    }
}

impl Command for AutorunCommand {
    fn command(&self) -> &'static str { "autorun" }
    fn accepted_parameters(&self) -> u8 { cli_args::PARAM_DNS_SERVERS | cli_args::PARAM_ROUTES | cli_args::PARAM_PORT | cli_args::PARAM_VIRT }
    fn description(&self) -> &'static str {
        "Como `run`, pero para todos los dispositivos que vayan apareciendo, con auto-reconexión."
    }
    fn execute(&self, args: &cli_args::CommandLineArguments) -> Result<(), String> {
        let shared = supervisor::Shared::new(args.port());
        if let Some(d) = args.dns_servers() { shared.set_dns(d.to_string()); }
        if let Some(r) = args.routes() { shared.set_routes(r.to_string()); }
        let _sup = supervisor::spawn_supervisor(shared.clone());
        std::thread::spawn(move || loop {
            supervisor::activate_all_discovered(&shared);
            thread::sleep(Duration::from_secs(2));
        });
        cmd_relay(args.port(), args.virt())
    }
}

impl Command for StartCommand {
    fn command(&self) -> &'static str { "start" }
    fn accepted_parameters(&self) -> u8 {
        cli_args::PARAM_SERIAL | cli_args::PARAM_DNS_SERVERS | cli_args::PARAM_ROUTES | cli_args::PARAM_PORT
    }
    fn description(&self) -> &'static str {
        "Arranca el cliente en el dispositivo y sale (el relay debe estar ya en marcha, p. ej. con `run` o la GUI)."
    }
    fn execute(&self, args: &cli_args::CommandLineArguments) -> Result<(), String> {
        let serial = resolve_serial(args.serial())?;
        adb::ensure_ready(&serial, args.port())?;
        adb::start_client(&serial, args.dns_servers(), args.routes()).map(|_| ())
    }
}

impl Command for AutostartCommand {
    fn command(&self) -> &'static str { "autostart" }
    fn accepted_parameters(&self) -> u8 { cli_args::PARAM_DNS_SERVERS | cli_args::PARAM_ROUTES | cli_args::PARAM_PORT }
    fn description(&self) -> &'static str { "Escucha dispositivos y arranca el cliente en cada uno que aparezca (con reconexión)." }
    fn execute(&self, args: &cli_args::CommandLineArguments) -> Result<(), String> {
        let shared = supervisor::Shared::new(args.port());
        if let Some(d) = args.dns_servers() { shared.set_dns(d.to_string()); }
        if let Some(r) = args.routes() { shared.set_routes(r.to_string()); }
        let _sup = supervisor::spawn_supervisor(shared.clone());
        loop {
            supervisor::activate_all_discovered(&shared);
            thread::sleep(Duration::from_secs(2));
        }
    }
}

impl Command for StopCommand {
    fn command(&self) -> &'static str { "stop" }
    fn accepted_parameters(&self) -> u8 { cli_args::PARAM_SERIAL }
    fn description(&self) -> &'static str { "Detiene el cliente en el dispositivo y sale." }
    fn execute(&self, args: &cli_args::CommandLineArguments) -> Result<(), String> {
        let serial = resolve_serial(args.serial())?;
        adb::stop_client(&serial).map(|_| ())
    }
}

impl Command for RestartCommand {
    fn command(&self) -> &'static str { "restart" }
    fn accepted_parameters(&self) -> u8 {
        cli_args::PARAM_SERIAL | cli_args::PARAM_DNS_SERVERS | cli_args::PARAM_ROUTES | cli_args::PARAM_PORT
    }
    fn description(&self) -> &'static str { "Detiene y vuelve a arrancar el cliente." }
    fn execute(&self, args: &cli_args::CommandLineArguments) -> Result<(), String> {
        let serial = resolve_serial(args.serial())?;
        let _ = adb::stop_client(&serial);
        thread::sleep(Duration::from_millis(400));
        adb::ensure_ready(&serial, args.port())?;
        adb::start_client(&serial, args.dns_servers(), args.routes()).map(|_| ())
    }
}

impl Command for TunnelCommand {
    fn command(&self) -> &'static str { "tunnel" }
    fn accepted_parameters(&self) -> u8 { cli_args::PARAM_SERIAL | cli_args::PARAM_PORT }
    fn description(&self) -> &'static str { "Solo abre el túnel `adb reverse` para el dispositivo." }
    fn execute(&self, args: &cli_args::CommandLineArguments) -> Result<(), String> {
        let serial = resolve_serial(args.serial())?;
        adb::tunnel(&serial, args.port()).map(|_| ())
    }
}

impl Command for RelayCommand {
    fn command(&self) -> &'static str { "relay" }
    fn accepted_parameters(&self) -> u8 { cli_args::PARAM_PORT | cli_args::PARAM_VIRT }
    fn description(&self) -> &'static str { "Arranca solo el servidor relay en esta terminal." }
    fn execute(&self, args: &cli_args::CommandLineArguments) -> Result<(), String> {
        cmd_relay(args.port(), args.virt())
    }
}

fn cmd_relay(port: u16, virt: bool) -> Result<(), String> {
    info!(target: TAG, "Arrancando el relay en el puerto {}…", port);
    if virt {
        match virt::start_virt() {
            Ok(channels) => {
                info!(target: TAG, "Adaptador virtual activo: la PC puede acceder al teléfono en {} (sin red en el móvil)", virt::PHONE_IP);
                relaylib::relay_with_virt(port, channels.to_relay, channels.from_relay)
                    .map_err(|e| format!("relay: {}", e))
            }
            Err(e) => {
                error!(target: TAG, "Adaptador virtual no disponible ({}) — sigo sin él", e);
                relaylib::relay(port).map_err(|e| format!("relay: {}", e))
            }
        }
    } else {
        relaylib::relay(port).map_err(|e| format!("relay: {}", e))
    }
}

fn print_usage() {
    let mut msg = "Syntax: gnirehtet (".to_string();
    msg.push_str(COMMANDS[0].command());
    for command in &COMMANDS[1..] {
        msg.push('|');
        msg.push_str(command.command());
    }
    msg.push_str(") ...\n  Sin argumentos se abre la GUI.\n");
    for &command in COMMANDS {
        msg.push('\n');
        append_command_usage(&mut msg, command);
    }
    eprint!("{}", msg);
}

fn append_command_usage(msg: &mut String, command: &dyn Command) {
    msg.push_str("  gnirehtet ");
    msg.push_str(command.command());
    let accepted_parameters = command.accepted_parameters();
    if (accepted_parameters & cli_args::PARAM_SERIAL) != 0 {
        msg.push_str(" [serial]");
    }
    if (accepted_parameters & cli_args::PARAM_DNS_SERVERS) != 0 {
        msg.push_str(" [-d DNS[,DNS2,...]]");
    }
    if (accepted_parameters & cli_args::PARAM_PORT) != 0 {
        msg.push_str(" [-p PORT]");
    }
    if (accepted_parameters & cli_args::PARAM_ROUTES) != 0 {
        msg.push_str(" [-r ROUTE[,ROUTE2,...]]");
    }
    if (accepted_parameters & cli_args::PARAM_VIRT) != 0 {
        msg.push_str(" [-v]");
    }
    msg.push('\n');
    for desc_line in command.description().split('\n') {
        msg.push_str("      ");
        msg.push_str(desc_line);
        msg.push('\n');
    }
}

fn print_command_usage(command: &dyn Command) {
    let mut msg = String::new();
    append_command_usage(&mut msg, command);
    eprint!("{}", msg);
}

fn main() {
    logger::init().unwrap();
    let mut args = std::env::args();
    let _ = args.next(); // binario

    let command_name = match args.next() {
        Some(c) => c,
        None => {
            // Sin argumentos: GUI.
            #[cfg(feature = "gui")]
            if let Err(e) = gui::run_gui(cli_args::DEFAULT_PORT, false) {
                error!(target: TAG, "GUI: {}", e);
                exit(3);
            }
            #[cfg(not(feature = "gui"))]
            {
                print_usage();
                return;
            }
            #[cfg(feature = "gui")]
            return;
        }
    };

    let command = COMMANDS.iter().find(|&&c| c.command() == command_name);
    match command {
        Some(&command) => {
            let arguments = cli_args::CommandLineArguments::parse(command.accepted_parameters(), args.collect());
            match arguments {
                Ok(arguments) => {
                    if let Err(err) = command.execute(&arguments) {
                        error!(target: TAG, "Error de ejecución: {}", err);
                        exit(3);
                    }
                }
                Err(err) => {
                    error!(target: TAG, "{}", err);
                    print_command_usage(command);
                    exit(2);
                }
            }
        }
        None => {
            if command_name == "rt" {
                error!(target: TAG, "El comando 'rt' pasó a llamarse 'run'. Prueba 'gnirehtet run'.");
                print_command_usage(&RunCommand);
            } else if command_name == "--help" || command_name == "-h" || command_name == "help" {
                print_usage();
            } else {
                error!(target: TAG, "Comando desconocido: {}", command_name);
                print_usage();
            }
            exit(1);
        }
    }
}
