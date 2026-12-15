//! RomM access for the native interface: the current app's settings (same
//! config.json and keychain entry), a small REST client and the data shapes
//! the screens need.

use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;

/// Tauri identifier of the current app: settings and caches are shared.
pub const APP_ID: &str = "fr.jolan-nrt.aetherplay";

pub fn config_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_default().join(APP_ID)
}

fn detail_file(id: u64) -> PathBuf {
    cache_dir().join("roms").join(format!("{id}.json"))
}

pub fn cache_dir() -> PathBuf {
    dirs::data_local_dir().unwrap_or_default().join(APP_ID).join("ui-cache")
}

#[derive(Deserialize, Default)]
struct Config {
    #[serde(default)]
    server_url: String,
    #[serde(default)]
    username: String,
}

/// "AetherPlay itself in fullscreen" (same setting as v0.8.x).
pub fn app_fullscreen() -> bool {
    std::fs::read(config_dir().join("config.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v["app_fullscreen"].as_bool())
        .unwrap_or(false)
}

/// The shared config.json as is (display settings read at start).
pub fn ui_config() -> Value {
    std::fs::read(config_dir().join("config.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Saves only that key: every other setting of config.json is kept as is.
pub fn set_app_fullscreen(on: bool) {
    let path = config_dir().join("config.json");
    let Some(mut v) = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { return };
    if v.get("app_fullscreen").and_then(|x| x.as_bool()) == Some(on) {
        return;
    }
    v["app_fullscreen"] = Value::Bool(on);
    if let Ok(json) = serde_json::to_vec_pretty(&v) {
        let _ = std::fs::write(path, json);
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Platform {
    pub id: u64,
    pub slug: String,
    pub fs_slug: String,
    pub name: String,
    pub count: u64,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Game {
    pub id: u64,
    pub name: String,
    pub platform_slug: String,
    pub platform_name: String,
    pub cover: Option<String>,
    /// File name in RomM (finds a copy downloaded on this device).
    #[serde(default)]
    pub fs_name: String,
}

pub struct Detail {
    pub game: Game,
    pub cover_large: Option<String>,
    pub summary: String,
    pub extra: Extra,
}

/// Everything the game page shows beyond the basics (v0.8.21 GameDetails).
#[derive(Default, Clone)]
pub struct Extra {
    pub loaded: bool,
    pub date: String,
    pub verified: bool,
    /// (text, kind): 1 region, 2 language, 3 tag.
    pub chips: Vec<(String, i32)>,
    pub last_played: String,
    pub players: String,
    pub ages: Vec<String>,
    pub groups: Vec<(String, Vec<String>)>,
    pub shots: Vec<String>,
    /// (name, right text, details, kind).
    pub files: Vec<(String, String, String, i32)>,
    pub notes: Vec<(String, String, String, i32)>,
    pub saves: Vec<(String, String, String, i32)>,
    /// Same order as `files`: (file id, file name).
    pub file_meta: Vec<(u64, String)>,
    /// Same order as `saves`.
    pub save_meta: Vec<SaveMeta>,
    /// Folder card of the Files tab: name, "n fichiers · taille", path.
    pub folder: (String, String, String),
    pub meta: Vec<(String, String)>,
    pub status: Option<String>,
    pub rating: i64,
    pub difficulty: i64,
    pub backlogged: bool,
    pub now_playing: bool,
}

#[derive(Default, Clone)]
pub struct SaveMeta {
    pub id: u64,
    /// false: save (saves/), true: state (states/).
    pub state: bool,
    pub name: String,
    pub download: Option<String>,
    pub favorite: bool,
    pub public: bool,
}

pub fn size_text(b: u64) -> String {
    let t = if b >= 1_000_000_000 {
        format!("{:.2} Go", b as f64 / 1e9)
    } else if b >= 1_000_000 {
        format!("{:.1} Mo", b as f64 / 1e6)
    } else {
        format!("{:.0} Ko", (b as f64 / 1e3).max(1.0))
    };
    t.replace('.', ",")
}

/// Percent-encodes one URL path segment.
fn urlencoding_segment(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

const MONTHS: [&str; 12] = ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."];

fn fr_date(d: chrono::DateTime<chrono::Local>, time: bool) -> String {
    use chrono::{Datelike, Timelike};
    let mut s = format!("{:02} {} {}", d.day(), MONTHS[d.month0() as usize], d.year());
    if time {
        s.push_str(&format!(" à {:02}:{:02}", d.hour(), d.minute()));
    }
    s
}

fn iso_date(v: &Value, time: bool) -> String {
    v.as_str()
        .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok().or_else(|| chrono::DateTime::parse_from_rfc3339(&format!("{t}Z")).ok()))
        .map(|d| fr_date(d.with_timezone(&chrono::Local), time))
        .unwrap_or_default()
}

fn strs(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str()).filter(|x| !x.is_empty()).map(str::to_owned).collect()).unwrap_or_default()
}

pub struct Api {
    http: reqwest::Client,
    base: Url,
    user: String,
    pass: String,
}

#[cfg(not(target_os = "linux"))]
fn password(user: &str) -> Option<String> {
    keyring::Entry::new("aetherplay", user).ok()?.get_password().ok()
}

// Same file as the engine on Linux (SteamOS Game Mode has no keychain):
// ~/.local/share/aetherplay/credentials.json, readable by the user only.
#[cfg(target_os = "linux")]
fn password(user: &str) -> Option<String> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    let all: std::collections::HashMap<String, String> =
        serde_json::from_slice(&std::fs::read(base.join("aetherplay").join("credentials.json")).ok()?).ok()?;
    all.get(user).cloned().or_else(|| std::env::var("AETHERPLAY_PASSWORD").ok())
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

impl Api {
    /// The server and account set up in the current AetherPlay.
    pub fn from_config() -> Result<(Api, String), String> {
        let cfg: Config = std::fs::read(config_dir().join("config.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if cfg.server_url.is_empty() {
            return Err("Aucun serveur : connecte-toi d'abord dans AetherPlay (version actuelle).".into());
        }
        let pass = password(&cfg.username).ok_or("Mot de passe introuvable dans le trousseau.")?;
        let mut base = Url::parse(cfg.server_url.trim()).map_err(|e| format!("URL invalide : {e}"))?;
        if !base.path().ends_with('/') {
            base.set_path(&format!("{}/", base.path()));
        }
        let http = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(6))
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .map_err(|e| e.to_string())?;
        Ok((Api { http, base, user: cfg.username.clone(), pass }, cfg.username))
    }

    pub fn asset(&self, path: &str) -> Option<String> {
        if path.is_empty() {
            return None;
        }
        let url = if path.starts_with("http") {
            Url::parse(path).ok()?
        } else if path.starts_with('/') {
            self.base.join(path).ok()?
        } else {
            self.base.join(&format!("assets/romm/resources/{path}")).ok()?
        };
        Some(url.to_string())
    }

    async fn json(&self, path: &str, query: &[(&str, String)]) -> Result<Value, String> {
        let url = self.base.join(path).map_err(|e| e.to_string())?;
        let res = self
            .http
            .get(url)
            .query(query)
            .basic_auth(&self.user, Some(&self.pass))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !res.status().is_success() {
            return Err(format!("Erreur serveur ({}) sur {path}", res.status()));
        }
        res.json().await.map_err(|e| e.to_string())
    }

    pub async fn bytes(&self, url: &str) -> Result<Vec<u8>, String> {
        let res = self
            .http
            .get(url)
            .basic_auth(&self.user, Some(&self.pass))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !res.status().is_success() {
            return Err(format!("image ({})", res.status()));
        }
        Ok(res.bytes().await.map_err(|e| e.to_string())?.to_vec())
    }

    /// POST / DELETE without an interesting answer.
    async fn send(&self, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<(), String> {
        let url = self.base.join(path).map_err(|e| e.to_string())?;
        let mut req = self.http.request(method, url).basic_auth(&self.user, Some(&self.pass));
        if let Some(b) = body {
            req = req.json(&b);
        }
        let res = req.send().await.map_err(|e| e.to_string())?;
        if !res.status().is_success() {
            return Err(format!("Erreur serveur ({}) sur {path}", res.status()));
        }
        Ok(())
    }

    /// The user's RomM notifications (newest first).
    pub async fn notifications(&self) -> Result<Vec<Value>, String> {
        Ok(self.json("api/notifications", &[]).await?.as_array().cloned().unwrap_or_default())
    }

    pub async fn notifications_read(&self, ids: Vec<u64>) -> Result<(), String> {
        self.send(reqwest::Method::POST, "api/notifications/read", Some(serde_json::json!({ "ids": ids }))).await
    }

    pub async fn notification_dismiss(&self, id: u64) -> Result<(), String> {
        self.send(reqwest::Method::DELETE, &format!("api/notifications/{id}"), None).await
    }

    pub async fn notifications_clear(&self) -> Result<(), String> {
        self.send(reqwest::Method::DELETE, "api/notifications", None).await
    }

    pub async fn me(&self) -> Result<(String, Option<String>), String> {
        let v = self.json("api/users/me", &[]).await?;
        let avatar = v["avatar_path"]
            .as_str()
            .filter(|p| !p.is_empty())
            .and_then(|p| self.base.join(&format!("api/raw/assets/{p}")).ok())
            .map(|u| u.to_string());
        Ok((s(&v["username"]), avatar))
    }

    pub async fn platforms(&self) -> Result<Vec<Platform>, String> {
        let v = self.json("api/platforms", &[]).await?;
        let mut list: Vec<Platform> = v
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|p| Platform {
                        id: p["id"].as_u64().unwrap_or(0),
                        slug: s(&p["slug"]),
                        fs_slug: s(&p["fs_slug"]),
                        name: p["custom_name"]
                            .as_str()
                            .filter(|n| !n.is_empty())
                            .or(p["display_name"].as_str())
                            .or(p["name"].as_str())
                            .unwrap_or_default()
                            .to_string(),
                        count: p["rom_count"].as_u64().unwrap_or(0),
                    })
                    .filter(|p| p.count > 0)
                    .collect()
            })
            .unwrap_or_default();
        list.sort_by_key(|p| p.name.to_lowercase());
        Ok(list)
    }

    fn game(&self, r: &Value) -> Game {
        Game {
            id: r["id"].as_u64().unwrap_or(0),
            name: r["name"].as_str().filter(|n| !n.is_empty()).unwrap_or(r["fs_name"].as_str().unwrap_or("?")).to_string(),
            platform_slug: s(&r["platform_slug"]),
            platform_name: r["platform_display_name"].as_str().or(r["platform_name"].as_str()).unwrap_or_default().to_string(),
            cover: r["path_cover_small"].as_str().and_then(|p| self.asset(p)),
            fs_name: s(&r["fs_name"]),
        }
    }

    /// One page of games and the total.
    pub async fn roms(&self, query: &[(&str, String)]) -> Result<(Vec<Game>, u64), String> {
        let mut q: Vec<(&str, String)> = vec![
            ("with_char_index", "false".into()),
            ("with_filter_values", "false".into()),
            ("with_rom_id_index", "false".into()),
        ];
        q.extend_from_slice(query);
        let v = self.json("api/roms", &q).await?;
        let items = v["items"].as_array().or(v.as_array()).cloned().unwrap_or_default();
        let total = v["total"].as_u64().unwrap_or(items.len() as u64);
        Ok((items.iter().map(|r| self.game(r)).collect(), total))
    }

    pub async fn continue_playing(&self) -> Result<Vec<Game>, String> {
        Ok(self
            .roms(&[
                ("order_by", "last_played".into()),
                ("order_dir", "desc".into()),
                ("last_played", "true".into()),
                ("limit", "20".into()),
                ("with_total", "false".into()),
            ])
            .await?
            .0)
    }

    pub async fn recently_added(&self) -> Result<Vec<Game>, String> {
        Ok(self
            .roms(&[("order_by", "id".into()), ("order_dir", "desc".into()), ("limit", "20".into()), ("with_total", "false".into())])
            .await?
            .0)
    }

    /// A page of a console's games; `filters` (filters.rs) may sort and
    /// filter them, by name otherwise.
    pub async fn platform_page(
        &self,
        platform_id: u64,
        offset: usize,
        limit: usize,
        filters: &[(&'static str, String)],
    ) -> Result<(Vec<Game>, u64), String> {
        let mut q = vec![
            ("platform_ids", platform_id.to_string()),
            ("limit", limit.to_string()),
            ("offset", offset.to_string()),
            ("with_total", "true".into()),
        ];
        if !filters.iter().any(|(k, _)| *k == "order_by") {
            q.push(("order_by", "name".into()));
            q.push(("order_dir", "asc".into()));
        }
        q.extend_from_slice(filters);
        self.roms(&q).await
    }

    /// Values the filter lists offer for a console (genres, player counts,
    /// regions, languages…).
    pub async fn filter_values(&self, platform_id: u64) -> Result<Value, String> {
        self.json("api/roms/filter-values", &[("platform_ids", platform_id.to_string())]).await
    }

    pub async fn search(&self, term: &str) -> Result<Vec<Game>, String> {
        Ok(self
            .roms(&[
                ("search_term", term.to_string()),
                ("order_by", "name".into()),
                ("order_dir", "asc".into()),
                ("limit", "60".into()),
                ("with_total", "false".into()),
            ])
            .await?
            .0)
    }

    /// A game's page: from the server, kept on this device (shown at once
    /// next time, and when the server cannot be reached).
    pub async fn detail(&self, id: u64) -> Result<Detail, String> {
        let file = detail_file(id);
        match self.json(&format!("api/roms/{id}"), &[]).await {
            Ok(r) => {
                if let Ok(b) = serde_json::to_vec(&r) {
                    let _ = std::fs::create_dir_all(file.parent().unwrap_or(&file));
                    let _ = std::fs::write(&file, b);
                }
                Ok(self.parse_detail(&r))
            }
            Err(e) => self.detail_cached(id).ok_or(e),
        }
    }

    /// The copy kept on this device, if any.
    pub fn detail_cached(&self, id: u64) -> Option<Detail> {
        let r: Value = serde_json::from_slice(&std::fs::read(detail_file(id)).ok()?).ok()?;
        Some(self.parse_detail(&r))
    }

    fn parse_detail(&self, r: &Value) -> Detail {
        Detail {
            game: self.game(r),
            cover_large: r["path_cover_large"].as_str().and_then(|p| self.asset(p)),
            summary: s(&r["summary"]),
            extra: self.extra(r),
        }
    }

    fn extra(&self, r: &Value) -> Extra {
        let m = &r["metadatum"];
        let ru = &r["rom_user"];
        let mut e = Extra { loaded: true, verified: r["is_identified"].as_bool().unwrap_or(false), ..Default::default() };
        if let Some(ts) = m["first_release_date"].as_i64().filter(|t| *t > 0) {
            let secs = if ts > 100_000_000_000 { ts / 1000 } else { ts };
            if let Some(d) = chrono::DateTime::from_timestamp(secs, 0) {
                e.date = fr_date(d.with_timezone(&chrono::Local), false);
            }
        }
        for (k, list) in [(1, "regions"), (2, "languages"), (3, "tags")] {
            for t in strs(&r[list]) {
                e.chips.push((t, k));
            }
        }
        if let Some(rev) = r["revision"].as_str().filter(|x| !x.is_empty()) {
            e.chips.push((format!("Rév. {rev}"), 0));
        }
        e.chips.truncate(9);
        e.last_played = iso_date(&ru["last_played"], true);
        e.players = match m["player_count"].as_str().unwrap_or("").trim() {
            "" | "0" => String::new(),
            "1" => "Solo".into(),
            p => format!("{p} joueurs"),
        };
        e.ages = strs(&m["age_ratings"]);
        e.ages.truncate(6);
        for (title, key) in [("GENRES", "genres"), ("DÉVELOPPEURS", "developers"), ("ÉDITEURS", "publishers"), ("FRANCHISES", "franchises"), ("COLLECTIONS", "collections"), ("MODES DE JEU", "game_modes")] {
            let mut v = strs(&m[key]);
            if key == "developers" && v.is_empty() {
                v = strs(&m["companies"]);
            }
            v.truncate(4);
            if !v.is_empty() {
                e.groups.push((title.into(), v));
            }
        }
        e.shots = strs(&r["merged_screenshots"]).iter().filter_map(|p| self.asset(p)).collect();
        e.shots.truncate(24);
        for f in r["files"].as_array().into_iter().flatten() {
            let mut sub = vec![s(&f["full_path"])];
            let hashes: Vec<String> = [("SHA-1", "sha1_hash"), ("MD5", "md5_hash"), ("CRC", "crc_hash"), ("RA", "ra_hash")]
                .iter()
                .filter_map(|(n, k)| f[*k].as_str().filter(|h| !h.is_empty()).map(|h| format!("{n} {h}")))
                .collect();
            if !hashes.is_empty() {
                sub.push(hashes.join("   ·   "));
            }
            e.files.push((s(&f["file_name"]), size_text(f["file_size_bytes"].as_u64().unwrap_or(0)), sub.join("\n"), 0));
            e.file_meta.push((f["id"].as_u64().unwrap_or(0), s(&f["file_name"])));
        }
        let total: u64 = r["files"].as_array().into_iter().flatten().filter_map(|f| f["file_size_bytes"].as_u64()).sum();
        let n = e.files.len();
        e.folder = (
            s(&r["fs_name"]),
            format!("{n} fichier{} · {}", if n > 1 { "s" } else { "" }, size_text(total.max(r["fs_size_bytes"].as_u64().unwrap_or(0)))),
            s(&r["full_path"]),
        );
        for n in r["all_user_notes"].as_array().into_iter().flatten() {
            let title = s(&n["title"]);
            let by = format!("{}{}", s(&n["username"]), if n["is_public"].as_bool() == Some(true) { " · publique" } else { "" });
            e.notes.push((if title.is_empty() { "Note".into() } else { title }, by, s(&n["content"]), 0));
        }
        for (kind, key) in [(0, "user_saves"), (1, "user_states")] {
            for sv in r[key].as_array().into_iter().flatten() {
                let mut right = Vec::new();
                if let Some(em) = sv["emulator"].as_str().filter(|x| !x.is_empty()) {
                    right.push(em.to_string());
                }
                let d = iso_date(&sv["updated_at"], true);
                if !d.is_empty() {
                    right.push(d);
                }
                right.push(size_text(sv["file_size_bytes"].as_u64().unwrap_or(0)));
                let favorite = sv["is_favorite"].as_bool().unwrap_or(false);
                let public = sv["is_public"].as_bool().unwrap_or(false);
                let mut sub = Vec::new();
                if let Some(slot) = sv["slot"].as_str().filter(|x| !x.is_empty()) {
                    sub.push(format!("Emplacement {slot}"));
                }
                if let Some(c) = sv["core"].as_str().filter(|x| !x.is_empty()) {
                    sub.push(format!("Cœur {c}"));
                }
                let labels = strs(&sv["labels"]);
                if !labels.is_empty() {
                    sub.push(format!("Étiquettes : {}", labels.join(", ")));
                }
                if favorite {
                    sub.push("★ Favori".into());
                }
                sub.push(if public { "Publique".into() } else { "Privée".into() });
                let synced = sv["device_syncs"].as_array().map(|a| a.len()).unwrap_or(0);
                if synced > 0 {
                    sub.push(format!("Synchronisée sur {synced} appareil{}", if synced > 1 { "s" } else { "" }));
                }
                let created = iso_date(&sv["created_at"], true);
                if !created.is_empty() {
                    sub.push(format!("Créée le {created}"));
                }
                e.saves.push((s(&sv["file_name"]), right.join("  ·  "), sub.join("   ·   "), if kind == 1 { 1 } else { 2 }));
                e.save_meta.push(SaveMeta {
                    id: sv["id"].as_u64().unwrap_or(0),
                    state: kind == 1,
                    name: s(&sv["file_name"]),
                    download: sv["download_path"].as_str().and_then(|p| self.asset(p)),
                    favorite,
                    public,
                });
            }
        }
        let mut meta = |k: &str, v: String| {
            if !v.trim().is_empty() {
                e.meta.push((k.into(), v));
            }
        };
        meta("FICHIER", s(&r["fs_name"]));
        meta("CHEMIN", s(&r["full_path"]));
        meta("TAILLE", r["fs_size_bytes"].as_u64().filter(|b| *b > 0).map(size_text).unwrap_or_default());
        meta("NOMS ALTERNATIFS", strs(&r["alternative_names"]).join(", "));
        meta("ENTREPRISES", strs(&m["companies"]).join(", "));
        meta("NOTE MOYENNE", m["average_rating"].as_f64().filter(|x| *x > 0.0).map(|x| format!("{x:.1}").replace('.', ",")).unwrap_or_default());
        for (n, k) in [("IGDB", "igdb_id"), ("SCREENSCRAPER", "ss_id"), ("MOBYGAMES", "moby_id"), ("RETROACHIEVEMENTS", "ra_id"), ("LAUNCHBOX", "launchbox_id"), ("HOWLONGTOBEAT", "hltb_id"), ("STEAMGRIDDB", "sgdb_id"), ("HASHEOUS", "hasheous_id")] {
            meta(&format!("ID {n}"), r[k].as_u64().map(|x| x.to_string()).unwrap_or_default());
        }
        for (n, k) in [("CRC", "crc_hash"), ("MD5", "md5_hash"), ("SHA-1", "sha1_hash"), ("HASH RA", "ra_hash")] {
            meta(n, s(&r[k]));
        }
        meta("AJOUTÉ LE", iso_date(&r["created_at"], true));
        meta("MIS À JOUR LE", iso_date(&r["updated_at"], true));
        e.status = ru["status"].as_str().map(str::to_owned);
        e.rating = ru["rating"].as_i64().unwrap_or(0);
        e.difficulty = ru["difficulty"].as_i64().unwrap_or(0);
        e.backlogged = ru["backlogged"].as_bool().unwrap_or(false);
        e.now_playing = ru["now_playing"].as_bool().unwrap_or(false);
        e
    }

    /// Downloads `url` into Downloads\AetherPlay\`name`, chunk by chunk.
    pub async fn download_to(&self, url: &str, name: &str) -> Result<PathBuf, String> {
        let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).map_err(|e| e.to_string())?;
        let dir = PathBuf::from(home).join("Downloads").join("AetherPlay");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let safe: String = name.chars().map(|c| if r#"<>:"/\|?*"#.contains(c) { '_' } else { c }).collect();
        let path = dir.join(if safe.is_empty() { "fichier".into() } else { safe });
        let mut res = self.http.get(url).basic_auth(&self.user, Some(&self.pass)).send().await.map_err(|e| e.to_string())?;
        if !res.status().is_success() {
            return Err(format!("Erreur serveur ({})", res.status()));
        }
        let part = path.with_extension("part");
        let mut f = std::fs::File::create(&part).map_err(|e| e.to_string())?;
        while let Some(chunk) = res.chunk().await.map_err(|e| e.to_string())? {
            std::io::Write::write_all(&mut f, &chunk).map_err(|e| e.to_string())?;
        }
        drop(f);
        std::fs::rename(&part, &path).map_err(|e| e.to_string())?;
        Ok(path)
    }

    /// URL of one file of a game (RomM content endpoint).
    pub fn file_url(&self, rom_id: u64, file_id: u64, name: &str) -> Option<String> {
        let mut u = self.base.join(&format!("api/roms/{rom_id}/content/")).ok()?.join(&urlencoding_segment(name)).ok()?;
        u.query_pairs_mut().append_pair("file_ids", &file_id.to_string());
        Some(u.to_string())
    }

    pub async fn delete_file(&self, rom_id: u64, file_id: u64) -> Result<(), String> {
        self.send(reqwest::Method::DELETE, &format!("api/roms/{rom_id}/files/{file_id}"), None).await
    }

    pub async fn delete_save(&self, m: &SaveMeta) -> Result<(), String> {
        let (path, key) = if m.state { ("api/states/delete", "states") } else { ("api/saves/delete", "saves") };
        self.send(reqwest::Method::POST, path, Some(serde_json::json!({ key: [m.id] }))).await
    }

    pub async fn save_flag(&self, m: &SaveMeta, favorite: Option<bool>, public: Option<bool>) -> Result<(), String> {
        let kind = if m.state { "states" } else { "saves" };
        if let Some(f) = favorite {
            self.send(reqwest::Method::PUT, &format!("api/{kind}/{}/favorite", m.id), Some(serde_json::json!({ "is_favorite": f }))).await?;
        }
        if let Some(p) = public {
            self.send(reqwest::Method::PUT, &format!("api/{kind}/{}/visibility", m.id), Some(serde_json::json!({ "is_public": p }))).await?;
        }
        Ok(())
    }

    /// Per-user status / rating / difficulty / flags (PUT /api/roms/{id}/props).
    pub async fn rom_props(&self, id: u64, data: Value) -> Result<(), String> {
        // Older servers read {"data": {...}}, newer ones the fields directly.
        let mut body = data.clone();
        body["data"] = data;
        self.send(reqwest::Method::PUT, &format!("api/roms/{id}/props"), Some(body)).await
    }
}
