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
pub async fn render(app: &AppHandle, mii: Value, size: u64, yaw: f32, cam: usize, field: Option<String>, values: Vec<u8>) -> Result<Value, String> {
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
            .map(|m| mii_render::render_png(&model, m, size, yaw, cam).map(|p| b64.encode(p)))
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

/// Extension of a Mii on RomM: its 68-byte Switch record (StoreData).
const MII_EXT: &str = ".mii";

/// The Switch platform on RomM and its Mii files: (platform id, [(file, Mii)]).
async fn romm_miis(client: &crate::romm::Client) -> Result<(u64, Vec<(crate::romm::Firmware, Mii)>), String> {
    let platforms = client.platforms().await?;
    let id = platforms
        .iter()
        .find(|p| p["slug"].as_str() == Some("switch"))
        .and_then(|p| p["id"].as_u64())
        .ok_or("RomM n'a pas de plateforme Switch")?;
    let mut out = Vec::new();
    for fw in client.firmware(id).await? {
        if !fw.file_name.to_lowercase().ends_with(MII_EXT) || fw.file_size_bytes > 4096 {
            continue;
        }
        if let Ok(m) = client.firmware_content(&fw).await.and_then(|b| Mii::from_store(&b)) {
            out.push((fw, m));
        }
    }
    Ok((id, out))
}

/// A file name from a Mii's name: no character Windows refuses, never empty.
fn file_name(name: &str, taken: &[String]) -> String {
    let clean: String = name
        .chars()
        .map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c })
        .collect();
    let base = match clean.trim().trim_end_matches('.') {
        "" => "Mii".to_string(),
        t => t.to_string(),
    };
    let mut n = format!("{base}{MII_EXT}");
    let mut i = 2;
    while taken.iter().any(|t| t.eq_ignore_ascii_case(&n)) {
        n = format!("{base} ({i}){MII_EXT}");
        i += 1;
    }
    n
}

/// Sends `miis` to the Switch's Firmware / BIOS on RomM, one file per Mii
/// named after it. The copy of a Mii already there (same id, or same file
/// name) is replaced; other files stay. Returns how many were sent.
pub async fn romm_push(app: &AppHandle, miis: Value) -> Result<Value, String> {
    let miis: Vec<Mii> = serde_json::from_value(miis).map_err(|e| e.to_string())?;
    for m in &miis {
        if let Some(p) = m.problem() {
            return Err(format!("{} : {p}", m.name));
        }
    }
    let client = crate::client(app)?;
    let (platform, there) = romm_miis(&client).await?;
    let mut names: Vec<String> = Vec::new();
    let mut files = Vec::new();
    for m in &miis {
        let n = file_name(&m.name, &names);
        names.push(n.clone());
        files.push((n, m.to_store()?.to_vec()));
    }
    let all = client.firmware(platform).await?;
    let mut old: Vec<u64> = there
        .iter()
        .filter(|(_, m)| miis.iter().any(|x| x.create_id == m.create_id))
        .map(|(f, _)| f.id)
        .collect();
    old.extend(all.iter().filter(|f| names.iter().any(|n| n.eq_ignore_ascii_case(&f.file_name))).map(|f| f.id));
    old.sort_unstable();
    old.dedup();
    client.delete_firmware(&old).await?;
    let sent = files.len();
    client.upload_firmware(platform, files).await?;
    Ok(json!({ "sent": sent }))
}

/// The Miis kept on RomM (Switch, Firmware / BIOS), for the editor to add.
pub async fn romm_pull(app: &AppHandle) -> Result<Value, String> {
    let client = crate::client(app)?;
    let (_, there) = romm_miis(&client).await?;
    let mut miis: Vec<Mii> = Vec::new();
    for (_, m) in there {
        if !miis.iter().any(|x| x.create_id == m.create_id) {
            miis.push(m);
        }
    }
    Ok(json!({ "miis": miis }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names() {
        assert_eq!(file_name("Léa", &[]), "Léa.mii");
        assert_eq!(file_name("a/b:c", &[]), "a_b_c.mii");
        assert_eq!(file_name("  ", &[]), "Mii.mii");
        assert_eq!(file_name("Lea", &["lea.mii".into()]), "Lea (2).mii");
        assert_eq!(file_name("Lea", &["Lea.mii".into(), "Lea (2).mii".into()]), "Lea (3).mii");
    }
}
