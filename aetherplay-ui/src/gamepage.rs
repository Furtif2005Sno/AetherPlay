//! Game page (v0.8.21 GameDetails converted to Slint, ui/game.slint).
//! Rows: 0 actions (Jouer, Télécharger, À jouer, En cours, Statut, Note,
//! Difficulté), 1 "Jouer à distance" / "Émulateur pour ce jeu", 2 tabs,
//! 3 tab content (scrolls). LB / RB switch tabs, LT / RT the game.

use super::*;
use crate::settings::{call, Pick};
use serde_json::json;

pub const TABS: i32 = 6;
const STEP: f32 = 180.0;

#[derive(Clone)]
pub enum GPick {
    Status(Option<&'static str>),
    Rating(i64),
    Difficulty(i64),
    FileDownload(usize),
    FileDelete(usize),
    FileDeleteYes(usize),
    SaveDownload(usize),
    SaveFavorite(usize),
    SavePublic(usize),
    SaveDelete(usize),
    SaveDeleteYes(usize),
}

/// Where the game was opened from (for previous / next).
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Src {
    #[default]
    None,
    Cont,
    Recent,
    Search,
    Platform,
}

#[derive(Default)]
pub struct State {
    pub row: i32,
    /// Focused file / save card (row 3, tabs Fichiers and Sauvegardes).
    pub item: usize,
    pub tab: i32,
    pub scroll: f32,
    pub content: f32,
    pub view: f32,
    pub src: Src,
    /// Bumped whenever the shown data changes (rebuilds the view).
    pub rev: u64,
    pub key: String,
    /// Controls layout per game (None: not known for sure), from the engine.
    pub controls: HashMap<u64, Option<Value>>,
    /// Version choice per game (None: its emulator has one version only),
    /// from the engine: `{ name, nightly }`.
    pub channel: HashMap<u64, Option<Value>>,
    /// "Commandes" opened by hand.
    pub controls_open: bool,
    /// Game whose launch-time controls were closed (B): not shown again
    /// for that launch.
    pub controls_dismissed: u64,
}

const STATUSES: [(&str, &str); 5] = [
    ("incomplete", "Inachevé"),
    ("finished", "Terminé"),
    ("completed_100", "Complété à 100 %"),
    ("retired", "Abandonné"),
    ("never_playing", "Ne jouera jamais"),
];

fn status_label(s: &Option<String>) -> String {
    s.as_deref().and_then(|s| STATUSES.iter().find(|(k, _)| *k == s)).map(|(_, l)| l.to_string()).unwrap_or("—".into())
}

fn score(v: i64) -> String {
    if v > 0 { format!("{v}/10") } else { "—".into() }
}

/// The controller map of a layout from the engine (`controls_layout`).
pub fn controls_view(c: &Value, title: &str, auto: bool) -> ControlsView {
    let item = |ctl: &str| -> Option<CtlItem> {
        let label = c["items"].as_array()?.iter().find(|i| i["ctl"] == ctl)?["label"].as_str()?.to_string();
        let plain = slint::Color::default();
        let (key, tint) = match ctl {
            "a" => ("A", slint::Color::from_rgb_u8(0x5f, 0xbf, 0x4f)),
            "b" => ("B", slint::Color::from_rgb_u8(0xe2, 0x4b, 0x4a)),
            "x" => ("X", slint::Color::from_rgb_u8(0x37, 0x8a, 0xdd)),
            "y" => ("Y", slint::Color::from_rgb_u8(0xef, 0x9f, 0x27)),
            "lb" => ("LB", plain),
            "rb" => ("RB", plain),
            "lt" => ("LT", plain),
            "rt" => ("RT", plain),
            "ls" => ("Stick G", plain),
            "rs" => ("Stick D", plain),
            "l3" => ("Clic G", plain),
            "r3" => ("Clic D", plain),
            "dpad" => ("Croix", plain),
            "back" => ("Back", plain),
            _ => ("Start", plain),
        };
        Some(CtlItem { key: key.into(), label: label.into(), tint: tint.into() })
    };
    let side = |keys: &[&str]| ModelRc::new(VecModel::from(keys.iter().filter_map(|k| item(k)).collect::<Vec<_>>()));
    ControlsView {
        title: title.into(),
        emulator: c["emulator"].as_str().unwrap_or_default().into(),
        left: side(&["lt", "lb", "ls", "l3", "dpad", "back"]),
        right: side(&["rt", "rb", "y", "x", "b", "a", "rs", "r3", "start"]),
        auto,
    }
}

impl App {
    /// The open game's controls are known.
    pub fn has_controls(&self) -> bool {
        self.game.as_ref().and_then(|d| self.gp.controls.get(&d.game.id)).is_some_and(|c| c.is_some())
    }

    /// Controls shown by themselves: the launching game is on screen and
    /// still getting ready.
    fn controls_auto(&self) -> Option<u64> {
        let l = &self.launch;
        let here = self.screen == Screen::Game && self.game.as_ref().is_some_and(|d| d.game.id == l.rom_id);
        let ready = l.active && !l.running && !l.exited && l.error.is_empty();
        (self.set.prefs.launch_controls && here && ready && self.gp.controls_dismissed != l.rom_id && self.has_controls())
            .then_some(l.rom_id)
    }

    pub fn controls_visible(&self) -> bool {
        (self.gp.controls_open && self.has_controls()) || self.controls_auto().is_some()
    }

    pub fn controls_close(&mut self) {
        if let Some(id) = self.controls_auto() {
            self.gp.controls_dismissed = id;
        }
        self.gp.controls_open = false;
        self.render_controls();
    }

    /// Controller / keyboard while the controls are shown: B or A closes.
    pub fn controls_action(&mut self, a: Action) -> bool {
        if !self.controls_visible() {
            return false;
        }
        if matches!(a, Action::B | Action::A | Action::Start) {
            self.controls_close();
        }
        true
    }

    pub fn render_controls(&self) {
        let show = self.controls_visible();
        self.ui.set_controls_show(show);
        let Some(d) = self.game.as_ref() else { return };
        let Some(Some(c)) = self.gp.controls.get(&d.game.id) else { return };
        let view = controls_view(c, &d.game.name, self.controls_auto().is_some() && !self.gp.controls_open);
        self.ui.set_controls_view(view);
    }

    fn gp_list(&self, src: Src) -> Vec<Option<Game>> {
        match src {
            Src::None => vec![],
            Src::Cont => self.cont.iter().cloned().map(Some).collect(),
            Src::Recent => self.recent.iter().cloned().map(Some).collect(),
            Src::Search => self.search_results.iter().cloned().map(Some).collect(),
            Src::Platform => self.games.clone(),
        }
    }

    /// The list the game is being opened from (called before the push).
    pub fn gp_source(&self, id: u64) -> Src {
        let candidates: &[Src] = match self.screen {
            Screen::Platform => &[Src::Platform],
            Screen::Search => &[Src::Search],
            Screen::Home if self.home_row == 2 => &[Src::Recent, Src::Cont],
            Screen::Home => &[Src::Cont, Src::Recent],
            Screen::Game => &[self.gp.src],
            _ => &[],
        };
        candidates
            .iter()
            .copied()
            .find(|s| self.gp_list(*s).iter().any(|g| g.as_ref().is_some_and(|g| g.id == id)))
            .unwrap_or(Src::None)
    }

    fn gp_neighbor(&self, d: i32) -> Option<Game> {
        let id = self.game.as_ref()?.game.id;
        let list = self.gp_list(self.gp.src);
        let i = list.iter().position(|g| g.as_ref().is_some_and(|g| g.id == id))? as i32 + d;
        list.get(usize::try_from(i).ok()?).cloned().flatten()
    }

    pub fn gp_nav(&mut self, d: i32) {
        if let Some(g) = self.gp_neighbor(d) {
            self.load_game(g);
            if self.gp.src == Src::Platform {
                // Keep the grid's focus in step so Back lands on it.
                if let Some(i) = self.games.iter().position(|x| x.as_ref().is_some_and(|x| Some(x.id) == self.game.as_ref().map(|d| d.game.id))) {
                    self.games_focus = i;
                }
            }
        }
    }

    pub fn gp_reset(&mut self) {
        self.gp.row = 0;
        self.gp.tab = 0;
        self.gp.scroll = 0.0;
        self.game_focus = 0;
        self.gp.rev += 1;
    }

    fn gp_remote(&self) -> bool {
        let slug = self.game.as_ref().map(|d| d.game.platform_slug.clone()).unwrap_or_default();
        self.soc.net_support.get(&slug).is_some_and(|s| s.is_some())
    }

    /// The open game's emulator has a stable and a nightly build:
    /// (its name, the nightly is used).
    pub fn gp_channel(&self) -> Option<(String, bool)> {
        let c = self.game.as_ref().and_then(|d| self.gp.channel.get(&d.game.id))?.as_ref()?;
        Some((c["name"].as_str().unwrap_or_default().to_string(), c["nightly"].as_bool().unwrap_or(false)))
    }

    /// Asks the engine whether the open game can choose its emulator's version.
    pub fn channel_fetch(&mut self, force: bool) {
        let Some((id, slug)) = self.game.as_ref().map(|d| (d.game.id, d.game.platform_slug.clone())) else { return };
        if (!force && self.gp.channel.contains_key(&id)) || !self.engine_ok {
            return;
        }
        call("game_channel", json!({ "romId": id, "platform": slug }), move |app, r| {
            app.gp.channel.insert(id, r.ok().filter(|v| !v.is_null()));
            app.gp.rev += 1;
            app.render();
        });
    }

    /// Stable <-> nightly for the open game.
    fn channel_toggle(&mut self) {
        let Some(id) = self.game.as_ref().map(|d| d.game.id) else { return };
        let Some((name, nightly)) = self.gp_channel() else { return };
        let channel = if nightly { "stable" } else { "nightly" };
        call("set_game_channel", json!({ "romId": id, "channel": channel }), move |app, r| match r {
            Ok(_) => {
                let label = if nightly { "stable" } else { "nightly" };
                app.notify(&format!("{name} {label}"), "Ce jeu se lancera avec cette version.", 0);
                app.channel_fetch(true);
            }
            Err(e) => app.notify("Version de l'émulateur", &e, 1),
        });
    }

    fn row_len(&self, row: i32) -> i32 {
        match row {
            0 => 7,
            1 => 1 + self.gp_remote() as i32 + self.has_controls() as i32 + self.gp_channel().is_some() as i32,
            _ => 1,
        }
    }

    fn max_scroll(&self) -> f32 {
        (self.gp.content - self.gp.view).max(0.0)
    }

    pub fn gp_wheel(&mut self, dy: f32) {
        self.gp.scroll = (self.gp.scroll - dy).clamp(0.0, self.max_scroll());
    }

    pub fn gp_metrics(&mut self, content: f32, view: f32) {
        self.gp.content = content;
        self.gp.view = view;
        self.gp.scroll = self.gp.scroll.min(self.max_scroll());
    }

    pub fn gp_tab(&mut self, t: i32) {
        let t = t.clamp(0, TABS - 1);
        if t != self.gp.tab {
            self.gp.tab = t;
            self.gp.scroll = 0.0;
            self.gp.item = 0;
        }
    }

    /// Cards that take the focus in the current tab: (count, first y, pitch, height).
    fn cards(&self) -> Option<(usize, f32, f32, f32)> {
        let e = &self.game.as_ref()?.extra;
        match self.gp.tab {
            1 => Some((e.files.len(), if e.folder.0.is_empty() { 0.0 } else { 92.0 }, 104.0, 92.0)),
            4 => Some((e.saves.len(), 0.0, 86.0, 74.0)),
            _ => None,
        }
        .filter(|c| c.0 > 0)
    }

    fn show_item(&mut self) {
        if let Some((_, y0, pitch, h)) = self.cards() {
            let y = y0 + self.gp.item as f32 * pitch;
            self.gp.scroll = keep_visible(self.gp.scroll, y, h, self.gp.view, self.max_scroll(), 16.0);
        }
    }

    pub fn gp_item_clicked(&mut self, i: i32) {
        self.zone = 1;
        self.gp.row = 3;
        self.gp.item = i.max(0) as usize;
        self.item_menu();
    }

    pub fn gp_item_hovered(&mut self, i: i32) {
        if self.last_nav.elapsed() > std::time::Duration::from_millis(450) {
            self.zone = 1;
            self.gp.row = 3;
            self.gp.item = i.max(0) as usize;
        }
    }

    /// Actions of the focused file / save (v0.8.21 file and save rows).
    fn item_menu(&mut self) {
        let Some(d) = self.game.as_ref() else { return };
        let i = self.gp.item;
        match self.gp.tab {
            1 => {
                let Some((_, name)) = d.extra.file_meta.get(i).cloned() else { return };
                let items = vec![
                    ("Télécharger dans Téléchargements\\AetherPlay".to_string(), Pick::Game(GPick::FileDownload(i))),
                    ("Supprimer du serveur…".to_string(), Pick::Game(GPick::FileDelete(i))),
                ];
                self.open_picker(&name, items, 0);
            }
            4 => {
                let Some(m) = d.extra.save_meta.get(i).cloned() else { return };
                let what = if m.state { "l'état" } else { "la sauvegarde" };
                let items = vec![
                    ("Télécharger dans Téléchargements\\AetherPlay".to_string(), Pick::Game(GPick::SaveDownload(i))),
                    (if m.favorite { "★  Retirer des favoris".to_string() } else { "☆  Ajouter aux favoris".to_string() }, Pick::Game(GPick::SaveFavorite(i))),
                    (
                        if m.public { "Rendre privée (visible par toi seul)".to_string() } else { "Rendre publique (visible par les autres joueurs)".to_string() },
                        Pick::Game(GPick::SavePublic(i)),
                    ),
                    (format!("Supprimer {what} du serveur…"), Pick::Game(GPick::SaveDelete(i))),
                ];
                self.open_picker(&m.name, items, 0);
            }
            _ => {}
        }
    }

    /// Details again after a change on the server (keeps tab and focus).
    fn reload_detail(&mut self) {
        let Some(id) = self.game.as_ref().map(|d| d.game.id) else { return };
        let Some(api) = api() else { return };
        rt().spawn(async move {
            let res = api.detail(id).await;
            post(move |app| {
                if let Ok(mut d) = res
                    && let Some(cur) = app.game.as_ref().filter(|c| c.game.id == id)
                {
                    if d.game.platform_name.is_empty() {
                        d.game.platform_name = cur.game.platform_name.clone();
                    }
                    app.game = Some(d);
                    let n = app.cards().map(|c| c.0).unwrap_or(0);
                    app.gp.item = app.gp.item.min(n.saturating_sub(1));
                    app.gp.rev += 1;
                }
            });
        });
    }

    fn download(&mut self, url: Option<String>, name: String) {
        let Some(url) = url else { return };
        let Some(api) = api() else { return };
        self.notify("Téléchargement", &format!("{name}…"), 0);
        rt().spawn(async move {
            let r = api.download_to(&url, &name).await;
            post(move |app| match r {
                Ok(p) => app.notify("Téléchargé", &p.display().to_string(), 5),
                Err(e) => app.notify(&format!("{name} : téléchargement impossible"), &e, 1),
            });
        });
    }

    fn server_change(&mut self, title: &'static str, job: impl std::future::Future<Output = Result<(), String>> + Send + 'static) {
        rt().spawn(async move {
            let r = job.await;
            post(move |app| {
                match r {
                    Ok(()) => app.notify(title, "Fait.", 0),
                    Err(e) => app.notify(title, &e, 1),
                }
                app.reload_detail();
            });
        });
    }

    /// Controller / keyboard on the game page. Returns false if not handled.
    pub fn gp_action(&mut self, a: Action) -> bool {
        if self.gp.row == 3 && let Some((n, ..)) = self.cards() {
            match a {
                Action::Down => {
                    self.gp.item = (self.gp.item + 1).min(n - 1);
                    self.show_item();
                    return true;
                }
                Action::Up if self.gp.item > 0 => {
                    self.gp.item -= 1;
                    self.show_item();
                    return true;
                }
                Action::Up => {
                    self.gp.row = 2;
                    self.gp.scroll = 0.0;
                    return true;
                }
                Action::A | Action::X => {
                    self.item_menu();
                    return true;
                }
                _ => {}
            }
        }
        let g = &mut self.gp;
        match a {
            Action::Lb => self.gp_tab(self.gp.tab - 1),
            Action::Rb => self.gp_tab(self.gp.tab + 1),
            Action::Lt => self.gp_nav(-1),
            Action::Rt => self.gp_nav(1),
            Action::Left | Action::Right => {
                let d = if a == Action::Left { -1 } else { 1 };
                if g.row >= 2 {
                    self.gp_tab(self.gp.tab + d);
                } else {
                    let n = self.row_len(self.gp.row);
                    self.game_focus = (self.game_focus + d).clamp(0, n - 1);
                }
            }
            Action::Down => match g.row {
                0 | 1 => {
                    g.row += 1;
                    self.game_focus = if self.gp.row == 1 { 0 } else { self.game_focus };
                    if self.gp.row == 2 {
                        self.game_focus = 0;
                    }
                }
                2 => g.row = 3,
                _ => g.scroll = (g.scroll + STEP).min((g.content - g.view).max(0.0)),
            },
            Action::Up => match g.row {
                3 if g.scroll > 0.5 => g.scroll = (g.scroll - STEP).max(0.0),
                3 | 2 => {
                    g.row -= 1;
                    if self.gp.row == 1 {
                        self.game_focus = 0;
                    }
                }
                1 => {
                    g.row = 0;
                    self.game_focus = 0;
                }
                _ => return false,
            },
            Action::A => match g.row {
                0 | 1 => self.gp_activate(self.gp.row, self.game_focus),
                2 => g.row = 3,
                _ => {}
            },
            _ => return false,
        }
        true
    }

    pub fn gp_clicked(&mut self, row: i32, i: i32) {
        self.zone = 1;
        self.gp.row = row;
        self.game_focus = i;
        self.gp_activate(row, i);
    }

    pub fn gp_hovered(&mut self, row: i32, i: i32) {
        if self.last_nav.elapsed() > std::time::Duration::from_millis(450) {
            self.zone = 1;
            self.gp.row = row;
            self.game_focus = i;
        }
    }

    fn gp_activate(&mut self, row: i32, i: i32) {
        let Some(e) = self.game.as_ref().map(|d| d.extra.clone()) else { return };
        match (row, i) {
            (0, 0) => self.play(),
            (0, 1) => {
                if let Some(id) = self.game.as_ref().map(|d| d.game.id) {
                    self.dl_button(id);
                }
            }
            (0, 2) => self.set_props(json!({ "backlogged": !e.backlogged })),
            (0, 3) => self.set_props(json!({ "now_playing": !e.now_playing })),
            (0, 4) => {
                let mut items = vec![(format!("{}  Aucun", if e.status.is_none() { "●" } else { "○" }), Pick::Game(GPick::Status(None)))];
                for (k, l) in STATUSES {
                    items.push((format!("{}  {l}", if e.status.as_deref() == Some(k) { "●" } else { "○" }), Pick::Game(GPick::Status(Some(k)))));
                }
                let f = e.status.as_deref().and_then(|s| STATUSES.iter().position(|(k, _)| *k == s)).map(|p| p + 1).unwrap_or(0);
                self.open_picker("Statut", items, f);
            }
            (0, 5) | (0, 6) => {
                let rating = i == 5;
                let cur = if rating { e.rating } else { e.difficulty };
                let items = (0..=10)
                    .map(|v| {
                        let label = if v == 0 {
                            "Aucune".to_string()
                        } else if rating {
                            format!("{}{}  {v}/10", "★".repeat(v as usize / 2), if v % 2 == 1 { "½" } else { "" })
                        } else {
                            format!("{v}/10")
                        };
                        (format!("{}  {label}", if v == cur { "●" } else { "○" }), Pick::Game(if rating { GPick::Rating(v) } else { GPick::Difficulty(v) }))
                    })
                    .collect();
                self.open_picker(if rating { "Note" } else { "Difficulté" }, items, cur.clamp(0, 10) as usize);
            }
            (1, 0) if self.gp_remote() => self.remote_menu(),
            (1, i) if i == self.gp_remote() as i32 => self.game_options(),
            (1, i) if self.gp_channel().is_some() && i == 1 + self.gp_remote() as i32 + self.has_controls() as i32 => {
                self.channel_toggle()
            }
            (1, _) => {
                self.gp.controls_open = true;
                self.render_controls();
            }
            _ => {}
        }
    }

    pub fn game_pick(&mut self, p: GPick) {
        self.set.picker = None;
        match p {
            GPick::Status(s) => self.set_props(json!({ "status": s })),
            GPick::Rating(v) => self.set_props(json!({ "rating": v })),
            GPick::Difficulty(v) => self.set_props(json!({ "difficulty": v })),
            GPick::FileDownload(i) => {
                let Some(d) = self.game.as_ref() else { return };
                let Some((fid, name)) = d.extra.file_meta.get(i).cloned() else { return };
                let url = api().and_then(|a| a.file_url(d.game.id, fid, &name));
                self.download(url, name);
            }
            GPick::FileDelete(i) | GPick::SaveDelete(i) => {
                let Some(d) = self.game.as_ref() else { return };
                let (name, yes) = match p {
                    GPick::FileDelete(_) => (d.extra.file_meta.get(i).map(|m| m.1.clone()), GPick::FileDeleteYes(i)),
                    _ => (d.extra.save_meta.get(i).map(|m| m.name.clone()), GPick::SaveDeleteYes(i)),
                };
                let Some(name) = name else { return };
                let items = vec![
                    ("Annuler".to_string(), Pick::Nothing),
                    ("Oui, supprimer définitivement du serveur".to_string(), Pick::Game(yes)),
                ];
                self.open_picker(&format!("Supprimer « {name} » ? C'est définitif."), items, 0);
            }
            GPick::FileDeleteYes(i) => {
                let Some(d) = self.game.as_ref() else { return };
                let (Some((fid, _)), Some(api)) = (d.extra.file_meta.get(i).cloned(), api()) else { return };
                let rom = d.game.id;
                self.server_change("Fichier supprimé du serveur", async move { api.delete_file(rom, fid).await });
            }
            GPick::SaveDownload(i) => {
                let Some(m) = self.game.as_ref().and_then(|d| d.extra.save_meta.get(i).cloned()) else { return };
                self.download(m.download.clone(), m.name.clone());
            }
            GPick::SaveFavorite(i) | GPick::SavePublic(i) | GPick::SaveDeleteYes(i) => {
                let (Some(m), Some(api)) = (self.game.as_ref().and_then(|d| d.extra.save_meta.get(i).cloned()), api()) else { return };
                match p {
                    GPick::SaveFavorite(_) => self.server_change("Favori", async move { api.save_flag(&m, Some(!m.favorite), None).await }),
                    GPick::SavePublic(_) => self.server_change("Visibilité", async move { api.save_flag(&m, None, Some(!m.public)).await }),
                    _ => self.server_change("Supprimé du serveur", async move { api.delete_save(&m).await }),
                }
            }
        }
    }

    /// Optimistic change of the user's props, sent to RomM.
    fn set_props(&mut self, data: Value) {
        let Some(d) = self.game.as_mut() else { return };
        let before = d.extra.clone();
        let e = &mut d.extra;
        if let Some(v) = data.get("status") {
            e.status = v.as_str().map(str::to_owned);
        }
        if let Some(v) = data["rating"].as_i64() {
            e.rating = v;
        }
        if let Some(v) = data["difficulty"].as_i64() {
            e.difficulty = v;
        }
        if let Some(v) = data["backlogged"].as_bool() {
            e.backlogged = v;
        }
        if let Some(v) = data["now_playing"].as_bool() {
            e.now_playing = v;
        }
        let id = d.game.id;
        self.gp.rev += 1;
        let Some(api) = api() else { return };
        rt().spawn(async move {
            let r = api.rom_props(id, data).await;
            post(move |app| {
                if let Err(err) = r {
                    if let Some(d) = app.game.as_mut().filter(|d| d.game.id == id) {
                        d.extra = before;
                        app.gp.rev += 1;
                    }
                    app.notify("Jeu", &format!("Modification refusée par le serveur : {err}"), 1);
                }
            });
        });
    }

    pub fn render_game(&mut self) {
        let ui = self.ui.clone_strong();
        ui.set_gp_row(self.gp.row);
        ui.set_gp_tab(self.gp.tab);
        ui.set_gp_item(self.gp.item as i32);
        ui.set_gp_scroll(self.gp.scroll);
        let Some(d) = self.game.as_ref() else { return };
        let (game, extra) = (d.game.clone(), d.extra.clone());
        let cover_url = d.cover_large.clone().or(d.game.cover.clone());
        let summary = d.summary.clone();
        let cover = self.image(&cover_url, (600, 900));
        let shots: Vec<Option<slint::Image>> = extra.shots.iter().map(|u| self.image(&Some(u.clone()), (480, 270))).collect();
        let plat = self.platforms.iter().find(|p| p.slug == game.platform_slug).cloned();
        let icon = plat.as_ref().and_then(|p| self.icon(p));
        let (prev, next) = (self.gp_neighbor(-1).is_some(), self.gp_neighbor(1).is_some());
        let remote = self.gp_remote();
        let has_controls = self.has_controls();
        let channel = self.gp_channel().map(|(n, nightly)| format!("{n} : {}", if nightly { "Nightly" } else { "Stable" })).unwrap_or_default();
        let loaded_shots = shots.iter().filter(|s| s.is_some()).count();
        let key = format!("{}:{}:{}:{}:{}:{}{}{}", game.id, self.gp.rev, extra.loaded, cover.is_some(), loaded_shots, icon.is_some() as u8, prev as u8, next as u8 + 2 * remote as u8 + 4 * has_controls as u8) + &channel;
        if key == self.gp.key {
            return;
        }
        self.gp.key = key;
        let ss = |v: &Vec<String>| ModelRc::new(VecModel::from(v.iter().map(|s| SharedString::from(s.as_str())).collect::<Vec<_>>()));
        let files = |v: &Vec<(String, String, String, i32)>| {
            ModelRc::new(VecModel::from(
                v.iter().map(|(n, r, s, k)| GFile { name: n.into(), size: r.into(), sub: s.into(), kind: *k }).collect::<Vec<_>>(),
            ))
        };
        let view = GameView {
            title: game.name.clone().into(),
            platform: game.platform_name.clone().into(),
            has_plat_icon: icon.is_some(),
            plat_icon: icon.unwrap_or_default(),
            date: extra.date.clone().into(),
            verified: extra.verified,
            chips: ModelRc::new(VecModel::from(extra.chips.iter().map(|(t, k)| GChip { text: t.into(), kind: *k }).collect::<Vec<_>>())),
            summary: summary.into(),
            last_played: extra.last_played.clone().into(),
            players: extra.players.clone().into(),
            ages: ss(&extra.ages),
            groups: ModelRc::new(VecModel::from(
                extra.groups.iter().map(|(t, items)| GGroup { title: t.into(), items: ss(items) }).collect::<Vec<_>>(),
            )),
            shots: ModelRc::new(VecModel::from(shots.into_iter().flatten().collect::<Vec<_>>())),
            files: files(&extra.files),
            folder_name: extra.folder.0.clone().into(),
            folder_info: extra.folder.1.clone().into(),
            folder_path: extra.folder.2.clone().into(),
            notes: files(&extra.notes),
            saves: files(&extra.saves),
            meta: ModelRc::new(VecModel::from(extra.meta.iter().map(|(k, v)| GKV { k: k.into(), v: v.into() }).collect::<Vec<_>>())),
            status: status_label(&extra.status).into(),
            rating: score(extra.rating).into(),
            difficulty: score(extra.difficulty).into(),
            backlog: extra.backlogged,
            now_playing: extra.now_playing,
            loading: !extra.loaded,
            has_prev: prev,
            has_next: next,
            remote,
            has_controls,
            channel: channel.into(),
            has_cover: cover.is_some(),
            cover: cover.unwrap_or_default(),
        };
        ui.set_game_view(view);
    }
}
