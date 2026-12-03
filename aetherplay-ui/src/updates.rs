//! Updates and patch notes.
//! - "Mise à jour disponible" (v0.8.21 pop-up) with the release notes of the
//!   new version (GitHub release body, from the engine's updater): Plus tard /
//!   Installer et redémarrer.
//! - "Nouveautés" once after an update: the notes kept at install time, else
//!   the section of CHANGELOG.md for this version.
//! - The whole CHANGELOG.md from Settings > À propos et mises à jour.

use super::*;
use serde_json::json;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const CHANGELOG: &str = include_str!("../CHANGELOG.md");
const STEP: f32 = 120.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Offer,
    News,
    Changelog,
}

pub struct Dialog {
    pub kind: Kind,
    pub title: String,
    pub intro: String,
    pub body: String,
    pub buttons: Vec<&'static str>,
}

#[derive(Default)]
pub struct State {
    pub dialog: Option<Dialog>,
    pub focus: i32,
    pub scroll: f32,
    pub content: f32,
    pub view: f32,
    /// Offered update: version, notes.
    pub offer: Option<(String, String)>,
    pub progress: Option<f32>,
    pub error: String,
    pub checked: bool,
    /// The update is installing: this window closes.
    pub leaving: bool,
}

/// Markdown release notes as plain text for the window.
pub fn plain(md: &str) -> String {
    let mut out = Vec::new();
    for line in md.lines() {
        let t = line.trim_end();
        let lead = t.trim_start();
        let text = if let Some(h) = lead.strip_prefix('#') {
            let h = h.trim_start_matches('#').trim();
            if !out.is_empty() {
                out.push(String::new());
            }
            h.to_uppercase()
        } else if let Some(item) = lead.strip_prefix("- ").or_else(|| lead.strip_prefix("* ")) {
            format!("•  {item}")
        } else {
            lead.to_string()
        };
        out.push(text.replace("**", "").replace('`', ""));
    }
    // No more than one empty line in a row.
    let mut s = out.join("\n");
    while s.contains("\n\n\n") {
        s = s.replace("\n\n\n", "\n\n");
    }
    s.trim().to_string()
}

/// Sections of CHANGELOG.md: (version, notes).
fn sections() -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = Vec::new();
    for line in CHANGELOG.lines() {
        if let Some(ver) = line.strip_prefix("## ") {
            v.push((ver.trim().to_string(), String::new()));
        } else if let Some((_, body)) = v.last_mut() {
            body.push_str(line);
            body.push('\n');
        }
    }
    v
}

/// "1.0.0-alpha.1" -> "1.0.0".
fn base(v: &str) -> &str {
    v.split(['-', '+']).next().unwrap_or(v)
}

impl App {
    /// At start: the notes of this version, once.
    pub fn updates_startup(&mut self) {
        let prefs = &mut self.set.prefs;
        if prefs.seen_version == VERSION {
            return;
        }
        let first_run = prefs.seen_version.is_empty() && prefs.pending_notes.is_none();
        let pending = prefs.pending_notes.take().filter(|(v, _)| base(v) == base(VERSION));
        prefs.seen_version = VERSION.to_string();
        settings::save_prefs(prefs);
        let notes = pending
            .map(|(_, n)| n)
            .filter(|n| !n.trim().is_empty())
            .or_else(|| sections().into_iter().find(|(v, _)| base(v) == base(VERSION)).map(|(_, n)| n));
        // A fresh install sees its notes too (there is no older version to compare).
        let Some(notes) = notes else { return };
        let _ = first_run;
        self.upd.dialog = Some(Dialog {
            kind: Kind::News,
            title: format!("Nouveautés d'AetherPlay {}", base(VERSION)),
            intro: "AetherPlay a été mis à jour. Voici ce qui change :".into(),
            body: plain(&notes),
            buttons: vec!["Fermer"],
        });
        self.upd.focus = 0;
        self.upd.scroll = 0.0;
    }

    /// The engine found a newer version ("aep-update" or update_status).
    pub fn update_offer(&mut self, v: &Value) {
        let Some(version) = v["version"].as_str() else { return };
        let notes = v["notes"].as_str().unwrap_or("").to_string();
        let current = v["current"].as_str().unwrap_or(VERSION).to_string();
        self.upd.offer = Some((version.to_string(), notes.clone()));
        // Never over a game being launched / played, nor over another window.
        if self.launch.active || self.upd.dialog.as_ref().is_some_and(|d| d.kind == Kind::Offer) {
            return;
        }
        let body = if notes.trim().is_empty() { "Pas de notes pour cette version.".to_string() } else { plain(&notes) };
        self.upd.dialog = Some(Dialog {
            kind: Kind::Offer,
            title: "Mise à jour disponible".into(),
            intro: format!(
                "AetherPlay {version} est disponible (version actuelle : {current}). L'installation prend une minute, puis AetherPlay redémarre."
            ),
            body,
            buttons: vec!["Plus tard", "Installer et redémarrer"],
        });
        self.upd.focus = 1;
        self.upd.scroll = 0.0;
        self.upd.error.clear();
        self.upd.progress = None;
    }

    /// Asks the engine once it is connected (an update found before).
    pub fn update_poll(&mut self) {
        if self.upd.checked {
            return;
        }
        self.upd.checked = true;
        rt().spawn(async move {
            let r = engine::call("update_status", Value::Null).await;
            post(move |app| {
                if let Ok(v) = r
                    && !v.is_null()
                {
                    app.update_offer(&v);
                }
            });
        });
    }

    /// Settings: "Rechercher une mise à jour".
    pub fn update_check(&mut self) {
        self.set.notice = "Recherche d'une mise à jour…".into();
        rt().spawn(async move {
            let r = engine::call("update_check", Value::Null).await;
            post(move |app| {
                app.set.notice.clear();
                match r {
                    Ok(v) if !v.is_null() => app.update_offer(&v),
                    Ok(_) => app.set.notice = format!("AetherPlay est à jour ({}).", base(VERSION)),
                    Err(e) => app.set.error = format!("Recherche impossible : {e}"),
                }
            });
        });
    }

    /// Settings: "Notes de version".
    pub fn show_changelog(&mut self) {
        let body = sections().into_iter().map(|(v, n)| format!("## {v}\n{n}")).collect::<Vec<_>>().join("\n");
        self.upd.dialog = Some(Dialog {
            kind: Kind::Changelog,
            title: "Notes de version".into(),
            intro: format!("Version installée : {}", VERSION),
            body: plain(&body),
            buttons: vec!["Fermer"],
        });
        self.upd.focus = 0;
        self.upd.scroll = 0.0;
    }

    pub fn update_progress(&mut self, v: &Value) {
        let done = v["done"].as_f64().unwrap_or(0.0);
        let total = v["total"].as_f64().filter(|t| *t > 0.0);
        // Downloaded: the engine installs it and starts AetherPlay again (with
        // the new interface), so this one leaves the files free and goes.
        if total.is_some_and(|t| done >= t) && !self.upd.leaving {
            self.upd.leaving = true;
            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(400));
                std::process::exit(0);
            });
        }
        self.upd.progress = Some(total.map(|t| (done / t) as f32).unwrap_or(0.5));
        if let Some(d) = self.upd.dialog.as_mut() {
            d.intro = match total {
                Some(t) if done >= t => "Installation… AetherPlay redémarre tout seul.".into(),
                Some(t) => format!("Téléchargement : {:.0} / {:.0} Mo", done / 1e6, t / 1e6),
                None => format!("Téléchargement : {:.0} Mo", done / 1e6),
            };
        }
    }

    fn update_install(&mut self) {
        let Some((version, notes)) = self.upd.offer.clone() else { return };
        // Kept for the "Nouveautés" window after the restart.
        self.set.prefs.pending_notes = Some((version, notes));
        settings::save_prefs(&self.set.prefs);
        self.upd.progress = Some(0.0);
        self.upd.error.clear();
        if let Some(d) = self.upd.dialog.as_mut() {
            d.intro = "Téléchargement de la mise à jour…".into();
            d.buttons = vec![];
        }
        rt().spawn(async move {
            let r = engine::call("update_install", Value::Null).await;
            post(move |app| {
                if let Err(e) = r {
                    app.set.prefs.pending_notes = None;
                    settings::save_prefs(&app.set.prefs);
                    app.upd.progress = None;
                    app.upd.error = format!("Mise à jour impossible : {e}");
                    if let Some(d) = app.upd.dialog.as_mut() {
                        d.buttons = vec!["Plus tard", "Réessayer"];
                    }
                }
            });
        });
    }

    fn update_button(&mut self, i: i32) {
        let Some(d) = self.upd.dialog.as_ref() else { return };
        let Some(label) = d.buttons.get(i as usize).copied() else { return };
        match (d.kind, label) {
            (Kind::Offer, "Plus tard") => {
                self.upd.dialog = None;
                rt().spawn(async move {
                    let _ = engine::call("update_later", Value::Null).await;
                });
            }
            (Kind::Offer, _) => self.update_install(),
            _ => self.upd.dialog = None,
        }
    }

    pub fn update_clicked(&mut self, i: i32) {
        self.upd.focus = i;
        self.update_button(i);
    }

    pub fn update_wheel(&mut self, dy: f32) {
        self.upd.scroll = (self.upd.scroll - dy).clamp(0.0, (self.upd.content - self.upd.view).max(0.0));
    }

    pub fn update_metrics(&mut self, content: f32, view: f32) {
        self.upd.content = content;
        self.upd.view = view;
        self.upd.scroll = self.upd.scroll.min((content - view).max(0.0));
    }

    /// Controller / keyboard while the window is open (it takes them all).
    pub fn updates_action(&mut self, a: Action) -> bool {
        let Some(d) = self.upd.dialog.as_ref() else { return false };
        let n = d.buttons.len() as i32;
        let installing = n == 0;
        match a {
            Action::Left => self.upd.focus = (self.upd.focus - 1).max(0),
            Action::Right => self.upd.focus = (self.upd.focus + 1).min((n - 1).max(0)),
            Action::Down => self.update_wheel(-STEP),
            Action::Up => self.update_wheel(STEP),
            Action::A if !installing => self.update_button(self.upd.focus),
            Action::B if !installing => {
                if d.kind == Kind::Offer {
                    self.update_button(0);
                } else {
                    self.upd.dialog = None;
                }
            }
            _ => {}
        }
        true
    }

    pub fn render_updates(&mut self) {
        let ui = &self.ui;
        match &self.upd.dialog {
            Some(d) => {
                ui.set_notes_open(true);
                ui.set_notes_title(d.title.clone().into());
                ui.set_notes_intro(d.intro.clone().into());
                ui.set_notes_body(d.body.clone().into());
                let b: Vec<SharedString> = d.buttons.iter().map(|s| SharedString::from(*s)).collect();
                sync(&self.models.notes_buttons, b);
                ui.set_notes_focus(self.upd.focus);
                ui.set_notes_progress(self.upd.progress.unwrap_or(-1.0));
                ui.set_notes_error(self.upd.error.clone().into());
                ui.set_notes_scroll(self.upd.scroll);
            }
            None => ui.set_notes_open(false),
        }
    }

    /// Settings > À propos et mises à jour.
    pub fn about_rows(&self) -> Vec<settings::Row> {
        use settings::{Act, Row};
        let mut v = vec![Row { kind: 0, title: "Version installée".into(), value: VERSION.into(), ..Default::default() }];
        let offer = self.upd.offer.as_ref().map(|(ver, _)| format!("{ver} disponible")).unwrap_or_default();
        v.push(Row {
            kind: 3,
            title: "Mises à jour".into(),
            value: offer,
            desc: "AetherPlay vérifie les nouvelles versions au démarrage puis toutes les 6 heures, et propose de les installer avec leurs notes (jamais pendant une partie).".into(),
            buttons: vec![("Rechercher une mise à jour".into(), Act::UpdateCheck)],
            ..Default::default()
        });
        v.push(Row {
            kind: 3,
            title: "Notes de version".into(),
            desc: "Ce qui a changé à chaque version d'AetherPlay.".into(),
            buttons: vec![("Afficher".into(), Act::Changelog)],
            ..Default::default()
        });
        if self.upd.offer.is_some() {
            v.push(Row {
                kind: 3,
                title: "Installer la mise à jour".into(),
                desc: "Affiche ses notes, puis l'installe si tu confirmes.".into(),
                buttons: vec![("Voir la mise à jour".into(), Act::UpdateShow)],
                ..Default::default()
            });
        }
        v
    }

    pub fn update_show(&mut self) {
        if let Some((version, notes)) = self.upd.offer.clone() {
            self.update_offer(&json!({ "version": version, "notes": notes }));
        }
    }
}
