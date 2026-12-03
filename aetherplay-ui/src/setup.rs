//! First launch (v0.8.21 setup, native): welcome, then the account (login
//! screen, step 2), then the emulators to install. Where it stands is kept in
//! `v1-setup` next to config.json, so the restart after logging in comes back
//! to the emulators step.

use crate::pad::Action;
use crate::{App, SetupEmu, engine, post, rt};
use serde_json::{Value, json};
use slint::{ModelRc, VecModel};

/// Emulator groups, in order (same as v0.8.21).
const GROUPS: [(&str, &[&str]); 5] = [
    ("Rétro (NES, SNES, N64, GB/GBA, Mega Drive, arcade…)", &["retroarch"]),
    ("Sony", &["duckstation", "pcsx2", "ppsspp", "rpcs3", "vita3k", "shadps4"]),
    ("Nintendo", &["dolphin", "cemu", "melonds", "azahar", "eden", "eglantine"]),
    ("Sega", &["flycast"]),
    ("Microsoft", &["xemu", "xenia"]),
];

fn file() -> std::path::PathBuf {
    crate::romm::config_dir().join("v1-setup")
}

/// "" (never started), "emulators" (account done) or "done".
pub fn stage() -> String {
    std::fs::read_to_string(file()).map(|s| s.trim().to_string()).unwrap_or_default()
}

pub fn mark(stage: &str) {
    let _ = std::fs::create_dir_all(crate::romm::config_dir());
    let _ = std::fs::write(file(), stage);
}

fn call(name: &'static str, args: Value, then: impl FnOnce(&mut App, Result<Value, String>) + Send + 'static) {
    rt().spawn(async move {
        let r = engine::call(name, args).await;
        post(move |app| then(app, r));
    });
}

impl App {
    /// What to show at start: setup, login, or nothing.
    pub fn startup_screen(&mut self, logged_in: bool) {
        let stage = stage();
        let debug = |k: &str| cfg!(debug_assertions) && std::env::var(k).is_ok();
        if debug("AETHERPLAY_SHOW_SETUP") {
            self.open_setup(if logged_in && stage == "emulators" { 3 } else { 1 });
        } else if !logged_in && stage.is_empty() {
            self.open_setup(1);
        } else if !logged_in {
            self.open_login(false);
        } else if stage == "emulators" {
            self.open_setup(3);
        } else if stage.is_empty() {
            // Already set up in v0.8.x: nothing to do.
            mark("done");
        }
        if logged_in && debug("AETHERPLAY_SHOW_LOGIN") {
            self.open_login(true);
        }
    }

    pub fn open_setup(&mut self, step: u8) {
        self.open_login(false);
        self.login.step = step;
        if step == 3 {
            self.login.sel = vec!["retroarch".into()];
            if self.set.catalog.is_empty() {
                call("catalog", Value::Null, |app, r| app.set.catalog = r.ok().and_then(|v| v.as_array().cloned()).unwrap_or_default());
            }
            call("installable", Value::Null, |app, r| {
                app.set.installable = r.ok().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
            });
            call("get_settings", Value::Null, |app, r| {
                if let Ok(v) = r {
                    app.set.settings = v;
                }
            });
        }
    }

    /// Emulator ids shown, in order, with their group.
    fn setup_ids(&self) -> Vec<(&'static str, &'static str)> {
        GROUPS
            .iter()
            .flat_map(|(g, ids)| ids.iter().map(move |id| (*g, *id)))
            .filter(|(_, id)| self.set.catalog.iter().any(|e| e["id"] == *id))
            .collect()
    }

    fn installed(&self, id: &str) -> bool {
        self.set.settings["emulator_paths"][id].as_str().is_some_and(|p| !p.is_empty())
    }

    pub fn render_setup(&mut self) {
        let ids = self.setup_ids();
        let mut last = "";
        let rows: Vec<SetupEmu> = ids
            .iter()
            .map(|(g, id)| {
                let e = self.set.catalog.iter().find(|e| e["id"] == *id).cloned().unwrap_or_default();
                let platforms: Vec<&str> = e["platforms"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                let can = self.set.installable.iter().any(|i| i == id);
                let state = if let Some(t) = self.set.installs.get(*id) {
                    t.clone()
                } else if self.installed(id) {
                    "Installé".into()
                } else if !can {
                    "Installation manuelle".into()
                } else {
                    String::new()
                };
                let header = if *g != last { g.to_string() } else { String::new() };
                last = g;
                SetupEmu {
                    group: header.into(),
                    name: e["name"].as_str().unwrap_or(id).into(),
                    platforms: platforms.join(", ").into(),
                    checked: self.login.sel.iter().any(|s| s == id),
                    disabled: !can,
                    state: state.into(),
                    experimental: e["experimental"].as_bool().unwrap_or(false),
                }
            })
            .collect();
        let n = rows.len();
        // Rows are 58 px, plus 34 px for each group title above them.
        let mut y = 0.0;
        let mut at = 0.0;
        for (i, r) in rows.iter().enumerate() {
            if !r.group.is_empty() {
                y += 34.0;
            }
            if i == self.login.emu_focus {
                at = y;
            }
            y += 58.0;
        }
        let view = (self.ui.get_login_emu_view()).max(100.0);
        if self.login.emu_focus < n {
            self.login.emu_scroll = crate::keep_visible(self.login.emu_scroll, at, 58.0, view, y - view, 0.0);
        }
        let ui = &self.ui;
        ui.set_login_emus(ModelRc::new(VecModel::from(rows)));
        ui.set_login_emu_focus(self.login.emu_focus as i32);
        ui.set_login_emu_scroll(self.login.emu_scroll);
        ui.set_login_installing(self.login.installing);
        let todo = self.login.sel.iter().filter(|id| !self.installed(id)).count();
        ui.set_login_emu_todo(todo as i32);
    }

    pub fn setup_hints(&self, v: &mut Vec<crate::Hint>) {
        let h = |b: &str, l: &str| crate::Hint { button: b.into(), label: l.into() };
        if self.login.step == 1 {
            v.push(h("A", "Commencer"));
        } else {
            v.push(h("A", if self.login.emu_focus < self.setup_ids().len() { "Cocher" } else { "Valider" }));
            v.push(h("↕", "Émulateur"));
            v.push(h("START", "Installer"));
        }
    }

    /// Welcome: on to the account.
    pub fn setup_start(&mut self) {
        self.login.step = 2;
        self.login.error.clear();
    }

    pub fn setup_toggle(&mut self, i: usize) {
        let ids = self.setup_ids();
        let Some((_, id)) = ids.get(i) else { return };
        self.login.emu_focus = i;
        if self.login.installing || !self.set.installable.iter().any(|x| x == id) {
            return;
        }
        if let Some(p) = self.login.sel.iter().position(|s| s == id) {
            self.login.sel.remove(p);
        } else {
            self.login.sel.push(id.to_string());
        }
    }

    /// Installs the chosen emulators one after the other.
    pub fn setup_install(&mut self) {
        if self.login.installing {
            return;
        }
        let next = self.login.sel.iter().find(|id| !self.installed(id) && self.set.installs.get(*id).is_none_or(|t| t != "Échec")).cloned();
        let Some(id) = next else {
            self.login.installing = false;
            return;
        };
        self.login.installing = true;
        self.set.installs.insert(id.clone(), "Installation…".into());
        call("install_emulator", json!({ "id": id }), move |app, r| {
            match r {
                Ok(_) => {
                    app.set.installs.remove(&id);
                }
                Err(e) => {
                    app.set.installs.insert(id.clone(), "Échec".into());
                    app.login.error = e;
                }
            }
            call("get_settings", Value::Null, |app, r| {
                if let Ok(v) = r {
                    app.set.settings = v;
                }
                app.login.installing = false;
                app.setup_install();
            });
        });
    }

    /// Later / Continue: the library.
    pub fn setup_finish(&mut self) {
        if self.login.installing {
            return;
        }
        mark("done");
        self.login.open = false;
        self.ask_support();
    }

    pub fn setup_action(&mut self, a: Action) {
        if self.login.step == 1 {
            if matches!(a, Action::A | Action::Start) {
                self.setup_start();
            }
            return;
        }
        let n = self.setup_ids().len();
        let f = self.login.emu_focus;
        match a {
            Action::Up => self.login.emu_focus = if f >= n { n.saturating_sub(1) } else { f.saturating_sub(1) },
            Action::Down => self.login.emu_focus = (f + 1).min(n + 1),
            Action::Left if f == n + 1 => self.login.emu_focus = n,
            Action::Right if f == n => self.login.emu_focus = n + 1,
            Action::A if f < n => self.setup_toggle(f),
            Action::A if f == n => self.setup_finish(),
            Action::A | Action::Start => self.setup_install(),
            _ => {}
        }
    }

    pub fn setup_text(&mut self, text: &str) -> bool {
        use slint::platform::Key;
        let k = |key: Key| slint::SharedString::from(key) == text;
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
        } else {
            return true;
        };
        self.setup_action(a);
        true
    }
}
