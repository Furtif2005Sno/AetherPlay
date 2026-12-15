//! In-game menu (option "Menu en jeu"): holding Select + Start pauses the
//! running emulator (its processes are suspended) and brings AetherPlay to
//! the front, which shows the menu ("ingame-menu" event). From there:
//! resume, quick save / load (the emulator's own default hotkeys, sent once
//! it runs again), or quit (asked to close first, ended if it does not).

use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

/// The running game: its emulator (catalog id, for its hotkeys), for the menu.
#[derive(Clone, Default)]
pub struct Game {
    pub emulator: String,
    pub rom_id: u64,
    pub platform: String,
    pub title: String,
}
static GAME: Mutex<Option<Game>> = Mutex::new(None);
/// Pid of the paused emulator, if paused.
static PAUSED: Mutex<Option<u32>> = Mutex::new(None);

pub fn set_game(g: Option<Game>) {
    *GAME.lock().expect("game lock") = g;
}

fn emulator() -> String {
    GAME.lock().expect("game lock").as_ref().map(|g| g.emulator.clone()).unwrap_or_default()
}

pub fn is_paused() -> bool {
    PAUSED.lock().expect("paused lock").is_some()
}

/// The game ended: nothing paused any more.
pub fn game_ended(app: &AppHandle) {
    if PAUSED.lock().expect("paused lock").take().is_some() {
        let _ = app.emit("ingame-menu", serde_json::json!({ "open": false }));
    }
    set_game(None);
}

/// Quick save / load keys of an emulator (its defaults): (save, load).
fn state_keys(emu: &str) -> Option<(Keys, Keys)> {
    use sys::{F1, F2, F3, F4, SHIFT};
    if !cfg!(windows) {
        return None;
    }
    Some(match emu {
        "retroarch" | "ppsspp" => (&[F2], &[F4]),
        "dolphin" | "melonds" => (&[SHIFT, F1], &[F1]),
        "pcsx2" => (&[F1], &[F3]),
        _ => return None,
    })
}

type Keys = &'static [u16];

/// Select + Start held during a game: pause it and show the menu.
pub fn open(app: &AppHandle, pid: u32) {
    {
        let mut p = PAUSED.lock().expect("paused lock");
        if p.is_some() {
            return;
        }
        *p = Some(pid);
    }
    sys::suspend(pid, true);
    let g = GAME.lock().expect("game lock").clone().unwrap_or_default();
    let controls = crate::controls_layout(app.clone(), g.rom_id, g.platform.clone());
    // The menu covers the game's window (its picture, frozen, stays behind).
    let rect = sys::game_rect(pid);
    let _ = app.emit(
        "ingame-menu",
        serde_json::json!({
            "open": true, "states": state_keys(&g.emulator).is_some(), "emulator": g.emulator,
            "title": g.title, "romId": g.rom_id, "controls": controls, "rect": rect,
        }),
    );
    // Once the interface shows its menu window: in front, for the keyboard.
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(350));
        sys::raise_menu();
    });
}

/// A choice of the menu: "resume", "save", "load" or "quit".
pub fn act(app: &AppHandle, what: &str) -> Result<(), String> {
    let Some(pid) = PAUSED.lock().expect("paused lock").take() else { return Ok(()) };
    let _ = app.emit("ingame-menu", serde_json::json!({ "open": false }));
    sys::suspend(pid, false);
    sys::focus(pid);
    let emu = emulator();
    match what {
        "save" | "load" => {
            let Some((save, load)) = state_keys(&emu) else { return Ok(()) };
            // Let the emulator take the keyboard focus first.
            std::thread::sleep(Duration::from_millis(400));
            sys::press(if what == "save" { save } else { load });
        }
        "quit" => {
            sys::close(pid);
            // Closed by itself (saves written): the exit waiter clears it.
            for _ in 0..40 {
                if !crate::gamepad::is_running() {
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            crate::gamepad::quit_game();
        }
        _ => {}
    }
    Ok(())
}

#[cfg(windows)]
mod sys {
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId, OpenProcess, PROCESS_SUSPEND_RESUME};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, SendInput,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GetClientRect, GetForegroundWindow, GetWindow, GetWindowTextW, GetWindowThreadProcessId, HWND_TOPMOST,
        IsIconic, IsWindowVisible, PostMessageW, SW_RESTORE, SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow, SetWindowPos,
        ShowWindow, WM_CLOSE,
    };
    use windows::core::BOOL;

    // Keyboard scan codes (games read them, not virtual keys).
    pub const SHIFT: u16 = 0x2A;
    pub const F1: u16 = 0x3B;
    pub const F2: u16 = 0x3C;
    pub const F3: u16 = 0x3D;
    pub const F4: u16 = 0x3E;

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtSuspendProcess(h: windows::Win32::Foundation::HANDLE) -> i32;
        fn NtResumeProcess(h: windows::Win32::Foundation::HANDLE) -> i32;
    }

    /// (pid, parent pid, exe name) of every process.
    fn processes() -> Vec<(u32, u32, String)> {
        let mut out = Vec::new();
        // SAFETY: plain Toolhelp walk over a snapshot we own and close.
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
            let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut ok = Process32FirstW(snap, &mut e).is_ok();
            while ok {
                let len = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
                out.push((e.th32ProcessID, e.th32ParentProcessID, String::from_utf16_lossy(&e.szExeFile[..len])));
                ok = Process32NextW(snap, &mut e).is_ok();
            }
            let _ = CloseHandle(snap);
        }
        out
    }

    /// The emulator and the processes it started.
    fn tree(pid: u32) -> Vec<u32> {
        let all = processes();
        let mut ids = vec![pid];
        let mut i = 0;
        while i < ids.len() {
            let p = ids[i];
            ids.extend(all.iter().filter(|(c, parent, _)| *parent == p && *c != p).map(|(c, ..)| *c));
            i += 1;
        }
        ids
    }

    pub fn suspend(pid: u32, pause: bool) {
        for id in tree(pid) {
            // SAFETY: handle opened with suspend/resume rights and closed.
            unsafe {
                if let Ok(h) = OpenProcess(PROCESS_SUSPEND_RESUME, false, id) {
                    if pause {
                        NtSuspendProcess(h);
                    } else {
                        NtResumeProcess(h);
                    }
                    let _ = CloseHandle(h);
                }
            }
        }
    }

    /// Visible top-level windows of these processes.
    fn windows_of(pids: &[u32]) -> Vec<HWND> {
        struct Ctx<'a> {
            pids: &'a [u32],
            found: Vec<HWND>,
        }
        unsafe extern "system" fn each(hwnd: HWND, l: LPARAM) -> BOOL {
            // SAFETY: l is the Ctx passed below, alive for the whole walk.
            let ctx = unsafe { &mut *(l.0 as *mut Ctx) };
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
            let top = unsafe { GetWindow(hwnd, GW_OWNER) }.map_or(true, |o| o.is_invalid());
            if ctx.pids.contains(&pid) && top && unsafe { IsWindowVisible(hwnd) }.as_bool() {
                ctx.found.push(hwnd);
            }
            BOOL(1)
        }
        let mut ctx = Ctx { pids, found: Vec::new() };
        // SAFETY: the callback only reads windows and writes to ctx.
        unsafe {
            let _ = EnumWindows(Some(each), LPARAM(&mut ctx as *mut Ctx as isize));
        }
        ctx.found
    }

    /// Foreground, even though another program has it (the input of the
    /// foreground thread is shared for the call).
    fn to_front(hwnd: HWND) {
        // SAFETY: plain window calls; the input attachment is undone.
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            let fg = GetForegroundWindow();
            let fg_thread = GetWindowThreadProcessId(fg, None);
            let me = GetCurrentThreadId();
            let attached = fg_thread != 0 && fg_thread != me && AttachThreadInput(me, fg_thread, true).as_bool();
            let _ = SetForegroundWindow(hwnd);
            if attached {
                let _ = AttachThreadInput(me, fg_thread, false);
            }
        }
    }

    /// AetherPlay's menu window (title "AetherPlay · Pause") in front.
    pub fn raise_menu() {
        let ui: Vec<u32> = processes().into_iter().filter(|(.., n)| n.eq_ignore_ascii_case("aetherplay-ui.exe")).map(|p| p.0).collect();
        for hwnd in windows_of(&ui) {
            let mut buf = [0u16; 64];
            // SAFETY: reads the title into a buffer we own.
            let n = unsafe { GetWindowTextW(hwnd, &mut buf) } as usize;
            if String::from_utf16_lossy(&buf[..n]) == "AetherPlay · Pause" {
                // SAFETY: plain window call.
                unsafe {
                    let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
                }
                to_front(hwnd);
            }
        }
    }

    /// Screen rectangle of the game's picture (client area of its biggest
    /// window), physical pixels: [x, y, width, height].
    pub fn game_rect(pid: u32) -> Option<[i32; 4]> {
        windows_of(&tree(pid))
            .into_iter()
            .filter_map(|hwnd| {
                let mut r = RECT::default();
                let mut p = POINT::default();
                // SAFETY: plain window queries into values we own.
                unsafe {
                    GetClientRect(hwnd, &mut r).ok()?;
                    let _ = ClientToScreen(hwnd, &mut p);
                }
                Some([p.x, p.y, r.right - r.left, r.bottom - r.top])
            })
            .filter(|r| r[2] > 200 && r[3] > 150)
            .max_by_key(|r| r[2] as i64 * r[3] as i64)
    }

    pub fn focus(pid: u32) {
        if let Some(hwnd) = windows_of(&tree(pid)).into_iter().next() {
            to_front(hwnd);
        }
    }

    /// Asks the emulator's windows to close (as their close button does).
    pub fn close(pid: u32) {
        for hwnd in windows_of(&tree(pid)) {
            // SAFETY: posting a message to a window.
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
    }

    /// Presses the keys one after the other (modifiers first, so the
    /// emulator never sees F1 alone for Shift + F1), then releases them.
    pub fn press(keys: &[u16]) {
        let key = |scan: u16, up: bool| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wScan: scan,
                    dwFlags: if up { KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP } else { KEYEVENTF_SCANCODE },
                    ..Default::default()
                },
            },
        };
        let send = |i: INPUT| {
            // SAFETY: one well-formed keyboard input.
            unsafe { SendInput(&[i], std::mem::size_of::<INPUT>() as i32) };
            std::thread::sleep(std::time::Duration::from_millis(90));
        };
        for k in keys {
            send(key(*k, false));
        }
        for k in keys.iter().rev() {
            send(key(*k, true));
        }
    }
}

#[cfg(not(windows))]
mod sys {
    pub const SHIFT: u16 = 0;
    pub const F1: u16 = 0;
    pub const F2: u16 = 0;
    pub const F3: u16 = 0;
    pub const F4: u16 = 0;

    /// The emulator leads its own process group (see emulators::command).
    pub fn suspend(pid: u32, pause: bool) {
        let sig = if pause { "-STOP" } else { "-CONT" };
        let _ = std::process::Command::new("kill").args([sig, "--", &format!("-{pid}")]).status();
    }
    pub fn raise_menu() {}
    pub fn game_rect(_pid: u32) -> Option<[i32; 4]> {
        None
    }
    pub fn focus(_pid: u32) {}
    pub fn close(pid: u32) {
        let _ = std::process::Command::new("kill").args(["-TERM", "--", &format!("-{pid}")]).status();
    }
    /// No key sending here yet: the menu offers no quick save / load.
    pub fn press(_keys: &[u16]) {}
}
