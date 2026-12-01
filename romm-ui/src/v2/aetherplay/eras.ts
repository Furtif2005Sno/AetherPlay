// AetherPlay: console era of a platform, for the retro launch progress bars.
import type { LaunchState } from "@/types/rommNative";

export type Era = "8bit" | "16bit" | "32bit" | "2000s" | "modern";

const ERAS: Record<Exclude<Era, "modern">, string[]> = {
  "8bit": [
    "nes", "famicom", "fds", "gb", "gbc", "sms", "gamegear", "gg", "atari2600", "atari5200", "atari7800",
    "colecovision", "intellivision", "msx", "msx2", "c64", "zxs", "amstrad-cpc", "vectrex", "sg1000", "lynx",
    "ngp", "ngpc", "wonderswan", "wonderswan-color", "pokemon-mini", "virtualboy",
  ],
  "16bit": [
    "snes", "sfam", "genesis", "genesis-slash-megadrive", "megadrive", "segacd", "sega32", "32x", "gba",
    "neogeoaes", "neogeomvs", "neo-geo", "neogeo", "tg16", "turbografx16--1", "pce", "pc-engine", "pcfx",
    "amiga", "cps1", "cps2", "arcade", "mame", "fbneo", "x68000",
  ],
  "32bit": ["psx", "ps", "ps1", "n64", "64dd", "saturn", "3do", "jaguar", "pc-fx", "cdi", "philips-cd-i", "dos"],
  "2000s": [
    "ps2", "ngc", "gamecube", "gc", "wii", "xbox", "dc", "dreamcast", "nds", "nintendo-ds", "psp", "ps3",
    "xbox360", "3ds", "n3ds", "nintendo-dsi", "gizmondo", "n-gage",
  ],
};

export function eraFor(platform: string | null | undefined): Era {
  const slug = (platform ?? "").toLowerCase();
  for (const [era, slugs] of Object.entries(ERAS)) {
    if (slugs.includes(slug)) return era as Era;
  }
  return "modern";
}

/** The four steps of a launch, in AetherPlay's order. */
export const LAUNCH_STEPS = ["ROM", "Sauvegarde", "Core", "Lancement"];

/** Index of the current step (0..3) for a launch state. */
export function stepOf(state: LaunchState | null): number {
  if (!state || state.status !== "downloading") return state ? 3 : 0;
  switch (state.stage) {
    case "save":
    case "state":
      return 1;
    case "core":
    case "firmware":
    case "emulator":
      return 2;
    default:
      return 0;
  }
}

export function stepLabel(state: LaunchState | null): string {
  if (!state) return "Préparation…";
  if (state.status === "running") return "Bon jeu !";
  switch (state.stage) {
    case "save":
      return "Récupération de la sauvegarde";
    case "state":
      return "Récupération des sauvegardes d'état";
    case "core":
      return state.core ? `Installation du core ${state.core}` : "Vérification du core";
    case "firmware":
      return state.firmware ? `Firmware : ${state.firmware}` : "Récupération du firmware";
    case "emulator":
      return "Préparation de l'émulateur";
    case "extract":
      return state.file ? "Décompression d'une mise à jour / DLC" : "Décompression de l'archive";
    default:
      if (state.file && state.fileCount) {
        return `Mise à jour / DLC ${state.fileIndex ?? 1}/${state.fileCount}`;
      }
      return state.progress != null ? "Téléchargement de la ROM" : "Préparation…";
  }
}

const RETRO_KEY = "aep-retro-bars";
/** "Barres de chargement rétro" (Settings > AetherPlay > Affichage), on by default. */
export function retroBars(): boolean {
  return localStorage.getItem(RETRO_KEY) !== "0";
}
export function setRetroBars(on: boolean): void {
  localStorage.setItem(RETRO_KEY, on ? "1" : "0");
  window.dispatchEvent(new Event("aep-retro-bars"));
}
