//! Switch decryption keys (`prod.keys`, `title.keys`) for the yuzu-family
//! emulators (Eden, Eglantine). They come from the user's own console; without
//! them games do not start ("decryption keys are missing"). AetherPlay
//! installs a file the user picks into every Switch emulator, and before a
//! launch gives an emulator without keys those of another one on this computer.

use std::path::{Path, PathBuf};

const FILES: &[&str] = &["prod.keys", "title.keys"];

/// `<data>/keys` from the emulator's save root `<data>/nand/user/save`.
pub fn keys_dir(save_root: &Path) -> Option<PathBuf> {
    Some(save_root.parent()?.parent()?.parent()?.join("keys"))
}

pub fn has_keys(dir: &Path) -> bool {
    dir.join("prod.keys").is_file()
}

/// Newest key generation of a prod.keys (highest `master_key_XX`, hex): keys
/// dumped from a console on a newer system have more. None: no master key.
pub fn generation(text: &str) -> Option<u32> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .filter_map(|(k, _)| k.trim().strip_prefix("master_key_"))
        .filter_map(|n| u32::from_str_radix(n, 16).ok())
        .max()
}

/// Generation of the prod.keys in `dir` (None: none there).
pub fn dir_generation(dir: &Path) -> Option<u32> {
    generation(&std::fs::read_to_string(dir.join("prod.keys")).ok()?)
}

/// Whether the prod.keys file `src` is newer than the keys in `dir`.
pub fn newer_than(src: &Path, dir: &Path) -> bool {
    let Some(new) = std::fs::read_to_string(src).ok().and_then(|t| generation(&t)) else { return false };
    dir_generation(dir).is_none_or(|old| new > old)
}

/// A keys file: `name = hex` lines, with the header key for prod.keys.
fn looks_like_keys(text: &str, prod: bool) -> bool {
    let pairs = text
        .lines()
        .filter_map(|l| l.split_once('='))
        .filter(|(k, v)| !k.trim().is_empty() && v.trim().chars().all(|c| c.is_ascii_hexdigit()) && !v.trim().is_empty())
        .count();
    pairs > 0 && (!prod || text.contains("header_key"))
}

/// Installs `src` (the user's prod.keys, any file name) and the `title.keys`
/// next to it, if any, into every folder of `dirs`. Returns how many files
/// were copied per folder.
pub fn import(src: &Path, dirs: &[PathBuf]) -> Result<usize, String> {
    let prod = std::fs::read_to_string(src).map_err(|e| format!("Lecture de {} : {e}", src.display()))?;
    if !looks_like_keys(&prod, true) {
        return Err("Ce fichier ne ressemble pas à un prod.keys (il doit contenir header_key = …).".into());
    }
    let title = src
        .parent()
        .map(|d| d.join("title.keys"))
        .and_then(|p| std::fs::read_to_string(p).ok())
        .filter(|t| looks_like_keys(t, false));
    for dir in dirs {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("prod.keys"), &prod).map_err(|e| e.to_string())?;
        if let Some(t) = &title {
            std::fs::write(dir.join("title.keys"), t).map_err(|e| e.to_string())?;
        }
    }
    Ok(if title.is_some() { 2 } else { 1 })
}

/// Before a launch: folders of `dirs` without prod.keys, or with older ones,
/// get the newest keys among them. Returns the folders filled.
pub fn share(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let Some(from) = dirs.iter().filter(|d| has_keys(d)).max_by_key(|d| dir_generation(d)) else { return Vec::new() };
    let best = dir_generation(from);
    let mut filled = Vec::new();
    for dir in dirs.iter().filter(|d| !has_keys(d) || dir_generation(d) < best) {
        let ok = std::fs::create_dir_all(dir).is_ok()
            && FILES.iter().filter(|f| from.join(f).is_file()).all(|f| std::fs::copy(from.join(f), dir.join(f)).is_ok());
        if ok {
            filled.push(dir.clone());
        }
    }
    filled
}

/// `<data>/nand/system/Contents/registered` (system firmware NCAs) from the
/// keys folder `<data>/keys`.
pub fn firmware_dir(keys_dir: &Path) -> Option<PathBuf> {
    Some(keys_dir.parent()?.join("nand").join("system").join("Contents").join("registered"))
}

/// A file of a system firmware: `.nca` (Switch), plus `.cnmt` (Switch 2).
fn is_firmware_file(name: &str) -> bool {
    let l = name.to_lowercase();
    l.ends_with(".nca") || l.ends_with(".cnmt")
}

pub fn has_firmware(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .map(|it| it.filter_map(Result::ok).any(|e| e.file_name().to_string_lossy().to_lowercase().ends_with(".nca")))
        .unwrap_or(false)
}

/// The firmware archive among a console's Firmware / BIOS files: a `.zip`,
/// whatever its name. One that says firmware (or fw) first, then the newest
/// version in its name, then the biggest.
pub fn pick_firmware<'a>(files: impl IntoIterator<Item = (&'a str, u64)>) -> Option<&'a str> {
    let version = |name: &str| -> Vec<u64> {
        name.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).filter_map(|s| s.parse().ok()).collect()
    };
    files
        .into_iter()
        .filter(|(n, _)| n.to_lowercase().ends_with(".zip"))
        .max_by_key(|(n, size)| {
            let l = n.to_lowercase();
            (l.contains("firmware") || l.contains("fw"), version(n), *size)
        })
        .map(|(n, _)| n)
}

/// Before a launch: emulators of the same console without firmware get the
/// files of the first one that has them (`dirs`: their `registered` folders).
/// Returns the folders filled.
pub fn share_firmware(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let Some(from) = dirs.iter().find(|d| has_firmware(d)) else { return Vec::new() };
    let Ok(entries) = std::fs::read_dir(from) else { return Vec::new() };
    let ncas: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.file_name().is_some_and(|n| is_firmware_file(&n.to_string_lossy())))
        .collect();
    let mut filled = Vec::new();
    for dir in dirs.iter().filter(|d| !has_firmware(d)) {
        let ok = std::fs::create_dir_all(dir).is_ok()
            && ncas.iter().all(|p| p.file_name().is_some_and(|n| std::fs::copy(p, dir.join(n)).is_ok()));
        if ok {
            filled.push(dir.clone());
        } else {
            // Half a firmware would pass for a whole one: take it back out.
            for n in ncas.iter().filter_map(|p| p.file_name()) {
                let _ = std::fs::remove_file(dir.join(n));
            }
        }
    }
    filled
}

/// What AetherPlay installed in a `registered` folder (`name size` of the
/// archive), written beside it. None: nothing, or a firmware installed by
/// hand, which AetherPlay then leaves alone.
fn marker(dir: &Path) -> PathBuf {
    dir.with_file_name("aetherplay-firmware.txt")
}

pub fn installed_by_us(dir: &Path) -> Option<String> {
    std::fs::read_to_string(marker(dir)).ok().map(|s| s.trim().to_string())
}

pub fn mark_installed(dir: &Path, id: &str) {
    let _ = std::fs::write(marker(dir), id);
}

/// Installs a firmware archive (a `.zip` of `.nca` files, and `.cnmt` for the
/// Switch 2, as dumped from the console) into `dir`, like the emulator's "Install firmware". Extracted
/// beside it first, so a broken archive leaves `dir` as it was. Returns the
/// number of files.
pub fn install_firmware(zip: &Path, dir: &Path) -> Result<usize, String> {
    let file = std::fs::File::open(zip).map_err(|e| format!("Lecture de {} : {e}", zip.display()))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("{} n'est pas un zip lisible : {e}", zip.display()))?;
    let tmp = dir.with_file_name("registered.aetherplay-tmp");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let extract = |archive: &mut zip::ZipArchive<std::fs::File>| -> Result<Vec<String>, String> {
        let mut names = Vec::new();
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
            if entry.is_dir() {
                continue;
            }
            // Only the file name: NCAs may sit in a folder of the archive.
            let Some(name) = entry.enclosed_name().and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())) else {
                continue;
            };
            if !is_firmware_file(&name) {
                continue;
            }
            let mut out = std::fs::File::create(tmp.join(&name)).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out).map_err(|e| format!("{name} : {e}"))?;
            names.push(name);
        }
        Ok(names)
    };
    let names = match extract(&mut archive) {
        Ok(n) if n.is_empty() => Err("ce zip ne contient aucun fichier .nca (firmware Switch / Switch 2 attendu)".to_string()),
        r => r,
    };
    let res = names.and_then(|names| {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        // The archive is whole: the previous firmware's files go first.
        if let Ok(old) = std::fs::read_dir(dir) {
            for e in old.filter_map(Result::ok) {
                if is_firmware_file(&e.file_name().to_string_lossy()) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        for name in &names {
            let to = dir.join(name);
            if std::fs::rename(tmp.join(name), &to).is_err() {
                std::fs::copy(tmp.join(name), &to).map_err(|e| format!("{name} : {e}"))?;
            }
        }
        Ok(names.len())
    });
    let _ = std::fs::remove_dir_all(&tmp);
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn firmware_zip_is_installed() {
        use std::io::Write;
        let root = std::env::temp_dir().join(format!("aep-fw-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let reg = firmware_dir(&root.join("eden/keys")).unwrap();
        assert_eq!(reg, root.join("eden/nand/system/Contents/registered"));
        let make = |name: &str, files: &[&str]| {
            let path = root.join(name);
            let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            for f in files {
                z.start_file(*f, zip::write::SimpleFileOptions::default()).unwrap();
                z.write_all(b"nca").unwrap();
            }
            z.finish().unwrap();
            path
        };
        assert!(install_firmware(&make("empty.zip", &["readme.txt"]), &reg).is_err());
        assert!(!has_firmware(&reg));
        let n = install_firmware(&make("fw.zip", &["Firmware 20/a.nca", "b.cnmt.nca", "c.cnmt", "notes.txt"]), &reg).unwrap();
        assert_eq!(n, 3);
        mark_installed(&reg, "fw.zip 3");
        assert_eq!(installed_by_us(&reg).as_deref(), Some("fw.zip 3"));
        // A new archive replaces the old firmware's files.
        assert_eq!(install_firmware(&make("fw2.zip", &["z.nca"]), &reg).unwrap(), 1);
        assert!(reg.join("z.nca").is_file() && !reg.join("a.nca").exists() && !reg.join("c.cnmt").exists());
        assert_eq!(install_firmware(&make("fw3.zip", &["Firmware 20/a.nca", "b.cnmt.nca", "c.cnmt"]), &reg).unwrap(), 3);
        assert!(has_firmware(&reg) && reg.join("a.nca").is_file() && reg.join("b.cnmt.nca").is_file());
        assert!(!reg.with_file_name("registered.aetherplay-tmp").exists());
        let other = firmware_dir(&root.join("eglantine/keys")).unwrap();
        assert_eq!(share_firmware(&[reg.clone(), other.clone()]), vec![other.clone()]);
        assert!(other.join("a.nca").is_file() && other.join("b.cnmt.nca").is_file() && other.join("c.cnmt").is_file());
        assert!(share_firmware(&[reg.clone(), other.clone()]).is_empty());
        let files = [("prod.keys", 1), ("Firmware.20.1.0.zip", 9), ("Firmware.23.6.0.zip", 5), ("saves.zip", 99)];
        assert_eq!(pick_firmware(files), Some("Firmware.23.6.0.zip"));
        assert_eq!(pick_firmware([("prod.keys", 1), ("switch_system.zip", 3), ("x.zip", 1)]), Some("switch_system.zip"));
        assert_eq!(pick_firmware([("prod.keys", 1)]), None);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn keys_are_imported_then_shared() {
        let root = std::env::temp_dir().join(format!("aep-keys-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (eden, eglantine, src) = (root.join("eden/keys"), root.join("eglantine/keys"), root.join("dump"));
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("bad.keys"), "hello").unwrap();
        assert!(import(&src.join("bad.keys"), std::slice::from_ref(&eden)).is_err());
        std::fs::write(src.join("prod.keys"), "header_key = 00ff\nmaster_key_00 = abcd\n").unwrap();
        std::fs::write(src.join("title.keys"), "0100000000010000 = 1234\n").unwrap();
        assert_eq!(import(&src.join("prod.keys"), std::slice::from_ref(&eglantine)).unwrap(), 2);
        assert!(!has_keys(&eden));
        assert_eq!(share(&[eden.clone(), eglantine.clone()]), vec![eden.clone()]);
        assert!(eden.join("prod.keys").is_file() && eden.join("title.keys").is_file());
        assert_eq!(keys_dir(Path::new("/a/eden/nand/user/save")), Some(PathBuf::from("/a/eden/keys")));
        // Newer keys (one more master key) replace older ones, not the reverse.
        assert_eq!(dir_generation(&eden), Some(0));
        std::fs::write(src.join("new.keys"), "header_key = 00ff\nmaster_key_00 = ab\nmaster_key_15 = cd\nmaster_key_source = ef\n").unwrap();
        assert!(newer_than(&src.join("new.keys"), &eden) && !newer_than(&src.join("prod.keys"), &eden));
        import(&src.join("new.keys"), std::slice::from_ref(&eden)).unwrap();
        assert_eq!(dir_generation(&eden), Some(0x15));
        assert_eq!(share(&[eden.clone(), eglantine.clone()]), vec![eglantine.clone()]);
        assert_eq!(dir_generation(&eglantine), Some(0x15));
        assert!(share(&[eden.clone(), eglantine.clone()]).is_empty());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
