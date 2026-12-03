//! Controllers by a stable key: a fun name each (shown in the settings and
//! on the phone) and the ones turned off, which get no player in games
//! (a phone: no virtual controller; a physical pad: hidden from SDL and
//! left out of the emulators' player settings).
//!
//! Keys: `phone:<token start>` for paired phones (app or web page),
//! `pad:<SDL guid>` for physical controllers (same model = same key).

use crate::config;
use std::collections::HashSet;
use std::sync::Mutex;
use tauri::AppHandle;

const FUN: &[&str] = &[
    "Panda Ninja", "Turbo Patate", "Capitaine Joystick", "Raclette Turbo", "Croissant Furieux",
    "Licorne Électrique", "Pingouin Pressé", "Hamster Nitro", "Baguette Laser", "Tortue Boost",
    "Moustache Dorée", "Brocoli Agile", "Chaussette Volante", "Nuage Rapide", "Tornade Rose",
    "Gros Pouce", "Mister Croquette", "Fromage Cosmique", "Koala Supersonique", "Crêpe Atomique",
    "Lama Fougueux", "Cornichon Masqué", "Poulpe Ambidextre", "Dragon Pantoufle",
];

/// Xbox 360 controller ids, shared by the virtual controllers of phones.
pub const VIGEM: (u16, u16) = (0x045e, 0x028e);

pub fn phone_key(token: &str) -> String {
    format!("phone:{}", &token[..token.len().min(12)])
}

pub fn pad_key(guid: &str) -> String {
    format!("pad:{guid}")
}

/// Vendor and product ids inside an SDL guid (little-endian at bytes 4 and 8).
pub fn vid_pid(guid: &str) -> Option<(u16, u16)> {
    let b = |i: usize| u8::from_str_radix(guid.get(i * 2..i * 2 + 2)?, 16).ok();
    Some((u16::from_le_bytes([b(4)?, b(5)?]), u16::from_le_bytes([b(8)?, b(9)?])))
}

static OFF: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// Keys of the controllers turned off (cached; phones check every second).
pub fn off(app: &AppHandle) -> HashSet<String> {
    let mut g = OFF.lock().unwrap_or_else(|e| e.into_inner());
    g.get_or_insert_with(|| config::load(app).disabled_pads.into_iter().collect()).clone()
}

pub fn is_off(app: &AppHandle, key: &str) -> bool {
    !key.is_empty() && off(app).contains(key)
}

pub fn set_enabled(app: &AppHandle, key: &str, on: bool) -> Result<(), String> {
    let mut cfg = config::load(app);
    cfg.disabled_pads.retain(|k| k != key);
    if !on {
        cfg.disabled_pads.push(key.to_string());
    }
    config::save(app, &cfg)?;
    *OFF.lock().unwrap_or_else(|e| e.into_inner()) = Some(cfg.disabled_pads.into_iter().collect());
    Ok(())
}

/// The controller's fun name, given once and kept.
pub fn fun_name(app: &AppHandle, key: &str) -> String {
    let mut cfg = config::load(app);
    if let Some(n) = cfg.pad_names.get(key) {
        return n.clone();
    }
    let used: HashSet<&String> = cfg.pad_names.values().collect();
    let name = FUN
        .iter()
        .map(|s| s.to_string())
        .find(|n| !used.contains(n))
        .unwrap_or_else(|| format!("Manette {}", cfg.pad_names.len() + 1));
    cfg.pad_names.insert(key.to_string(), name.clone());
    let _ = config::save(app, &cfg);
    name
}

/// Another fun name for this controller (the next free one).
pub fn rename(app: &AppHandle, key: &str) -> Result<String, String> {
    let mut cfg = config::load(app);
    let cur = cfg.pad_names.get(key).cloned().unwrap_or_default();
    let used: HashSet<String> = cfg.pad_names.values().cloned().collect();
    let start = FUN.iter().position(|n| *n == cur).map(|i| i + 1).unwrap_or(0);
    let name = (0..FUN.len())
        .map(|i| FUN[(start + i) % FUN.len()].to_string())
        .find(|n| !used.contains(n))
        .ok_or("Plus de nom libre")?;
    cfg.pad_names.insert(key.to_string(), name.clone());
    config::save(app, &cfg)?;
    Ok(name)
}

#[cfg(test)]
mod tests {
    #[test]
    fn ids_from_guid() {
        // Xbox 360 controller (XInput) as SDL writes its guid.
        assert_eq!(super::vid_pid("030000005e0400008e02000000007200"), Some(super::VIGEM));
        assert_eq!(super::vid_pid("03000000"), None);
    }

    #[test]
    fn retroarch_players_file() {
        let f = std::env::temp_dir().join("aep-ra-test.cfg");
        super::super::players::retroarch_players(&f, &[2, 0]).unwrap();
        let s = std::fs::read_to_string(&f).unwrap();
        assert!(s.contains("input_joypad_driver = \"sdl2\""));
        assert!(s.contains("input_max_users = \"2\""));
        assert!(s.contains("input_player1_joypad_index = \"2\""));
        assert!(s.contains("input_player2_joypad_index = \"0\""));
        let _ = std::fs::remove_file(f);
    }
}
