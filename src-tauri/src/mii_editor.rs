//! The Mii editor's engine commands: the Miis of the Switch emulators set up
//! here, drawings of them, and saving. Every emulator of the console gets
//! the same Miis: a Mii is matched by its id, so the ones made in one
//! emulator alone are kept.

use crate::mii::{self, Mii};
use crate::mii_render::{self, Model};
use base64::Engine;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager};

/// Data folders of the Switch emulators set up here: (name, folder).
fn emulators(app: &AppHandle) -> Vec<(String, PathBuf)> {
    let switch: Vec<String> = crate::emulators::catalog()
        .iter()
        .filter(|e| e.platforms.iter().any(|p| p == "switch"))
        .map(|e| e.id.clone())
        .collect();
    crate::switch_key_dirs(app)
        .into_iter()
        .filter(|(id, _, _)| switch.contains(id))
        .filter_map(|(_, name, keys)| Some((name, keys.parent()?.to_path_buf())))
        .collect()
}

static MODEL: Mutex<Option<Arc<Model>>> = Mutex::new(None);

/// The firmware's Mii model, read once.
fn model(app: &AppHandle) -> Result<Arc<Model>, String> {
    if let Some(m) = MODEL.lock().expect("model").clone() {
        return Ok(m);
    }
    let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("mii-model");
    let mut last = "aucun émulateur Switch avec ses clés et son firmware".to_string();
    for (_, root) in emulators(app) {
        let keys = root.join("keys");
        let Some(registered) = crate::switch_keys::firmware_dir(&keys) else { continue };
        match crate::mii_model::load(&cache, &registered, &keys.join("prod.keys")).and_then(|(s, t)| Model::new(s, t)) {
            Ok(m) => {
                let m = Arc::new(m);
                *MODEL.lock().expect("model") = Some(m.clone());
                return Ok(m);
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// `{ emulators: [name], miis: [Mii], error }`: every Mii of every Switch
/// emulator, once each.
pub fn list(app: &AppHandle) -> Value {
    let mut names = Vec::new();
    let mut miis: Vec<Mii> = Vec::new();
    let mut error = String::new();
    for (name, root) in emulators(app) {
        match mii::load(&mii::database_path(&root)) {
            Ok(db) => {
                for m in db.miis {
                    if !miis.iter().any(|x| x.create_id == m.create_id) {
                        miis.push(m);
                    }
                }
            }
            Err(e) => error = format!("{name} : {e}"),
        }
        names.push(name);
    }
    if names.is_empty() {
        error = "Installe Eden (Switch) depuis AetherPlay, avec tes clés, pour créer des Mii.".into();
    }
    json!({ "emulators": names, "miis": miis, "error": error, "palette": mii_render::palette() })
}

pub fn new_mii(female: bool) -> Value {
    json!(Mii::new(female, "Mii"))
}

/// PNGs (base64) of `mii` drawn `size` px wide; with `field`, once per value
/// of `values`, that feature set to it (the editor's thumbnails).
pub async fn render(app: &AppHandle, mii: Value, size: u64, yaw: f32, field: Option<String>, values: Vec<u8>) -> Result<Value, String> {
    let model = model(app)?;
    let base: Mii = serde_json::from_value(mii).map_err(|e| e.to_string())?;
    let size = size.clamp(32, 512) as usize;
    tauri::async_runtime::spawn_blocking(move || {
        let variants: Vec<Mii> = match &field {
            None => vec![base],
            Some(f) => values
                .iter()
                .map(|v| {
                    let mut j = serde_json::to_value(&base).unwrap_or_default();
                    j[f.as_str()] = json!(v);
                    serde_json::from_value(j).unwrap_or_else(|_| base.clone())
                })
                .collect(),
        };
        let b64 = base64::engine::general_purpose::STANDARD;
        variants
            .iter()
            .map(|m| mii_render::render_png(&model, m, size, yaw).map(|p| b64.encode(p)))
            .collect::<Result<Vec<_>, _>>()
            .map(|v| json!(v))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Writes `miis` into every Switch emulator: a Mii already there (same id)
/// is replaced, a new one added; the ids in `deleted` are taken out. Other
/// Miis of an emulator stay. Returns the emulators written.
pub fn save(app: &AppHandle, miis: Value, deleted: Value) -> Result<Value, String> {
    let miis: Vec<Mii> = serde_json::from_value(miis).map_err(|e| e.to_string())?;
    let deleted: Vec<[u8; 16]> = serde_json::from_value(deleted).unwrap_or_default();
    for m in &miis {
        if let Some(p) = m.problem() {
            return Err(format!("{} : {p}", m.name));
        }
    }
    let mut written = Vec::new();
    for (name, root) in emulators(app) {
        let path = mii::database_path(&root);
        let mut db = mii::load(&path).map_err(|e| format!("{name} : {e}"))?;
        db.miis.retain(|m| !deleted.contains(&m.create_id));
        for m in &miis {
            match db.miis.iter_mut().find(|x| x.create_id == m.create_id) {
                Some(x) => *x = m.clone(),
                None => db.miis.push(m.clone()),
            }
        }
        // Same order as the editor's list.
        db.miis.sort_by_key(|m| miis.iter().position(|x| x.create_id == m.create_id).unwrap_or(usize::MAX));
        mii::save(&path, &db).map_err(|e| format!("{name} : {e}"))?;
        crate::shell::log(app, &format!("Mii enregistrés dans {name} ({})", db.miis.len()));
        written.push(name);
    }
    if written.is_empty() {
        return Err("aucun émulateur Switch installé".into());
    }
    Ok(json!(written))
}
