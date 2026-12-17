//! Mii editor (Switch): opened from Réglages › Switch. The engine reads and
//! writes the emulators' Mii database and draws the Miis with the user's
//! own firmware; here the list, the categories and the controller.
//!
//! Zones: 0 the Miis (first line: new Mii), 1 the categories, 2 the
//! settings of the category. LB / RB change category, Y saves.

use super::*;
use base64::Engine as _;
use serde_json::json;
use slint::{Color, Image, Rgba8Pixel, SharedPixelBuffer};

#[derive(Clone, Copy, PartialEq)]
enum Pal {
    Common,
    Skin,
    Favorite,
}

#[derive(Clone, Copy)]
enum K {
    Shape(&'static str, usize),
    Color(&'static str, Pal),
    Slider(&'static str, u8),
    Choice(&'static str, &'static [&'static str]),
    Name,
}

/// Category, then its settings.
const CATS: &[(&str, &[(&str, K)])] = &[
    ("Profil", &[
        ("NOM", K::Name),
        ("GENRE", K::Choice("gender", &["Homme", "Femme"])),
        ("COULEUR PRÉFÉRÉE", K::Color("favorite_color", Pal::Favorite)),
        ("TAILLE", K::Slider("height", 127)),
        ("CORPULENCE", K::Slider("build", 127)),
    ]),
    ("Visage", &[
        ("FORME", K::Shape("faceline_type", 12)),
        ("TEINT", K::Color("faceline_color", Pal::Skin)),
        ("RIDES", K::Slider("faceline_wrinkle", 11)),
        ("MAQUILLAGE", K::Slider("faceline_make", 11)),
    ]),
    ("Coiffure", &[
        ("COIFFURE", K::Shape("hair_type", 132)),
        ("COULEUR", K::Color("hair_color", Pal::Common)),
        ("SENS", K::Choice("hair_flip", &["Normal", "Inversé"])),
    ]),
    ("Sourcils", &[
        ("FORME", K::Shape("eyebrow_type", 24)),
        ("COULEUR", K::Color("eyebrow_color", Pal::Common)),
        ("HAUTEUR", K::Slider("eyebrow_y", 15)),
        ("ÉCART", K::Slider("eyebrow_x", 12)),
        ("TAILLE", K::Slider("eyebrow_scale", 8)),
        ("ÉPAISSEUR", K::Slider("eyebrow_aspect", 6)),
        ("INCLINAISON", K::Slider("eyebrow_rotate", 11)),
    ]),
    ("Yeux", &[
        ("FORME", K::Shape("eye_type", 60)),
        ("COULEUR", K::Color("eye_color", Pal::Common)),
        ("HAUTEUR", K::Slider("eye_y", 18)),
        ("ÉCART", K::Slider("eye_x", 12)),
        ("TAILLE", K::Slider("eye_scale", 7)),
        ("ÉPAISSEUR", K::Slider("eye_aspect", 6)),
        ("INCLINAISON", K::Slider("eye_rotate", 7)),
    ]),
    ("Nez", &[
        ("FORME", K::Shape("nose_type", 18)),
        ("HAUTEUR", K::Slider("nose_y", 18)),
        ("TAILLE", K::Slider("nose_scale", 8)),
    ]),
    ("Bouche", &[
        ("FORME", K::Shape("mouth_type", 36)),
        ("COULEUR", K::Color("mouth_color", Pal::Common)),
        ("HAUTEUR", K::Slider("mouth_y", 18)),
        ("TAILLE", K::Slider("mouth_scale", 8)),
        ("ÉPAISSEUR", K::Slider("mouth_aspect", 6)),
    ]),
    ("Pilosité", &[
        ("BARBE", K::Shape("beard_type", 6)),
        ("MOUSTACHE", K::Shape("mustache_type", 6)),
        ("COULEUR", K::Color("beard_color", Pal::Common)),
        ("HAUTEUR DE LA MOUSTACHE", K::Slider("mustache_y", 16)),
        ("TAILLE DE LA MOUSTACHE", K::Slider("mustache_scale", 8)),
    ]),
    ("Lunettes", &[
        ("MONTURE", K::Shape("glass_type", 20)),
        ("COULEUR", K::Color("glass_color", Pal::Common)),
        ("HAUTEUR", K::Slider("glass_y", 20)),
        ("TAILLE", K::Slider("glass_scale", 7)),
    ]),
    ("Grain de beauté", &[
        ("GRAIN DE BEAUTÉ", K::Choice("mole_type", &["Aucun", "Oui"])),
        ("POSITION HORIZONTALE", K::Slider("mole_x", 16)),
        ("POSITION VERTICALE", K::Slider("mole_y", 30)),
        ("TAILLE", K::Slider("mole_scale", 8)),
    ]),
];

const SHAPE_COLS: usize = 6;
const SHAPE_PITCH: f32 = 70.0;
const COLOR_PITCH: f32 = 40.0;
const HEAD: f32 = 28.0;
const GAP: f32 = 18.0;
const LIST_PITCH: f32 = 76.0;
const THUMB: u64 = 96;
const PREVIEW: u64 = 420;
const NAME_MAX: usize = 10;
/// Camera framings of the renderer (units seen, lowest unit): head, chest,
/// whole Mii. Same values as the engine's VIEWS.
const VIEWS: [(f32, f32); 3] = [(100.0, -12.0), (140.0, -60.0), (192.0, -118.0)];
/// How long the camera glides from one framing to the next.
const CAM_MS: u64 = 420;

enum Confirm {
    Delete(usize),
    Quit,
}

#[derive(Default)]
pub struct State {
    pub open: bool,
    loaded: bool,
    miis: Vec<Value>,
    dirty: Vec<bool>,
    deleted: Vec<Value>,
    emulators: Vec<String>,
    palette: HashMap<&'static str, Vec<Color>>,
    list_focus: usize,
    sel: Option<usize>,
    zone: i32,
    cat: usize,
    row: usize,
    rows_scroll: f32,
    list_scroll: f32,
    /// Drawings by the Mii's JSON (and size).
    heads: HashMap<String, Image>,
    /// Thumbnails of a field: (Mii JSON they were drawn from, images).
    thumbs: HashMap<&'static str, (String, Vec<Image>)>,
    pending: std::collections::HashSet<String>,
    notice: String,
    error: String,
    confirm: Option<Confirm>,
    saving: bool,
    /// A RomM transfer is under way.
    romm_busy: bool,
    /// Head turn of the preview, in degrees.
    yaw: i32,
    /// On-screen keyboard open: the focused key.
    kb: Option<usize>,
    kb_shift: bool,
    /// Shape or colour under the cursor of a grid, not chosen yet:
    /// (category, setting, value). A chooses it; leaving the setting drops it.
    cursor: Option<(usize, usize, usize)>,
    /// Camera: 0 head, 1 chest, 2 whole Mii.
    cam: usize,
    /// Camera shown while it glides to `cam`: (from, glide over).
    cam_from: Option<(usize, bool)>,
    /// Category the camera was last set for (it follows the category).
    cam_cat: Option<usize>,
    /// Preview being dragged: (yaw when the drag began).
    drag_yaw: Option<i32>,
    /// The mouse was used last (clickable buttons shown, no focus frames).
    pub mouse: bool,
    cursor_at: (i32, i32),
    /// Changes that can be undone: (Mii, field, value before).
    undo: Vec<(usize, String, Value)>,
}

/// Cache key of a drawing: the name is not drawn.
fn key(m: &Value, size: u64, yaw: i32, cam: usize) -> String {
    let mut m = m.clone();
    m["name"] = json!("");
    format!("{size}:{yaw}:{cam}:{m}")
}

/// Where the cursor is on the screen (Windows), to notice the mouse moving.
fn cursor_pos() -> Option<(i32, i32)> {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct Point {
            x: i32,
            y: i32,
        }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetCursorPos(p: *mut Point) -> i32;
        }
        let mut p = Point { x: 0, y: 0 };
        // SAFETY: writes into the local point only.
        if unsafe { GetCursorPos(&mut p) } != 0 {
            return Some((p.x, p.y));
        }
    }
    None
}

/// On-screen keyboard for the name: rows of 10 keys, then Maj, Espace,
/// Effacer, OK. (label, row, column, width in keys)
fn keyboard(shift: bool) -> Vec<(String, i32, f32, f32)> {
    let rows = ["1234567890", "azertyuiop", "qsdfghjklm", "wxcvbn,.-'", "éèàçùêâîô!"];
    let mut v = Vec::new();
    for (r, row) in rows.iter().enumerate() {
        for (c, ch) in row.chars().enumerate() {
            let l = if shift { ch.to_uppercase().to_string() } else { ch.to_string() };
            v.push((l, r as i32, c as f32, 1.0));
        }
    }
    for (l, c, w) in [("Maj", 0.0, 2.0), ("Espace", 2.0, 4.0), ("Effacer", 6.0, 2.0), ("OK", 8.0, 2.0)] {
        v.push((l.to_string(), 5, c, w));
    }
    v
}

fn decode(b64: &str) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
    images::decode(&bytes, 1024, 1024).ok()
}

fn call(name: &'static str, args: Value, then: impl FnOnce(&mut App, Result<Value, String>) + Send + 'static) {
    rt().spawn(async move {
        let r = engine::call(name, args).await;
        post(move |app| then(app, r));
    });
}

impl App {
    pub fn mii_open(&mut self) {
        Self::mii_watch_mouse();
        let m = &mut self.mii;
        m.open = true;
        m.zone = 0;
        m.confirm = None;
        m.notice.clear();
        m.error.clear();
        if m.loaded && !m.miis.is_empty() {
            return;
        }
        m.notice = "Chargement des Mii…".into();
        self.mii_load(0);
    }

    /// The Miis from the engine; tried again a few times while it starts.
    fn mii_load(&mut self, attempt: u32) {
        call("mii_list", json!({}), move |app, r| {
            if r.is_err() && attempt < 5 && app.mii.open {
                rt().spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                    post(move |app| app.mii_load(attempt + 1));
                });
                return;
            }
            let m = &mut app.mii;
            m.notice.clear();
            match r {
                Ok(v) => {
                    m.loaded = true;
                    m.miis = v["miis"].as_array().cloned().unwrap_or_default();
                    m.dirty = vec![false; m.miis.len()];
                    m.deleted.clear();
                    m.emulators = v["emulators"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_owned)).collect();
                    m.error = v["error"].as_str().unwrap_or_default().to_string();
                    for (k, n) in [("common", "common"), ("skin", "skin"), ("favorite", "favorite")] {
                        let cols = v["palette"][n]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|c| u32::from_str_radix(c.as_str()?.trim_start_matches('#'), 16).ok())
                            .map(|c| Color::from_rgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8))
                            .collect();
                        m.palette.insert(k, cols);
                    }
                }
                Err(e) => m.error = e,
            }
        });
    }

    /// While the editor is open, a moving mouse switches to mouse mode.
    fn mii_watch_mouse() {
        slint::Timer::single_shot(std::time::Duration::from_millis(150), || {
            post(|app| {
                if !app.mii.open {
                    return;
                }
                if let Some(p) = cursor_pos() {
                    let (a, b) = app.mii.cursor_at;
                    if (a, b) != (0, 0) && ((p.0 - a).abs() > 3 || (p.1 - b).abs() > 3) {
                        app.mii.mouse = true;
                    }
                    app.mii.cursor_at = p;
                }
                Self::mii_watch_mouse();
            });
        });
    }

    /// A click in the editor: mouse mode.
    pub fn mii_clicked(&mut self) {
        self.mii.mouse = true;
    }

    /// Camera to framing `c`: the picture shown glides there, then the new
    /// drawing takes its place.
    pub fn mii_cam(&mut self, c: usize) {
        let c = c.min(2);
        if c == self.mii.cam || self.mii.sel.is_none() {
            return;
        }
        let from = self.mii.cam_from.map(|(f, _)| f).unwrap_or(self.mii.cam);
        self.mii.cam = c;
        if from == c {
            self.mii.cam_from = None;
            return;
        }
        self.mii.cam_from = Some((from, false));
        slint::Timer::single_shot(std::time::Duration::from_millis(CAM_MS), move || {
            post(move |app| {
                if let Some((f, _)) = app.mii.cam_from
                    && app.mii.cam == c
                {
                    app.mii.cam_from = Some((f, true));
                }
            })
        });
    }

    pub fn mii_zoom(&mut self, d: i32) {
        let c = (self.mii.cam as i32 + d).clamp(0, 2) as usize;
        self.mii_cam(c);
    }

    /// Preview dragged by `dx` pixels since the press: turns the Mii.
    pub fn mii_drag(&mut self, dx: f32, pressed: bool) {
        if self.mii.sel.is_none() {
            return;
        }
        if !pressed {
            self.mii.drag_yaw = None;
            return;
        }
        let start = *self.mii.drag_yaw.get_or_insert(self.mii.yaw);
        let y = start + ((dx / 3.0 / 15.0).round() as i32) * 15;
        let y = (y + 180).rem_euclid(360) - 180;
        self.mii.yaw = if y == -180 { 180 } else { y };
    }

    /// The buttons of the question asked, and the controller button each stands for.
    fn mii_confirm_buttons(&self) -> Vec<(&'static str, Action)> {
        match self.mii.confirm {
            Some(Confirm::Delete(_)) => vec![("Supprimer", Action::A), ("Annuler", Action::B)],
            Some(Confirm::Quit) => vec![("Enregistrer et quitter", Action::A), ("Quitter sans enregistrer", Action::X), ("Annuler", Action::B)],
            None => Vec::new(),
        }
    }

    pub fn mii_confirm_answer(&mut self, i: usize) {
        if let Some(&(_, a)) = self.mii_confirm_buttons().get(i) {
            self.mii_action(a);
        }
    }

    /// Asks before deleting Mii `i` (A / B, or the buttons of the message).
    pub fn mii_delete_ask(&mut self, i: usize) {
        if i < self.mii.miis.len() {
            self.mii.list_focus = i + 1;
            self.mii.zone = 0;
            self.mii.confirm = Some(Confirm::Delete(i));
        }
    }

    /// Takes back the last change.
    pub fn mii_undo(&mut self) {
        let Some((i, f, v)) = self.mii.undo.pop() else {
            self.mii.notice = "Rien à annuler.".into();
            return;
        };
        if let Some(m) = self.mii.miis.get_mut(i) {
            m[f.as_str()] = v;
            self.mii.dirty[i] = true;
            self.mii.notice.clear();
        }
    }

    /// A copy of Mii `i`, with an id of its own, added after the others.
    pub fn mii_duplicate(&mut self, i: usize) {
        if !self.mii.loaded || self.mii.miis.len() >= 99 {
            return;
        }
        let Some(src) = self.mii.miis.get(i).cloned() else { return };
        call("mii_new", json!({ "female": false }), move |app, r| {
            let Ok(mut fresh) = r else { return };
            let id = fresh["create_id"].clone();
            fresh = src;
            fresh["create_id"] = id;
            let name: String = fresh["name"].as_str().unwrap_or("Mii").chars().take(NAME_MAX - 2).collect();
            fresh["name"] = json!(format!("{name} 2"));
            let m = &mut app.mii;
            m.miis.push(fresh);
            m.dirty.push(true);
            let n = m.miis.len();
            m.list_focus = n;
            app.mii_select(n - 1);
        });
    }

    fn mii_close(&mut self) {
        self.mii.open = false;
        self.mii.confirm = None;
    }

    fn mii_cats(&self) -> &'static [(&'static str, K)] {
        CATS[self.mii.cat].1
    }

    fn mii_cur(&self) -> Option<&Value> {
        self.mii.sel.and_then(|i| self.mii.miis.get(i))
    }

    fn mii_get(&self, field: &str) -> u8 {
        self.mii_cur().and_then(|m| m[field].as_u64()).unwrap_or(0) as u8
    }

    fn mii_set(&mut self, field: &str, v: Value) {
        let Some(i) = self.mii.sel else { return };
        if let Some(m) = self.mii.miis.get_mut(i)
            && m[field] != v
        {
            // One undo step per run of changes to the same setting (a slider drag).
            if self.mii.undo.last().is_none_or(|(j, f, _)| *j != i || f != field) {
                self.mii.undo.push((i, field.to_string(), m[field].clone()));
                if self.mii.undo.len() > 200 {
                    self.mii.undo.remove(0);
                }
            }
            m[field] = v;
            self.mii.dirty[i] = true;
            self.mii.notice.clear();
        }
    }

    fn pal(&self, p: Pal) -> usize {
        let k = match p {
            Pal::Common => "common",
            Pal::Skin => "skin",
            Pal::Favorite => "favorite",
        };
        self.mii.palette.get(k).map(|v| v.len()).unwrap_or(0)
    }

    fn color_cols(p: Pal) -> usize {
        if p == Pal::Favorite { 6 } else { 10 }
    }

    /// Number of values, columns and height of a setting.
    fn mii_row_size(&self, k: K) -> (usize, usize, f32) {
        let grid = |n: usize, cols: usize, pitch: f32| HEAD + n.div_ceil(cols).max(1) as f32 * pitch + GAP;
        match k {
            K::Shape(_, n) => (n, SHAPE_COLS, grid(n, SHAPE_COLS, SHAPE_PITCH)),
            K::Color(_, p) => {
                let n = self.pal(p);
                (n, Self::color_cols(p), grid(n, Self::color_cols(p), COLOR_PITCH))
            }
            K::Slider(_, max) => (max as usize + 1, 1, 72.0),
            K::Choice(_, o) => (o.len(), o.len(), 82.0),
            K::Name => (1, 1, 86.0),
        }
    }

    fn mii_row_y(&self, row: usize) -> f32 {
        self.mii_cats()[..row].iter().map(|(_, k)| self.mii_row_size(*k).2).sum()
    }

    fn mii_value(&self, k: K) -> usize {
        match k {
            K::Shape(f, _) | K::Color(f, _) | K::Slider(f, _) | K::Choice(f, _) => self.mii_get(f) as usize,
            K::Name => 0,
        }
    }

    fn mii_field(k: K) -> Option<&'static str> {
        match k {
            K::Shape(f, _) | K::Color(f, _) | K::Slider(f, _) | K::Choice(f, _) => Some(f),
            K::Name => None,
        }
    }

    /// Keeps the focused value of the settings on screen.
    fn mii_follow(&mut self) {
        let rows = self.mii_cats();
        let Some(&(_, k)) = rows.get(self.mii.row) else { return };
        let (_, cols, h) = self.mii_row_size(k);
        let y = self.mii_row_y(self.mii.row);
        let (top, bottom) = match k {
            K::Shape(..) | K::Color(..) => {
                let pitch = if matches!(k, K::Shape(..)) { SHAPE_PITCH } else { COLOR_PITCH };
                let line = (self.mii_focus(k) / cols) as f32;
                let t = if line == 0.0 { y } else { y + HEAD + line * pitch };
                (t, y + HEAD + (line + 1.0) * pitch + 8.0)
            }
            _ => (y, y + h),
        };
        let view = self.ui.get_mii_rows_view().max(100.0);
        let s = &mut self.mii.rows_scroll;
        if top < *s + 8.0 {
            *s = (top - 8.0).max(0.0);
        } else if bottom > *s + view {
            *s = bottom - view;
        }
        let lview = self.ui.get_mii_list_view().max(100.0);
        let ly = self.mii.list_focus as f32 * LIST_PITCH;
        let ls = &mut self.mii.list_scroll;
        if ly < *ls {
            *ls = ly;
        } else if ly + LIST_PITCH > *ls + lview {
            *ls = ly + LIST_PITCH - lview;
        }
    }

    fn mii_select(&mut self, i: usize) {
        if !self.mii.loaded {
            return;
        }
        self.mii.sel = Some(i);
        self.mii.cam_from = None;
        self.mii.kb = None;
        self.mii.cursor = None;
        self.mii.list_focus = i + 1;
        self.mii.zone = 1;
        self.mii.row = 0;
        self.mii.rows_scroll = 0.0;
    }

    fn mii_new(&mut self) {
        if !self.mii.loaded {
            return;
        }
        if self.mii.miis.len() >= 99 {
            self.mii.error = "99 Mii au plus.".into();
            return;
        }
        call("mii_new", json!({ "female": false }), |app, r| match r {
            Ok(m) => {
                app.mii.miis.push(m);
                app.mii.dirty.push(true);
                let i = app.mii.miis.len() - 1;
                app.mii_select(i);
                app.mii.cat = 0;
            }
            Err(e) => app.mii.error = e,
        });
    }

    fn mii_save(&mut self) {
        if self.mii.saving {
            return;
        }
        self.mii.saving = true;
        self.mii.notice = "Enregistrement…".into();
        self.mii.error.clear();
        let args = json!({ "miis": self.mii.miis, "deleted": self.mii.deleted });
        call("mii_save", args, |app, r| {
            let m = &mut app.mii;
            m.saving = false;
            match r {
                Ok(v) => {
                    m.dirty.iter_mut().for_each(|d| *d = false);
                    m.deleted.clear();
                    let names: Vec<&str> = v.as_array().into_iter().flatten().filter_map(|x| x.as_str()).collect();
                    m.notice = format!("Enregistré dans {}. Pris en compte au prochain démarrage de l'émulateur.", names.join(", "));
                }
                Err(e) => {
                    m.notice.clear();
                    m.error = e;
                }
            }
        });
    }

    /// Sends every Mii of the editor to RomM (Switch, Firmware / BIOS).
    pub fn mii_romm_push(&mut self) {
        if self.mii.romm_busy || !self.mii.loaded {
            return;
        }
        if self.mii.miis.is_empty() {
            self.mii.error = "Aucun Mii à envoyer.".into();
            return;
        }
        self.mii.romm_busy = true;
        self.mii.error.clear();
        self.mii.notice = "Envoi des Mii sur RomM…".into();
        call("mii_romm_push", json!({ "miis": self.mii.miis }), |app, r| {
            let m = &mut app.mii;
            m.romm_busy = false;
            match r {
                Ok(v) => {
                    let n = v["sent"].as_u64().unwrap_or(0);
                    m.notice = format!("{n} Mii envoyé{} sur RomM (Switch › Firmware / BIOS).", if n > 1 { "s" } else { "" });
                }
                Err(e) => {
                    m.notice.clear();
                    m.error = format!("RomM : {e}");
                }
            }
        });
    }

    /// Adds the Miis kept on RomM that the editor does not have yet.
    pub fn mii_romm_pull(&mut self) {
        if self.mii.romm_busy || !self.mii.loaded {
            return;
        }
        self.mii.romm_busy = true;
        self.mii.error.clear();
        self.mii.notice = "Récupération des Mii depuis RomM…".into();
        call("mii_romm_pull", json!({}), |app, r| {
            let m = &mut app.mii;
            m.romm_busy = false;
            match r {
                Ok(v) => {
                    let mut added = 0;
                    for x in v["miis"].as_array().into_iter().flatten() {
                        if m.miis.len() >= 99 {
                            break;
                        }
                        if !m.miis.iter().any(|y| y["create_id"] == x["create_id"]) {
                            m.miis.push(x.clone());
                            m.dirty.push(true);
                            added += 1;
                        }
                    }
                    m.notice = match added {
                        0 => "Rien de nouveau sur RomM.".into(),
                        n => format!("{n} Mii récupéré{} : Enregistrer (Y) pour les mettre dans l'émulateur.", if n > 1 { "s" } else { "" }),
                    };
                }
                Err(e) => {
                    m.notice.clear();
                    m.error = format!("RomM : {e}");
                }
            }
        });
    }

    fn mii_delete(&mut self, i: usize) {
        if i >= self.mii.miis.len() {
            return;
        }
        self.mii.undo.retain(|(j, ..)| *j != i);
        for u in self.mii.undo.iter_mut() {
            if u.0 > i {
                u.0 -= 1;
            }
        }
        let m = self.mii.miis.remove(i);
        self.mii.dirty.remove(i);
        self.mii.deleted.push(m["create_id"].clone());
        self.mii.sel = None;
        self.mii.list_focus = self.mii.list_focus.min(self.mii.miis.len());
        self.mii.notice = format!("« {} » sera supprimé à l'enregistrement (Y).", m["name"].as_str().unwrap_or("Mii"));
    }

    /// Moves in a grid of `n` values on `cols` columns; false at an edge
    /// (the focus then goes to the next / previous setting).
    /// The grid value under the cursor (the chosen one if the cursor has not moved).
    fn mii_focus(&self, k: K) -> usize {
        match self.mii.cursor {
            Some((c, r, v)) if c == self.mii.cat && r == self.mii.row && self.mii.zone == 2 => v,
            _ => self.mii_value(k),
        }
    }

    /// The Mii as shown: with the shape or colour under the cursor.
    fn mii_shown(&self) -> Option<Value> {
        let mut m = self.mii_cur()?.clone();
        if let Some((c, r, v)) = self.mii.cursor
            && c == self.mii.cat
            && self.mii.zone == 2
            && let Some(&(_, k)) = CATS[c].1.get(r)
            && let Some(f) = Self::mii_field(k)
        {
            m[f] = json!(v);
        }
        Some(m)
    }

    fn mii_grid(&mut self, k: K, a: Action) -> bool {
        let (n, cols, _) = self.mii_row_size(k);
        let v = self.mii_focus(k);
        let nv = match a {
            Action::Left if v > 0 => v - 1,
            Action::Right if v + 1 < n => v + 1,
            Action::Up if v >= cols => v - cols,
            Action::Down if v + cols < n => v + cols,
            Action::Down if (v / cols) < (n - 1) / cols => n - 1,
            Action::Left | Action::Right => return true,
            _ => return false,
        };
        self.mii.cursor = Some((self.mii.cat, self.mii.row, nv));
        true
    }

    fn mii_row_move(&mut self, up: bool) {
        self.mii.cursor = None;
        let n = self.mii_cats().len();
        if up {
            self.mii.row = self.mii.row.saturating_sub(1);
        } else if self.mii.row + 1 < n {
            self.mii.row += 1;
        }
    }

    fn mii_cat(&mut self, d: i32) {
        let n = CATS.len() as i32;
        self.mii.cursor = None;
        self.mii.cat = ((self.mii.cat as i32 + d).rem_euclid(n)) as usize;
        self.mii.row = 0;
        self.mii.rows_scroll = 0.0;
    }

    /// The editor takes every button while it is open.
    pub fn mii_action(&mut self, a: Action) -> bool {
        if !self.mii.open {
            return false;
        }
        self.mii.mouse = false;
        if let Some(c) = self.mii.confirm.take() {
            match (c, a) {
                (Confirm::Delete(i), Action::A) => self.mii_delete(i),
                (Confirm::Quit, Action::A) => {
                    self.mii_save();
                    self.mii_close();
                }
                (Confirm::Quit, Action::X) => {
                    self.mii.loaded = false;
                    self.mii_close();
                }
                (c, Action::B) => drop(c),
                (c, _) => self.mii.confirm = Some(c),
            }
            self.mii_follow();
            return true;
        }
        if self.mii.kb.is_some() {
            self.mii_kb_action(a);
            return true;
        }
        if a == Action::Y {
            self.mii_save();
            return true;
        }
        if a == Action::Start && self.mii.sel.is_some() {
            self.mii_cam((self.mii.cam + 1) % 3);
            return true;
        }
        if a == Action::Select && self.mii.sel.is_some() {
            self.mii_undo();
            return true;
        }
        if matches!(a, Action::Lt | Action::Rt) {
            self.mii_turn(if a == Action::Lt { -1 } else { 1 });
            return true;
        }
        match self.mii.zone {
            0 => match a {
                Action::Up => self.mii.list_focus = self.mii.list_focus.saturating_sub(1),
                Action::Down => self.mii.list_focus = (self.mii.list_focus + 1).min(self.mii.miis.len()),
                Action::A | Action::Right => {
                    if self.mii.list_focus == 0 {
                        if a == Action::A {
                            self.mii_new();
                        }
                    } else {
                        self.mii_select(self.mii.list_focus - 1);
                    }
                }
                Action::X if self.mii.list_focus > 0 => self.mii.confirm = Some(Confirm::Delete(self.mii.list_focus - 1)),
                Action::Lb => self.mii_romm_pull(),
                Action::Rb => self.mii_romm_push(),
                Action::B => {
                    if self.mii.dirty.iter().any(|d| *d) || !self.mii.deleted.is_empty() {
                        self.mii.confirm = Some(Confirm::Quit);
                    } else {
                        self.mii_close();
                    }
                }
                _ => {}
            },
            1 => match a {
                Action::Up => self.mii.cat = self.mii.cat.saturating_sub(1),
                Action::Down => self.mii.cat = (self.mii.cat + 1).min(CATS.len() - 1),
                Action::A | Action::Right => {
                    self.mii.zone = 2;
                    self.mii.row = 0;
                    self.mii.rows_scroll = 0.0;
                }
                Action::B | Action::Left => self.mii.zone = 0,
                Action::Lb => self.mii_cat(-1),
                Action::Rb => self.mii_cat(1),
                _ => {}
            },
            _ => {
                let Some(&(_, k)) = self.mii_cats().get(self.mii.row) else { return true };
                match a {
                    Action::B => {
                        self.mii.cursor = None;
                        self.mii.zone = 1;
                    }
                    Action::Lb => self.mii_cat(-1),
                    Action::Rb => self.mii_cat(1),
                    Action::Up | Action::Down | Action::Left | Action::Right => {
                        let moved = match k {
                            K::Shape(..) | K::Color(..) => self.mii_grid(k, a),
                            K::Slider(f, _) | K::Choice(f, _) if matches!(a, Action::Left | Action::Right) => {
                                let max = match k {
                                    K::Choice(_, o) => o.len() as u8 - 1,
                                    K::Slider(_, m) => m,
                                    _ => 0,
                                };
                                let v = self.mii_get(f);
                                let nv = if a == Action::Left { v.saturating_sub(1) } else { (v + 1).min(max) };
                                self.mii_set(f, json!(nv));
                                true
                            }
                            _ => false,
                        };
                        if !moved && matches!(a, Action::Up | Action::Down) {
                            self.mii_row_move(a == Action::Up);
                        }
                    }
                    Action::A => {
                        if let (K::Shape(f, _) | K::Color(f, _), Some((c, r, v))) = (k, self.mii.cursor)
                            && c == self.mii.cat
                            && r == self.mii.row
                        {
                            self.mii_set(f, json!(v));
                            self.mii.cursor = None;
                        }
                        if let K::Name = k {
                            self.mii.kb = Some(10);
                        }
                        if let K::Choice(f, o) = k {
                            let v = (self.mii_get(f) as usize + 1) % o.len();
                            self.mii_set(f, json!(v));
                        }
                    }
                    _ => {}
                }
            }
        }
        self.mii_follow();
        true
    }

    /// Keyboard text for the name (the name setting focused).
    pub fn mii_text(&mut self, text: &str) -> bool {
        if !self.mii.open || self.mii.zone != 2 || self.mii.confirm.is_some() {
            return false;
        }
        if !matches!(self.mii_cats().get(self.mii.row), Some((_, K::Name))) {
            return false;
        }
        let mut name = self.mii_cur().and_then(|m| m["name"].as_str()).unwrap_or_default().to_string();
        if SharedString::from(slint::platform::Key::Backspace) == text {
            name.pop();
        } else if text.chars().count() == 1 && text.chars().all(|c| !c.is_control() && !('\u{e000}'..='\u{f8ff}').contains(&c)) {
            if name.chars().count() >= NAME_MAX {
                return true;
            }
            name.push_str(text);
        } else {
            return false;
        }
        self.mii_set("name", json!(name));
        true
    }

    pub fn mii_list_clicked(&mut self, i: usize) {
        self.mii.confirm = None;
        self.mii.list_focus = i;
        self.mii.zone = 0;
        self.mii_action(Action::A);
    }

    pub fn mii_cat_clicked(&mut self, i: usize) {
        if self.mii.sel.is_none() {
            return;
        }
        self.mii.cat = i.min(CATS.len() - 1);
        self.mii.zone = 1;
        self.mii.row = 0;
        self.mii.rows_scroll = 0.0;
    }

    pub fn mii_cell_clicked(&mut self, row: usize, v: usize) {
        if self.mii.sel.is_none() {
            return;
        }
        self.mii.zone = 2;
        self.mii.row = row;
        self.mii.cursor = None;
        if let Some(&(_, k)) = self.mii_cats().get(row)
            && let Some(f) = Self::mii_field(k)
        {
            let (n, ..) = self.mii_row_size(k);
            self.mii_set(f, json!(v.min(n.saturating_sub(1))));
        }
    }

    pub fn mii_close_clicked(&mut self) {
        self.mii.confirm = None;
        self.mii.zone = 0;
        self.mii_action(Action::B);
    }

    /// Asks the engine for a drawing not made yet.
    fn mii_want(&mut self, m: &Value, size: u64, yaw: i32, cam: usize) {
        let k = key(m, size, yaw, cam);
        if self.mii.heads.contains_key(&k) || self.mii.pending.contains(&k) || !self.mii.loaded {
            return;
        }
        self.mii.pending.insert(k.clone());
        call("mii_render", json!({ "mii": m, "size": size, "yaw": yaw, "cam": cam }), move |app, r| {
            app.mii.pending.remove(&k);
            match r {
                Ok(v) => {
                    if let Some(px) = v.get(0).and_then(|s| s.as_str()).and_then(decode) {
                        if app.mii.heads.len() > 300 {
                            app.mii.heads.clear();
                        }
                        app.mii.heads.insert(k, Image::from_rgba8(px));
                    }
                }
                Err(e) => app.mii.error = e,
            }
        });
    }

    fn mii_want_thumbs(&mut self, field: &'static str, n: usize) {
        let Some(m) = self.mii_cur().cloned() else { return };
        // Thumbnails show the Mii itself; the field's own value does not matter.
        let mut base = m.clone();
        base[field] = json!(0);
        base["name"] = json!("");
        let k = format!("{field}:{base}");
        if self.mii.thumbs.get(field).is_some_and(|(b, _)| *b == k) || self.mii.pending.contains(&k) {
            return;
        }
        self.mii.pending.insert(k.clone());
        let values: Vec<usize> = (0..n).collect();
        call("mii_render", json!({ "mii": base, "size": THUMB, "field": field, "values": values }), move |app, r| {
            app.mii.pending.remove(&k);
            if let Ok(v) = r {
                let imgs: Vec<Image> =
                    v.as_array().into_iter().flatten().map(|s| s.as_str().and_then(decode).map(Image::from_rgba8).unwrap_or_default()).collect();
                app.mii.thumbs.insert(field, (k, imgs));
            }
        });
    }

    /// Turns the preview by 30° steps, from -180 to 180.
    pub fn mii_turn(&mut self, d: i32) {
        if self.mii.sel.is_none() {
            return;
        }
        let y = self.mii.yaw + d * 30;
        self.mii.yaw = if y > 180 { y - 360 } else if y <= -180 { y + 360 } else { y };
    }

    fn mii_name_edit(&mut self, f: impl FnOnce(&mut String)) {
        let mut name = self.mii_cur().and_then(|m| m["name"].as_str()).unwrap_or_default().to_string();
        f(&mut name);
        let name: String = name.chars().take(NAME_MAX).collect();
        self.mii_set("name", json!(name));
    }

    fn mii_kb_press(&mut self, i: usize) {
        let keys = keyboard(self.mii.kb_shift);
        let Some((label, ..)) = keys.get(i) else { return };
        match label.as_str() {
            "Maj" => self.mii.kb_shift = !self.mii.kb_shift,
            "Espace" => self.mii_name_edit(|n| n.push(' ')),
            "Effacer" => self.mii_name_edit(|n| {
                n.pop();
            }),
            "OK" => self.mii.kb = None,
            l => {
                let l = l.to_string();
                self.mii_name_edit(|n| n.push_str(&l));
            }
        }
    }

    fn mii_kb_action(&mut self, a: Action) {
        let keys = keyboard(self.mii.kb_shift);
        let Some(f) = self.mii.kb else { return };
        let (_, row, col, w) = keys[f].clone();
        let center = col + w / 2.0;
        let in_row = |r: i32| keys.iter().enumerate().filter(move |(_, k)| k.1 == r);
        let nf = match a {
            Action::Left => f.checked_sub(1).filter(|&j| keys[j].1 == row),
            Action::Right => Some(f + 1).filter(|&j| j < keys.len() && keys[j].1 == row),
            Action::Up | Action::Down => {
                let r = if a == Action::Up { row - 1 } else { row + 1 };
                in_row(r).find(|(_, k)| k.2 <= center && center < k.2 + k.3).or_else(|| in_row(r).last()).map(|(j, _)| j)
            }
            _ => None,
        };
        match a {
            Action::A => self.mii_kb_press(f),
            Action::X => self.mii_name_edit(|n| {
                n.pop();
            }),
            Action::B | Action::Start => self.mii.kb = None,
            _ => {}
        }
        if let Some(j) = nf {
            self.mii.kb = Some(j);
        }
    }

    pub fn mii_kb_clicked(&mut self, i: usize) {
        self.mii.kb = Some(i);
        self.mii_kb_press(i);
    }

    pub fn mii_hints(&self, v: &mut Vec<Hint>) {
        let h = |b: &str, l: &str| Hint { button: b.into(), label: l.into() };
        if self.mii.mouse && self.mii.kb.is_none() {
            return;
        }
        if self.mii.kb.is_some() {
            v.push(h("A", "Écrire"));
            v.push(h("X", "Effacer"));
            v.push(h("B", "Terminé"));
            return;
        }
        if let Some(c) = &self.mii.confirm {
            v.push(h("A", if matches!(c, Confirm::Quit) { "Enregistrer et quitter" } else { "Supprimer" }));
            if matches!(c, Confirm::Quit) {
                v.push(h("X", "Quitter sans enregistrer"));
            }
            v.push(h("B", "Annuler"));
            return;
        }
        match self.mii.zone {
            0 => {
                v.push(h("A", if self.mii.list_focus == 0 { "Nouveau Mii" } else { "Modifier" }));
                if self.mii.list_focus > 0 {
                    v.push(h("X", "Supprimer"));
                }
                v.push(h("LB", "Depuis RomM"));
                v.push(h("RB", "Vers RomM"));
                v.push(h("Y", "Enregistrer"));
                v.push(h("B", "Fermer"));
            }
            1 => {
                v.push(h("A", "Choisir"));
                v.push(h("LT/RT", "Tourner"));
                v.push(h("Start", "Vue"));
                v.push(h("Select", "Annuler"));
                v.push(h("LB/RB", "Catégorie"));
                v.push(h("Y", "Enregistrer"));
                v.push(h("B", "Mii"));
            }
            _ => {
                match self.mii_cats().get(self.mii.row) {
                    Some((_, K::Name)) => v.push(h("A", "Clavier")),
                    Some((_, K::Shape(..) | K::Color(..))) => v.push(h("A", "Choisir")),
                    _ => {}
                }
                v.push(h("LT/RT", "Tourner"));
                v.push(h("Start", "Vue"));
                v.push(h("Select", "Annuler"));
                v.push(h("LB/RB", "Catégorie"));
                v.push(h("Y", "Enregistrer"));
                v.push(h("B", "Retour"));
            }
        }
    }

    pub fn render_mii(&mut self) {
        let ui = self.ui.clone_strong();
        ui.set_mii_open(self.mii.open);
        if !self.mii.open {
            return;
        }
        // Drawings: the list's heads, the Mii being edited, its thumbnails.
        let miis = self.mii.miis.clone();
        for m in &miis {
            self.mii_want(m, THUMB, 0, 0);
        }
        // The camera follows the category: whole Mii for Profil, the head
        // for the face.
        if self.mii.sel.is_some() && self.mii.cam_cat != Some(self.mii.cat) {
            if self.mii.cam_cat.is_some() {
                self.mii_cam(if self.mii.cat == 0 { 2 } else { 0 });
            } else {
                self.mii.cam = if self.mii.cat == 0 { 2 } else { 0 };
            }
            self.mii.cam_cat = Some(self.mii.cat);
        }
        let cur = self.mii_cur().cloned();
        let shown = self.mii_shown();
        if let Some(m) = &shown {
            self.mii_want(m, PREVIEW, self.mii.yaw, self.mii.cam);
        }
        if cur.is_some() {
            for &(_, k) in self.mii_cats() {
                if let K::Shape(f, n) = k {
                    self.mii_want_thumbs(f, n);
                }
            }
        }
        let m = &self.mii;
        let mut cards = vec![MiiCard { name: "Nouveau Mii".into(), add: true, ..Default::default() }];
        for (i, x) in m.miis.iter().enumerate() {
            let img = m.heads.get(&key(x, THUMB, 0, 0)).cloned();
            cards.push(MiiCard {
                name: x["name"].as_str().unwrap_or("Mii").into(),
                has_image: img.is_some(),
                image: img.unwrap_or_default(),
                dirty: m.dirty[i],
                add: false,
            });
        }
        ui.set_mii_cards(ModelRc::new(VecModel::from(cards)));
        ui.set_mii_list_focus(m.list_focus as i32);
        ui.set_mii_list_scroll(m.list_scroll);
        ui.set_mii_zone(m.zone);
        ui.set_mii_cats(ModelRc::new(VecModel::from(CATS.iter().map(|(n, _)| SharedString::from(*n)).collect::<Vec<_>>())));
        ui.set_mii_cat(m.cat as i32);
        ui.set_mii_row(m.row as i32);
        ui.set_mii_rows_scroll(m.rows_scroll);
        let target = shown.as_ref().and_then(|c| m.heads.get(&key(c, PREVIEW, m.yaw, m.cam))).cloned();
        let last = ui.get_mii_has_preview().then(|| ui.get_mii_preview());
        // Camera glide: the picture shown grows or shrinks to the new framing,
        // then the new drawing replaces it.
        let glide = match m.cam_from {
            Some((_, true)) if target.is_some() => None,
            Some((from, _)) if last.is_some() => Some(from),
            _ => None,
        };
        if glide.is_none() && m.cam_from.is_some() && (target.is_some() || last.is_none()) {
            self.mii.cam_from = None;
        }
        let m = &self.mii;
        let (preview, busy) = match &cur {
            Some(_) if glide.is_some() => (last, true),
            Some(_) => match target {
                Some(i) => (Some(i), false),
                // While the new drawing comes, the last one of this Mii stays.
                None => (last, true),
            },
            None => (None, false),
        };
        match glide {
            Some(from) => {
                let (v0, b0) = VIEWS[from];
                let (v1, b1) = VIEWS[m.cam];
                ui.set_mii_zoom(v0 / v1);
                ui.set_mii_zoom_top(((b0 + v0) - (b1 + v1)) / v0);
                ui.set_mii_zoom_anim(true);
            }
            None => {
                ui.set_mii_zoom_anim(false);
                ui.set_mii_zoom(1.0);
                ui.set_mii_zoom_top(0.0);
            }
        }
        ui.set_mii_cam(m.cam as i32);
        ui.set_mii_mouse(m.mouse);
        ui.set_mii_can_undo(!m.undo.is_empty());
        ui.set_mii_has_preview(preview.is_some());
        ui.set_mii_preview(preview.unwrap_or_default());
        ui.set_mii_busy(busy);
        ui.set_mii_title(cur.as_ref().and_then(|c| c["name"].as_str()).unwrap_or("Choisis un Mii").into());
        let status = if m.emulators.is_empty() { "Switch".to_string() } else { format!("Switch · {}", m.emulators.join(", ")) };
        ui.set_mii_status(status.into());
        ui.set_mii_notice(m.notice.clone().into());
        ui.set_mii_error(m.error.clone().into());
        let confirm = match &m.confirm {
            Some(Confirm::Delete(i)) => format!("Supprimer « {} » ?", m.miis.get(*i).and_then(|x| x["name"].as_str()).unwrap_or("Mii")),
            Some(Confirm::Quit) => "Des changements ne sont pas enregistrés.".into(),
            None => String::new(),
        };
        ui.set_mii_confirm(confirm.into());
        let labels: Vec<SharedString> = self.mii_confirm_buttons().into_iter().map(|(l, _)| l.into()).collect();
        ui.set_mii_confirm_labels(ModelRc::new(VecModel::from(labels)));
        ui.set_mii_kb_open(m.kb.is_some());
        ui.set_mii_kb_focus(m.kb.map(|k| k as i32).unwrap_or(-1));
        let keys: Vec<KbKey> = keyboard(m.kb_shift).into_iter().map(|(l, r, c, w)| KbKey { label: l.into(), row: r, col: c, w }).collect();
        ui.set_mii_kb_keys(ModelRc::new(VecModel::from(keys)));
        ui.set_mii_romm_busy(m.romm_busy);
        ui.set_mii_can_save(!m.saving && (m.dirty.iter().any(|d| *d) || !m.deleted.is_empty()));
        let mut rows = Vec::new();
        let mut y = 0.0;
        for &(label, k) in self.mii_cats() {
            let (n, cols, h) = self.mii_row_size(k);
            let mut r = MRow {
                label: label.into(),
                value: self.mii_value(k) as i32,
                focus: self.mii_focus(k) as i32,
                max: n.saturating_sub(1) as i32,
                cols: cols as i32,
                y,
                height: h,
                ..Default::default()
            };
            match k {
                K::Shape(f, _) => {
                    r.kind = 0;
                    let imgs = self.mii.thumbs.get(f).map(|(_, v)| v.clone()).unwrap_or_else(|| vec![Image::default(); n]);
                    r.thumbs = ModelRc::new(VecModel::from(imgs));
                    let _ = f;
                }
                K::Color(_, p) => {
                    r.kind = 1;
                    let key = match p {
                        Pal::Common => "common",
                        Pal::Skin => "skin",
                        Pal::Favorite => "favorite",
                    };
                    r.colors = ModelRc::new(VecModel::from(self.mii.palette.get(key).cloned().unwrap_or_default()));
                }
                K::Slider(..) => r.kind = 2,
                K::Choice(_, o) => {
                    r.kind = 3;
                    r.options = ModelRc::new(VecModel::from(o.iter().map(|s| SharedString::from(*s)).collect::<Vec<_>>()));
                }
                K::Name => {
                    r.kind = 4;
                    r.text = cur.as_ref().and_then(|c| c["name"].as_str()).unwrap_or_default().into();
                    r.note = "au clavier, 10 caractères".into();
                }
            }
            rows.push(r);
            y += h;
        }
        if cur.is_none() {
            rows.clear();
        }
        // Changed in place: rebuilding the rows would drop a slider the mouse holds.
        let cur = ui.get_mii_rows();
        match cur.as_any().downcast_ref::<VecModel<MRow>>() {
            Some(vm) if vm.row_count() == rows.len() => {
                for (i, r) in rows.into_iter().enumerate() {
                    if vm.row_data(i).as_ref() != Some(&r) {
                        vm.set_row_data(i, r);
                    }
                }
            }
            _ => ui.set_mii_rows(ModelRc::new(VecModel::from(rows))),
        }
    }
}
