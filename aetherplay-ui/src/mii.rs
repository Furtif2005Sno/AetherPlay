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
}

/// Cache key of a drawing: the name is not drawn.
fn key(m: &Value, size: u64) -> String {
    let mut m = m.clone();
    m["name"] = json!("");
    format!("{size}:{m}")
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
                let line = (self.mii_value(k) / cols) as f32;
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
        self.mii.sel = Some(i);
        self.mii.list_focus = i + 1;
        self.mii.zone = 1;
        self.mii.row = 0;
        self.mii.rows_scroll = 0.0;
    }

    fn mii_new(&mut self) {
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

    fn mii_delete(&mut self, i: usize) {
        if i >= self.mii.miis.len() {
            return;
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
    fn mii_grid(&mut self, k: K, a: Action) -> bool {
        let (n, cols, _) = self.mii_row_size(k);
        let v = self.mii_value(k);
        let nv = match a {
            Action::Left if v > 0 => v - 1,
            Action::Right if v + 1 < n => v + 1,
            Action::Up if v >= cols => v - cols,
            Action::Down if v + cols < n => v + cols,
            Action::Down if (v / cols) < (n - 1) / cols => n - 1,
            Action::Left | Action::Right => return true,
            _ => return false,
        };
        if let Some(f) = Self::mii_field(k) {
            self.mii_set(f, json!(nv));
        }
        true
    }

    fn mii_row_move(&mut self, up: bool) {
        let n = self.mii_cats().len();
        if up {
            self.mii.row = self.mii.row.saturating_sub(1);
        } else if self.mii.row + 1 < n {
            self.mii.row += 1;
        }
    }

    fn mii_cat(&mut self, d: i32) {
        let n = CATS.len() as i32;
        self.mii.cat = ((self.mii.cat as i32 + d).rem_euclid(n)) as usize;
        self.mii.row = 0;
        self.mii.rows_scroll = 0.0;
    }

    /// The editor takes every button while it is open.
    pub fn mii_action(&mut self, a: Action) -> bool {
        if !self.mii.open {
            return false;
        }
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
        if a == Action::Y {
            self.mii_save();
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
                    Action::B => self.mii.zone = 1,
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
    fn mii_want(&mut self, m: &Value, size: u64) {
        let k = key(m, size);
        if self.mii.heads.contains_key(&k) || self.mii.pending.contains(&k) || !self.mii.loaded {
            return;
        }
        self.mii.pending.insert(k.clone());
        call("mii_render", json!({ "mii": m, "size": size }), move |app, r| {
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

    pub fn mii_hints(&self, v: &mut Vec<Hint>) {
        let h = |b: &str, l: &str| Hint { button: b.into(), label: l.into() };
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
                v.push(h("Y", "Enregistrer"));
                v.push(h("B", "Fermer"));
            }
            1 => {
                v.push(h("A", "Choisir"));
                v.push(h("LB/RB", "Catégorie"));
                v.push(h("Y", "Enregistrer"));
                v.push(h("B", "Mii"));
            }
            _ => {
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
            self.mii_want(m, THUMB);
        }
        let cur = self.mii_cur().cloned();
        if let Some(m) = &cur {
            self.mii_want(m, PREVIEW);
            for &(_, k) in self.mii_cats() {
                if let K::Shape(f, n) = k {
                    self.mii_want_thumbs(f, n);
                }
            }
        }
        let m = &self.mii;
        let mut cards = vec![MiiCard { name: "Nouveau Mii".into(), add: true, ..Default::default() }];
        for (i, x) in m.miis.iter().enumerate() {
            let img = m.heads.get(&key(x, THUMB)).cloned();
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
        let (preview, busy) = match &cur {
            Some(c) => match m.heads.get(&key(c, PREVIEW)) {
                Some(i) => (Some(i.clone()), false),
                // While the new drawing comes, the last one of this Mii stays.
                None => (ui.get_mii_has_preview().then(|| ui.get_mii_preview()), true),
            },
            None => (None, false),
        };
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
        ui.set_mii_can_save(!m.saving && (m.dirty.iter().any(|d| *d) || !m.deleted.is_empty()));
        let mut rows = Vec::new();
        let mut y = 0.0;
        for &(label, k) in self.mii_cats() {
            let (n, cols, h) = self.mii_row_size(k);
            let mut r = MRow {
                label: label.into(),
                value: self.mii_value(k) as i32,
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
                    if matches!(f, "beard_type") {
                        r.note = "types 4 et 5 : bientôt dessinés".into();
                    }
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
                K::Slider(f, _) => {
                    r.kind = 2;
                    if matches!(f, "faceline_wrinkle" | "faceline_make") {
                        r.note = "pas encore dessiné ici".into();
                    }
                }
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
        ui.set_mii_rows(ModelRc::new(VecModel::from(rows)));
    }
}
