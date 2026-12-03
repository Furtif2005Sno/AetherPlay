//! System battery (handheld PCs, laptops): None on a desktop.

#[cfg(windows)]
pub fn system() -> Option<(u8, bool)> {
    #[repr(C)]
    struct Status {
        ac: u8,
        flag: u8,
        percent: u8,
        saver: u8,
        life: u32,
        full: u32,
    }
    unsafe extern "system" {
        fn GetSystemPowerStatus(s: *mut Status) -> i32;
    }
    let mut s = Status { ac: 0, flag: 0, percent: 0, saver: 0, life: 0, full: 0 };
    // SAFETY: plain struct filled by the OS.
    if unsafe { GetSystemPowerStatus(&mut s) } == 0 || s.flag & 128 != 0 || s.percent > 100 {
        return None; // 128 = no system battery
    }
    Some((s.percent, s.ac == 1))
}

#[cfg(target_os = "linux")]
pub fn system() -> Option<(u8, bool)> {
    let dir = std::fs::read_dir("/sys/class/power_supply").ok()?;
    for e in dir.flatten() {
        let p = e.path();
        if std::fs::read_to_string(p.join("type")).ok()?.trim() != "Battery" {
            continue;
        }
        let level: u8 = std::fs::read_to_string(p.join("capacity")).ok()?.trim().parse().ok()?;
        let charging = std::fs::read_to_string(p.join("status")).is_ok_and(|s| s.trim() == "Charging");
        return Some((level, charging));
    }
    None
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn system() -> Option<(u8, bool)> {
    None
}
