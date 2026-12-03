//! Downloads started from the game page, without launching: one task per
//! game, paused, resumed or cancelled, followed by the interface through
//! `rom-download` events. A paused (or cut) download survives a restart:
//! its record in `downloads/<id>.json`, its bytes in the ROM's `.part`.

use crate::romm;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use tauri::{AppHandle, Emitter, Manager};

/// The game a launch is downloading itself (not to be downloaded twice).
pub static LAUNCH_DL: AtomicU64 = AtomicU64::new(0);

struct Job {
    name: String,
    status: &'static str,
    done: u64,
    total: u64,
    error: String,
    /// 0 go, 1 pause, 2 cancel.
    ctl: Arc<AtomicU8>,
}

static JOBS: LazyLock<Mutex<HashMap<u64, Job>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static RESTORED: AtomicBool = AtomicBool::new(false);

fn jobs() -> std::sync::MutexGuard<'static, HashMap<u64, Job>> {
    JOBS.lock().unwrap_or_else(|e| e.into_inner())
}

fn view(id: u64, j: &Job) -> Value {
    json!({ "romId": id, "name": j.name, "status": j.status, "done": j.done, "total": j.total, "error": j.error })
}

fn emit(app: &AppHandle, id: u64) {
    let v = jobs().get(&id).map(|j| view(id, j));
    if let Some(v) = v {
        let _ = app.emit("rom-download", v);
    }
}

fn records(app: &AppHandle) -> Option<PathBuf> {
    Some(app.path().app_local_data_dir().ok()?.join("downloads"))
}

fn record(app: &AppHandle, id: u64) -> Option<PathBuf> {
    Some(records(app)?.join(format!("{id}.json")))
}

fn active(status: &str) -> bool {
    matches!(status, "downloading" | "verifying" | "extracting")
}

pub fn running(id: u64) -> bool {
    jobs().get(&id).is_some_and(|j| active(j.status))
}

pub fn progress(id: u64) -> Option<(u64, u64)> {
    jobs().get(&id).map(|j| (j.done, j.total))
}

fn dir_size(p: &std::path::Path) -> u64 {
    match std::fs::metadata(p) {
        Ok(m) if m.is_dir() => std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| dir_size(&e.path())).sum(),
        Ok(m) => m.len(),
        Err(_) => 0,
    }
}

/// What a game's download left (the `.part`, or for a multi-file ROM its
/// unfinished folder), its size and the expected total.
fn part(app: &AppHandle, id: u64) -> Option<(PathBuf, u64, u64)> {
    let rom = crate::offline_rom_load(app, id)?;
    let dest = crate::rom_path(app, &rom).ok()?;
    if crate::rom_multi(&rom) && !rom.files.is_empty() && dest.is_dir() && !dest.join(crate::roms::MARKER).exists() {
        let total = rom.files.iter().map(|f| f.file_size_bytes).sum();
        return Some((dest.clone(), dir_size(&dest), total));
    }
    let file = crate::rom_download_file(&crate::rom_path(app, &rom).ok()?, &rom);
    let tmp = romm::part_path(&file);
    let done = std::fs::metadata(&tmp).map(|m| m.len()).ok()?;
    let total = std::fs::read(romm::part_meta(&file))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v["total"].as_u64())
        .unwrap_or(rom.fs_size_bytes);
    Some((tmp, done, total))
}

/// Paused downloads of an earlier run, back in the list.
fn restore(app: &AppHandle) {
    if RESTORED.swap(true, Ordering::SeqCst) {
        return;
    }
    let Some(dir) = records(app) else { return };
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(v) = std::fs::read(e.path()).map(|b| serde_json::from_slice::<Value>(&b).unwrap_or_default()) else { continue };
        let Some(id) = v["romId"].as_u64() else { continue };
        let Some((_, done, total)) = part(app, id) else {
            let _ = std::fs::remove_file(e.path());
            continue;
        };
        jobs().entry(id).or_insert(Job {
            name: v["name"].as_str().unwrap_or_default().to_string(),
            status: "paused",
            done,
            total,
            error: String::new(),
            ctl: Arc::new(AtomicU8::new(1)),
        });
    }
}

/// Every download in progress or paused.
pub fn list(app: &AppHandle) -> Vec<Value> {
    restore(app);
    let mut v: Vec<Value> = jobs().iter().map(|(id, j)| view(*id, j)).collect();
    v.sort_by_key(|j| j["romId"].as_u64());
    v
}

/// Complete copies in the ROM cache, as "platform/file name".
pub fn cached(app: &AppHandle) -> Vec<String> {
    let Ok(root) = app.path().app_local_data_dir().map(|d| d.join("roms")) else { return vec![] };
    let mut out = Vec::new();
    for p in std::fs::read_dir(&root).into_iter().flatten().flatten() {
        let plat = p.file_name().to_string_lossy().into_owned();
        for e in std::fs::read_dir(p.path()).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = e.path();
            let done = if path.is_dir() {
                path.join(crate::roms::MARKER).exists()
            } else {
                !(name.ends_with(".part") || name.ends_with(".part.json") || name.ends_with(".download.zip"))
            };
            if done {
                out.push(format!("{plat}/{name}"));
            }
        }
    }
    out
}

/// Games downloaded on this device (complete).
pub fn local(app: &AppHandle) -> Vec<u64> {
    let Some(dir) = app.path().app_local_data_dir().ok().map(|d| d.join("offline").join("roms")) else { return vec![] };
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.path().file_stem()?.to_str()?.parse::<u64>().ok())
        .filter(|id| {
            crate::offline_rom_load(app, *id)
                .and_then(|rom| crate::rom_path(app, &rom).ok().map(|d| crate::rom_cached(&d, &rom)))
                .unwrap_or(false)
        })
        .collect()
}

pub fn start(app: AppHandle, id: u64) -> Result<(), String> {
    restore(&app);
    if LAUNCH_DL.load(Ordering::SeqCst) == id {
        return Err("Ce jeu se télécharge déjà pour être lancé".into());
    }
    let ctl = Arc::new(AtomicU8::new(0));
    {
        let mut jobs = jobs();
        if jobs.get(&id).is_some_and(|j| active(j.status)) {
            return Ok(());
        }
        let (name, done, total) = jobs.get(&id).map(|j| (j.name.clone(), j.done, j.total)).unwrap_or_default();
        jobs.insert(id, Job { name, status: "downloading", done, total, error: String::new(), ctl: ctl.clone() });
    }
    emit(&app, id);
    tauri::async_runtime::spawn(async move {
        let res = run(&app, id, &ctl).await;
        finish(&app, id, res);
    });
    Ok(())
}

fn update(app: &AppHandle, id: u64, f: impl FnOnce(&mut Job)) {
    if let Some(j) = jobs().get_mut(&id) {
        f(j);
    }
    emit(app, id);
}

async fn run(app: &AppHandle, id: u64, ctl: &Arc<AtomicU8>) -> Result<(), String> {
    let client = crate::client(app)?;
    let rom = client.rom(id).await?;
    crate::offline_rom_save(app, &rom);
    let name = rom.name.clone().unwrap_or_else(|| rom.fs_name.clone());
    update(app, id, |j| {
        j.name = name.clone();
        if j.total == 0 {
            j.total = rom.fs_size_bytes;
        }
    });
    if let Some(file) = record(app, id) {
        let _ = std::fs::create_dir_all(file.parent().unwrap_or(&file));
        let _ = std::fs::write(file, json!({ "romId": id, "name": name }).to_string());
    }
    let dest = crate::rom_path(app, &rom)?;
    if crate::rom_cached(&dest, &rom) {
        return Ok(());
    }
    let a = app.clone();
    let report: crate::Report = Arc::new(move |stage: &str, done: u64, total: u64| {
        update(&a, id, |j| {
            j.status = match stage {
                "verify" => "verifying",
                "extract" => "extracting",
                _ => "downloading",
            };
            if stage != "verify" || total > 0 {
                j.done = done;
                j.total = total;
            }
        });
    });
    let c = ctl.clone();
    crate::fetch_rom(&client, &rom, &dest, report, move || match c.load(Ordering::SeqCst) {
        1 => romm::Stop::Pause,
        2 => romm::Stop::Cancel,
        _ => romm::Stop::Go,
    })
    .await
}

fn finish(app: &AppHandle, id: u64, res: Result<(), String>) {
    let forget = |app: &AppHandle| {
        jobs().remove(&id);
        if let Some(f) = record(app, id) {
            let _ = std::fs::remove_file(f);
        }
    };
    match res {
        Ok(()) => {
            update(app, id, |j| {
                j.status = "done";
                j.done = j.total;
            });
            forget(app);
            crate::shell::log(app, &format!("téléchargement rom={id}: terminé"));
        }
        Err(e) if e == romm::PAUSED => {
            if let Some((_, done, _)) = part(app, id) {
                update(app, id, |j| j.done = done);
            }
            update(app, id, |j| j.status = "paused");
        }
        Err(e) if e == romm::CANCELLED => {
            // A multi-file ROM: the files already there go too.
            if let Some((p, _, _)) = part(app, id)
                && p.is_dir()
            {
                let _ = std::fs::remove_dir_all(p);
            }
            update(app, id, |j| j.status = "cancelled");
            forget(app);
        }
        Err(e) => {
            crate::shell::log(app, &format!("téléchargement rom={id}: {e}"));
            update(app, id, |j| {
                j.status = "failed";
                j.error = e;
            });
        }
    }
}

pub fn pause(id: u64) {
    if let Some(j) = jobs().get(&id) {
        j.ctl.store(1, Ordering::SeqCst);
    }
}

/// Stops and deletes what was downloaded.
pub fn cancel(app: &AppHandle, id: u64) {
    restore(app);
    let running = {
        let jobs = jobs();
        match jobs.get(&id) {
            Some(j) if active(j.status) => {
                j.ctl.store(2, Ordering::SeqCst);
                true
            }
            _ => false,
        }
    };
    if !running {
        if let Some((tmp, _, _)) = part(app, id) {
            if tmp.is_dir() {
                let _ = std::fs::remove_dir_all(&tmp);
            } else {
                let _ = std::fs::remove_file(format!("{}.json", tmp.display()));
                let _ = std::fs::remove_file(tmp);
            }
        }
        update(app, id, |j| j.status = "cancelled");
        jobs().remove(&id);
        if let Some(f) = record(app, id) {
            let _ = std::fs::remove_file(f);
        }
    }
}

/// Deletes the game's copy on this device.
pub async fn delete_local(app: &AppHandle, id: u64) -> Result<(), String> {
    let rom = match crate::offline_rom_load(app, id) {
        Some(r) => r,
        None => crate::client(app)?.rom(id).await?,
    };
    let dest = crate::rom_path(app, &rom)?;
    let extras = dest.with_file_name(format!("{}.extras", rom.fs_name));
    let gone = |p: &std::path::Path| -> Result<(), String> {
        match if p.is_dir() { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) } {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    };
    gone(&dest)?;
    gone(&extras)?;
    crate::shell::log(app, &format!("téléchargement rom={id}: copie locale supprimée"));
    Ok(())
}
