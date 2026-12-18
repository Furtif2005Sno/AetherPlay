//! Game page extras and everything that comes from others:
//! - the game's own emulator settings ("Options du jeu", v0.8.21 GameEmuBtn);
//! - remote play (v0.8.21 RemotePlayBtn / RemotePlayInvites): host and
//!   invite, invitations from other users of the server;
//! - notifications: RomM's inbox, invitations and AetherPlay's own events,
//!   as toasts and in a list (bell in the top bar).

use super::*;
use crate::settings::Pick;
use serde_json::json;
use std::collections::HashSet;
use std::time::{Duration, Instant};

#[derive(Clone)]
pub enum SPick {
    GameMenu,
    GameEmu(Option<String>),
    GameFs(Option<bool>),
    GameOpen,
    GameReset,
    NetUser(String),
    NetHost,

    Notif(usize),
    NotifClear,
}

#[derive(Clone)]
pub struct Notif {
    pub title: String,
    pub body: String,
    /// RomM notification id.
    pub server: Option<u64>,
    /// Remote play invitation (netplay::Invite).
    pub invite: Option<Value>,
    pub read: bool,
    /// Kind of icon (Toast kinds).
    pub kind: i32,
    /// Unread when the list was last opened (dot shown).
    pub fresh: bool,
}

#[derive(Default)]
pub struct State {
    pub notifs: Vec<Notif>,
    /// Shown toasts: id, title, body, kind (0 info, 1 error, 2 invitation, 3 save sent, 4 save restored, 5 download done, 6 conflict), until.
    pub toasts: Vec<(u64, String, String, i32, Instant)>,
    pub toast_seq: u64,
    pub seen_server: HashSet<u64>,
    pub seen_invites: HashSet<String>,
    pub server_loaded: bool,
    /// Remote play support per platform slug (None: not possible here).
    pub net_support: HashMap<String, Option<Value>>,
    pub net_users: Vec<String>,
    pub net_picked: HashSet<String>,
    pub net_refused: bool,
    /// The game's own settings (game_settings answer).
    pub game_set: Value,
    /// Console -> game page morph: 0 idle, 1 flying, 2 landing.
    pub morph: i32,
}

fn call(name: &'static str, args: Value, then: impl FnOnce(&mut App, Result<Value, String>) + Send + 'static) {
    rt().spawn(async move {
        let r = engine::call(name, args).await;
        post(move |app| then(app, r));
    });
}

fn invite_key(i: &Value) -> String {
    format!("{}:{}:{}:{}", i["username"], i["rom_id"], i["session"]["session"], i["session"]["port"])
}

impl App {
    // ---------------------------------------------------------- notifications

    /// A toast now, kept in the list too.
    pub fn notify(&mut self, title: &str, body: &str, kind: i32) {
        self.soc.notifs.insert(0, Notif { title: title.into(), body: body.into(), server: None, invite: None, read: false, kind, fresh: false });
        self.soc.notifs.truncate(60);
        self.toast(title, body, kind);
    }

    /// Save sync outcome of a launch (engine `launch-state` "sync").
    pub fn save_notif(&mut self, game: &str, sync: &Value) {
        let game = if game.is_empty() { "Jeu" } else { game };
        match sync["action"].as_str().unwrap_or("") {
            "uploaded" => self.notify("Sauvegarde envoyée", &format!("{game} · sur RomM"), 3),
            "downloaded" => self.notify("Sauvegarde récupérée", &format!("{game} · depuis RomM"), 4),
            "archived" => self.notify("Conflit de sauvegarde", &format!("{game} · celle de RomM est gardée, la tienne copiée en « conflit »"), 6),
            "failed" => {
                let d = sync["detail"].as_str().unwrap_or("serveur injoignable");
                self.notify("Synchronisation échouée", &format!("{game} · {d}"), 1)
            }
            _ => {}
        }
    }

    fn toast(&mut self, title: &str, body: &str, kind: i32) {
        self.soc.toast_seq += 1;
        // Simulation (debug): long enough to look at them.
        let sim = cfg!(debug_assertions) && std::env::var("AETHERPLAY_SIM_NOTIFS").is_ok();
        let until = Instant::now() + Duration::from_secs(if sim { 30 } else if kind == 2 { 9 } else { 5 });
        self.soc.toasts.insert(0, (self.soc.toast_seq, title.into(), body.into(), kind, until));
        self.soc.toasts.truncate(3);
        let id = self.soc.toast_seq;
        slint::Timer::single_shot(until - Instant::now() + Duration::from_millis(50), move || {
            APP.with(|a| {
                if let Ok(mut a) = a.try_borrow_mut()
                    && let Some(app) = a.as_mut()
                {
                    app.soc.toasts.retain(|t| t.0 != id);
                    app.render();
                }
            })
        });
    }

    pub fn unread(&self) -> usize {
        self.soc.notifs.iter().filter(|n| !n.read).count()
    }

    /// RomM's inbox: new unread ones become toasts (not at the first load).
    pub fn poll_server_notifications(&self) {
        let Some(api) = api() else { return };
        rt().spawn(async move {
            let Ok(list) = api.notifications().await else { return };
            post(move |app| {
                let first = !app.soc.server_loaded;
                app.soc.server_loaded = true;
                for n in list.iter().rev() {
                    let Some(id) = n["id"].as_u64() else { continue };
                    if !app.soc.seen_server.insert(id) {
                        continue;
                    }
                    let (title, body) = describe(n);
                    let read = !n["read_at"].is_null();
                    app.soc.notifs.insert(0, Notif { title: title.clone(), body: body.clone(), server: Some(id), invite: None, read, kind: if n["kind"].as_str().is_some_and(|k| k.ends_with("failed")) { 1 } else { 0 }, fresh: false });
                    if !read && !first {
                        app.toast(&title, &body, 0);
                    }
                }
            });
        });
    }

    /// Remote play invitations of the other users (every 15 s).
    pub fn poll_invites(&self) {
        if !self.engine_ok {
            return;
        }
        call("netplay_invites", Value::Null, |app, r| {
            let Ok(list) = r else { return };
            let list = list.as_array().cloned().unwrap_or_default();
            let live: HashSet<String> = list.iter().map(invite_key).collect();
            // Gone invitations leave the list.
            app.soc.notifs.retain(|n| n.invite.as_ref().is_none_or(|i| i["session"]["session"] == "sim" || live.contains(&invite_key(i))));
            for i in list {
                if !app.soc.seen_invites.insert(invite_key(&i)) {
                    continue;
                }
                let title = format!("{} t'invite à jouer", i["username"].as_str().unwrap_or("Quelqu'un"));
                let body = format!("{} ({}) · ouvre les notifications pour rejoindre", i["rom_name"].as_str().unwrap_or(""), i["platform"].as_str().unwrap_or(""));
                app.soc.notifs.insert(0, Notif { title: title.clone(), body: body.clone(), server: None, invite: Some(i), read: false, kind: 2, fresh: false });
                app.toast(&title, &body, 2);
            }
        });
    }

    pub fn open_notifications(&mut self) {
        let mut items: Vec<(String, Pick)> = Vec::new();
        for (i, n) in self.soc.notifs.iter().enumerate() {
            let dot = if n.read { "" } else { "● " };
            let action = if n.invite.is_some() { "  ›  Rejoindre" } else { "" };
            let body = if n.body.is_empty() { String::new() } else { format!(" — {}", n.body) };
            items.push((format!("{dot}{}{body}{action}", n.title), Pick::Social(SPick::Notif(i))));
        }
        if items.is_empty() {
            items.push(("Aucune notification".into(), Pick::Nothing));
        } else {
            items.push(("Tout effacer".into(), Pick::Social(SPick::NotifClear)));
        }
        // Opened = read (on RomM too).
        let ids: Vec<u64> = self.soc.notifs.iter().filter(|n| !n.read).filter_map(|n| n.server).collect();
        for n in &mut self.soc.notifs {
            n.fresh = !n.read;
            if n.invite.is_none() {
                n.read = true;
            }
        }
        if !ids.is_empty()
            && let Some(api) = api()
        {
            rt().spawn(async move {
                let _ = api.notifications_read(ids).await;
            });
        }
        self.open_picker("Notifications", items, 0);
        if let Some(p) = self.set.picker.as_mut() {
            p.dropdown = true;
        }
    }

    // ---------------------------------------------------------- game page

    /// When a game page opens: can its console play remotely here?
    pub fn game_opened(&mut self) {
        let Some(slug) = self.game.as_ref().map(|d| d.game.platform_slug.clone()) else { return };
        self.controls_fetch();
        self.channel_fetch(false);
        if self.soc.net_support.contains_key(&slug) || !self.engine_ok {
            return;
        }
        call("netplay_support", json!({ "platform": slug }), move |app, r| {
            app.soc.net_support.insert(slug, r.ok().filter(|v| !v.is_null()));
        });
    }

    pub fn game_options(&mut self) {
        let Some(d) = &self.game else { return };
        let (id, slug) = (d.game.id, d.game.platform_slug.clone());
        call("game_settings", json!({ "romId": id, "platform": slug }), |app, r| match r {
            Ok(v) => {
                app.soc.game_set = v;
                app.game_options_menu(0);
            }
            Err(e) => app.notify("Options du jeu", &e, 1),
        });
    }

    fn game_options_menu(&mut self, focus: usize) {
        let g = &self.soc.game_set;
        let st = &g["settings"];
        let console = g["console_emulator"].as_str().unwrap_or("aucun");
        let emus: Vec<(String, String)> = serde_json::from_value(g["emulators"].clone()).unwrap_or_default();
        let emu = st["emulator"].as_str().and_then(|id| emus.iter().find(|(i, _)| i == id)).map(|(_, n)| n.clone());
        let fs = match st["fullscreen"].as_bool() {
            None => "comme réglé",
            Some(true) => "oui",
            Some(false) => "non",
        };
        let mut items = vec![
            (format!("Émulateur : {}", emu.unwrap_or(format!("celui de la console ({console})"))), Pick::Social(SPick::GameMenu)),
            (format!("Plein écran : {fs}"), Pick::Social(SPick::GameFs(match st["fullscreen"].as_bool() {
                None => Some(true),
                Some(true) => Some(false),
                Some(false) => None,
            }))),
            ("Ouvrir l'émulateur (ses propres réglages)".into(), Pick::Social(SPick::GameOpen)),
        ];
        if let Some(a) = st["args"].as_str().filter(|a| !a.trim().is_empty()) {
            items.push((format!("Options en plus : {a}"), Pick::Nothing));
        }
        if !st["emulator"].is_null() || !st["fullscreen"].is_null() || st["args"].as_str().is_some_and(|a| !a.trim().is_empty()) {
            items.push(("Revenir aux réglages de la console".into(), Pick::Social(SPick::GameReset)));
        }
        let title = format!("Options du jeu · {}", self.game.as_ref().map(|d| d.game.name.clone()).unwrap_or_default());
        self.open_picker(&title, items, focus);
    }

    fn save_game_settings(&mut self, focus: usize) {
        let Some(id) = self.game.as_ref().map(|d| d.game.id) else { return };
        let settings = self.soc.game_set["settings"].clone();
        call("set_game_settings", json!({ "romId": id, "settings": settings }), move |app, r| {
            if let Err(e) = r {
                app.notify("Options du jeu", &e, 1);
            }
            // Another emulator: other controls.
            app.gp.controls.remove(&id);
            app.controls_fetch();
            app.channel_fetch(true);
            app.game_options_menu(focus);
        });
    }

    /// The controls of the open game (its emulator), once per game.
    pub fn controls_fetch(&mut self) {
        let Some((id, slug)) = self.game.as_ref().map(|d| (d.game.id, d.game.platform_slug.clone())) else { return };
        if self.gp.controls.contains_key(&id) || !self.engine_ok {
            return;
        }
        call("controls_layout", json!({ "romId": id, "platform": slug }), move |app, r| {
            app.gp.controls.insert(id, r.ok().filter(|v| !v.is_null()));
            app.gp.rev += 1;
            app.render();
        });
    }

    // ---------------------------------------------------------- remote play

    pub fn remote_menu(&mut self) {
        if self.soc.net_users.is_empty() && !self.soc.net_refused {
            call("netplay_users", Value::Null, |app, r| {
                match r {
                    Ok(v) => app.soc.net_users = serde_json::from_value(v).unwrap_or_default(),
                    Err(_) => app.soc.net_refused = true,
                }
                if app.soc.net_users.is_empty() {
                    app.soc.net_refused = true;
                }
                app.remote_picker(0);
            });
        } else {
            self.remote_picker(0);
        }
    }

    fn remote_picker(&mut self, focus: usize) {
        let slug = self.game.as_ref().map(|d| d.game.platform_slug.clone()).unwrap_or_default();
        let how = match self.soc.net_support.get(&slug).cloned().flatten().and_then(|s| s["kind"].as_str().map(str::to_owned)).as_deref() {
            Some("retroarch") => "automatique, par un relais",
            Some("ppsspp") => "automatique (ad hoc) ; choisis ensuite le multijoueur local dans le jeu",
            Some("flycast") => "connexion directe (même réseau ou VPN)",
            Some("dolphin") => "un clic sur Héberger dans la fenêtre Netplay de Dolphin",
            Some("yuzu-room") | Some("azahar-room") => "un clic dans le menu Multijoueur de l'émulateur",
            _ => "",
        };
        let mut items: Vec<(String, Pick)> = self
            .soc
            .net_users
            .iter()
            .map(|u| (format!("{}  {u}", if self.soc.net_picked.contains(u) { "●" } else { "○" }), Pick::Social(SPick::NetUser(u.clone()))))
            .collect();
        let n = self.soc.net_picked.len();
        items.push((
            if n == 0 { "Héberger la partie (invitation visible par tout le serveur)".into() } else { format!("Héberger et inviter {n} joueur(s)") },
            Pick::Social(SPick::NetHost),
        ));
        let title = format!("Jouer à distance{}", if how.is_empty() { String::new() } else { format!(" · {how}") });
        self.open_picker(&title, items, focus);
    }

    fn start_remote(&mut self, join: Option<Value>) {
        if !self.engine_ok {
            self.notify("Jouer à distance", "Moteur de lancement pas encore prêt…", 1);
            return;
        }
        let (rom_id, title, slug) = match &join {
            Some(i) => (i["rom_id"].as_u64().unwrap_or(0), i["rom_name"].as_str().unwrap_or("").to_string(), i["platform"].as_str().unwrap_or("").to_string()),
            None => match &self.game {
                Some(d) => (d.game.id, d.game.name.clone(), d.game.platform_slug.clone()),
                None => return,
            },
        };
        self.launch = Launch {
            active: true,
            rom_id,
            title,
            label: "Préparation…".into(),
            indeterminate: true,
            era: engine::era(&slug),
            seq: self.launch.seq + 1,
            ..Default::default()
        };
        match join {
            Some(i) => {
                if (i["session"]["kind"].as_str().unwrap_or("retroarch")) == "retroarch"
                    && let Some(pw) = i["session"]["password"].as_str()
                {
                    self.notify("Partie à distance", &format!("Si RetroArch demande un mot de passe : {pw}"), 0);
                }
                engine::send(json!({ "cmd": "netplay_join", "romId": rom_id, "session": i["session"] }));
            }
            None => {
                let to: Vec<String> = self.soc.net_picked.iter().cloned().collect();
                engine::send(json!({ "cmd": "netplay_host", "romId": rom_id, "to": to }));
            }
        }
    }

    /// `netplay` events from the engine (hosting).
    pub fn netplay_event(&mut self, d: &Value) {
        let msg = d["message"].as_str().unwrap_or("");
        match d["status"].as_str() {
            Some("searching") => self.toast("Partie à distance", "Création de l'invitation…", 0),
            Some("ready") => self.notify(
                "Invitation envoyée",
                if msg.is_empty() { "Les autres joueurs de ton serveur peuvent rejoindre depuis AetherPlay." } else { msg },
                0,
            ),
            Some("assist") => self.notify("Partie à distance", msg, 0),
            Some("failed") => self.notify("Partie à distance impossible", msg, 1),
            _ => {}
        }
    }

    // ---------------------------------------------------------- picks

    pub fn social_pick(&mut self, sp: SPick, focus: usize) {
        match sp {
            SPick::GameMenu => {
                let g = &self.soc.game_set;
                let console = g["console_emulator"].as_str().unwrap_or("aucun");
                let emus: Vec<(String, String)> = serde_json::from_value(g["emulators"].clone()).unwrap_or_default();
                let mut items = vec![(format!("Celui de la console ({console})"), Pick::Social(SPick::GameEmu(None)))];
                for (id, name) in emus {
                    items.push((name, Pick::Social(SPick::GameEmu(Some(id)))));
                }
                let cur = g["settings"]["emulator"].as_str().map(str::to_owned);
                let f = items.iter().position(|(_, p)| matches!(p, Pick::Social(SPick::GameEmu(c)) if *c == cur)).unwrap_or(0);
                self.open_picker("Émulateur pour ce jeu (installés)", items, f);
            }
            SPick::GameEmu(id) => {
                self.soc.game_set["settings"]["emulator"] = json!(id);
                self.save_game_settings(0);
            }
            SPick::GameFs(v) => {
                self.soc.game_set["settings"]["fullscreen"] = json!(v);
                self.save_game_settings(1);
            }
            SPick::GameOpen => {
                let Some(slug) = self.game.as_ref().map(|d| d.game.platform_slug.clone()) else { return };
                let emu = self.soc.game_set["settings"]["emulator"].clone();
                let rom = self.game.as_ref().map(|d| d.game.id);
                call("open_emulator", json!({ "platform": slug, "emulator": emu, "romId": rom }), |app, r| match r {
                    Ok(n) => app.notify(&format!("{} ouvert", n.as_str().unwrap_or("Émulateur")), "Change ses réglages puis ferme-le.", 0),
                    Err(e) => app.notify("Émulateur", &e, 1),
                });
            }
            SPick::GameReset => {
                self.soc.game_set["settings"] = json!({ "emulator": null, "fullscreen": null, "args": "" });
                self.save_game_settings(0);
            }
            SPick::NetUser(u) => {
                if !self.soc.net_picked.remove(&u) {
                    self.soc.net_picked.insert(u);
                }
                self.remote_picker(focus);
            }
            SPick::NetHost => self.start_remote(None),
            SPick::Notif(i) => {
                let Some(n) = self.soc.notifs.get(i).cloned() else { return };
                if let Some(inv) = n.invite {
                    self.soc.notifs.remove(i);
                    self.start_remote(Some(inv));
                    return;
                }
                // A plain notification: picked = dismissed.
                self.soc.notifs.remove(i);
                if let (Some(id), Some(api)) = (n.server, api()) {
                    rt().spawn(async move {
                        let _ = api.notification_dismiss(id).await;
                    });
                }
                if !self.soc.notifs.is_empty() {
                    self.open_notifications();
                    if let Some(p) = self.set.picker.as_mut() {
                        p.focus = i.min(p.items.len().saturating_sub(1));
                    }
                }
            }
            SPick::NotifClear => {
                self.soc.notifs.retain(|n| n.invite.is_some());
                if let Some(api) = api() {
                    rt().spawn(async move {
                        let _ = api.notifications_clear().await;
                    });
                }
            }
        }
    }

    // ---------------------------------------------------------- render

    pub fn render_social(&mut self) {
        let toasts: Vec<ToastView> = self
            .soc
            .toasts
            .iter()
            .map(|(id, t, b, k, _)| ToastView { id: *id as i32, title: t.into(), body: b.into(), kind: *k })
            .collect();
        sync(&self.models.toasts, toasts);
        self.ui.set_unread(self.unread() as i32);
        self.ui.set_morph_phase(self.soc.morph);
    }

    /// Console tile -> console page: its icon flies to the header while the
    /// page fades in.
    pub fn morph(&mut self, icon: Option<slint::Image>) {
        let Some(icon) = icon else { return };
        self.ui.set_morph_image(icon);
        self.soc.morph = 1;
        slint::Timer::single_shot(Duration::from_millis(460), || {
            post(|app| app.soc.morph = 2);
            slint::Timer::single_shot(Duration::from_millis(260), || post(|app| app.soc.morph = 0));
        });
    }
}

/// Title and text of a RomM notification. RomM's own kinds come without a
/// title (its web page writes them from the kind and its data, like here);
/// the others bring their own.
fn describe(n: &Value) -> (String, String) {
    let d = &n["data"];
    let t = |v: &Value| v.as_str().filter(|s| !s.is_empty()).map(str::to_owned);
    let own_title = t(&n["title"]);
    let own_body = t(&n["body"]).unwrap_or_default();
    let (title, body) = match n["kind"].as_str().unwrap_or("") {
        "scan_completed" => {
            let new = d["new_roms"].as_u64().unwrap_or(0);
            ("Scan terminé".to_string(), match new {
                0 => "Aucun nouveau jeu".to_string(),
                1 => "1 nouveau jeu".to_string(),
                n => format!("{n} nouveaux jeux"),
            })
        }
        "scan_failed" => ("Échec du scan".into(), t(&d["error"]).unwrap_or_default()),
        "task_completed" => (format!("Tâche terminée : {}", t(&d["title"]).unwrap_or_default()), String::new()),
        "task_failed" => (format!("Échec de la tâche : {}", t(&d["title"]).unwrap_or_default()), t(&d["error"]).unwrap_or_default()),
        "streaming_session_ended" => (
            match t(&d["rom_name"]) {
                Some(g) => format!("Ton stream de {g} a été arrêté"),
                None => "Ta session de streaming a été arrêtée".into(),
            },
            t(&d["reason"]).unwrap_or_default(),
        ),
        "channel_disabled" => (format!("{} a été désactivé", t(&d["name"]).unwrap_or_default()), t(&d["error"]).unwrap_or_default()),
        "role_changed" => {
            let role = match d["role"].as_str().unwrap_or("") {
                "admin" => "administrateur",
                "editor" => "éditeur",
                "viewer" => "lecteur",
                r => r,
            };
            (format!("Ton rôle est désormais {role}"), String::new())
        }
        k @ ("device_install_completed" | "device_install_failed") => {
            let game = t(&d["rom_name"]).unwrap_or_else(|| "Un jeu".into());
            let device = t(&d["device_name"]).unwrap_or_else(|| "ton appareil".into());
            let title = if k == "device_install_failed" {
                format!("{game} n'a pas pu être installé sur {device}")
            } else if d["status"] == "already_installed" {
                format!("{game} est déjà installé sur {device}")
            } else {
                format!("{game} a été ajouté aux téléchargements sur {device}")
            };
            (title, t(&d["reason"]).unwrap_or_default())
        }
        _ => (own_title.clone().unwrap_or_else(|| "Nouvelle notification".into()), own_body.clone()),
    };
    (own_title.filter(|_| title.is_empty()).unwrap_or(title), if body.is_empty() { own_body } else { body })
}

/// Debug: `AETHERPLAY_SIM_NOTIFS=1` shows a remote play invitation, then a
/// save sent and a save restored, a few seconds apart.
#[cfg(debug_assertions)]
pub fn sim_notifs() {
    fn later(ms: u64, f: impl FnOnce(&mut App) + 'static) {
        slint::Timer::single_shot(Duration::from_millis(ms), move || {
            APP.with(|a| {
                if let Ok(mut a) = a.try_borrow_mut()
                    && let Some(app) = a.as_mut()
                {
                    f(app);
                    app.render();
                }
            })
        });
    }
    later(3000, |app| {
        let i = serde_json::json!({
            "username": "Lucas", "rom_id": 0, "rom_name": "Mario Kart 64", "platform": "Nintendo 64",
            "session": { "session": "sim", "port": 0 }
        });
        app.soc.seen_invites.insert(invite_key(&i));
        let title = "Lucas t'invite à jouer".to_string();
        let body = "Mario Kart 64 (Nintendo 64) · ouvre les notifications pour rejoindre".to_string();
        app.soc.notifs.insert(0, Notif { title: title.clone(), body: body.clone(), server: None, invite: Some(i), read: false, kind: 2, fresh: false });
        app.toast(&title, &body, 2);
    });
    later(5000, |app| app.save_notif("The Legend of Zelda: Ocarina of Time", &serde_json::json!({ "action": "uploaded" })));
    later(7000, |app| app.save_notif("Super Metroid", &serde_json::json!({ "action": "downloaded" })));
}
