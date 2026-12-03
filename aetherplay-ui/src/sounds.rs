//! Menu sounds (option, off by default): tiny soft blips synthesised here, no
//! audio files. One thread owns the audio output, opened the first time a
//! sound plays; without an output device, sounds just stay silent.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sound {
    /// Focus moved (d-pad, stick, arrows).
    Move,
    /// LB / RB / LT / RT: tab or page.
    Tab,
    /// A: open, confirm.
    Select,
    /// B: back.
    Back,
}

static ON: AtomicBool = AtomicBool::new(false);
static TX: OnceLock<Mutex<Sender<Sound>>> = OnceLock::new();

pub fn set_enabled(on: bool) {
    ON.store(on, Ordering::SeqCst);
}

pub fn play(s: Sound) {
    if !ON.load(Ordering::SeqCst) {
        return;
    }
    let tx = TX.get_or_init(|| Mutex::new(spawn()));
    let _ = tx.lock().expect("sounds").send(s);
}

const RATE: u32 = 44_100;

/// A soft note: sine with a touch of its octave, 3 ms attack, exponential
/// decay (`tau` seconds), `len` seconds long.
fn blip(out: &mut Vec<f32>, at: f32, freq: f32, tau: f32, len: f32, gain: f32) {
    let start = (at * RATE as f32) as usize;
    let n = (len * RATE as f32) as usize;
    if out.len() < start + n {
        out.resize(start + n, 0.0);
    }
    for i in 0..n {
        let t = i as f32 / RATE as f32;
        let env = (t / 0.003).min(1.0) * (-t / tau).exp();
        let w = std::f32::consts::TAU * freq * t;
        out[start + i] += gain * env * (w.sin() + 0.18 * (2.0 * w).sin());
    }
}

fn samples(s: Sound) -> Vec<f32> {
    let mut v = Vec::new();
    match s {
        Sound::Move => blip(&mut v, 0.0, 1046.5, 0.012, 0.06, 0.07),
        Sound::Tab => blip(&mut v, 0.0, 783.99, 0.018, 0.08, 0.08),
        Sound::Select => {
            blip(&mut v, 0.0, 783.99, 0.020, 0.07, 0.08);
            blip(&mut v, 0.045, 1174.66, 0.030, 0.10, 0.08);
        }
        Sound::Back => {
            blip(&mut v, 0.0, 987.77, 0.020, 0.07, 0.07);
            blip(&mut v, 0.045, 659.25, 0.030, 0.10, 0.07);
        }
    }
    v
}

fn spawn() -> Sender<Sound> {
    let (tx, rx) = channel::<Sound>();
    std::thread::spawn(move || {
        let Ok(mut sink) = rodio::DeviceSinkBuilder::open_default_sink() else { return };
        sink.log_on_drop(false);
        let all = [Sound::Move, Sound::Tab, Sound::Select, Sound::Back].map(|s| (s, samples(s)));
        let (ch, rate) = (std::num::NonZero::new(1u16).expect("1"), std::num::NonZero::new(RATE).expect("rate"));
        let mut last_move = Instant::now() - Duration::from_secs(1);
        for s in rx {
            // Held direction repeats fast: a tick every 70 ms at most.
            if s == Sound::Move {
                if last_move.elapsed() < Duration::from_millis(70) {
                    continue;
                }
                last_move = Instant::now();
            }
            if let Some((_, data)) = all.iter().find(|(k, _)| *k == s) {
                sink.mixer().add(rodio::buffer::SamplesBuffer::new(ch, rate, data.clone()));
            }
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blips_are_short_and_soft() {
        for s in [Sound::Move, Sound::Tab, Sound::Select, Sound::Back] {
            let v = samples(s);
            assert!(v.len() < RATE as usize / 5, "{s:?} too long");
            assert!(v.iter().all(|x| x.abs() < 0.25), "{s:?} too loud");
        }
    }
}
