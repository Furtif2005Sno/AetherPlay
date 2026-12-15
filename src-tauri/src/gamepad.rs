//! Controllers, read on a background thread with gilrs:
//! * holding Select + Start quits the running game, so a couch session never
//!   needs the keyboard (works while the emulator has focus: XInput on Windows);
//! * on macOS and Linux the interface is fed the pad state ("aep-gamepad"
//!   events, turned into navigator.getGamepads() by bridge.js), since their
//!   webviews do not reliably expose controllers. Windows' WebView2 does, so
//!   there it only gets the Android controller when no Bluetooth link or
//!   virtual pad makes it visible to Windows.

use crate::config;
use gilrs::{Axis, Button, Gamepad, Gilrs};
use serde::Serialize;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};

/// Process id of the emulator currently running, if any.
static RUNNING: Mutex<Option<u32>> = Mutex::new(None);
/// Android controllers by connection: buttons (W3C order), axes, and whether
/// the interface must get them from AetherPlay (see phone.rs).
type Remote = (u64, u32, [f32; 4], bool);
static REMOTE: Mutex<Vec<Remote>> = Mutex::new(Vec::new());

pub fn set_remote(phone: u64, state: Option<(u32, [f32; 4])>, ui: bool) {
    let mut all = REMOTE.lock().expect("remote lock");
    all.retain(|(id, ..)| *id != phone);
    if let Some((b, a)) = state {
        all.push((phone, b, a, ui));
    }
}

/// The game ended: phones' last states back to neutral (no stale press).
pub fn release_remote() {
    for r in REMOTE.lock().expect("remote lock").iter_mut() {
        r.1 = 0;
        r.2 = [0.0; 4];
    }
}

fn remote(ui_only: bool) -> Vec<(u32, [f32; 4])> {
    REMOTE.lock().expect("remote lock").iter().filter(|r| !ui_only || r.3).map(|r| (r.1, r.2)).collect()
}

/// Closes the running game (the phone's "Quitter le jeu" button).
pub fn quit_game() {
    kill_running();
}
const HOLD: Duration = Duration::from_millis(1500);
const MENU_HOLD: Duration = Duration::from_millis(1000);

pub fn set_running(pid: Option<u32>) {
    *RUNNING.lock().expect("running lock") = pid;
}

/// Names of the controllers gilrs sees (XInput ones on Windows), for the settings.
static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// A controller's battery as gilrs reports it (Windows XInput, Linux…).
#[derive(Serialize, Clone)]
pub struct Power {
    pub name: String,
    /// 0-100, None when unknown or wired.
    pub level: Option<u8>,
    pub charging: bool,
    pub wired: bool,
}

static POWER: Mutex<Vec<Power>> = Mutex::new(Vec::new());

pub fn power() -> Vec<Power> {
    POWER.lock().expect("power lock").clone()
}

fn power_of(g: &Gamepad) -> Power {
    use gilrs::PowerInfo;
    let (level, charging, wired) = match g.power_info() {
        PowerInfo::Discharging(l) => (Some(l), false, false),
        PowerInfo::Charging(l) => (Some(l), true, false),
        PowerInfo::Charged => (Some(100), false, false),
        PowerInfo::Wired => (None, false, true),
        PowerInfo::Unknown => (None, false, false),
    };
    Power { name: g.name().to_string(), level, charging, wired }
}

pub fn connected_pads() -> Vec<String> {
    SEEN.lock().expect("seen lock").clone()
}

pub fn running_pid() -> Option<u32> {
    *RUNNING.lock().expect("running lock")
}

pub fn is_running() -> bool {
    RUNNING.lock().expect("running lock").is_some()
}

/// Ends the running emulator and its child processes.
fn kill_running() {
    let Some(pid) = RUNNING.lock().expect("running lock").take() else { return };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
    #[cfg(not(windows))]
    {
        // The emulator leads its own process group (see emulators::command).
        let _ = std::process::Command::new("kill").args(["-TERM", "--", &format!("-{pid}")]).status();
    }
}

/// W3C "standard" gamepad layout, as RomM's interface reads it.
#[derive(Serialize, PartialEq, Clone, Default)]
struct PadState {
    connected: bool,
    id: String,
    buttons: Vec<bool>,
    axes: Vec<f32>,
}

const STANDARD_BUTTONS: [Button; 17] = [
    Button::South,
    Button::East,
    Button::West,
    Button::North,
    Button::LeftTrigger,
    Button::RightTrigger,
    Button::LeftTrigger2,
    Button::RightTrigger2,
    Button::Select,
    Button::Start,
    Button::LeftThumb,
    Button::RightThumb,
    Button::DPadUp,
    Button::DPadDown,
    Button::DPadLeft,
    Button::DPadRight,
    Button::Mode,
];

fn state_of(g: &Gamepad) -> PadState {
    // Rounded so stick noise does not flood the interface with events.
    let axis = |a: Axis, sign: f32| (g.value(a) * sign * 20.0).round() / 20.0;
    PadState {
        connected: true,
        id: g.name().to_string(),
        buttons: STANDARD_BUTTONS.iter().map(|b| g.is_pressed(*b)).collect(),
        // gilrs Y axes point up, the W3C ones down.
        axes: vec![
            axis(Axis::LeftStickX, 1.0),
            axis(Axis::LeftStickY, -1.0),
            axis(Axis::RightStickX, 1.0),
            axis(Axis::RightStickY, -1.0),
        ],
    }
}

/// What the interface sees: controllers merged into one, the phone included.
/// `local`: also the controllers read by gilrs (not on Windows).
fn ui_state(gilrs: &Gilrs, live: bool, local: bool) -> PadState {
    let mut pads: Vec<PadState> =
        if local { gilrs.gamepads().map(|(_, g)| state_of(&g)).collect() } else { Vec::new() };
    for (b, axes) in remote(true) {
        pads.push(PadState {
            connected: true,
            id: "AetherPlay Android".into(),
            buttons: (0..STANDARD_BUTTONS.len()).map(|i| b & (1 << i) != 0).collect(),
            axes: axes.iter().map(|a| (a * 20.0).round() / 20.0).collect(),
        });
    }
    let Some(first) = pads.first() else { return PadState::default() };
    let mut merged = PadState { connected: true, id: first.id.clone(), ..PadState::default() };
    if !live {
        return merged;
    }
    merged.buttons = vec![false; STANDARD_BUTTONS.len()];
    merged.axes = vec![0.0; 4];
    for p in &pads {
        for (m, b) in merged.buttons.iter_mut().zip(&p.buttons) {
            *m |= *b;
        }
        for (m, a) in merged.axes.iter_mut().zip(&p.axes) {
            if a.abs() > m.abs() {
                *m = *a;
            }
        }
    }
    merged
}

pub fn spawn_watcher(app: AppHandle) {
    std::thread::spawn(move || {
        let Ok(mut gilrs) = Gilrs::new() else { return };
        let mut held_since: Option<Instant> = None;
        let mut menu_checked = false;
        let mut sent = PadState::default();
        let mut power_at: Option<Instant> = None;
        loop {
            while gilrs.next_event_blocking(Some(Duration::from_millis(16))).is_some() {}
            {
                let names: Vec<String> = gilrs.gamepads().map(|(_, g)| g.name().to_string()).collect();
                let mut seen = SEEN.lock().expect("seen lock");
                if *seen != names {
                    *seen = names;
                }
            }
            // Battery: asked every few seconds only (a driver call per pad).
            if power_at.is_none_or(|t| t.elapsed() >= Duration::from_secs(5)) {
                power_at = Some(Instant::now());
                *POWER.lock().expect("power lock") = gilrs.gamepads().map(|(_, g)| power_of(&g)).collect();
            }
            let phone_combo = remote(false).iter().any(|(b, _)| b & (1 << 8) != 0 && b & (1 << 9) != 0);
            let combo = phone_combo
                || gilrs.gamepads().any(|(_, g)| g.is_pressed(Button::Select) && g.is_pressed(Button::Start));
            match (combo, held_since) {
                (true, None) => held_since = Some(Instant::now()),
                // In-game menu (option): after 1 s, the game pauses.
                (true, Some(t)) if t.elapsed() >= MENU_HOLD && !menu_checked => {
                    menu_checked = true;
                    let pid = *RUNNING.lock().expect("running lock");
                    if let Some(pid) = pid
                        && !crate::ingame::is_paused()
                        && config::load(&app).ingame_menu
                    {
                        held_since = None;
                        menu_checked = false;
                        crate::ingame::open(&app, pid);
                    }
                }
                (true, Some(t)) if t.elapsed() >= HOLD => {
                    held_since = None;
                    menu_checked = false;
                    if is_running() && !crate::ingame::is_paused() && config::load(&app).quit_combo {
                        kill_running();
                    }
                }
                (false, _) => {
                    held_since = None;
                    menu_checked = false;
                }
                _ => {}
            }

            // Never drive the interface from a game; local pads only while it
            // is in front (the phone is held for AetherPlay anyway).
            let focused = app.get_webview_window("main").and_then(|w| w.is_focused().ok()).unwrap_or(false);
            let local = !cfg!(windows);
            let live = !is_running() && (focused || !remote(true).is_empty());
            let state = ui_state(&gilrs, live, local);
            if state != sent {
                let _ = app.emit_to("main", "aep-gamepad", &state);
                sent = state;
            }
        }
    });
}
