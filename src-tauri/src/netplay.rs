//! Remote play (RetroArch netplay) between AetherPlay users of the same RomM
//! server. Each player runs the game; only controller inputs travel.
//!
//! * The host starts RetroArch as netplay host through a libretro relay
//!   server (no port to open), announced in the libretro lobby with a random
//!   password. AetherPlay finds its room there (by a random nickname) to learn
//!   the relay session.
//! * The invitation is a public note on the game in RomM ("now playing"
//!   already tells who plays what): any user of the server can read it, which
//!   RomM notifications do not allow (only admins notify others). It is
//!   deleted when the game ends.
//! * The guest's AetherPlay lists the notes of games other users are playing,
//!   and joins with RetroArch `--connect` + `--mitm-session`.
//!
//! Both download the ROM from the same RomM, so the content matches.

use crate::romm::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

/// Title of the invitation note.
pub const NOTE_TITLE: &str = "AetherPlay · partie à distance";
/// libretro relay server used by the host (Europe).
const RELAY: &str = "madrid";
const LOBBY: &str = "http://lobby.libretro.com/list/";

/// How the next launch runs.
#[derive(Clone, Debug)]
pub enum Mode {
    /// `to`: usernames invited (empty: every user of the server).
    Host { to: Vec<String> },
    Join(Session),
}

/// What a guest needs to join (the invitation's content).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Session {
    pub ip: String,
    pub port: u16,
    pub session: String,
    pub password: String,
    /// RetroArch and core versions of the host, shown if they differ.
    #[serde(default)]
    pub retroarch: String,
    #[serde(default)]
    pub core: String,
    /// Usernames invited; empty: everyone. (The note stays readable by every
    /// user of the server: this only decides who is offered to join.)
    #[serde(default)]
    pub to: Vec<String>,
    /// How the game is played online (see `Kind`); absent in invitations
    /// of older AetherPlay versions: RetroArch.
    #[serde(default = "retroarch_kind")]
    pub kind: String,
    /// The host's addresses (local network, VPN such as NetBird or
    /// Tailscale), for emulators that connect directly to the host.
    #[serde(default)]
    pub addresses: Vec<String>,
    /// The host's RomM username (shown in the emulator).
    #[serde(default)]
    pub host: String,
}

fn retroarch_kind() -> String {
    "retroarch".into()
}

/// How an emulator plays online, and how much AetherPlay drives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// RetroArch netplay through a libretro relay: automatic.
    RetroArch,
    /// PPSSPP ad hoc (PSP local multiplayer) through the public socom.cc
    /// server: automatic, the game's own multiplayer menu does the rest.
    Ppsspp,
    /// Flycast GGPO netplay, direct connection to the host: automatic.
    Flycast,
    /// Dolphin netplay, direct connection (UPnP on the host): its netplay
    /// window opens prefilled, one click there (host or join).
    Dolphin,
    /// Eden / Eglantine multiplayer room hosted in the emulator: prefilled,
    /// "Create room" / "Direct connect" in its Multiplayer menu.
    YuzuRoom,
    /// Azahar multiplayer room: same as Eden.
    AzaharRoom,
}

impl Kind {
    pub fn id(self) -> &'static str {
        match self {
            Kind::RetroArch => "retroarch",
            Kind::Ppsspp => "ppsspp",
            Kind::Flycast => "flycast",
            Kind::Dolphin => "dolphin",
            Kind::YuzuRoom => "yuzu-room",
            Kind::AzaharRoom => "azahar-room",
        }
    }

    /// Whether everything happens without a click in the emulator.
    pub fn automatic(self) -> bool {
        matches!(self, Kind::RetroArch | Kind::Ppsspp | Kind::Flycast)
    }
}

/// The online mode of an emulator, if it has one AetherPlay can drive.
pub fn kind_for(emu_id: &str, retroarch_core: bool, yuzu_family: bool) -> Option<Kind> {
    if retroarch_core {
        return Some(Kind::RetroArch);
    }
    if yuzu_family {
        return Some(Kind::YuzuRoom);
    }
    match emu_id {
        "ppsspp" => Some(Kind::Ppsspp),
        "flycast" => Some(Kind::Flycast),
        "dolphin" => Some(Kind::Dolphin),
        "azahar" => Some(Kind::AzaharRoom),
        _ => None,
    }
}

/// Default ports of the direct connections.
const DOLPHIN_PORT: u16 = 2626;
const ROOM_PORT: u16 = 24872;
const PPSSPP_SERVER: &str = "socom.cc";

/// This computer's IPv4 addresses (Wi-Fi, Ethernet, VPN).
pub fn local_addresses() -> Vec<String> {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| !i.is_loopback())
        .filter_map(|i| match i.ip() {
            std::net::IpAddr::V4(ip) if !ip.is_link_local() => Some(ip.to_string()),
            _ => None,
        })
        .collect()
}

fn is_vpn(ip: &str) -> bool {
    // 100.64.0.0/10: NetBird, Tailscale, ZeroTier's default range.
    ip.parse::<std::net::Ipv4Addr>().is_ok_and(|a| a.octets()[0] == 100 && (64..128).contains(&a.octets()[1]))
}

/// The host address a guest should use: a VPN address both have, else one on
/// the guest's own local network, else the first one given.
pub fn choose_address(host: &[String], mine: &[String]) -> Option<String> {
    if mine.iter().any(|m| is_vpn(m))
        && let Some(v) = host.iter().find(|h| is_vpn(h))
    {
        return Some(v.clone());
    }
    let prefix = |ip: &str| ip.rsplit_once('.').map(|(p, _)| p.to_string());
    for h in host {
        if mine.iter().any(|m| prefix(m) == prefix(h)) {
            return Some(h.clone());
        }
    }
    host.iter().find(|h| is_vpn(h)).or(host.first()).cloned()
}

/// What AetherPlay prepares for a remote play launch.
#[derive(Default)]
pub struct Plan {
    /// Arguments placed before the emulator's own.
    pub args: Vec<String>,
    /// Arguments replacing the emulator's own (Dolphin opens its window,
    /// without starting the game, for its netplay window).
    pub replace: Option<Vec<String>>,
    /// RetroArch host: its room to find in the libretro lobby.
    pub room: Option<Room>,
    /// Other hosts: the invitation, published as soon as the game starts.
    pub invite: Option<Session>,
    /// What the player still does in the emulator, shown by AetherPlay.
    pub hint: Option<String>,
}

/// Where an emulator keeps the settings AetherPlay prefills.
pub struct Files {
    pub ppsspp_ini: Option<PathBuf>,
    pub qt_config: Option<PathBuf>,
    pub rom_dir: PathBuf,
    pub username: String,
    pub game: String,
}

/// Sets `key = value` lines in `[section]` of an INI file (created if
/// needed). `qt`: Qt settings of the yuzu/Citra family, which also mark a
/// value as chosen (`key\default=false`).
pub fn set_ini(file: &Path, section: &str, values: &[(&str, String)], qt: bool) -> Result<(), String> {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let header = format!("[{section}]");
    let start = match lines.iter().position(|l| l.trim() == header) {
        Some(i) => i,
        None => {
            lines.push(header);
            lines.len() - 1
        }
    };
    for (key, value) in values {
        let end = lines[start + 1..].iter().position(|l| l.starts_with('[')).map_or(lines.len(), |i| start + 1 + i);
        let is_key = |l: &str, k: &str| l.split_once('=').is_some_and(|(a, _)| a.trim() == k);
        let flag = format!("{key}\\default");
        let mut section: Vec<String> =
            lines[start + 1..end].iter().filter(|l| !(is_key(l, key) || qt && is_key(l, &flag))).cloned().collect();
        if qt {
            section.push(format!("{flag}=false"));
            section.push(format!("{key}={value}"));
        } else {
            section.push(format!("{key} = {value}"));
        }
        lines.splice(start + 1..end, section);
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(file, lines.join("\n") + "\n").map_err(|e| e.to_string())
}

/// Prepares a remote play launch with `kind`.
pub fn plan(mode: &Mode, kind: Kind, dir: &Path, files: &Files) -> Result<Plan, String> {
    if kind == Kind::RetroArch {
        let (args, room) = arguments(mode, dir)?;
        return Ok(Plan { args, room, ..Plan::default() });
    }
    let host_session = |to: &[String]| Session {
        ip: String::new(),
        port: match kind {
            Kind::Dolphin => DOLPHIN_PORT,
            Kind::YuzuRoom | Kind::AzaharRoom => ROOM_PORT,
            _ => 0,
        },
        session: random_hex(8),
        password: String::new(),
        retroarch: String::new(),
        core: String::new(),
        to: to.to_vec(),
        kind: kind.id().into(),
        addresses: local_addresses(),
        host: files.username.clone(),
    };
    let (hosting, to) = match mode {
        Mode::Host { to } => (true, to.clone()),
        Mode::Join(_) => (false, Vec::new()),
    };
    let target = match mode {
        Mode::Join(s) => choose_address(&s.addresses, &local_addresses()).unwrap_or_else(|| s.ip.clone()),
        Mode::Host { .. } => String::new(),
    };
    let mut plan = Plan { invite: hosting.then(|| host_session(&to)), ..Plan::default() };
    match kind {
        Kind::RetroArch => unreachable!(),
        Kind::Ppsspp => {
            let ini = files.ppsspp_ini.as_ref().ok_or("configuration de PPSSPP introuvable")?;
            set_ini(
                ini,
                "Network",
                &[
                    ("EnableWlan", "True".into()),
                    ("EnableAdhocServer", "False".into()),
                    ("proAdhocServer", PPSSPP_SERVER.into()),
                    ("AdhocServerRelayMode", "0".into()),
                ],
                false,
            )?;
            plan.hint = Some("Choisissez le multijoueur local (ad hoc) dans le jeu : PPSSPP passe par le serveur socom.cc.".into());
        }
        Kind::Flycast => {
            let mut values = vec!["network:Enable=yes".to_string(), "network:GGPO=yes".into()];
            if hosting {
                values.push("network:ActAsServer=yes".into());
            } else {
                values.push("network:ActAsServer=no".into());
                values.push(format!("network:server={target}"));
            }
            for v in values {
                plan.args.push("-config".into());
                plan.args.push(v);
            }
        }
        Kind::Dolphin => {
            let mut c = vec![
                format!("Dolphin.NetPlay.Nickname={}", files.username),
                "Dolphin.NetPlay.TraversalChoice=direct".into(),
                "Dolphin.General.ISOPaths=1".into(),
                format!("Dolphin.General.ISOPath0={}", files.rom_dir.display()),
            ];
            if hosting {
                c.push(format!("Dolphin.NetPlay.HostPort={DOLPHIN_PORT}"));
                c.push("Dolphin.NetPlay.UseUPNP=True".into());
                plan.hint = Some(format!("Dans Dolphin : Outils > Netplay > Héberger, choisis « {} » puis Héberger.", files.game));
            } else {
                c.push(format!("Dolphin.NetPlay.Address={target}"));
                c.push(format!("Dolphin.NetPlay.ConnectPort={DOLPHIN_PORT}"));
                plan.hint = Some(format!("Dans Dolphin : Outils > Netplay > Rejoindre, puis Connecter (adresse {target} déjà remplie)."));
            }
            plan.replace = Some(c.into_iter().flat_map(|v| ["-C".to_string(), v]).collect());
        }
        Kind::YuzuRoom | Kind::AzaharRoom => {
            let ini = files.qt_config.as_ref().ok_or("configuration de l'émulateur introuvable")?;
            let user = files.username.clone();
            if hosting {
                set_ini(
                    ini,
                    "Multiplayer",
                    &[
                        ("nickname", user.clone()),
                        ("room_nickname", user.clone()),
                        ("room_name", format!("AetherPlay - {}", files.game)),
                        ("room_port", ROOM_PORT.to_string()),
                        ("max_player", "4".into()),
                    ],
                    true,
                )?;
                plan.hint = Some("Dans l'émulateur : Multijoueur > Créer un salon (déjà rempli), puis le mode sans fil local dans le jeu.".into());
            } else {
                set_ini(
                    ini,
                    "Multiplayer",
                    &[("nickname", user), ("ip", target.clone()), ("port", ROOM_PORT.to_string())],
                    true,
                )?;
                plan.hint = Some(format!("Dans l'émulateur : Multijoueur > Connexion directe (adresse {target} déjà remplie), puis le mode sans fil local dans le jeu."));
            }
        }
    }
    Ok(plan)
}

static NEXT: Mutex<Option<Mode>> = Mutex::new(None);

/// The next launch is a remote play one.
pub fn prepare(mode: Mode) {
    *NEXT.lock().expect("netplay") = Some(mode);
}

/// Taken by the launch (once).
pub fn take() -> Option<Mode> {
    NEXT.lock().expect("netplay").take()
}

fn random_hex(len: usize) -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut out = String::new();
    while out.len() < len {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out.truncate(len);
    out
}

/// RetroArch arguments and the extra config file for `mode`. Returns the
/// arguments and, for a host, the nickname to look for in the lobby.
/// A host's room to look for in the lobby: (nickname, password).
pub type Room = (String, String);

pub fn arguments(mode: &Mode, dir: &Path) -> Result<(Vec<String>, Option<Room>), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let cfg = dir.join("netplay.cfg");
    // RetroArch's own log of the remote play (why a connection drops).
    let log = vec!["--verbose".to_string(), "--log-file".into(), path(&dir.join("retroarch-netplay.log"))];
    match mode {
        Mode::Host { .. } => {
            let nick = format!("AetherPlay-{}", random_hex(6));
            let password = random_hex(10);
            let text = format!(
                "netplay_use_mitm_server = \"true\"\nnetplay_mitm_server = \"{RELAY}\"\nnetplay_public_announce = \"true\"\n\
                 netplay_password = \"{password}\"\nnetplay_nat_traversal = \"true\"\n"
            );
            std::fs::write(&cfg, text).map_err(|e| e.to_string())?;
            let mut args = vec!["--appendconfig".into(), path(&cfg), "-H".into(), "--nick".into(), nick.clone()];
            args.extend(log);
            Ok((args, Some((nick, password))))
        }
        Mode::Join(s) => {
            let text = format!("netplay_password = \"{}\"\nnetplay_use_mitm_server = \"false\"\n", s.password);
            std::fs::write(&cfg, text).map_err(|e| e.to_string())?;
            let mut args = vec![
                "--appendconfig".into(),
                path(&cfg),
                "-C".into(),
                s.ip.clone(),
                "--port".into(),
                s.port.to_string(),
                "--mitm-session".into(),
                s.session.clone(),
                "--nick".into(),
                format!("AetherPlay-{}", random_hex(6)),
            ];
            args.extend(log);
            Ok((args, None))
        }
    }
}

/// RetroArch's own config (next to the exe, portable Windows install).
/// A joining RetroArch ignored the password of the appended config and asked
/// for it: it is also written there (only the `netplay_password` line).
pub fn set_main_password(exe: &Path, password: &str) -> Result<(), String> {
    let Some(cfg) = exe.parent().map(|d| d.join("retroarch.cfg")).filter(|c| c.is_file()) else { return Ok(()) };
    let text = std::fs::read_to_string(&cfg).map_err(|e| e.to_string())?;
    std::fs::write(&cfg, with_password(&text, password)).map_err(|e| e.to_string())
}

fn with_password(text: &str, password: &str) -> String {
    let line = format!("netplay_password = \"{password}\"");
    let mut out: Vec<String> = text
        .lines()
        .map(|l| if l.trim_start().starts_with("netplay_password ") || l.trim_start().starts_with("netplay_password=") { line.clone() } else { l.to_string() })
        .collect();
    if !out.contains(&line) {
        out.push(line);
    }
    out.join("\n") + "\n"
}

fn path(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// The host's room in the libretro lobby (announced a few seconds after the
/// game starts): its relay session.
pub async fn find_room(nick: &str, password: &str, cancelled: impl Fn() -> bool) -> Result<Session, String> {
    let http = reqwest::Client::builder().timeout(Duration::from_secs(10)).build().map_err(|e| e.to_string())?;
    for _ in 0..30 {
        if cancelled() {
            return Err("partie terminée".into());
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
        let Ok(res) = http.get(LOBBY).send().await else { continue };
        let Ok(rooms) = res.json::<Vec<Value>>().await else { continue };
        if let Some(s) = room_session(&rooms, nick, password) {
            return Ok(s);
        }
    }
    Err("la partie n'apparaît pas dans le salon RetroArch (relais injoignable ?)".into())
}

fn room_session(rooms: &[Value], nick: &str, password: &str) -> Option<Session> {
    let f = rooms.iter().map(|r| &r["fields"]).find(|f| f["username"] == nick)?;
    let session = f["mitm_session"].as_str().unwrap_or_default().to_string();
    let (ip, port) = if session.is_empty() {
        // No relay (direct connection): the host's public address.
        (f["ip"].as_str()?.to_string(), f["port"].as_u64()? as u16)
    } else {
        (f["mitm_ip"].as_str()?.to_string(), f["mitm_port"].as_u64()? as u16)
    };
    Some(Session {
        ip,
        port,
        session,
        password: password.to_string(),
        retroarch: f["retroarch_version"].as_str().unwrap_or_default().to_string(),
        core: format!("{} {}", f["core_name"].as_str().unwrap_or_default(), f["core_version"].as_str().unwrap_or_default())
            .trim()
            .to_string(),
        to: Vec::new(),
        kind: retroarch_kind(),
        addresses: Vec::new(),
        host: String::new(),
    })
}

/// A remote play another user of the server offers.
#[derive(Serialize, Clone, Debug)]
pub struct Invite {
    pub rom_id: u64,
    pub rom_name: String,
    pub platform: String,
    pub username: String,
    pub session: Session,
}

/// Invitations of the other users currently playing.
pub async fn invites(client: &Client) -> Result<Vec<Invite>, String> {
    let me_info = client.me().await?;
    let me = me_info["id"].as_u64().unwrap_or(0);
    let my_name = me_info["username"].as_str().unwrap_or_default().to_lowercase();
    let mut out = Vec::new();
    for a in client.activity().await? {
        let Some(user) = a["user_id"].as_u64().filter(|u| *u != me) else { continue };
        let Some(rom_id) = a["rom_id"].as_u64() else { continue };
        let Ok(notes) = client.public_notes(rom_id).await else { continue };
        let found = notes
            .iter()
            .filter(|n| n["title"] == NOTE_TITLE && n["user_id"].as_u64() == Some(user))
            .filter_map(|n| serde_json::from_str::<Session>(n["content"].as_str()?).ok())
            .rfind(|s| s.to.is_empty() || s.to.iter().any(|u| u.to_lowercase() == my_name));
        if let Some(session) = found {
            out.push(Invite {
                rom_id,
                rom_name: a["rom_name"].as_str().unwrap_or_default().to_string(),
                platform: a["platform_slug"].as_str().unwrap_or_default().to_string(),
                username: a["username"].as_str().unwrap_or_default().to_string(),
                session,
            });
        }
    }
    Ok(out)
}

/// Publishes the invitation; returns the note id (deleted at the end).
pub async fn publish(client: &Client, rom_id: u64, session: &Session) -> Result<u64, String> {
    // Notes left by an earlier session that ended badly.
    withdraw_all(client, rom_id).await;
    let body = json!({
        "title": NOTE_TITLE,
        "content": serde_json::to_string(session).map_err(|e| e.to_string())?,
        "is_public": true,
        "tags": ["aetherplay"],
    });
    let note = client.create_note(rom_id, &body).await?;
    note["id"].as_u64().ok_or_else(|| "note sans identifiant".into())
}

/// Removes this user's invitation notes on the game.
pub async fn withdraw_all(client: &Client, rom_id: u64) {
    let Ok(me) = client.me().await else { return };
    let me = me["id"].as_u64();
    if let Ok(notes) = client.public_notes(rom_id).await {
        for n in notes.iter().filter(|n| n["title"] == NOTE_TITLE && n["user_id"].as_u64() == me) {
            if let Some(id) = n["id"].as_u64() {
                let _ = client.delete_note(rom_id, id).await;
            }
        }
    }
}

/// Folder for the generated RetroArch config.
pub fn config_dir(data: &Path) -> PathBuf {
    data.join("netplay")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_is_found_by_nickname() {
        let rooms = vec![
            json!({ "fields": { "username": "someone", "ip": "1.2.3.4", "port": 55435, "mitm_session": "" } }),
            json!({ "fields": { "username": "AetherPlay-abc123", "ip": "", "port": 0, "mitm_ip": "5.6.7.8",
                "mitm_port": 55436, "mitm_session": "deadbeef", "retroarch_version": "1.22.2",
                "core_name": "Mupen64Plus-Next", "core_version": "2.6" } }),
        ];
        let s = room_session(&rooms, "AetherPlay-abc123", "pw").unwrap();
        assert_eq!((s.ip.as_str(), s.port, s.session.as_str(), s.password.as_str()), ("5.6.7.8", 55436, "deadbeef", "pw"));
        assert_eq!(s.core, "Mupen64Plus-Next 2.6");
        assert!(room_session(&rooms, "AetherPlay-zzz", "pw").is_none());
        let direct = room_session(&rooms, "someone", "pw").unwrap();
        assert_eq!((direct.ip.as_str(), direct.port), ("1.2.3.4", 55435));
    }

    #[test]
    fn password_line_is_replaced_or_added() {
        let t = with_password("a = \"1\"\nnetplay_password = \"old\"\nnetplay_password_x = \"k\"\n", "new");
        assert_eq!(t, "a = \"1\"\nnetplay_password = \"new\"\nnetplay_password_x = \"k\"\n");
        assert_eq!(with_password("a = \"1\"\n", "p"), "a = \"1\"\nnetplay_password = \"p\"\n");
    }

    #[test]
    fn host_and_join_arguments() {
        let dir = std::env::temp_dir().join(format!("aep-netplay-{}", std::process::id()));
        let (args, room) = arguments(&Mode::Host { to: Vec::new() }, &dir).unwrap();
        let (nick, password) = room.unwrap();
        assert!(args.contains(&"-H".to_string()) && args.contains(&nick));
        let cfg = std::fs::read_to_string(dir.join("netplay.cfg")).unwrap();
        assert!(cfg.contains(&format!("netplay_password = \"{password}\"")) && cfg.contains("netplay_use_mitm_server = \"true\""));
        let s = Session {
            ip: "5.6.7.8".into(),
            port: 55436,
            session: "deadbeef".into(),
            password: "pw".into(),
            retroarch: String::new(),
            core: String::new(),
            to: Vec::new(),
            kind: retroarch_kind(),
            addresses: Vec::new(),
            host: String::new(),
        };
        let (args, room) = arguments(&Mode::Join(s), &dir).unwrap();
        assert!(room.is_none());
        let joined = args.join(" ");
        assert!(joined.contains("-C 5.6.7.8 --port 55436 --mitm-session deadbeef"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn old_invitations_are_retroarch() {
        let s: Session = serde_json::from_str(r#"{"ip":"1.2.3.4","port":1,"session":"x","password":"p"}"#).unwrap();
        assert_eq!(s.kind, "retroarch");
    }

    #[test]
    fn guest_picks_a_reachable_address() {
        let host = vec!["192.168.1.20".to_string(), "100.90.1.2".into()];
        assert_eq!(choose_address(&host, &["100.90.5.5".into()]).as_deref(), Some("100.90.1.2"));
        assert_eq!(choose_address(&host, &["192.168.1.50".into()]).as_deref(), Some("192.168.1.20"));
        assert_eq!(choose_address(&host, &["10.0.0.3".into()]).as_deref(), Some("100.90.1.2"));
    }

    #[test]
    fn plans_per_emulator() {
        let dir = std::env::temp_dir().join(format!("aep-netplan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let files = Files {
            ppsspp_ini: Some(dir.join("ppsspp.ini")),
            qt_config: Some(dir.join("qt-config.ini")),
            rom_dir: dir.join("roms"),
            username: "jo".into(),
            game: "Jeu".into(),
        };
        let host = Mode::Host { to: Vec::new() };
        // PPSSPP: ad hoc server written, invitation ready.
        let p = plan(&host, Kind::Ppsspp, &dir, &files).unwrap();
        assert!(p.invite.is_some_and(|s| s.kind == "ppsspp"));
        let ini = std::fs::read_to_string(dir.join("ppsspp.ini")).unwrap();
        assert!(ini.contains("[Network]") && ini.contains("EnableWlan = True") && ini.contains("proAdhocServer = socom.cc"));
        // Flycast guest connects to the host.
        let mut guest_session = plan(&host, Kind::Flycast, &dir, &files).unwrap().invite.unwrap();
        guest_session.addresses = vec!["100.90.1.2".into()];
        let p = plan(&Mode::Join(guest_session.clone()), Kind::Flycast, &dir, &files).unwrap();
        assert!(p.args.contains(&"network:GGPO=yes".to_string()) && p.args.iter().any(|a| a.starts_with("network:server=")));
        // Dolphin: its window, prefilled.
        let p = plan(&host, Kind::Dolphin, &dir, &files).unwrap();
        let r = p.replace.unwrap();
        assert!(r.contains(&"Dolphin.NetPlay.UseUPNP=True".to_string()) && p.hint.is_some());
        // Eden room: Qt settings marked as chosen.
        plan(&Mode::Join(guest_session), Kind::YuzuRoom, &dir, &files).unwrap();
        let qt = std::fs::read_to_string(dir.join("qt-config.ini")).unwrap();
        assert!(qt.contains("[Multiplayer]") && qt.contains("port\\default=false\nport=24872") && qt.contains("nickname=jo"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
