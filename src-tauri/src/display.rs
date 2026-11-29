//! Interface size and rendering per machine.
//!
//! * Handheld PCs on Linux (ROG Ally, Legion Go, Steam Deck… under SteamOS,
//!   Bazzite or a desktop session) report a 1080p screen of 7-8" at scale
//!   1: the interface came out tiny. AetherPlay zooms the page itself
//!   (screen height / 720, so 1080p → 150 %), or to the size chosen in the
//!   settings.
//! * WebKitGTK (the Linux webview) is slow with the full-screen blurs of
//!   the interface and with its DMA-BUF renderer on some drivers: lighter
//!   effects by default on Linux (a setting), and that renderer off unless
//!   the user set it.

use crate::config;
use serde::Serialize;
use tauri::{AppHandle, Manager};

/// Before the webview exists: environment for WebKitGTK.
pub fn prepare() {
    #[cfg(target_os = "linux")]
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        // SAFETY: called first thing in `run`, before any other thread starts.
        unsafe { std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1") };
    }
}

/// A handheld gaming PC, from its firmware name (Linux).
pub fn handheld() -> bool {
    crate::shell::game_mode() || handheld_firmware()
}

#[cfg(target_os = "linux")]
fn handheld_firmware() -> bool {
    let read = |f: &str| std::fs::read_to_string(format!("/sys/class/dmi/id/{f}")).unwrap_or_default();
    let id = format!("{} {} {}", read("product_name"), read("board_name"), read("sys_vendor")).to_lowercase();
    is_handheld_name(&id)
}

#[cfg(not(target_os = "linux"))]
fn handheld_firmware() -> bool {
    false
}

/// Steam Deck (Jupiter / Galileo), ROG Ally / Ally X, Legion Go / Go S, MSI
/// Claw, AYANEO, OneXPlayer, GPD.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn is_handheld_name(id: &str) -> bool {
    const NAMES: [&str; 12] = [
        "jupiter", "galileo", "rog ally", "rc71l", "rc72l", "83e1", "83n6", "83l3", "claw", "ayaneo", "onexplayer", "gpd",
    ];
    NAMES.iter().any(|n| id.contains(n))
}

#[cfg(test)]
mod tests {
    #[test]
    fn handheld_names() {
        assert!(super::is_handheld_name("rog ally x rc72la_rc72la asustek computer inc."));
        assert!(super::is_handheld_name("jupiter jupiter valve"));
        assert!(!super::is_handheld_name("b650 aorus elite micro-star"));
    }
}

/// Zoom for "Auto": larger on handhelds, 100 % elsewhere (Windows and macOS
/// already scale by themselves).
pub fn auto_scale(app: &AppHandle) -> f64 {
    if !cfg!(target_os = "linux") || !handheld() {
        return 1.0;
    }
    let height = app
        .get_webview_window("main")
        .and_then(|w| w.current_monitor().ok().flatten())
        .map(|m| m.size().height as f64 / m.scale_factor())
        .unwrap_or(1080.0);
    // Steps of 25 %, between 100 and 200 %.
    ((height / 720.0).clamp(1.0, 2.0) * 4.0).round() / 4.0
}

pub fn scale(app: &AppHandle) -> f64 {
    let chosen = config::load(app).ui_scale;
    if chosen > 0.0 { chosen.clamp(0.75, 2.5) } else { auto_scale(app) }
}

/// Lighter effects (no blurs): the setting, else on by default on Linux.
pub fn lite(app: &AppHandle) -> bool {
    config::load(app).lite_effects.unwrap_or(cfg!(target_os = "linux"))
}

pub fn apply(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_zoom(scale(app));
    }
}

#[derive(Serialize)]
pub struct Info {
    /// Chosen zoom, 0 = auto.
    pub chosen: f64,
    /// What "Auto" gives on this machine.
    pub auto: f64,
    pub lite: bool,
    pub handheld: bool,
}

pub fn info(app: &AppHandle) -> Info {
    Info { chosen: config::load(app).ui_scale, auto: auto_scale(app), lite: lite(app), handheld: handheld() }
}
