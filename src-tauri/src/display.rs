//! Interface size and rendering per machine.
//!
//! * Handheld PCs on Linux (ROG Ally, Legion Go, Steam Deck… under SteamOS,
//!   Bazzite or a desktop session) report a 1080p screen of 7-8" at scale
//!   1: the interface came out tiny. AetherPlay zooms the page itself
//!   (screen height / 720, so 1080p → 150 %), or to the size chosen in the
//!   settings.
//! * WebKitGTK (the Linux webview) is slow with the full-screen blurs of
//!   the interface: lighter effects by default on Linux (a setting).
//! * WebKitGTK keeps a file open per image tile / shared buffer; with the
//!   hundreds of covers of the library it ran past the default limit of
//!   1024 open files ("Failed to create shared memory: Too many open
//!   files"): images stopped drawing, the interface crawled and could
//!   crash. The limit is raised to what the system allows.

use crate::config;
use serde::Serialize;
use tauri::{AppHandle, Manager};

/// Before the webview exists (Linux): as many open files as allowed.
pub fn prepare() {
    #[cfg(target_os = "linux")]
    raise_open_files();
}

#[cfg(target_os = "linux")]
fn raise_open_files() {
    // SAFETY: plain libc calls on a local struct.
    unsafe {
        let mut lim = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
        if libc::getrlimit(libc::RLIMIT_NOFILE, &mut lim) != 0 {
            return;
        }
        // Some systems report an unlimited hard limit that setrlimit refuses.
        let target = if lim.rlim_max == libc::RLIM_INFINITY { 524_288 } else { lim.rlim_max };
        if lim.rlim_cur < target {
            lim.rlim_cur = target;
            libc::setrlimit(libc::RLIMIT_NOFILE, &lim);
        }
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
    if chosen > 0.0 { chosen.clamp(0.75, MAX_SCALE) } else { auto_scale(app) }
}

pub const MAX_SCALE: f64 = 4.0;

/// Lighter effects (no blurs): the setting, else on by default on Linux.
pub fn lite(app: &AppHandle) -> bool {
    config::load(app).lite_effects.unwrap_or(cfg!(target_os = "linux"))
}

pub fn apply(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_zoom(scale(app));
    }
}

/// This machine's battery (handheld, laptop), when it has one.
#[derive(Serialize)]
pub struct Battery {
    /// 0-100.
    pub level: u8,
    pub charging: bool,
}

#[cfg(target_os = "linux")]
pub fn battery() -> Option<Battery> {
    let dir = std::fs::read_dir("/sys/class/power_supply").ok()?;
    for entry in dir.flatten() {
        let p = entry.path();
        let read = |f: &str| std::fs::read_to_string(p.join(f)).unwrap_or_default().trim().to_string();
        if read("type") != "Battery" || read("scope") == "Device" {
            // Controllers and mice also list batteries ("Device" scope).
            continue;
        }
        let Ok(level) = read("capacity").parse::<u8>() else { continue };
        let status = read("status");
        return Some(Battery { level: level.min(100), charging: status == "Charging" || status == "Full" });
    }
    None
}

#[cfg(windows)]
pub fn battery() -> Option<Battery> {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut s = SYSTEM_POWER_STATUS::default();
    // SAFETY: fills a local struct.
    unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
    // 128: no battery, 255: unknown.
    if s.BatteryFlag & 128 != 0 || s.BatteryFlag == 255 || s.BatteryLifePercent > 100 {
        return None;
    }
    Some(Battery { level: s.BatteryLifePercent, charging: s.ACLineStatus == 1 })
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn battery() -> Option<Battery> {
    None
}

#[derive(Serialize)]
pub struct Info {
    /// Chosen zoom, 0 = auto.
    pub chosen: f64,
    /// What "Auto" gives on this machine.
    pub auto: f64,
    pub lite: bool,
    pub handheld: bool,
    /// Chosen window resolution (pixels), None = free.
    pub window: Option<[u32; 2]>,
    /// The screen the window is on (pixels), for the resolutions offered.
    pub monitor: Option<[u32; 2]>,
}

/// Puts the main window at the chosen resolution (in pixels, centred), when
/// it is windowed: fullscreen keeps the screen's own resolution.
pub fn apply_window_size(app: &AppHandle) {
    let Some([w, h]) = config::load(app).window_size else { return };
    let Some(win) = app.get_webview_window("main") else { return };
    if win.is_fullscreen().unwrap_or(false) {
        return;
    }
    let _ = win.unmaximize();
    let _ = win.set_size(tauri::PhysicalSize::new(w, h));
    let _ = win.center();
}

pub fn info(app: &AppHandle) -> Info {
    let cfg = config::load(app);
    let monitor = app
        .get_webview_window("main")
        .and_then(|w| w.current_monitor().ok().flatten())
        .map(|m| [m.size().width, m.size().height]);
    Info { chosen: cfg.ui_scale, auto: auto_scale(app), lite: lite(app), handheld: handheld(), window: cfg.window_size, monitor }
}
