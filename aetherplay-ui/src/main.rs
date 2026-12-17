// AetherPlay v1 prototype: native Slint interface (docs/V1_PLAN.md section 5).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod battery;
mod engine;
mod images;
mod pad;
mod romm;
mod settings;
mod social;
mod gamepage;
mod filters;
mod ingame;
mod updates;
mod downloads;
mod login;
mod setup;
mod sounds;
mod mii;

use pad::Action;
use romm::{Api, Game, Platform};
use serde_json::Value;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

slint::include_modules!();

// ------------------------------------------------------------------ runtime

static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
static API: OnceLock<Arc<Api>> = OnceLock::new();

fn rt() -> &'static tokio::runtime::Runtime {
    RT.get_or_init(|| tokio::runtime::Builder::new_multi_thread().worker_threads(4).enable_all().build().expect("tokio"))
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs `f` on the UI thread with the app state.
fn post(f: impl FnOnce(&mut App) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || {
        APP.with(|a| {
            if let Some(app) = a.borrow_mut().as_mut() {
                f(app);
                app.render();
            }
        })
    });
}

// ------------------------------------------------------------------ state

#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Screen {
    Home = 0,
    Platforms = 1,
    Platform = 2,
    Game = 3,
    Search = 4,
    Settings = 5,
}

#[derive(Default, Clone)]
struct Launch {
    active: bool,
    rom_id: u64,
    title: String,
    label: String,
    progress: f32,
    indeterminate: bool,
    era: i32,
    /// Launch card step: 0 game, 1 save, 2 emulator, 3 started.
    step: i32,
    cover: Option<String>,
    error: String,
    running: bool,
    /// The game was closed: only the save upload can follow.
    exited: bool,
    /// Bumped on each change; a delayed hide only applies to its own state.
    seq: u64,
}

struct App {
    ui: AppWindow,
    screen: Screen,
    back: Vec<Screen>,
    zone: i32,
    tab_focus: i32,
    home_row: usize,
    home_focus: [usize; 3],
    cont: Vec<Game>,
    recent: Vec<Game>,
    platforms: Vec<Platform>,
    platform_focus: usize,
    plat: Option<Platform>,
    games: Vec<Option<Game>>,
    games_total: usize,
    games_focus: usize,
    pages_loading: std::collections::HashSet<usize>,
    game: Option<romm::Detail>,
    game_focus: i32,
    launch: Launch,
    support: HashMap<String, bool>,
    engine_ok: bool,
    status: String,
    online: bool,
    username: String,
    avatar: Option<String>,
    imgs: images::Store,
    icons: HashMap<String, Option<slint::Image>>,
    icon_dirs: Vec<PathBuf>,
    models: Models,
    stats: bool,
    tab: i32,
    search_query: String,
    search_results: Vec<Game>,
    search_part: usize,
    kb_focus: usize,
    search_focus: usize,
    search_seq: u64,
    searching: bool,
    kb: Vec<KbKey>,
    /// Scroll offsets (px): continue, platforms row, recent, platforms grid,
    /// games grid, search results; and the focus they last followed.
    scroll: [f32; 7],
    followed: [i64; 7],
    /// Platform slideshow: a few cover urls per platform id, and the slide.
    slides: HashMap<u64, Vec<String>>,
    slides_loading: std::collections::HashSet<u64>,
    slide: usize,
    /// Last controller / keyboard move: hovering is ignored right after it
    /// (the view scrolling under a resting mouse must not steal the focus).
    last_nav: std::time::Instant,
    /// Backdrop layers (cover url) and the visible one, cross-faded.
    bd: [Option<String>; 2],
    bd_active: usize,
    /// Cross-fade pacing: wanted cover, since when, last switch, and whether
    /// a delayed re-check is already scheduled.
    bd_want: Option<String>,
    bd_want_since: std::time::Instant,
    bd_flip: std::time::Instant,
    bd_tick: bool,
    set: settings::State,
    soc: social::State,
    gp: gamepage::State,
    upd: updates::State,
    dl: downloads::State,
    login: login::State,
    ig: ingame::State,
    flt: filters::State,
    mii: mii::State,
    /// The in-game menu's own window (over the game).
    pause: PauseWindow,
}

struct Models {
    cont: Rc<VecModel<Tile>>,
    plats_row: Rc<VecModel<Tile>>,
    recent: Rc<VecModel<Tile>>,
    plat_grid: Rc<VecModel<Tile>>,
    games: Rc<VecModel<Tile>>,
    hints: Rc<VecModel<Hint>>,
    search: Rc<VecModel<Tile>>,
    set_rows: Rc<VecModel<SRow>>,
    picker: Rc<VecModel<SharedString>>,
    notif_rows: Rc<VecModel<NotifRow>>,
    toasts: Rc<VecModel<ToastView>>,
    notes_buttons: Rc<VecModel<SharedString>>,
    notes_lines: Rc<VecModel<NoteLine>>,
    filters: Rc<VecModel<FRow>>,
}

/// Replaces a model's rows, touching only those that changed (keeps the
/// elements and their animations alive).
fn sync<T: Clone + PartialEq + 'static>(m: &VecModel<T>, rows: Vec<T>) {
    if m.row_count() != rows.len() {
        m.set_vec(rows);
        return;
    }
    for (i, r) in rows.into_iter().enumerate() {
        if m.row_data(i).as_ref() != Some(&r) {
            m.set_row_data(i, r);
        }
    }
}

const PAGE: usize = 120;
const COVER_CELL: f32 = 166.0;
const PLAT_CELL: f32 = 176.0;
const GAME_ROW: f32 = 270.0;
const PLAT_ROW: f32 = 196.0;

/// New scroll offset so [start, start + len] is visible (with a margin),
/// moving as little as possible.
fn keep_visible(cur: f32, start: f32, len: f32, view: f32, max: f32, margin: f32) -> f32 {
    let mut s = cur;
    if start - margin < s {
        s = start - margin;
    } else if start + len + margin > s + view {
        s = start + len + margin - view;
    }
    s.clamp(0.0, max.max(0.0))
}
const COVER: (u32, u32) = (300, 420);

fn api() -> Option<Arc<Api>> {
    API.get().cloned()
}

impl App {
    // ---------------------------------------------------------- images

    fn image(&mut self, url: &Option<String>, size: (u32, u32)) -> Option<slint::Image> {
        let url = url.as_ref()?;
        if let Some(img) = self.imgs.get(url) {
            return Some(img);
        }
        if self.imgs.failed.contains(url) || !self.imgs.pending.insert(url.clone()) {
            return None;
        }
        let api = api()?;
        let url = url.clone();
        rt().spawn(async move {
            let res = images::fetch(&api, &url, size.0, size.1).await;
            post(move |app| match res {
                Ok(buf) => app.imgs.put(url, slint::Image::from_rgba8(buf)),
                Err(_) => {
                    app.imgs.pending.remove(&url);
                    app.imgs.failed.insert(url);
                }
            });
        });
        None
    }

    fn backdrop_image(&mut self, url: &str) -> Option<slint::Image> {
        let key = format!("bd:{url}");
        if let Some(img) = self.imgs.get(&key) {
            return Some(img);
        }
        if self.imgs.failed.contains(&key) || !self.imgs.pending.insert(key.clone()) {
            return None;
        }
        let api = api()?;
        let url = url.to_string();
        rt().spawn(async move {
            let res = images::backdrop(&api, &url).await;
            post(move |app| match res {
                Ok(buf) => app.imgs.put(key, slint::Image::from_rgba8(buf)),
                Err(_) => {
                    app.imgs.pending.remove(&key);
                    app.imgs.failed.insert(key);
                }
            });
        });
        None
    }

    /// Cover of the focused game (RomM-style window backdrop).
    fn focused_cover(&self) -> Option<String> {
        match self.screen {
            Screen::Home => match self.home_row {
                0 => self.cont.get(self.home_focus[0]).and_then(|g| g.cover.clone()),
                2 => self.recent.get(self.home_focus[2]).and_then(|g| g.cover.clone()),
                _ => self.platforms.get(self.home_focus[1]).and_then(|p| self.slide_cover(p.id)),
            },
            Screen::Platforms => self.platforms.get(self.platform_focus).and_then(|p| self.slide_cover(p.id)),
            Screen::Platform => self.games.get(self.games_focus).cloned().flatten().and_then(|g| g.cover),
            Screen::Game => self.game.as_ref().and_then(|d| d.game.cover.clone()),
            Screen::Settings => None,
            Screen::Search if self.search_part == 1 => self.search_results.get(self.search_focus).and_then(|g| g.cover.clone()),
            Screen::Search => None,
        }
    }

    fn slide_cover(&self, platform: u64) -> Option<String> {
        let list = self.slides.get(&platform)?;
        (!list.is_empty()).then(|| list[self.slide % list.len()].clone())
    }

    /// Focused platform: loads a few of its covers for the backdrop slideshow.
    fn load_slides(&mut self) {
        let p = match self.screen {
            Screen::Home if self.home_row == 1 => self.platforms.get(self.home_focus[1]),
            Screen::Platforms => self.platforms.get(self.platform_focus),
            _ => None,
        };
        let Some(p) = p.cloned() else { return };
        if self.slides.contains_key(&p.id) || !self.slides_loading.insert(p.id) {
            return;
        }
        let Some(api) = api() else { return };
        rt().spawn(async move {
            // A spread of the library, not only the first letters.
            let offset = if p.count > 40 { (p.count as usize / 3).min(p.count as usize - 24) } else { 0 };
            let res = api.platform_page(p.id, offset, 24, &[]).await;
            post(move |app| {
                let mut urls: Vec<String> = res.map(|(l, _)| l.into_iter().filter_map(|g| g.cover).collect()).unwrap_or_default();
                // Simple shuffle (no extra crate): rotate by the platform id.
                if !urls.is_empty() {
                    let k = (p.id as usize * 7) % urls.len();
                    urls.rotate_left(k);
                }
                app.slides.insert(p.id, urls);
            });
        });
    }

    /// Cross-fades to the focused cover once its backdrop is ready; keeps the
    /// previous one meanwhile (no flash to black while scrolling).
    fn update_backdrop(&mut self) {
        let want = self.focused_cover();
        let now = std::time::Instant::now();
        if want != self.bd_want {
            self.bd_want = want.clone();
            self.bd_want_since = now;
        }
        if want == self.bd[self.bd_active] {
            return;
        }
        // Fade only once the selection has settled (0.2 s) and the previous
        // fade (0.9 s) is over: a layer still fading is never swapped.
        let settle = std::time::Duration::from_millis(200);
        let fade = std::time::Duration::from_millis(950);
        let wait = settle.saturating_sub(now - self.bd_want_since).max(fade.saturating_sub(now - self.bd_flip));
        if !wait.is_zero() {
            if !self.bd_tick {
                self.bd_tick = true;
                rt().spawn(async move {
                    tokio::time::sleep(wait + std::time::Duration::from_millis(10)).await;
                    post(|app| app.bd_tick = false);
                });
            }
            return;
        }
        let ready = match &want {
            Some(u) => {
                let u = u.clone();
                self.backdrop_image(&u).is_some()
            }
            None => true,
        };
        if !ready {
            return;
        }
        let next = 1 - self.bd_active;
        self.bd[next] = want;
        self.bd_active = next;
        self.bd_flip = now;
        let img = |app: &mut App, i: usize| {
            app.bd[i].clone().and_then(|u| app.imgs.get(&format!("bd:{u}"))).unwrap_or_default()
        };
        let (a, b) = (img(self, 0), img(self, 1));
        self.ui.set_bg_a(a);
        self.ui.set_bg_b(b);
        self.ui.set_bg_active(self.bd_active as i32);
        self.ui.set_bg_on(self.bd[self.bd_active].is_some());
    }

    fn icon(&mut self, p: &Platform) -> Option<slint::Image> {
        if let Some(i) = self.icons.get(&p.slug) {
            return i.clone();
        }
        let i = images::platform_icon(&self.icon_dirs, &p.slug, &p.fs_slug);
        self.icons.insert(p.slug.clone(), i.clone());
        i
    }

    fn playable(&self, slug: &str) -> bool {
        self.support.get(slug).copied().unwrap_or(false)
    }

    fn game_tile(&mut self, g: &Game, index: usize) -> Tile {
        let img = self.image(&g.cover, COVER);
        Tile {
            id: g.id as i32,
            title: g.name.clone().into(),
            subtitle: g.platform_name.clone().into(),
            has_image: img.is_some(),
            image: img.unwrap_or_default(),
            playable: self.playable(&g.platform_slug),
            local: self.dl_badge(g),
            index: index as i32,
        }
    }

    fn platform_tile(&mut self, p: &Platform, index: usize) -> Tile {
        let img = self.icon(p);
        Tile {
            id: p.id as i32,
            title: p.name.clone().into(),
            subtitle: format!("{} jeu{}", p.count, if p.count > 1 { "x" } else { "" }).into(),
            has_image: img.is_some(),
            image: img.unwrap_or_default(),
            playable: self.playable(&p.slug),
            local: 0,
            index: index as i32,
        }
    }

    fn view(&self) -> (f32, f32) {
        let w = self.ui.window();
        let (s, f) = (w.size(), w.scale_factor());
        (s.width as f32 / f, s.height as f32 / f)
    }

    /// Scroll limits and item spans of each area, for `area` focus `i`.
    fn span(&self, area: usize, i: usize) -> (f32, f32, f32, f32, f32) {
        let (w, h) = self.view();
        let row = |n: usize, cell: f32| (56.0 + i as f32 * cell, cell - 16.0, w, n as f32 * cell + 112.0 - w, 56.0);
        match area {
            0 => row(self.cont.len(), COVER_CELL),
            1 => row(self.platforms.len(), PLAT_CELL),
            2 => row(self.recent.len(), COVER_CELL),
            3 => {
                let cols = self.ui.get_plat_cols().max(1) as usize;
                let rows = self.platforms.len().div_ceil(cols);
                let view = h - 80.0;
                (60.0 + (i / cols) as f32 * PLAT_ROW, 180.0, view, 100.0 + rows as f32 * PLAT_ROW - view, 24.0)
            }
            4 => {
                let cols = self.ui.get_game_cols().max(1) as usize;
                let rows = self.games_total.div_ceil(cols);
                let view = h - 80.0 - 84.0;
                (16.0 + (i / cols) as f32 * GAME_ROW, 262.0, view, 40.0 + rows as f32 * GAME_ROW - view, 24.0)
            }
            6 => {
                // Home rows: heights 326 / 256 / 326.
                let starts = [0.0, 326.0, 582.0];
                let lens = [326.0, 256.0, 326.0];
                let view = h - 80.0;
                (starts[i.min(2)], lens[i.min(2)], view, 908.0 + 60.0 - view, 0.0)
            }
            _ => row(self.search_results.len(), COVER_CELL),
        }
    }

    /// Scrolls each area to its focus when that focus changed.
    fn follow(&mut self) {
        // Window not shown yet (size 0): nothing to measure against.
        let (w, h) = self.view();
        if w < 200.0 || h < 200.0 {
            return;
        }
        let focus = [
            self.home_focus[0],
            self.home_focus[1],
            self.home_focus[2],
            self.platform_focus,
            self.games_focus,
            self.search_focus,
            self.home_row,
        ];
        for (area, f) in focus.into_iter().enumerate() {
            if self.followed[area] == f as i64 {
                continue;
            }
            self.followed[area] = f as i64;
            let (start, len, view, max, margin) = self.span(area, f);
            self.scroll[area] = keep_visible(self.scroll[area], start, len, view, max, margin);
        }
        // Lists change size (a filter, a refresh, a bigger window) without the
        // focus moving: keep every scroll inside its content, as the old
        // Flickables did on their own.
        for area in 0..7 {
            let (_, _, _, max, _) = self.span(area, 0);
            self.scroll[area] = self.scroll[area].clamp(0.0, max.max(0.0));
        }
    }

    fn wheel(&mut self, dy: f32, dx: f32) {
        let area = match self.screen {
            // Vertical wheel scrolls the page, horizontal the hovered row.
            Screen::Home if dx.abs() > dy.abs() => self.home_row.min(2),
            Screen::Home => 6,
            Screen::Platforms => 3,
            Screen::Platform => 4,
            Screen::Search => 5,
            Screen::Game => {
                if self.set.picker.is_none() {
                    self.gp_wheel(dy);
                }
                return;
            }
            Screen::Settings => {
                if self.set.picker.is_none() {
                    self.set.scroll = (self.set.scroll - dy).max(0.0);
                }
                return;
            }
        };
        let d = if dx.abs() > dy.abs() { dx } else { dy };
        let focus = self.followed[area].max(0) as usize;
        let (_, _, _, max, _) = self.span(area, focus);
        // Shift + wheel on rows gives dx; plain wheel over a row scrolls the page.
        self.scroll[area] = (self.scroll[area] - d).clamp(0.0, max.max(0.0));
    }

    fn hovered(&mut self, zone: i32, i: usize) {
        if self.last_nav.elapsed() < std::time::Duration::from_millis(450) {
            return;
        }
        self.zone = 1;
        match zone {
            0 | 1 | 2 => {
                self.home_row = zone as usize;
                self.home_focus[zone as usize] = i;
            }
            3 => self.platform_focus = i,
            4 => self.games_focus = i,
            _ => {
                self.search_part = 1;
                self.search_focus = i;
            }
        }
        // The mouse moved the focus: mark it followed so nothing scrolls.
        self.followed = [
            self.home_focus[0] as i64,
            self.home_focus[1] as i64,
            self.home_focus[2] as i64,
            self.platform_focus as i64,
            self.games_focus as i64,
            self.search_focus as i64,
            self.home_row as i64,
        ];
        self.slide = 0;
    }

    // ---------------------------------------------------------- render

    fn render(&mut self) {
        self.follow();
        let cont: Vec<Game> = self.cont.clone();
        let rows: Vec<Tile> = cont.iter().enumerate().map(|(i, g)| self.game_tile(g, i)).collect();
        sync(&self.models.cont, rows);
        let recent: Vec<Game> = self.recent.clone();
        let rows: Vec<Tile> = recent.iter().enumerate().map(|(i, g)| self.game_tile(g, i)).collect();
        sync(&self.models.recent, rows);
        let found: Vec<Game> = self.search_results.clone();
        let rows: Vec<Tile> = found.iter().enumerate().map(|(i, g)| self.game_tile(g, i)).collect();
        sync(&self.models.search, rows);
        let plats = self.platforms.clone();
        let rows: Vec<Tile> = plats.iter().enumerate().map(|(i, p)| self.platform_tile(p, i)).collect();
        sync(&self.models.plats_row, rows.clone());
        sync(&self.models.plat_grid, rows);

        // Game grid: only the rows around the focus exist (virtualization).
        if self.screen == Screen::Platform {
            let cols = self.ui.get_game_cols().max(1) as usize;
            let vis = self.ui.get_game_rows_visible().max(1) as usize;
            let top = (self.scroll[4] / GAME_ROW) as usize;
            let first = top.saturating_sub(2) * cols;
            let last = ((top + vis + 3) * cols).min(self.games_total);
            let mut rows = Vec::new();
            let mut missing = Vec::new();
            for i in first..last {
                match self.games.get(i).cloned().flatten() {
                    Some(g) => rows.push(self.game_tile(&g, i)),
                    None => {
                        missing.push(i / PAGE);
                        rows.push(Tile { index: i as i32, title: "…".into(), ..Default::default() });
                    }
                }
            }
            sync(&self.models.games, rows);
            missing.dedup();
            for page in missing {
                self.load_page(page);
            }
        }

        let ui = &self.ui;
        ui.set_screen(self.screen as i32);
        ui.set_zone(self.zone);
        ui.set_tab_focus(self.tab_focus);
        ui.set_online(self.online);
        ui.set_status(self.status.clone().into());
        ui.set_user_initial(self.username.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or("?".into()).into());
        ui.set_home_row(self.home_row as i32);
        ui.set_home_focus(ModelRc::new(VecModel::from(self.home_focus.iter().map(|v| *v as i32).collect::<Vec<_>>())));
        ui.set_platform_focus(self.platform_focus as i32);
        ui.set_games_total(self.games_total as i32);
        ui.set_games_focus(self.games_focus as i32);
        if let Some(p) = self.plat.clone() {
            let ui = &self.ui;
            ui.set_plat_title(p.name.clone().into());
            let sub = if self.flt.f.active() {
                format!("{} jeux sur {}  ·  filtrés", self.games_total, p.count)
            } else {
                format!("{} jeux", self.games_total.max(p.count as usize))
            };
            ui.set_plat_sub(sub.into());
            let icon = self.icon(&p).unwrap_or_default();
            self.ui.set_plat_icon(icon);
        }
        let avatar = self.avatar.clone();
        let av = self.image(&avatar, (128, 128));
        self.ui.set_has_avatar(av.is_some());
        self.ui.set_avatar(av.unwrap_or_default());
        self.render_game();
        let cover = if self.launch.active { self.image(&self.launch.cover.clone(), COVER) } else { None };
        let ui = &self.ui;
        ui.set_game_focus(self.game_focus);
        let l = &self.launch;
        ui.set_launch(LaunchView {
            active: l.active,
            rom_id: if l.active && self.game.as_ref().is_some_and(|d| d.game.id == l.rom_id) { l.rom_id as i32 } else { -1 },
            title: l.title.clone().into(),
            label: l.label.clone().into(),
            progress: l.progress,
            indeterminate: l.indeterminate,
            era: l.era,
            step: l.step,
            error: l.error.clone().into(),
            running: l.running,
            exited: l.exited,
            has_cover: cover.is_some(),
            cover: cover.unwrap_or_default(),
        });
        self.render_controls();
        self.render_ingame();
        self.render_filters();
        ui.set_show_stats(self.stats);
        ui.set_scroll_home(self.scroll[6]);
        ui.set_scroll_cont(self.scroll[0]);
        ui.set_scroll_plats_row(self.scroll[1]);
        ui.set_scroll_recent(self.scroll[2]);
        ui.set_scroll_plat_grid(self.scroll[3]);
        ui.set_scroll_games(self.scroll[4]);
        ui.set_scroll_search(self.scroll[5]);
        ui.set_current_tab(self.tab);
        // Server stats: games and platforms available.
        let games: u64 = self.platforms.iter().map(|p| p.count).sum();
        let n = self.platforms.len();
        let fr = |v: u64| {
            let s = v.to_string();
            let mut out = String::new();
            for (i, c) in s.chars().enumerate() {
                if i > 0 && (s.len() - i) % 3 == 0 {
                    out.push(' ');
                }
                out.push(c);
            }
            out
        };
        ui.set_stats_line(if n == 0 { "".into() } else {
            format!("{} jeux · {} plateforme{}", fr(games), n, if n > 1 { "s" } else { "" }).into()
        });
        ui.set_search_query(self.search_query.clone().into());
        ui.set_kb_focus(self.kb_focus as i32);
        ui.set_search_part(self.search_part as i32);
        ui.set_search_focus(self.search_focus as i32);
        ui.set_searching(self.searching);
        if self.screen == Screen::Settings {
            self.render_settings();
        }
        self.render_picker();
        self.render_login();
        self.render_updates();
        self.render_downloads();
        self.render_social();
        self.render_mii();
        self.load_slides();
        self.update_backdrop();
        sync(&self.models.hints, self.hints());
    }

    fn hints(&self) -> Vec<Hint> {
        let h = |b: &str, l: &str| Hint { button: b.into(), label: l.into() };
        let mut v = Vec::new();
        if self.login.open {
            self.login_hints(&mut v);
            return v;
        }
        if self.mii.open {
            self.mii_hints(&mut v);
            return v;
        }
        if let Some(d) = &self.upd.dialog {
            if !d.buttons.is_empty() {
                v.push(h("A", "Valider"));
                v.push(h("B", if d.kind == updates::Kind::Offer { "Plus tard" } else { "Fermer" }));
            }
            return v;
        }
        if self.set.picker.is_some() {
            v.push(h("A", "Choisir"));
            v.push(h("B", "Fermer"));
            return v;
        }
        if self.screen == Screen::Settings && self.zone == 1 {
            self.settings_hints(&mut v);
            return v;
        }
        if self.zone == 0 {
            v.push(h("A", "Ouvrir"));
        } else {
            match self.screen {
                Screen::Home if self.home_row == 1 => v.push(h("A", "Ouvrir")),
                Screen::Home => v.push(h("A", "Voir le jeu")),
                Screen::Platforms => v.push(h("A", "Ouvrir")),
                Screen::Platform if self.flt.open => {
                    v.push(h("A", "Choisir"));
                    v.push(h("X", "Tout effacer"));
                }
                Screen::Platform => {
                    v.push(h("A", "Voir le jeu"));
                    v.push(h("X", "Filtres"));
                    v.push(h("LT", "Page"));
                }
                Screen::Game => {
                    v.push(h("A", if self.gp.row == 3 && matches!(self.gp.tab, 1 | 4) { "Gérer" } else { "Valider" }));
                    v.push(h("RB", "Onglets"));
                    v.push(h("RT", "Jeu suivant"));
                }
                Screen::Search if self.search_part == 0 => {
                    v.push(h("A", "Saisir"));
                    v.push(h("X", "Effacer"));
                }
                Screen::Search => v.push(h("A", "Voir le jeu")),
                Screen::Settings => {}
            }
        }
        if self.launch.active && !self.launch.running && self.launch.error.is_empty() && self.screen == Screen::Game {
            v.push(h("B", "Annuler le lancement"));
        } else if !self.back.is_empty() {
            v.push(h("B", "Retour"));
        }
        if self.screen != Screen::Search {
            v.push(h("Y", "Rechercher"));
        }
        // LB / RB are already shown around the tabs at the top.
        v
    }

    // ---------------------------------------------------------- data

    fn load_page(&mut self, page: usize) {
        let Some(p) = self.plat.clone() else { return };
        if !self.pages_loading.insert(page) {
            return;
        }
        let Some(api) = api() else { return };
        // Filters (filters.rs): nothing can match, no request.
        let Some(q) = self.flt.f.query(&self.dl.local) else {
            self.games.clear();
            self.games_total = 0;
            self.status.clear();
            return;
        };
        let want = self.flt.f.clone();
        // "Sur cet appareil": RomM then ignores the console, so all the games
        // here come in one page and only this console's are kept.
        let local = want.local;
        if local && page > 0 {
            return;
        }
        rt().spawn(async move {
            let res = if local {
                api.platform_page(p.id, 0, 500, &q).await.map(|(l, _)| {
                    let l: Vec<_> = l.into_iter().filter(|g| g.platform_slug == p.slug).collect();
                    let n = l.len() as u64;
                    (l, n)
                })
            } else {
                api.platform_page(p.id, page * PAGE, PAGE, &q).await
            };
            post(move |app| {
                // Another console, or other filters since.
                if app.plat.as_ref().map(|x| x.id) != Some(p.id) || app.flt.f != want {
                    return;
                }
                match res {
                    Ok((list, total)) => {
                        app.games_total = total as usize;
                        app.games.resize(app.games_total, None);
                        for (k, g) in list.into_iter().enumerate() {
                            if let Some(slot) = app.games.get_mut(page * PAGE + k) {
                                *slot = Some(g);
                            }
                        }
                        app.status.clear();
                    }
                    Err(e) => {
                        app.pages_loading.remove(&page);
                        app.status = e;
                    }
                }
            });
        });
    }

    fn open_platform(&mut self, p: Platform) {
        let icon = self.icon(&p);
        self.morph(icon);
        self.push(Screen::Platform);
        self.games = vec![None; p.count as usize];
        self.games_total = p.count as usize;
        self.games_focus = 0;
        self.scroll[4] = 0.0;
        self.followed[4] = -1;
        self.pages_loading.clear();
        self.plat = Some(p);
        self.filters_reset();
        self.load_page(0);
    }

    fn open_game(&mut self, g: Game) {
        self.gp.src = self.gp_source(g.id);
        self.push(Screen::Game);
        self.load_game(g);
    }

    /// Shows a game on the (already open) game page and fetches its details.
    fn load_game(&mut self, g: Game) {
        self.gp_reset();
        self.game = Some(romm::Detail { game: g.clone(), cover_large: None, summary: String::new(), extra: Default::default() });
        let Some(api) = api() else {
            self.game_opened();
            return;
        };
        // The copy kept on this device first: the page fills in at once.
        if let Some(mut d) = api.detail_cached(g.id) {
            if d.game.platform_name.is_empty() {
                d.game.platform_name = g.platform_name.clone();
            }
            self.game = Some(d);
            self.gp.rev += 1;
        }
        self.game_opened();
        rt().spawn(async move {
            let res = api.detail(g.id).await;
            post(move |app| {
                if let Ok(d) = res
                    && app.game.as_ref().is_some_and(|x| x.game.id == d.game.id)
                {
                    let mut d = d;
                    if d.game.platform_name.is_empty() {
                        d.game.platform_name = g.platform_name.clone();
                    }
                    app.game = Some(d);
                    app.gp.rev += 1;
                }
            });
        });
    }

    fn type_text(&mut self, t: &str) {
        self.search_query.push_str(&t.to_lowercase());
        self.schedule_search();
    }

    fn erase(&mut self) {
        self.search_query.pop();
        self.schedule_search();
    }

    /// Searches 300 ms after the last change.
    fn schedule_search(&mut self) {
        self.search_seq += 1;
        let seq = self.search_seq;
        let q = self.search_query.trim().to_string();
        if q.is_empty() {
            self.search_results.clear();
            self.searching = false;
            return;
        }
        self.searching = true;
        let Some(api) = api() else { return };
        rt().spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            let res = api.search(&q).await;
            post(move |app| {
                if app.search_seq != seq {
                    return;
                }
                app.searching = false;
                match res {
                    Ok(list) => {
                        app.search_results = list;
                        app.search_focus = 0;
                    }
                    Err(e) => app.status = e,
                }
            });
        });
    }

    fn press_key(&mut self, i: usize) {
        self.kb_focus = i;
        let label = self.kb.get(i).map(|k| k.label.to_string()).unwrap_or_default();
        match label.as_str() {
            "Espace" => self.type_text(" "),
            "Effacer" => self.erase(),
            "Résultats" => {
                if !self.search_results.is_empty() {
                    self.search_part = 1;
                }
            }
            l => self.type_text(l),
        }
    }

    /// Key in the row above/below whose span holds the current key's centre.
    fn kb_vertical(&self, dir: i32) -> Option<usize> {
        let k = self.kb.get(self.kb_focus)?;
        let row = k.row + dir;
        let centre = k.col + k.w / 2.0;
        self.kb
            .iter()
            .enumerate()
            .filter(|(_, x)| x.row == row)
            .min_by(|(_, a), (_, b)| {
                let da = (a.col + a.w / 2.0 - centre).abs();
                let db = (b.col + b.w / 2.0 - centre).abs();
                da.total_cmp(&db)
            })
            .map(|(i, _)| i)
    }

    fn push(&mut self, s: Screen) {
        if self.screen != s {
            self.back.push(self.screen);
        }
        self.screen = s;
        self.zone = 1;
    }

    fn go_back(&mut self) -> bool {
        match self.back.pop() {
            Some(s) => {
                self.screen = s;
                self.zone = 1;
                true
            }
            None => false,
        }
    }

    fn open_tab(&mut self, i: i32) {
        self.back.clear();
        self.screen = match i {
            0 => Screen::Home,
            1 => Screen::Platforms,
            _ => Screen::Search,
        };
        self.tab = i;
        self.tab_focus = i;
        if i == 2 {
            self.search_part = 0;
        }
    }

    // ---------------------------------------------------------- launch

    fn play(&mut self) {
        let Some(d) = &self.game else { return };
        if self.launch.active && self.launch.error.is_empty() {
            return;
        }
        if !self.engine_ok {
            self.status = "Moteur de lancement pas encore prêt…".into();
            return;
        }
        self.launch = Launch {
            active: true,
            rom_id: d.game.id,
            title: d.game.name.clone(),
            cover: d.game.cover.clone(),
            label: "Préparation…".into(),
            era: engine::era(&d.game.platform_slug),
            seq: self.launch.seq + 1,
            ..Default::default()
        };
        self.gp.controls_dismissed = 0;
        #[cfg(debug_assertions)]
        if let Ok(e) = std::env::var("AETHERPLAY_SIM_UI_LAUNCH") {
            self.sim_launch(e.parse().ok());
            return;
        }
        engine::launch(d.game.id);
    }

    /// Debug: `AETHERPLAY_SIM_UI_LAUNCH=<era 0-4>` (or anything else: eras in
    /// turn) fakes a whole launch on Jouer, through the real event path:
    /// ROM download, save, core, game running, end, save sent. No game.
    #[cfg(debug_assertions)]
    fn sim_launch(&mut self, era: Option<i32>) {
        static NEXT: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
        self.launch.era = era.unwrap_or_else(|| NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst) % 5);
        let (id, seq) = (self.launch.rom_id, self.launch.seq);
        let ev = move |st: Value| {
            let mut v = st;
            v["event"] = "launch-state".into();
            v["romId"] = id.into();
            v
        };
        rt().spawn(async move {
            let wait = |ms| tokio::time::sleep(std::time::Duration::from_millis(ms));
            let send = move |v: Value| post(move |app| if app.launch.seq >= seq && app.launch.active { app.engine_event(v) });
            wait(700).await;
            for i in 0..=40 {
                let total = 48_000_000.0;
                send(ev(serde_json::json!({ "status": "downloading", "stage": "rom", "progress": i as f64 / 40.0, "received": total * i as f64 / 40.0, "total": total })));
                wait(110).await;
            }
            send(ev(serde_json::json!({ "status": "downloading", "stage": "save" })));
            wait(900).await;
            send(ev(serde_json::json!({ "status": "downloading", "stage": "core", "core": "mupen64plus" })));
            wait(1100).await;
            send(ev(serde_json::json!({ "status": "running" })));
            wait(3500).await;
            send(ev(serde_json::json!({ "status": "exited", "exitCode": 0 })));
            wait(900).await;
            send(ev(serde_json::json!({ "status": "sync", "sync": { "action": "uploaded", "slot": "AetherPlay" } })));
        });
    }

    fn hide_launch_later(&mut self, ms: u64) {
        let seq = self.launch.seq;
        rt().spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
            post(move |app| {
                if app.launch.seq == seq {
                    app.launch.active = false;
                    pad::BLOCKED.store(false, std::sync::atomic::Ordering::SeqCst);
                }
            });
        });
    }

    fn engine_event(&mut self, v: Value) {
        match v["event"].as_str() {
            Some("install-progress") => self.install_progress(&v["data"]),
            Some("netplay") => self.netplay_event(&v["data"]),
            Some("ingame-menu") => self.ingame_event(&v["data"]),
            Some("aep-update") => self.update_offer(&v["data"]),
            Some("aep-update-progress") => self.update_progress(&v["data"]),
            Some("rom-download") => self.dl_event(&v["data"]),
            Some("support") => {
                if let Some(m) = v["map"].as_object() {
                    for (slug, a) in m {
                        self.support.insert(slug.clone(), a["supported"].as_bool().unwrap_or(false));
                    }
                }
            }
            Some("launch-result") if v["ok"] == false => {
                self.launch.seq += 1;
                self.launch.error = v["error"]["message"].as_str().unwrap_or("Lancement impossible").to_string();
                self.launch.running = false;
                if self.screen != Screen::Game {
                    let (t, e) = (self.launch.title.clone(), self.launch.error.clone());
                    self.notify(&format!("{t} : lancement impossible"), &e, 1);
                }
                pad::BLOCKED.store(false, std::sync::atomic::Ordering::SeqCst);
                self.hide_launch_later(8000);
            }
            Some("launch-state") => {
                let id = v["romId"].as_u64().unwrap_or(0);
                // A save sent in the background (pending upload, another
                // game): a notification, never the launch banner.
                if v["status"] == "sync" && (!self.launch.active || self.launch.rom_id != id) {
                    let name = match v["romName"].as_str() {
                        Some(n) => n.to_string(),
                        // The banner of this game already went away.
                        None if id == self.launch.rom_id => self.launch.title.clone(),
                        None => String::new(),
                    };
                    self.save_notif(&name, &v["sync"]);
                    return;
                }
                if !self.launch.active || self.launch.rom_id != id {
                    self.launch.active = true;
                    self.launch.rom_id = id;
                    self.launch.title = self.game.as_ref().map(|d| d.game.name.clone()).unwrap_or_default();
                    self.launch.exited = false;
                }
                self.launch.seq += 1;
                // After the game: the upload's outcome, then the banner goes.
                if v["status"] == "sync" && self.launch.exited {
                    self.launch.label = engine::sync_label(&v["sync"]);
                    let t = self.launch.title.clone();
                    self.save_notif(&t, &v["sync"]);
                    self.hide_launch_later(4000);
                    return;
                }
                self.launch.label = engine::label(&v);
                match v["status"].as_str() {
                    Some("downloading") => {
                        // One bar for the whole launch: each step owns a slice
                        // and the bar never goes back.
                        let raw = match v["stage"].as_str().unwrap_or("") {
                            "rom" | "extract" => 0,
                            "save" | "state" => 1,
                            "core" | "firmware" | "emulator" => 2,
                            _ if v["progress"].is_number() => 0,
                            _ => self.launch.step,
                        };
                        let step = raw.max(self.launch.step).min(2);
                        let (lo, hi) = [(0.0, 0.70), (0.70, 0.80), (0.80, 0.92)][step as usize];
                        // A late event of an earlier step adds nothing.
                        let q = if raw == step { v["progress"].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) as f32 } else { 0.0 };
                        self.launch.step = step;
                        self.launch.progress = self.launch.progress.max(lo + (hi - lo) * q);
                        self.launch.indeterminate = false;
                        self.launch.error.clear();
                    }
                    Some("running") => {
                        self.launch.step = 3;
                        self.launch.progress = 1.0;
                        self.launch.running = true;
                        pad::BLOCKED.store(true, std::sync::atomic::Ordering::SeqCst);
                    }
                    Some("exited") => {
                        self.launch.running = true;
                        self.launch.exited = true;
                        pad::BLOCKED.store(false, std::sync::atomic::Ordering::SeqCst);
                        self.refresh_home();
                        self.hide_launch_later(4000);
                    }
                    Some("sync") => {
                        let t = self.launch.title.clone();
                        self.save_notif(&t, &v["sync"]);
                    }
                    Some("failed") => {
                        self.launch.running = false;
                        self.launch.error = v["error"]["message"].as_str().unwrap_or("Échec du lancement").to_string();
                        pad::BLOCKED.store(false, std::sync::atomic::Ordering::SeqCst);
                        self.hide_launch_later(8000);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn ask_support(&self) {
        if self.engine_ok && !self.platforms.is_empty() {
            engine::support(self.platforms.iter().map(|p| p.slug.clone()).collect());
        }
    }

    fn refresh_home(&self) {
        let Some(api) = api() else { return };
        rt().spawn(async move {
            let (p, c, r) = tokio::join!(api.platforms(), api.continue_playing(), api.recently_added());
            let online = p.is_ok();
            post(move |app| {
                app.online = online;
                if let Ok(p) = p {
                    app.platforms = p;
                    app.ask_support();
                    app.update_poll();
                }
                if let Ok(c) = c {
                    app.cont = c;
                }
                if let Ok(r) = r {
                    app.recent = r;
                }
                if online {
                    app.status.clear();
                    save_home(&app.platforms, &app.cont, &app.recent);
                } else if app.platforms.is_empty() {
                    app.status = "Serveur RomM injoignable".into();
                }
            });
        });
    }

    // ---------------------------------------------------------- navigation

    fn action(&mut self, a: Action) {
        self.last_nav = std::time::Instant::now();
        sounds::play(match a {
            Action::Up | Action::Down | Action::Left | Action::Right => sounds::Sound::Move,
            Action::Lb | Action::Rb | Action::Lt | Action::Rt => sounds::Sound::Tab,
            Action::A | Action::Start => sounds::Sound::Select,
            Action::B => sounds::Sound::Back,
            _ => sounds::Sound::Move,
        });
        // The in-game menu (game paused) takes every button.
        if self.ingame_action(a) {
            return;
        }
        // The Mii editor takes every button while it is open.
        if self.mii_action(a) {
            return;
        }
        if self.login.open {
            self.login_action(a);
            return;
        }
        // The update / notes window takes every button.
        if self.updates_action(a) {
            return;
        }
        // The controls sheet takes every button (B / A close it).
        if self.controls_action(a) {
            return;
        }
        // A settings choice list or a controller being moved takes every button.
        if self.set.picker.is_some() || (self.screen == Screen::Settings && self.zone == 1 && self.set.moving.is_some()) {
            self.settings_action(a);
            return;
        }
        // The filters panel of a console page.
        if self.filters_action(a) {
            return;
        }
        if a == Action::Start && self.screen != Screen::Settings && !(self.screen == Screen::Search && self.zone == 1 && self.search_part == 0) {
            self.open_settings();
            return;
        }
        // Tabs from anywhere.
        match a {
            Action::Y => {
                if self.screen == Screen::Search {
                    self.schedule_search();
                } else {
                    self.open_tab(2);
                    self.zone = 1;
                }
                return;
            }
            Action::Lb | Action::Rb if self.screen == Screen::Game && self.zone == 1 => {
                self.gp_action(a);
                return;
            }
            Action::Lb | Action::Rb => {
                let cur = self.tab;
                let next = if a == Action::Rb { (cur + 1).min(2) } else { (cur - 1).max(0) };
                let at_root = matches!(self.screen, Screen::Home | Screen::Platforms | Screen::Search);
                if next != cur || !at_root {
                    self.open_tab(next);
                    self.zone = 1;
                }
                return;
            }
            _ => {}
        }
        if a == Action::Select {
            self.toggle_fullscreen();
            return;
        }
        if self.zone == 0 {
            match a {
                Action::Left => self.tab_focus = (self.tab_focus - 1).max(0),
                // 3: notifications, 4: settings, right of the tabs.
                Action::Right => self.tab_focus = (self.tab_focus + 1).min(4),
                Action::Down => self.zone = 1,
                Action::A if self.tab_focus == 3 => self.open_notifications(),
                Action::A if self.tab_focus == 4 => self.open_settings(),
                Action::A => {
                    self.open_tab(self.tab_focus);
                    self.zone = 1;
                }
                Action::B => {
                    if !self.go_back() {
                        self.zone = 1;
                    }
                }
                _ => {}
            }
            return;
        }
        let to_top = |app: &mut App| {
            app.zone = 0;
            app.tab_focus = app.tab;
        };
        match self.screen {
            Screen::Home => {
                let lens = [self.cont.len(), self.platforms.len(), self.recent.len()];
                let r = self.home_row;
                match a {
                    Action::Left => self.home_focus[r] = self.home_focus[r].saturating_sub(1),
                    Action::Right => self.home_focus[r] = (self.home_focus[r] + 1).min(lens[r].saturating_sub(1)),
                    Action::Up => match (0..r).rev().find(|&i| lens[i] > 0) {
                        Some(i) => self.home_row = i,
                        None => to_top(self),
                    },
                    Action::Down => {
                        if let Some(i) = (r + 1..3).find(|&i| lens[i] > 0) {
                            self.home_row = i;
                        }
                    }
                    Action::A => {
                        let i = self.home_focus[r];
                        match r {
                            0 => {
                                if let Some(g) = self.cont.get(i).cloned() {
                                    self.open_game(g)
                                }
                            }
                            1 => {
                                if let Some(p) = self.platforms.get(i).cloned() {
                                    self.open_platform(p)
                                }
                            }
                            _ => {
                                if let Some(g) = self.recent.get(i).cloned() {
                                    self.open_game(g)
                                }
                            }
                        }
                    }
                    Action::B => to_top(self),
                    _ => {}
                }
            }
            Screen::Platforms => {
                let cols = self.ui.get_plat_cols().max(1) as usize;
                let n = self.platforms.len();
                let f = &mut self.platform_focus;
                match a {
                    Action::Left if *f % cols > 0 => *f -= 1,
                    Action::Right if *f % cols + 1 < cols && *f + 1 < n => *f += 1,
                    Action::Up if *f >= cols => *f -= cols,
                    Action::Up => to_top(self),
                    Action::Down if *f + cols < n => *f += cols,
                    // Last, shorter row: go to its last tile.
                    Action::Down if (*f / cols + 1) * cols < n => *f = n - 1,
                    Action::A => {
                        if let Some(p) = self.platforms.get(self.platform_focus).cloned() {
                            self.open_platform(p)
                        }
                    }
                    Action::B => to_top(self),
                    _ => {}
                }
            }
            Screen::Platform => {
                let cols = self.ui.get_game_cols().max(1) as usize;
                let page = cols * self.ui.get_game_rows_visible().max(1) as usize;
                let n = self.games_total;
                let f = &mut self.games_focus;
                match a {
                    Action::Left if *f % cols > 0 => *f -= 1,
                    Action::Right if *f % cols + 1 < cols && *f + 1 < n => *f += 1,
                    Action::Up if *f >= cols => *f -= cols,
                    Action::Up => to_top(self),
                    Action::Down if *f + cols < n => *f += cols,
                    Action::Down if (*f / cols + 1) * cols < n => *f = n - 1,
                    Action::Lt => *f = f.saturating_sub(page),
                    Action::Rt => *f = (*f + page).min(n.saturating_sub(1)),
                    Action::A => {
                        if let Some(Some(g)) = self.games.get(self.games_focus).cloned() {
                            self.open_game(g)
                        }
                    }
                    Action::B => {
                        self.go_back();
                    }
                    Action::X => self.filters_open(),
                    _ => {}
                }
            }
            Screen::Search if self.search_part == 0 => {
                let row = self.kb.get(self.kb_focus).map(|k| k.row).unwrap_or(0);
                match a {
                    Action::Left => {
                        if self.kb_focus > 0 && self.kb[self.kb_focus - 1].row == row {
                            self.kb_focus -= 1;
                        }
                    }
                    Action::Right => {
                        if self.kb.get(self.kb_focus + 1).is_some_and(|k| k.row == row) {
                            self.kb_focus += 1;
                        }
                    }
                    Action::Up => match self.kb_vertical(-1) {
                        Some(i) => self.kb_focus = i,
                        None => to_top(self),
                    },
                    Action::Down => match self.kb_vertical(1) {
                        Some(i) => self.kb_focus = i,
                        None if !self.search_results.is_empty() => self.search_part = 1,
                        None => {}
                    },
                    Action::A => self.press_key(self.kb_focus),
                    Action::X => self.erase(),
                    Action::B => {
                        if self.search_query.is_empty() {
                            to_top(self);
                        } else {
                            self.erase();
                        }
                    }
                    Action::Start => {
                        if !self.search_results.is_empty() {
                            self.search_part = 1;
                        }
                    }
                    _ => {}
                }
            }
            Screen::Settings => self.settings_action(a),
            Screen::Search => {
                let n = self.search_results.len();
                match a {
                    Action::Left => self.search_focus = self.search_focus.saturating_sub(1),
                    Action::Right => self.search_focus = (self.search_focus + 1).min(n.saturating_sub(1)),
                    Action::Up | Action::B => self.search_part = 0,
                    Action::X => {
                        self.search_part = 0;
                        self.erase();
                    }
                    Action::A => {
                        if let Some(g) = self.search_results.get(self.search_focus).cloned() {
                            self.open_game(g)
                        }
                    }
                    _ => {}
                }
            }
            Screen::Game => match a {
                _ if a != Action::B && self.gp_action(a) => {}
                Action::Up => to_top(self),
                Action::B => {
                    if self.launch.active && !self.launch.running && self.launch.error.is_empty() {
                        engine::cancel(self.launch.rom_id);
                        self.launch.label = "Annulation…".into();
                    } else {
                        self.go_back();
                    }
                }
                _ => {}
            },
        }
    }

    pub fn toggle_fullscreen(&mut self) {
        let w = self.ui.window();
        let on = !w.is_fullscreen();
        w.set_fullscreen(on);
        self.ui.set_fullscreen(on);
        romm::set_app_fullscreen(on);
    }

    fn key(&mut self, text: &str) -> bool {
        if self.login.open {
            return self.login_text(text);
        }
        if self.mii_text(text) {
            return true;
        }
        if self.mii.open && (text == "y" || text == "Y") {
            self.action(Action::Y);
            return true;
        }
        use slint::platform::Key;
        let k = |key: Key| SharedString::from(key) == text;
        if self.screen == Screen::Search {
            if k(Key::Backspace) && !self.search_query.is_empty() {
                self.erase();
                return true;
            }
            let printable = text.chars().count() == 1 && text.chars().all(|c| !c.is_control() && !('\u{e000}'..='\u{f8ff}').contains(&c));
            if printable && !(text == " " && self.search_part == 1) {
                self.search_part = 0;
                self.zone = 1;
                self.type_text(text);
                return true;
            }
        }
        let a = if k(Key::UpArrow) {
            Action::Up
        } else if k(Key::DownArrow) {
            Action::Down
        } else if k(Key::LeftArrow) {
            Action::Left
        } else if k(Key::RightArrow) {
            Action::Right
        } else if k(Key::Return) || text == " " {
            Action::A
        } else if k(Key::Escape) || k(Key::Backspace) {
            Action::B
        } else if k(Key::PageUp) {
            Action::Lt
        } else if k(Key::PageDown) {
            Action::Rt
        } else if k(Key::Tab) {
            Action::Rb
        } else if k(Key::Backtab) {
            Action::Lb
        } else if text == "q" || text == "a" {
            Action::Lb
        } else if text == "x" {
            Action::X
        } else if text == "e" {
            Action::Rb
        } else if k(Key::F3) {
            self.stats = !self.stats;
            return true;
        } else if k(Key::F11) {
            self.toggle_fullscreen();
            return true;
        } else {
            return false;
        };
        self.action(a);
        true
    }
}

// ------------------------------------------------------------------ keyboard

/// On-screen AZERTY keyboard for the controller.
fn keyboard() -> Vec<KbKey> {
    let mut v = Vec::new();
    for (row, keys) in ["1234567890", "AZERTYUIOP", "QSDFGHJKLM", "WXCVBN'-:."].iter().enumerate() {
        for (col, c) in keys.chars().enumerate() {
            v.push(KbKey { label: c.to_string().into(), row: row as i32, col: col as f32, w: 1.0 });
        }
    }
    for (label, col, w) in [("Espace", 0.0, 4.0), ("Effacer", 4.0, 3.0), ("Résultats", 7.0, 3.0)] {
        v.push(KbKey { label: label.into(), row: 4, col, w });
    }
    v
}

// ------------------------------------------------------------------ home cache

fn home_file() -> PathBuf {
    romm::cache_dir().join("home.json")
}

fn save_home(p: &[Platform], c: &[Game], r: &[Game]) {
    let v = serde_json::json!({ "platforms": p, "continue": c, "recent": r });
    let _ = std::fs::create_dir_all(romm::cache_dir());
    let _ = std::fs::write(home_file(), v.to_string());
}

fn load_home() -> (Vec<Platform>, Vec<Game>, Vec<Game>) {
    let v: Value = std::fs::read(home_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let get = |k: &str| v[k].clone();
    (
        serde_json::from_value(get("platforms")).unwrap_or_default(),
        serde_json::from_value(get("continue")).unwrap_or_default(),
        serde_json::from_value(get("recent")).unwrap_or_default(),
    )
}

fn french_date(now: chrono::DateTime<chrono::Local>) -> String {
    use chrono::Datelike;
    const D: [&str; 7] = ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."];
    const M: [&str; 12] = ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."];
    format!("{} {} {}", D[now.weekday().num_days_from_monday() as usize], now.day(), M[now.month0() as usize])
}

// ------------------------------------------------------------------ main

/// Local port held by the running interface (one at a time); another one
/// when Windows reserves it, written to `ui.port`.
const INSTANCE_PORT: u16 = 47832;

fn instance_port_file() -> PathBuf {
    dirs::data_local_dir().unwrap_or_default().join(romm::APP_ID).join("ui.port")
}

/// One interface at a time: started again (shortcut clicked twice, a
/// leftover restart), it brings the open one to the front and quits. When
/// nothing answers as an AetherPlay interface, it just runs.
fn single_instance() {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::time::Duration;
    let saved = std::fs::read_to_string(instance_port_file()).ok().and_then(|p| p.trim().parse::<u16>().ok());
    for port in saved.into_iter().chain([INSTANCE_PORT]) {
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        if let Ok(mut s) = std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(300)) {
            let _ = s.set_read_timeout(Some(Duration::from_secs(1)));
            let _ = s.write_all(b"show
");
            let mut buf = [0u8; 16];
            let n = s.read(&mut buf).unwrap_or(0);
            if buf[..n].starts_with(b"aetherplay-ui") {
                std::process::exit(0);
            }
        }
    }
    let Ok(listener) =
        std::net::TcpListener::bind(("127.0.0.1", INSTANCE_PORT)).or_else(|_| std::net::TcpListener::bind(("127.0.0.1", 0)))
    else {
        return;
    };
    if let Ok(a) = listener.local_addr() {
        let f = instance_port_file();
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(f, a.port().to_string());
    }
    std::thread::spawn(move || {
        for s in listener.incoming().flatten() {
            let _ = s.set_read_timeout(Some(Duration::from_secs(1)));
            let mut line = String::new();
            let _ = BufReader::new(&s).read_line(&mut line);
            let _ = (&s).write_all(b"aetherplay-ui
");
            if line.trim() == "show" {
                post(|app| {
                    let w = app.ui.window();
                    w.set_minimized(false);
                    let _ = w.show();
                });
            }
        }
    });
}

fn main() -> Result<(), slint::PlatformError> {
    let started = std::time::Instant::now();
    single_instance();
    settings::startup_scale();
    let ui = AppWindow::new()?;
    let pause_win = PauseWindow::new()?;
    let models = Models {
        cont: Rc::new(VecModel::default()),
        plats_row: Rc::new(VecModel::default()),
        recent: Rc::new(VecModel::default()),
        plat_grid: Rc::new(VecModel::default()),
        games: Rc::new(VecModel::default()),
        hints: Rc::new(VecModel::default()),
        search: Rc::new(VecModel::default()),
        set_rows: Rc::new(VecModel::default()),
        picker: Rc::new(VecModel::default()),
        notif_rows: Rc::new(VecModel::default()),
        notes_buttons: Rc::new(VecModel::default()),
        notes_lines: Rc::new(VecModel::default()),
        filters: Rc::new(VecModel::default()),
        toasts: Rc::new(VecModel::default()),
    };
    ui.set_continue_row(models.cont.clone().into());
    ui.set_platforms_row(models.plats_row.clone().into());
    ui.set_recent_row(models.recent.clone().into());
    ui.set_platform_grid(models.plat_grid.clone().into());
    ui.set_games(models.games.clone().into());
    ui.set_hints(models.hints.clone().into());
    ui.set_search_results(models.search.clone().into());
    ui.set_set_rows(models.set_rows.clone().into());
    ui.set_picker_items(models.picker.clone().into());
    ui.set_notif_rows(models.notif_rows.clone().into());
    ui.set_notes_buttons(models.notes_buttons.clone().into());
    ui.set_notes_lines(models.notes_lines.clone().into());
    ui.set_toasts(models.toasts.clone().into());
    ui.set_set_sections(ModelRc::new(VecModel::from(settings::SECTIONS.iter().map(|s| SharedString::from(*s)).collect::<Vec<_>>())));

    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut icon_dirs = vec![manifest.join("..").join("romm-ui").join("assets").join("platforms")];
    // Installed: the engine's resources (Windows beside the program, Mac
    // Contents/Resources, Linux usr/lib/AetherPlay, in the AppImage too).
    if let Ok(me) = std::env::current_exe()
        && let Some(d) = me.parent()
    {
        icon_dirs.push(d.join("platforms"));
        icon_dirs.push(d.join("..").join("Resources").join("platforms"));
        icon_dirs.push(d.join("..").join("lib").join("AetherPlay").join("platforms"));
    }

    let (platforms, cont, recent) = load_home();
    let mut status = String::new();
    let mut username = String::new();
    match Api::from_config() {
        Ok((api, user)) => {
            username = user;
            let _ = API.set(Arc::new(api));
        }
        Err(e) => status = e,
    }
    let frames = Rc::new(std::cell::Cell::new(0u32));
    let app = App {
        ui: ui.clone_strong(),
        screen: Screen::Home,
        back: Vec::new(),
        zone: 1,
        tab_focus: 0,
        home_row: if cont.is_empty() { 1 } else { 0 },
        home_focus: [0; 3],
        cont,
        recent,
        platforms,
        platform_focus: 0,
        plat: None,
        games: Vec::new(),
        games_total: 0,
        games_focus: 0,
        pages_loading: Default::default(),
        game: None,
        game_focus: 0,
        launch: Launch::default(),
        support: HashMap::new(),
        engine_ok: false,
        status,
        online: true,
        username,
        avatar: None,
        imgs: images::Store::new(),
        icons: HashMap::new(),
        icon_dirs,
        models,
        stats: std::env::var("AETHERPLAY_FPS").is_ok(),
        bd: [None, None],
        scroll: [0.0; 7],
        followed: [-1; 7],
        slides: HashMap::new(),
        slides_loading: Default::default(),
        slide: 0,
        last_nav: std::time::Instant::now(),
        tab: 0,
        search_query: String::new(),
        search_results: Vec::new(),
        search_part: 0,
        kb_focus: 0,
        search_focus: 0,
        search_seq: 0,
        searching: false,
        kb: keyboard(),
        bd_active: 0,
        bd_want: None,
        bd_want_since: std::time::Instant::now(),
        bd_flip: std::time::Instant::now() - std::time::Duration::from_secs(5),
        bd_tick: false,
        set: settings::State { prefs: settings::load_prefs(), ..Default::default() },
        soc: social::State::default(),
        gp: gamepage::State::default(),
        upd: updates::State::default(),
        dl: downloads::State::default(),
        login: login::State::default(),
        ig: ingame::State::default(),
        flt: filters::State::default(),
        mii: mii::State::default(),
        pause: pause_win.clone_strong(),
    };
    if romm::app_fullscreen() {
        ui.window().set_fullscreen(true);
        ui.set_fullscreen(true);
    }
    ui.set_kb_keys(ModelRc::new(VecModel::from(app.kb.clone())));
    let mut app = app;
    app.startup_screen(API.get().is_some());
    app.apply_display();
    app.apply_window_size();
    app.updates_startup();
    #[cfg(debug_assertions)]
    if let Ok(m) = std::env::var("AETHERPLAY_SIM_UPDATE") {
        app.sim_update(&m);
    }
    #[cfg(debug_assertions)]
    if std::env::var("AETHERPLAY_OPEN_MII").is_ok() {
        rt().spawn(async {
            tokio::time::sleep(std::time::Duration::from_secs(4)).await;
            post(|app| app.mii_open());
        });
    }
    APP.with(|a| *a.borrow_mut() = Some(app));
    #[cfg(debug_assertions)]
    if std::env::var("AETHERPLAY_SIM_NOTIFS").is_ok() {
        social::sim_notifs();
    }
    // File pickers open from the engine process: let them come to the front.
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn AllowSetForegroundWindow(pid: u32) -> i32;
        }
        // SAFETY: plain call; ASFW_ANY.
        unsafe { AllowSetForegroundWindow(u32::MAX) };
    }

    let with = |f: Box<dyn FnOnce(&mut App)>| {
        APP.with(|a| {
            if let Some(app) = a.borrow_mut().as_mut() {
                f(app);
                app.render();
            }
        })
    };

    ui.on_key(move |t| {
        let mut handled = false;
        APP.with(|a| {
            if let Some(app) = a.borrow_mut().as_mut() {
                handled = app.key(&t);
                if handled {
                    app.render();
                }
            }
        });
        handled
    });
    ui.on_tab_clicked(move |i| with(Box::new(move |app| {
        app.open_tab(i);
        app.zone = 1;
    })));
    ui.on_tile_clicked(move |zone, i| with(Box::new(move |app| {
        let i = i as usize;
        app.zone = 1;
        match zone {
            0 => {
                app.home_row = 0;
                app.home_focus[0] = i;
                if let Some(g) = app.cont.get(i).cloned() { app.open_game(g) }
            }
            1 | 3 => {
                if let Some(p) = app.platforms.get(i).cloned() { app.open_platform(p) }
            }
            2 => {
                app.home_row = 2;
                app.home_focus[2] = i;
                if let Some(g) = app.recent.get(i).cloned() { app.open_game(g) }
            }
            5 => {
                app.search_part = 1;
                app.search_focus = i;
                if let Some(g) = app.search_results.get(i).cloned() { app.open_game(g) }
            }
            _ => {
                app.games_focus = i;
                if let Some(Some(g)) = app.games.get(i).cloned() { app.open_game(g) }
            }
        }
    })));
    ui.on_key_clicked(move |i| with(Box::new(move |app| { app.zone = 1; app.search_part = 0; app.press_key(i as usize) })));
    ui.on_login_field_clicked(move |i| with(Box::new(move |app| app.login_field(i as usize))));
    ui.on_login_key_clicked(move |i| with(Box::new(move |app| app.login_key(i as usize))));
    ui.on_login_submit(move || with(Box::new(|app| app.login_submit())));
    // Every click leaves the editor in mouse mode (after the action, which
    // may go through the controller path).
    ui.on_mii_list_clicked(move |i| with(Box::new(move |app| { app.mii_list_clicked(i.max(0) as usize); app.mii_clicked(); })));
    ui.on_mii_cat_clicked(move |i| with(Box::new(move |app| { app.mii_cat_clicked(i.max(0) as usize); app.mii_clicked(); })));
    ui.on_mii_cell_clicked(move |r, v| with(Box::new(move |app| { app.mii_cell_clicked(r.max(0) as usize, v.max(0) as usize); app.mii_clicked(); })));
    ui.on_mii_close(move || with(Box::new(|app| app.mii_close_clicked())));
    ui.on_mii_turn(move |d| with(Box::new(move |app| { app.mii_turn(d); app.mii_clicked(); })));
    ui.on_mii_kb_clicked(move |i| with(Box::new(move |app| { app.mii_kb_clicked(i.max(0) as usize); app.mii_clicked(); })));
    ui.on_mii_save(move || with(Box::new(|app| { app.mii_action(Action::Y); app.mii_clicked(); })));
    ui.on_mii_romm_push(move || with(Box::new(|app| { app.mii_romm_push(); app.mii_clicked(); })));
    ui.on_mii_romm_pull(move || with(Box::new(|app| { app.mii_romm_pull(); app.mii_clicked(); })));
    ui.on_mii_set_cam(move |c| with(Box::new(move |app| { app.mii_cam(c.max(0) as usize); app.mii_clicked(); })));
    ui.on_mii_zoom_step(move |d| with(Box::new(move |app| { app.mii_zoom(d); app.mii_clicked(); })));
    ui.on_mii_drag(move |dx, p| with(Box::new(move |app| { app.mii_drag(dx, p); app.mii_clicked(); })));
    ui.on_mii_undo(move || with(Box::new(|app| { app.mii_undo(); app.mii_clicked(); })));
    ui.on_mii_duplicate(move |i| with(Box::new(move |app| { app.mii_duplicate(i.max(0) as usize); app.mii_clicked(); })));
    ui.on_mii_confirm_answer(move |i| with(Box::new(move |app| { app.mii_confirm_answer(i.max(0) as usize); app.mii_clicked(); })));
    ui.on_mii_delete(move |i| with(Box::new(move |app| { app.mii_delete_ask(i.max(0) as usize); app.mii_clicked(); })));
    ui.on_setup_start(move || with(Box::new(|app| app.setup_start())));
    ui.on_setup_toggle(move |i| with(Box::new(move |app| app.setup_toggle(i as usize))));
    ui.on_setup_install(move || with(Box::new(|app| app.setup_install())));
    ui.on_setup_finish(move || with(Box::new(|app| app.setup_finish())));
    ui.on_login_cancel(move || with(Box::new(|app| app.login_cancel())));
    ui.on_bell_clicked(move || with(Box::new(|app| app.open_notifications())));
    ui.on_settings_clicked(move || with(Box::new(|app| app.open_settings())));
    ui.on_set_section_clicked(move |i| with(Box::new(move |app| {
        app.zone = 1;
        app.set.picker = None;
        app.set.moving = None;
        app.select_section(i as usize);
        app.set.part = 0;
    })));
    ui.on_set_row_clicked(move |r, b| with(Box::new(move |app| {
        if app.set.moving.is_some() {
            app.settings_action(Action::A);
        } else {
            app.settings_activate(r as usize, b as usize);
        }
    })));
    ui.on_set_row_hovered(move |r, b| with(Box::new(move |app| app.settings_hover(r as usize, b as usize))));
    ui.on_notes_clicked(move |i| with(Box::new(move |app| app.update_clicked(i))));
    ui.on_notes_wheel(move |dy| with(Box::new(move |app| app.update_wheel(dy))));
    ui.on_notes_metrics(move |c, v| with(Box::new(move |app| app.update_metrics(c, v))));
    ui.on_picker_clicked(move |i| with(Box::new(move |app| {
        if i < 0 { app.set.picker = None } else { app.pick(Some(i as usize)) }
    })));
    ui.on_picker_hovered(move |i| with(Box::new(move |app| {
        if app.last_nav.elapsed() > std::time::Duration::from_millis(450)
            && let Some(p) = app.set.picker.as_mut()
        {
            p.focus = i as usize;
        }
    })));
    ui.on_fullscreen_clicked(move || with(Box::new(|app| app.toggle_fullscreen())));
    ui.on_gp_clicked(move |r, i| with(Box::new(move |app| app.gp_clicked(r, i))));
    ui.on_gp_hovered(move |r, i| with(Box::new(move |app| app.gp_hovered(r, i))));
    ui.on_gp_tab_clicked(move |i| with(Box::new(move |app| {
        app.zone = 1;
        app.gp.row = 2;
        app.gp_tab(i);
    })));
    ui.on_gp_item_clicked(move |i| with(Box::new(move |app| app.gp_item_clicked(i))));
    ui.on_gp_item_hovered(move |i| with(Box::new(move |app| app.gp_item_hovered(i))));
    ui.on_dl_open(move |id| with(Box::new(move |app| app.dl_open(id as u64))));
    pause_win.on_clicked(move |i| with(Box::new(move |app| app.ig_choose(i as usize))));
    pause_win.on_hovered(move |i| with(Box::new(move |app| app.ig.focus = i as usize)));
    pause_win.on_key(move |t| with(Box::new(move |app| app.ig_key(&t))));
    ui.on_flt_clicked(move |i| with(Box::new(move |app| app.filters_clicked(i as usize))));
    ui.on_flt_open_clicked(move || with(Box::new(move |app| app.filters_open())));
    // A new window size: other columns, other rows on screen (the game grid
    // only holds those), other scroll limits. The focus is followed again.
    ui.on_resized(|| post(|app| app.followed = [-1; 7]));
    ui.on_flt_close(move || with(Box::new(move |app| app.flt.open = false)));
    ui.on_controls_close(move || with(Box::new(move |app| app.controls_close())));
    ui.on_launch_open(move || with(Box::new(move |app| {
        let id = app.launch.rom_id;
        if id > 0 {
            app.dl_open(id);
        }
    })));
    ui.on_launch_cancel(move || with(Box::new(move |app| {
        if app.launch.active && !app.launch.running && app.launch.error.is_empty() {
            engine::cancel(app.launch.rom_id);
            app.launch.label = "Annulation…".into();
        }
    })));
    ui.on_dl_toggle(move |id| with(Box::new(move |app| app.dl_toggle(id as u64))));
    ui.on_dl_cancel(move |id| with(Box::new(move |app| app.dl_cancel(id as u64))));
    ui.on_gp_nav(move |d| with(Box::new(move |app| app.gp_nav(d))));
    ui.on_gp_metrics(move |c, v| with(Box::new(move |app| app.gp_metrics(c, v))));
    ui.on_wheel(move |dy, dx| with(Box::new(move |app| app.wheel(dy, dx))));
    ui.on_tile_hovered(move |zone, i| with(Box::new(move |app| app.hovered(zone, i as usize))));
    ui.on_key_hovered(move |i| with(Box::new(move |app| {
        if app.last_nav.elapsed() > std::time::Duration::from_millis(450) {
            app.zone = 1;
            app.search_part = 0;
            app.kb_focus = i as usize;
        }
    })));

    // Clock + stats every second.
    let clock = slint::Timer::default();
    {
        let frames = frames.clone();
        let weak = ui.as_weak();
        let tick = move || {
            let Some(ui) = weak.upgrade() else { return };
            let now = chrono::Local::now();
            ui.set_clock(now.format("%H:%M").to_string().into());
            ui.set_date(french_date(now).into());
            let mem = memory_stats::memory_stats().map(|m| m.physical_mem / (1 << 20)).unwrap_or(0);
            ui.set_stats(format!("{} i/s · {} Mo", frames.replace(0), mem).into());
            // Controllers and system battery for the top bar.
            let pads = pad::PADS.lock().map(|p| p.clone()).unwrap_or_default();
            ui.set_pad_count(pads.len() as i32);
            let low = pads.iter().filter_map(|(l, c)| l.map(|l| (l, *c))).min_by_key(|(l, _)| *l);
            ui.set_pad_battery(low.map(|(l, _)| l as i32).unwrap_or(-1));
            ui.set_pad_charging(low.is_some_and(|(_, c)| c));
            let sys = battery::system();
            ui.set_sys_battery(sys.map(|(l, _)| l as i32).unwrap_or(-1));
            ui.set_sys_charging(sys.is_some_and(|(_, c)| c));
            // Remote play invitations and RomM notifications.
            let secs = now.timestamp();
            if secs % 15 == 3 || secs % 60 == 7 {
                APP.with(|a| {
                    if let Ok(a) = a.try_borrow()
                        && let Some(app) = a.as_ref()
                    {
                        if secs % 15 == 3 {
                            app.poll_invites();
                        }
                        if secs % 60 == 7 || !app.soc.server_loaded {
                            app.poll_server_notifications();
                        }
                    }
                });
            }
            // Settings > controllers: phones come and go.
            if now.timestamp() % 2 == 0 {
                APP.with(|a| {
                    if let Ok(mut a) = a.try_borrow_mut()
                        && let Some(app) = a.as_mut()
                        && app.screen == Screen::Settings
                        && app.set.section == 3
                    {
                        app.settings_phone();
                    }
                });
            }
        };
        tick();
        clock.start(slint::TimerMode::Repeated, std::time::Duration::from_secs(1), tick);
    }
    {
        let frames = frames.clone();
        let first = Rc::new(std::cell::Cell::new(true));
        let _ = ui.window().set_rendering_notifier(move |state, _| {
            if let slint::RenderingState::AfterRendering = state {
                frames.set(frames.get() + 1);
                if first.replace(false) {
                    eprintln!("première image en {} ms", started.elapsed().as_millis());
                }
            }
        });
    }

    // Controller.
    pad::spawn(|a| post(move |app| app.action(a)));

    // Server data, then the launch engine.
    APP.with(|a| {
        if let Some(app) = a.borrow_mut().as_mut() {
            app.render();
            app.refresh_home();
        }
    });
    if let Some(api) = api() {
        rt().spawn(async move {
            if let Ok((name, avatar)) = api.me().await {
                post(move |app| {
                    if !name.is_empty() {
                        app.username = name;
                    }
                    app.avatar = avatar;
                });
            }
        });
    }
    rt().spawn(engine::run(
        |v| post(move |app| app.engine_event(v)),
        |res| {
            post(move |app| match res {
                Ok(()) => {
                    app.engine_ok = true;
                    app.dl_refresh();
                    if app.login.open && app.login.step == 3 {
                        app.open_setup(3);
                    }
                    if app.status.starts_with("Moteur") {
                        app.status.clear();
                    }
                    app.ask_support();
                    // Display settings need the engine's view ("Auto" zoom).
                    rt().spawn(async {
                        if let Ok(d) = engine::call("display_info", Value::Null).await {
                            post(move |app| {
                                app.set.display = d;
                                app.apply_display();
                            });
                        }
                    });
                    if app.screen == Screen::Settings {
                        app.settings_load();
                    }
                }
                Err(e) => {
                    app.engine_ok = false;
                    app.status = format!("Moteur : {e}");
                }
            })
        },
    ));
    // Platform backdrop slideshow: next cover every 4 s.
    let slideshow = slint::Timer::default();
    slideshow.start(slint::TimerMode::Repeated, std::time::Duration::from_secs(4), || {
        APP.with(|a| {
            if let Some(app) = a.borrow_mut().as_mut() {
                let on_platform = matches!(app.screen, Screen::Platforms) || (app.screen == Screen::Home && app.home_row == 1);
                if on_platform {
                    app.slide += 1;
                    app.render();
                }
            }
        })
    });
    // Periodic refresh (server back online, new games, last played).
    let refresh = slint::Timer::default();
    refresh.start(slint::TimerMode::Repeated, std::time::Duration::from_secs(90), || {
        APP.with(|a| {
            if let Some(app) = a.borrow().as_ref() {
                app.refresh_home();
            }
        })
    });

    ui.run()
}
