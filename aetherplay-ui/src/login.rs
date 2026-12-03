//! v1 login screen: RomM server address, user name and password, typed with
//! the keyboard or with the on-screen keyboard (controller, touch). Shown at
//! start when no account is set up, and from Settings > Compte to change the
//! server or the account. The engine checks and keeps them (config.json and
//! the system keychain), then the interface restarts on the new account.

use crate::pad::Action;
use crate::{App, KbKey, engine, post, rt};
use serde_json::{Value, json};
use slint::{ModelRc, SharedString, VecModel};

/// Fields: server, user, password; then the buttons.
const CONNECT: usize = 3;
const CANCEL: usize = 4;

#[derive(Default)]
pub struct State {
    pub open: bool,
    /// Opened from the settings (an account already works): can be closed.
    pub can_cancel: bool,
    pub fields: [String; 3],
    pub focus: usize,
    pub busy: bool,
    pub error: String,
    /// On-screen keyboard: shown, focused key, layer (0 abc, 1 ABC, 2 symbols).
    pub kb: bool,
    pub kb_focus: usize,
    pub layer: usize,
    /// 0 login alone; first launch: 1 welcome, 2 account, 3 emulators.
    pub step: u8,
    /// Emulators step: chosen ids, focused row (rows, then the 2 buttons).
    pub sel: Vec<String>,
    pub emu_focus: usize,
    pub emu_scroll: f32,
    pub installing: bool,
}

const LAYERS: [[&str; 4]; 3] = [
    ["1234567890", "azertyuiop", "qsdfghjklm", "wxcvbn.-_@"],
    ["1234567890", "AZERTYUIOP", "QSDFGHJKLM", "WXCVBN.-_@"],
    ["1234567890", "/:;,?!&=+#", "()[]{}<>%$", "~*'\"|\\^`€£"],
];

fn keys(layer: usize) -> Vec<KbKey> {
    let mut v = Vec::new();
    for (row, chars) in LAYERS[layer].iter().enumerate() {
        for (col, c) in chars.chars().enumerate() {
            v.push(KbKey { label: c.to_string().into(), row: row as i32, col: col as f32, w: 1.0 });
        }
    }
    let shift = if layer == 1 { "abc" } else { "⇧" };
    let sym = if layer == 2 { "abc" } else { "?123" };
    for (i, label) in [shift, sym, "Espace", "Effacer", "OK"].iter().enumerate() {
        v.push(KbKey { label: (*label).into(), row: 4, col: i as f32 * 2.0, w: 2.0 });
    }
    v
}

fn call(name: &'static str, args: Value, then: impl FnOnce(&mut App, Result<Value, String>) + Send + 'static) {
    rt().spawn(async move {
        let r = engine::call(name, args).await;
        post(move |app| then(app, r));
    });
}

impl App {
    /// Opens the login screen, filled with the current server and account.
    pub fn open_login(&mut self, can_cancel: bool) {
        let cfg = crate::romm::ui_config();
        let s = |k: &str| cfg[k].as_str().unwrap_or("").to_string();
        let mut fields = [s("server_url"), s("username"), String::new()];
        if fields[0].is_empty() {
            fields[0] = "http://".into();
        }
        let focus = fields.iter().position(|f| f.is_empty() || f == "http://").unwrap_or(2);
        self.login = State { open: true, can_cancel, fields, focus, ..Default::default() };
    }

    pub fn render_login(&mut self) {
        let ui = &self.ui;
        let l = &self.login;
        ui.set_login_open(l.open);
        if !l.open {
            return;
        }
        ui.set_login_server(l.fields[0].as_str().into());
        ui.set_login_user(l.fields[1].as_str().into());
        ui.set_login_pass("•".repeat(l.fields[2].chars().count()).into());
        ui.set_login_focus(l.focus as i32);
        ui.set_login_busy(l.busy);
        ui.set_login_error(l.error.as_str().into());
        ui.set_login_can_cancel(l.can_cancel || l.step == 2);
        ui.set_login_step(l.step as i32);
        ui.set_login_kb(l.kb);
        ui.set_login_kb_focus(l.kb_focus as i32);
        ui.set_login_kb_keys(ModelRc::new(VecModel::from(keys(l.layer))));
        if l.step == 3 {
            self.render_setup();
        }
    }

    pub fn login_hints(&self, v: &mut Vec<crate::Hint>) {
        let h = |b: &str, l: &str| crate::Hint { button: b.into(), label: l.into() };
        if self.login.step == 1 || self.login.step == 3 {
            self.setup_hints(v);
            return;
        }
        if self.login.kb {
            v.push(h("A", "Taper"));
            v.push(h("X", "Effacer"));
            v.push(h("B", "Fermer le clavier"));
        } else if self.login.focus < CONNECT {
            v.push(h("A", "Écrire"));
            v.push(h("↕", "Champ"));
            if self.login.can_cancel || self.login.step == 2 {
                v.push(h("B", "Annuler"));
            }
        } else {
            v.push(h("A", "Valider"));
            if self.login.can_cancel || self.login.step == 2 {
                v.push(h("B", "Annuler"));
            }
        }
    }

    fn login_type(&mut self, t: &str) {
        let l = &mut self.login;
        if l.focus < CONNECT && !l.busy {
            l.fields[l.focus].push_str(t);
            l.error.clear();
        }
    }

    fn login_erase(&mut self) {
        let l = &mut self.login;
        if l.focus < CONNECT && !l.busy {
            l.fields[l.focus].pop();
        }
    }

    fn login_next(&mut self) {
        if self.login.focus + 1 < CONNECT {
            self.login.focus += 1;
        } else {
            self.login.kb = false;
            self.login_submit();
        }
    }

    pub fn login_submit(&mut self) {
        if self.login.busy {
            return;
        }
        if !self.engine_ok {
            self.login.error = "Le moteur démarre encore : réessaie dans un instant.".into();
            return;
        }
        self.login.busy = true;
        self.login.error.clear();
        let [server, user, pass] = self.login.fields.clone();
        call("login", json!({ "server_url": server, "username": user, "password": pass }), |app, r| match r {
            // Everything reloads on the new account.
            Ok(_) => {
                if app.login.step == 2 {
                    crate::setup::mark("emulators");
                }
                crate::settings::restart()
            }
            Err(e) => {
                app.login.busy = false;
                app.login.error = e;
            }
        });
    }

    pub fn login_cancel(&mut self) {
        if self.login.step == 2 && !self.login.busy {
            self.login.step = 1;
            self.login.kb = false;
            return;
        }
        if self.login.can_cancel && !self.login.busy {
            self.login.open = false;
        }
    }

    /// A field clicked (mouse): typed with the physical keyboard, so the
    /// on-screen one stays hidden (it comes with the controller's A).
    pub fn login_field(&mut self, i: usize) {
        self.login.focus = i.min(CANCEL);
        self.login.kb = false;
    }

    /// An on-screen key pressed.
    pub fn login_key(&mut self, i: usize) {
        let k = keys(self.login.layer);
        let Some(key) = k.get(i) else { return };
        self.login.kb_focus = i;
        match key.label.as_str() {
            "⇧" => self.login.layer = 1,
            "?123" => self.login.layer = 2,
            "abc" => self.login.layer = 0,
            "Espace" => self.login_type(" "),
            "Effacer" => self.login_erase(),
            "OK" => {
                self.login.kb = false;
                self.login_next();
                if self.login.focus < CONNECT && !self.login.busy {
                    self.login.kb = true;
                }
            }
            c => {
                self.login_type(c);
                // Shift: one capital, then back to lowercase.
                if self.login.layer == 1 && c.chars().all(char::is_alphabetic) {
                    self.login.layer = 0;
                }
            }
        }
    }

    pub fn login_action(&mut self, a: Action) {
        if self.login.step == 1 || self.login.step == 3 {
            self.setup_action(a);
            return;
        }
        if self.login.busy {
            return;
        }
        if self.login.kb {
            let k = keys(self.login.layer);
            let cur = k.get(self.login.kb_focus).cloned().unwrap_or(KbKey { label: SharedString::new(), row: 0, col: 0.0, w: 1.0 });
            let centre = cur.col + cur.w / 2.0;
            let in_row = |row: i32| k.iter().position(|x| x.row == row && centre >= x.col && centre < x.col + x.w);
            match a {
                Action::Left if self.login.kb_focus > 0 && k[self.login.kb_focus - 1].row == cur.row => self.login.kb_focus -= 1,
                Action::Right if k.get(self.login.kb_focus + 1).is_some_and(|x| x.row == cur.row) => self.login.kb_focus += 1,
                Action::Up => {
                    if let Some(i) = in_row(cur.row - 1) {
                        self.login.kb_focus = i;
                    }
                }
                Action::Down => {
                    if let Some(i) = in_row(cur.row + 1) {
                        self.login.kb_focus = i;
                    }
                }
                Action::A => self.login_key(self.login.kb_focus),
                Action::X => self.login_erase(),
                Action::Y => self.login_type(" "),
                Action::Lb => self.login.layer = if self.login.layer == 1 { 0 } else { 1 },
                Action::Rb => self.login.layer = if self.login.layer == 2 { 0 } else { 2 },
                Action::Start => {
                    self.login.kb = false;
                    self.login_submit();
                }
                Action::B => self.login.kb = false,
                _ => {}
            }
            return;
        }
        let last = if self.login.can_cancel || self.login.step == 2 { CANCEL } else { CONNECT };
        match a {
            Action::Up => self.login.focus = if self.login.focus >= CONNECT { 2 } else { self.login.focus.saturating_sub(1) },
            Action::Down => self.login.focus = (self.login.focus + 1).min(CONNECT),
            Action::Left if self.login.focus == CANCEL => self.login.focus = CONNECT,
            Action::Right if self.login.focus == CONNECT && last == CANCEL => self.login.focus = CANCEL,
            Action::A if self.login.focus < CONNECT => {
                self.login.kb = true;
                self.login.kb_focus = 0;
            }
            Action::A if self.login.focus == CONNECT => self.login_submit(),
            Action::A => self.login_cancel(),
            Action::X => self.login_erase(),
            Action::Start => self.login_submit(),
            Action::B => self.login_cancel(),
            _ => {}
        }
    }

    /// Physical keyboard while the login screen is shown.
    pub fn login_text(&mut self, text: &str) -> bool {
        use slint::platform::Key;
        let k = |key: Key| SharedString::from(key) == text;
        if k(Key::F11) {
            self.toggle_fullscreen();
            return true;
        }
        let printable = text.chars().count() == 1 && text.chars().all(|c| !c.is_control() && !('\u{e000}'..='\u{f8ff}').contains(&c));
        if self.login.step == 1 || self.login.step == 3 {
            return self.setup_text(text);
        }
        // Physical keyboard: the on-screen one goes away.
        if printable && self.login.focus < CONNECT {
            self.login.kb = false;
            self.login_type(text);
            return true;
        }
        if k(Key::Backspace) {
            self.login.kb = false;
            self.login_erase();
            return true;
        }
        if k(Key::Return) && !self.login.kb {
            if self.login.focus < CONNECT {
                self.login_next();
            } else {
                self.login_action(Action::A);
            }
            return true;
        }
        if k(Key::Tab) {
            self.login.focus = (self.login.focus + 1) % CONNECT;
            return true;
        }
        let a = if k(Key::UpArrow) {
            Action::Up
        } else if k(Key::DownArrow) {
            Action::Down
        } else if k(Key::LeftArrow) {
            Action::Left
        } else if k(Key::RightArrow) {
            Action::Right
        } else if k(Key::Return) {
            Action::A
        } else if k(Key::Escape) {
            Action::B
        } else {
            return true;
        };
        self.login_action(a);
        true
    }
}
