/*
 * Based on Genymobile's Gnirehtet (relay-rust/src/main.rs), under the Apache License 2.0.
 * Modified by elmendezz: package renamed to com.elmendezz.gnirehtet, modern and
 * legacy APK chosen by device SDK, `gui` command (no arguments also opens the GUI)
 * and an auto-connect/reconnect supervisor shared by CLI and GUI.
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
        0 => Err("no adb device is online".into()),
        _ => Err(format!(
            "there are {} connected devices; specify the serial: {}",
            online.len(),
            online.iter().map(|d| d.serial.clone()).collect::<Vec<_>>().join(", ")
        )),
    }
}

impl Command for GuiCommand {
    fn command(&self) -> &'static str { "gui" }
    fn accepted_parameters(&self) -> u8 { cli_args::PARAM_PORT | cli_args::PARAM_VIRT }
    fn description(&self) -> &'static str { "Open the graphical interface (also the behavior with no arguments). -v creates the virtual adapter." }
    fn execute(&self, args: &cli_args::CommandLineArguments) -> Result<(), String> {
        #[cfg(feature = "gui")]
        {
            gui::run_gui(args.port(), args.virt()).map_err(|e| e.to_string())
        }
        #[cfg(not(feature = "gui"))]
        {
            let _ = args;
            Err("this build does not include the GUI (compile with --features gui)".into())
        }
    }
}

impl Command for InstallCommand {
    fn command(&self) -> &'static str { "install" }
    fn accepted_parameters(&self) -> u8 { cli_args::PARAM_SERIAL }
    fn description(&self) -> &'static str { "Install the right client (modern/legacy by SDK) and exit." }
    fn execute(&self, args: &cli_args::CommandLineArguments) -> Result<(), String> {
        let serial = resolve_serial(args.serial())?;
        let legacy = adb::is_legacy_sdk(adb::device_sdk(&serial));
        adb::install_apk(&serial, legacy).map(|_| ())
    }
}

impl Command for UninstallCommand {
    fn command(&self) -> &'static str { "uninstall" }
    fn accepted_parameters(&self) -> u8 { cli_args::PARAM_SERIAL }
    fn description(&self) -> &'static str { "Uninstall the client and exit." }
    fn execute(&self, args: &cli_args::CommandLineArguments) -> Result<(), String> {
        let serial = resolve_serial(args.serial())?;
        let pkg = adb::package_for_serial(&serial);
        adb::uninstall_pkg(&serial, pkg).map(|_| ())
    }
}

impl Command for ReinstallCommand {
    fn command(&self) -> &'static str { "reinstall" }
    fn accepted_parameters(&self) -> u8 { cli_args::PARAM_SERIAL }
    fn description(&self) -> &'static str { "Uninstall and reinstall the client." }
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
        "Reverse tethering for exactly one device, with auto-reconnect (supervisor):\n  \
         installs when needed, opens the tunnel, starts the client and the relay.\n  \
         On Ctrl+C it stops the client."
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
            info!(target: TAG, "Interrupted, stopping the client…");
            let _ = adb::stop_client(&ctrlc_serial);
            exit(0);
        }).expect("failed to install the Ctrl+C handler");
        cmd_relay(args.port(), args.virt())
    }
}

impl Command for AutorunCommand {
    fn command(&self) -> &'static str { "autorun" }
    fn accepted_parameters(&self) -> u8 { cli_args::PARAM_DNS_SERVERS | cli_args::PARAM_ROUTES | cli_args::PARAM_PORT | cli_args::PARAM_VIRT }
    fn description(&self) -> &'static str {
        "Like `run`, but for every device that shows up, with auto-reconnect."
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
        "Start the client on the device and exit (the relay must already be running, e.g. with `run` or the GUI)."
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
    fn description(&self) -> &'static str { "Watch for devices and start the client on each one that appears (with reconnect)." }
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
    fn description(&self) -> &'static str { "Stop the client on the device and exit." }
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
    fn description(&self) -> &'static str { "Stop and start the client again." }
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
    fn description(&self) -> &'static str { "Only open the `adb reverse` tunnel for the device." }
    fn execute(&self, args: &cli_args::CommandLineArguments) -> Result<(), String> {
        let serial = resolve_serial(args.serial())?;
        adb::tunnel(&serial, args.port()).map(|_| ())
    }
}

impl Command for RelayCommand {
    fn command(&self) -> &'static str { "relay" }
    fn accepted_parameters(&self) -> u8 { cli_args::PARAM_PORT | cli_args::PARAM_VIRT }
    fn description(&self) -> &'static str { "Start only the relay server in this terminal." }
    fn execute(&self, args: &cli_args::CommandLineArguments) -> Result<(), String> {
        cmd_relay(args.port(), args.virt())
    }
}

fn cmd_relay(port: u16, virt: bool) -> Result<(), String> {
    info!(target: TAG, "Starting the relay on port {}…", port);
    if virt {
        match virt::start_virt() {
            Ok(channels) => {
                info!(target: TAG, "Virtual adapter active: the PC can access the phone at {} (with no network on the phone)", virt::PHONE_IP);
                relaylib::relay_with_virt(port, channels.to_relay, channels.from_relay)
                    .map_err(|e| format!("relay: {}", e))
            }
            Err(e) => {
                error!(target: TAG, "Virtual adapter unavailable ({}) — continuing without it", e);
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
    msg.push_str(") ...\n  With no arguments it opens the GUI.\n");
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
            // No arguments: GUI.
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
                        error!(target: TAG, "Execution error: {}", err);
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
                error!(target: TAG, "The 'rt' command was renamed to 'run'. Try 'gnirehtet run'.");
                print_command_usage(&RunCommand);
            } else if command_name == "--help" || command_name == "-h" || command_name == "help" {
                print_usage();
            } else {
                error!(target: TAG, "Unknown command: {}", command_name);
                print_usage();
            }
            exit(1);
        }
    }
}
