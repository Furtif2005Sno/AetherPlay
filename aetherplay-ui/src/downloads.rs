//! Games downloaded on this device ahead of playing: the game page's
//! download button (ring, pause, delete), the badges on the covers and the
//! tracker shown top right while browsing elsewhere (v0.8.21 style).

use crate::settings::Pick;
use crate::{App, DlItem, Screen, engine, post, rt};
use serde_json::{Value, json};
use slint::{ModelRc, VecModel};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Default)]
pub struct Job {
    pub name: String,
    pub status: String,
    pub done: u64,
    pub total: u64,
    pub error: String,
}

impl Job {
    pub fn active(&self) -> bool {
        matches!(self.status.as_str(), "downloading" | "verifying" | "extracting")
    }
    pub fn progress(&self) -> f32 {
        if self.total > 0 { (self.done as f64 / self.total as f64).clamp(0.0, 1.0) as f32 } else { 0.0 }
    }
}

#[derive(Default)]
pub struct State {
    pub jobs: HashMap<u64, Job>,
    pub local: HashSet<u64>,
    /// Copies in the ROM cache, "platform/file name" (older downloads
    /// without a record of their game id).
    pub cached: HashSet<String>,
    /// Cover url of games downloaded from this run (for the tracker).
    pub covers: HashMap<u64, Option<String>>,
    pub key: String,
    /// Cancelled here, until the engine confirms (late progress ignored).
    pub cancelling: HashSet<u64>,
}

#[derive(Clone)]
pub enum DPick {
    Resume(u64),
    Cancel(u64),
    DeleteYes(u64),
}

fn size(b: u64) -> String {
    let g = b as f64 / 1_073_741_824.0;
    if g >= 1.0 { format!("{g:.2} Go") } else { format!("{:.0} Mo", b as f64 / 1_048_576.0) }
}

fn call(name: &'static str, args: Value, then: impl FnOnce(&mut App, Result<Value, String>) + Send + 'static) {
    rt().spawn(async move {
        let r = engine::call(name, args).await;
        post(move |app| then(app, r));
    });
}

impl App {
    /// Downloads in progress or paused, and what is on this device.
    pub fn dl_refresh(&mut self) {
        call("rom_downloads", Value::Null, |app, r| {
            let Ok(v) = r else { return };
            app.dl.local = v["local"].as_array().into_iter().flatten().filter_map(Value::as_u64).collect();
            app.dl.cached = v["cached"].as_array().into_iter().flatten().filter_map(|s| s.as_str().map(String::from)).collect();
            for j in v["jobs"].as_array().into_iter().flatten() {
                app.dl_event(j);
            }
        });
    }

    pub fn dl_event(&mut self, v: &Value) {
        let Some(id) = v["romId"].as_u64() else { return };
        let job = Job {
            name: v["name"].as_str().unwrap_or_default().to_string(),
            status: v["status"].as_str().unwrap_or_default().to_string(),
            done: v["done"].as_u64().unwrap_or(0),
            total: v["total"].as_u64().unwrap_or(0),
            error: v["error"].as_str().unwrap_or_default().to_string(),
        };
        if self.dl.cancelling.contains(&id) {
            if matches!(job.status.as_str(), "cancelled" | "done" | "failed" | "paused") {
                self.dl.cancelling.remove(&id);
            }
            if job.status != "done" {
                self.dl.jobs.remove(&id);
                return;
            }
        }
        match job.status.as_str() {
            "done" => {
                self.dl.jobs.remove(&id);
                self.dl.local.insert(id);
                if self.dl_here() != Some(id) {
                    self.notify(&job.name, "Téléchargé : prêt à jouer, même hors ligne.", 5);
                }
            }
            "cancelled" => {
                self.dl.jobs.remove(&id);
            }
            "failed" => {
                if self.dl.jobs.get(&id).is_none_or(|j| j.status != "failed") {
                    self.notify(&format!("{} : téléchargement interrompu", job.name), &job.error, 1);
                }
                self.dl.jobs.insert(id, job);
            }
            _ => {
                self.dl.jobs.insert(id, job);
            }
        }
    }

    /// The game whose page is open.
    fn dl_here(&self) -> Option<u64> {
        (self.screen == Screen::Game).then(|| self.game.as_ref().map(|d| d.game.id)).flatten()
    }

    pub fn dl_start(&mut self, id: u64) {
        if let Some(d) = self.game.as_ref().filter(|d| d.game.id == id) {
            self.dl.covers.insert(id, d.game.cover.clone());
            let name = d.game.name.clone();
            let j = self.dl.jobs.entry(id).or_default();
            j.name = name;
            j.status = "downloading".into();
        }
        call("rom_download", json!({ "romId": id }), move |app, r| {
            if let Err(e) = r {
                app.dl.jobs.remove(&id);
                app.notify("Téléchargement impossible", &e, 1);
            }
        });
    }

    pub fn dl_pause(&mut self, id: u64) {
        if let Some(j) = self.dl.jobs.get_mut(&id) {
            j.status = "pausing".into();
        }
        call("rom_download_pause", json!({ "romId": id }), |_, _| {});
    }

    pub fn dl_cancel(&mut self, id: u64) {
        self.dl.cancelling.insert(id);
        self.dl.jobs.remove(&id);
        call("rom_download_cancel", json!({ "romId": id }), |_, _| {});
    }

    /// Game page download button (and the tracker's main action).
    pub fn dl_button(&mut self, id: u64) {
        let name = self.dl.jobs.get(&id).map(|j| j.name.clone()).or(self.game.as_ref().map(|d| d.game.name.clone())).unwrap_or_default();
        let here = self.game.as_ref().map(|d| d.game.clone()).filter(|g| g.id == id);
        if self.dl.local.contains(&id) || here.is_some_and(|g| self.dl_is_local(&g)) {
            let items = vec![
                ("Annuler".to_string(), Pick::Nothing),
                ("Oui, supprimer de cet appareil".to_string(), Pick::Dl(DPick::DeleteYes(id))),
            ];
            self.open_picker(&format!("Supprimer « {name} » de cet appareil ? Il reste sur le serveur."), items, 0);
            return;
        }
        match self.dl.jobs.get(&id).map(|j| j.status.clone()).as_deref() {
            Some("downloading" | "verifying" | "extracting") => self.dl_pause(id),
            Some("pausing") => {}
            Some(_) => {
                let items = vec![
                    ("Reprendre le téléchargement".to_string(), Pick::Dl(DPick::Resume(id))),
                    ("Annuler et supprimer ce qui est téléchargé".to_string(), Pick::Dl(DPick::Cancel(id))),
                ];
                self.open_picker(&name, items, 0);
            }
            None => self.dl_start(id),
        }
    }

    pub fn dl_pick(&mut self, p: DPick) {
        self.set.picker = None;
        match p {
            DPick::Resume(id) => self.dl_start(id),
            DPick::Cancel(id) => self.dl_cancel(id),
            DPick::DeleteYes(id) => call("rom_local_delete", json!({ "romId": id }), move |app, r| match r {
                Ok(_) => {
                    app.dl.local.remove(&id);
                    app.dl_refresh();
                }
                Err(e) => app.notify("Suppression impossible", &e, 1),
            }),
        }
    }

    /// Tracker: `toggle` pauses or resumes.
    pub fn dl_toggle(&mut self, id: u64) {
        match self.dl.jobs.get(&id) {
            Some(j) if j.active() => self.dl_pause(id),
            Some(j) if j.status != "pausing" => self.dl_start(id),
            _ => {}
        }
    }

    pub fn dl_open(&mut self, id: u64) {
        let name = self.dl.jobs.get(&id).map(|j| j.name.clone()).unwrap_or_default();
        let known = self.cont.iter().chain(self.recent.iter()).chain(self.search_results.iter()).chain(self.games.iter().flatten()).find(|g| g.id == id).cloned();
        let g = known.unwrap_or(crate::romm::Game {
            id,
            name,
            platform_slug: String::new(),
            platform_name: String::new(),
            cover: self.dl.covers.get(&id).cloned().flatten(),
            fs_name: String::new(),
        });
        self.open_game(g);
    }

    /// Badge of a game cover: 1 not downloaded, 2 downloaded, 3 downloading.
    fn dl_is_local(&self, g: &crate::romm::Game) -> bool {
        self.dl.local.contains(&g.id) || (!g.fs_name.is_empty() && self.dl.cached.contains(&format!("{}/{}", g.platform_slug, g.fs_name)))
    }

    pub fn dl_badge(&self, g: &crate::romm::Game) -> i32 {
        let id = g.id;
        if self.dl_is_local(g) {
            2
        } else if self.dl.jobs.get(&id).is_some_and(|j| j.status != "failed") {
            3
        } else {
            1
        }
    }

    /// Game page button state: 0 none, 1 downloading, 2 paused or failed,
    /// 3 downloaded, 4 verifying / extracting; and its progress.
    fn dl_page_state(&self, id: u64) -> (i32, f32, String) {
        let here = self.game.as_ref().map(|d| d.game.clone()).filter(|g| g.id == id);
        if self.dl.local.contains(&id) || here.is_some_and(|g| self.dl_is_local(&g)) {
            return (3, 1.0, String::new());
        }
        match self.dl.jobs.get(&id) {
            None => (0, 0.0, String::new()),
            Some(j) => {
                let pct = format!("{:.0} %", j.progress() * 100.0);
                match j.status.as_str() {
                    "verifying" => (4, j.progress(), "Vérification…".into()),
                    "extracting" => (4, j.progress(), format!("Extraction {pct}")),
                    "downloading" => (1, j.progress(), format!("{pct} · {} / {}", size(j.done), size(j.total))),
                    "failed" => (2, j.progress(), "Interrompu".into()),
                    _ => (2, j.progress(), format!("En pause · {pct}")),
                }
            }
        }
    }

    pub fn render_downloads(&mut self) {
        let here = self.dl_here();
        let (st, p, text) = here.map(|id| self.dl_page_state(id)).unwrap_or((0, 0.0, String::new()));
        self.ui.set_gp_dl_state(st);
        self.ui.set_gp_dl_progress(p);
        self.ui.set_gp_dl_text(text.into());
        let mut ids: Vec<u64> = self.dl.jobs.keys().copied().filter(|id| Some(*id) != here).collect();
        ids.sort();
        let mut items = Vec::new();
        for id in ids {
            let j = self.dl.jobs[&id].clone();
            let cover_url = self.dl.covers.get(&id).cloned().flatten().or_else(|| {
                self.cont.iter().chain(self.recent.iter()).chain(self.games.iter().flatten()).find(|g| g.id == id).and_then(|g| g.cover.clone())
            });
            let cover = self.image(&cover_url, crate::COVER);
            let (_, prog, text) = self.dl_page_state(id);
            let text = if j.status == "downloading" { format!("{:.0} % · {}", prog * 100.0, size(j.total)) } else { text };
            items.push(DlItem {
                id: id as i32,
                name: if j.name.is_empty() { "Jeu".into() } else { j.name.clone().into() },
                text: text.into(),
                progress: prog,
                paused: !j.active(),
                failed: j.status == "failed",
                has_cover: cover.is_some(),
                cover: cover.unwrap_or_default(),
            });
        }
        let key = items.iter().map(|i| format!("{}:{}:{}:{}:{}", i.id, i.text, i.paused, i.has_cover, i.failed)).collect::<Vec<_>>().join("|");
        if key != self.dl.key {
            self.dl.key = key;
            self.ui.set_dl_items(ModelRc::new(VecModel::from(items)));
        }
    }
}
