//! Link to the existing launch engine (`aetherplay --engine`, no window):
//! launches, cancels and platform support go through a local socket, the
//! launch states come back the same way.

use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::OnceLock;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;

const PORT: u16 = 47831;

/// Port the engine listens on (written by it; usual one otherwise).
fn port() -> u16 {
    std::fs::read_to_string(dirs::data_local_dir().unwrap_or_default().join(crate::romm::APP_ID).join("engine.port"))
        .ok()
        .and_then(|p| p.trim().parse().ok())
        .unwrap_or(PORT)
}

static TX: OnceLock<mpsc::UnboundedSender<String>> = OnceLock::new();
/// An update is being installed: this window closes, the engine going away
/// is expected (no reconnection, no new engine started).
static LEAVING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn leaving() {
    LEAVING.store(true, std::sync::atomic::Ordering::SeqCst);
}

pub fn stay() {
    LEAVING.store(false, std::sync::atomic::Ordering::SeqCst);
}

fn is_leaving() -> bool {
    LEAVING.load(std::sync::atomic::Ordering::SeqCst)
}

type Reply = tokio::sync::oneshot::Sender<Result<Value, String>>;
static PENDING: std::sync::Mutex<Option<std::collections::HashMap<u64, Reply>>> = std::sync::Mutex::new(None);
static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Runs one of the engine's settings commands (same names as the web page)
/// and waits for its answer.
pub async fn call(name: &str, args: Value) -> Result<Value, String> {
    let id = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let (tx, rx) = tokio::sync::oneshot::channel();
    PENDING.lock().expect("pending").get_or_insert_default().insert(id, tx);
    send(json!({ "cmd": "call", "id": id, "name": name, "args": args }));
    // Installs and file pickers can take minutes.
    let wait = if matches!(name, "install_emulator" | "install_vigem" | "pick_path" | "import_save" | "update_install" | "update_download" | "update_check") { 1800 } else { 30 };
    match tokio::time::timeout(std::time::Duration::from_secs(wait), rx).await {
        Ok(Ok(r)) => r,
        _ => {
            PENDING.lock().expect("pending").get_or_insert_default().remove(&id);
            Err("le moteur AetherPlay ne répond pas".into())
        }
    }
}

/// An answer to `call`: true when it was one.
fn reply(v: &Value) -> bool {
    if v["event"] != "reply" {
        return false;
    }
    let id = v["id"].as_u64().unwrap_or(0);
    if let Some(tx) = PENDING.lock().expect("pending").get_or_insert_default().remove(&id) {
        let r = if v["ok"] == true { Ok(v["result"].clone()) } else { Err(v["error"].as_str().unwrap_or("erreur").to_string()) };
        let _ = tx.send(r);
    }
    true
}

pub fn send(msg: Value) {
    if let Some(tx) = TX.get() {
        let _ = tx.send(msg.to_string());
    }
}

/// The engine binary: AETHERPLAY_ENGINE, the dev builds of this repository,
/// next to this program, then the installed app.
fn engine_exe() -> Option<PathBuf> {
    let name = if cfg!(windows) { "aetherplay.exe" } else { "aetherplay" };
    let mut c: Vec<PathBuf> = Vec::new();
    if let Ok(p) = std::env::var("AETHERPLAY_ENGINE") {
        c.push(p.into());
    }
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("src-tauri").join("target");
    c.push(repo.join("release").join(name));
    c.push(repo.join("debug").join(name));
    if let Ok(me) = std::env::current_exe()
        && let Some(dir) = me.parent()
    {
        c.push(dir.join(name));
    }
    if cfg!(windows) {
        c.push(PathBuf::from(r"C:\Program Files\AetherPlay\aetherplay.exe"));
    }
    // Dev builds: the most recent one (an old build has no --engine mode).
    let mut found: Vec<PathBuf> = c.into_iter().filter(|p| p.exists()).collect();
    if found.len() > 1 && std::env::var("AETHERPLAY_ENGINE").is_err() {
        let age = |p: &PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
        let (repo, other): (Vec<_>, Vec<_>) = found.into_iter().partition(|p| p.starts_with(&repo));
        let mut repo = repo;
        repo.sort_by_key(|p| std::cmp::Reverse(age(p)));
        found = repo.into_iter().chain(other).collect();
    }
    found.into_iter().next()
}

fn spawn_engine() -> Result<(), String> {
    let exe = engine_exe().ok_or("moteur AetherPlay introuvable")?;
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--engine");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Connects (starting the engine if needed), forwards its events to
/// `on_event`, and reconnects whenever the link drops.
pub async fn run(on_event: impl Fn(Value) + Send + 'static, on_status: impl Fn(Result<(), String>) + Send + 'static) {
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    let _ = TX.set(tx);
    loop {
        let mut spawned = false;
        let mut tries = 0;
        let sock = loop {
            match tokio::net::TcpStream::connect(("127.0.0.1", port())).await {
                Ok(s) => break Some(s),
                Err(_) if !spawned => {
                    spawned = true;
                    if let Err(e) = spawn_engine() {
                        on_status(Err(e));
                        break None;
                    }
                }
                Err(_) => {}
            }
            tries += 1;
            if tries > 120 {
                break None; // 30 s: start it again
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        };
        let Some(sock) = sock else {
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            continue;
        };
        // Commands queued while disconnected are stale (e.g. a launch).
        while rx.try_recv().is_ok() {}
        on_status(Ok(()));
        let (rd, mut wr) = sock.into_split();
        let mut lines = BufReader::new(rd).lines();
        loop {
            tokio::select! {
                cmd = rx.recv() => {
                    let Some(cmd) = cmd else { return };
                    if wr.write_all(format!("{cmd}
").as_bytes()).await.is_err() {
                        break;
                    }
                }
                line = lines.next_line() => match line {
                    Ok(Some(line)) => {
                        if let Ok(v) = serde_json::from_str::<Value>(&line)
                            && !reply(&v)
                        {
                            on_event(v);
                        }
                    }
                    _ => break,
                }
            }
        }
        // Calls in flight will get no answer.
        if let Some(p) = PENDING.lock().expect("pending").as_mut() {
            for (_, tx) in p.drain() {
                let _ = tx.send(Err("moteur arrêté".into()));
            }
        }
        if is_leaving() {
            // Updating: this window is about to close.
            tokio::time::sleep(std::time::Duration::from_secs(10)).await;
            if is_leaving() {
                std::process::exit(0);
            }
            continue;
        }
        on_status(Err("moteur arrêté, reconnexion…".into()));
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
}

pub fn launch(rom_id: u64) {
    send(json!({ "cmd": "launch", "romId": rom_id, "fullscreen": false }));
}

pub fn cancel(rom_id: u64) {
    send(json!({ "cmd": "cancel", "romId": rom_id }));
}

pub fn support(slugs: Vec<String>) {
    send(json!({ "cmd": "support", "slugs": slugs }));
}

/// Console era for the retro bar (same lists as the web version).
pub fn era(slug: &str) -> i32 {
    const E8: &[&str] = &[
        "nes", "famicom", "fds", "gb", "gbc", "sms", "gamegear", "gg", "atari2600", "atari5200", "atari7800",
        "colecovision", "intellivision", "msx", "msx2", "c64", "zxs", "amstrad-cpc", "vectrex", "sg1000", "lynx",
        "ngp", "ngpc", "wonderswan", "wonderswan-color", "pokemon-mini", "virtualboy",
    ];
    const E16: &[&str] = &[
        "snes", "sfam", "genesis", "genesis-slash-megadrive", "megadrive", "segacd", "sega32", "32x", "gba",
        "neogeoaes", "neogeomvs", "neo-geo", "neogeo", "tg16", "turbografx16--1", "pce", "pc-engine", "pcfx",
        "amiga", "cps1", "cps2", "arcade", "mame", "fbneo", "x68000",
    ];
    const E32: &[&str] = &["psx", "ps", "ps1", "n64", "64dd", "saturn", "3do", "jaguar", "pc-fx", "cdi", "philips-cd-i", "dos"];
    const E2K: &[&str] = &[
        "ps2", "ngc", "gamecube", "gc", "wii", "xbox", "dc", "dreamcast", "nds", "nintendo-ds", "psp", "ps3",
        "xbox360", "3ds", "n3ds", "nintendo-dsi", "gizmondo", "n-gage",
    ];
    let s = slug.to_lowercase();
    let s = s.as_str();
    if E8.contains(&s) {
        0
    } else if E16.contains(&s) {
        1
    } else if E32.contains(&s) {
        2
    } else if E2K.contains(&s) {
        3
    } else {
        4
    }
}

/// Banner text once the game is closed and its save went (or not) to RomM.
pub fn sync_label(sync: &Value) -> String {
    match sync["action"].as_str().unwrap_or("") {
        "uploaded" => "Partie terminée, sauvegarde envoyée".into(),
        "archived" => "Partie terminée, conflit de sauvegarde".into(),
        "failed" => "Partie terminée, sauvegarde envoyée plus tard".into(),
        _ => "Partie terminée".into(),
    }
}

/// French label of a launch state (same wording as the web version).
pub fn label(st: &Value) -> String {
    if st["status"] == "running" {
        return "Bon jeu !".into();
    }
    if st["status"] == "exited" {
        return "Partie terminée".into();
    }
    if st["status"] == "sync" {
        return "Synchronisation de la sauvegarde…".into();
    }
    let has = |k: &str| st[k].as_str().is_some_and(|v| !v.is_empty());
    match st["stage"].as_str().unwrap_or("") {
        "save" => "Récupération de la sauvegarde".into(),
        "state" => "Récupération des sauvegardes d'état".into(),
        "core" if has("core") => format!("Installation du core {}", st["core"].as_str().unwrap_or("")),
        "core" => "Vérification du core".into(),
        "firmware" if has("firmware") => format!("Firmware : {}", st["firmware"].as_str().unwrap_or("")),
        "firmware" => "Récupération du firmware".into(),
        "emulator" => "Préparation de l'émulateur".into(),
        "extract" if has("file") => "Décompression d'une mise à jour / DLC".into(),
        "extract" => "Décompression de l'archive".into(),
        _ => {
            if let (Some(n), Some(i)) = (st["fileCount"].as_u64(), st["fileIndex"].as_u64())
                && has("file")
            {
                return format!("Mise à jour / DLC {i}/{n}");
            }
            if st["progress"].is_number() {
                let recv = st["received"].as_f64().unwrap_or(0.0) / 1e6;
                let total = st["total"].as_f64().unwrap_or(0.0) / 1e6;
                if total > 0.0 {
                    return format!("Téléchargement de la ROM  {recv:.0} / {total:.0} Mo");
                }
                return "Téléchargement de la ROM".into();
            }
            "Préparation…".into()
        }
    }
}
