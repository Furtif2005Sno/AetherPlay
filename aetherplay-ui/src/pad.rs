//! Native controller input (gilrs): d-pad / left stick with repeat and
//! acceleration, face buttons, bumpers, triggers. Paused while a game runs;
//! afterwards what was held then is ignored, per controller, until released.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Up,
    Down,
    Left,
    Right,
    A,
    B,
    X,
    Y,
    Lb,
    Rb,
    Lt,
    Rt,
    Start,
    Select,
}

pub static BLOCKED: AtomicBool = AtomicBool::new(false);

/// Connected controllers: (battery 0-100 if known, charging), refreshed by
/// the input thread for the top bar.
pub static PADS: std::sync::Mutex<Vec<(Option<u8>, bool)>> = std::sync::Mutex::new(Vec::new());

pub fn spawn(on: impl Fn(Action) + Send + 'static) {
    std::thread::spawn(move || {
        let Ok(mut gilrs) = gilrs::Gilrs::new() else { return };
        use gilrs::{Axis, Button, EventType};
        let mut held: Option<(Action, Instant, Instant)> = None; // dir, since, last fire
        // Inputs held when the game ended, per controller: ignored until
        // released. Not "wait until everything is released": a phone that lost
        // a release (its controller screen closed with the game) kept a button
        // down forever and froze every controller.
        let mut stuck: std::collections::HashSet<(gilrs::GamepadId, u8)> = Default::default();
        const DIR: u8 = 255;
        const KEYS: [Button; 6] = [Button::South, Button::East, Button::West, Button::North, Button::Start, Button::Select];
        let mut power_at = Instant::now() - Duration::from_secs(10);
        loop {
            if power_at.elapsed() > Duration::from_secs(2) {
                power_at = Instant::now();
                use gilrs::PowerInfo;
                let list = gilrs
                    .gamepads()
                    .map(|(_, g)| match g.power_info() {
                        PowerInfo::Discharging(l) => (Some(l), false),
                        PowerInfo::Charging(l) => (Some(l), true),
                        PowerInfo::Charged => (Some(100), false),
                        _ => (None, false),
                    })
                    .collect();
                *PADS.lock().expect("pads") = list;
            }
            let mut pressed: Vec<(gilrs::GamepadId, Button, Action)> = Vec::new();
            while let Some(ev) = gilrs.next_event() {
                if let EventType::ButtonPressed(b, _) = ev.event {
                    let a = match b {
                        Button::South => Some(Action::A),
                        Button::East => Some(Action::B),
                        Button::West => Some(Action::X),
                        Button::North => Some(Action::Y),
                        Button::LeftTrigger => Some(Action::Lb),
                        Button::RightTrigger => Some(Action::Rb),
                        Button::LeftTrigger2 => Some(Action::Lt),
                        Button::RightTrigger2 => Some(Action::Rt),
                        Button::Start => Some(Action::Start),
                        Button::Select => Some(Action::Select),
                        _ => None,
                    };
                    pressed.extend(a.map(|a| (ev.id, b, a)));
                }
            }
            // What each pad holds now: face buttons and its direction (d-pad
            // first, then the stick).
            let blocked = BLOCKED.load(Ordering::SeqCst);
            let mut now_held = Vec::new();
            let mut dir = None;
            for (id, g) in gilrs.gamepads() {
                let b = |x| g.is_pressed(x);
                for (i, k) in KEYS.into_iter().enumerate() {
                    if b(k) {
                        now_held.push((id, i as u8));
                    }
                }
                let (x, y) = (g.value(Axis::LeftStickX), g.value(Axis::LeftStickY));
                let d = if b(Button::DPadUp) {
                    Some(Action::Up)
                } else if b(Button::DPadDown) {
                    Some(Action::Down)
                } else if b(Button::DPadLeft) {
                    Some(Action::Left)
                } else if b(Button::DPadRight) {
                    Some(Action::Right)
                } else if y.abs() > 0.55 && y.abs() >= x.abs() {
                    Some(if y > 0.0 { Action::Up } else { Action::Down })
                } else if x.abs() > 0.55 {
                    Some(if x > 0.0 { Action::Right } else { Action::Left })
                } else {
                    None
                };
                if d.is_some() {
                    now_held.push((id, DIR));
                    if !blocked && !stuck.contains(&(id, DIR)) {
                        dir = dir.or(d);
                    }
                }
            }
            if blocked {
                stuck = now_held.into_iter().collect();
                held = None;
                std::thread::sleep(Duration::from_millis(30));
                continue;
            }
            stuck.retain(|k| now_held.contains(k));
            for (id, b, a) in pressed {
                // A fresh press of a held key only counts once it was let go.
                let key = KEYS.iter().position(|k| *k == b).map(|i| (id, i as u8));
                if key.is_some_and(|k| stuck.contains(&k)) {
                    continue;
                }
                on(a);
            }
            let now = Instant::now();
            match (dir, held) {
                (Some(d), Some((h, since, last))) if d == h => {
                    // Repeat: 380 ms first, then 110 ms, 55 ms after 1.5 s.
                    let wait = if last == since {
                        380
                    } else if now - since > Duration::from_millis(1500) {
                        55
                    } else {
                        110
                    };
                    if now - last >= Duration::from_millis(wait) {
                        on(d);
                        held = Some((d, since, now));
                    }
                }
                (Some(d), _) => {
                    on(d);
                    held = Some((d, now, now));
                }
                (None, _) => held = None,
            }
            std::thread::sleep(Duration::from_millis(8));
        }
    });
}
