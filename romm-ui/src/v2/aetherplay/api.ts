// AetherPlay: calls into the desktop app (Tauri) from RomM's interface. Only
// meaningful inside AetherPlay; `isAetherPlay()` gates every entry point.

interface TauriGlobal {
  core: { invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> };
  event: {
    listen<T>(event: string, handler: (e: { payload: T }) => void): Promise<() => void>;
  };
}

function tauri(): TauriGlobal {
  return (window as unknown as { __TAURI__: TauriGlobal }).__TAURI__;
}

/** RetroArch netplay session of a remote play (see netplay.rs). */
export interface NetplaySession {
  ip: string;
  port: number;
  session: string;
  password: string;
  retroarch: string;
  core: string;
  /** retroarch, ppsspp, flycast, dolphin, yuzu-room, azahar-room. */
  kind?: string;
  addresses?: string[];
  host?: string;
}

/** How this console's emulator plays remotely. */
export interface NetplaySupport {
  kind: string;
  /** Everything happens without a click in the emulator. */
  automatic: boolean;
  emulator: string;
}

export interface NetplayInvite {
  rom_id: number;
  rom_name: string;
  platform: string;
  username: string;
  session: NetplaySession;
}

export const isAetherPlay = () =>
  typeof (window as unknown as { __TAURI__?: unknown }).__TAURI__ === "object";

export interface AppSettings {
  server_url: string;
  username: string;
  emulator_paths: Record<string, string>;
  platform_emulators: Record<string, string>;
  save_dirs: Record<string, string>;
  fullscreen: boolean;
  quit_combo: boolean;
  web_pad: boolean;
  app_fullscreen: boolean;
  emu_europe_fr: boolean;
  prefer_flatpak: boolean;
}

/** A game's own emulator settings (null / empty = the console's). */
export interface GameSettings {
  emulator: string | null;
  fullscreen: boolean | null;
  args: string;
}

export interface Emulator {
  id: string;
  name: string;
  platforms: string[];
  experimental: boolean;
  /** Present for yuzu-family emulators (Eden, Eglantine): save import works there. */
  config_ini?: Record<string, string>;
}

export interface ImportReport {
  title_id: string;
  destinations: string[];
  files: number;
}

export interface CacheEntry {
  platform: string;
  name: string;
  path: string;
  bytes: number;
}

const invoke = <T>(cmd: string, args?: Record<string, unknown>) => tauri().core.invoke<T>(cmd, args);

/** Android controller link (pairing code, connected phones = players). */
export interface PhoneStatus {
  pin: string;
  port: number;
  phones: { id: number; name: string; player: number }[];
  /** Wi-Fi input can reach the games (virtual controller available). */
  virtual: boolean;
  os: "windows" | "macos" | "linux";
  /** This computer's IPv4 addresses, to type on the phone if needed. */
  addresses: string[];
  /** Controllers AetherPlay reads itself (gilrs). */
  pads: string[];
  /** Player numbers of the Android controllers linked by Bluetooth only. */
  bluetooth: number[];
  /** Phones connected by Bluetooth to this computer (Windows). */
  bluetooth_phones: string[];
  /** Player numbers chosen for Bluetooth phones, by name. */
  overrides: Record<string, number>;
}

export interface PadPower {
  name: string;
  level: number | null;
  charging: boolean;
  wired: boolean;
}

export interface DisplayInfo {
  chosen: number;
  auto: number;
  lite: boolean;
  handheld: boolean;
  /** Chosen window resolution in pixels, null = free. */
  window: [number, number] | null;
  /** Resolution of the screen the window is on. */
  monitor: [number, number] | null;
}

export const app = {
  settings: () => invoke<AppSettings>("get_settings"),
  gameSettings: (romId: number, platform: string) =>
    invoke<{ settings: GameSettings; emulators: [string, string][]; console_emulator: string | null }>(
      "game_settings",
      { romId, platform },
    ),
  setGameSettings: (romId: number, settings: GameSettings) => invoke<void>("set_game_settings", { romId, settings }),
  openEmulator: (platform: string, emulator: string | null) => invoke<string>("open_emulator", { platform, emulator }),
  displayInfo: () => invoke<DisplayInfo>("display_info"),
  setUiScale: (scale: number) => invoke<void>("set_ui_scale", { scale }),
  setWindowSize: (size: [number, number] | null) => invoke<void>("set_window_size", { size }),
  setLiteEffects: (lite: boolean | null) => invoke<void>("set_lite_effects", { lite }),
  toggleFullscreen: () => invoke<boolean>("toggle_app_fullscreen"),
  fullscreenState: () => invoke<boolean>("app_fullscreen_state"),
  padsPower: () => invoke<PadPower[]>("pads_power"),
  systemBattery: () => invoke<{ level: number; charging: boolean } | null>("system_battery"),
  catalog: () => invoke<Emulator[]>("catalog"),
  installable: () => invoke<string[]>("installable"),
  install: (id: string) => invoke<string>("install_emulator", { id }),
  setEmulatorPath: (id: string, path: string | null) => invoke<void>("set_emulator_path", { id, path }),
  setPlatformEmulator: (platform: string, id: string | null) =>
    invoke<void>("set_platform_emulator", { platform, id }),
  setSaveDir: (id: string, path: string | null) => invoke<void>("set_save_dir", { id, path }),
  saveDirs: () => invoke<Record<string, string[]>>("save_dirs"),
  setOption: (name: "fullscreen" | "quit_combo" | "web_pad" | "app_fullscreen" | "emu_europe_fr" | "prefer_flatpak", value: boolean) => invoke<void>("set_option", { name, value }),
  pickPath: (directory: boolean, title: string) => invoke<string | null>("pick_path", { directory, title }),
  cacheList: () => invoke<CacheEntry[]>("cache_list"),
  cacheDelete: (path: string) => invoke<void>("cache_delete", { path }),
  cacheClear: () => invoke<void>("cache_clear"),
  openAppSettings: () => invoke<void>("open_settings"),
  importSave: (id: string, path: string) => invoke<ImportReport>("import_save", { id, path }),
  openLog: () => invoke<void>("open_log"),
  phoneStatus: () => invoke<PhoneStatus>("phone_status"),
  phoneForget: () => invoke<void>("phone_forget"),
  phoneSetPlayer: (id: number, player: number) => invoke<void>("phone_set_player", { id, player }),
  phoneSetBtPlayer: (name: string, player: number | null) => invoke<void>("phone_set_bt_player", { name, player }),
  installVigem: () => invoke<void>("install_vigem"),
  phoneServerCode: () => invoke<{ server: string; code: string; expires_in: number }>("phone_server_code"),
  imageCacheSize: () => invoke<number>("image_cache_size"),
  detectControllers: () => invoke<{ name: string; phone: boolean; idle: boolean }[]>("detect_controllers"),
  setPadOrder: (order: string[]) => invoke<void>("set_pad_order", { order }),
  netplayHost: (romId: number, to: string[]) => invoke<unknown>("netplay_host", { romId, to }),
  netplayUsers: () => invoke<string[]>("netplay_users"),
  netplayJoin: (romId: number, session: NetplaySession) => invoke<unknown>("netplay_join", { romId, session }),
  netplayInvites: () => invoke<NetplayInvite[]>("netplay_invites"),
  netplaySupport: (platform: string) => invoke<NetplaySupport | null>("netplay_support", { platform }),
  onNetplay: (handler: (s: { romId: number; status: string; message?: string }) => void) =>
    tauri().event.listen<{ romId: number; status: string; message?: string }>("netplay", (e) => handler(e.payload)),
  switchKeysStatus: () => invoke<{ id: string; name: string; keys: boolean; dir: string }[]>("switch_keys_status"),
  importSwitchKeys: (path: string) => invoke<number>("import_switch_keys", { path }),
  imageCacheClear: () => invoke<void>("image_cache_clear"),
  onInstallProgress: (handler: (p: { id: string; done: number; total: number }) => void) =>
    tauri().event.listen<{ id: string; done: number; total: number }>("install-progress", (e) => handler(e.payload)),
};

export const formatSize = (b: number) =>
  b >= 1 << 30 ? `${(b / (1 << 30)).toFixed(1)} Go` : `${Math.max(1, Math.round(b / (1 << 20)))} Mo`;
