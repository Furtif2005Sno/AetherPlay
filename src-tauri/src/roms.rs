//! Multi-file ROMs: RomM serves them as one zip. We extract it into a folder
//! and pick the file to hand to the emulator.

use std::path::{Path, PathBuf};

/// Written once extraction succeeded, so an interrupted one is redone.
pub const MARKER: &str = ".romm-complete";

/// Launchable extensions, most preferred first (playlists, then disc
/// descriptors, then images, then single-file formats).
const PRIORITY: &[&str] = &[
    "m3u", "cue", "gdi", "ccd", "mds", "chd", "iso", "cso", "rvz", "gcm", "wbfs", "wua", "wud", "rpx",
    "xci", "nsp", "xcz", "nsz", "3ds", "cci", "cia", "nds", "pbp", "elf", "bin", "img",
];
/// Base game + updates/DLC share these: see `switch_role`.
const LARGEST_WINS: &[&str] = &["xci", "nsp", "xcz", "nsz"];

/// What a Switch file is, from its name: 0 base game, 1 unknown, 2 update or
/// DLC. Dump names carry the title id (`[0100ABCD12340000]`: base ids end in
/// 000, updates in 800, DLC in their index) and often a tag
/// (`[UPD]`, `[DLC]`, `[v131072]` for an update version).
pub fn switch_role(p: &Path) -> u8 {
    // RomM's layout: the base game in the game's folder, updates in `update/`
    // and DLC in `dlc/`.
    let in_extras_folder = p.parent().into_iter().flat_map(Path::components).any(|c| {
        matches!(c.as_os_str().to_string_lossy().to_lowercase().as_str(), "dlc" | "dlcs" | "update" | "updates" | "patch" | "patches")
    });
    if in_extras_folder {
        return 2;
    }
    let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let ids: Vec<&str> = name
        .split(|c: char| !c.is_ascii_hexdigit())
        .filter(|w| w.len() == 16 && w.starts_with("01"))
        .collect();
    if let Some(id) = ids.first() {
        return if id.ends_with("000") { 0 } else { 2 };
    }
    let words: Vec<&str> = name.split(|c: char| !c.is_ascii_alphanumeric()).collect();
    if words.iter().any(|w| matches!(*w, "upd" | "update" | "dlc" | "patch" | "addon")) {
        return 2;
    }
    // Version tags: `v0` / `v1.0.0` is the base game, `v131072` / `v1.4.0` an update.
    let version = name
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '.'))
        .filter_map(|w| w.strip_prefix('v'))
        .map(|v| v.trim_end_matches('.'))
        .find(|v| !v.is_empty() && v.split('.').all(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())));
    if let Some(v) = version {
        let parts: Vec<u64> = v.split('.').filter_map(|n| n.parse().ok()).collect();
        let base = match parts.as_slice() {
            [n] => *n == 0,
            [major, rest @ ..] => *major <= 1 && rest.iter().all(|n| *n == 0),
            [] => false,
        };
        return if base { 0 } else { 2 };
    }
    if words.contains(&"base") { 0 } else { 1 }
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Extracts `zip_path` into `dest`, calling `progress(done, total)` (bytes
/// written, uncompressed size) along the way. Entries escaping `dest` are
/// rejected.
pub fn extract_with_progress(zip_path: &Path, dest: &Path, mut progress: impl FnMut(u64, u64)) -> Result<(), String> {
    use std::io::{Read, Write};
    let _ = std::fs::remove_dir_all(dest);
    std::fs::create_dir_all(dest).map_err(err)?;
    let file = std::fs::File::open(zip_path).map_err(err)?;
    let mut archive = zip::ZipArchive::new(file).map_err(err)?;
    let mut total = 0u64;
    for i in 0..archive.len() {
        total += archive.by_index(i).map(|f| f.size()).unwrap_or(0);
    }
    let mut done = 0u64;
    let mut buf = vec![0u8; 1 << 20];
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(err)?;
        let Some(rel) = entry.enclosed_name() else {
            return Err(format!("Chemin refusé dans l'archive : {}", entry.name().unwrap_or_default()));
        };
        let out = dest.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(err)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(err)?;
        }
        let mut w = std::io::BufWriter::new(std::fs::File::create(&out).map_err(err)?);
        loop {
            let n = entry.read(&mut buf).map_err(err)?;
            if n == 0 {
                break;
            }
            w.write_all(&buf[..n]).map_err(err)?;
            done += n as u64;
            progress(done, total);
        }
        w.flush().map_err(err)?;
    }
    progress(total, total);
    std::fs::write(dest.join(MARKER), b"").map_err(err)
}

fn files(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() && depth < 6 {
            files(&p, depth + 1, out);
        } else if p.is_file() {
            out.push(p);
        }
    }
}

fn ext(p: &Path) -> String {
    p.extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase()
}

/// Whether `name` ends in a file extension (`Game.nsp`), unlike a folder name,
/// even one with dots (`Game (v1.1.0)`, `Super Mario Bros. 3`).
pub fn has_file_extension(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| (1..=5).contains(&e.len()) && e.chars().all(|c| c.is_ascii_alphanumeric()) && e.chars().any(|c| c.is_ascii_alphabetic()))
}

/// Whether the file starts like a zip archive.
pub fn is_zip(p: &Path) -> bool {
    use std::io::Read;
    let mut magic = [0u8; 4];
    std::fs::File::open(p).and_then(|mut f| f.read_exact(&mut magic)).is_ok() && magic == [b'P', b'K', 3, 4]
}

/// Whether an .m3u lists disc images (a real multi-disc playlist).
fn lists_discs(m3u: &Path) -> bool {
    const DISCS: &[&str] = &["cue", "chd", "gdi", "ccd", "mds", "iso", "cso", "bin", "img", "pbp", "rvz", "gcm"];
    std::fs::read_to_string(m3u).is_ok_and(|t| {
        t.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).any(|l| DISCS.contains(&ext(Path::new(l)).as_str()))
    })
}

/// Files with extension `wanted` in an extracted ROM folder, other than the
/// one launched: updates and DLC shipped with the game.
pub fn extra_files(dir: &Path, target: &Path, wanted: &[&str]) -> Vec<PathBuf> {
    let mut all = Vec::new();
    files(dir, 0, &mut all);
    all.sort();
    all.into_iter().filter(|p| p != target && wanted.contains(&ext(p).as_str())).collect()
}

/// Folders holding those extra files (each registered as external content).
pub fn extra_dirs(dir: &Path, target: &Path, wanted: &[&str]) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = extra_files(dir, target, wanted).iter().filter_map(|p| p.parent().map(Path::to_path_buf)).collect();
    dirs.dedup();
    dirs.sort();
    dirs.dedup();
    dirs
}

/// Picks the file to launch in an extracted multi-file ROM.
pub fn launch_target(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let mut all = Vec::new();
    files(dir, 0, &mut all);
    all.sort();

    // PS3 disc/folder games: RPCS3 boots the EBOOT.BIN.
    if let Some(eboot) = all.iter().find(|p| p.ends_with("PS3_GAME/USRDIR/EBOOT.BIN")) {
        return Ok(eboot.clone());
    }

    // Multi-disc without playlist: write one so emulators can swap discs.
    let discs: Vec<&PathBuf> = all.iter().filter(|p| matches!(ext(p).as_str(), "cue" | "chd" | "gdi")).collect();
    if discs.len() > 1 && !all.iter().any(|p| ext(p) == "m3u") {
        let m3u = dir.join(format!("{name}.m3u"));
        let body: Vec<String> = discs
            .iter()
            .filter_map(|p| p.strip_prefix(dir).ok())
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .collect();
        std::fs::write(&m3u, body.join("\n")).map_err(err)?;
        return Ok(m3u);
    }

    for wanted in PRIORITY {
        // A playlist only for discs: RomM adds an .m3u to every folder it
        // zips, listing whatever is inside (Switch files, updates, DLC).
        let mut hits = all.iter().filter(|p| ext(p) == *wanted && (*wanted != "m3u" || lists_discs(p)));
        let pick = if LARGEST_WINS.contains(wanted) {
            // The file named as the base game, else the biggest (base games
            // are usually larger than their updates and DLC).
            hits.min_by_key(|p| (switch_role(p), std::cmp::Reverse(p.metadata().map(|m| m.len()).unwrap_or(0))))
        } else {
            hits.next()
        };
        if let Some(p) = pick {
            return Ok(p.clone());
        }
    }
    // Unknown layout: hand the folder itself to the emulator.
    Ok(dir.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(name: &str, files: &[(&str, usize)]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("romm-multi-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (f, size) in files {
            let p = root.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, vec![0u8; *size]).unwrap();
        }
        root
    }

    #[test]
    fn single_disc_prefers_cue_over_bin() {
        let d = tree("cue", &[("Game.bin", 10), ("Game.cue", 1)]);
        assert_eq!(launch_target(&d, "Game").unwrap(), d.join("Game.cue"));
    }

    #[test]
    fn multi_disc_gets_a_playlist() {
        let d = tree("m3u", &[("G (Disc 2).cue", 1), ("G (Disc 1).cue", 1), ("G (Disc 1).bin", 9)]);
        let t = launch_target(&d, "G").unwrap();
        assert_eq!(t, d.join("G.m3u"));
        assert_eq!(std::fs::read_to_string(t).unwrap(), "G (Disc 1).cue\nG (Disc 2).cue");
    }

    #[test]
    fn switch_picks_base_game_and_ps3_picks_eboot() {
        let d = tree("nsp", &[("Base.nsp", 100), ("Update.nsp", 10)]);
        assert_eq!(launch_target(&d, "x").unwrap(), d.join("Base.nsp"));
        // An update bigger than the base game: the names decide.
        let d = tree(
            "nsp-ids",
            &[
                ("LEGO Horizon [0100D8A01C2D2000][v0].nsp", 50),
                ("LEGO Horizon [0100D8A01C2D2800][v262144].nsp", 90),
                ("LEGO Horizon DLC [0100D8A01C2D3001].nsp", 5),
                ("LEGO Horizon DLC [0100D8A01C2D3002].nsp", 5),
            ],
        );
        assert_eq!(launch_target(&d, "x").unwrap(), d.join("LEGO Horizon [0100D8A01C2D2000][v0].nsp"));
        let d = tree("nsp-tags", &[("Game [UPD].nsp", 90), ("Game.nsp", 50), ("Game [DLC].nsp", 5)]);
        assert_eq!(launch_target(&d, "x").unwrap(), d.join("Game.nsp"));
        let d = tree("ps3", &[("G/PS3_GAME/USRDIR/EBOOT.BIN", 5), ("G/PS3_DISC.SFB", 1)]);
        assert_eq!(launch_target(&d, "x").unwrap(), d.join("G/PS3_GAME/USRDIR/EBOOT.BIN"));
    }

    #[test]
    fn switch_roles_from_names() {
        let r = |n: &str| switch_role(Path::new(n));
        assert_eq!(r("Lego Horizon Adventures (V1.0.0).nsp"), 0);
        assert_eq!(r("Lego Horizon Adventures (V1.4.0).nsp"), 2);
        assert_eq!(r("Game [0100ABCD12340000][v0].nsp"), 0);
        assert_eq!(r("Game [0100ABCD12340800][v131072].nsp"), 2);
        assert_eq!(r("Game [v131072].nsp"), 2);
        assert_eq!(r("Game [DLC] Pack.nsp"), 2);
        assert_eq!(r("Game (Base).nsp"), 0);
        assert_eq!(r("Game - Extra Pack.nsp"), 1);
    }

    #[test]
    fn romm_folder_with_update_and_dlc() {
        let d = tree(
            "lego",
            &[
                ("LEGO Horizon Adventures (v1.0.0).nsp", 50),
                ("update/LEGO Horizon Adventures (v1.4.0).nsp", 80),
                ("dlc/LEGO Horizon Adventures [DLC][010073C01AF35001].nsp", 1),
                ("dlc/LEGO Horizon Adventures [DLC][010073C01AF35002].nsp", 1),
                ("LEGO Horizon Adventures.m3u", 1),
            ],
        );
        std::fs::write(d.join("LEGO Horizon Adventures.m3u"), "LEGO Horizon Adventures (v1.0.0).nsp
update/LEGO Horizon Adventures (v1.4.0).nsp
").unwrap();
        let target = launch_target(&d, "LEGO").unwrap();
        assert_eq!(target, d.join("LEGO Horizon Adventures (v1.0.0).nsp"));
        let dirs = extra_dirs(&d, &target, &["nsp", "xci", "nsz", "xcz"]);
        assert_eq!(dirs, vec![d.join("dlc"), d.join("update")]);
        assert_eq!(switch_role(&d.join("update/Game.nsp")), 2);
    }

    #[test]
    fn disc_playlist_is_still_used() {
        let d = tree("discs", &[("G (Disc 1).cue", 1), ("G (Disc 2).cue", 1), ("G.m3u", 1)]);
        std::fs::write(d.join("G.m3u"), "G (Disc 1).cue
G (Disc 2).cue
").unwrap();
        assert_eq!(launch_target(&d, "G").unwrap(), d.join("G.m3u"));
    }

    #[test]
    fn folder_names_have_no_file_extension() {
        assert!(has_file_extension("Game.nsp"));
        assert!(has_file_extension("Game (Europe).iso"));
        assert!(has_file_extension("game.7z"));
        assert!(!has_file_extension("LEGOHorizon"));
        assert!(!has_file_extension("Game (v1.1.0)"));
        assert!(!has_file_extension("Super Mario Bros. 3"));
    }

    #[test]
    fn extraction_reports_progress_to_the_total() {
        use std::io::Write;
        let root = std::env::temp_dir().join(format!("aep-zip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let zip_path = root.join("g.zip");
        let mut w = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        w.start_file("Game.nsp", opts).unwrap();
        w.write_all(&vec![1u8; 3_000_000]).unwrap();
        w.start_file("update/Game (v1.4.0).nsp", opts).unwrap();
        w.write_all(&vec![2u8; 1_000]).unwrap();
        w.finish().unwrap();
        let mut seen = Vec::new();
        extract_with_progress(&zip_path, &root.join("out"), |d, t| seen.push((d, t))).unwrap();
        assert_eq!(seen.last(), Some(&(3_001_000, 3_001_000)));
        assert!(seen.len() > 2);
        assert!(root.join("out/update/Game (v1.4.0).nsp").is_file());
        assert!(root.join("out").join(MARKER).is_file());
        let _ = std::fs::remove_dir_all(&root);
    }
}
