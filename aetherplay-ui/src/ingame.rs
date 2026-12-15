//! In-game menu (engine's ingame.rs): the game is paused while it shows, in
//! its own transparent window over the game's picture (ui/pause.slint).
//! Reprendre, Sauvegarde rapide / Charger (emulators with known hotkeys),
//! Quitter; the game's controls below.

use super::*;
use serde_json::json;

#[derive(Default)]
pub struct State {
    pub open: bool,
    pub focus: usize,
    /// Quick save / load offered (the emulator's hotkeys are known).
    pub states: bool,
    pub title: String,
    /// The game's controls (engine's `controls_layout`), if known.
    pub controls: Option<Value>,
    /// The menu's entries, kept (a new model would rebuild the buttons and
    /// lose a click between press and release).
    pub items: std::rc::Rc<VecModel<SharedString>>,
    /// The controller map was given to the window for this opening.
    pub map_set: std::cell::Cell<bool>,
}

impl App {
    fn ig_items(&self) -> Vec<(&'static str, &'static str)> {
        let mut v = vec![("Reprendre", "resume")];
        if self.ig.states {
            v.push(("Sauvegarde rapide", "save"));
            v.push(("Charger la sauvegarde rapide", "load"));
        }
        v.push(("Quitter le jeu", "quit"));
        v
    }

    /// "ingame-menu" from the engine.
    pub fn ingame_event(&mut self, d: &Value) {
        if d["open"] == true {
            self.ig = State {
                open: true,
                focus: 0,
                items: self.ig.items.clone(),
                map_set: Default::default(),
                states: d["states"] == true,
                title: d["title"].as_str().filter(|t| !t.is_empty()).map(str::to_owned).unwrap_or_else(|| self.launch.title.clone()),
                controls: Some(d["controls"].clone()).filter(|c| !c.is_null()),
            };
            pad::BLOCKED.store(false, std::sync::atomic::Ordering::SeqCst);
            let w = self.pause.window();
            // Over the game's picture, else over AetherPlay's own window.
            let r = d["rect"].as_array().map(|r| r.iter().map(|v| v.as_i64().unwrap_or(0) as i32).collect::<Vec<_>>());
            match r.as_deref() {
                Some([x, y, wd, h]) => {
                    w.set_position(slint::PhysicalPosition::new(*x, *y));
                    w.set_size(slint::PhysicalSize::new(*wd as u32, *h as u32));
                }
                _ => {
                    let m = self.ui.window();
                    w.set_position(m.position());
                    w.set_size(m.size());
                }
            }
            let _ = self.pause.show();
        } else if self.ig.open {
            self.ig_close();
        }
    }

    fn ig_close(&mut self) {
        self.ig.open = false;
        let playing = self.launch.running && !self.launch.exited;
        pad::BLOCKED.store(playing, std::sync::atomic::Ordering::SeqCst);
        let _ = self.pause.hide();
    }

    /// Keyboard in the menu window.
    pub fn ig_key(&mut self, text: &str) {
        use slint::platform::Key;
        let k = |key: Key| SharedString::from(key) == text;
        let a = if k(Key::LeftArrow) || k(Key::UpArrow) {
            Action::Left
        } else if k(Key::RightArrow) || k(Key::DownArrow) {
            Action::Right
        } else if k(Key::Return) || text == " " {
            Action::A
        } else if k(Key::Escape) || k(Key::Backspace) {
            Action::B
        } else {
            return;
        };
        self.ingame_action(a);
    }

    pub fn ig_choose(&mut self, i: usize) {
        let Some((_, what)) = self.ig_items().get(i).copied() else { return };
        // The engine gives the emulator the focus back.
        #[cfg(windows)]
        {
            #[link(name = "user32")]
            unsafe extern "system" {
                fn AllowSetForegroundWindow(pid: u32) -> i32;
            }
            // SAFETY: plain call; ASFW_ANY.
            unsafe { AllowSetForegroundWindow(u32::MAX) };
        }
        self.ig_close();
        rt().spawn(async move {
            if let Err(e) = engine::call("ingame", json!({ "action": what })).await {
                post(move |app| app.notify("Menu en jeu", &e, 1));
            }
        });
    }

    /// Controller / keyboard while the menu shows: it takes every button.
    pub fn ingame_action(&mut self, a: Action) -> bool {
        if !self.ig.open {
            return false;
        }
        let n = self.ig_items().len();
        match a {
            Action::Left | Action::Up => self.ig.focus = self.ig.focus.saturating_sub(1),
            Action::Right | Action::Down => self.ig.focus = (self.ig.focus + 1).min(n - 1),
            Action::A => self.ig_choose(self.ig.focus),
            Action::B | Action::Start => self.ig_choose(0),
            _ => {}
        }
        true
    }

    pub fn render_ingame(&self) {
        let p = &self.pause;
        p.set_show(self.ig.open);
        if !self.ig.open {
            return;
        }
        p.set_game_title(self.ig.title.clone().into());
        let rows: Vec<SharedString> = self.ig_items().iter().map(|(l, _)| SharedString::from(*l)).collect();
        sync(&self.ig.items, rows);
        p.set_items(ModelRc::from(self.ig.items.clone()));
        p.set_fidx(self.ig.focus as i32);
        if !self.ig.map_set.get() {
            let map = self.ig.controls.as_ref().or_else(|| self.gp.controls.get(&self.launch.rom_id).and_then(|c| c.as_ref()));
            p.set_has_map(map.is_some());
            if let Some(c) = map {
                p.set_map(gamepage::controls_view(c, &self.ig.title, false));
            }
            self.ig.map_set.set(true);
        }
    }
}
