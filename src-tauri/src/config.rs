use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::PathBuf};
use tauri::{AppHandle, Manager};

const KEYRING_SERVICE: &str = "aetherplay";

/// Persisted settings (the password lives in the OS keychain, never in this file).
#[derive(Clone, Serialize, Deserialize)]
pub struct Config {
    pub server_url: String,
    pub username: String,
    /// Emulator id -> executable (or .app bundle on macOS).
    #[serde(default)]
    pub emulator_paths: HashMap<String, String>,
    /// Platform slug -> preferred emulator id (otherwise catalog order).
    #[serde(default)]
    pub platform_emulators: HashMap<String, String>,
    /// Emulator id -> version used by default when both are installed
    /// ("nightly"; absent = the stable one).
    #[serde(default)]
    pub emulator_channels: HashMap<String, String>,
    /// Emulator id -> save folder overriding the catalog default.
    #[serde(default)]
    pub save_dirs: HashMap<String, String>,
    /// Start emulators fullscreen.
    #[serde(default)]
    pub fullscreen: bool,
    /// Holding Select + Start on a controller quits the running game.
    #[serde(default = "default_true")]
    pub quit_combo: bool,
    /// Select + Start (held 1 s) pauses the game and opens AetherPlay's
    /// in-game menu instead of quitting at once.
    #[serde(default)]
    pub ingame_menu: bool,
    /// Wii games: AetherPlay sets Dolphin's emulated Wii Remotes (pointer on
    /// the right stick, shake on RB, Nunchuk, motion from a gyro pad).
    #[serde(default)]
    pub wii_auto: bool,
    /// Paired Android controllers: token -> phone name.
    #[serde(default)]
    pub phones: HashMap<String, String>,
    /// Emulators whose second-screen window AetherPlay turned on (to undo it).
    #[serde(default)]
    pub dual_screen: Vec<String>,
    /// This computer as a RomM device ("now playing" relay for phones).
    #[serde(default)]
    pub romm_device_id: Option<String>,
    /// Player number chosen for a Bluetooth phone (by its Bluetooth name).
    #[serde(default)]
    pub player_overrides: HashMap<String, u8>,
    /// Controller names in the player order chosen in the settings (J1 first).
    #[serde(default)]
    pub pad_order: Vec<String>,
    /// Fun names of the controllers, by key (see pads.rs).
    #[serde(default)]
    pub pad_names: HashMap<String, String>,
    /// Controllers turned off (keys): no player in games.
    #[serde(default)]
    pub disabled_pads: Vec<String>,
    /// RetroArch: AetherPlay sets the players itself (SDL driver, one port
    /// per controller in the player order); off: RetroArch's own choice.
    #[serde(default = "default_true")]
    pub retroarch_players: bool,
    /// SteamOS / Steam (Linux): leave the controllers to Steam Input (its
    /// virtual pads) instead of the real ones AetherPlay names and orders.
    #[serde(default)]
    pub steam_input: bool,
    /// Web controller page served to phone browsers (port 47820).
    #[serde(default = "default_true")]
    pub web_pad: bool,
    /// AetherPlay itself in fullscreen (console-like), off by default.
    #[serde(default)]
    pub app_fullscreen: bool,
    /// Interface zoom; 0 = automatic (larger on handheld PCs under Linux).
    #[serde(default)]
    pub ui_scale: f64,
    /// Lighter effects (no blurs); None = automatic (on under Linux).
    #[serde(default)]
    pub lite_effects: Option<bool>,
    /// Window resolution in pixels (windowed mode); None = as the user sizes it.
    #[serde(default)]
    pub window_size: Option<[u32; 2]>,
    /// Emulators of the yuzu family (Eden, Eglantine) set to region Europe
    /// and French, while their own setting is still the default.
    #[serde(default = "default_true")]
    pub emu_europe_fr: bool,
    /// Linux: install emulators from Flathub when they have a Flatpak
    /// (otherwise the AppImage, as before). Dolphin always uses Flathub.
    #[serde(default)]
    pub prefer_flatpak: bool,
    /// Per-game emulator settings, by RomM rom id.
    #[serde(default)]
    pub games: HashMap<String, GameSettings>,
}

/// A game's own emulator settings (empty = the console's).
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct GameSettings {
    /// Emulator id used for this game instead of the console's.
    #[serde(default)]
    pub emulator: Option<String>,
    /// Fullscreen for this game: None = the general setting.
    #[serde(default)]
    pub fullscreen: Option<bool>,
    /// Extra command-line options, placed before the emulator's own.
    #[serde(default)]
    pub args: String,
    /// Version of its emulator for this game ("stable" or "nightly"):
    /// None = the emulator's default.
    #[serde(default)]
    pub channel: Option<String>,
}

impl GameSettings {
    pub fn is_empty(&self) -> bool {
        self.emulator.is_none() && self.fullscreen.is_none() && self.args.trim().is_empty() && self.channel.is_none()
    }
}

impl Config {
    /// Whether `emulator` runs its nightly build (for `game`, if given):
    /// the game's choice, else the emulator's default.
    pub fn wants_nightly(&self, emulator: &str, game: Option<&GameSettings>) -> bool {
        match game.and_then(|g| g.channel.as_deref()) {
            Some(c) => c == "nightly",
            None => self.emulator_channels.get(emulator).is_some_and(|c| c == "nightly"),
        }
    }

    /// The emulator paths with each nightly build standing in for its
    /// stable one when it is the version wanted (or the only one installed).
    pub fn paths_for(&self, game: Option<&GameSettings>) -> HashMap<String, String> {
        let mut paths = self.emulator_paths.clone();
        for (id, exe) in &self.emulator_paths {
            let Some(base) = id.strip_suffix(crate::install::NIGHTLY) else { continue };
            if exe.is_empty() {
                continue;
            }
            let stable = paths.get(base).is_some_and(|p| !p.is_empty());
            if !stable || self.wants_nightly(base, game) {
                paths.insert(base.to_string(), exe.clone());
            }
        }
        paths
    }
}

fn default_true() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Self {
            server_url: String::new(),
            username: String::new(),
            emulator_paths: HashMap::new(),
            platform_emulators: HashMap::new(),
            emulator_channels: HashMap::new(),
            save_dirs: HashMap::new(),
            fullscreen: false,
            quit_combo: true,
            wii_auto: false,
            ingame_menu: false,
            phones: HashMap::new(),
            dual_screen: Vec::new(),
            romm_device_id: None,
            player_overrides: HashMap::new(),
            pad_order: Vec::new(),
            pad_names: HashMap::new(),
            disabled_pads: Vec::new(),
            retroarch_players: true,
            steam_input: false,
            web_pad: true,
            app_fullscreen: false,
            ui_scale: 0.0,
            lite_effects: None,
            window_size: None,
            emu_europe_fr: true,
            prefer_flatpak: false,
            games: HashMap::new(),
        }
    }
}

fn file(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join("config.json"))
}

/// Settings kept in memory: read from disk once, written on each save (the
/// proxy reads them on every request of the interface).
static CACHE: std::sync::RwLock<Option<Config>> = std::sync::RwLock::new(None);

pub fn load(app: &AppHandle) -> Config {
    if let Some(cfg) = CACHE.read().expect("config lock").as_ref() {
        return cfg.clone();
    }
    let mut cfg: Config = file(app)
        .ok()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    // Linux: emulators installed as Flatpaks are picked up on their own.
    crate::emulators::apply_flatpaks(&mut cfg.emulator_paths);
    *CACHE.write().expect("config lock") = Some(cfg.clone());
    cfg
}

pub fn save(app: &AppHandle, cfg: &Config) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(cfg).map_err(|e| e.to_string())?;
    std::fs::write(file(app)?, json).map_err(|e| e.to_string())?;
    *CACHE.write().expect("config lock") = Some(cfg.clone());
    Ok(())
}

/// The keychain is slow to query: remember its answer for the session.
static PASSWORD: std::sync::Mutex<Option<(String, Option<String>)>> = std::sync::Mutex::new(None);

pub fn get_password(user: &str) -> Option<String> {
    let mut cached = PASSWORD.lock().expect("password lock");
    if let Some((u, p)) = cached.as_ref()
        && u == user
    {
        return p.clone();
    }
    let p = get_password_os(user);
    *cached = Some((user.to_string(), p.clone()));
    p
}

pub fn set_password(user: &str, password: &str) -> Result<(), String> {
    *PASSWORD.lock().expect("password lock") = Some((user.to_string(), Some(password.to_string())));
    set_password_os(user, password)
}

pub fn clear_password(user: &str) {
    *PASSWORD.lock().expect("password lock") = Some((user.to_string(), None));
    clear_password_os(user);
}

#[cfg(not(target_os = "linux"))]
fn entry(user: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYRING_SERVICE, user).map_err(|e| e.to_string())
}

#[cfg(not(target_os = "linux"))]
fn set_password_os(user: &str, password: &str) -> Result<(), String> {
    entry(user)?.set_password(password).map_err(|e| e.to_string())
}

#[cfg(not(target_os = "linux"))]
fn clear_password_os(user: &str) {
    if let Ok(e) = entry(user) {
        let _ = e.delete_credential();
    }
}

#[cfg(not(target_os = "linux"))]
fn get_password_os(user: &str) -> Option<String> {
    entry(user).ok()?.get_password().ok()
}

// SteamOS Game Mode has no Secret Service: keep the password in a file only
// the user can read, ~/.local/share/aetherplay/credentials.json (mode 600).
#[cfg(target_os = "linux")]
fn credentials_file() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(base.join(KEYRING_SERVICE).join("credentials.json"))
}

#[cfg(target_os = "linux")]
fn read_credentials() -> HashMap<String, String> {
    credentials_file()
        .and_then(|f| std::fs::read(f).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

#[cfg(target_os = "linux")]
fn write_credentials(all: &HashMap<String, String>) -> Result<(), String> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let file = credentials_file().ok_or("HOME introuvable")?;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_vec(all).map_err(|e| e.to_string())?;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&file)
        .map_err(|e| e.to_string())?;
    f.write_all(&json).map_err(|e| e.to_string())
}

#[cfg(target_os = "linux")]
fn set_password_os(user: &str, password: &str) -> Result<(), String> {
    let mut all = read_credentials();
    all.insert(user.to_string(), password.to_string());
    write_credentials(&all)
}

#[cfg(target_os = "linux")]
fn clear_password_os(user: &str) {
    let mut all = read_credentials();
    if all.remove(user).is_some() {
        let _ = write_credentials(&all);
    }
}

#[cfg(target_os = "linux")]
fn get_password_os(user: &str) -> Option<String> {
    read_credentials().remove(user)
}

#[cfg(test)]
mod channel_tests {
    use super::*;

    fn cfg() -> Config {
        let mut c = Config::default();
        c.emulator_paths.insert("eden".into(), "stable.exe".into());
        c.emulator_paths.insert("eden@nightly".into(), "nightly.exe".into());
        c
    }

    #[test]
    fn stable_by_default() {
        assert_eq!(cfg().paths_for(None)["eden"], "stable.exe");
    }

    #[test]
    fn emulator_default_then_game_choice() {
        let mut c = cfg();
        c.emulator_channels.insert("eden".into(), "nightly".into());
        assert_eq!(c.paths_for(None)["eden"], "nightly.exe");
        let game = GameSettings { channel: Some("stable".into()), ..Default::default() };
        assert_eq!(c.paths_for(Some(&game))["eden"], "stable.exe");
        c.emulator_channels.clear();
        let game = GameSettings { channel: Some("nightly".into()), ..Default::default() };
        assert_eq!(c.paths_for(Some(&game))["eden"], "nightly.exe");
    }

    #[test]
    fn nightly_alone() {
        let mut c = cfg();
        c.emulator_paths.remove("eden");
        assert_eq!(c.paths_for(None)["eden"], "nightly.exe");
    }
}
