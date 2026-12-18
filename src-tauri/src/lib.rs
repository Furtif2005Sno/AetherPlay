mod display;
mod downloads;
mod bt_link;
mod bt_phone;
mod cache;
mod config;
mod controller;
mod controls;
mod dualscreen;
mod emulators;
mod engine;
mod extras;
mod gamepad;
mod ingame;
mod import;
mod install;
mod phone;
mod relay;
mod players;
mod romm;
mod roms;
mod mii;
mod mii_model;
mod mii_render;
mod mii_editor;
mod netplay;
mod pads;
mod saves;
mod shell;
mod switch_keys;
mod updater;

use serde::Serialize;
use serde_json::{json, Value};
use std::{collections::HashMap, path::PathBuf};
use tauri::{AppHandle, Emitter, Manager};

fn client(app: &AppHandle) -> Result<romm::Client, String> {
    let cfg = config::load(app);
    if cfg.server_url.is_empty() {
        return Err("Serveur non configuré".into());
    }
    let pass = config::get_password(&cfg.username).ok_or("Mot de passe introuvable")?;
    romm::Client::new(&cfg.server_url, &cfg.username, &pass)
}

#[derive(Serialize)]
struct Settings {
    server_url: String,
    username: String,
    configured: bool,
    emulator_paths: HashMap<String, String>,
    platform_emulators: HashMap<String, String>,
    emulator_channels: HashMap<String, String>,
    save_dirs: HashMap<String, String>,
    fullscreen: bool,
    quit_combo: bool,
    ingame_menu: bool,
    wii_auto: bool,
    web_pad: bool,
    app_fullscreen: bool,
    emu_europe_fr: bool,
    retroarch_players: bool,
    steam_input: bool,
    /// Started from Steam on Linux (the Steam Input option applies).
    under_steam: bool,
    prefer_flatpak: bool,
}

#[tauri::command]
fn get_settings(app: AppHandle) -> Settings {
    let cfg = config::load(&app);
    Settings {
        configured: !cfg.server_url.is_empty(),
        server_url: cfg.server_url,
        username: cfg.username,
        emulator_paths: cfg.emulator_paths,
        platform_emulators: cfg.platform_emulators,
        emulator_channels: cfg.emulator_channels,
        save_dirs: cfg.save_dirs,
        fullscreen: cfg.fullscreen,
        quit_combo: cfg.quit_combo,
        wii_auto: cfg.wii_auto,
        ingame_menu: cfg.ingame_menu,
        web_pad: cfg.web_pad,
        app_fullscreen: cfg.app_fullscreen,
        emu_europe_fr: cfg.emu_europe_fr,
        retroarch_players: cfg.retroarch_players,
        steam_input: cfg.steam_input,
        under_steam: controller::under_steam(),
        prefer_flatpak: cfg.prefer_flatpak,
    }
}

/// Saves the RomM server address after checking it answers. Logging in then
/// happens in RomM's own form, which the proxy remembers.
#[tauri::command]
async fn set_server(app: AppHandle, server_url: String) -> Result<(), String> {
    let url = server_url.trim().trim_end_matches('/').to_string();
    let res = reqwest::get(format!("{url}/api/heartbeat")).await.map_err(|e| format!("Serveur injoignable : {e}"))?;
    if !res.status().is_success() {
        return Err(format!("Ce n'est pas un serveur RomM ({})", res.status()));
    }
    let mut cfg = config::load(&app);
    cfg.server_url = url;
    config::save(&app, &cfg)
}

/// v1 login screen: checks the server is RomM and the account logs in, then
/// keeps the address and user (config.json) and the password (keychain).
pub async fn login(app: &AppHandle, server_url: String, username: String, password: String) -> Result<Value, String> {
    let mut url = server_url.trim().trim_end_matches('/').to_string();
    if url.is_empty() || username.trim().is_empty() || password.is_empty() {
        return Err("Remplis l'adresse du serveur, le nom d'utilisateur et le mot de passe.".into());
    }
    if !url.contains("://") {
        url = format!("http://{url}");
    }
    let res = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(8))
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?
        .get(format!("{url}/api/heartbeat"))
        .send()
        .await
        .map_err(|_| "Serveur injoignable : vérifie l'adresse et le réseau.".to_string())?;
    if !res.status().is_success() {
        return Err(format!("Ce n'est pas un serveur RomM ({}).", res.status()));
    }
    let user = username.trim().to_string();
    let me = romm::Client::new(&url, &user, &password)?.me().await;
    if let Err(e) = me {
        shell::log(app, &format!("connexion v1 refusée : {e}"));
        return Err("Nom d'utilisateur ou mot de passe incorrect.".into());
    }
    config::set_password(&user, &password)?;
    let mut cfg = config::load(app);
    if cfg.username != user && !cfg.username.is_empty() {
        config::clear_password(&cfg.username);
    }
    cfg.server_url = url.clone();
    cfg.username = user.clone();
    config::save(app, &cfg)?;
    shell::log(app, &format!("connexion v1 : {user} sur {url}"));
    Ok(json!({ "server_url": url, "username": user }))
}

/// v1: forgets the password (the login screen shows at the next start).
pub fn logout(app: &AppHandle) -> Result<(), String> {
    let cfg = config::load(app);
    config::clear_password(&cfg.username);
    Ok(())
}

#[tauri::command]
fn catalog() -> &'static [emulators::Emulator] {
    emulators::catalog()
}

#[tauri::command]
fn set_emulator_path(app: AppHandle, id: String, path: Option<String>) -> Result<(), String> {
    let mut cfg = config::load(&app);
    match path {
        Some(p) => cfg.emulator_paths.insert(id, p),
        None => cfg.emulator_paths.remove(&id),
    };
    config::save(&app, &cfg)
}

#[tauri::command]
fn set_platform_emulator(app: AppHandle, platform: String, id: Option<String>) -> Result<(), String> {
    let mut cfg = config::load(&app);
    match id {
        Some(id) => cfg.platform_emulators.insert(platform, id),
        None => cfg.platform_emulators.remove(&platform),
    };
    config::save(&app, &cfg)
}

/// A game's emulator settings, with the emulators it can use (configured
/// ones for its console) and the one the console uses.
#[derive(Serialize)]
struct GameEmuSettings {
    settings: config::GameSettings,
    emulators: Vec<(String, String)>,
    console_emulator: Option<String>,
}

#[tauri::command]
async fn game_settings(app: AppHandle, rom_id: u64, platform: String) -> Result<GameEmuSettings, String> {
    let cfg = config::load(&app);
    let paths = cfg.paths_for(None);
    let emulators = emulators::catalog()
        .iter()
        .filter(|e| e.platforms.contains(&platform))
        .filter(|e| paths.get(&e.id).is_some_and(|p| !p.is_empty()))
        .map(|e| (e.id.clone(), e.name.clone()))
        .collect();
    let console_emulator =
        emulators::resolve(&platform, &paths, &cfg.platform_emulators).map(|(e, _)| e.name.clone());
    Ok(GameEmuSettings { settings: cfg.games.get(&rom_id.to_string()).cloned().unwrap_or_default(), emulators, console_emulator })
}

/// The game's emulator when it has both versions installed:
/// `{ emulator, name, nightly }` (`nightly`: the version this game uses).
/// None when there is no choice to make.
pub(crate) fn game_channel(app: AppHandle, rom_id: u64, platform: String) -> Option<Value> {
    let cfg = config::load(&app);
    let game = cfg.games.get(&rom_id.to_string());
    let mut preferred = cfg.platform_emulators.clone();
    if let Some(id) = game.and_then(|g| g.emulator.clone()) {
        preferred.insert(platform.clone(), id);
    }
    let paths = cfg.paths_for(None);
    let (emu, _) = emulators::resolve(&platform, &paths, &preferred)?;
    let installed = |id: &str| cfg.emulator_paths.get(id).is_some_and(|p| !p.is_empty());
    if !installed(&emu.id) || !installed(&format!("{}{}", emu.id, install::NIGHTLY)) {
        return None;
    }
    Some(json!({ "emulator": emu.id, "name": emu.name, "nightly": cfg.wants_nightly(&emu.id, game) }))
}

/// Version of its emulator for one game: "stable", "nightly", or None (the
/// emulator's default).
pub(crate) fn set_game_channel(app: AppHandle, rom_id: u64, channel: Option<String>) -> Result<(), String> {
    let mut cfg = config::load(&app);
    let key = rom_id.to_string();
    let mut game = cfg.games.get(&key).cloned().unwrap_or_default();
    game.channel = channel.filter(|c| c == "stable" || c == "nightly");
    if game.is_empty() {
        cfg.games.remove(&key);
    } else {
        cfg.games.insert(key, game);
    }
    config::save(&app, &cfg)
}

/// Version an emulator uses by default when both are installed.
pub(crate) fn set_emulator_channel(app: AppHandle, id: String, nightly: bool) -> Result<(), String> {
    let mut cfg = config::load(&app);
    if nightly {
        cfg.emulator_channels.insert(id, "nightly".into());
    } else {
        cfg.emulator_channels.remove(&id);
    }
    config::save(&app, &cfg)
}

#[tauri::command]
fn set_game_settings(app: AppHandle, rom_id: u64, settings: config::GameSettings) -> Result<(), String> {
    let mut cfg = config::load(&app);
    if settings.is_empty() {
        cfg.games.remove(&rom_id.to_string());
    } else {
        cfg.games.insert(rom_id.to_string(), settings);
    }
    config::save(&app, &cfg)
}

/// Starts the game's emulator alone, to change its own settings (yuzu-family
/// emulators keep per-game settings: right click on the game > Properties).
#[tauri::command]
fn open_emulator(app: AppHandle, platform: String, emulator: Option<String>, rom_id: Option<u64>) -> Result<String, String> {
    let cfg = config::load(&app);
    let mut preferred = cfg.platform_emulators.clone();
    if let Some(id) = emulator {
        preferred.insert(platform.clone(), id);
    }
    // The version the game uses (stable or nightly).
    let paths = cfg.paths_for(rom_id.and_then(|id| cfg.games.get(&id.to_string())));
    let (emu, exe) = emulators::resolve(&platform, &paths, &preferred)
        .ok_or_else(|| format!("Aucun émulateur configuré pour « {platform} »"))?;
    if cfg.emu_europe_fr
        && let Ok(vars) = path_vars(&app)
        && let Some(ini) = emu.config_ini(exe, &vars)
    {
        let _ = emulators::set_europe_french(&ini);
    }
    emulators::open_alone(exe).map_err(|e| format!("Impossible de lancer {} : {e}", emu.name))?;
    Ok(emu.name.clone())
}

#[tauri::command]
fn set_save_dir(app: AppHandle, id: String, path: Option<String>) -> Result<(), String> {
    let mut cfg = config::load(&app);
    match path {
        Some(p) => cfg.save_dirs.insert(id, p),
        None => cfg.save_dirs.remove(&id),
    };
    config::save(&app, &cfg)
}

/// Save folders in use per emulator (override or default), for display.
#[tauri::command]
fn save_dirs(app: AppHandle) -> Result<HashMap<String, Vec<String>>, String> {
    let cfg = config::load(&app);
    let vars = path_vars(&app)?;
    Ok(emulators::catalog()
        .iter()
        .map(|e| {
            let exe = cfg.emulator_paths.get(&e.id).map(String::as_str).unwrap_or("");
            let dirs = e.save_dirs(exe, None, &vars, &cfg.save_dirs);
            (e.id.clone(), dirs.iter().map(|d| d.to_string_lossy().into_owned()).collect())
        })
        .collect())
}

fn cache_root(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_local_data_dir().map_err(|e| e.to_string())?.join("roms"))
}

#[tauri::command]
fn cache_list(app: AppHandle) -> Result<Vec<cache::Entry>, String> {
    Ok(cache::list(&cache_root(&app)?))
}

#[tauri::command]
fn cache_delete(app: AppHandle, path: String) -> Result<(), String> {
    cache::delete(&cache_root(&app)?, &path)
}

#[tauri::command]
fn cache_clear(app: AppHandle) -> Result<(), String> {
    cache::clear(&cache_root(&app)?)
}

#[tauri::command]
fn installable() -> Vec<String> {
    install::installable()
}

#[derive(Serialize, Clone)]
struct InstallProgress {
    id: String,
    done: u64,
    total: u64,
}

/// Downloads and installs an emulator, then registers its path.
#[tauri::command]
async fn install_emulator(app: AppHandle, id: String) -> Result<String, String> {
    let root = app.path().app_local_data_dir().map_err(|e| e.to_string())?.join("emulators");
    tokio::fs::create_dir_all(&root).await.map_err(|e| e.to_string())?;
    let prefer_flatpak = config::load(&app).prefer_flatpak;
    let path = install::install(&id, &root, prefer_flatpak, |done, total| {
        let _ = app.emit("install-progress", InstallProgress { id: id.clone(), done, total });
    })
    .await?;
    let path = path.to_string_lossy().into_owned();
    let mut cfg = config::load(&app);
    cfg.emulator_paths.insert(id, path.clone());
    config::save(&app, &cfg)?;
    Ok(path)
}


fn rom_path(app: &AppHandle, rom: &romm::Rom) -> Result<PathBuf, String> {
    let dir = app.path().app_local_data_dir().map_err(|e| e.to_string())?;
    Ok(dir.join("roms").join(&rom.platform_slug).join(&rom.fs_name))
}

/// Multi-file ROMs (and folders, named without a file extension) come as a zip.
fn rom_multi(rom: &romm::Rom) -> bool {
    rom.multi || !roms::has_file_extension(&rom.fs_name)
}

/// The file the download writes: the ROM, or the zip extracted into `dest`.
fn rom_download_file(dest: &std::path::Path, rom: &romm::Rom) -> PathBuf {
    if rom_multi(rom) { dest.with_file_name(format!("{}.download.zip", rom.fs_name)) } else { dest.to_path_buf() }
}

/// Whether the ROM is already on this device, complete.
fn rom_cached(dest: &std::path::Path, rom: &romm::Rom) -> bool {
    if rom_multi(rom) {
        dest.join(roms::MARKER).exists()
    } else {
        std::fs::metadata(dest).is_ok_and(|m| m.is_file() && (rom.fs_size_bytes == 0 || m.len() == rom.fs_size_bytes))
    }
}

/// Progress of `fetch_rom`: stage ("rom", "verify", "extract"), done, total.
type Report = std::sync::Arc<dyn Fn(&str, u64, u64) + Send + Sync>;

fn sha1_file(path: &std::path::Path, mut progress: impl FnMut(u64, u64)) -> Result<String, String> {
    use sha1::Digest;
    use std::io::Read;
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let total = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut h = sha1::Sha1::new();
    let mut buf = vec![0u8; 1 << 20];
    let (mut done, mut last) = (0u64, 0u64);
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        done += n as u64;
        if done - last >= 32 << 20 {
            last = done;
            progress(done, total);
        }
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Downloads the ROM, resuming a paused or cut download (then checked
/// against RomM's SHA-1 when it gives one), and extracts multi-file ROMs.
async fn fetch_rom(
    client: &romm::Client,
    rom: &romm::Rom,
    dest: &std::path::Path,
    report: Report,
    stop: impl Fn() -> romm::Stop,
) -> Result<(), String> {
    let multi = rom_multi(rom);
    if multi && !rom.files.is_empty() {
        return fetch_files(client, rom, dest, report, stop).await;
    }
    let file = rom_download_file(dest, rom);
    let mut last = 0u64;
    let (r1, r2) = (report.clone(), report.clone());
    let resumed = client
        .download_resumable(
            rom,
            &file,
            move |done, total| {
                if done - last >= 1 << 20 || done == total {
                    last = done;
                    r1("rom", done, total);
                }
            },
            move |on| {
                if on {
                    r2("verify", 0, 0)
                }
            },
            stop,
        )
        .await?;
    if resumed
        && !multi
        && let Some(hash) = rom.sha1_hash.as_deref().filter(|h| h.len() == 40)
    {
        let (f, r) = (file.clone(), report.clone());
        let got = tauri::async_runtime::spawn_blocking(move || sha1_file(&f, |d, t| r("verify", d, t)))
            .await
            .map_err(|e| e.to_string())??;
        if !got.eq_ignore_ascii_case(hash) {
            let _ = std::fs::remove_file(&file);
            return Err("Fichier abîmé après la reprise : relance le téléchargement, il repartira de zéro".into());
        }
    }
    if multi {
        let (zip, dir, r) = (file.clone(), dest.to_path_buf(), report.clone());
        let res = tauri::async_runtime::spawn_blocking(move || {
            let mut last = 0u64;
            roms::extract_with_progress(&zip, &dir, |done, total| {
                if done - last >= 8 << 20 || done == total {
                    last = done;
                    r("extract", done, total);
                }
            })
        })
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r);
        let _ = std::fs::remove_file(&file);
        res.map_err(|e| format!("Extraction de la ROM : {e}"))?;
    }
    Ok(())
}

/// Multi-file ROM, file by file into its folder: each one resumable and
/// checked (SHA-1) after a resume; the folder is complete once marked.
async fn fetch_files(
    client: &romm::Client,
    rom: &romm::Rom,
    dest: &std::path::Path,
    report: Report,
    stop: impl Fn() -> romm::Stop,
) -> Result<(), String> {
    let total: u64 = rom.files.iter().map(|f| f.file_size_bytes).sum();
    let mut base = 0u64;
    // An older run may have left the zip download or a plain file here.
    for old in [rom_download_file(dest, rom).with_extension("part"), rom_download_file(dest, rom).with_extension("part.json")] {
        let _ = std::fs::remove_file(old);
    }
    let _ = std::fs::remove_file(romm::part_path(&rom_download_file(dest, rom)));
    let _ = std::fs::remove_file(romm::part_meta(&rom_download_file(dest, rom)));
    if dest.is_file() {
        let _ = std::fs::remove_file(dest);
    }
    for f in &rom.files {
        let target = dest.join(rom.file_rel(f));
        let have = std::fs::metadata(&target).map(|m| m.len()).ok();
        if have.is_some_and(|n| f.file_size_bytes == 0 || n == f.file_size_bytes) {
            base += f.file_size_bytes;
            report("rom", base, total);
            continue;
        }
        let (r1, r2) = (report.clone(), report.clone());
        let mut last = 0u64;
        let b = base;
        let resumed = client
            .download_file_resumable(
                rom,
                f,
                &target,
                move |done, _| {
                    if done - last >= 1 << 20 {
                        last = done;
                        r1("rom", b + done, total);
                    }
                },
                move |on| {
                    if on {
                        r2("verify", 0, 0)
                    }
                },
                &stop,
            )
            .await?;
        let got = std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
        if f.file_size_bytes > 0 && got != f.file_size_bytes {
            let _ = std::fs::remove_file(&target);
            return Err(format!("{} : taille inattendue ({got} au lieu de {} octets)", f.file_name, f.file_size_bytes));
        }
        if resumed
            && let Some(hash) = f.sha1_hash.as_deref().filter(|h| h.len() == 40)
        {
            let (p, r) = (target.clone(), report.clone());
            let got = tauri::async_runtime::spawn_blocking(move || sha1_file(&p, |d, t| r("verify", d, t)))
                .await
                .map_err(|e| e.to_string())??;
            if !got.eq_ignore_ascii_case(hash) {
                let _ = std::fs::remove_file(&target);
                return Err(format!("{} abîmé après la reprise : relance le téléchargement, ce fichier repartira de zéro", f.file_name));
            }
        }
        base += f.file_size_bytes;
        report("rom", base, total);
    }
    std::fs::write(dest.join(roms::MARKER), b"").map_err(|e| e.to_string())
}

fn path_vars(app: &AppHandle) -> Result<emulators::PathVars, String> {
    let p = app.path();
    let e = |e: tauri::Error| e.to_string();
    let home = p.home_dir().map_err(e)?;
    Ok(emulators::PathVars {
        documents: p.document_dir().unwrap_or_else(|_| home.join("Documents")),
        appdata: p.data_dir().map_err(e)?,
        config: p.config_dir().map_err(e)?,
        home,
    })
}

/// Debug builds only: `AETHERPLAY_SIM_LAUNCH=<rom id>` plays a fake launch
/// (download, save, core, then a cancel) to check the progress display.
#[cfg(debug_assertions)]
fn sim_launch(app: AppHandle) {
    let Some(id) = std::env::var("AETHERPLAY_SIM_LAUNCH").ok().and_then(|v| v.parse::<u64>().ok()) else { return };
    tauri::async_runtime::spawn(async move {
        let wait = |ms| tokio::time::sleep(std::time::Duration::from_millis(ms));
        wait(12000).await;
        LAUNCHING.store(true, std::sync::atomic::Ordering::SeqCst);
        CANCEL.store(0, std::sync::atomic::Ordering::SeqCst);
        let total = 260_000_000u64;
        for i in 0..=50u64 {
            if cancelled(id) {
                LAUNCHING.store(false, std::sync::atomic::Ordering::SeqCst);
                launch_state(&app, id, json!({ "status": "failed", "error": { "code": "download-failed", "message": "annulé" } }));
                return;
            }
            launch_state(&app, id, json!({ "status": "downloading", "stage": "rom", "progress": i as f64 / 50.0,
                "received": total * i / 50, "total": total }));
            wait(250).await;
        }
        for i in 0..=20u64 {
            launch_state(&app, id, json!({ "status": "downloading", "stage": "extract", "progress": i as f64 / 20.0,
                "received": total * i / 20, "total": total }));
            wait(600).await;
        }
        launch_state(&app, id, json!({ "status": "downloading", "stage": "save" }));
        wait(4000).await;
        launch_state(&app, id, json!({ "status": "downloading", "stage": "core", "core": "gambatte" }));
        wait(4000).await;
        LAUNCHING.store(false, std::sync::atomic::Ordering::SeqCst);
        launch_state(&app, id, json!({ "status": "failed", "error": { "code": "download-failed", "message": "simulation" } }));
    });
}

/// Emits a `LaunchState` (RomM desktop bridge contract) for `rom_id`.
/// Set from a launch until its game ends.
static LAUNCHING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Rom id whose launch the player cancelled (0 = none), checked while the
/// ROM downloads and between the steps before the emulator starts.
static CANCEL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn cancelled(rom_id: u64) -> bool {
    CANCEL.load(std::sync::atomic::Ordering::SeqCst) == rom_id
}

/// Frees `LAUNCHING` when a launch stops before its game runs (error).
struct LaunchLock(bool);

impl Drop for LaunchLock {
    fn drop(&mut self) {
        if self.0 {
            LAUNCHING.store(false, std::sync::atomic::Ordering::SeqCst);
        }
    }
}

/// Logs a save conflict (console and another device both played) and the
/// page's message for it: RomM's "archived" outcome when RomM's save stayed.
fn conflict_sync(app: &AppHandle, rom_id: u64, sent: &saves::Sent) -> Value {
    if *sent == saves::Sent::KeptServer {
        shell::log(app, &format!("sync rom={rom_id}: conflit, la sauvegarde de RomM est plus récente : elle reste, celle de cet appareil est gardée en copie « conflit »"));
        json!({ "action": "archived", "slot": saves::CONFLICT_SLOT })
    } else {
        shell::log(app, &format!("sync rom={rom_id}: conflit, celle de cet appareil est plus récente : envoyée, l'ancienne de RomM gardée en copie « conflit »"));
        json!({ "action": "uploaded", "slot": saves::SLOT })
    }
}

/// Installs what an emulator needs from the console's Firmware / BIOS files
/// in RomM, when it does not have it yet: the PS3 system (`.PUP`) for RPCS3,
/// the decryption keys (`prod.keys`, `title.keys`, also when RomM's are
/// newer) and the system firmware (`.zip` of NCA files) for Eden/Eglantine.
async fn prepare_firmware(
    app: &AppHandle,
    client: &romm::Client,
    rom: &romm::Rom,
    emu: &emulators::Emulator,
    exe: &str,
    vars: &emulators::PathVars,
    save_overrides: &HashMap<String, String>,
) -> Result<(), String> {
    let Some(save_dir) = emu.save_dirs(exe, None, vars, save_overrides).into_iter().next() else { return Ok(()) };
    let rpcs3 = if emu.id == "rpcs3" { extras::rpcs3_root(&save_dir) } else { None };
    let keys = if emu.config_ini.is_empty() { None } else { switch_keys::keys_dir(&save_dir) };
    let system = keys.as_deref().and_then(switch_keys::firmware_dir);
    if rpcs3.as_deref().is_none_or(extras::rpcs3_has_firmware)
        && keys.is_none()
        && system.is_none()
    {
        return Ok(());
    }
    let files = client.firmware(rom.platform_id).await?;
    let folder = app.path().app_local_data_dir().map_err(|e| e.to_string())?.join("firmware").join(&rom.platform_slug);
    let fetch = |fw: romm::Firmware, as_name: String| {
        let folder = folder.clone();
        async move {
            let file = folder.join(as_name);
            if std::fs::metadata(&file).is_ok_and(|m| fw.file_size_bytes == 0 || m.len() == fw.file_size_bytes) {
                return Ok::<PathBuf, String>(file);
            }
            let mut last = 0u64;
            client
                .download_firmware(&fw, &file, |done, total| {
                    if done - last >= 1 << 20 || done == total {
                        last = done;
                        let progress = if total > 0 { done as f64 / total as f64 } else { 0.0 };
                        launch_state(app, rom.id, json!({ "status": "downloading", "stage": "firmware",
                            "firmware": fw.file_name, "progress": progress, "received": done, "total": total }));
                    }
                }, || cancelled(rom.id))
                .await?;
            Ok(file)
        }
    };
    let named = |suffix: &str| files.iter().find(|f| f.file_name.to_lowercase().ends_with(suffix)).cloned();

    if let Some(root) = rpcs3.filter(|r| !extras::rpcs3_has_firmware(r)) {
        let Some(pup) = named(".pup") else {
            return Err("RPCS3 n'a pas de firmware et aucun .PUP n'est dans Firmware / BIOS de la PS3 sur RomM".into());
        };
        let name = pup.file_name.clone();
        let file = fetch(pup, name.clone()).await?;
        launch_state(app, rom.id, json!({ "status": "downloading", "stage": "firmware", "firmware": name }));
        let exe_s = exe.to_string();
        tauri::async_runtime::spawn_blocking(move || extras::install_pup(&exe_s, &file))
            .await
            .map_err(|e| e.to_string())??;
        if !extras::rpcs3_has_firmware(&root) {
            return Err(format!("{name} installé mais le firmware n'apparaît pas dans {}", root.join("dev_flash").display()));
        }
        shell::log(app, &format!("firmware PS3 installé dans RPCS3 ({name})"));
    }

    // Switch keys: installed when missing, replaced when RomM holds newer ones
    // (dumped from a console on a newer system, needed by newer firmware).
    if let Some(dir) = keys {
        // Every prod.keys on RomM (names may vary: "prod.keys", "prod (2).keys"…):
        // the newest generation wins.
        let prods: Vec<romm::Firmware> = files
            .iter()
            .filter(|f| {
                let l = f.file_name.to_lowercase();
                l.ends_with(".keys") && l.contains("prod")
            })
            .cloned()
            .collect();
        if prods.is_empty() && !switch_keys::has_keys(&dir) {
            return Err("pas de clés Switch : ajoute prod.keys dans Firmware / BIOS de la Switch sur RomM".into());
        }
        let mut best: Option<(Option<u32>, PathBuf)> = None;
        for prod in prods {
            let (id, name) = (prod.id, prod.file_name.clone());
            let file = fetch(prod, format!("keys-{id}/prod.keys")).await?;
            let generation = std::fs::read_to_string(&file).ok().and_then(|t| switch_keys::generation(&t));
            shell::log(app, &format!("clés Switch sur RomM : {name} (génération {})", generation.map_or("?".into(), |g| format!("{g:x}"))));
            if best.as_ref().is_none_or(|(g, _)| generation > *g) {
                best = Some((generation, file));
            }
        }
        if let Some((_, prod_file)) = best
            && switch_keys::newer_than(&prod_file, &dir)
        {
            let title = files.iter().find(|f| {
                let l = f.file_name.to_lowercase();
                l.ends_with(".keys") && l.contains("title")
            });
            if let (Some(title), Some(folder)) = (title.cloned(), prod_file.parent()) {
                let sub = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                fetch(title, format!("{sub}/title.keys")).await?;
            }
            let had = switch_keys::has_keys(&dir);
            switch_keys::import(&prod_file, std::slice::from_ref(&dir))?;
            let what = if had { "mises à jour (plus récentes)" } else { "installées" };
            shell::log(app, &format!("clés Switch {what} depuis RomM dans {}", dir.display()));
        }
    }

    // System firmware of the game's console (Switch: .zip of NCA files,
    // Switch 2: NCA + CNMT), from that console's Firmware / BIOS in RomM.
    // Installed when missing, replaced when the archive on RomM changes (one
    // AetherPlay installed; a firmware installed by hand stays).
    if let Some(dir) = system {
        let pick = switch_keys::pick_firmware(files.iter().map(|f| (f.file_name.as_str(), f.file_size_bytes)));
        let zip = pick.and_then(|n| files.iter().find(|f| f.file_name == n)).cloned();
        let present = switch_keys::has_firmware(&dir);
        let ours = switch_keys::installed_by_us(&dir);
        let Some(zip) = zip else {
            if present {
                return Ok(());
            }
            return Err(format!("pas de firmware : ajoute le .zip du firmware dans Firmware / BIOS de la console ({}) sur RomM", rom.platform_slug));
        };
        let id = format!("{} {}", zip.file_name, zip.file_size_bytes);
        if present && ours.as_deref().is_none_or(|o| o == id) {
            return Ok(());
        }
        let name = zip.file_name.clone();
        let file = fetch(zip, name.clone()).await?;
        launch_state(app, rom.id, json!({ "status": "downloading", "stage": "firmware", "firmware": name }));
        let to = dir.clone();
        let n = tauri::async_runtime::spawn_blocking(move || switch_keys::install_firmware(&file, &to))
            .await
            .map_err(|e| e.to_string())??;
        switch_keys::mark_installed(&dir, &id);
        let what = if present { "remplacé" } else { "installé" };
        shell::log(app, &format!("firmware {} {what} depuis RomM ({name}, {n} fichiers) dans {}", rom.platform_slug, dir.display()));
    }
    Ok(())
}

/// Azahar's Qt settings: portable `user/config` next to the executable, else
/// the per-user folder (a Flatpak's inside its sandbox).
fn azahar_qt_config(exe: &str, vars: &emulators::PathVars) -> Option<PathBuf> {
    if let Some(id) = emulators::flatpak_id(exe) {
        return Some(vars.flatpak(id).config.join("azahar-emu").join("qt-config.ini"));
    }
    let portable = emulators::executable_path(exe).ok()?.parent()?.join("user");
    if portable.is_dir() {
        return Some(portable.join("config").join("qt-config.ini"));
    }
    Some(if cfg!(target_os = "linux") {
        vars.config.join("azahar-emu").join("qt-config.ini")
    } else if cfg!(target_os = "macos") {
        vars.home.join("Library/Application Support/Azahar/config/qt-config.ini")
    } else {
        vars.appdata.join("Azahar").join("config").join("qt-config.ini")
    })
}

fn offline_rom_file(app: &AppHandle, rom_id: u64) -> Option<PathBuf> {
    Some(app.path().app_local_data_dir().ok()?.join("offline").join("roms").join(format!("{rom_id}.json")))
}

/// Keeps the game's record for launching it offline.
pub(crate) fn offline_rom_save(app: &AppHandle, rom: &romm::Rom) {
    if let (Some(file), Ok(json)) = (offline_rom_file(app, rom.id), serde_json::to_vec(rom)) {
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(file, json);
    }
}

fn offline_rom_load(app: &AppHandle, rom_id: u64) -> Option<romm::Rom> {
    serde_json::from_slice(&std::fs::read(offline_rom_file(app, rom_id)?).ok()?).ok()
}

static RETRYING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Sends the saves whose upload failed (played offline, server down), in
/// the background, without waiting for the game's next launch. Called when
/// the server answers again and every few minutes.
pub(crate) fn retry_pending_saves(app: AppHandle) {
    if RETRYING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let _ = retry_pending_saves_now(&app).await;
        RETRYING.store(false, std::sync::atomic::Ordering::SeqCst);
    });
}

async fn retry_pending_saves_now(app: &AppHandle) -> Option<()> {
    // A game being launched or played handles its own saves.
    if LAUNCHING.load(std::sync::atomic::Ordering::SeqCst) {
        return None;
    }
    let data_dir = app.path().app_local_data_dir().ok()?;
    let mut index = saves::Index::load(data_dir.join("saves-index.json"));
    let pending = index.pending_all();
    if pending.is_empty() {
        return None;
    }
    let client = client(app).ok()?;
    let cfg = config::load(app);
    let vars = path_vars(app).ok()?;
    for (rom_id, emu_id) in pending {
        let rom = match client.rom(rom_id).await {
            Ok(rom) => rom,
            Err(e) => {
                shell::log(app, &format!("sync rom={rom_id}: envoi en attente, serveur toujours injoignable ({e})"));
                return None;
            }
        };
        let Some(emu) = emulators::catalog().iter().find(|e| e.id == emu_id) else { continue };
        let Some(exe) = cfg.emulator_paths.get(&emu.id).filter(|p| !p.is_empty()) else { continue };
        let Ok(dest) = rom_path(app, &rom) else { continue };
        let target = if dest.is_dir() { roms::launch_target(&dest, &rom.fs_name).unwrap_or(dest.clone()) } else { dest.clone() };
        let save_dirs = emu.save_dirs(exe, Some(&target), &vars, &cfg.save_dirs);
        if save_dirs.is_empty() {
            continue;
        }
        match saves::upload(&client, &rom, &emu.id, emu.core(&rom.platform_slug), &save_dirs, &dest, None, &mut index).await {
            Ok(sent) => {
                let _ = index.set_pending(rom_id, &emu.id, false);
                let sync = match sent {
                    saves::Sent::KeptServer | saves::Sent::KeptLocal => conflict_sync(app, rom_id, &sent),
                    _ => {
                        shell::log(app, &format!("sync rom={rom_id}: envoi en attente réussi (en arrière-plan)"));
                        json!({ "action": "uploaded", "slot": saves::SLOT })
                    }
                };
                // Sent in the background: the page may not know the game's name.
                let name = rom.name.clone().unwrap_or_else(|| rom.fs_name.clone());
                launch_state(app, rom_id, json!({ "status": "sync", "sync": sync, "romName": name }));
            }
            Err(e) => shell::log(app, &format!("sync rom={rom_id}: envoi en attente impossible ({e})")),
        }
    }
    Some(())
}

/// Extracts a downloaded zip, reporting progress as the "extract" stage (the
/// game folder, or an update/DLC folder when `file` is given).
async fn extract_reporting(app: &AppHandle, rom_id: u64, zip: PathBuf, dir: PathBuf, file: Option<String>) -> Result<(), String> {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut last = 0u64;
        roms::extract_with_progress(&zip, &dir, |done, total| {
            if done - last >= 8 << 20 || done == total {
                last = done;
                let progress = if total > 0 { done as f64 / total as f64 } else { 0.0 };
                let mut state = json!({ "status": "downloading", "stage": "extract", "progress": progress,
                    "received": done, "total": total });
                if let Some(f) = &file {
                    state["file"] = json!(f);
                }
                launch_state(&app, rom_id, state);
            }
        })
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r)
}

fn launch_state(app: &AppHandle, rom_id: u64, mut state: Value) {
    state["romId"] = json!(rom_id);
    let _ = app.emit("launch-state", state);
}

/// Rejection of `rommNative.launch`: `{ code, message }` as the contract names them.
#[derive(Serialize)]
struct LaunchError {
    code: &'static str,
    message: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LaunchResult {
    rom_id: u64,
    emulator: String,
}

/// Downloads the ROM if needed, restores its save, then starts the matching
/// emulator; uploads the save once it exits. Progress goes out as `launch-state`.
async fn launch(app: AppHandle, rom_id: u64, fullscreen: bool) -> Result<LaunchResult, LaunchError> {
    // One game at a time: a controller button reaching the library while a
    // game starts or runs must not launch it again.
    if LAUNCHING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        shell::log(&app, &format!("launch rom={rom_id}: ignoré, un jeu est déjà lancé"));
        return Err(LaunchError { code: "already-running", message: "Un jeu est déjà lancé".into() });
    }
    let mut lock = LaunchLock(true);
    CANCEL.store(0, std::sync::atomic::Ordering::SeqCst);
    // Remote play asked for this launch (netplay_host / netplay_join).
    let remote = netplay::take();
    let fail = |code: &'static str, message: String| {
        shell::log(&app, &format!("launch rom={rom_id}: échec {code} : {message}"));
        launch_state(&app, rom_id, json!({ "status": "failed", "error": { "code": code, "message": message } }));
        LaunchError { code, message }
    };
    let client = client(&app).map_err(|e| fail("session-expired", e))?;
    // Offline (train, plane): the game's record from the last time it was
    // seen, and its downloaded copy.
    let rom = match client.rom(rom_id).await {
        Ok(rom) => {
            offline_rom_save(&app, &rom);
            rom
        }
        Err(e) => match offline_rom_load(&app, rom_id) {
            Some(rom) => {
                shell::log(&app, &format!("launch rom={rom_id}: serveur injoignable ({e}), mode hors ligne"));
                rom
            }
            None => return Err(fail("invalid-request", e)),
        },
    };
    let offline = !shell::online();
    let cfg = config::load(&app);
    // The game's own settings (emulator, fullscreen, options), if any.
    let game = cfg.games.get(&rom_id.to_string()).cloned().unwrap_or_default();
    let mut preferred = cfg.platform_emulators.clone();
    if remote.is_none()
        && let Some(id) = &game.emulator
    {
        preferred.insert(rom.platform_slug.clone(), id.clone());
    }
    // Joining: the same emulator family as the host's.
    if let Some(netplay::Mode::Join(s)) = &remote {
        let wanted = match s.kind.as_str() {
            "retroarch" => Some("retroarch"),
            "ppsspp" => Some("ppsspp"),
            "flycast" => Some("flycast"),
            "dolphin" => Some("dolphin"),
            "azahar-room" => Some("azahar"),
            _ => None,
        };
        if let Some(id) = wanted {
            preferred.insert(rom.platform_slug.clone(), id.to_string());
        }
    }
    // The version chosen for this game (stable or nightly), when both are installed.
    let paths = cfg.paths_for(Some(&game));
    let (emu, exe) = emulators::resolve(&rom.platform_slug, &paths, &preferred)
        .ok_or_else(|| fail("no-emulator-configured", format!("Aucun émulateur configuré pour « {} »", rom.platform_slug)))?;
    let net_kind = netplay::kind_for(&emu.id, emu.core(&rom.platform_slug).is_some(), !emu.config_ini.is_empty());
    if remote.is_some() && net_kind.is_none() {
        return Err(fail("launch-failed", format!("Pas de jeu à distance avec {} pour cette console.", emu.name)));
    }
    if let (Some(netplay::Mode::Join(s)), Some(k)) = (&remote, net_kind)
        && k.id() != s.kind
    {
        return Err(fail(
            "launch-failed",
            format!("L'hôte joue avec un autre émulateur ({}) : installe-le pour rejoindre.", s.kind),
        ));
    }

    // The ROM file, or for multi-file ROMs the folder they are extracted into.
    let dest = rom_path(&app, &rom).map_err(|e| fail("download-failed", e))?;
    // A ROM that is a folder in RomM comes as a zip even when RomM does not
    // flag it as multi-file: a name without a file extension is a folder.
    let multi = rom_multi(&rom);
    // An older download saved that zip as a plain file where the folder goes.
    if multi && dest.is_file() {
        let zip = dest.with_file_name(format!("{}.download.zip", rom.fs_name));
        if roms::is_zip(&dest) && std::fs::rename(&dest, &zip).is_ok() {
            let res = extract_reporting(&app, rom_id, zip.clone(), dest.clone(), None).await;
            let _ = std::fs::remove_file(&zip);
            if let Err(e) = res {
                shell::log(&app, &format!("launch rom={rom_id}: ancienne copie illisible ({e}), retéléchargement"));
            }
        } else {
            let _ = std::fs::remove_file(&dest);
        }
    }
    // A download started from the game page: followed here until it ends.
    while downloads::running(rom_id) {
        if cancelled(rom_id) {
            downloads::pause(rom_id);
        }
        if let Some((done, total)) = downloads::progress(rom_id) {
            let progress = if total > 0 { done as f64 / total as f64 } else { 0.0 };
            launch_state(&app, rom_id, json!({ "status": "downloading", "stage": "rom",
                "progress": progress, "received": done, "total": total }));
        }
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    }
    if cancelled(rom_id) {
        return Err(fail("download-failed", romm::CANCELLED.into()));
    }
    if !rom_cached(&dest, &rom) {
        downloads::LAUNCH_DL.store(rom_id, std::sync::atomic::Ordering::SeqCst);
        let a = app.clone();
        let report: Report = std::sync::Arc::new(move |stage: &str, done: u64, total: u64| {
            let progress = if total > 0 { json!(done as f64 / total as f64) } else { Value::Null };
            let stage = if stage == "extract" { "extract" } else { "rom" };
            launch_state(&a, rom_id, json!({ "status": "downloading", "stage": stage,
                "progress": progress, "received": done, "total": total }));
        });
        // Cancelling keeps what came (`.part`): the next try resumes it.
        let res = fetch_rom(&client, &rom, &dest, report, || {
            if cancelled(rom_id) { romm::Stop::Pause } else { romm::Stop::Go }
        })
        .await;
        downloads::LAUNCH_DL.store(0, std::sync::atomic::Ordering::SeqCst);
        res.map_err(|e| fail("download-failed", if e == romm::PAUSED { romm::CANCELLED.into() } else { e }))?;
    }
    let target = if multi { roms::launch_target(&dest, &rom.fs_name) } else { Ok(dest.clone()) }
        .map_err(|e| fail("launch-failed", e))?;

    let vars = path_vars(&app).map_err(|e| fail("launch-failed", e))?;
    // Switch (Eden, Eglantine and the rest of the family): an emulator without
    // decryption keys or firmware gets those of another one here.
    if !emu.config_ini.is_empty() {
        share_switch(&app).await;
    }
    // Firmware and keys stored in RomM (Firmware / BIOS tab of the console):
    // PS3 system for RPCS3, Switch keys and firmware for Eden/Eglantine,
    // installed once.
    if !offline
        && let Err(e) = prepare_firmware(&app, &client, &rom, emu, exe, &vars, &cfg.save_dirs).await
    {
        shell::log(&app, &format!("launch rom={rom_id}: firmware : {e}"));
    }
    // Keys or firmware that just came from RomM: the other Switch emulators too.
    if !emu.config_ini.is_empty() {
        share_switch(&app).await;
    }
    // Updates/DLC shipped inside the game's folder (RomM: `update/`, `dlc/`).
    if multi
        && let Some(mode) = extras::mode(&emu.id, !emu.config_ini.is_empty())
    {
        match mode {
            // Switch / Switch 2: every folder holding them is external content.
            extras::Mode::ExternalContent => {
                if let Some(ini) = emu.config_ini(exe, &vars) {
                    let mut dirs = vec![dest.clone()];
                    dirs.extend(roms::extra_dirs(&dest, &target, &["nsp", "xci", "nsz", "xcz"]));
                    dirs.dedup();
                    for dir in &dirs {
                        emulators::register_external_content(&ini, dir)
                            .map_err(|e| fail("launch-failed", format!("Configuration des mises à jour/DLC : {e}")))?;
                    }
                }
            }
            // 3DS: the other .cia files are installed once.
            extras::Mode::InstallCia => {
                for cia in roms::extra_files(&dest, &target, &["cia"]) {
                    let name = cia.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let size = std::fs::metadata(&cia).map(|m| m.len()).unwrap_or(0);
                    if extras::installed(&dest, &name, size) {
                        continue;
                    }
                    let (exe_s, f) = (exe.to_string(), cia.clone());
                    match tauri::async_runtime::spawn_blocking(move || extras::install_cia(&exe_s, &f)).await {
                        Ok(Ok(())) => {
                            extras::mark_installed(&dest, &name, size);
                            shell::log(&app, &format!("launch rom={rom_id}: {name} installé"));
                        }
                        Ok(Err(e)) => shell::log(&app, &format!("launch rom={rom_id}: {name} non installé ({e})")),
                        Err(e) => shell::log(&app, &format!("launch rom={rom_id}: {name} non installé ({e})")),
                    }
                }
            }
            // Wii U: update/DLC titles copied into Cemu's mlc01.
            extras::Mode::CemuMlc => {
                let mlc = emu
                    .save_dirs(exe, None, &vars, &cfg.save_dirs)
                    .first()
                    .and_then(|d| d.parent().and_then(std::path::Path::parent).map(PathBuf::from));
                if let Some(mlc) = mlc
                    && !extras::installed(&dest, "wiiu-titles", 0)
                    && let Ok(ids) = extras::install_cemu(&dest, &mlc)
                {
                    extras::mark_installed(&dest, "wiiu-titles", 0);
                    shell::log(&app, &format!("launch rom={rom_id}: titres Wii U copiés dans mlc01 : {}", ids.join(", ")));
                }
            }
        }
    }
    // Eden/Eglantine: region Europe and French unless chosen in the emulator.
    if cfg.emu_europe_fr
        && let Some(ini) = emu.config_ini(exe, &vars)
    {
        match emulators::set_europe_french(&ini) {
            Ok(true) => shell::log(&app, &format!("{} : région Europe, langue française", emu.name)),
            Ok(false) => {}
            Err(e) => shell::log(&app, &format!("{} : région/langue non écrites ({e})", emu.name)),
        }
    }
    // Updates and DLC that RomM lists as separate ROMs of the same game
    // ("siblings"): fetched next to it and handed to the emulator (Switch /
    // Switch 2 external content, 3DS CIA install, Wii U titles in Cemu's mlc).
    if !rom.sibling_roms.is_empty()
        && let Some(mode) = extras::mode(&emu.id, !emu.config_ini.is_empty())
    {
        let extras_dir = dest.with_file_name(format!("{}.extras", rom.fs_name));
        let mut wanted = Vec::new();
        for sib in &rom.sibling_roms {
            match client.rom(sib.id).await {
                Ok(s) => {
                    let role = roms::switch_role(std::path::Path::new(&s.fs_name));
                    // Updates/DLC by name; unnamed ones when smaller than the game.
                    let small = s.fs_size_bytes > 0 && s.fs_size_bytes < rom.fs_size_bytes;
                    if role == 2 || (role == 1 && small) {
                        wanted.push(s);
                    }
                }
                Err(e) => shell::log(&app, &format!("launch rom={rom_id}: rom liée {} illisible ({e})", sib.id)),
            }
        }
        let count = wanted.len();
        let mut loaded = Vec::new();
        for (i, s) in wanted.iter().enumerate() {
            // A folder ROM arrives as a zip, extracted into its own folder.
            let file = extras_dir.join(&s.fs_name);
            let ready = if s.multi {
                file.join(roms::MARKER).exists()
            } else {
                std::fs::metadata(&file).is_ok_and(|m| s.fs_size_bytes == 0 || m.len() == s.fs_size_bytes)
            };
            if !ready {
                let download_to =
                    if s.multi { extras_dir.join(format!("{}.download.zip", s.fs_name)) } else { file.clone() };
                let mut last = 0u64;
                client
                    .download(s, &download_to, |done, total| {
                        if done - last >= 1 << 20 || done == total {
                            last = done;
                            let progress = if total > 0 { done as f64 / total as f64 } else { 0.0 };
                            launch_state(&app, rom_id, json!({ "status": "downloading", "stage": "rom",
                                "progress": progress, "received": done, "total": total,
                                "file": s.fs_name, "fileIndex": i + 1, "fileCount": count }));
                        }
                    }, || cancelled(rom_id))
                    .await
                    .map_err(|e| fail("download-failed", format!("Mise à jour/DLC {} : {e}", s.fs_name)))?;
                if s.multi {
                    let res =
                        extract_reporting(&app, rom_id, download_to.clone(), file.clone(), Some(s.fs_name.clone())).await;
                    let _ = std::fs::remove_file(&download_to);
                    if let Err(e) = res {
                        shell::log(&app, &format!("launch rom={rom_id}: extraction de {} : {e}", s.fs_name));
                        continue;
                    }
                }
            }
            if cancelled(rom_id) {
                return Err(fail("download-failed", "Lancement annulé".into()));
            }
            let outcome = match mode {
                extras::Mode::ExternalContent => Ok(()),
                _ if extras::installed(&extras_dir, &s.fs_name, s.fs_size_bytes) => Ok(()),
                extras::Mode::InstallCia => {
                    if file.extension().is_some_and(|e| e.eq_ignore_ascii_case("cia")) {
                        let (exe_s, f) = (exe.to_string(), file.clone());
                        tauri::async_runtime::spawn_blocking(move || extras::install_cia(&exe_s, &f))
                            .await
                            .map_err(|e| e.to_string())
                            .and_then(|r| r)
                    } else {
                        Err("pas un fichier .cia".into())
                    }
                }
                extras::Mode::CemuMlc => {
                    let mlc = emu
                        .save_dirs(exe, None, &vars, &cfg.save_dirs)
                        .first()
                        .and_then(|d| d.parent().and_then(std::path::Path::parent).map(PathBuf::from));
                    match mlc {
                        Some(mlc) => extras::install_cemu(&file, &mlc).map(|_| ()),
                        None => Err("dossier mlc01 de Cemu introuvable".into()),
                    }
                }
            };
            match outcome {
                Ok(()) => {
                    if mode != extras::Mode::ExternalContent {
                        extras::mark_installed(&extras_dir, &s.fs_name, s.fs_size_bytes);
                    }
                    loaded.push(s.fs_name.as_str());
                }
                Err(e) => shell::log(&app, &format!("launch rom={rom_id}: {} non installé ({e})", s.fs_name)),
            }
        }
        if mode == extras::Mode::ExternalContent
            && !loaded.is_empty()
            && let Some(ini) = emu.config_ini(exe, &vars)
        {
            emulators::register_external_content(&ini, &extras_dir)
                .map_err(|e| fail("launch-failed", format!("Configuration des mises à jour/DLC : {e}")))?;
        }
        if !loaded.is_empty() {
            shell::log(&app, &format!("launch rom={rom_id}: mises à jour/DLC : {}", loaded.join(", ")));
        }
    }
    // RetroTogether: virtual controllers recreated in player order (J1 = port 1).
    let _ = tauri::async_runtime::spawn_blocking(phone::order_players).await;

    // Controllers as SDL sees them: Android controllers over Bluetooth get an
    // SDL mapping (passed to the emulator), and Eden/Eglantine, which start
    // keyboard-only, get player 1 pointed at the connected pad.
    let retroarch = cfg.emulator_paths.get("retroarch").map(PathBuf::from);
    let mut phone_mappings = Vec::new();
    let mut pad_ignore = String::new();
    let mut ra_append: Option<PathBuf> = None;
    match controller::find_sdl(std::path::Path::new(exe), retroarch.as_deref()) {
        Some(lib) => {
            let ini = emu.config_ini(exe, &vars);
            let (emu_id, exe_path) = (emu.id.clone(), PathBuf::from(exe));
            let save_dir = emu.save_dirs(exe, Some(&target), &vars, &cfg.save_dirs).into_iter().next();
            let overrides = cfg.player_overrides.clone();
            let virtual_pads = phone::virtual_count();
            let pad_order = cfg.pad_order.clone();
            let wii = cfg.wii_auto && rom.platform_slug == "wii";
            let off = pads::off(&app);
            let ra_file = (cfg.retroarch_players && emu.id == "retroarch")
                .then(|| app.path().app_local_data_dir().ok().map(|d| d.join("retroarch-players.cfg")))
                .flatten();
            let ra_target = ra_file.clone();
            let res = tauri::async_runtime::spawn_blocking(move || {
                let ra_file = ra_target;
                let mut found = controller::detect(&lib)?;
                // Controllers turned off in the settings: hidden from SDL (by
                // ids; not the Xbox 360 ids, shared by phones' virtual
                // controllers) and given no player. Phones turned off have no
                // virtual controller at all.
                let mut ignore: Vec<(u16, u16)> = Vec::new();
                for p in &found.pads {
                    if off.contains(&pads::pad_key(&p.guid))
                        && let Some(vp) = pads::vid_pid(&p.guid).filter(|vp| *vp != pads::VIGEM)
                        && !ignore.contains(&vp)
                    {
                        ignore.push(vp);
                    }
                }
                // What the emulator's SDL will list, in its order (for RetroArch's ports).
                let sdl_seen: Vec<(String, usize, String)> = found
                    .pads
                    .iter()
                    .filter(|p| pads::vid_pid(&p.guid).is_none_or(|vp| !ignore.contains(&vp)))
                    .map(|p| (p.guid.clone(), p.port, p.path.clone()))
                    .collect();
                let mut vigem_left = virtual_pads;
                found.pads.retain(|p| {
                    if pads::vid_pid(&p.guid) == Some(pads::VIGEM) && vigem_left > 0 {
                        vigem_left -= 1;
                        return true;
                    }
                    !off.contains(&pads::pad_key(&p.guid))
                });
                // A phone whose app is closed may still be listed: its idle
                // controller would take a player's place.
                let before = found.pads.len();
                found.pads.retain(|p| p.name != controller::PHONE_NAME || bt_phone::answers(&p.path));
                let idle_phones = before - found.pads.len();
                // A phone linked by Wi-Fi plays through its virtual controller and
                // drops its Bluetooth one, which Windows may still list: Bluetooth
                // phone controllers go after the others, or the idle one took
                // player 1 and the phone drove player 2.
                if virtual_pads > 0 {
                    found.pads.sort_by_key(|p| p.name == controller::PHONE_NAME);
                }
                // Player order chosen in the settings for every controller (by
                // name; same names keep their order, unknown ones come last).
                if !pad_order.is_empty() {
                    found.pads.sort_by_key(|p| pad_order.iter().position(|n| *n == p.name).unwrap_or(usize::MAX));
                }
                // Player numbers chosen in the settings for Bluetooth phones: move
                // their controller to that place in the order (configured emulators
                // and the number shown on the phone follow).
                let bt_names = bt_link::connected_phones();
                let mut phone_at: Vec<usize> =
                    found.pads.iter().enumerate().filter(|(_, p)| p.name == controller::PHONE_NAME).map(|(i, _)| i).collect();
                for (name, pos) in bt_names.iter().zip(phone_at.clone()) {
                    if let Some(want) = overrides.get(name).map(|n| (*n as usize).saturating_sub(1))
                        && want < found.pads.len()
                        && want != pos
                    {
                        found.pads.swap(pos, want);
                        for p in phone_at.iter_mut() {
                            if *p == want {
                                *p = pos;
                            } else if *p == pos {
                                *p = want;
                            }
                        }
                    }
                }
                // Bluetooth phones get player numbers in the emulator's order.
                bt_phone::order(found.pads.iter().map(|p| p.path.clone()).collect());
                // Positions follow each phone through the swaps above.
                let phone_positions = phone_at;
                bt_link::order(phone_positions.clone());
                // Through RomM for phones without a network link: Bluetooth name -> player.
                let bt_players: Vec<(String, u8)> =
                    bt_names.into_iter().zip(phone_positions.iter().map(|i| (*i + 1) as u8)).collect();
                // RetroTogether: each controller becomes a player in the emulator.
                let players = match (emu_id.as_str(), &ini, &save_dir) {
                    (_, Some(ini), _) => controller::apply(ini, &found.pads)?,
                    ("pcsx2", _, Some(dir)) => Some(players::pcsx2(dir, &found.pads)?.join(", ")),
                    ("duckstation", _, Some(dir)) => Some(players::duckstation(dir, &found.pads)?.join(", ")),
                    ("dolphin", _, Some(dir)) if wii => Some(players::wiimotes(dir, &found.pads)?.join(", ")),
                    ("dolphin", _, Some(dir)) => Some(players::dolphin(dir, &found.pads)?.join(", ")),
                    ("retroarch", _, _) => {
                        players::retroarch(&exe_path, &found.phones)?;
                        match &ra_file {
                            Some(f) => {
                                let ports: Vec<usize> = found
                                    .pads
                                    .iter()
                                    .filter_map(|p| sdl_seen.iter().position(|s| s.0 == p.guid && s.1 == p.port && s.2 == p.path))
                                    .collect();
                                Some(players::retroarch_players(f, &ports)?)
                            }
                            None => None,
                        }
                    }
                    _ => None,
                }
                .filter(|s| !s.is_empty());
                let ignore_env = ignore.iter().map(|(v, p)| format!("0x{v:04x}/0x{p:04x}")).collect::<Vec<_>>().join(",");
                Ok::<_, String>((found.phone_mappings, players, bt_players, idle_phones, ignore_env))
            })
            .await
            .map_err(|e| e.to_string())
            .and_then(|r| r);
            match res {
                Ok((mappings, applied, bt_players, idle_phones, ignore_env)) => {
                    if !ignore_env.is_empty() {
                        shell::log(&app, &format!("manette : manettes désactivées masquées ({ignore_env})"));
                    }
                    pad_ignore = ignore_env;
                    ra_append = ra_file.clone().filter(|f| f.exists() && emu.id == "retroarch");
                    if idle_phones > 0 {
                        shell::log(&app, &format!("manette : {idle_phones} manette(s) Android Bluetooth inactive(s) (app fermée), ignorée(s)"));
                    }
                    relay::publish_players(app.clone(), client.clone(), bt_players);
                    if !mappings.is_empty() {
                        shell::log(&app, "manette : manette Android (Bluetooth) détectée");
                    }
                    if let Some(name) = applied {
                        shell::log(&app, &format!("manette : {name}"));
                    }
                    phone_mappings = mappings;
                    // Linux RetroArch: the Wi-Fi phones' controller under its
                    // own name (see players::retroarch).
                    if cfg!(target_os = "linux") && emu.id == "retroarch" && phone::virtual_count() > 0 {
                        phone_mappings.push(controller::wifi_pad_mapping());
                    }
                }
                Err(e) => shell::log(&app, &format!("manette : {e}")),
            }
        }
        None => shell::log(&app, "manette : SDL3 introuvable, configuration inchangée"),
    }
    let save_dirs = emu.save_dirs(exe, Some(&target), &vars, &cfg.save_dirs);
    shell::log(&app, &format!("launch rom={rom_id} ({}) : {} via {}, fichier {} (dossier : {multi}), saves {:?}",
        rom.fs_name, rom.platform_slug, emu.name, target.display(), save_dirs));
    let data_dir = app.path().app_local_data_dir().map_err(|e| fail("launch-failed", e.to_string()))?;
    let mut index = saves::Index::load(data_dir.join("saves-index.json"));
    // RetroArch keeps one `<rom stem>.srm` per game: RomM's other saves fit.
    let single_file_as = (!emu.cores.is_empty())
        .then(|| target.file_stem().map(|s| format!("{}.srm", s.to_string_lossy())))
        .flatten();
    let mut deferred = false;
    // Local files replaced by RomM's copy are kept here first.
    let backup = data_dir
        .join("save-backups")
        .join(format!("{rom_id}-{}", emu.id))
        .join(chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string());
    // A previous upload failed: the local save is newer than RomM's. Send it
    // first; while that fails, keep it (never replace it with RomM's copy).
    let mut keep_local = false;
    if !save_dirs.is_empty() && index.pending(rom.id, &emu.id) && offline {
        keep_local = true;
    } else if !save_dirs.is_empty() && index.pending(rom.id, &emu.id) {
        let core = emu.core(&rom.platform_slug);
        match saves::upload(&client, &rom, &emu.id, core, &save_dirs, &dest, None, &mut index).await {
            Ok(sent) => {
                let _ = index.set_pending(rom.id, &emu.id, false);
                if matches!(sent, saves::Sent::KeptServer | saves::Sent::KeptLocal) {
                    let sync = conflict_sync(&app, rom_id, &sent);
                    launch_state(&app, rom_id, json!({ "status": "sync", "sync": sync }));
                } else {
                    shell::log(&app, &format!("sync rom={rom_id}: envoi en attente réussi"));
                }
            }
            Err(e) => {
                keep_local = true;
                shell::log(&app, &format!("sync rom={rom_id}: envoi en attente toujours impossible ({e}) : copie locale gardée"));
            }
        }
    }
    if offline && !save_dirs.is_empty() {
        shell::log(&app, &format!("sync rom={rom_id}: hors ligne, sauvegarde locale utilisée (envoyée au retour de la connexion)"));
    }
    if !save_dirs.is_empty() && !keep_local && !offline {
        if cancelled(rom_id) {
            return Err(fail("download-failed", "Lancement annulé".into()));
        }
        launch_state(&app, rom_id, json!({ "status": "downloading", "stage": "save" }));
        // A failed restore must not block playing; the page is told.
        let action = match saves::restore(&client, &rom, &emu.id, &save_dirs, single_file_as.as_deref(), &backup, &mut index).await {
            Ok(restored) => {
                shell::log(&app, &format!("sync rom={rom_id}: restauration : {}", restored.message));
                deferred = restored.deferred;
                json!({ "action": "downloaded", "slot": saves::SLOT })
            }
            Err(e) => {
                shell::log(&app, &format!("sync rom={rom_id}: restauration échouée : {e}"));
                json!({ "action": "failed", "slot": saves::SLOT, "detail": e })
            }
        };
        launch_state(&app, rom_id, json!({ "status": "sync", "sync": action }));
    }

    if let Some(core) = emu.core_file(exe, &rom.platform_slug) {
        let name = core.file_stem().map(|s| s.to_string_lossy().into_owned());
        launch_state(&app, rom_id, json!({ "status": "downloading", "stage": "core", "core": name }));
        install::ensure_core(&core).await.map_err(|e| fail("download-failed", e))?;
    }

    // Second screen (DS bottom screen, Wii U GamePad) on the phone, Windows.
    let mut dual = false;
    if dualscreen::supported(&emu.id) {
        let on = phone::any_connected();
        let mut c = config::load(&app);
        let was_on = c.dual_screen.contains(&emu.id);
        if on || was_on {
            match dualscreen::prepare(&emu.id, std::path::Path::new(exe), on) {
                Ok(_) => {
                    c.dual_screen.retain(|e| e != &emu.id);
                    if on {
                        c.dual_screen.push(emu.id.clone());
                    }
                    let _ = config::save(&app, &c);
                    dual = on;
                }
                Err(e) => shell::log(&app, &format!("second écran : {e}")),
            }
        }
    }

    // Remote play: what the emulator needs (RetroArch relay, PPSSPP ad hoc,
    // Flycast GGPO, Dolphin netplay, multiplayer rooms).
    let plan = match (&remote, net_kind) {
        (Some(mode), Some(kind)) => {
            let save_root = save_dirs.first().cloned();
            let ppsspp_ini = (emu.id == "ppsspp")
                .then(|| save_root.as_ref().and_then(|d| d.parent()).map(|psp| psp.join("SYSTEM").join("ppsspp.ini")))
                .flatten();
            let qt_config = if kind == netplay::Kind::AzaharRoom {
                azahar_qt_config(exe, &vars)
            } else {
                emu.config_ini(exe, &vars)
            };
            let files = netplay::Files {
                ppsspp_ini,
                qt_config,
                rom_dir: target.parent().map(PathBuf::from).unwrap_or_default(),
                username: if cfg.username.is_empty() { "AetherPlay".into() } else { cfg.username.clone() },
                game: rom.name.clone().unwrap_or_else(|| rom.fs_name.clone()),
            };
            netplay::plan(mode, kind, &netplay::config_dir(&data_dir), &files).map_err(|e| fail("launch-failed", e))?
        }
        _ => netplay::Plan::default(),
    };
    let room = plan.room.clone();
    let mut extra = plan.args.clone();
    extra.extend(emulators::split_args(&game.args));
    // RetroArch: players set by AetherPlay (see players::retroarch_players).
    if let Some(f) = &ra_append {
        extra.insert(0, f.to_string_lossy().into_owned());
        extra.insert(0, "--appendconfig".into());
    }
    if !game.is_empty() {
        shell::log(&app, &format!("launch rom={rom_id} : réglages du jeu (plein écran {:?}, options {:?})", game.fullscreen, game.args));
    }
    let guest = matches!(remote, Some(netplay::Mode::Join(_)));
    if let Some(netplay::Mode::Join(s)) = &remote
        && net_kind == Some(netplay::Kind::RetroArch)
        && let Err(e) = netplay::set_main_password(std::path::Path::new(exe), &s.password)
    {
        shell::log(&app, &format!("jeu à distance : mot de passe non écrit ({e})"));
    }
    let started = std::time::SystemTime::now();
    if cancelled(rom_id) {
        return Err(fail("download-failed", "Lancement annulé".into()));
    }
    // Dolphin's netplay: its window, prefilled, instead of starting the game.
    let replaced;
    let run_emu = match &plan.replace {
        Some(args) => {
            let mut e = emu.clone();
            e.args = args.clone();
            e.fullscreen_args.clear();
            replaced = e;
            &replaced
        }
        // In-game menu: "Quitter" closes Dolphin without its "stop the
        // emulation?" question (for this run only, its settings are kept).
        None if cfg.ingame_menu && emu.id == "dolphin" => {
            let mut e = emu.clone();
            e.args.insert(0, "--config=Dolphin.Interface.ConfirmStop=False".into());
            replaced = e;
            &replaced
        }
        None => emu,
    };
    let mut child = emulators::command(
        run_emu,
        exe,
        &rom.platform_slug,
        &target,
        fullscreen || game.fullscreen.unwrap_or(cfg.fullscreen),
        save_dirs.first().map(PathBuf::as_path),
        &extra,
    )
        .and_then(|mut c| {
            controller::real_pads(c.as_std_mut());
            if !pad_ignore.is_empty() {
                let mut all = controller::ignore_base();
                if !all.is_empty() {
                    all.push(',');
                }
                all.push_str(&pad_ignore);
                c.env("SDL_GAMECONTROLLER_IGNORE_DEVICES", all);
            }
            if ra_append.is_some() {
                // Same controller order as AetherPlay's detection (ports).
                c.env("SDL_JOYSTICK_RAWINPUT", "0");
                c.env("SDL_JOYSTICK_HIDAPI_XBOX", "0");
            }
            if !phone_mappings.is_empty() {
                let mut all = std::env::var("SDL_GAMECONTROLLERCONFIG").unwrap_or_default();
                for m in &phone_mappings {
                    all.push('\n');
                    all.push_str(m);
                }
                c.env("SDL_GAMECONTROLLERCONFIG", all.trim());
            }
            c.spawn().map_err(|e| format!("Impossible de lancer {} : {e}", emu.name))
        })
        .map_err(|e| fail("launch-failed", e))?;
    gamepad::set_running(child.id());
    ingame::set_game(Some(ingame::Game {
        emulator: emu.id.clone(),
        rom_id,
        platform: rom.platform_slug.clone(),
        title: rom.name.clone().unwrap_or_else(|| rom.fs_name.clone()),
    }));
    // Released when the game ends (below), no longer when this returns.
    lock.0 = false;
    launch_state(&app, rom_id, json!({ "status": "running" }));
    if dual && let Some(pid) = child.id() {
        shell::log(&app, "second écran : envoi vers le téléphone");
        dualscreen::start(&emu.id, pid);
    }
    // The Android controller switches to this console's layout.
    let cover = if offline { None } else { client.cover(&rom).await };
    phone::game_started(&rom, cover);
    relay::game_started(app.clone(), client.clone(), rom.id);
    if guest {
        shell::log(&app, &format!("jeu à distance rom={rom_id}: connexion à la partie de l'hôte"));
        if let Some(hint) = &plan.hint {
            let _ = app.emit("netplay", json!({ "romId": rom_id, "status": "assist", "message": hint }));
        }
    }
    // Other emulators: the invitation goes out as soon as the game starts.
    if let Some(mut session) = plan.invite.clone() {
        if let Some(netplay::Mode::Host { to }) = &remote {
            session.to = to.clone();
        }
        let (app3, client3, rom3, hint) = (app.clone(), client.clone(), rom.id, plan.hint.clone());
        tauri::async_runtime::spawn(async move {
            match netplay::publish(&client3, rom3, &session).await {
                Ok(_) => {
                    shell::log(&app3, &format!("jeu à distance rom={rom3}: invitation publiée ({}, adresses {:?})", session.kind, session.addresses));
                    let _ = app3.emit("netplay", json!({ "romId": rom3, "status": "ready", "message": hint }));
                }
                Err(e) => {
                    shell::log(&app3, &format!("jeu à distance rom={rom3}: {e}"));
                    let _ = app3.emit("netplay", json!({ "romId": rom3, "status": "failed", "message": e }));
                }
            }
        });
    }
    // Host: find the relay session, then invite through RomM.
    let hosting = room.is_some() || plan.invite.is_some();
    let invited = match &remote {
        Some(netplay::Mode::Host { to }) => to.clone(),
        _ => Vec::new(),
    };
    if let Some((nick, password)) = room {
        let (app3, client3, rom3) = (app.clone(), client.clone(), rom.id);
        tauri::async_runtime::spawn(async move {
            let _ = app3.emit("netplay", json!({ "romId": rom3, "status": "searching" }));
            let ended = || !gamepad::is_running();
            let result = match netplay::find_room(&nick, &password, ended).await {
                Ok(mut session) => {
                    session.to = invited;
                    netplay::publish(&client3, rom3, &session).await.map(|_| session)
                }
                Err(e) => Err(e),
            };
            match result {
                Ok(session) => {
                    shell::log(&app3, &format!("jeu à distance rom={rom3}: invitation publiée (relais {}:{})", session.ip, session.port));
                    let _ = app3.emit("netplay", json!({ "romId": rom3, "status": "ready" }));
                }
                Err(e) => {
                    shell::log(&app3, &format!("jeu à distance rom={rom3}: {e}"));
                    let _ = app3.emit("netplay", json!({ "romId": rom3, "status": "failed", "message": e }));
                }
            }
        });
    }

    let app2 = app.clone();
    tauri::async_runtime::spawn(async move {
        let code = child.wait().await.ok().and_then(|s| s.code());
        gamepad::set_running(None);
        ingame::game_ended(&app2);
        LAUNCHING.store(false, std::sync::atomic::Ordering::SeqCst);
        if dual {
            dualscreen::stop();
        }
        phone::game_ended();
        relay::game_ended(app2.clone(), client.clone());
        if hosting {
            netplay::withdraw_all(&client, rom_id).await;
        }
        // Back to the library, ready for the next pick with the controller.
        if let Some(win) = app2.get_webview_window("main") {
            let _ = win.set_focus();
        }
        launch_state(&app2, rom_id, json!({ "status": "exited", "exitCode": code }));
        // A guest's save holds the host's game: never sent over the guest's own.
        if save_dirs.is_empty() || guest {
            return;
        }
        if deferred {
            // First run of the game on this machine: the emulator profile now
            // exists, so put RomM's save in place over the blank one, and do not
            // upload that blank session.
            let what = match saves::restore(&client, &rom, &emu.id, &save_dirs, single_file_as.as_deref(), &backup, &mut index).await {
                Ok(r) => r.message,
                Err(e) => format!("échec : {e}"),
            };
            shell::log(&app2, &format!("sync rom={rom_id}: restauration reportée : {what}"));
            launch_state(&app2, rom_id, json!({ "status": "sync", "sync": { "action": "downloaded", "slot": saves::SLOT } }));
            return;
        }
        let core = emu.core(&rom.platform_slug);
        let action = match saves::upload(&client, &rom, &emu.id, core, &save_dirs, &dest, Some(started), &mut index).await {
            Ok(saves::Sent::Saved) => {
                let _ = index.set_pending(rom.id, &emu.id, false);
                shell::log(&app2, &format!("sync rom={rom_id}: sauvegarde envoyée sur RomM"));
                Some(json!({ "action": "uploaded", "slot": saves::SLOT }))
            }
            Ok(sent @ (saves::Sent::KeptServer | saves::Sent::KeptLocal)) => {
                let _ = index.set_pending(rom.id, &emu.id, false);
                Some(conflict_sync(&app2, rom_id, &sent))
            }
            Ok(saves::Sent::Nothing) => {
                let dirs: Vec<String> = save_dirs.iter().map(|d| d.display().to_string()).collect();
                shell::log(&app2, &format!("sync rom={rom_id}: aucun fichier modifié pendant la partie dans {dirs:?}"));
                None
            }
            Err(e) => {
                // Retried before the next session; until then RomM's older copy
                // never replaces this one.
                let _ = index.set_pending(rom.id, &emu.id, true);
                shell::log(&app2, &format!("sync rom={rom_id}: envoi échoué, renvoyé dès que le serveur répond : {e}"));
                Some(json!({ "action": "failed", "slot": saves::SLOT, "detail": e }))
            }
        };
        // Always a local copy of the game's saves, whatever RomM said.
        if let Ok(dir) = app2.path().app_local_data_dir() {
            match saves::snapshot(&index, rom.id, &emu.id, &save_dirs, &dir.join("save-copies")) {
                Ok(Some(path)) => shell::log(&app2, &format!("sync rom={rom_id}: copie locale : {}", path.display())),
                Ok(None) => {}
                Err(e) => shell::log(&app2, &format!("sync rom={rom_id}: copie locale impossible : {e}")),
            }
        }
        if let Some(sync) = action {
            launch_state(&app2, rom_id, json!({ "status": "sync", "sync": sync }));
        }
    });
    Ok(LaunchResult { rom_id, emulator: emu.name.clone() })
}

/// `rommNative.launch`. The request also carries the download path and cores,
/// but the shell resolves the ROM and emulator itself from the ROM id.
#[tauri::command]
async fn native_launch(app: AppHandle, request: Value) -> Result<LaunchResult, LaunchError> {
    let rom_id = request["romId"].as_u64().ok_or(LaunchError { code: "invalid-request", message: "romId manquant".into() })?;
    launch(app, rom_id, request["fullscreen"].as_bool().unwrap_or(false)).await
}

/// `rommNative.cancel`: stops a launch still downloading or preparing (it
/// then fails with "download-failed", which the page reads as the cancel).
#[tauri::command]
fn native_cancel(app: AppHandle, rom_id: u64) {
    if LAUNCHING.load(std::sync::atomic::Ordering::SeqCst) {
        CANCEL.store(rom_id, std::sync::atomic::Ordering::SeqCst);
        shell::log(&app, &format!("launch rom={rom_id}: annulation demandée"));
    }
}

/// `rommNative.getPlatformSupportAll`: platform slug -> PlatformSupport.
#[tauri::command]
fn native_platform_support(app: AppHandle, queries: Vec<Value>) -> HashMap<String, Value> {
    let cfg = config::load(&app);
    queries
        .iter()
        .filter_map(|q| q["platformSlug"].as_str())
        .map(|slug| {
            let answer = match emulators::resolve(slug, &cfg.paths_for(None), &cfg.platform_emulators) {
                Some((emu, _)) => json!({ "supported": true, "emulator": emu.name }),
                None if emulators::catalog().iter().any(|e| e.platforms.iter().any(|p| p == slug)) => {
                    json!({ "supported": false, "reason": "no-emulator-configured" })
                }
                None => json!({ "supported": false, "reason": "unsupported-platform" }),
            };
            (slug.to_string(), answer)
        })
        .collect()
}

/// `rommNative.openSettings`: the app's own settings in a separate window.
#[tauri::command]
// Async: creating a window from a synchronous command deadlocks WebView2 on
// Windows (blank window that cannot be closed).
async fn open_settings(app: AppHandle) -> Result<(), String> {
    shell::open_settings(&app).map_err(|e| e.to_string())
}

/// Shows the RomM interface in the main window (after login / first-run setup).
#[tauri::command]
fn open_romm(app: AppHandle) -> Result<(), String> {
    shell::open_romm(&app).map_err(|e| e.to_string())
}

/// Boolean app options shown on the AetherPlay settings page.
#[tauri::command]
fn set_option(app: AppHandle, name: String, value: bool) -> Result<(), String> {
    let mut cfg = config::load(&app);
    match name.as_str() {
        "fullscreen" => cfg.fullscreen = value,
        "quit_combo" => cfg.quit_combo = value,
        "wii_auto" => cfg.wii_auto = value,
        "ingame_menu" => cfg.ingame_menu = value,
        "web_pad" => cfg.web_pad = value,
        "emu_europe_fr" => cfg.emu_europe_fr = value,
        "prefer_flatpak" => cfg.prefer_flatpak = value,
        "retroarch_players" => cfg.retroarch_players = value,
        "steam_input" => {
            cfg.steam_input = value;
            controller::STEAM_INPUT.store(value, std::sync::atomic::Ordering::SeqCst);
        }
        "app_fullscreen" => {
            cfg.app_fullscreen = value;
            apply_fullscreen(&app, value);
        }
        _ => return Err(format!("Option inconnue : {name}")),
    }
    config::save(&app, &cfg)
}

fn apply_fullscreen(app: &AppHandle, on: bool) {
    // Every view showing the state (top bar, settings) follows it.
    let _ = app.emit("app-fullscreen", on);
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_fullscreen(on);
        if !on {
            let _ = win.set_focus();
            display::apply_window_size(app);
        }
    }
}

/// F11 / the interface's button: switches the main window between windowed
/// and fullscreen, remembered for the next start. Returns the new state.
#[tauri::command]
fn toggle_app_fullscreen(app: AppHandle) -> Result<bool, String> {
    let on = !app.get_webview_window("main").and_then(|w| w.is_fullscreen().ok()).unwrap_or(false);
    apply_fullscreen(&app, on);
    let mut cfg = config::load(&app);
    cfg.app_fullscreen = on;
    config::save(&app, &cfg)?;
    Ok(on)
}

#[tauri::command]
fn app_fullscreen_state(app: AppHandle) -> bool {
    app.get_webview_window("main").and_then(|w| w.is_fullscreen().ok()).unwrap_or(false)
}

/// Interface size and effects (display.rs).
#[tauri::command]
fn display_info(app: AppHandle) -> display::Info {
    display::info(&app)
}

/// `scale`: zoom (1.0 = 100 %), 0 = automatic.
#[tauri::command]
fn set_ui_scale(app: AppHandle, scale: f64) -> Result<(), String> {
    let mut cfg = config::load(&app);
    cfg.ui_scale = if scale > 0.0 { scale.clamp(0.75, display::MAX_SCALE) } else { 0.0 };
    config::save(&app, &cfg)?;
    display::apply(&app);
    Ok(())
}

/// `size`: window resolution in pixels, None = free (as the user sizes it).
#[tauri::command]
fn set_window_size(app: AppHandle, size: Option<[u32; 2]>) -> Result<(), String> {
    let mut cfg = config::load(&app);
    cfg.window_size = size.filter(|[w, h]| *w >= 640 && *h >= 400);
    config::save(&app, &cfg)?;
    display::apply_window_size(&app);
    Ok(())
}

/// `lite`: lighter effects, None = automatic. Applied by reloading the page.
#[tauri::command]
fn set_lite_effects(app: AppHandle, lite: Option<bool>) -> Result<(), String> {
    let mut cfg = config::load(&app);
    cfg.lite_effects = lite;
    config::save(&app, &cfg)
}

/// This machine's battery (handheld, laptop), if any.
#[tauri::command]
fn system_battery() -> Option<display::Battery> {
    display::battery()
}

/// Battery of the controllers AetherPlay reads, when they report it.
#[tauri::command]
fn pads_power() -> Vec<gamepad::Power> {
    gamepad::power()
}

/// Native file/folder picker for pages that cannot use the dialog plugin's JS API.
#[tauri::command]
async fn pick_path(app: AppHandle, directory: bool, title: String) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    tauri::async_runtime::spawn_blocking(move || {
        let dialog = app.dialog().file().set_title(title);
        let picked = if directory { dialog.blocking_pick_folder() } else { dialog.blocking_pick_file() };
        picked.map(|p| p.to_string())
    })
    .await
    .ok()
    .flatten()
}

/// Imports a Switch save archive into Eden / Eglantine (see import.rs).
#[tauri::command]
async fn import_save(app: AppHandle, id: String, path: String) -> Result<import::ImportReport, String> {
    let emu = emulators::catalog().iter().find(|e| e.id == id).ok_or("Émulateur inconnu")?;
    if emu.config_ini.is_empty() {
        return Err(format!("L'import de sauvegarde n'est pas disponible pour {}", emu.name));
    }
    let cfg = config::load(&app);
    let exe = cfg.emulator_paths.get(&id).cloned().unwrap_or_default();
    let roots = emu.save_dirs(&exe, None, &path_vars(&app)?, &cfg.save_dirs);
    tauri::async_runtime::spawn_blocking(move || import::import_switch_save(std::path::Path::new(&path), &roots))
        .await
        .map_err(|e| e.to_string())?
}

/// Keys folders of the Switch emulators set up here: (id, name, folder).
/// Switch emulators set up here (Eden, Eglantine…) without decryption keys
/// get those of another one; without system firmware, that of another
/// emulator of the same console.
async fn share_switch(app: &AppHandle) {
    let dirs: Vec<PathBuf> = switch_key_dirs(app).into_iter().map(|(_, _, d)| d).collect();
    for dir in switch_keys::share(&dirs) {
        shell::log(app, &format!("clés Switch copiées dans {}", dir.display()));
    }
    // Firmware only between emulators of the same console (Eden: Switch,
    // Eglantine: Switch 2, each its own firmware).
    let installed = switch_key_dirs(app);
    let mut groups: HashMap<Vec<String>, Vec<PathBuf>> = HashMap::new();
    for e in emulators::catalog().iter() {
        if let Some((_, _, keys)) = installed.iter().find(|(id, _, _)| *id == e.id)
            && let Some(dir) = switch_keys::firmware_dir(keys)
        {
            let mut platforms = e.platforms.clone();
            platforms.sort();
            groups.entry(platforms).or_default().push(dir);
        }
    }
    let filled = tauri::async_runtime::spawn_blocking(move || {
        groups.values().flat_map(|dirs| switch_keys::share_firmware(dirs)).collect::<Vec<_>>()
    })
    .await
    .unwrap_or_default();
    for dir in filled {
        shell::log(app, &format!("firmware copié dans {}", dir.display()));
    }
}

fn switch_key_dirs(app: &AppHandle) -> Vec<(String, String, PathBuf)> {
    let cfg = config::load(app);
    let Ok(vars) = path_vars(app) else { return Vec::new() };
    emulators::catalog()
        .iter()
        .filter(|e| !e.config_ini.is_empty())
        .filter_map(|e| {
            let exe = cfg.emulator_paths.get(&e.id).filter(|p| !p.is_empty())?;
            let root = e.save_dirs(exe, None, &vars, &HashMap::new()).into_iter().next()?;
            Some((e.id.clone(), e.name.clone(), switch_keys::keys_dir(&root)?))
        })
        .collect()
}

/// Controllers as emulators see them (SDL), in the player order used at the
/// next launch: `{ name, phone, idle }` (`idle`: a phone whose app is closed).
#[tauri::command]
async fn detect_controllers(app: AppHandle) -> Result<Vec<serde_json::Value>, String> {
    let cfg = config::load(&app);
    let retroarch = cfg.emulator_paths.get("retroarch").map(PathBuf::from);
    let lib = cfg
        .emulator_paths
        .values()
        .find_map(|exe| controller::find_sdl(std::path::Path::new(exe), retroarch.as_deref()))
        .ok_or("SDL3 introuvable : installe Eden ou Eglantine depuis AetherPlay.")?;
    let order = cfg.pad_order.clone();
    let pads = tauri::async_runtime::spawn_blocking(move || {
        let mut pads = controller::detect(&lib)?.pads;
        pads.sort_by_key(|p| order.iter().position(|n| *n == p.name).unwrap_or(usize::MAX));
        Ok::<_, String>(pads.into_iter().map(|p| {
            let idle = p.name == controller::PHONE_NAME && !bt_phone::answers(&p.path);
            (p, idle)
        }).collect::<Vec<_>>())
    })
    .await
    .map_err(|e| e.to_string())??;
    // The phones' virtual controllers show as Xbox 360 controllers: named
    // after the phones (enabled ones, by player); phones turned off follow.
    let off = pads::off(&app);
    let mut phones = phone::connected();
    phones.sort_by_key(|p| p.2);
    for p in phones.iter_mut() {
        p.1 = pads::fun_name(&app, &p.0);
    }
    let (on_phones, off_phones): (Vec<_>, Vec<_>) = phones.into_iter().partition(|p| !off.contains(&p.0));
    let mut on_phones = on_phones.into_iter();
    let mut out = Vec::new();
    for (p, idle) in pads {
        let vigem = pads::vid_pid(&p.guid) == Some(pads::VIGEM);
        if vigem && let Some((key, fun, player, device)) = on_phones.next() {
            out.push(json!({ "name": p.name, "key": key, "fun": fun, "off": false, "kind": "wifi",
                "device": device, "player": player, "idle": false }));
            continue;
        }
        let key = pads::pad_key(&p.guid);
        let bt = p.name == controller::PHONE_NAME;
        out.push(json!({ "name": p.name, "fun": pads::fun_name(&app, &key), "off": off.contains(&key), "key": key,
            "kind": if bt { "bluetooth" } else { "pad" }, "phone": bt, "idle": idle }));
    }
    // Phones without a virtual controller (driver missing): listed all the same.
    for (key, fun, player, device) in on_phones {
        out.push(json!({ "name": "Téléphone", "key": key, "fun": fun, "off": false, "kind": "wifi",
            "device": device, "player": player, "idle": false }));
    }
    for (key, fun, player, device) in off_phones {
        out.push(json!({ "name": "Xbox 360 Controller", "key": key, "fun": fun, "off": true, "kind": "wifi",
            "device": device, "player": player, "idle": false }));
    }
    Ok(out)
}

/// Turns a controller off (no player in games) or back on.
fn set_pad_enabled(app: AppHandle, key: String, on: bool) -> Result<(), String> {
    pads::set_enabled(&app, &key, on)
}

/// Gives a controller another fun name.
fn rename_pad(app: AppHandle, key: String) -> Result<String, String> {
    pads::rename(&app, &key)
}

/// Player order of the controllers (names, J1 first); empty: automatic.
#[tauri::command]
fn set_pad_order(app: AppHandle, order: Vec<String>) -> Result<(), String> {
    let mut cfg = config::load(&app);
    cfg.pad_order = order;
    config::save(&app, &cfg)
}

/// Remote play: launch `rom_id` as netplay host and invite through RomM.
#[tauri::command]
async fn netplay_host(app: AppHandle, rom_id: u64, to: Vec<String>) -> Result<LaunchResult, LaunchError> {
    netplay::prepare(netplay::Mode::Host { to });
    launch(app, rom_id, false).await
}

/// Remote play: join another user's game.
#[tauri::command]
async fn netplay_join(app: AppHandle, rom_id: u64, session: netplay::Session) -> Result<LaunchResult, LaunchError> {
    netplay::prepare(netplay::Mode::Join(session));
    launch(app, rom_id, false).await
}

/// Other users of the server, to pick whom to invite (RomM may refuse the
/// list to non-admins: the page then lets usernames be typed).
#[tauri::command]
async fn netplay_users(app: AppHandle) -> Result<Vec<String>, String> {
    let client = client(&app)?;
    let me = client.me().await?["username"].as_str().unwrap_or_default().to_string();
    let mut names: Vec<String> = client
        .users()
        .await?
        .iter()
        .filter_map(|u| u["username"].as_str().map(str::to_owned))
        .filter(|n| *n != me)
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    Ok(names)
}

/// Remote plays other users of the server offer right now.
/// What the controller's buttons do in this game (its emulator, the game's
/// own choice first): `{ emulator, items: [{ ctl, label }] }`, or None when
/// AetherPlay does not know it for sure.
pub(crate) fn controls_layout(app: AppHandle, rom_id: u64, platform: String) -> Option<Value> {
    let cfg = config::load(&app);
    let mut preferred = cfg.platform_emulators.clone();
    if let Some(id) = cfg.games.get(&rom_id.to_string()).and_then(|g| g.emulator.clone()) {
        preferred.insert(platform.clone(), id);
    }
    let paths = cfg.paths_for(None);
    let (emu, _) = emulators::resolve(&platform, &paths, &preferred)?;
    let items = controls::layout(&emu.id, emu.core(&platform), &platform, cfg.wii_auto)?;
    let items: Vec<Value> = items.iter().map(|(c, l)| json!({ "ctl": c, "label": l })).collect();
    Some(json!({ "emulator": emu.name, "items": items }))
}

/// Whether this console's emulator here can play remotely, and how
/// (automatic, or a step in the emulator). None: no remote play.
#[tauri::command]
fn netplay_support(app: AppHandle, platform: String) -> Option<Value> {
    let cfg = config::load(&app);
    let paths = cfg.paths_for(None);
    let (emu, _) = emulators::resolve(&platform, &paths, &cfg.platform_emulators)?;
    let kind = netplay::kind_for(&emu.id, emu.core(&platform).is_some(), !emu.config_ini.is_empty())?;
    Some(json!({ "kind": kind.id(), "automatic": kind.automatic(), "emulator": emu.name }))
}

#[tauri::command]
async fn netplay_invites(app: AppHandle) -> Result<Vec<netplay::Invite>, String> {
    netplay::invites(&client(&app)?).await
}

/// Switch emulators set up here and whether they have decryption keys.
#[tauri::command]
fn switch_keys_status(app: AppHandle) -> Vec<serde_json::Value> {
    switch_key_dirs(&app)
        .into_iter()
        .map(|(id, name, dir)| json!({ "id": id, "name": name, "keys": switch_keys::has_keys(&dir), "dir": dir }))
        .collect()
}

/// Installs the user's prod.keys (and the title.keys beside it) into every
/// Switch emulator set up here.
#[tauri::command]
fn import_switch_keys(app: AppHandle, path: String) -> Result<usize, String> {
    let dirs: Vec<PathBuf> = switch_key_dirs(&app).into_iter().map(|(_, _, d)| d).collect();
    if dirs.is_empty() {
        return Err("Aucun émulateur Switch installé (Eden, Eglantine).".into());
    }
    let files = switch_keys::import(std::path::Path::new(&path), &dirs)?;
    shell::log(&app, &format!("clés Switch importées ({files} fichier(s)) dans {} émulateur(s)", dirs.len()));
    Ok(dirs.len())
}

/// Shows the diagnostic log (aetherplay.log) in the file manager.
#[tauri::command]
fn open_log(app: AppHandle) -> Result<(), String> {
    let file = app.path().app_log_dir().map_err(|e| e.to_string())?.join("aetherplay.log");
    if !file.exists() {
        return Err("Le journal est vide pour l'instant.".into());
    }
    tauri_plugin_opener::reveal_item_in_dir(file).map_err(|e| e.to_string())
}

/// Uploads from the interface (saves, states, covers…): webviews do not hand
/// file contents to the `romm://` handler (RomM received 0-byte files), so
/// bridge.js sends the encoded multipart body here, relayed like any request.
#[tauri::command]
async fn proxy_upload(app: AppHandle, request: tauri::ipc::Request<'_>) -> Result<serde_json::Value, String> {
    use base64::Engine;
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else {
        return Err("corps de requête attendu".into());
    };
    let headers = request.headers();
    let get = |k: &str| headers.get(k).and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
    let url = get("x-aep-url");
    if !url.starts_with("/api/") {
        return Err("adresse refusée".into());
    }
    let page_headers: std::collections::HashMap<String, String> =
        serde_json::from_str(&get("x-aep-headers")).unwrap_or_default();
    let mut req = tauri::http::Request::builder().method(get("x-aep-method").as_str()).uri(url.as_str());
    for (k, v) in &page_headers {
        if !k.eq_ignore_ascii_case("content-type") {
            req = req.header(k.as_str(), v.as_str());
        }
    }
    let content_type = get("x-aep-content-type");
    if !content_type.is_empty() {
        req = req.header("content-type", content_type);
    }
    let req = req.body(body.clone()).map_err(|e| e.to_string())?;
    shell::log(&app, &format!("envoi depuis l'interface : {url} ({} octets)", body.len()));
    let res = shell::handle(&app, req).await;
    let headers: serde_json::Map<String, serde_json::Value> = res
        .headers()
        .iter()
        .filter_map(|(k, v)| Some((k.to_string(), serde_json::Value::String(v.to_str().ok()?.to_string()))))
        .collect();
    Ok(serde_json::json!({
        "status": res.status().as_u16(),
        "headers": headers,
        "body": base64::engine::general_purpose::STANDARD.encode(res.body()),
    }))
}

/// Links an Android controller to the RomM server (for Bluetooth-only use):
/// a short code to type in the app, with the server address.
#[tauri::command]
async fn phone_server_code(app: AppHandle) -> Result<serde_json::Value, String> {
    let (code, expires_in) = client(&app)?.phone_pairing_code("AetherPlay manette").await?;
    Ok(serde_json::json!({ "server": config::load(&app).server_url, "code": code, "expires_in": expires_in }))
}

/// Player number of a phone linked to AetherPlay (Wi-Fi or Bluetooth channel).
#[tauri::command]
fn phone_set_player(id: u64, player: u8) {
    phone::change_player(id, player.clamp(1, 8));
}

/// Player number for a Bluetooth phone known by its name (None: automatic).
#[tauri::command]
fn phone_set_bt_player(app: AppHandle, name: String, player: Option<u8>) -> Result<(), String> {
    let mut cfg = config::load(&app);
    match player {
        Some(p) => cfg.player_overrides.insert(name, p.clamp(1, 8)),
        None => cfg.player_overrides.remove(&name),
    };
    config::save(&app, &cfg)
}

/// The update to offer in the pop-up, if any.
#[tauri::command]
fn update_status() -> Option<serde_json::Value> {
    updater::status()
}

/// "Plus tard" in the update pop-up.
#[tauri::command]
fn update_later() {
    updater::postpone();
}

/// "Installer et redémarrer" in the update pop-up.
#[tauri::command]
async fn update_install(app: AppHandle) -> Result<(), String> {
    updater::install(&app).await
}

/// Size of the cover / screenshot cache (bytes).
#[tauri::command]
fn image_cache_size(app: AppHandle) -> u64 {
    shell::image_cache_dir(&app)
        .and_then(|d| std::fs::read_dir(d).ok())
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|e| e.metadata().ok())
        .map(|m| m.len())
        .sum()
}

/// Empties the cover / screenshot cache (they are downloaded again as needed).
#[tauri::command]
fn image_cache_clear(app: AppHandle) -> Result<(), String> {
    match shell::image_cache_dir(&app) {
        Some(dir) if dir.exists() => std::fs::remove_dir_all(dir).map_err(|e| e.to_string()),
        _ => Ok(()),
    }
}

/// Android controller: pairing code, port, connected phones.
#[tauri::command]
fn phone_status(app: AppHandle) -> serde_json::Value {
    let mut status = phone::status();
    status["overrides"] = serde_json::json!(config::load(&app).player_overrides);
    status
}

/// Windows: installs the ViGEmBus driver (virtual controller for Wi-Fi input).
#[tauri::command]
async fn install_vigem(app: AppHandle) -> Result<(), String> {
    #[cfg(windows)]
    {
        let dir = app.path().app_local_data_dir().map_err(|e| e.to_string())?.join("downloads");
        install::install_vigem(&dir).await?;
        shell::log(&app, "manette Android : pilote ViGEmBus installé");
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Err("Uniquement sur Windows".into())
    }
}

/// Forgets every paired phone (they will need the code again).
#[tauri::command]
fn phone_forget(app: AppHandle) -> Result<(), String> {
    let mut cfg = config::load(&app);
    cfg.phones.clear();
    config::save(&app, &cfg)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
/// A Rust panic also goes to aetherplay.log (with where it happened), not
/// only to a terminal nobody sees.
fn install_crash_log(app: &AppHandle) {
    let Ok(dir) = app.path().app_local_data_dir() else { return };
    let file = dir.join("logs").join("aetherplay.log");
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        use std::io::Write;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&file) {
            let _ = writeln!(f, "{now} PLANTAGE : {info}");
        }
        default(info);
    }));
}

/// See controller::detect: true when this process only lists controllers.
/// v1: `aetherplay` alone opens the native interface (`aetherplay-ui`,
/// installed beside it), which then starts `aetherplay --engine` itself. The
/// 0.8.x updater relaunches `aetherplay` after installing, so an update from
/// 0.8.21 lands straight in v1. `--classic` keeps the 0.8.x window. False when
/// this process must go on as usual.
pub fn open_v1() -> bool {
    if std::env::args().skip(1).any(|a| a == "--engine" || a == "--classic") {
        return false;
    }
    spawn_ui()
}

/// Starts the native interface installed beside this program (false when
/// there is none).
pub fn spawn_ui() -> bool {
    let Ok(me) = std::env::current_exe() else { return false };
    let ui = me.with_file_name(if cfg!(windows) { "aetherplay-ui.exe" } else { "aetherplay-ui" });
    if !ui.exists() {
        return false;
    }
    let mut cmd = std::process::Command::new(ui);
    cmd.env("AETHERPLAY_ENGINE", &me);
    cmd.spawn().is_ok()
}

pub fn detect_child() -> bool {
    controller::run_detect_child()
}

pub fn run() {
    display::prepare();
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        // `romm://` serves the bundled RomM interface and relays its API calls.
        .register_asynchronous_uri_scheme_protocol("romm", |ctx, req, responder| {
            let app = ctx.app_handle().clone();
            tauri::async_runtime::spawn(async move { responder.respond(shell::handle(&app, req).await) });
        })
        .setup(|app| {
            // Pending save uploads: at start, then every 3 minutes.
            {
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    loop {
                        tokio::time::sleep(std::time::Duration::from_secs(20)).await;
                        retry_pending_saves(handle.clone());
                        tokio::time::sleep(std::time::Duration::from_secs(160)).await;
                    }
                });
            }
            #[cfg(debug_assertions)]
            sim_launch(app.handle().clone());
            install_crash_log(app.handle());
            controller::STEAM_INPUT.store(config::load(app.handle()).steam_input, std::sync::atomic::Ordering::SeqCst);
            // Native v1 interface (aetherplay-ui): the engine alone, no window.
            if engine::wanted() {
                engine::start(app.handle().clone());
                // Same background services as the full app: quit combo,
                // phone controllers (Wi-Fi, web, Bluetooth).
                gamepad::spawn_watcher(app.handle().clone());
                phone::start(app.handle().clone());
                bt_phone::spawn(app.handle().clone());
                bt_link::spawn(app.handle().clone());
                updater::spawn(app.handle().clone());
                updater::reopen_after_update(app.handle());
                return Ok(());
            }
            shell::create_main_window(app.handle())?;
            display::apply(app.handle());
            gamepad::spawn_watcher(app.handle().clone());
            phone::start(app.handle().clone());
            updater::spawn(app.handle().clone());
            bt_phone::spawn(app.handle().clone());
            bt_link::spawn(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            game_settings,
            set_game_settings,
            open_emulator,
            toggle_app_fullscreen,
            display_info,
            set_ui_scale,
            set_window_size,
            set_lite_effects,
            app_fullscreen_state,
            pads_power,
            system_battery,
            set_server,
            catalog,
            set_emulator_path,
            installable,
            set_platform_emulator,
            set_save_dir,
            save_dirs,
            cache_list,
            cache_delete,
            cache_clear,
            install_emulator,
            native_launch,
            native_cancel,
            native_platform_support,
            open_settings,
            open_romm,
            set_option,
            pick_path,
            import_save,
            open_log,
            phone_status,
            phone_forget,
            image_cache_size,
            image_cache_clear,
            proxy_upload,
            update_status,
            phone_server_code,
            phone_set_player,
            phone_set_bt_player,
            update_later,
            update_install,
            install_vigem,
            switch_keys_status,
            import_switch_keys,
            detect_controllers,
            set_pad_order,
            netplay_host,
            netplay_join,
            netplay_invites,
            netplay_support,
            netplay_users
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
