#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;

mod app;
mod config;
mod history;
mod hud;
mod icons;
mod model;
mod nvml;
mod panel;
mod pdh;
mod procs;
mod sampler;
mod sysinfo;
mod theme;
mod tray;
mod winapi;

const INSTANCE_EVENT: &str = "Local\\SysHUD-Rust-Show-7B3C";

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|arg| arg == "--probe") {
        sampler::probe(3);
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--pdh-debug") {
        let path = args
            .iter()
            .position(|arg| arg == "--pdh-debug")
            .and_then(|index| args.get(index + 1))
            .cloned()
            .unwrap_or_else(|| r"\Process(*)\% Processor Time".to_string());
        pdh::debug_counter(&path);
        return Ok(());
    }
    if !winapi::acquire_instance(INSTANCE_EVENT) {
        return Ok(());
    }

    let demo = args.iter().any(|arg| arg == "--demo");
    let panel = args.iter().any(|arg| arg == "--panel" || arg == "--demo-panel");
    let (rgba, width, height) = tray::icon_rgba();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SysHUD")
            .with_inner_size([hud::HUD_W, hud::BASE_H])
            .with_min_inner_size([hud::HUD_W, 240.0])
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_resizable(true)
            .with_taskbar(false)
            .with_icon(egui::IconData {
                rgba,
                width,
                height,
            }),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "SysHUD",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, demo, panel)))),
    )
}
