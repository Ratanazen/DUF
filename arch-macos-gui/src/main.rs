//! Arch Linux & macOS DFU System Diagnostics GUI (Rust / eframe + egui)
//! Strictly read-only: never formats disks, never restores devices, never bypasses Activation Lock.

mod system;

use eframe::egui;
use system::{collect_full_snapshot, FullSystemSnapshot};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Overview,
    AboutMac,
    UsbDfu,
    Storage,
    Recovery,
}

struct SystemShowApp {
    tab: Tab,
    dark_mode: bool,
    snapshot: FullSystemSnapshot,
}

impl SystemShowApp {
    fn new() -> Self {
        Self {
            tab: Tab::Overview,
            dark_mode: true,
            snapshot: collect_full_snapshot(),
        }
    }

    fn refresh(&mut self) {
        self.snapshot = collect_full_snapshot();
    }
}

impl eframe::App for SystemShowApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.set_visuals(if self.dark_mode {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        });

        // Top Bar
        egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.heading("Arch Linux & macOS DFU System Inspector");
                ui.separator();
                ui.colored_label(egui::Color32::from_rgb(48, 209, 88), "MODE: READ-ONLY");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Refresh All").clicked() {
                        self.refresh();
                    }
                    if ui.button(if self.dark_mode { "Light Theme" } else { "Dark Theme" }).clicked() {
                        self.dark_mode = !self.dark_mode;
                    }
                });
            });
            ui.add_space(4.0);
        });

        // Left Navigation Sidebar
        egui::SidePanel::left("sidebar").resizable(false).default_width(210.0).show(ctx, |ui| {
            ui.add_space(8.0);
            ui.label(egui::RichText::new("NAVIGATION").small().strong());
            ui.add_space(4.0);

            for (tab, label) in [
                (Tab::Overview, "System Overview"),
                (Tab::AboutMac, "About Target Mac"),
                (Tab::UsbDfu, "USB & DFU Monitor"),
                (Tab::Storage, "Storage (Read-Only)"),
                (Tab::Recovery, "Recovery & Policies"),
            ] {
                if ui.selectable_label(self.tab == tab, label).clicked() {
                    self.tab = tab;
                }
            }

            ui.separator();
            ui.add_space(6.0);
            let dfu_color = if self.snapshot.dfu.dfu_usb_present {
                egui::Color32::from_rgb(48, 209, 88)
            } else {
                egui::Color32::from_rgb(255, 159, 10)
            };
            ui.colored_label(
                dfu_color,
                if self.snapshot.dfu.dfu_usb_present {
                    "DFU: Connected (05ac:1227)"
                } else if self.snapshot.dfu.recovery_usb_present {
                    "Recovery: Connected (05ac:1281)"
                } else {
                    "DFU: Not Connected"
                },
            );

            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.add_space(6.0);
                ui.colored_label(
                    egui::Color32::from_rgb(255, 69, 58),
                    "Activation Lock Bypass: NOT SUPPORTED",
                );
                ui.label(egui::RichText::new(format!("Host: {}", self.snapshot.host.distro)).small());
            });
        });

        // Main Content Area
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| match self.tab {
                Tab::Overview => self.render_overview(ui),
                Tab::AboutMac => self.render_about_mac(ui),
                Tab::UsbDfu => self.render_usb_dfu(ui),
                Tab::Storage => self.render_storage(ui),
                Tab::Recovery => self.render_recovery(ui),
            });
        });
    }
}

impl SystemShowApp {
    fn render_overview(&self, ui: &mut egui::Ui) {
        let h = &self.snapshot.host;
        ui.heading("Host System Information (Arch Linux)");
        ui.add_space(6.0);

        egui::Grid::new("host_grid").striped(true).num_columns(2).show(ui, |ui| {
            ui.strong("Distribution:");
            ui.label(format!("{} (Arch={})", h.distro, h.is_arch));
            ui.end_row();

            ui.strong("Hostname:");
            ui.label(&h.hostname);
            ui.end_row();

            ui.strong("Kernel / Arch:");
            ui.label(format!("{} ({})", h.kernel, h.arch));
            ui.end_row();

            ui.strong("CPU:");
            ui.label(format!("{} ({} threads)", h.cpu_model, h.cpu_cores));
            ui.end_row();

            ui.strong("Memory:");
            ui.label(format!("{:.2} GiB available / {:.2} GiB total", h.mem_avail_gib, h.mem_total_gib));
            ui.end_row();

            ui.strong("Uptime:");
            ui.label(&h.uptime);
            ui.end_row();
        });

        let used_ratio = if h.mem_total_gib > 0.0 {
            ((h.mem_total_gib - h.mem_avail_gib) / h.mem_total_gib).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        ui.add_space(6.0);
        ui.add(egui::ProgressBar::new(used_ratio).text(format!("RAM Usage: {:.0}%", used_ratio * 100.0)));

        ui.add_space(14.0);
        ui.heading("DFU & Build Toolchain Status");
        egui::Grid::new("stack_grid").striped(true).num_columns(3).show(ui, |ui| {
            for t in &self.snapshot.stack {
                ui.strong(&t.name);
                ui.colored_label(
                    if t.installed { egui::Color32::from_rgb(48, 209, 88) } else { egui::Color32::from_rgb(255, 69, 58) },
                    if t.installed { "OK" } else { "MISSING" },
                );
                ui.monospace(&t.version);
                ui.end_row();
            }
        });

        ui.add_space(14.0);
        ui.heading("Filesystem Space (df -h)");
        ui.monospace(&h.disk_summary);
    }

    fn render_about_mac(&self, ui: &mut egui::Ui) {
        let d = &self.snapshot.dfu;
        ui.heading("About Target Mac — Mac mini (M1, 2020)");
        ui.add_space(6.0);

        egui::Grid::new("mac_grid").striped(true).num_columns(2).show(ui, |ui| {
            ui.strong("Target Model:");
            ui.label("Mac mini (M1, 2020) — Macmini9,1");
            ui.end_row();

            ui.strong("Chip / Board:");
            ui.label("Apple M1 (t8103) · j274ap · CPID 0x8103 · BDID 0x22");
            ui.end_row();

            ui.strong("Live DFU Status:");
            ui.label(&d.message);
            ui.end_row();

            ui.strong("Detected Product (irecovery -q):");
            ui.monospace(d.product.as_deref().unwrap_or("Not connected"));
            ui.end_row();

            ui.strong("Detected CPID / BDID / MODE:");
            ui.monospace(format!(
                "{} / {} / {}",
                d.cpid.as_deref().unwrap_or("-"),
                d.bdid.as_deref().unwrap_or("-"),
                d.mode.as_deref().unwrap_or("-")
            ));
            ui.end_row();

            ui.strong("libirecovery Macmini9,1 Table:");
            ui.colored_label(
                if d.libirecovery_has_macmini9_1 {
                    egui::Color32::from_rgb(48, 209, 88)
                } else {
                    egui::Color32::from_rgb(255, 159, 10)
                },
                if d.libirecovery_has_macmini9_1 {
                    "VERIFIED in installed libirecovery"
                } else {
                    "Not verified in /usr/local/lib/libirecovery-1.0.so"
                },
            );
            ui.end_row();
        });

        ui.add_space(12.0);
        ui.group(|ui| {
            ui.strong("Mac mini M1 (2020) DFU Entry Steps:");
            ui.label("1. Unplug power cord for 10 seconds.");
            ui.label("2. Connect a data-capable USB-C cable to the LEFTMOST Thunderbolt/USB-C port (closest to Ethernet).");
            ui.label("3. Hold the power button while reconnecting power; hold ~3 seconds until amber light appears, then release.");
        });
    }

    fn render_usb_dfu(&self, ui: &mut egui::Ui) {
        ui.heading("Connected USB Devices (lsusb — Read-Only)");
        ui.add_space(6.0);

        for dev in &self.snapshot.usb_devices {
            ui.horizontal(|ui| {
                let color = if dev.is_apple {
                    egui::Color32::from_rgb(48, 209, 88)
                } else {
                    ui.visuals().text_color()
                };
                ui.colored_label(color, format!("[{}]", dev.mode));
                ui.monospace(&dev.raw);
            });
        }

        ui.add_space(14.0);
        ui.heading("USB Topology (lsusb -t)");
        ui.monospace(&self.snapshot.usb_topology);
    }

    fn render_storage(&self, ui: &mut egui::Ui) {
        ui.heading("Block Devices (lsblk — Strictly Read-Only)");
        ui.colored_label(
            egui::Color32::from_rgb(255, 159, 10),
            "Read-only reference view. This application never formats, partitions, or writes to any disk.",
        );
        ui.add_space(8.0);
        ui.monospace(&self.snapshot.block_devices);
    }

    fn render_recovery(&self, ui: &mut egui::Ui) {
        ui.heading("Official Apple Recovery Workflows & Security Policy");
        ui.add_space(6.0);

        ui.group(|ui| {
            ui.colored_label(
                egui::Color32::from_rgb(255, 69, 58),
                "Activation Lock Policy: DFU Restore reinstalls firmware and macOS. It does NOT remove server-side Find My Activation Lock.",
            );
            ui.label("Legitimate recovery options:");
            ui.label("• Previous owner removes the Mac from Find My (icloud.com/find).");
            ui.label("• Previous owner authenticates with their Apple Account on the device.");
            ui.label("• Apple Support reviews original proof of purchase.");
        });

        ui.add_space(10.0);
        ui.group(|ui| {
            ui.strong("Recommended Recovery Order (Least to Most Destructive):");
            ui.label("1. Normal macOS Software Update (System Settings -> General -> Software Update).");
            ui.label("2. macOS Recovery Reinstall (Hold Power button at boot -> Options -> Reinstall macOS).");
            ui.label("3. DFU Revive via Finder (Sonoma+) or Apple Configurator 2 on a host Mac (preserves data).");
            ui.label("4. DFU Restore via Finder / Apple Configurator 2 only after backing up all data.");
        });
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1040.0, 680.0])
            .with_min_inner_size([780.0, 520.0])
            .with_title("Arch Linux & macOS DFU System Inspector (Read-Only)"),
        ..Default::default()
    };
    eframe::run_native(
        "Arch Linux & macOS DFU System Inspector",
        options,
        Box::new(|_cc| Ok(Box::new(SystemShowApp::new()))),
    )
}
