//! RetroTogether: each connected controller becomes a player in the
//! emulator's own configuration, in SDL's order (player 1 = first pad…).
//! Eden / Eglantine are handled by controller::apply; here: RetroArch,
//! PCSX2, DuckStation and Dolphin (GameCube). A player the user already set
//! to a controller is left alone; keyboard bindings are kept.

use crate::controller::{Pad, PhoneDevice};
use std::path::{Path, PathBuf};

/// `[section]` lines of an INI text (without the header), and its bounds.
fn section_bounds(lines: &[String], name: &str) -> Option<(usize, usize)> {
    let header = format!("[{name}]");
    let start = lines.iter().position(|l| l.trim() == header)?;
    let end = lines[start + 1..].iter().position(|l| l.trim_start().starts_with('[')).map_or(lines.len(), |i| start + 1 + i);
    Some((start, end))
}

/// Applies `f` to section `name` (created at the end if missing).
fn edit_section(lines: &mut Vec<String>, name: &str, f: impl FnOnce(Vec<String>) -> Vec<String>) {
    let (start, end) = section_bounds(lines, name).unwrap_or_else(|| {
        if lines.last().is_some_and(|l| !l.trim().is_empty()) {
            lines.push(String::new());
        }
        lines.push(format!("[{name}]"));
        (lines.len() - 1, lines.len())
    });
    let mut body: Vec<String> = lines[start + 1..end].to_vec();
    while body.last().is_some_and(|l| l.trim().is_empty()) {
        body.pop();
    }
    let mut body = f(body);
    body.push(String::new());
    lines.splice(start + 1..end, body);
}

fn key_of(line: &str) -> Option<&str> {
    line.split_once('=').map(|(k, _)| k.trim())
}

fn value_of<'a>(body: &'a [String], key: &str) -> Option<&'a str> {
    body.iter().find_map(|l| l.split_once('=').filter(|(k, _)| k.trim() == key).map(|(_, v)| v.trim()))
}

fn read_lines(path: &Path) -> Option<Vec<String>> {
    std::fs::read_to_string(path).ok().map(|t| t.lines().map(str::to_owned).collect())
}

fn write_lines(path: &Path, lines: &[String]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, lines.join("\n") + "\n").map_err(|e| e.to_string())
}

// ---------------------------------------------------------------- PCSX2 / DuckStation

/// Pad binding -> SDL gamepad input, as both emulators name them
/// (`SDL-<n>/<input>`); face buttons differ between the two.
fn ps_bindings(face: [&'static str; 4]) -> [(&'static str, &'static str); 25] {
    [
        ("Up", "DPadUp"), ("Down", "DPadDown"), ("Left", "DPadLeft"), ("Right", "DPadRight"),
        ("Cross", face[0]), ("Circle", face[1]), ("Square", face[2]), ("Triangle", face[3]),
        ("Select", "Back"), ("Start", "Start"), ("L1", "LeftShoulder"), ("R1", "RightShoulder"),
        ("L2", "+LeftTrigger"), ("R2", "+RightTrigger"), ("L3", "LeftStick"), ("R3", "RightStick"),
        ("LUp", "-LeftY"), ("LDown", "+LeftY"), ("LLeft", "-LeftX"), ("LRight", "+LeftX"),
        ("RUp", "-RightY"), ("RDown", "+RightY"), ("RLeft", "-RightX"), ("RRight", "+RightX"),
        ("Analog", "Guide"),
    ]
}

/// PCSX2 (`inis/PCSX2.ini`) or DuckStation (`settings.ini`): Pad1 and Pad2.
/// Only edits an existing file, so the emulator's first-run setup still runs.
fn playstation(ini: &Path, pads: &[Pad], pad_type: &str, face: [&'static str; 4]) -> Result<Vec<String>, String> {
    let Some(mut lines) = read_lines(ini) else { return Ok(Vec::new()) };
    let mut changed = Vec::new();
    for (i, pad) in pads.iter().take(2).enumerate() {
        let section = format!("Pad{}", i + 1);
        let current = section_bounds(&lines, &section).map(|(s, e)| lines[s + 1..e].to_vec()).unwrap_or_default();
        if current.iter().any(|l| key_of(l) == Some("Cross") && l.contains("SDL-")) {
            continue;
        }
        edit_section(&mut lines, &section, |body| {
            let mut body: Vec<String> = body.into_iter().filter(|l| key_of(l) != Some("Type") || i == 0).collect();
            if i > 0 || value_of(&body, "Type").is_none() {
                body.insert(0, format!("Type = {pad_type}"));
            }
            for (key, input) in ps_bindings(face) {
                body.push(format!("{key} = SDL-{i}/{input}"));
            }
            body
        });
        changed.push(format!("J{} {}", i + 1, pad.name));
    }
    if !changed.is_empty() {
        write_lines(ini, &lines)?;
    }
    Ok(changed)
}

pub fn pcsx2(save_dir: &Path, pads: &[Pad]) -> Result<Vec<String>, String> {
    // Saves live in <data>/memcards, settings in <data>/inis/PCSX2.ini.
    let ini = save_dir.parent().unwrap_or(save_dir).join("inis").join("PCSX2.ini");
    playstation(&ini, pads, "DualShock2", ["FaceSouth", "FaceEast", "FaceWest", "FaceNorth"])
}

pub fn duckstation(save_dir: &Path, pads: &[Pad]) -> Result<Vec<String>, String> {
    let ini = save_dir.parent().unwrap_or(save_dir).join("settings.ini");
    playstation(&ini, pads, "AnalogController", ["A", "B", "X", "Y"])
}

// ---------------------------------------------------------------- Dolphin

const GC_BINDINGS: [(&str, &str); 20] = [
    ("Buttons/A", "Button S"), ("Buttons/B", "Button W"), ("Buttons/X", "Button E"), ("Buttons/Y", "Button N"),
    ("Buttons/Z", "Shoulder R"), ("Buttons/Start", "Start"),
    ("Main Stick/Up", "Left Y+"), ("Main Stick/Down", "Left Y-"), ("Main Stick/Left", "Left X-"), ("Main Stick/Right", "Left X+"),
    ("C-Stick/Up", "Right Y+"), ("C-Stick/Down", "Right Y-"), ("C-Stick/Left", "Right X-"), ("C-Stick/Right", "Right X+"),
    ("Triggers/L", "Trigger L"), ("Triggers/R", "Trigger R"),
    ("D-Pad/Up", "Pad N"), ("D-Pad/Down", "Pad S"), ("D-Pad/Left", "Pad W"), ("D-Pad/Right", "Pad E"),
];

/// Dolphin device ids: `SDL/<n>/<name>`, n counting pads with the same name.
fn dolphin_devices(pads: &[Pad]) -> Vec<String> {
    pads.iter()
        .enumerate()
        .map(|(i, p)| format!("SDL/{}/{}", pads[..i].iter().filter(|q| q.name == p.name).count(), p.name))
        .collect()
}

/// GameCube ports 1-4 (`Config/GCPadNew.ini`) and their plugged controller
/// type (`Config/Dolphin.ini`, `SIDevice<n> = 6`: standard controller).
/// Linux (XDG) Dolphin keeps its data in `<base>/share/dolphin-emu` and its
/// settings in `~/.config/dolphin-emu`; as a Flatpak, in
/// `~/.var/app/<id>/data/dolphin-emu` and `…/config/dolphin-emu`.
fn xdg_dolphin_config(user: &Path) -> Option<PathBuf> {
    if user.file_name()? != "dolphin-emu" {
        return None;
    }
    let parent = user.parent()?;
    match parent.file_name()?.to_str()? {
        "data" => Some(parent.parent()?.join("config").join("dolphin-emu")),
        "share" if parent.parent()?.file_name()? == ".local" => {
            Some(parent.parent()?.parent()?.join(".config").join("dolphin-emu"))
        }
        _ => None,
    }
}

pub fn dolphin(save_dir: &Path, pads: &[Pad]) -> Result<Vec<String>, String> {
    // Saves live in <user>/GC, settings in <user>/Config; on Linux (XDG) the
    // settings are in ~/.config/dolphin-emu instead, without a portable user folder.
    let user = save_dir.parent().unwrap_or(save_dir);
    let mut config = user.join("Config");
    if !config.is_dir() {
        config = xdg_dolphin_config(user).unwrap_or(config);
    }
    let pad_ini = config.join("GCPadNew.ini");
    let mut lines = read_lines(&pad_ini).unwrap_or_default();
    let devices = dolphin_devices(pads);
    let mut changed = Vec::new();
    let mut plugged = Vec::new();
    for (i, device) in devices.iter().take(4).enumerate() {
        let section = format!("GCPad{}", i + 1);
        let current = section_bounds(&lines, &section)
            .and_then(|(s, e)| value_of(&lines[s + 1..e], "Device").map(str::to_owned));
        if current.as_deref().is_some_and(|d| devices.iter().any(|x| x == d)) {
            continue;
        }
        edit_section(&mut lines, &section, |_| {
            let mut body = vec![format!("Device = {device}")];
            for (key, input) in GC_BINDINGS {
                body.push(format!("{key} = `{input}`"));
            }
            body.push("Triggers/L-Analog = `Trigger L`".into());
            body.push("Triggers/R-Analog = `Trigger R`".into());
            body
        });
        changed.push(format!("J{} {}", i + 1, pads[i].name));
        plugged.push(i);
    }
    if changed.is_empty() {
        return Ok(changed);
    }
    write_lines(&pad_ini, &lines)?;

    let core_ini = config.join("Dolphin.ini");
    let mut core = read_lines(&core_ini).unwrap_or_default();
    edit_section(&mut core, "Core", |body| {
        let mut body = body;
        for i in plugged {
            let key = format!("SIDevice{i}");
            let empty = value_of(&body, &key).is_none_or(|v| v == "0");
            if empty {
                body.retain(|l| key_of(l) != Some(key.as_str()));
                body.push(format!("{key} = 6"));
            }
        }
        body
    });
    write_lines(&core_ini, &core)?;
    Ok(changed)
}

/// Emulated Wii Remote + Nunchuk on an Xbox-style pad (Wii games, option
/// "Wiimote automatique"). The pointer follows the right stick; a pad with a
/// gyroscope also gives the remote its motion (tilt, swing).
const WII_BINDINGS: [(&str, &str); 24] = [
    ("Buttons/A", "`Button S`"), ("Buttons/B", "`Trigger R` | `Button E`"),
    ("Buttons/1", "`Button W`"), ("Buttons/2", "`Button N`"),
    ("Buttons/-", "`Back`"), ("Buttons/+", "`Start`"), ("Buttons/Home", "`Guide`"),
    ("D-Pad/Up", "`Pad N`"), ("D-Pad/Down", "`Pad S`"), ("D-Pad/Left", "`Pad W`"), ("D-Pad/Right", "`Pad E`"),
    ("IR/Up", "`Right Y+`"), ("IR/Down", "`Right Y-`"), ("IR/Left", "`Right X-`"), ("IR/Right", "`Right X+`"),
    ("Shake/X", "`Shoulder R`"), ("Shake/Y", "`Shoulder R`"), ("Shake/Z", "`Shoulder R`"),
    ("Nunchuk/Buttons/C", "`Shoulder L`"), ("Nunchuk/Buttons/Z", "`Trigger L`"),
    ("Nunchuk/Stick/Up", "`Left Y+`"), ("Nunchuk/Stick/Down", "`Left Y-`"),
    ("Nunchuk/Stick/Left", "`Left X-`"), ("Nunchuk/Stick/Right", "`Left X+`"),
];

const WII_MOTION: [(&str, &str); 12] = [
    ("IMUAccelerometer/Up", "Accel Up"), ("IMUAccelerometer/Down", "Accel Down"),
    ("IMUAccelerometer/Left", "Accel Left"), ("IMUAccelerometer/Right", "Accel Right"),
    ("IMUAccelerometer/Forward", "Accel Forward"), ("IMUAccelerometer/Backward", "Accel Backward"),
    ("IMUGyroscope/Pitch Up", "Gyro Pitch Up"), ("IMUGyroscope/Pitch Down", "Gyro Pitch Down"),
    ("IMUGyroscope/Roll Left", "Gyro Roll Left"), ("IMUGyroscope/Roll Right", "Gyro Roll Right"),
    ("IMUGyroscope/Yaw Left", "Gyro Yaw Left"), ("IMUGyroscope/Yaw Right", "Gyro Yaw Right"),
];

/// Wii Remotes 1-4 (`Config/WiimoteNew.ini`): one emulated remote with a
/// Nunchuk per controller. The user's own file is kept once, next to it
/// (`WiimoteNew.ini.avant-aetherplay`), before the first change.
pub fn wiimotes(save_dir: &Path, pads: &[Pad]) -> Result<Vec<String>, String> {
    let user = save_dir.parent().unwrap_or(save_dir);
    let mut config = user.join("Config");
    if !config.is_dir() {
        config = xdg_dolphin_config(user).unwrap_or(config);
    }
    let ini = config.join("WiimoteNew.ini");
    let mut lines = read_lines(&ini).unwrap_or_default();
    let devices = dolphin_devices(pads);
    let mut changed = Vec::new();
    for (i, device) in devices.iter().take(4).enumerate() {
        let section = format!("Wiimote{}", i + 1);
        let current = section_bounds(&lines, &section).map(|(s, e)| lines[s + 1..e].to_vec()).unwrap_or_default();
        let ours = value_of(&current, "Device") == Some(device.as_str())
            && value_of(&current, "Shake/X") == Some("`Shoulder R`")
            && (value_of(&current, "IMUGyroscope/Yaw Left").is_some() == pads[i].has_gyro());
        if ours {
            continue;
        }
        edit_section(&mut lines, &section, |_| {
            let mut body = vec![format!("Device = {device}"), "Source = 1".into(), "Extension = Nunchuk".into()];
            for (key, input) in WII_BINDINGS {
                body.push(format!("{key} = {input}"));
            }
            // The stick aims; the gyroscope (if any) only moves the remote.
            body.push("IMUIR/Enabled = False".into());
            if pads[i].has_gyro() {
                for (key, input) in WII_MOTION {
                    body.push(format!("{key} = `{input}`"));
                }
            }
            body
        });
        changed.push(format!("Wiimote {} {}", i + 1, pads[i].name));
    }
    if changed.is_empty() {
        return Ok(changed);
    }
    let backup = config.join("WiimoteNew.ini.avant-aetherplay");
    if ini.exists() && !backup.exists() {
        std::fs::copy(&ini, &backup).map_err(|e| e.to_string())?;
    }
    write_lines(&ini, &lines)?;
    Ok(changed)
}

// ---------------------------------------------------------------- RetroArch

/// RetroArch assigns controllers to players by itself, but does not know the
/// Android controller over Bluetooth: give it a profile under the name and
/// ids the system uses. Buttons follow the W3C order of its HID report.
pub fn retroarch(exe: &Path, phones: &[PhoneDevice]) -> Result<usize, String> {
    let Some(dir) = retroarch_autoconfig_dir(exe) else { return Ok(0) };
    // (joypad driver, index of the right stick axes)
    let drivers: &[(&str, u32, u32)] = if cfg!(windows) {
        &[("dinput", 3, 4), ("xinput", 3, 4)]
    } else if cfg!(target_os = "macos") {
        &[("hid", 2, 3)]
    } else {
        &[("udev", 2, 3)]
    };
    let mut written = 0;
    // SDL driver (AetherPlay sets RetroArch's players): the phone's SDL
    // mapping names it, buttons in SDL's standard order.
    if !phones.is_empty() {
        let mut cfg = vec![
            "input_driver = \"sdl2\"".to_string(),
            format!("input_device = \"{}\"", crate::controller::PHONE_NAME),
            "input_device_display_name = \"AetherPlay (Android)\"".into(),
        ];
        for (name, i) in [
            ("a", 1), ("b", 0), ("x", 3), ("y", 2), ("select", 4), ("menu_toggle", 5), ("start", 6), ("l3", 7),
            ("r3", 8), ("l", 9), ("r", 10), ("up", 11), ("down", 12), ("left", 13), ("right", 14),
        ] {
            cfg.push(format!("input_{name}_btn = \"{i}\""));
        }
        cfg.push("input_l2_axis = \"+4\"".into());
        cfg.push("input_r2_axis = \"+5\"".into());
        for (stick, x, y) in [("l", 0, 1), ("r", 2, 3)] {
            cfg.push(format!("input_{stick}_x_plus_axis = \"+{x}\""));
            cfg.push(format!("input_{stick}_x_minus_axis = \"-{x}\""));
            cfg.push(format!("input_{stick}_y_plus_axis = \"+{y}\""));
            cfg.push(format!("input_{stick}_y_minus_axis = \"-{y}\""));
        }
        let path = dir.join("sdl2").join("AetherPlay_Manette.cfg");
        if read_lines(&path).as_deref() != Some(&cfg[..]) {
            write_lines(&path, &cfg)?;
            written += 1;
        }
    }
    // Linux: the phones' Wi-Fi virtual controller has Xbox 360 ids, so
    // RetroArch took the Xbox 360 profile, written for SDL's game controller
    // numbering. When its SDL sees the pad as a plain joystick (raw evdev
    // numbering), R opened the menu and Z (L2) did nothing. One profile for
    // each case, both matching ids + exact name (they win over the Xbox 360
    // profile, which only matches the ids).
    if cfg!(target_os = "linux") {
        for (file, cfg) in wifi_pad_profiles() {
            let path = dir.join("sdl2").join(file);
            if read_lines(&path).as_deref() != Some(&cfg[..]) {
                write_lines(&path, &cfg)?;
                written += 1;
            }
        }
    }
    for phone in phones {
        let file_name: String = phone.name.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
        for (driver, rx, ry) in drivers {
            let buttons = [
                ("b", 0), ("a", 1), ("y", 2), ("x", 3), ("l", 4), ("r", 5), ("l2", 6), ("r2", 7), ("select", 8),
                ("start", 9), ("l3", 10), ("r3", 11), ("up", 12), ("down", 13), ("left", 14), ("right", 15),
                ("menu_toggle", 16),
            ];
            let mut cfg = vec![
                format!("input_driver = \"{driver}\""),
                format!("input_device = \"{}\"", phone.name.replace('"', "")),
                format!("input_vendor_id = \"{}\"", phone.vendor),
                format!("input_product_id = \"{}\"", phone.product),
                "input_device_display_name = \"AetherPlay (Android)\"".into(),
            ];
            cfg.extend(buttons.iter().map(|(name, i)| format!("input_{name}_btn = \"{i}\"")));
            for (stick, x, y) in [("l", 0, 1), ("r", *rx, *ry)] {
                cfg.push(format!("input_{stick}_x_plus_axis = \"+{x}\""));
                cfg.push(format!("input_{stick}_x_minus_axis = \"-{x}\""));
                cfg.push(format!("input_{stick}_y_plus_axis = \"+{y}\""));
                cfg.push(format!("input_{stick}_y_minus_axis = \"-{y}\""));
            }
            let path = dir.join(driver).join(format!("AetherPlay_{file_name}.cfg"));
            if read_lines(&path).as_deref() != Some(&cfg[..]) {
                write_lines(&path, &cfg)?;
                written += 1;
            }
        }
    }
    Ok(written)
}

/// RetroArch sdl2 profiles of the Wi-Fi virtual controller (phone.rs):
/// (file name, lines).
fn wifi_pad_profiles() -> Vec<(&'static str, Vec<String>)> {
    let head = |name: &str| {
        vec![
            "input_driver = \"sdl2\"".to_string(),
            format!("input_device = \"{name}\""),
            "input_vendor_id = \"1118\"".into(),
            "input_product_id = \"654\"".into(),
            "input_device_display_name = \"AetherPlay (téléphone Wi-Fi)\"".into(),
        ]
    };
    let sticks = |cfg: &mut Vec<String>, rx: u32, ry: u32| {
        for (stick, x, y) in [("l", 0, 1), ("r", rx, ry)] {
            cfg.push(format!("input_{stick}_x_plus_axis = \"+{x}\""));
            cfg.push(format!("input_{stick}_x_minus_axis = \"-{x}\""));
            cfg.push(format!("input_{stick}_y_plus_axis = \"+{y}\""));
            cfg.push(format!("input_{stick}_y_minus_axis = \"-{y}\""));
        }
    };
    // Plain joystick: evdev order (South, East, North = X, West = Y, TL, TR,
    // Select, Start, Mode, ThumbL, ThumbR), the d-pad as hat 0, axes X Y Z
    // RX RY RZ (triggers on Z and RZ).
    let mut raw = head(crate::controller::WIFI_PAD_NAME);
    for (name, i) in [
        ("b", 0), ("a", 1), ("y", 2), ("x", 3), ("l", 4), ("r", 5), ("select", 6), ("start", 7), ("menu_toggle", 8),
        ("l3", 9), ("r3", 10),
    ] {
        raw.push(format!("input_{name}_btn = \"{i}\""));
    }
    for d in ["up", "down", "left", "right"] {
        raw.push(format!("input_{d}_btn = \"h0{d}\""));
    }
    raw.push("input_l2_axis = \"+2\"".into());
    raw.push("input_r2_axis = \"+5\"".into());
    sticks(&mut raw, 3, 4);
    // Game controller (with `controller::wifi_pad_mapping`): SDL's order.
    let mut gc = head(crate::controller::WIFI_PAD_SDL_NAME);
    for (name, i) in [
        ("a", 1), ("b", 0), ("x", 3), ("y", 2), ("select", 4), ("menu_toggle", 5), ("start", 6), ("l3", 7),
        ("r3", 8), ("l", 9), ("r", 10), ("up", 11), ("down", 12), ("left", 13), ("right", 14),
    ] {
        gc.push(format!("input_{name}_btn = \"{i}\""));
    }
    gc.push("input_l2_axis = \"+4\"".into());
    gc.push("input_r2_axis = \"+5\"".into());
    sticks(&mut gc, 2, 3);
    vec![("AetherPlay_Manette_WiFi.cfg", raw), ("AetherPlay_Manette_WiFi_SDL.cfg", gc)]
}

fn retroarch_autoconfig_dir(exe: &Path) -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        let home = std::env::var_os("HOME")?;
        return Some(PathBuf::from(home).join("Library/Application Support/RetroArch/autoconfig"));
    }
    if cfg!(windows) {
        return Some(exe.parent()?.join("autoconfig"));
    }
    // Linux AppImage: a "<name>.AppImage.home" folder next to it is its HOME.
    let mut portable = exe.as_os_str().to_owned();
    portable.push(".home");
    let home = PathBuf::from(portable);
    let home = if home.is_dir() { home } else { PathBuf::from(std::env::var_os("HOME")?) };
    Some(home.join(".config/retroarch/autoconfig"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("aep-players-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn pcsx2_gets_two_players_and_keeps_the_keyboard() {
        let root = tmp("pcsx2");
        let memcards = root.join("memcards");
        let ini = root.join("inis/PCSX2.ini");
        write_lines(&ini, &["[UI]".into(), "Theme = dark".into(), "[Pad1]".into(), "Type = DualShock2".into(), "Cross = Keyboard/X".into()]).unwrap();
        let pads = [Pad::test("Xbox 360 Controller"), Pad::test("AetherPlay Manette")];
        assert_eq!(pcsx2(&memcards, &pads).unwrap(), vec!["J1 Xbox 360 Controller", "J2 AetherPlay Manette"]);
        let out = std::fs::read_to_string(&ini).unwrap();
        assert!(out.contains("Cross = Keyboard/X\nUp = SDL-0/DPadUp"));
        assert!(out.contains("Cross = SDL-0/FaceSouth"));
        assert!(out.contains("[Pad2]\nType = DualShock2\nUp = SDL-1/DPadUp"));
        assert!(out.contains("[UI]\nTheme = dark"));
        // Already set up: untouched.
        assert!(pcsx2(&memcards, &pads).unwrap().is_empty());
    }

    #[test]
    fn dolphin_plugs_one_gamecube_controller_per_player() {
        let root = tmp("dolphin");
        let gc = root.join("GC");
        let pads = [Pad::test("AetherPlay Manette"), Pad::test("AetherPlay Manette")];
        assert_eq!(dolphin(&gc, &pads).unwrap().len(), 2);
        let pad_ini = std::fs::read_to_string(root.join("Config/GCPadNew.ini")).unwrap();
        assert!(pad_ini.contains("[GCPad1]\nDevice = SDL/0/AetherPlay Manette\nButtons/A = `Button S`"));
        assert!(pad_ini.contains("[GCPad2]\nDevice = SDL/1/AetherPlay Manette"));
        assert!(pad_ini.contains("Main Stick/Up = `Left Y+`"));
        let core = std::fs::read_to_string(root.join("Config/Dolphin.ini")).unwrap();
        assert!(core.contains("SIDevice0 = 6") && core.contains("SIDevice1 = 6"));
        assert!(dolphin(&gc, &pads).unwrap().is_empty());
    }

    #[test]
    fn wii_remotes_with_nunchuk_per_player() {
        let root = tmp("wii");
        std::fs::create_dir_all(root.join("Config")).unwrap();
        let ini = root.join("Config/WiimoteNew.ini");
        std::fs::write(&ini, "[Wiimote1]\nDevice = DInput/0/Keyboard Mouse\nButtons/A = `Click 0`\n[BalanceBoard]\nDevice = DInput/0/Keyboard Mouse\n").unwrap();
        let wii = root.join("Wii");
        let pads = [Pad::test("Xbox Controller"), Pad::test("Xbox Controller")];
        assert_eq!(wiimotes(&wii, &pads).unwrap().len(), 2);
        let out = std::fs::read_to_string(&ini).unwrap();
        assert!(out.contains("[Wiimote1]\nDevice = SDL/0/Xbox Controller\nSource = 1\nExtension = Nunchuk\nButtons/A = `Button S`"));
        assert!(out.contains("[Wiimote2]\nDevice = SDL/1/Xbox Controller"));
        assert!(out.contains("IR/Right = `Right X+`") && out.contains("Shake/Z = `Shoulder R`"));
        assert!(!out.contains("Click 0") && !out.contains("Gyro Yaw Left"));
        assert!(out.contains("[BalanceBoard]\nDevice = DInput/0/Keyboard Mouse"));
        // The user's file is kept once.
        let kept = std::fs::read_to_string(root.join("Config/WiimoteNew.ini.avant-aetherplay")).unwrap();
        assert!(kept.contains("Click 0"));
        assert!(wiimotes(&wii, &pads).unwrap().is_empty());
    }

    #[test]
    fn retroarch_wifi_pad_profiles() {
        let p = wifi_pad_profiles();
        let get = |cfg: &[String], key: &str| {
            cfg.iter().find_map(|l| l.strip_prefix(&format!("{key} = \"")).map(|v| v.trim_end_matches('"').to_string()))
        };
        let (raw, gc) = (&p[0].1, &p[1].1);
        // Unique names: the profile is picked by ids + name.
        assert_eq!(get(raw, "input_device").as_deref(), Some(crate::controller::WIFI_PAD_NAME));
        assert_eq!(get(gc, "input_device").as_deref(), Some(crate::controller::WIFI_PAD_SDL_NAME));
        assert_eq!(get(raw, "input_vendor_id").as_deref(), Some("1118"));
        assert_eq!(get(raw, "input_product_id").as_deref(), Some("654"));
        // Raw evdev: R is TR (5), the menu is Mode (8), Z / L2 the Z axis.
        assert_eq!(get(raw, "input_r_btn").as_deref(), Some("5"));
        assert_eq!(get(raw, "input_menu_toggle_btn").as_deref(), Some("8"));
        assert_eq!(get(raw, "input_l2_axis").as_deref(), Some("+2"));
        assert_eq!(get(raw, "input_up_btn").as_deref(), Some("h0up"));
        assert_eq!(get(raw, "input_r_y_plus_axis").as_deref(), Some("+4"));
        // Game controller: SDL's numbering.
        assert_eq!(get(gc, "input_r_btn").as_deref(), Some("10"));
        assert_eq!(get(gc, "input_menu_toggle_btn").as_deref(), Some("5"));
        assert_eq!(get(gc, "input_l2_axis").as_deref(), Some("+4"));
        // The SDL mapping gives the controller the game controller profile's name.
        assert!(crate::controller::wifi_pad_mapping().contains(&format!(",{},", crate::controller::WIFI_PAD_SDL_NAME)));
    }

    #[test]
    fn dolphin_linux_config_folders() {
        let p = |s: &str| std::path::PathBuf::from(s);
        assert_eq!(super::xdg_dolphin_config(&p("/home/deck/.local/share/dolphin-emu")), Some(p("/home/deck/.config/dolphin-emu")));
        assert_eq!(
            super::xdg_dolphin_config(&p("/home/deck/.var/app/org.DolphinEmu.dolphin-emu/data/dolphin-emu")),
            Some(p("/home/deck/.var/app/org.DolphinEmu.dolphin-emu/config/dolphin-emu"))
        );
        assert_eq!(super::xdg_dolphin_config(&p("/tmp/aep/dolphin")), None);
    }
}

/// RetroArch players set by AetherPlay, in a file passed with
/// `--appendconfig` (the user's retroarch.cfg is left alone): the SDL
/// controller driver (same order as AetherPlay's detection), one player per
/// controller in the player order, and no more players than controllers
/// (no phantom player, no controller shared by two players).
pub fn retroarch_players(file: &Path, ports: &[usize]) -> Result<String, String> {
    let mut cfg = vec![
        "input_joypad_driver = \"sdl2\"".to_string(),
        "input_autodetect_enable = \"true\"".to_string(),
        format!("input_max_users = \"{}\"", ports.len().max(1)),
    ];
    for (i, port) in ports.iter().enumerate() {
        cfg.push(format!("input_player{}_joypad_index = \"{port}\"", i + 1));
    }
    write_lines(file, &cfg)?;
    Ok(format!("RetroArch : {} joueur(s), ports {:?}", ports.len(), ports))
}
