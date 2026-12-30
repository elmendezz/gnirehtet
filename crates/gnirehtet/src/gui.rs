//! GUI de escritorio (egui/eframe, Rust puro): dispositivos adb, conexión
//! automática con reconexión (supervisor), relay integrado y log en vivo.

use crate::adb;
use crate::logger;
use crate::supervisor::{spawn_supervisor, Shared};
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq)]
enum Op {
    Install,
    Start,
    Stop,
    Restart,
}

pub struct GuiApp {
    shared: Arc<Shared>,
    port_text: String,
    dns_text: String,
    routes_text: String,
    auto_connect: bool,
    show_logs: bool,
    virt: bool,
}

impl GuiApp {
    pub fn new(shared: Arc<Shared>) -> Self {
        Self {
            shared,
            port_text: "31416".to_string(),
            dns_text: String::new(),
            routes_text: String::new(),
            auto_connect: true,
            show_logs: true,
            virt: false,
        }
    }

    fn spawn_relay(&self) {
        let port: u16 = self.port_text.trim().parse().unwrap_or(31416);
        let shared = self.shared.clone();
        let virt = self.virt;
        shared.set_port(port);
        std::thread::spawn(move || {
            shared.set_relay_running(true);
            log::info!("Relay escuchando en el puerto {}…", port);
            let result = if virt {
                match crate::virt::start_virt() {
                    Ok(ch) => {
                        log::info!("Adaptador virtual activo: acceso PC -> teléfono en {}", crate::virt::PHONE_IP);
                        relaylib::relay_with_virt(port, ch.to_relay, ch.from_relay)
                    }
                    Err(e) => {
                        log::error!("Adaptador virtual no disponible: {} (sigo sin él)", e);
                        relaylib::relay(port)
                    }
                }
            } else {
                relaylib::relay(port)
            };
            match result {
                Ok(()) => log::info!("Relay detenido"),
                Err(e) => log::error!("Relay detenido con error: {}", e),
            }
            shared.set_relay_running(false);
        });
    }

    fn run_op(&self, serial: String, op: Op) {
        let shared = self.shared.clone();
        let port = shared.snapshot().port;
        let dns = self.dns_text.clone();
        let routes = self.routes_text.clone();
        std::thread::spawn(move || {
            let name = match op {
                Op::Install => "instalar",
                Op::Start => "iniciar",
                Op::Stop => "detener",
                Op::Restart => "reiniciar",
            };
            log::info!("{}: {}…", name, serial);
            let result: Result<String, String> = (|| {
                match op {
                    Op::Install => {
                        let legacy = adb::is_legacy_sdk(adb::device_sdk(&serial));
                        adb::install_apk(&serial, legacy)
                    }
                    Op::Start => {
                        shared.activate(&serial);
                        adb::ensure_ready(&serial, port)?;
                        adb::start_client(
                            &serial,
                            (!dns.trim().is_empty()).then(|| dns.trim()),
                            (!routes.trim().is_empty()).then(|| routes.trim()),
                        )
                    }
                    Op::Stop => {
                        shared.deactivate(&serial);
                        adb::stop_client(&serial)
                    }
                    Op::Restart => {
                        adb::stop_client(&serial).ok();
                        std::thread::sleep(Duration::from_millis(400));
                        adb::ensure_ready(&serial, port)?;
                        adb::start_client(
                            &serial,
                            (!dns.trim().is_empty()).then(|| dns.trim()),
                            (!routes.trim().is_empty()).then(|| routes.trim()),
                        )
                    }
                }
            })();
            match result {
                Ok(out) => {
                    let started = matches!(op, Op::Install | Op::Start | Op::Restart) && op != Op::Install;
                    shared.mark_started(&serial, started, &format!("{} ok", name));
                    if !out.trim().is_empty() {
                        log::info!("{} {}: {}", serial, name, out.trim().lines().last().unwrap_or(""));
                    }
                }
                Err(e) => {
                    shared.set_message(&serial, &format!("error al {}: {}", name, e));
                    log::error!("{} {}: {}", serial, name, e);
                }
            }
        });
    }
}

impl eframe::App for GuiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(500));
        let snap = self.shared.snapshot();
        let lines = logger::snapshot();
        let last_line = lines.len();

        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Gnirehtet · elmendezz");
                ui.label("reverse tethering por adb (Rust)");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if snap.relay_running {
                        ui.label(egui::RichText::new("relay: activo").color(egui::Color32::from_rgb(80, 200, 120)));
                    } else {
                        ui.label(egui::RichText::new("relay: detenido").color(egui::Color32::from_rgb(230, 120, 90)));
                    }
                });
            });
        });

        if self.show_logs {
            egui::TopBottomPanel::bottom("logs").resizable(true).default_height(190.0).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Registro").strong());
                    if ui.button("Limpiar").clicked() {
                        if let Ok(mut q) = logger::LOG_LINES.lock() {
                            q.clear();
                        }
                    }
                });
                egui::ScrollArea::vertical().stick_to_bottom(true).max_height(160.0).show(ui, |ui| {
                    for line in &lines {
                        ui.label(egui::RichText::new(line).monospace().size(11.0));
                    }
                });
                let _ = last_line;
            });
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Puerto del relay:");
                if ui.text_edit_singleline(&mut self.port_text).changed() {
                    if let Ok(p) = self.port_text.trim().parse::<u16>() {
                        self.shared.set_port(p);
                    }
                }
                if ui.button("Reiniciar relay").clicked() {
                    log::warn!("El relay en curso sigue en su puerto; reinicia la app para cambiarlo");
                }
                ui.checkbox(&mut self.auto_connect, "auto-conexión / reconexión");
                ui.checkbox(&mut self.virt, "adaptador virtual (PC accede al teléfono en 10.0.0.2)");
                if ui.button("Ocultar registro").clicked() {
                    self.show_logs = !self.show_logs;
                }
            });
            ui.horizontal(|ui| {
                ui.label("DNS:");
                if ui.text_edit_singleline(&mut self.dns_text).changed() {
                    self.shared.set_dns(self.dns_text.clone());
                }
                ui.label("(vacío = 8.8.8.8)");
            });
            ui.horizontal(|ui| {
                ui.label("Rutas:");
                if ui.text_edit_singleline(&mut self.routes_text).changed() {
                    self.shared.set_routes(self.routes_text.clone());
                }
                ui.label("(vacío = todo el tráfico)");
            });

            ui.separator();
            ui.label(egui::RichText::new("Dispositivos adb").strong());
            ui.label("Pulsa «Conectar» en un dispositivo y el supervisor lo mantendrá conectado: instala la app correcta (moderna/legacy según su Android), abre el túnel y reconecta tras cortes de cable o adb.");
            ui.separator();

            if snap.devices.is_empty() {
                ui.label("Sin dispositivos. Conecta uno por USB con depuración adb activada…");
            }
            for dev in &snap.devices {
                let serial = dev.serial.clone();
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        let color = if dev.state == "device" {
                            egui::Color32::from_rgb(80, 200, 120)
                        } else {
                            egui::Color32::from_rgb(230, 140, 90)
                        };
                        ui.label(egui::RichText::new("●").color(color));
                        ui.label(egui::RichText::new(&dev.serial).monospace().strong());
                        ui.label(&dev.model);
                        if let Some(v) = &dev.android {
                            ui.label(format!("Android {}", v));
                        }
                        if let Some(sdk) = dev.sdk {
                            ui.label(format!("API {} ({})", sdk, if sdk < 26 { "legacy" } else { "moderna" }));
                        }
                        ui.label(&dev.state);
                    });
                    ui.horizontal(|ui| {
                        if dev.wanted {
                            ui.label(egui::RichText::new("auto: activado").color(egui::Color32::from_rgb(80, 200, 120)));
                        }
                        if dev.started {
                            ui.label(egui::RichText::new("cliente iniciado").color(egui::Color32::from_rgb(80, 200, 120)));
                        }
                        if !dev.message.is_empty() {
                            ui.label(&dev.message);
                        }
                    });
                    ui.horizontal(|ui| {
                        let enabled = dev.state == "device";
                        if ui.add_enabled(enabled, egui::Button::new("Conectar")).clicked() {
                            self.run_op(serial.clone(), Op::Start);
                        }
                        if ui.add_enabled(enabled, egui::Button::new("Instalar app")).clicked() {
                            self.run_op(serial.clone(), Op::Install);
                        }
                        if ui.add_enabled(enabled, egui::Button::new("Reiniciar")).clicked() {
                            self.run_op(serial.clone(), Op::Restart);
                        }
                        if ui.add_enabled(enabled, egui::Button::new("Detener")).clicked() {
                            self.run_op(serial.clone(), Op::Stop);
                        }
                    });
                });
            }
        });

        // Aplica el checkbox a la sesión del supervisor.
        if self.auto_connect != snap.auto_connect {
            self.shared.set_auto_connect(self.auto_connect);
        }
    }
}

pub fn run_gui(port: u16, virt: bool) -> Result<(), Box<dyn std::error::Error>> {
    let shared = Shared::new(port);
    let _supervisor = spawn_supervisor(shared.clone());
    let mut app = GuiApp::new(shared.clone());
    app.virt = virt;
    app.spawn_relay();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1000.0, 700.0])
            .with_title("Gnirehtet · elmendezz"),
        ..Default::default()
    };
    Ok(eframe::run_native("Gnirehtet · elmendezz", options, Box::new(move |_cc| Ok(Box::new(app))))?)
}
