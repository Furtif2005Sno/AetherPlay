//! Minimal RomM REST client (HTTP Basic auth).

use futures_util::StreamExt;
use reqwest::{RequestBuilder, Url};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::path::Path;
use tokio::io::AsyncWriteExt;

#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    base: Url,
    user: String,
    pass: String,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Rom {
    pub id: u64,
    pub platform_id: u64,
    pub platform_slug: String,
    #[serde(default)]
    pub name: Option<String>,
    pub fs_name: String,
    #[serde(default)]
    pub fs_size_bytes: u64,
    #[serde(default)]
    pub path_cover_small: Option<String>,
    #[serde(default)]
    pub path_cover_large: Option<String>,
    /// RomM 5 names it `has_multiple_files`; older versions `multi`.
    #[serde(default, alias = "has_multiple_files")]
    pub multi: bool,
    /// Other ROMs RomM groups with this one (same game: other versions,
    /// and for Switch dumps often the update and DLC files).
    #[serde(default)]
    pub sibling_roms: Vec<Sibling>,
    /// Checked after a resumed download (single-file ROMs).
    #[serde(default)]
    pub sha1_hash: Option<String>,
    /// Folder of a multi-file ROM in the library ("roms/switch/Game").
    #[serde(default)]
    pub full_path: String,
    /// Files of a multi-file ROM, downloaded one by one (resumable, unlike
    /// the zip RomM builds on the fly, which differs between requests).
    #[serde(default)]
    pub files: Vec<RomFile>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct RomFile {
    pub id: u64,
    pub file_name: String,
    #[serde(default)]
    pub full_path: String,
    #[serde(default)]
    pub file_size_bytes: u64,
    #[serde(default)]
    pub sha1_hash: Option<String>,
}

impl Rom {
    /// Where a file goes inside the game's folder (its path under the
    /// ROM's folder; never outside it).
    pub fn file_rel(&self, f: &RomFile) -> std::path::PathBuf {
        let prefix = format!("{}/", self.full_path.trim_end_matches('/'));
        let rel = f.full_path.strip_prefix(&prefix).unwrap_or(&f.file_name);
        rel.split('/')
            .filter(|c| !c.is_empty() && *c != "." && *c != "..")
            .collect()
    }
}

#[derive(Deserialize, Clone)]
pub struct Firmware {
    pub id: u64,
    pub file_name: String,
    #[serde(default)]
    pub file_size_bytes: u64,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Sibling {
    pub id: u64,
}

#[derive(Deserialize, Clone)]
pub struct Save {
    pub id: u64,
    pub file_name: String,
    #[serde(default)]
    pub emulator: Option<String>,
    #[serde(default)]
    pub slot: Option<String>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum SaveList {
    Page { items: Vec<Save> },
    List(Vec<Save>),
}

pub struct SaveUpload<'a> {
    pub rom_id: u64,
    pub emulator: &'a str,
    pub core: Option<&'a str>,
    pub slot: &'a str,
    pub file_name: &'a str,
}

/// What a running download should do next.
#[derive(Clone, Copy, PartialEq)]
pub enum Stop {
    Go,
    Pause,
    Cancel,
}

/// No data for this long: the connection is taken as lost.
const STALL: std::time::Duration = std::time::Duration::from_secs(60);

pub const PAUSED: &str = "Téléchargement en pause";
pub const CANCELLED: &str = "Téléchargement annulé";

/// Runs `fut`, giving up when `stop()` asks to (pause / cancel, checked every
/// 200 ms, so a silent server does not block them) or after `limit`.
enum Wait<T> {
    Done(T),
    Stopped(Stop),
    TimedOut,
}

async fn wait_or_stop<T>(fut: impl std::future::Future<Output = T>, stop: &impl Fn() -> Stop, limit: std::time::Duration) -> Wait<T> {
    tokio::pin!(fut);
    let start = std::time::Instant::now();
    loop {
        match stop() {
            Stop::Go => {}
            s => return Wait::Stopped(s),
        }
        if start.elapsed() >= limit {
            return Wait::TimedOut;
        }
        if let Ok(v) = tokio::time::timeout(std::time::Duration::from_millis(200), &mut fut).await {
            return Wait::Done(v);
        }
    }
}

/// Unfinished download of `dest`: `name.ext.part`, and its `.part.json`.
pub fn part_path(dest: &Path) -> std::path::PathBuf {
    let mut s = dest.as_os_str().to_owned();
    s.push(".part");
    s.into()
}

pub fn part_meta(dest: &Path) -> std::path::PathBuf {
    let mut s = dest.as_os_str().to_owned();
    s.push(".part.json");
    s.into()
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl Client {
    pub fn new(base: &str, user: &str, pass: &str) -> Result<Self, String> {
        let mut base = Url::parse(base.trim()).map_err(|e| format!("URL invalide : {e}"))?;
        if !base.path().ends_with('/') {
            base.set_path(&format!("{}/", base.path()));
        }
        // Offline (train, plane): fail fast instead of waiting on a server
        // that cannot be reached; downloads themselves have no time limit.
        let http = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(6))
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self { http, base, user: user.into(), pass: pass.into() })
    }

    /// Builds `base/<segments...>` with each segment percent-encoded.
    fn url(&self, segments: &[&str]) -> Url {
        let mut url = self.base.clone();
        url.path_segments_mut().expect("http url").pop_if_empty().extend(segments);
        url
    }

    fn get(&self, url: Url) -> RequestBuilder {
        self.http.get(url).basic_auth(&self.user, Some(&self.pass))
    }

    async fn send(&self, req: RequestBuilder) -> Result<reqwest::Response, String> {
        let res = req.send().await.map_err(err)?;
        match res.status() {
            s if s.is_success() => Ok(res),
            reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN => {
                Err("Identifiants refusés par le serveur".into())
            }
            s => Err(format!("Erreur serveur ({s}) sur {}", res.url().path())),
        }
    }

    async fn json<T: DeserializeOwned>(&self, url: Url) -> Result<T, String> {
        self.send(self.get(url)).await?.json().await.map_err(err)
    }

    fn json_request(&self, method: reqwest::Method, segments: &[&str]) -> RequestBuilder {
        self.http.request(method, self.url(segments)).basic_auth(&self.user, Some(&self.pass))
    }

    /// Registers this computer as a RomM device (once; RomM returns the
    /// existing one if asked again); its id is used for "now playing".
    pub async fn register_device(&self, name: &str, hostname: &str, os: &str) -> Result<String, String> {
        let body = serde_json::json!({
            "name": name,
            "platform": os,
            "client": "AetherPlay",
            "client_version": env!("CARGO_PKG_VERSION"),
            "hostname": hostname,
            "allow_existing": true,
        });
        let res: serde_json::Value = self
            .send(self.json_request(reqwest::Method::POST, &["api", "devices"]).json(&body))
            .await?
            .json()
            .await
            .map_err(err)?;
        res["device_id"].as_str().map(str::to_owned).ok_or_else(|| "RomM n'a pas renvoyé d'appareil".into())
    }

    /// RomM's "now playing": this device plays `rom_id` (repeated during the game).
    pub async fn heartbeat(&self, rom_id: u64, device_id: &str) -> Result<(), String> {
        let body = serde_json::json!({ "rom_id": rom_id, "device_id": device_id });
        self.send(self.json_request(reqwest::Method::POST, &["api", "activity", "heartbeat"]).json(&body))
            .await
            .map(|_| ())
    }

    /// The game is over for this device.
    pub async fn clear_activity(&self, device_id: &str) -> Result<(), String> {
        let req = self.json_request(reqwest::Method::DELETE, &["api", "activity", "heartbeat"]).query(&[("device_id", device_id)]);
        self.send(req).await.map(|_| ())
    }

    /// The server's users (may be refused to non-admins).
    pub async fn users(&self) -> Result<Vec<serde_json::Value>, String> {
        self.json(self.url(&["api", "users"])).await
    }

    /// RomM's "now playing" of every user.
    pub async fn activity(&self) -> Result<Vec<serde_json::Value>, String> {
        self.json(self.url(&["api", "activity"])).await
    }

    /// Public notes on a game (any user's).
    pub async fn public_notes(&self, rom_id: u64) -> Result<Vec<serde_json::Value>, String> {
        let mut url = self.url(&["api", "roms", &rom_id.to_string(), "notes"]);
        url.query_pairs_mut().append_pair("public_only", "true");
        self.json(url).await
    }

    pub async fn create_note(&self, rom_id: u64, body: &serde_json::Value) -> Result<serde_json::Value, String> {
        let req = self.json_request(reqwest::Method::POST, &["api", "roms", &rom_id.to_string(), "notes"]).json(body);
        self.send(req).await?.json().await.map_err(err)
    }

    pub async fn delete_note(&self, rom_id: u64, note_id: u64) -> Result<(), String> {
        let req =
            self.json_request(reqwest::Method::DELETE, &["api", "roms", &rom_id.to_string(), "notes", &note_id.to_string()]);
        self.send(req).await.map(|_| ())
    }

    /// The logged-in user (id, ui_settings…).
    pub async fn me(&self) -> Result<serde_json::Value, String> {
        self.json(self.url(&["api", "users", "me"])).await
    }

    /// Replaces the user's ui_settings (callers merge with the current ones).
    pub async fn set_ui_settings(&self, user_id: u64, settings: &serde_json::Value) -> Result<(), String> {
        let form = [("ui_settings", settings.to_string())];
        self.send(self.json_request(reqwest::Method::PUT, &["api", "users", &user_id.to_string()]).form(&form))
            .await
            .map(|_| ())
    }

    /// A read-only access for an Android controller, and a short code the
    /// phone exchanges for it (the user's password never reaches the phone).
    pub async fn phone_pairing_code(&self, name: &str) -> Result<(String, u64), String> {
        let body = serde_json::json!({
            "name": name,
            // roms.user.read: RomM's "now playing" (GET /api/activity).
            "scopes": ["me.read", "roms.read", "roms.user.read", "platforms.read", "devices.read"],
        });
        let token: serde_json::Value = self
            .send(self.json_request(reqwest::Method::POST, &["api", "client-tokens"]).json(&body))
            .await?
            .json()
            .await
            .map_err(err)?;
        let id = token["id"].as_u64().ok_or("RomM n'a pas créé l'accès")?;
        let pair: serde_json::Value = self
            .send(self.json_request(reqwest::Method::POST, &["api", "client-tokens", &id.to_string(), "pair"]))
            .await?
            .json()
            .await
            .map_err(err)?;
        let code = pair["code"].as_str().ok_or("RomM n'a pas donné de code")?.to_string();
        Ok((code, pair["expires_in"].as_u64().unwrap_or(0)))
    }

    /// Small cover image bytes (shown on the Android controller), if RomM has one.
    pub async fn cover(&self, rom: &Rom) -> Option<Vec<u8>> {
        let path = rom.path_cover_small.as_deref().filter(|p| !p.is_empty())?;
        let url = if path.starts_with('/') {
            self.base.join(path).ok()?
        } else {
            self.base.join(&format!("assets/romm/resources/{path}")).ok()?
        };
        let res = self.send(self.get(url)).await.ok()?;
        res.bytes().await.ok().map(|b| b.to_vec()).filter(|b| b.len() < 2 << 20)
    }

    pub async fn rom(&self, id: u64) -> Result<Rom, String> {
        self.json(self.url(&["api", "roms", &id.to_string()])).await
    }

    /// Firmware files RomM holds for a platform (BIOS, PS3 PUP, Switch keys…).
    pub async fn firmware(&self, platform_id: u64) -> Result<Vec<Firmware>, String> {
        let mut url = self.url(&["api", "firmware"]);
        url.query_pairs_mut().append_pair("platform_id", &platform_id.to_string());
        self.json(url).await
    }

    /// Every platform of the server, as RomM gives them (id, slug, name…).
    pub async fn platforms(&self) -> Result<Vec<serde_json::Value>, String> {
        self.json(self.url(&["api", "platforms"])).await
    }

    /// A small firmware file, whole in memory.
    pub async fn firmware_content(&self, fw: &Firmware) -> Result<Vec<u8>, String> {
        let url = self.url(&["api", "firmware", &fw.id.to_string(), "content", &fw.file_name]);
        Ok(self.send(self.get(url)).await?.bytes().await.map_err(err)?.to_vec())
    }

    /// Adds files to a platform's Firmware / BIOS.
    pub async fn upload_firmware(&self, platform_id: u64, files: Vec<(String, Vec<u8>)>) -> Result<(), String> {
        let mut url = self.url(&["api", "firmware"]);
        url.query_pairs_mut().append_pair("platform_id", &platform_id.to_string());
        let mut form = reqwest::multipart::Form::new();
        for (name, data) in files {
            form = form.part("files", reqwest::multipart::Part::bytes(data).file_name(name));
        }
        let req = self.http.post(url).basic_auth(&self.user, Some(&self.pass)).multipart(form);
        self.send(req).await.map(|_| ())
    }

    /// Removes firmware files, from RomM's list and from its disk.
    pub async fn delete_firmware(&self, ids: &[u64]) -> Result<(), String> {
        if ids.is_empty() {
            return Ok(());
        }
        let req = self
            .json_request(reqwest::Method::POST, &["api", "firmware", "delete"])
            .json(&serde_json::json!({ "firmware": ids, "delete_from_fs": ids }));
        self.send(req).await.map(|_| ())
    }

    /// Streams a firmware file to `dest`.
    pub async fn download_firmware(
        &self,
        fw: &Firmware,
        dest: &Path,
        progress: impl FnMut(u64, u64),
        cancelled: impl Fn() -> bool,
    ) -> Result<(), String> {
        let url = self.url(&["api", "firmware", &fw.id.to_string(), "content", &fw.file_name]);
        self.stream_to(url, fw.file_size_bytes, dest, progress, cancelled).await
    }

    /// Streams the ROM file to `dest`, calling `progress(done, total)` along the way.
    pub async fn download(
        &self,
        rom: &Rom,
        dest: &Path,
        progress: impl FnMut(u64, u64),
        cancelled: impl Fn() -> bool,
    ) -> Result<(), String> {
        let url = self.url(&["api", "roms", &rom.id.to_string(), "content", &rom.fs_name]);
        self.stream_to(url, rom.fs_size_bytes, dest, progress, cancelled).await
    }

    async fn stream_to(
        &self,
        url: Url,
        size_hint: u64,
        dest: &Path,
        progress: impl FnMut(u64, u64),
        cancelled: impl Fn() -> bool,
    ) -> Result<(), String> {
        let stop = || if cancelled() { Stop::Cancel } else { Stop::Go };
        self.stream_resumable(url, size_hint, dest, progress, |_| {}, stop).await.map(|_| ())
    }

    /// Streams the ROM file to `dest` like `download`, resuming a `.part`
    /// left by a pause or a lost connection. Returns whether it resumed.
    pub async fn download_resumable(
        &self,
        rom: &Rom,
        dest: &Path,
        progress: impl FnMut(u64, u64),
        verifying: impl FnMut(bool),
        stop: impl Fn() -> Stop,
    ) -> Result<bool, String> {
        let url = self.url(&["api", "roms", &rom.id.to_string(), "content", &rom.fs_name]);
        self.stream_resumable(url, rom.fs_size_bytes, dest, progress, verifying, stop).await
    }

    /// One file of a multi-file ROM, like `download_resumable`.
    pub async fn download_file_resumable(
        &self,
        rom: &Rom,
        file: &RomFile,
        dest: &Path,
        progress: impl FnMut(u64, u64),
        verifying: impl FnMut(bool),
        stop: impl Fn() -> Stop,
    ) -> Result<bool, String> {
        let mut url = self.url(&["api", "roms", &rom.id.to_string(), "content", &file.file_name]);
        url.query_pairs_mut().append_pair("file_ids", &file.id.to_string());
        self.stream_resumable(url, file.file_size_bytes, dest, progress, verifying, stop).await
    }

    /// Resume: the last `OVERLAP` bytes already on disk are fetched again and
    /// compared (integrity check: same file on the server, nothing corrupted
    /// at the cut); any difference restarts from zero. Pausing or a network
    /// error keeps the `.part` (and its `.part.json`); cancelling deletes it.
    async fn stream_resumable(
        &self,
        url: Url,
        size_hint: u64,
        dest: &Path,
        mut progress: impl FnMut(u64, u64),
        mut verifying: impl FnMut(bool),
        stop: impl Fn() -> Stop,
    ) -> Result<bool, String> {
        use tokio::io::{AsyncReadExt, AsyncSeekExt};
        const OVERLAP: u64 = 256 * 1024;
        if let Some(dir) = dest.parent() {
            tokio::fs::create_dir_all(dir).await.map_err(err)?;
        }
        let (tmp, meta) = (part_path(dest), part_meta(dest));
        let have = match tokio::fs::read(&meta).await {
            Ok(b) if serde_json::from_slice::<serde_json::Value>(&b).ok().and_then(|v| v["url"].as_str().map(String::from)).as_deref() == Some(url.as_str()) => {
                tokio::fs::metadata(&tmp).await.map(|m| m.len()).unwrap_or(0)
            }
            _ => 0,
        };
        if have > OVERLAP {
            let start = have - OVERLAP;
            let req = self.get(url.clone()).header(reqwest::header::RANGE, format!("bytes={start}-"));
            // Some servers never answer a resume of a zip they build on the
            // fly (multi-file ROMs): after a while, start again from zero.
            verifying(true);
            let res = match wait_or_stop(self.send(req), &stop, std::time::Duration::from_secs(45)).await {
                Wait::Done(r) => Some(r?),
                Wait::Stopped(Stop::Cancel) => {
                    let _ = tokio::fs::remove_file(&tmp).await;
                    let _ = tokio::fs::remove_file(&meta).await;
                    return Err(CANCELLED.into());
                }
                Wait::Stopped(_) => return Err(PAUSED.into()),
                Wait::TimedOut => None,
            };
            verifying(false);
            if let Some(res) = res.filter(|r| r.status() == reqwest::StatusCode::PARTIAL_CONTENT) {
                verifying(true);
                let total = start + res.content_length().unwrap_or(0);
                let mut on_disk = vec![0u8; OVERLAP as usize];
                let mut f = tokio::fs::OpenOptions::new().read(true).write(true).open(&tmp).await.map_err(err)?;
                f.seek(std::io::SeekFrom::Start(start)).await.map_err(err)?;
                f.read_exact(&mut on_disk).await.map_err(err)?;
                // Compare the overlap as it streams in; keep what comes after.
                let mut stream = res.bytes_stream();
                let mut got: Vec<u8> = Vec::with_capacity(OVERLAP as usize);
                let mut rest: Vec<u8> = Vec::new();
                while (got.len() as u64) < OVERLAP {
                    let next = match wait_or_stop(stream.next(), &stop, STALL).await {
                        Wait::Done(n) => n,
                        Wait::Stopped(Stop::Cancel) => {
                            drop(f);
                            let _ = tokio::fs::remove_file(&tmp).await;
                            let _ = tokio::fs::remove_file(&meta).await;
                            return Err(CANCELLED.into());
                        }
                        Wait::Stopped(_) => return Err(PAUSED.into()),
                        Wait::TimedOut => return Err("Le serveur ne répond plus".into()),
                    };
                    match next {
                        Some(Ok(c)) => {
                            let need = OVERLAP as usize - got.len();
                            let take = need.min(c.len());
                            got.extend_from_slice(&c[..take]);
                            rest.extend_from_slice(&c[take..]);
                        }
                        Some(Err(e)) => return Err(err(e)),
                        None => break,
                    }
                }
                verifying(false);
                if got == on_disk && total > have {
                    f.set_len(have).await.map_err(err)?;
                    f.seek(std::io::SeekFrom::Start(have)).await.map_err(err)?;
                    f.write_all(&rest).await.map_err(err)?;
                    let done = have + rest.len() as u64;
                    progress(done, total);
                    return self.finish_stream(stream, f, done, total, true, &tmp, &meta, dest, progress, stop, true).await;
                }
            }
        }
        let res = self.send(self.get(url.clone())).await?;
        let exact = res.content_length().is_some();
        let total = res.content_length().unwrap_or(size_hint);
        let file = tokio::fs::File::create(&tmp).await.map_err(err)?;
        let _ = tokio::fs::write(&meta, serde_json::json!({ "url": url.as_str(), "total": total }).to_string()).await;
        self.finish_stream(res.bytes_stream(), file, 0, total, exact, &tmp, &meta, dest, progress, stop, false).await
    }

    #[allow(clippy::too_many_arguments)]
    async fn finish_stream(
        &self,
        mut stream: impl futures_util::Stream<Item = reqwest::Result<impl AsRef<[u8]>>> + Unpin,
        mut file: tokio::fs::File,
        mut done: u64,
        total: u64,
        exact: bool,
        tmp: &Path,
        meta: &Path,
        dest: &Path,
        mut progress: impl FnMut(u64, u64),
        stop: impl Fn() -> Stop,
        resumed: bool,
    ) -> Result<bool, String> {
        loop {
            match stop() {
                Stop::Go => {}
                Stop::Pause => {
                    let _ = file.flush().await;
                    return Err(PAUSED.into());
                }
                Stop::Cancel => {
                    drop(file);
                    let _ = tokio::fs::remove_file(tmp).await;
                    let _ = tokio::fs::remove_file(meta).await;
                    return Err(CANCELLED.into());
                }
            }
            let next = match wait_or_stop(stream.next(), &stop, STALL).await {
                Wait::Done(n) => n,
                Wait::Stopped(Stop::Cancel) => {
                    drop(file);
                    let _ = tokio::fs::remove_file(tmp).await;
                    let _ = tokio::fs::remove_file(meta).await;
                    return Err(CANCELLED.into());
                }
                Wait::Stopped(_) => {
                    let _ = file.flush().await;
                    return Err(PAUSED.into());
                }
                Wait::TimedOut => {
                    let _ = file.flush().await;
                    return Err("Le serveur ne répond plus : le téléchargement reprendra où il s'est arrêté".into());
                }
            };
            match next {
                Some(Ok(chunk)) => {
                    let chunk = chunk.as_ref();
                    file.write_all(chunk).await.map_err(err)?;
                    done += chunk.len() as u64;
                    progress(done, total);
                }
                Some(Err(e)) => {
                    // Lost connection: the `.part` stays for the next try.
                    let _ = file.flush().await;
                    return Err(format!("Connexion perdue ({e}) : le téléchargement reprendra où il s'est arrêté"));
                }
                None => break,
            }
        }
        file.flush().await.map_err(err)?;
        drop(file);
        if exact && done != total {
            return Err(format!("Fichier incomplet ({done} / {total} octets) : le téléchargement reprendra"));
        }
        tokio::fs::rename(tmp, dest).await.map_err(err)?;
        let _ = tokio::fs::remove_file(meta).await;
        Ok(resumed)
    }

    pub async fn saves(&self, rom_id: u64) -> Result<Vec<Save>, String> {
        let mut url = self.url(&["api", "saves"]);
        url.query_pairs_mut().append_pair("rom_id", &rom_id.to_string());
        Ok(match self.json(url).await? {
            SaveList::Page { items } => items,
            SaveList::List(v) => v,
        })
    }

    pub async fn save_content(&self, id: u64) -> Result<Vec<u8>, String> {
        let url = self.url(&["api", "saves", &id.to_string(), "content"]);
        Ok(self.send(self.get(url)).await?.bytes().await.map_err(err)?.to_vec())
    }

    /// Uploads a save; returns the size RomM says it stored, when it says.
    pub async fn upload_save(&self, up: SaveUpload<'_>, data: Vec<u8>) -> Result<Option<u64>, String> {
        let mut url = self.url(&["api", "saves"]);
        {
            let mut q = url.query_pairs_mut();
            q.append_pair("rom_id", &up.rom_id.to_string())
                .append_pair("emulator", up.emulator)
                .append_pair("slot", up.slot)
                .append_pair("overwrite", "true")
                .append_pair("autocleanup", "true")
                .append_pair("autocleanup_limit", "10");
            if let Some(core) = up.core {
                q.append_pair("core", core);
            }
        }
        let part = reqwest::multipart::Part::bytes(data).file_name(up.file_name.to_string());
        let form = reqwest::multipart::Form::new().part("saveFile", part);
        let req = self.http.post(url).basic_auth(&self.user, Some(&self.pass)).multipart(form);
        let res = self.send(req).await?;
        let body: serde_json::Value = res.json().await.unwrap_or_default();
        Ok(body.get("file_size_bytes").and_then(serde_json::Value::as_u64))
    }

}
