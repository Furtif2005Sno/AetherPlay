//! What each button of an Xbox-style controller does in a console's game,
//! shown before a game starts and from "Commandes" on the game page.
//!
//! Only layouts known for sure: those AetherPlay writes itself (Dolphin
//! GameCube, the yuzu family, DuckStation, PCSX2: see players.rs and
//! controller.rs) and the documented defaults of the RetroArch cores it uses
//! (docs.libretro.com, through RetroArch's Xbox/SDL autoconfig: A = RetroPad
//! B, B = A, X = Y, Y = X). Anything else: no layout rather than a wrong one.
//!
//! Controls: a b x y lb rb lt rt ls rs l3 r3 dpad back start.

type Layout = &'static [(&'static str, &'static str)];

const SNES: Layout = &[
    ("a", "B"), ("b", "A"), ("x", "Y"), ("y", "X"), ("lb", "L"), ("rb", "R"),
    ("dpad", "Croix"), ("back", "Select"), ("start", "Start"),
];
const NES: Layout = &[
    ("a", "A"), ("x", "B"), ("b", "A turbo"), ("y", "B turbo"),
    ("dpad", "Croix"), ("back", "Select"), ("start", "Start"),
];
const GAMEBOY: Layout = &[("a", "B"), ("b", "A"), ("dpad", "Croix"), ("back", "Select"), ("start", "Start")];
const GBA: Layout = &[
    ("a", "B"), ("b", "A"), ("x", "B turbo"), ("y", "A turbo"), ("lb", "L"), ("rb", "R"),
    ("dpad", "Croix"), ("back", "Select"), ("start", "Start"),
];
const MEGADRIVE: Layout = &[
    ("x", "A"), ("a", "B"), ("b", "C"), ("lb", "X"), ("y", "Y"), ("rb", "Z"),
    ("dpad", "Croix"), ("back", "Mode"), ("start", "Start"),
];
const MASTER_SYSTEM: Layout = &[("a", "1"), ("b", "2"), ("dpad", "Croix"), ("start", "Pause / Start")];
const PC_ENGINE: Layout = &[("a", "II"), ("b", "I"), ("dpad", "Croix"), ("back", "Select"), ("start", "Run")];
const ATARI_2600: Layout = &[("a", "Tir"), ("dpad", "Joystick"), ("back", "Select"), ("start", "Reset")];
const N64: Layout = &[
    ("a", "A"), ("x", "B"), ("lt", "Z"), ("lb", "L"), ("rb", "R"), ("rt", "Maintenu : boutons C sur A B X Y"),
    ("ls", "Stick"), ("rs", "Boutons C"), ("dpad", "Croix"), ("start", "Start"),
];
const SATURN: Layout = &[
    ("a", "A"), ("b", "B"), ("x", "X"), ("y", "Y"), ("lb", "Z"), ("rb", "C"), ("lt", "L"), ("rt", "R"),
    ("dpad", "Croix"), ("start", "Start"),
];
const PLAYSTATION: Layout = &[
    ("a", "Croix"), ("b", "Rond"), ("x", "Carré"), ("y", "Triangle"),
    ("lb", "L1"), ("rb", "R1"), ("lt", "L2"), ("rt", "R2"),
    ("ls", "Stick gauche"), ("rs", "Stick droit"), ("l3", "L3"), ("r3", "R3"),
    ("dpad", "Croix"), ("back", "Select"), ("start", "Start"),
];
const PSX_RETROARCH: Layout = &[
    ("a", "Croix"), ("b", "Rond"), ("x", "Carré"), ("y", "Triangle"),
    ("lb", "L1"), ("rb", "R1"), ("lt", "L2"), ("rt", "R2"),
    ("dpad", "Croix"), ("back", "Select"), ("start", "Start"),
];
const PSP_RETROARCH: Layout = &[
    ("a", "Croix"), ("b", "Rond"), ("x", "Carré"), ("y", "Triangle"), ("lb", "L"), ("rb", "R"),
    ("ls", "Stick"), ("dpad", "Croix"), ("back", "Select"), ("start", "Start"),
];
const DS_RETROARCH: Layout = &[
    ("a", "B"), ("b", "A"), ("x", "Y"), ("y", "X"), ("lb", "L"), ("rb", "R"),
    ("lt", "Micro"), ("rt", "Disposition des écrans"), ("rs", "Curseur tactile"), ("r3", "Toucher"),
    ("l3", "Fermer l'écran"), ("dpad", "Croix"), ("back", "Select"), ("start", "Start"),
];
const DREAMCAST_RETROARCH: Layout = &[
    ("a", "A"), ("b", "B"), ("x", "X"), ("y", "Y"), ("lt", "Gâchette L"), ("rt", "Gâchette R"),
    ("ls", "Stick"), ("dpad", "Croix"), ("start", "Start"),
];
/// Dolphin, GameCube ports written by AetherPlay (players::GC_BINDINGS).
const GAMECUBE: Layout = &[
    ("a", "A"), ("x", "B"), ("b", "X"), ("y", "Y"), ("rb", "Z"), ("lt", "L"), ("rt", "R"),
    ("ls", "Stick"), ("rs", "Stick C"), ("dpad", "Croix"), ("start", "Start / Pause"),
];
/// Yuzu family (Eden, Eglantine): buttons by position (controller::BUTTONS).
const SWITCH: Layout = &[
    ("a", "B"), ("b", "A"), ("x", "Y"), ("y", "X"), ("lb", "L"), ("rb", "R"), ("lt", "ZL"), ("rt", "ZR"),
    ("ls", "Stick gauche"), ("rs", "Stick droit"), ("l3", "Clic gauche"), ("r3", "Clic droit"),
    ("dpad", "Croix"), ("back", "−"), ("start", "+"),
];
/// Dolphin, Wii Remote + Nunchuk written by AetherPlay (players::wiimotes,
/// option "Wiimote automatique").
const WII: Layout = &[
    ("a", "A"), ("rt", "B"), ("b", "B"), ("x", "1"), ("y", "2"), ("rb", "Secouer"),
    ("lb", "C (Nunchuk)"), ("lt", "Z (Nunchuk)"), ("ls", "Stick Nunchuk"), ("rs", "Pointeur"),
    ("dpad", "Croix"), ("back", "−"), ("start", "+"),
];
const XBOX: Layout = &[
    ("a", "A"), ("b", "B"), ("x", "X"), ("y", "Y"), ("lb", "LB / Blanc"), ("rb", "RB / Noir"), ("lt", "LT"), ("rt", "RT"),
    ("ls", "Stick gauche"), ("rs", "Stick droit"), ("dpad", "Croix"), ("back", "Back"), ("start", "Start"),
];

/// Layout of `platform` played with emulator `emu_id` (libretro `core` for
/// RetroArch), or None when not known for sure.
pub fn layout(emu_id: &str, core: Option<&str>, platform: &str, wii_auto: bool) -> Option<Layout> {
    if emu_id == "retroarch" {
        return Some(match (core?, platform) {
            ("mesen", _) => NES,
            ("snes9x", _) => SNES,
            ("gambatte", _) => GAMEBOY,
            ("mgba", _) => GBA,
            ("genesis_plus_gx", "sms" | "gamegear") => MASTER_SYSTEM,
            ("genesis_plus_gx", _) => MEGADRIVE,
            ("mednafen_pce_fast", _) => PC_ENGINE,
            ("stella", _) => ATARI_2600,
            ("mupen64plus_next", _) => N64,
            ("mednafen_saturn", _) => SATURN,
            ("swanstation", _) => PSX_RETROARCH,
            ("ppsspp", _) => PSP_RETROARCH,
            ("melondsds", _) => DS_RETROARCH,
            ("flycast", _) => DREAMCAST_RETROARCH,
            _ => return None,
        });
    }
    Some(match (emu_id, platform) {
        ("dolphin", "ngc") => GAMECUBE,
        ("dolphin", "wii") if wii_auto => WII,
        ("eden" | "eglantine", _) => SWITCH,
        ("duckstation" | "pcsx2", _) => PLAYSTATION,
        ("xemu" | "xenia", _) => XBOX,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTROLS: [&str; 15] = ["a", "b", "x", "y", "lb", "rb", "lt", "rt", "ls", "rs", "l3", "r3", "dpad", "back", "start"];

    #[test]
    fn every_layout_uses_known_controls_once() {
        let cases = [
            ("retroarch", Some("mesen"), "nes"), ("retroarch", Some("snes9x"), "snes"), ("retroarch", Some("gambatte"), "gb"),
            ("retroarch", Some("mgba"), "gba"), ("retroarch", Some("genesis_plus_gx"), "sms"),
            ("retroarch", Some("genesis_plus_gx"), "genesis-slash-megadrive"), ("retroarch", Some("mednafen_pce_fast"), "x"),
            ("retroarch", Some("stella"), "x"), ("retroarch", Some("mupen64plus_next"), "n64"),
            ("retroarch", Some("mednafen_saturn"), "x"), ("retroarch", Some("swanstation"), "psx"),
            ("retroarch", Some("ppsspp"), "psp"), ("retroarch", Some("melondsds"), "nds"), ("retroarch", Some("flycast"), "dc"),
            ("dolphin", None, "ngc"), ("dolphin", None, "wii"), ("eden", None, "switch"), ("pcsx2", None, "ps2"), ("xemu", None, "xbox"),
        ];
        for (emu, core, plat) in cases {
            let l = layout(emu, core, plat, true).unwrap_or_else(|| panic!("{emu} {plat}"));
            let mut seen = std::collections::HashSet::new();
            for (c, label) in l {
                assert!(CONTROLS.contains(c), "{emu} {plat}: {c}");
                assert!(seen.insert(*c), "{emu} {plat}: {c} twice");
                assert!(!label.is_empty());
            }
        }
    }

    #[test]
    fn unknown_layouts_stay_hidden() {
        assert!(layout("dolphin", None, "wii", false).is_none());
        assert!(layout("retroarch", Some("fbneo"), "arcade", true).is_none());
        assert!(layout("cemu", None, "wiiu", true).is_none());
    }
}
