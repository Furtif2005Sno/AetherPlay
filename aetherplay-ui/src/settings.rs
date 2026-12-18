//! Settings screen: every setting of v0.8.21 (AetherPlay.vue), controller
//! first. Sections on the left, rows on the right; choices open a full-screen
//! list; the player order is changed by picking a controller up (A) and
//! moving it (up / down). The values live in the engine (same config and
//! commands as the web page), reached through `engine::call`.

use super::*;
use crate::engine;
use serde_json::json;

pub const SECTIONS: [&str; 11] = [
    "Lancement des jeux",
    "Affichage",
    "Manette",
    "Manettes et joueurs",
    "Émulateurs",
    "Émulateur par console",
    "Clés Switch",
    "Stockage local",
    "Serveur",
    "Diagnostic",
    "À propos et mises à jour",
];
const PHONES: usize = 3;

/// Row heights (px), same as app.slint.
pub fn row_height(kind: i32) -> f32 {
    match kind {
        0 => 50.0,
        5 => 250.0,
        6 => 46.0,
        _ => 66.0,
    }
}

#[derive(Clone)]
pub enum Act {
    Login,
    Logout,
    Opt(&'static str),
    AppFullscreen,
    Lite,
    Retro,
    Sounds,
    LaunchControls,
    Scale,
    Resolution,
    WebNext,
    ToggleQr,
    Vigem,
    ServerCode,
    Forget,
    Move(usize),
    OrderRefresh,
    OrderAuto,
    PadToggle(usize),
    PadRename(usize),
    PhonePlayer(u64),
    BtPlayer(String),
    Emu(String),
    PlatEmu(String),
    ImportKeys,
    Mii,
    CacheClear,
    ImageClear,
    CacheDelete(String),
    OpenLog,
    UpdateCheck,
    UpdateShow,
    Changelog,
}

#[derive(Clone, Copy)]
pub enum EmuOp {
    Install,
    PickExe,
    Remove,
    ImportSave,
    PickSaves,
    DefaultSaves,
    /// The nightly build is used by default (true) or the stable one.
    Channel(bool),
}

#[derive(Clone)]
pub enum Pick {
    Dl(crate::downloads::DPick),
    Scale(f64),
    Res(Option<[u32; 2]>),
    Phone(u64, u8),
    Bt(String, u8),
    PlatEmu(String, Option<String>),
    Emu(String, EmuOp),
    ForgetPhones,
    ClearCache,
    Nothing,
    /// Game page, remote play, notifications (social.rs).
    Social(crate::social::SPick),
    Game(crate::gamepage::GPick),
    Filter(crate::filters::FPick),
}

pub struct Picker {
    pub title: String,
    pub items: Vec<(String, Pick)>,
    pub focus: usize,
    /// Shown as the notifications dropdown under the bell.
    pub dropdown: bool,
}

/// One row: kind 0 info, 1 toggle, 2 choice, 3 buttons, 4 player slot,
/// 5 QR code, 6 sub-title. Rows without buttons cannot take the focus.
#[derive(Default, Clone)]
pub struct Row {
    pub kind: i32,
    pub title: String,
    pub value: String,
    pub desc: String,
    pub on: bool,
    pub tag: String,
    pub dim: bool,
    pub buttons: Vec<(String, Act)>,
}

/// Interface-only preferences (the web version kept them in the page).
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct Prefs {
    #[serde(default = "yes")]
    pub retro_bars: bool,
    /// Soft menu sounds (off: silent, as before).
    #[serde(default)]
    pub nav_sounds: bool,
    /// The controls of the game's console while it gets ready.
    #[serde(default = "yes")]
    pub launch_controls: bool,
    /// Zoom "Auto" gives on this machine (from the engine), for the start.
    #[serde(default = "one")]
    pub auto_scale: f64,
    /// Last version started (its "Nouveautés" were shown).
    #[serde(default)]
    pub seen_version: String,
    /// Notes of the update being installed (version, notes), shown after it.
    #[serde(default)]
    pub pending_notes: Option<(String, String)>,
}
fn one() -> f64 {
    1.0
}

/// The system's own scale (Windows: the screen's DPI setting).
fn system_scale() -> f64 {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn SetProcessDpiAwarenessContext(ctx: isize) -> i32;
            fn GetDpiForSystem() -> u32;
        }
        // SAFETY: plain calls; -4 = per-monitor aware v2 (what winit sets too).
        let dpi = unsafe {
            SetProcessDpiAwarenessContext(-4);
            GetDpiForSystem()
        };
        if dpi > 0 {
            return dpi as f64 / 96.0;
        }
    }
    1.0
}

/// Interface zoom, applied when the window is created (changing it on the
/// fly would put the mouse out of step): SLINT_SCALE_FACTOR.
pub fn startup_scale() {
    if std::env::var("SLINT_SCALE_FACTOR").is_ok() {
        return;
    }
    let chosen = romm::ui_config()["ui_scale"].as_f64().unwrap_or(0.0);
    let zoom = if chosen > 0.0 { chosen } else { load_prefs().auto_scale };
    if (zoom - 1.0).abs() > 0.001 {
        // SAFETY: at start, before any other thread exists.
        unsafe { std::env::set_var("SLINT_SCALE_FACTOR", format!("{}", system_scale() * zoom)) };
    }
}

/// Starts the interface again (new zoom); the engine keeps running.
pub fn restart() {
    if let Ok(me) = std::env::current_exe() {
        let mut cmd = std::process::Command::new(me);
        cmd.env_remove("SLINT_SCALE_FACTOR");
        if cmd.spawn().is_ok() {
            let _ = slint::quit_event_loop();
        }
    }
}
fn yes() -> bool {
    true
}

fn prefs_file() -> PathBuf {
    romm::config_dir().join("ui.json")
}

pub fn load_prefs() -> Prefs {
    std::fs::read(prefs_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Prefs { retro_bars: true, launch_controls: true, auto_scale: 1.0, ..Default::default() })
}

pub fn save_prefs(p: &Prefs) {
    if let Ok(b) = serde_json::to_vec_pretty(p) {
        let _ = std::fs::write(prefs_file(), b);
    }
}

#[derive(Default)]
pub struct State {
    pub section: usize,
    /// 0: section list, 1: rows.
    pub part: u8,
    pub row: usize,
    pub btn: usize,
    pub picker: Option<Picker>,
    pub moving: Option<usize>,
    pub notice: String,
    pub error: String,
    pub settings: Value,
    pub display: Value,
    pub catalog: Vec<Value>,
    pub installable: Vec<String>,
    pub save_dirs: Value,
    pub cache: Vec<Value>,
    pub image_cache: u64,
    pub switch_keys: Vec<Value>,
    pub phone: Value,
    pub order: Vec<Value>,
    pub order_loading: bool,
    pub server_code: Value,
    pub web_index: usize,
    /// The web pad QR code is shown on request only.
    pub show_qr: bool,
    /// Emulator installs: progress text or error.
    pub installs: HashMap<String, String>,
    pub vigem_busy: bool,
    pub scroll: f32,
    pub picker_scroll: f32,
    pub prefs: Prefs,
    pub qr: Option<(String, slint::Image)>,
}

fn size_label(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1e9 {
        format!("{:.1} Go", b / 1e9)
    } else if b >= 1e6 {
        format!("{:.0} Mo", b / 1e6)
    } else if b >= 1e3 {
        format!("{:.0} Ko", b / 1e3)
    } else {
        format!("{bytes} o")
    }
}

fn path_label(p: Option<&str>) -> String {
    match p {
        None | Some("") => "Non installé".into(),
        Some(p) if p.starts_with("flatpak:") => format!("Flatpak ({})", &p[8..]),
        Some(p) => p.into(),
    }
}

/// The screen size in pixels, to offer only resolutions that fit.
fn monitor() -> Option<[u32; 2]> {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn EnumDisplaySettingsW(device: *const u16, mode: u32, devmode: *mut u8) -> i32;
        }
        // DEVMODEW (220 bytes): dmSize at 68, dmPelsWidth / dmPelsHeight at
        // 172 / 176. The real mode, whatever the Windows scaling.
        let mut dm = [0u8; 220];
        dm[68..70].copy_from_slice(&220u16.to_le_bytes());
        // SAFETY: buffer of the documented size; -1 = ENUM_CURRENT_SETTINGS.
        if unsafe { EnumDisplaySettingsW(std::ptr::null(), u32::MAX, dm.as_mut_ptr()) } != 0 {
            let w = u32::from_le_bytes(dm[172..176].try_into().unwrap_or_default());
            let h = u32::from_le_bytes(dm[176..180].try_into().unwrap_or_default());
            if w > 0 && h > 0 {
                return Some([w, h]);
            }
        }
    }
    None
}

const RESOLUTIONS: [[u32; 2]; 9] = [
    [1280, 720], [1280, 800], [1366, 768], [1600, 900], [1920, 1080], [1920, 1200], [2560, 1440], [2560, 1600], [3840, 2160],
];

/// Size of the interface's own image cache (covers, backdrops).
fn ui_image_cache() -> (PathBuf, u64) {
    let dir = romm::cache_dir().join("img");
    let size = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|e| e.metadata().ok())
        .map(|m| m.len())
        .sum();
    (dir, size)
}

fn qr_image(text: &str) -> Option<slint::Image> {
    let code = qrcode::QrCode::new(text.as_bytes()).ok()?;
    let n = code.width();
    let colors = code.to_colors();
    let (scale, margin) = (6usize, 2usize);
    let side = (n + margin * 2) * scale;
    let mut buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(side as u32, side as u32);
    let px = buf.make_mut_slice();
    for y in 0..side {
        for x in 0..side {
            let (mx, my) = ((x / scale) as isize - margin as isize, (y / scale) as isize - margin as isize);
            let dark = mx >= 0
                && my >= 0
                && (mx as usize) < n
                && (my as usize) < n
                && colors[my as usize * n + mx as usize] == qrcode::Color::Dark;
            let v = if dark { 0 } else { 255 };
            px[y * side + x] = slint::Rgba8Pixel { r: v, g: v, b: v, a: 255 };
        }
    }
    Some(slint::Image::from_rgba8(buf))
}

/// Runs an engine command off the UI thread, then `then` on it.
pub(crate) fn call(name: &'static str, args: Value, then: impl FnOnce(&mut App, Result<Value, String>) + Send + 'static) {
    rt().spawn(async move {
        let r = engine::call(name, args).await;
        post(move |app| then(app, r));
    });
}

/// After a change: the error if any, then every value again.
fn reload(app: &mut App, r: Result<Value, String>) {
    if let Err(e) = r {
        app.set.error = e;
    }
    app.settings_load();
}

impl App {
    // ---------------------------------------------------------- data

    pub fn open_settings(&mut self) {
        if self.screen != Screen::Settings {
            self.push(Screen::Settings);
        }
        self.zone = 1;
        self.set.part = 0;
        self.set.notice.clear();
        self.set.error.clear();
        self.settings_load();
        if self.set.catalog.is_empty() {
            call("catalog", Value::Null, |app, r| app.set.catalog = r.ok().and_then(|v| v.as_array().cloned()).unwrap_or_default());
            call("installable", Value::Null, |app, r| {
                app.set.installable = r.ok().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
            });
        }
    }

    /// Reloads every value shown (after any change).
    pub fn settings_load(&mut self) {
        call("get_settings", Value::Null, |app, r| match r {
            Ok(v) => app.set.settings = v,
            Err(e) => app.set.error = format!("Réglages indisponibles : {e}"),
        });
        call("display_info", Value::Null, |app, r| {
            if let Ok(v) = r {
                app.set.display = v;
            }
        });
        call("save_dirs", Value::Null, |app, r| app.set.save_dirs = r.unwrap_or_default());
        call("cache_list", Value::Null, |app, r| app.set.cache = r.ok().and_then(|v| v.as_array().cloned()).unwrap_or_default());
        call("image_cache_size", Value::Null, |app, r| app.set.image_cache = r.ok().and_then(|v| v.as_u64()).unwrap_or(0));
        call("switch_keys_status", Value::Null, |app, r| {
            app.set.switch_keys = r.ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
        });
        self.settings_phone();
    }

    pub fn settings_phone(&mut self) {
        call("phone_status", Value::Null, |app, r| {
            if let Ok(v) = r {
                app.set.phone = v;
                app.update_qr();
            }
        });
    }

    fn load_order(&mut self) {
        self.set.order_loading = true;
        call("detect_controllers", Value::Null, |app, r| {
            app.set.order_loading = false;
            match r {
                Ok(v) => {
                    app.set.order = v.as_array().cloned().unwrap_or_default();
                    if app.set.order.is_empty() {
                        app.set.notice = "Aucune manette détectée : appuie sur un bouton de la manette puis Actualiser.".into();
                    }
                }
                Err(e) => app.set.error = e,
            }
        });
    }

    fn web_urls(&self) -> Vec<String> {
        let p = &self.set.phone;
        let mut addr: Vec<String> =
            p["addresses"].as_array().into_iter().flatten().filter_map(|a| a.as_str().map(str::to_owned)).collect();
        let private = |a: &String| {
            let s = a.as_str();
            let b = s.split('.').nth(1).and_then(|x| x.parse::<u8>().ok()).unwrap_or(0);
            !(s.starts_with("192.168") || s.starts_with("10.") || (s.starts_with("172.") && (16..=31).contains(&b)))
        };
        addr.sort_by_key(private);
        let (port, pin) = (p["port"].as_u64().unwrap_or(0), p["pin"].as_str().unwrap_or(""));
        addr.iter().map(|a| format!("http://{a}:{port}/?pin={pin}")).collect()
    }

    fn update_qr(&mut self) {
        let urls = self.web_urls();
        let Some(url) = urls.get(self.set.web_index.min(urls.len().saturating_sub(1))).cloned() else {
            self.set.qr = None;
            return;
        };
        if self.set.qr.as_ref().is_none_or(|(u, _)| *u != url) {
            self.set.qr = qr_image(&url).map(|img| (url, img));
        }
    }

    /// Applies the display settings (zoom, effects, window size, retro bars).
    pub fn apply_display(&mut self) {
        let cfg = romm::ui_config();
        let chosen = cfg["ui_scale"].as_f64().unwrap_or(0.0);
        // "Auto" as the engine sees this machine, kept for the next start.
        if let Some(auto) = self.set.display["auto"].as_f64()
            && (auto - self.set.prefs.auto_scale).abs() > 0.001
        {
            self.set.prefs.auto_scale = auto;
            save_prefs(&self.set.prefs);
        }
        let _ = chosen;
        let lite = cfg["lite_effects"].as_bool().unwrap_or(cfg!(target_os = "linux"));
        self.ui.global::<Theme>().set_effects(!lite);
        self.ui.global::<Theme>().set_retro(self.set.prefs.retro_bars);
        crate::sounds::set_enabled(self.set.prefs.nav_sounds);
    }

    pub fn apply_window_size(&self) {
        let w = self.ui.window();
        if w.is_fullscreen() {
            return;
        }
        let size: Option<[u32; 2]> = serde_json::from_value(romm::ui_config()["window_size"].clone()).ok().flatten();
        if let Some([sw, sh]) = size {
            w.set_size(slint::PhysicalSize::new(sw, sh));
            if let Some([mw, mh]) = monitor() {
                w.set_position(slint::PhysicalPosition::new((mw as i32 - sw as i32) / 2, (mh as i32 - sh as i32) / 2));
            }
        }
    }

    // ---------------------------------------------------------- rows

    pub fn settings_rows(&self) -> Vec<Row> {
        if self.set.section == 10 {
            return self.about_rows();
        }
        let s = &self.set;
        let cfg = &s.settings;
        let on = |k: &str| cfg[k].as_bool().unwrap_or(false);
        let toggle = |title: &str, desc: &str, value: bool, act: Act| Row {
            kind: 1,
            title: title.into(),
            desc: desc.into(),
            on: value,
            buttons: vec![(String::new(), act)],
            ..Default::default()
        };
        let choice = |title: &str, value: String, desc: String, act: Act| Row {
            kind: 2,
            title: title.into(),
            value,
            desc,
            buttons: vec![(String::new(), act)],
            ..Default::default()
        };
        let info = |title: &str, value: String| Row { kind: 0, title: title.into(), value, ..Default::default() };
        let sub = |title: &str| Row { kind: 6, title: title.into(), ..Default::default() };
        let buttons = |title: &str, value: String, desc: &str, b: Vec<(&str, Act)>| Row {
            kind: 3,
            title: title.into(),
            value,
            desc: desc.into(),
            buttons: b.into_iter().map(|(l, a)| (l.to_string(), a)).collect(),
            ..Default::default()
        };
        let mut v = Vec::new();
        match s.section {
            0 => {
                v.push(toggle("Plein écran", "Démarre les émulateurs en plein écran.", on("fullscreen"), Act::Opt("fullscreen")));
                v.push(toggle(
                    "Région Europe, en français",
                    "Eden et Eglantine démarrent en région Europe et en français, tant que tu n'as pas choisi autre chose dans l'émulateur.",
                    on("emu_europe_fr"),
                    Act::Opt("emu_europe_fr"),
                ));
                if cfg!(target_os = "linux") {
                    v.push(toggle(
                        "Installer en Flatpak",
                        "Sous Linux, « Installer » prend la version Flatpak de Flathub quand elle existe (sinon l'AppImage). Dolphin passe toujours par Flathub. Les émulateurs déjà installés en Flatpak sont détectés tout seuls.",
                        on("prefer_flatpak"),
                        Act::Opt("prefer_flatpak"),
                    ));
                }
                v.push(info("Chaque jeu peut avoir ses propres réglages", "sur la page du jeu".into()));
            }
            1 => {
                v.push(toggle(
                    "AetherPlay en plein écran",
                    "Interface immersive façon console, sur tout l'écran. Bascule aussi avec F11, Select ou le bouton en haut à droite ; le choix est gardé au prochain démarrage.",
                    self.ui.window().is_fullscreen(),
                    Act::AppFullscreen,
                ));
                let d = &s.display;
                let auto = d["auto"].as_f64().unwrap_or(1.0);
                let chosen = d["chosen"].as_f64().unwrap_or(0.0);
                let pct = |x: f64| format!("{} %", (x * 100.0).round());
                v.push(choice(
                    "Taille de l'interface",
                    if chosen > 0.0 { pct(chosen) } else { format!("Auto ({})", pct(auto)) },
                    format!(
                        "Auto : {} sur cet appareil{}. Changer la taille redémarre l'interface.",
                        pct(auto),
                        if d["handheld"] == true { " (console portable détectée)" } else { "" }
                    ),
                    Act::Scale,
                ));
                let win: Option<[u32; 2]> = serde_json::from_value(d["window"].clone()).ok().flatten();
                let mon = monitor();
                v.push(choice(
                    "Résolution de la fenêtre",
                    win.map(|[w, h]| format!("{w} × {h}")).unwrap_or("Libre".into()),
                    format!(
                        "En mode fenêtré{}. En plein écran, l'écran garde sa propre résolution.",
                        mon.map(|[w, h]| format!(" (écran : {w} × {h})")).unwrap_or_default()
                    ),
                    Act::Resolution,
                ));
                v.push(toggle(
                    "Effets visuels allégés",
                    "Sans fond animé ni lueurs : l'interface reste fluide sur les machines modestes. Activé par défaut sous Linux (SteamOS, consoles portables).",
                    !self.ui.global::<Theme>().get_effects(),
                    Act::Lite,
                ));
                v.push(toggle(
                    "Barres de chargement rétro",
                    "Pendant la préparation d'un jeu, la barre prend le style de l'époque de sa console (8-bit, 16-bit, Windows XP, Windows 7…). Désactivé : barre moderne violet → orange.",
                    s.prefs.retro_bars,
                    Act::Retro,
                ));
                v.push(toggle(
                    "Sons de navigation",
                    "Petits sons discrets quand tu te déplaces dans les menus à la manette ou au clavier.",
                    s.prefs.nav_sounds,
                    Act::Sounds,
                ));
            }
            2 => {
                v.push(toggle(
                    "Quitter le jeu avec Select + Start",
                    "Maintenir Select + Start 1,5 seconde ferme l'émulateur et revient à AetherPlay (la sauvegarde est envoyée comme d'habitude).",
                    on("quit_combo"),
                    Act::Opt("quit_combo"),
                ));
                v.push(toggle(
                    "Menu en jeu avec Select + Start",
                    "Maintenir Select + Start 1 seconde met le jeu en pause et ouvre un menu : reprendre, sauvegarde rapide, charger, quitter, avec les commandes du jeu. Remplace la fermeture directe.",
                    on("ingame_menu"),
                    Act::Opt("ingame_menu"),
                ));
                v.push(toggle(
                    "Afficher les commandes au lancement",
                    "Pendant la préparation d'un jeu, un schéma de manette montre ce que fait chaque bouton dans ce jeu. Aussi dans « Commandes » sur la page du jeu.",
                    s.prefs.launch_controls,
                    Act::LaunchControls,
                ));
                v.push(sub("Commandes"));
                for (b, what) in [
                    ("Croix / stick gauche", "se déplacer"),
                    ("A", "valider"),
                    ("B", "retour"),
                    ("Y", "rechercher"),
                    ("LB / RB", "onglet précédent / suivant"),
                    ("LT / RT", "page précédente / suivante"),
                    ("Start", "réglages"),
                    ("Select", "plein écran / fenêtré"),
                    ("Select + Start (1,5 s)", "quitter le jeu (ou menu en jeu, 1 s)"),
                ] {
                    v.push(info(b, what.into()));
                }
            }
            PHONES => self.phone_rows(&mut v),
            4 => {
                for e in &s.catalog {
                    let id = e["id"].as_str().unwrap_or_default();
                    let path = cfg["emulator_paths"][id].as_str();
                    let saves: Vec<&str> =
                        s.save_dirs[id].as_array().into_iter().flatten().filter_map(|x| x.as_str()).collect();
                    let plats: Vec<&str> = e["platforms"].as_array().into_iter().flatten().filter_map(|x| x.as_str()).collect();
                    let value = match s.installs.get(id) {
                        Some(t) => t.clone(),
                        None if path.is_some() => "Installé".into(),
                        None => "Non installé".into(),
                    };
                    v.push(Row {
                        kind: 2,
                        title: e["name"].as_str().unwrap_or(id).into(),
                        tag: if e["experimental"] == true { "expérimental".into() } else { String::new() },
                        value,
                        dim: path.is_none(),
                        desc: format!(
                            "{}\n{}\nSauvegardes : {}",
                            plats.join(", "),
                            path_label(path),
                            if saves.is_empty() { "pas de synchronisation".into() } else { saves.join(" · ") }
                        ),
                        buttons: vec![(String::new(), Act::Emu(id.into()))],
                        ..Default::default()
                    });
                }
                if s.catalog.is_empty() {
                    v.push(info("Chargement…", String::new()));
                }
            }
            5 => {
                for (platform, emus) in self.shared_platforms() {
                    let cur = cfg["platform_emulators"][&platform].as_str();
                    let name = cur
                        .and_then(|id| emus.iter().find(|e| e["id"] == id))
                        .and_then(|e| e["name"].as_str())
                        .unwrap_or("Automatique");
                    let names: Vec<&str> = emus.iter().filter_map(|e| e["name"].as_str()).collect();
                    let label = self
                        .platforms
                        .iter()
                        .find(|p| p.slug == platform || p.fs_slug == platform)
                        .map(|p| p.name.clone())
                        .unwrap_or_else(|| platform.to_uppercase());
                    v.push(choice(
                        &label,
                        name.into(),
                        format!("Émulateurs possibles : {}.", names.join(", ")),
                        Act::PlatEmu(platform.clone()),
                    ));
                }
            }
            6 => {
                v.push(buttons(
                    "Clés de ta Switch",
                    String::new(),
                    "Les jeux Switch ont besoin du fichier prod.keys de ta console (et de title.keys s'il est à côté). Il est installé dans tous tes émulateurs Switch. Au lancement, un émulateur sans clés reçoit celles d'un autre.",
                    vec![("Importer mes clés…", Act::ImportKeys)],
                ));
                v.push(buttons(
                    "Mes Mii",
                    String::new(),
                    "Crée et modifie tes Mii, dessinés avec les graphismes de ton propre firmware. Ils sont enregistrés dans tes émulateurs Switch.",
                    vec![("Ouvrir l'éditeur de Mii", Act::Mii)],
                ));
                for k in &s.switch_keys {
                    let mut r = info(
                        k["name"].as_str().unwrap_or(""),
                        if k["keys"] == true { "Clés présentes".into() } else { "Clés manquantes".into() },
                    );
                    r.dim = k["keys"] != true;
                    v.push(r);
                }
                if s.switch_keys.is_empty() {
                    v.push(info("Aucun émulateur Switch installé", "Eden, Eglantine".into()));
                }
            }
            7 => {
                let total: u64 = s.cache.iter().filter_map(|e| e["bytes"].as_u64()).sum();
                v.push(buttons(
                    "ROMs téléchargées",
                    size_label(total),
                    "Les sauvegardes ne sont pas touchées.",
                    if s.cache.is_empty() { vec![] } else { vec![("Tout supprimer", Act::CacheClear)] },
                ));
                let (_, ui_imgs) = ui_image_cache();
                v.push(buttons(
                    "Jaquettes et images en cache",
                    size_label(s.image_cache + ui_imgs),
                    "Gardées sur l'ordinateur pour faire défiler la bibliothèque sans les retélécharger.",
                    vec![("Vider", Act::ImageClear)],
                ));
                if !s.cache.is_empty() {
                    v.push(sub("ROMs"));
                }
                for e in &s.cache {
                    v.push(buttons(
                        e["name"].as_str().unwrap_or(""),
                        format!("{} · {}", e["platform"].as_str().unwrap_or(""), size_label(e["bytes"].as_u64().unwrap_or(0))),
                        "",
                        vec![("Supprimer", Act::CacheDelete(e["path"].as_str().unwrap_or("").into()))],
                    ));
                }
            }
            8 => {
                v.push(info("Serveur RomM", cfg["server_url"].as_str().unwrap_or("").into()));
                v.push(info("Compte", cfg["username"].as_str().unwrap_or("").into()));
                v.push(buttons(
                    "Changer de serveur ou de compte",
                    String::new(),
                    "Ouvre l'écran de connexion : nouvelle adresse, autre compte. L'interface redémarre sur le nouveau compte.",
                    vec![("Changer", Act::Login)],
                ));
                v.push(buttons(
                    "Se déconnecter",
                    String::new(),
                    "Oublie le mot de passe de cet appareil ; l'écran de connexion s'affiche.",
                    vec![("Se déconnecter", Act::Logout)],
                ));
            }
            _ => {
                v.push(buttons(
                    "Journal de diagnostic",
                    String::new(),
                    "Connexion au serveur, lancements et synchronisation des sauvegardes (sans mot de passe). À envoyer en cas de problème.",
                    vec![("Afficher le fichier", Act::OpenLog)],
                ));
            }
        }
        v
    }

    fn phone_rows(&self, v: &mut Vec<Row>) {
        let s = &self.set;
        let p = &s.phone;
        let info = |title: &str, value: String| Row { kind: 0, title: title.into(), value, ..Default::default() };
        let sub = |title: &str| Row { kind: 6, title: title.into(), ..Default::default() };
        if p.is_null() {
            v.push(info("Chargement…", String::new()));
            return;
        }
        let strs = |k: &str| -> Vec<String> {
            p[k].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_owned)).collect()
        };
        v.push(sub("Manette Android · RetroTogether"));
        v.push(Row {
            kind: 3,
            title: "Code d'association".into(),
            value: p["pin"].as_str().unwrap_or("").into(),
            desc: "Dans l'app AetherPlay sur Android (même Wi-Fi), choisis cet ordinateur puis tape ce code, une seule fois. Chaque téléphone connecté est un joueur : plusieurs téléphones = partie à plusieurs.".into(),
            buttons: vec![("Oublier les téléphones".into(), Act::Forget)],
            ..Default::default()
        });
        let addresses = strs("addresses");
        v.push(Row {
            kind: 0,
            title: "Adresse de cet ordinateur".into(),
            value: if addresses.is_empty() { "aucune".into() } else { addresses.join(" · ") },
            ..Default::default()
        });
        let web = s.settings["web_pad"].as_bool().unwrap_or(true);
        v.push(Row {
            kind: 1,
            title: "Manette web (sans app)".into(),
            desc: "N'importe quel téléphone (iPhone, Android) devient une manette dans son navigateur, sur le même Wi-Fi : scanne le QR code. Même code d'association, Wi-Fi uniquement.".into(),
            on: web,
            buttons: vec![(String::new(), Act::Opt("web_pad"))],
            ..Default::default()
        });
        let urls = self.web_urls();
        if web && !urls.is_empty() {
            let url = urls[s.web_index.min(urls.len() - 1)].clone();
            if s.show_qr {
                let mut b: Vec<(String, Act)> = vec![("Masquer le QR code".into(), Act::ToggleQr)];
                if urls.len() > 1 {
                    b.push(("Autre adresse".into(), Act::WebNext));
                }
                v.push(Row {
                    kind: 5,
                    title: "Scanne avec l'appareil photo du téléphone".into(),
                    value: url,
                    desc: "Sur iPhone : Partager › « Sur l'écran d'accueil » pour l'avoir en plein écran comme une app.".into(),
                    buttons: b,
                    ..Default::default()
                });
            } else {
                v.push(Row {
                    kind: 3,
                    title: "QR code de la manette web".into(),
                    value: url,
                    desc: "Affiche le QR code à scanner avec l'appareil photo du téléphone (ou ouvre cette adresse dans son navigateur).".into(),
                    buttons: vec![("Afficher le QR code".into(), Act::ToggleQr)],
                    ..Default::default()
                });
            }
        }
        let virt = p["virtual"] == true;
        let os = p["os"].as_str().unwrap_or("");
        v.push(Row {
            kind: 3,
            title: "Manette en Wi-Fi pour les jeux".into(),
            value: if virt { "disponible" } else if os == "macos" { "impossible sur Mac" } else { "indisponible" }.into(),
            desc: if virt {
                "Sans Bluetooth, le téléphone pilote aussi les jeux en Wi-Fi."
            } else if os == "windows" {
                "Sans Bluetooth, le téléphone ne pilote que les menus. Pour les jeux en Wi-Fi, installe le pilote gratuit ViGEmBus (Windows demandera l'autorisation), ou connecte le téléphone en Bluetooth."
            } else if os == "macos" {
                "macOS n'autorise pas les manettes virtuelles : connecte le téléphone en Bluetooth pour jouer."
            } else {
                "Accès à /dev/uinput refusé : connecte le téléphone en Bluetooth pour jouer."
            }
            .into(),
            buttons: if !virt && os == "windows" {
                vec![(if s.vigem_busy { "Installation…" } else { "Installer le pilote" }.into(), Act::Vigem)]
            } else {
                vec![]
            },
            ..Default::default()
        });
        let code = &s.server_code;
        v.push(Row {
            kind: 3,
            title: "Téléphone en Bluetooth seul".into(),
            value: if code.is_null() {
                String::new()
            } else {
                let min = code["expires_in"].as_f64().map(|e| format!(" (valable {} min)", (e / 60.0).round())).unwrap_or_default();
                format!("{} · code {}{min}", code["server"].as_str().unwrap_or(""), code["code"].as_str().unwrap_or(""))
            },
            desc: "Sans réseau commun : le téléphone lit le jeu en cours et son numéro de joueur directement sur ton serveur RomM. À faire une fois : génère un code, puis dans l'app (Connexion > Serveur RomM) tape l'adresse du serveur et ce code.".into(),
            buttons: vec![("Générer un code".into(), Act::ServerCode)],
            ..Default::default()
        });

        // Player order: every controller, in the order used at the next launch.
        v.push(sub("Ordre des joueurs"));
        let mut n = 0;
        for (i, pad) in s.order.iter().enumerate() {
            let idle = pad["idle"] == true;
            if !idle {
                n += 1;
            }
            let name = pad["name"].as_str().unwrap_or("");
            let off = pad["off"] == true;
            if off && !idle {
                n -= 1;
            }
            let what = match pad["kind"].as_str() {
                Some("wifi") => format!("téléphone {}", pad["device"].as_str().unwrap_or("")),
                Some("bluetooth") => "Android, Bluetooth".to_string(),
                _ => name.to_string(),
            };
            let fun = pad["fun"].as_str().unwrap_or("");
            v.push(Row {
                kind: 4,
                tag: if off { "off".into() } else if idle { "ignorée".into() } else { format!("J{n}") },
                title: if fun.is_empty() { what } else { format!("{fun}  ·  {what}") },
                dim: idle || off,
                on: s.moving == Some(i),
                desc: "A : prendre la manette, puis haut / bas pour changer sa place, A pour la poser. Ordre appliqué au prochain lancement (Eden, Eglantine, PCSX2, DuckStation, Dolphin). Une manette Android dont l'app est fermée est ignorée automatiquement.".into(),
                buttons: vec![(String::new(), Act::Move(i))],
                ..Default::default()
            });
        }
        let mut b: Vec<(String, Act)> = vec![(
            if s.order_loading { "Recherche…" } else if s.order.is_empty() { "Afficher les manettes" } else { "Actualiser" }.into(),
            Act::OrderRefresh,
        )];
        if !s.order.is_empty() {
            b.push(("Ordre automatique".into(), Act::OrderAuto));
        }
        v.push(Row {
            kind: 3,
            title: if s.order.is_empty() { "Manettes".into() } else { format!("{} manette(s)", s.order.len()) },
            desc: "Une manette Bluetooth apparaît après un appui sur l'un de ses boutons. En Bluetooth seul, l'émulateur numérote les joueurs dans l'ordre de connexion des manettes ; pour J1 / J2 garantis, connecte aussi les téléphones en Wi-Fi (ou partage de connexion USB).".into(),
            buttons: b,
            ..Default::default()
        });
        // Each controller: its fun name, turned on or off.
        if !s.order.is_empty() {
            v.push(sub("Mes manettes"));
            for (i, pad) in s.order.iter().enumerate() {
                if pad["key"].as_str().unwrap_or("").is_empty() {
                    continue;
                }
                let off = pad["off"] == true;
                let what = match pad["kind"].as_str() {
                    Some("wifi") => format!("Téléphone (Wi-Fi / web) · {}", pad["device"].as_str().unwrap_or("")),
                    Some("bluetooth") => "Téléphone Android en Bluetooth".to_string(),
                    _ => pad["name"].as_str().unwrap_or("Manette").to_string(),
                };
                v.push(Row {
                    kind: 3,
                    title: pad["fun"].as_str().unwrap_or("Manette").to_string(),
                    value: format!("{what}{}", if off { " · désactivée" } else { "" }),
                    dim: off,
                    desc: "Désactivée, la manette n'apparaît plus du tout dans les jeux : pas de joueur, rien dans l'émulateur (un téléphone garde la navigation dans AetherPlay). Les manettes identiques (même modèle) partagent ce réglage. « Autre nom » lui donne un autre surnom.".into(),
                    buttons: vec![
                        (if off { "Activer".into() } else { "Désactiver".into() }, Act::PadToggle(i)),
                        ("Autre nom".into(), Act::PadRename(i)),
                    ],
                    ..Default::default()
                });
            }
        }
        v.push(Row {
            kind: 1,
            title: "RetroArch : joueurs fixés par AetherPlay".into(),
            desc: "Une manette par joueur dans l'ordre ci-dessus, sans manette fantôme ni manettes fusionnées (pilote SDL, ton retroarch.cfg n'est pas modifié). Désactive pour laisser RetroArch choisir comme avant.".into(),
            on: s.settings["retroarch_players"].as_bool().unwrap_or(true),
            buttons: vec![(String::new(), Act::Opt("retroarch_players"))],
            ..Default::default()
        });
        v.push(Row {
            kind: 1,
            title: "Wiimote automatique (jeux Wii)".into(),
            desc: "Dans Dolphin, chaque manette devient une Wiimote avec Nunchuk : pointeur au stick droit, secouer avec RB, C et Z sur LB et LT. Une manette avec gyroscope (DualSense, Switch Pro…) bouge aussi la Wiimote. Ta config Wiimote est gardée une fois à côté (WiimoteNew.ini.avant-aetherplay).".into(),
            on: s.settings["wii_auto"].as_bool().unwrap_or(false),
            buttons: vec![(String::new(), Act::Opt("wii_auto"))],
            ..Default::default()
        });
        // Started from Steam on Linux (SteamOS game mode).
        if s.settings["under_steam"].as_bool().unwrap_or(false) {
            v.push(Row {
                kind: 1,
                title: "Laisser Steam Input gérer les manettes".into(),
                desc: "Désactivé (conseillé) : les jeux voient les vraies manettes, celles listées ici, et pas les manettes virtuelles de Steam (qui se ressemblent toutes, et rendaient les téléphones muets en jeu). Active seulement si tu veux tes réglages Steam Input dans les jeux.".into(),
                on: s.settings["steam_input"].as_bool().unwrap_or(false),
                buttons: vec![(String::new(), Act::Opt("steam_input"))],
                ..Default::default()
            });
        }

        // Phones: player number of each.
        v.push(sub("Téléphones"));
        let phones = p["phones"].as_array().cloned().unwrap_or_default();
        for ph in &phones {
            let player = ph["player"].as_u64().unwrap_or(1);
            v.push(Row {
                kind: 2,
                tag: format!("J{player}"),
                title: ph["name"].as_str().unwrap_or("Téléphone").into(),
                value: format!("Joueur {player}"),
                desc: "Numéro de joueur de ce téléphone.".into(),
                buttons: vec![(String::new(), Act::PhonePlayer(ph["id"].as_u64().unwrap_or(0)))],
                ..Default::default()
            });
        }
        let bt_names = strs("bluetooth_phones");
        for name in &bt_names {
            let ov = p["overrides"][name].as_u64();
            v.push(Row {
                kind: 2,
                tag: "Bluetooth".into(),
                title: name.clone(),
                value: ov.map(|n| format!("Joueur {n}")).unwrap_or("Auto".into()),
                desc: "Numéro de joueur appliqué au prochain lancement (Eden, Eglantine, PCSX2, DuckStation, Dolphin ; RetroArch numérote dans l'ordre de connexion des manettes).".into(),
                buttons: vec![(String::new(), Act::BtPlayer(name.clone()))],
                ..Default::default()
            });
        }
        let bt: Vec<u64> = p["bluetooth"].as_array().into_iter().flatten().filter_map(|x| x.as_u64()).collect();
        for n in &bt {
            v.push(Row { kind: 0, tag: format!("J{n}"), title: "Téléphone en Bluetooth".into(), ..Default::default() });
        }
        if phones.is_empty() && bt.is_empty() && bt_names.is_empty() {
            v.push(info("Aucun téléphone connecté.", String::new()));
        }
    }

    /// Consoles more than one emulator can run, with their candidates.
    fn shared_platforms(&self) -> Vec<(String, Vec<Value>)> {
        let mut by: std::collections::BTreeMap<String, Vec<Value>> = Default::default();
        for e in &self.set.catalog {
            for p in e["platforms"].as_array().into_iter().flatten().filter_map(|p| p.as_str()) {
                by.entry(p.to_string()).or_default().push(e.clone());
            }
        }
        by.into_iter().filter(|(_, e)| e.len() > 1).collect()
    }

    // ---------------------------------------------------------- render

    pub fn render_settings(&mut self) {
        let rows = self.settings_rows();
        let focusable: Vec<usize> = rows.iter().enumerate().filter(|(_, r)| !r.buttons.is_empty()).map(|(i, _)| i).collect();
        if self.set.part == 1 && !focusable.contains(&self.set.row) {
            match focusable.iter().find(|&&i| i >= self.set.row).or(focusable.last()) {
                Some(&i) => self.set.row = i,
                None => self.set.part = 0,
            }
        }
        if let Some(r) = rows.get(self.set.row) {
            self.set.btn = self.set.btn.min(r.buttons.len().saturating_sub(1));
        }
        // Keep the focused row visible (controller / keyboard).
        let view = (self.ui.get_settings_view_height()).max(100.0);
        let mut y = 0.0;
        let mut total = 0.0;
        let mut at = (0.0, 0.0);
        for (i, r) in rows.iter().enumerate() {
            let h = row_height(r.kind);
            if i == self.set.row {
                at = (y, h);
            }
            y += h + 8.0;
            total = y;
        }
        if self.set.part == 1 && self.last_nav.elapsed() < std::time::Duration::from_millis(400) {
            self.set.scroll = keep_visible(self.set.scroll, at.0, at.1, view, total - view, 24.0);
        }
        self.set.scroll = self.set.scroll.clamp(0.0, (total - view).max(0.0));
        // Same buttons as shown: keep their model, else the buttons are
        // rebuilt under the mouse on every refresh and clicks get lost.
        let old = &self.models.set_rows;
        let model: Vec<SRow> = rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let labels: Vec<SharedString> = r.buttons.iter().map(|(l, _)| SharedString::from(l.as_str())).collect();
                let buttons = old
                    .row_data(i)
                    .map(|o| o.buttons)
                    .filter(|b| b.row_count() == labels.len() && b.iter().zip(&labels).all(|(a, b)| a == *b))
                    .unwrap_or_else(|| ModelRc::new(VecModel::from(labels)));
                SRow {
                    kind: r.kind,
                    title: r.title.clone().into(),
                    value: r.value.clone().into(),
                    desc: r.desc.clone().into(),
                    on: r.on,
                    tag: r.tag.clone().into(),
                    dim: r.dim,
                    buttons,
                }
            })
            .collect();
        sync(&self.models.set_rows, model);
        let ui = &self.ui;
        ui.set_set_section(self.set.section as i32);
        ui.set_set_part(self.set.part as i32);
        ui.set_set_row(self.set.row as i32);
        ui.set_set_btn(self.set.btn as i32);
        ui.set_set_moving(self.set.moving.is_some());
        ui.set_set_scroll(self.set.scroll);
        ui.set_set_notice(self.set.notice.clone().into());
        ui.set_set_error(self.set.error.clone().into());
        let desc = rows.get(self.set.row).filter(|_| self.set.part == 1).map(|r| r.desc.clone()).unwrap_or_default();
        ui.set_set_desc(desc.into());
        ui.set_set_qr(self.set.qr.as_ref().map(|(_, i)| i.clone()).unwrap_or_default());
    }

    /// The choice list, over any screen.
    pub fn render_picker(&mut self) {
        let ui = &self.ui;
        match &self.set.picker {
            Some(p) if p.dropdown => {
                ui.set_picker_open(false);
                ui.set_notif_open(true);
                let rows: Vec<crate::NotifRow> = self
                    .soc
                    .notifs
                    .iter()
                    .map(|n| crate::NotifRow {
                        title: n.title.as_str().into(),
                        body: n.body.as_str().into(),
                        kind: n.kind,
                        unread: n.fresh,
                        invite: n.invite.is_some(),
                    })
                    .collect();
                let n = rows.len();
                sync(&self.models.notif_rows, rows);
                ui.set_picker_focus(p.focus as i32);
                let (row, view) = (78.0, 440.0);
                let at = p.focus.min(n.saturating_sub(1)) as f32 * row;
                self.set.picker_scroll = keep_visible(self.set.picker_scroll, at, row, view, n as f32 * row + 6.0 - view, 0.0);
                ui.set_picker_scroll(self.set.picker_scroll);
            }
            Some(p) => {
                ui.set_notif_open(false);
                ui.set_picker_open(true);
                ui.set_picker_title(p.title.clone().into());
                let items: Vec<SharedString> = p.items.iter().map(|(l, _)| l.as_str().into()).collect();
                sync(&self.models.picker, items);
                ui.set_picker_focus(p.focus as i32);
                let view = 520.0;
                self.set.picker_scroll =
                    keep_visible(self.set.picker_scroll, p.focus as f32 * 58.0, 58.0, view, p.items.len() as f32 * 58.0 - view, 0.0);
                ui.set_picker_scroll(self.set.picker_scroll);
            }
            None => {
                ui.set_picker_open(false);
                ui.set_notif_open(false);
            }
        }
    }

    pub fn settings_hints(&self, v: &mut Vec<Hint>) {
        let h = |b: &str, l: &str| Hint { button: b.into(), label: l.into() };
        if self.set.picker.is_some() {
            v.push(h("A", "Choisir"));
            v.push(h("B", "Annuler"));
        } else if self.set.moving.is_some() {
            v.push(h("↕", "Déplacer"));
            v.push(h("A", "Poser"));
        } else if self.set.part == 0 {
            v.push(h("A", "Ouvrir"));
            v.push(h("B", "Retour"));
        } else {
            v.push(h("A", "Valider"));
            v.push(h("B", "Sections"));
        }
    }

    // ---------------------------------------------------------- input

    fn focusable(&self) -> Vec<usize> {
        self.settings_rows().iter().enumerate().filter(|(_, r)| !r.buttons.is_empty()).map(|(i, _)| i).collect()
    }

    pub fn settings_action(&mut self, a: Action) {
        if let Some(p) = self.set.picker.as_mut() {
            match a {
                Action::Up => p.focus = p.focus.saturating_sub(1),
                Action::Down => p.focus = (p.focus + 1).min(p.items.len().saturating_sub(1)),
                Action::A => self.pick(None),
                Action::B => self.set.picker = None,
                _ => {}
            }
            return;
        }
        if let Some(i) = self.set.moving {
            match a {
                Action::Up | Action::Down => {
                    let j = if a == Action::Up { i.checked_sub(1) } else { Some(i + 1) };
                    if let Some(j) = j.filter(|&j| j < self.set.order.len()) {
                        self.set.order.swap(i, j);
                        self.set.moving = Some(j);
                        self.set.row = (self.set.row as isize + j as isize - i as isize) as usize;
                    }
                }
                Action::A | Action::B => {
                    self.set.moving = None;
                    let order: Vec<Value> = self.set.order.iter().map(|p| p["name"].clone()).collect();
                    call("set_pad_order", json!({ "order": order }), |app, r| {
                        if let Err(e) = r {
                            app.set.error = e;
                        }
                    });
                }
                _ => {}
            }
            return;
        }
        if self.set.part == 0 {
            match a {
                Action::Up if self.set.section == 0 => {
                    self.zone = 0;
                    self.tab_focus = self.tab;
                }
                Action::Up => self.select_section(self.set.section - 1),
                Action::Down => self.select_section((self.set.section + 1).min(SECTIONS.len() - 1)),
                Action::Right | Action::A => {
                    if let Some(&first) = self.focusable().first() {
                        self.set.part = 1;
                        self.set.row = first;
                        self.set.btn = 0;
                    }
                }
                Action::B => {
                    if !self.go_back() {
                        self.zone = 0;
                        self.tab_focus = self.tab;
                    }
                }
                Action::Start => {
                    self.go_back();
                }
                _ => {}
            }
            return;
        }
        let f = self.focusable();
        let pos = f.iter().position(|&i| i == self.set.row).unwrap_or(0);
        let buttons = self.settings_rows().get(self.set.row).map(|r| r.buttons.len()).unwrap_or(0);
        match a {
            Action::Up => match pos.checked_sub(1) {
                Some(p) => {
                    self.set.row = f[p];
                    self.set.btn = 0;
                }
                None => self.set.scroll = 0.0,
            },
            Action::Down => {
                if let Some(&r) = f.get(pos + 1) {
                    self.set.row = r;
                    self.set.btn = 0;
                }
            }
            Action::Left => {
                if self.set.btn > 0 {
                    self.set.btn -= 1;
                } else {
                    self.set.part = 0;
                }
            }
            Action::Right => self.set.btn = (self.set.btn + 1).min(buttons.saturating_sub(1)),
            Action::A => self.settings_activate(self.set.row, self.set.btn),
            Action::B => self.set.part = 0,
            Action::Start => {
                self.go_back();
            }
            _ => {}
        }
    }

    pub fn select_section(&mut self, i: usize) {
        if i != self.set.section {
            self.set.section = i;
            self.set.show_qr = false;
            self.set.row = 0;
            self.set.btn = 0;
            self.set.scroll = 0.0;
            self.set.notice.clear();
            self.set.error.clear();
            if i == PHONES {
                self.settings_phone();
                if self.set.order.is_empty() && !self.set.order_loading {
                    self.load_order();
                }
            }
        }
    }

    pub fn settings_hover(&mut self, row: usize, btn: usize) {
        if self.set.picker.is_some() || self.set.moving.is_some() {
            return;
        }
        if self.last_nav.elapsed() > std::time::Duration::from_millis(450) {
            self.zone = 1;
            self.set.part = 1;
            self.set.row = row;
            self.set.btn = btn;
        }
    }

    pub fn settings_activate(&mut self, row: usize, btn: usize) {
        let Some(act) = self.settings_rows().get(row).and_then(|r| r.buttons.get(btn)).map(|(_, a)| a.clone()) else { return };
        self.zone = 1;
        self.set.part = 1;
        self.set.row = row;
        self.set.btn = btn;
        self.set.notice.clear();
        self.set.error.clear();
        match act {
            Act::Opt(name) => {
                let cur = self.set.settings[name].as_bool().unwrap_or(name == "web_pad" || name == "retroarch_players");
                self.set.settings[name] = json!(!cur);
                call("set_option", json!({ "name": name, "value": !cur }), reload);
                // Wii controls depend on it.
                if name == "wii_auto" {
                    self.gp.controls.clear();
                }
            }
            Act::AppFullscreen => {
                self.toggle_fullscreen();
                if !self.ui.window().is_fullscreen() {
                    self.apply_window_size();
                }
            }
            Act::Lite => {
                let lite = self.ui.global::<Theme>().get_effects();
                call("set_lite_effects", json!({ "lite": lite }), |app, r| {
                    reload(app, r);
                    app.apply_display();
                });
            }
            Act::Retro => {
                self.set.prefs.retro_bars = !self.set.prefs.retro_bars;
                save_prefs(&self.set.prefs);
                self.apply_display();
            }
            Act::LaunchControls => {
                self.set.prefs.launch_controls = !self.set.prefs.launch_controls;
                save_prefs(&self.set.prefs);
            }
            Act::Sounds => {
                self.set.prefs.nav_sounds = !self.set.prefs.nav_sounds;
                save_prefs(&self.set.prefs);
                self.apply_display();
                // A sample right away, so the volume is known.
                crate::sounds::play(crate::sounds::Sound::Select);
            }
            Act::Scale => {
                let auto = self.set.display["auto"].as_f64().unwrap_or(1.0);
                let mut items = vec![(format!("Auto ({} %)", (auto * 100.0).round()), Pick::Scale(0.0))];
                for x in [0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 3.5, 4.0] {
                    items.push((format!("{} %", (x * 100.0f64).round()), Pick::Scale(x)));
                }
                let chosen = self.set.display["chosen"].as_f64().unwrap_or(0.0);
                let focus = items.iter().position(|(_, p)| matches!(p, Pick::Scale(x) if (*x - chosen).abs() < 0.01)).unwrap_or(0);
                self.open_picker("Taille de l'interface", items, focus);
            }
            Act::Resolution => {
                let mon = monitor();
                let mut items = vec![("Libre (taille de la fenêtre)".to_string(), Pick::Res(None))];
                for [w, h] in RESOLUTIONS.iter().copied().filter(|[w, h]| mon.is_none_or(|[mw, mh]| *w <= mw && *h <= mh)) {
                    let screen = if mon == Some([w, h]) { " (écran)" } else { "" };
                    items.push((format!("{w} × {h}{screen}"), Pick::Res(Some([w, h]))));
                }
                let cur: Option<[u32; 2]> = serde_json::from_value(self.set.display["window"].clone()).ok().flatten();
                let focus = items.iter().position(|(_, p)| matches!(p, Pick::Res(r) if *r == cur)).unwrap_or(0);
                self.open_picker("Résolution de la fenêtre", items, focus);
            }
            Act::ToggleQr => self.set.show_qr = !self.set.show_qr,
            Act::WebNext => {
                self.set.web_index = (self.set.web_index + 1) % self.web_urls().len().max(1);
                self.update_qr();
            }
            Act::Vigem => {
                if self.set.vigem_busy {
                    return;
                }
                self.set.vigem_busy = true;
                call("install_vigem", Value::Null, |app, r| {
                    app.set.vigem_busy = false;
                    match r {
                        Ok(_) => app.set.notice = "Pilote ViGEmBus installé.".into(),
                        Err(e) => app.set.error = e,
                    }
                    app.settings_phone();
                });
            }
            Act::ServerCode => call("phone_server_code", Value::Null, |app, r| match r {
                Ok(v) => app.set.server_code = v,
                Err(e) => app.set.error = e,
            }),
            Act::Forget => self.open_picker(
                "Oublier tous les téléphones ? Ils devront retaper le code.",
                vec![("Oublier les téléphones".into(), Pick::ForgetPhones), ("Annuler".into(), Pick::Nothing)],
                1,
            ),
            Act::Move(i) => self.set.moving = Some(i),
            Act::OrderRefresh => self.load_order(),
            Act::PadToggle(i) => {
                let Some(pad) = self.set.order.get(i).cloned() else { return };
                let on = pad["off"] == true;
                if let Some(p) = self.set.order.get_mut(i) {
                    p["off"] = json!(!on);
                }
                call("set_pad_enabled", json!({ "key": pad["key"], "on": on }), |app, r| {
                    if let Err(e) = r {
                        app.set.error = e;
                    }
                    app.load_order();
                });
            }
            Act::PadRename(i) => {
                let Some(pad) = self.set.order.get(i).cloned() else { return };
                call("rename_pad", json!({ "key": pad["key"] }), move |app, r| match r {
                    Ok(n) => {
                        if let Some(p) = app.set.order.get_mut(i) {
                            p["fun"] = n;
                        }
                    }
                    Err(e) => app.set.error = e,
                });
            }
            Act::OrderAuto => call("set_pad_order", json!({ "order": [] }), |app, r| {
                if let Err(e) = r {
                    app.set.error = e;
                }
                app.load_order();
            }),
            Act::PhonePlayer(id) => {
                let items = (1..=4u8).map(|n| (format!("Joueur {n}"), Pick::Phone(id, n))).collect();
                self.open_picker("Numéro de joueur", items, 0);
            }
            Act::BtPlayer(name) => {
                let mut items = vec![("Auto".to_string(), Pick::Bt(name.clone(), 0))];
                items.extend((1..=4u8).map(|n| (format!("Joueur {n}"), Pick::Bt(name.clone(), n))));
                let cur = self.set.phone["overrides"][&name].as_u64().unwrap_or(0) as usize;
                self.open_picker(&format!("Numéro de joueur · {name}"), items, cur);
            }
            Act::Emu(id) => self.emulator_menu(&id),
            Act::PlatEmu(platform) => {
                let emus = self.shared_platforms().into_iter().find(|(p, _)| *p == platform).map(|(_, e)| e).unwrap_or_default();
                let mut items = vec![("Automatique".to_string(), Pick::PlatEmu(platform.clone(), None))];
                for e in &emus {
                    let id = e["id"].as_str().unwrap_or("").to_string();
                    let installed = self.set.settings["emulator_paths"][&id].is_string();
                    let name = e["name"].as_str().unwrap_or("");
                    items.push((
                        if installed { name.to_string() } else { format!("{name} (non installé)") },
                        Pick::PlatEmu(platform.clone(), Some(id)),
                    ));
                }
                let cur = self.set.settings["platform_emulators"][&platform].as_str().map(str::to_owned);
                let focus = items.iter().position(|(_, p)| matches!(p, Pick::PlatEmu(_, c) if *c == cur)).unwrap_or(0);
                self.open_picker(&format!("Émulateur pour {platform}"), items, focus);
            }
            Act::Mii => self.mii_open(),
            Act::ImportKeys => call("pick_path", json!({ "directory": false, "title": "Fichier prod.keys de ta Switch" }), |_, r| {
                let Some(path) = r.ok().and_then(|v| v.as_str().map(str::to_owned)) else { return };
                call("import_switch_keys", json!({ "path": path }), |app, r| {
                    match r {
                        Ok(n) => {
                            app.set.notice = format!(
                                "Clés installées dans {} émulateur(s) Switch (title.keys aussi, s'il était à côté).",
                                n.as_u64().unwrap_or(0)
                            )
                        }
                        Err(e) => app.set.error = e,
                    }
                    app.settings_load();
                });
            }),
            Act::CacheClear => self.open_picker(
                "Supprimer toutes les ROMs téléchargées ? Les sauvegardes ne sont pas touchées.",
                vec![("Tout supprimer".into(), Pick::ClearCache), ("Annuler".into(), Pick::Nothing)],
                1,
            ),
            Act::ImageClear => {
                let (dir, _) = ui_image_cache();
                let _ = std::fs::remove_dir_all(dir);
                call("image_cache_clear", Value::Null, reload);
            }
            Act::CacheDelete(path) => call("cache_delete", json!({ "path": path }), reload),
            Act::UpdateCheck => self.update_check(),
            Act::UpdateShow => self.update_show(),
            Act::Changelog => self.show_changelog(),
            Act::Login => self.open_login(true),
            Act::Logout => call("logout", Value::Null, |app, r| match r {
                Ok(_) => app.open_login(false),
                Err(e) => app.set.error = e,
            }),
            Act::OpenLog => call("open_log", Value::Null, |app, r| {
                if let Err(e) = r {
                    app.set.error = e;
                }
            }),
        }
    }

    fn emulator_menu(&mut self, id: &str) {
        let Some(e) = self.set.catalog.iter().find(|e| e["id"] == id).cloned() else { return };
        let name = e["name"].as_str().unwrap_or(id);
        let installed = self.set.settings["emulator_paths"][id].is_string();
        let mut items = Vec::new();
        if self.set.installable.iter().any(|i| i == id) && !self.set.installs.get(id).is_some_and(|t| t.ends_with('%') || t.ends_with('…')) {
            items.push((if installed { "Réinstaller" } else { "Installer" }.to_string(), Pick::Emu(id.into(), EmuOp::Install)));
        }
        let can_import = e["config_ini"].as_object().is_some_and(|o| !o.is_empty());
        if can_import && installed {
            items.push(("Importer une sauvegarde…".into(), Pick::Emu(id.into(), EmuOp::ImportSave)));
        }
        items.push(("Dossier de sauvegardes…".into(), Pick::Emu(id.into(), EmuOp::PickSaves)));
        if self.set.settings["save_dirs"][id].is_string() {
            items.push(("Dossier de sauvegardes par défaut".into(), Pick::Emu(id.into(), EmuOp::DefaultSaves)));
        }
        items.push(("Choisir l'exécutable…".into(), Pick::Emu(id.into(), EmuOp::PickExe)));
        if installed {
            items.push(("Retirer".into(), Pick::Emu(id.into(), EmuOp::Remove)));
        }
        // Nightly build, installed beside the stable one (recent games).
        let nid = format!("{id}@nightly");
        let has_nightly = self.set.settings["emulator_paths"][&nid].is_string();
        let busy = self.set.installs.get(&nid).is_some_and(|t| t.ends_with('%') || t.ends_with('…'));
        if self.set.installable.iter().any(|i| *i == nid) && !busy {
            let label = if has_nightly { "Mettre à jour la nightly" } else { "Installer aussi la nightly (version de développement)" };
            items.push((label.into(), Pick::Emu(nid.clone(), EmuOp::Install)));
        }
        if has_nightly {
            if installed {
                let nightly = self.set.settings["emulator_channels"][id] == "nightly";
                let label = format!("Version par défaut : {}", if nightly { "Nightly" } else { "Stable" });
                items.push((label, Pick::Emu(id.into(), EmuOp::Channel(!nightly))));
            }
            items.push(("Retirer la nightly".into(), Pick::Emu(nid, EmuOp::Remove)));
        }
        self.open_picker(name, items, 0);
    }

    pub fn open_picker(&mut self, title: &str, items: Vec<(String, Pick)>, focus: usize) {
        self.set.picker_scroll = 0.0;
        self.set.picker = Some(Picker { title: title.into(), items, focus, dropdown: false });
    }

    /// Choice made in the picker (`i`: clicked item, else the focused one).
    pub fn pick(&mut self, i: Option<usize>) {
        let Some(p) = self.set.picker.take() else { return };
        let Some((_, choice)) = p.items.get(i.unwrap_or(p.focus)).cloned() else { return };
        match choice {
            Pick::Nothing => {}
            Pick::Filter(f) => self.filter_pick(f),
            Pick::Scale(x) => call("set_ui_scale", json!({ "scale": x }), |app, r| {
                if let Err(e) = r {
                    app.set.error = e;
                }
                if app.set.error.is_empty() {
                    app.set.notice = "Nouvelle taille : l'interface redémarre…".into();
                    slint::Timer::single_shot(std::time::Duration::from_millis(600), restart);
                }
            }),
            Pick::Res(size) => call("set_window_size", json!({ "size": size }), |app, r| {
                reload(app, r);
                app.apply_window_size();
            }),
            Pick::Phone(id, n) => call("phone_set_player", json!({ "id": id, "player": n }), |app, _| app.settings_phone()),
            Pick::Bt(name, n) => call("phone_set_bt_player", json!({ "name": name, "player": n }), |app, r| {
                if let Err(e) = r {
                    app.set.error = e;
                }
                app.settings_phone();
            }),
            Pick::PlatEmu(platform, id) => call("set_platform_emulator", json!({ "platform": platform, "id": id }), reload),
            Pick::ForgetPhones => call("phone_forget", Value::Null, |app, r| {
                match r {
                    Ok(_) => app.set.notice = "Téléphones oubliés : ils devront retaper le code.".into(),
                    Err(e) => app.set.error = e,
                }
                app.settings_phone();
            }),
            Pick::ClearCache => call("cache_clear", Value::Null, reload),
            Pick::Emu(id, op) => self.emulator_op(id, op),
            Pick::Social(sp) => self.social_pick(sp, p.focus),
            Pick::Game(gp) => self.game_pick(gp),
            Pick::Dl(d) => self.dl_pick(d),
        }
    }

    fn emulator_op(&mut self, id: String, op: EmuOp) {
        let (base, nightly) = match id.strip_suffix("@nightly") {
            Some(b) => (b, true),
            None => (id.as_str(), false),
        };
        let name = self.set.catalog.iter().find(|e| e["id"] == base).and_then(|e| e["name"].as_str()).unwrap_or(base).to_string();
        let name = if nightly { format!("{name} nightly") } else { name };
        match op {
            EmuOp::Install => {
                self.set.installs.insert(id.clone(), "Installation…".into());
                call("install_emulator", json!({ "id": id }), move |app, r| {
                    match r {
                        Ok(_) => {
                            app.set.installs.remove(&id);
                            app.set.notice = format!("{name} installé.");
                            app.ask_support();
                        }
                        Err(e) => {
                            app.set.installs.insert(id, "Échec".into());
                            app.set.error = e;
                        }
                    }
                    app.settings_load();
                });
            }
            EmuOp::Remove => call("set_emulator_path", json!({ "id": id, "path": null }), reload),
            EmuOp::Channel(nightly) => call("set_emulator_channel", json!({ "id": id, "nightly": nightly }), move |app, r| {
                if r.is_ok() {
                    app.set.notice = format!("{name} : {} par défaut. Chaque jeu peut changer sur sa fiche.", if nightly { "nightly" } else { "stable" });
                }
                reload(app, r);
            }),
            EmuOp::DefaultSaves => call("set_save_dir", json!({ "id": id, "path": null }), reload),
            EmuOp::PickExe => {
                let title = format!("Exécutable de {name}");
                call("pick_path", json!({ "directory": false, "title": title }), move |_, r| {
                    let Some(path) = r.ok().and_then(|v| v.as_str().map(str::to_owned)) else { return };
                    call("set_emulator_path", json!({ "id": id, "path": path }), move |app, r| {
                        reload(app, r);
                        app.ask_support();
                    });
                });
            }
            EmuOp::PickSaves => {
                let title = format!("Dossier de sauvegardes de {name}");
                call("pick_path", json!({ "directory": true, "title": title }), move |_, r| {
                    let Some(path) = r.ok().and_then(|v| v.as_str().map(str::to_owned)) else { return };
                    call("set_save_dir", json!({ "id": id, "path": path }), reload);
                });
            }
            EmuOp::ImportSave => {
                let title = format!("Sauvegarde à importer dans {name} (fichier .zip)");
                call("pick_path", json!({ "directory": false, "title": title }), move |_, r| {
                    let Some(path) = r.ok().and_then(|v| v.as_str().map(str::to_owned)) else { return };
                    call("import_save", json!({ "id": id, "path": path }), |app, r| match r {
                        Ok(rep) => {
                            app.set.notice = format!(
                                "Sauvegarde importée ({} fichiers, jeu {}). L'ancienne a été mise de côté. Lance le jeu depuis AetherPlay : à la fermeture, elle sera envoyée sur RomM.",
                                rep["files"], rep["title_id"].as_str().unwrap_or("")
                            )
                        }
                        Err(e) => app.set.error = e,
                    });
                });
            }
        }
    }

    /// `install-progress` from the engine.
    pub fn install_progress(&mut self, d: &Value) {
        let id = d["id"].as_str().unwrap_or("").to_string();
        let (done, total) = (d["done"].as_f64().unwrap_or(0.0), d["total"].as_f64().unwrap_or(0.0));
        let t = if total > 0.0 { format!("{} %", (done / total * 100.0).round()) } else { "Installation…".into() };
        self.set.installs.insert(id, t);
    }
}
