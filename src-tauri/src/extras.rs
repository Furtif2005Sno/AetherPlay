//! Updates and DLC that RomM lists as separate ROMs of a game ("siblings"),
//! made available to the emulator before the game starts:
//! * Switch / Switch 2 (Eden, Eglantine): folder registered as external
//!   content in `qt-config.ini` (see `emulators::register_external_content`);
//! * 3DS (Azahar): `.cia` files installed with `azahar -i <file>`;
//! * Wii U (Cemu): unpacked titles (`code/`, `content/`, `meta/meta.xml`)
//!   copied into `mlc01/usr/title/<high>/<low>`.

use std::path::{Path, PathBuf};

/// How an emulator takes updates/DLC.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    ExternalContent,
    InstallCia,
    CemuMlc,
}

pub fn mode(emu_id: &str, has_config_ini: bool) -> Option<Mode> {
    if has_config_ini {
        return Some(Mode::ExternalContent);
    }
    match emu_id {
        "azahar" => Some(Mode::InstallCia),
        "cemu" => Some(Mode::CemuMlc),
        _ => None,
    }
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Marker of an extra already installed (by file name and size), so a CIA
/// or a Wii U title is not installed again at every launch.
fn marker(extras: &Path, name: &str, size: u64) -> PathBuf {
    extras.join(format!(".installed-{size}-{name}"))
}

pub fn installed(extras: &Path, name: &str, size: u64) -> bool {
    marker(extras, name, size).exists()
}

pub fn mark_installed(extras: &Path, name: &str, size: u64) {
    let _ = std::fs::write(marker(extras, name, size), b"");
}

/// Runs the emulator with `args` about `file` (a Flatpak gets access to the
/// file's folder) and waits for it, its output read (no message box waits).
pub fn run_with_file(exe: &str, args: &[&str], file: &Path) -> Result<std::process::Output, String> {
    let mut cmd = match crate::emulators::flatpak_id(exe) {
        Some(id) => {
            let mut c = std::process::Command::new("flatpak");
            c.arg("run");
            if let Some(dir) = file.parent() {
                c.arg(format!("--filesystem={}", dir.display()));
            }
            c.arg(id);
            c
        }
        None => {
            let bin = crate::emulators::executable_path(exe)?;
            let mut c = std::process::Command::new(&bin);
            if let Some(dir) = bin.parent() {
                c.current_dir(dir);
            }
            c
        }
    };
    cmd.args(args)
        .arg(file)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .output()
        .map_err(err)
}

/// PS3: RPCS3 keeps its system in `<root>/dev_flash`, next to `dev_hdd0`
/// (the save folder `<root>/dev_hdd0/home/…/savedata` gives the root).
pub fn rpcs3_root(save_dir: &Path) -> Option<PathBuf> {
    save_dir.ancestors().find(|p| p.file_name().is_some_and(|n| n == "dev_hdd0"))?.parent().map(Path::to_path_buf)
}

pub fn rpcs3_has_firmware(root: &Path) -> bool {
    root.join("dev_flash").join("vsh").join("module").join("vsh.self").is_file()
}

/// Installs a PS3 system update (`PS3UPDAT.PUP`) into RPCS3, without its
/// window (`--headless --installfw`): it installs and quits.
pub fn install_pup(exe: &str, pup: &Path) -> Result<(), String> {
    let out = run_with_file(exe, &["--headless", "--installfw"], pup)?;
    if out.status.success() {
        Ok(())
    } else {
        let text = String::from_utf8_lossy(&out.stderr);
        Err(text.lines().last().unwrap_or("installation refusée").trim().to_string())
    }
}

/// 3DS: installs `cia` into Azahar's NAND/SD (`azahar -i`). Its result goes
/// to standard output when it is read, so no message box waits for a click.
pub fn install_cia(exe: &str, cia: &Path) -> Result<(), String> {
    let out = run_with_file(exe, &["-i"], cia)?;
    if out.status.success() {
        Ok(())
    } else {
        let text = String::from_utf8_lossy(&out.stdout);
        Err(text.lines().last().unwrap_or("installation refusée").trim().to_string())
    }
}

/// Title id in a Wii U `meta/meta.xml` (`<title_id …>0005000E101C9500</title_id>`).
fn wiiu_title_id(meta: &Path) -> Option<String> {
    let xml = std::fs::read_to_string(meta).ok()?;
    let start = xml.find("<title_id")?;
    let value = &xml[start..];
    let value = &value[value.find('>')? + 1..];
    let id = value[..value.find('<')?].trim().to_lowercase();
    (id.len() == 16 && id.chars().all(|c| c.is_ascii_hexdigit())).then_some(id)
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(err)?;
    for e in std::fs::read_dir(from).map_err(err)? {
        let e = e.map_err(err)?;
        let target = to.join(e.file_name());
        if e.file_type().map_err(err)?.is_dir() {
            copy_dir(&e.path(), &target)?;
        } else {
            std::fs::copy(e.path(), &target).map_err(err)?;
        }
    }
    Ok(())
}

fn titles(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if dir.join("meta").join("meta.xml").is_file() {
        out.push(dir.to_path_buf());
        return;
    }
    if depth >= 4 {
        return;
    }
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.path().is_dir() {
            titles(&e.path(), depth + 1, out);
        }
    }
}

/// Wii U: copies the update (`0005000e…`) and DLC (`0005000c…`) titles found
/// in `folder` into Cemu's `mlc`. Returns their ids. Encrypted WUP packages
/// (`.app`/`.tmd`) are not handled here: Cemu installs those from its menu.
pub fn install_cemu(folder: &Path, mlc: &Path) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    titles(folder, 0, &mut found);
    let mut done = Vec::new();
    for dir in found {
        let Some(id) = wiiu_title_id(&dir.join("meta").join("meta.xml")) else { continue };
        let (high, low) = id.split_at(8);
        if high != "0005000e" && high != "0005000c" {
            continue;
        }
        copy_dir(&dir, &mlc.join("usr").join("title").join(high).join(low))?;
        done.push(id);
    }
    if done.is_empty() {
        return Err("aucun titre Wii U décompressé (code/content/meta) : à installer depuis Cemu".into());
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes() {
        assert_eq!(mode("eden", true), Some(Mode::ExternalContent));
        assert_eq!(mode("azahar", false), Some(Mode::InstallCia));
        assert_eq!(mode("cemu", false), Some(Mode::CemuMlc));
        assert_eq!(mode("pcsx2", false), None);
    }

    #[test]
    fn cemu_update_and_dlc_go_to_mlc() {
        let root = std::env::temp_dir().join(format!("aep-cemu-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let upd = root.join("in/Game Update");
        std::fs::create_dir_all(upd.join("meta")).unwrap();
        std::fs::create_dir_all(upd.join("code")).unwrap();
        std::fs::write(upd.join("code/app.rpx"), b"x").unwrap();
        std::fs::write(
            upd.join("meta/meta.xml"),
            "<menu><title_id type=\"hexBinary\" length=\"8\">0005000E101C9500</title_id></menu>",
        )
        .unwrap();
        let mlc = root.join("mlc01");
        assert_eq!(install_cemu(&root.join("in"), &mlc).unwrap(), vec!["0005000e101c9500"]);
        assert!(mlc.join("usr/title/0005000e/101c9500/code/app.rpx").is_file());
        let base = root.join("base/Game");
        std::fs::create_dir_all(base.join("meta")).unwrap();
        std::fs::write(base.join("meta/meta.xml"), "<title_id>000500001010EC00</title_id>").unwrap();
        assert!(install_cemu(&root.join("base"), &mlc).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rpcs3_root_from_save_folder() {
        let save = Path::new("/home/deck/.config/rpcs3/dev_hdd0/home/00000001/savedata");
        assert_eq!(rpcs3_root(save), Some(PathBuf::from("/home/deck/.config/rpcs3")));
        assert_eq!(rpcs3_root(Path::new("/tmp/other")), None);
    }
}
