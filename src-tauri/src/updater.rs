//! Updates from the GitHub releases. Shortly after start, then every 6 hours,
//! AetherPlay checks `latest.json`; a newer, correctly signed version is
//! offered in a pop-up of the interface (bridge.js): nothing is downloaded or
//! installed until the user says so, and never during a game.

use crate::{gamepad, shell};
use serde_json::json;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::{Update, UpdaterExt};

/// The update found by the last check, waiting for the user's answer.
static AVAILABLE: Mutex<Option<Update>> = Mutex::new(None);
/// "Plus tard": not offered again until the next check.
static POSTPONED: Mutex<bool> = Mutex::new(false);

pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(20)).await;
        loop {
            if let Err(e) = check(&app).await {
                shell::log(&app, &format!("mise à jour : {e}"));
            }
            tokio::time::sleep(Duration::from_secs(6 * 3600)).await;
        }
    });
}

async fn check(app: &AppHandle) -> Result<(), String> {
    let updater = app.updater().map_err(|e| e.to_string())?;
    let Some(update) = updater.check().await.map_err(|e| e.to_string())? else {
        return Ok(());
    };
    shell::log(app, &format!("mise à jour : {} disponible", update.version));
    *AVAILABLE.lock().expect("update lock") = Some(update);
    *POSTPONED.lock().expect("update lock") = false;
    // Offered once the current game is over.
    while gamepad::is_running() {
        tokio::time::sleep(Duration::from_secs(30)).await;
    }
    if let Some(offer) = status() {
        let _ = app.emit("aep-update", offer);
    }
    Ok(())
}

/// The update to offer now, if any (the page asks again after a reload).
pub fn status() -> Option<serde_json::Value> {
    if *POSTPONED.lock().expect("update lock") || gamepad::is_running() {
        return None;
    }
    let available = AVAILABLE.lock().expect("update lock");
    let update = available.as_ref()?;
    Some(json!({ "version": update.version, "current": update.current_version, "notes": update.body }))
}

/// "Rechercher une mise à jour" (native settings): checks now, even after
/// "Plus tard".
pub async fn check_now(app: &AppHandle) -> Result<Option<serde_json::Value>, String> {
    *POSTPONED.lock().expect("update lock") = false;
    check(app).await?;
    Ok(status())
}

pub fn postpone() {
    *POSTPONED.lock().expect("update lock") = true;
}

/// Downloaded update, waiting for `apply` (v1 interface).
static DOWNLOADED: Mutex<Option<(Update, Vec<u8>)>> = Mutex::new(None);
/// The update is being installed: the engine stays up when the interface
/// leaves, and goes itself once done.
static APPLYING: AtomicBool = AtomicBool::new(false);

pub fn applying() -> bool {
    APPLYING.load(Ordering::SeqCst)
}

async fn fetch(app: &AppHandle) -> Result<(Update, Vec<u8>), String> {
    let update = AVAILABLE.lock().expect("update lock").clone().ok_or("Aucune mise à jour à installer")?;
    shell::log(app, &format!("mise à jour : téléchargement de {}", update.version));
    let mut done = 0u64;
    let progress_app = app.clone();
    let bytes = update
        .download(
            move |chunk, total| {
                done += chunk as u64;
                let _ = progress_app.emit("aep-update-progress", json!({ "done": done, "total": total }));
            },
            || {},
        )
        .await
        .map_err(|e| e.to_string())?;
    Ok((update, bytes))
}

/// v1 interface, step 1: downloads the offered update ("aep-update-progress"
/// events) and keeps it. The interface then asks `apply` and closes.
pub async fn download(app: &AppHandle) -> Result<serde_json::Value, String> {
    let (update, bytes) = fetch(app).await?;
    let version = update.version.clone();
    *DOWNLOADED.lock().expect("update lock") = Some((update, bytes));
    Ok(json!({ "version": version }))
}

/// v1 interface, step 2: answers at once, then installs once the interface
/// has closed (its files are replaced too) and opens AetherPlay again. The
/// interface only closes on this answer, so it never sees the engine go
/// away (no "moteur arrêté", no second engine started behind the installer).
pub fn apply(app: &AppHandle) -> Result<(), String> {
    let (update, bytes) = DOWNLOADED.lock().expect("update lock").take().ok_or("Aucune mise à jour téléchargée")?;
    APPLYING.store(true, Ordering::SeqCst);
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1500));
        shell::log(&app, &format!("mise à jour : installation de {}", update.version));
        // Windows: the installer closes this engine and starts it again with
        // the same arguments (`--engine`); the mark makes that engine open the
        // interface (`reopen_after_update`).
        let mark = relaunch_mark(&app);
        if let Some(m) = &mark {
            let _ = std::fs::write(m, "");
        }
        if let Err(e) = update.install(bytes) {
            shell::log(&app, &format!("mise à jour : échec de l'installation ({e})"));
            if let Some(m) = &mark {
                let _ = std::fs::remove_file(m);
            }
        }
        // Installed (Linux, Mac) or failed: AetherPlay again, with its interface.
        reopen(&app);
    });
    Ok(())
}

/// Windows only: the file telling the engine restarted by the installer to
/// open the interface.
fn relaunch_mark(app: &AppHandle) -> Option<std::path::PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    tauri::Manager::path(app).app_local_data_dir().ok().map(|d| d.join("update-relaunch"))
}

/// Engine started by the Windows installer after an update: opens the
/// interface (only right after an update, the mark is at most 15 min old).
pub fn reopen_after_update(app: &AppHandle) {
    let Some(mark) = relaunch_mark(app) else { return };
    let Ok(age) = std::fs::metadata(&mark).and_then(|m| m.modified()).map(|t| t.elapsed().unwrap_or_default()) else {
        return;
    };
    let _ = std::fs::remove_file(&mark);
    if age < Duration::from_secs(15 * 60) {
        shell::log(app, "mise à jour : installée, ouverture de l'interface");
        crate::spawn_ui();
    }
}

/// Starts AetherPlay again as `aetherplay` alone (which opens the v1
/// interface), not as a lone engine, and quits.
fn reopen(app: &AppHandle) -> ! {
    // Mac: through LaunchServices, in front (tauri's restart opens it in the
    // background).
    #[cfg(target_os = "macos")]
    if let Ok(me) = std::env::current_exe()
        && let Some(bundle) = me.ancestors().find(|p| p.extension().is_some_and(|e| e == "app"))
        && std::process::Command::new("/usr/bin/open").arg("-n").arg(bundle).status().is_ok_and(|s| s.success())
    {
        std::process::exit(0);
    }
    let mut env = tauri::Manager::env(app);
    env.args_os.retain(|a| a != "--engine");
    tauri::process::restart(&env);
}

/// Classic interface: downloads and installs the offered update, then
/// restarts AetherPlay.
pub async fn install(app: &AppHandle) -> Result<(), String> {
    let (update, bytes) = fetch(app).await?;
    shell::log(app, &format!("mise à jour : installation de {}", update.version));
    update.install(bytes).map_err(|e| e.to_string())?;
    // Windows: the installer closes and relaunches AetherPlay itself.
    if crate::engine::wanted() {
        reopen(app);
    }
    app.restart();
}
