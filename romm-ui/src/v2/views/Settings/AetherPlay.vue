<script setup lang="ts">
import { retroBars, setRetroBars } from "@/v2/aetherplay/eras";
// AetherPlay: the desktop app's own settings (emulators, launch options,
// controller, local storage), built from RomM's settings components.
import { RBtn, RSelect } from "@v2/lib";
import QRCode from "qrcode";
import { useEventListener } from "@vueuse/core";
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import {
  app,
  formatSize,
  type AppSettings,
  type CacheEntry,
  type Emulator,
  type DisplayInfo,
  type PhoneStatus,
} from "@/v2/aetherplay/api";
import SettingsSection from "@/v2/components/Settings/SettingsSection.vue";
import SettingsToggleRow from "@/v2/components/Settings/SettingsToggleRow.vue";

const settings = ref<AppSettings | null>(null);
const catalog = ref<Emulator[]>([]);
const installable = ref<string[]>([]);
const saveDirs = ref<Record<string, string[]>>({});
const cache = ref<CacheEntry[]>([]);
const imageCache = ref(0);
/** Switch emulators set up here and whether they have decryption keys. */
const switchKeys = ref<{ id: string; name: string; keys: boolean; dir: string }[]>([]);
/** Emulator id -> download percentage while installing, or an error message. */
const installs = ref<Record<string, number | string>>({});
const error = ref("");
let unlisten: (() => void) | undefined;
const phone = ref<PhoneStatus | null>(null);

// Interface size and lighter effects (display.rs).
const display = ref<DisplayInfo | null>(null);
const retro = ref(retroBars());
/** An emulator's path as shown: Flatpaks by their Flathub id. */
function pathLabel(path: string | undefined): string {
  if (!path) return "Non installé";
  return path.startsWith("flatpak:") ? `Flatpak (${path.slice(8)})` : path;
}
const scaleItems = [
  { title: "Auto", value: 0 },
  ...[0.75, 1, 1.25, 1.5, 1.75, 2, 2.5, 3, 3.5, 4].map((v) => ({ title: `${Math.round(v * 100)} %`, value: v })),
];
// Window resolutions offered: common ones that fit the screen.
const RESOLUTIONS: [number, number][] = [
  [1280, 720], [1280, 800], [1366, 768], [1600, 900], [1920, 1080], [1920, 1200], [2560, 1440], [2560, 1600], [3840, 2160],
];
const resolutionItems = computed(() => {
  const m = display.value?.monitor;
  const fits = RESOLUTIONS.filter(([w, h]) => !m || (w <= m[0] && h <= m[1]));
  return [
    { title: "Libre (taille de la fenêtre)", value: "" },
    ...fits.map(([w, h]) => ({ title: `${w} × ${h}${m && w === m[0] && h === m[1] ? " (écran)" : ""}`, value: `${w}x${h}` })),
  ];
});
async function setResolution(v: string) {
  const [w, h] = v.split("x").map(Number);
  await run(() => app.setWindowSize(w && h ? [w, h] : null));
  await loadDisplay();
}
async function loadDisplay() {
  try {
    display.value = await app.displayInfo();
  } catch {
    display.value = null;
  }
}
async function setScale(v: number) {
  await run(() => app.setUiScale(v));
  await loadDisplay();
}
async function setLite(v: boolean) {
  await run(() => app.setLiteEffects(v));
  document.documentElement.classList.toggle("aep-lite", v);
  await loadDisplay();
}
let phoneTimer: ReturnType<typeof setInterval> | undefined;

// Web controller: address of this computer (private networks first) with the
// pairing code, as a QR code.
const webIndex = ref(0);
const webUrls = computed(() => {
  if (!phone.value) return [];
  const priv = (a: string) => (/^(192\.168|10\.|172\.(1[6-9]|2\d|3[01]))/.test(a) ? 0 : 1);
  return [...phone.value.addresses]
    .sort((a, b) => priv(a) - priv(b))
    .map((a) => `http://${a}:${phone.value!.port}/?pin=${phone.value!.pin}`);
});
const webUrl = computed(() => webUrls.value[Math.min(webIndex.value, webUrls.value.length - 1)] ?? "");
const webQr = ref("");
watch(webUrl, async (u) => {
  webQr.value = u ? await QRCode.toDataURL(u, { margin: 1, width: 220, color: { dark: "#000000", light: "#ffffff" } }) : "";
});
/** A controller seen on this computer; `phone`: the Android app over Bluetooth. */
interface DetectedPad {
  name: string;
  phone: boolean;
}
const detected = ref<DetectedPad[]>([]);
/** Controllers as emulators see them, in player order (J1 first). */
const order = ref<{ name: string; phone: boolean; idle: boolean }[]>([]);
const orderState = ref<"idle" | "loading" | "error">("idle");
async function loadOrder() {
  orderState.value = "loading";
  try {
    order.value = await app.detectControllers();
    orderState.value = "idle";
  } catch (e) {
    error.value = String(e);
    orderState.value = "error";
  }
}
async function movePad(i: number, by: number) {
  const list = [...order.value];
  const j = i + by;
  if (j < 0 || j >= list.length) return;
  const [moved] = list.splice(i, 1);
  if (moved) list.splice(j, 0, moved);
  order.value = list;
  await run(() => app.setPadOrder(list.map((p) => p.name)));
}
async function resetOrder() {
  await run(() => app.setPadOrder([]));
  await loadOrder();
}

const refreshPhone = async () => {
  phone.value = await app.phoneStatus();
  // The webview's own list (Windows: every controller, after a button press),
  // plus what AetherPlay reads itself. The Android app's Bluetooth controller
  // has its own report layout: 17 buttons, 4 axes.
  const native = (
    (window as unknown as { __aetherplayNativeGamepads?: () => Gamepad[] }).__aetherplayNativeGamepads?.() ?? []
  ).map((p) => ({ name: p.id.replace(/\s*\(.*\)\s*$/, "") || p.id, phone: p.buttons.length === 17 && p.axes.length === 4 }));
  const seen = new Set(native.map((p) => p.name));
  detected.value = [...native, ...phone.value.pads.filter((n) => !seen.has(n)).map((name) => ({ name, phone: false }))];
};
const playerItems = [1, 2, 3, 4].map((n) => ({ title: `Joueur ${n}`, value: n }));
async function setPlayer(id: number, player: number) {
  await app.phoneSetPlayer(id, player);
  await refreshPhone();
}
async function setBtPlayer(name: string, player: number) {
  await app.phoneSetBtPlayer(name, player || null);
  await refreshPhone();
}

const serverCode = ref<{ server: string; code: string; expires_in: number } | null>(null);
async function linkPhoneToServer() {
  error.value = "";
  try {
    serverCode.value = await app.phoneServerCode();
  } catch (e) {
    error.value = String(e);
  }
}

const installingVigem = ref(false);
async function installVigem() {
  installingVigem.value = true;
  error.value = "";
  try {
    await app.installVigem();
    notice.value = "Pilote installé : la manette Android pilote maintenant les jeux en Wi-Fi.";
  } catch (e) {
    error.value = String(e);
  }
  installingVigem.value = false;
  await refreshPhone();
}

async function forgetPhones() {
  if (confirm("Oublier tous les téléphones associés ? Ils devront retaper le code.")) {
    await run(() => app.phoneForget());
  }
}

const isMac = navigator.userAgent.includes("Mac");

/** What each controller button does in AetherPlay (RomM's pad navigation). */
const legend = [
  ["Croix / stick gauche", "se déplacer"],
  ["A", "valider"],
  ["B", "retour"],
  ["X", "options du jeu"],
  ["Y", "rechercher"],
  ["LB / RB", "section précédente / suivante"],
  ["LT / RT", "page précédente / suivante"],
  ["Start", "menu"],
  ["Stick droit", "faire défiler"],
  ["Select + Start (1,5 s)", "quitter le jeu"],
];
const cacheTotal = computed(() => cache.value.reduce((s, e) => s + e.bytes, 0));

/** Consoles more than one emulator can run, with their candidates. */
const shared = computed(() => {
  const by: Record<string, Emulator[]> = {};
  for (const e of catalog.value) for (const p of e.platforms) (by[p] ??= []).push(e);
  return Object.entries(by)
    .filter(([, emus]) => emus.length > 1)
    .sort(([a], [b]) => a.localeCompare(b));
});

async function refresh() {
  switchKeys.value = await app.switchKeysStatus().catch(() => []);
  const before = emulatorsKey(settings.value);
  [settings.value, saveDirs.value, cache.value, imageCache.value] = await Promise.all([
    app.settings(),
    app.saveDirs(),
    app.cacheList(),
    app.imageCacheSize(),
  ]);
  // Installed or chosen emulators changed: play badges and buttons re-ask.
  if (before !== null && before !== emulatorsKey(settings.value)) {
    window.dispatchEvent(new Event("aep-emulators-changed"));
  }
}
function emulatorsKey(s: AppSettings | null): string | null {
  return s ? JSON.stringify([s.emulator_paths, s.platform_emulators]) : null;
}
// The top bar button and F11 change it too.
useEventListener(window, "aep-fullscreen", (e: Event) => {
  if (settings.value) settings.value.app_fullscreen = !!(e as CustomEvent<boolean>).detail;
});

async function run(action: () => Promise<unknown>) {
  error.value = "";
  try {
    await action();
  } catch (e) {
    error.value = String(e);
  }
  await refresh();
}

async function install(emu: Emulator) {
  installs.value[emu.id] = 0;
  try {
    await app.install(emu.id);
    delete installs.value[emu.id];
  } catch (e) {
    installs.value[emu.id] = String(e);
  }
  await refresh();
}

async function pickExe(emu: Emulator) {
  const path = await app.pickPath(false, `Exécutable de ${emu.name}`);
  if (path) await run(() => app.setEmulatorPath(emu.id, path));
}

async function pickSaves(emu: Emulator) {
  const path = await app.pickPath(true, `Dossier de sauvegardes de ${emu.name}`);
  if (path) await run(() => app.setSaveDir(emu.id, path));
}

const notice = ref("");

const canImport = (emu: Emulator) => Object.keys(emu.config_ini ?? {}).length > 0;

async function importSave(emu: Emulator) {
  const path = await app.pickPath(false, `Sauvegarde à importer dans ${emu.name} (fichier .zip)`);
  if (!path) return;
  error.value = "";
  notice.value = "";
  try {
    const report = await app.importSave(emu.id, path);
    notice.value =
      `Sauvegarde importée (${report.files} fichiers, jeu ${report.title_id}). ` +
      "L'ancienne a été mise de côté. Lance le jeu depuis AetherPlay : à la fermeture, elle sera envoyée sur RomM.";
  } catch (e) {
    error.value = String(e);
  }
}

async function importKeys() {
  const path = await app.pickPath(false, "Fichier prod.keys de ta Switch");
  if (!path) return;
  error.value = "";
  notice.value = "";
  try {
    const count = await app.importSwitchKeys(path);
    notice.value = `Clés installées dans ${count} émulateur(s) Switch (title.keys aussi, s'il était à côté).`;
  } catch (e) {
    error.value = String(e);
  }
  await refresh();
}

async function openLog() {
  error.value = "";
  try {
    await app.openLog();
  } catch (e) {
    error.value = String(e);
  }
}

function clearCache() {
  if (confirm("Supprimer toutes les ROMs téléchargées ? Elles seront retéléchargées au prochain lancement.")) {
    run(() => app.cacheClear());
  }
}

const preferredItems = (emus: Emulator[]) => [
  { title: "Automatique", value: "" },
  ...emus.map((e) => ({
    title: settings.value?.emulator_paths[e.id] ? e.name : `${e.name} (non installé)`,
    value: e.id,
  })),
];

onMounted(async () => {
  [catalog.value, installable.value] = await Promise.all([app.catalog(), app.installable()]);
  await refreshPhone();
  phoneTimer = setInterval(refreshPhone, 2000);
  void loadDisplay();
  await refresh();
  unlisten = await app.onInstallProgress(({ id, done, total }) => {
    if (typeof installs.value[id] === "number" || installs.value[id] === undefined) {
      installs.value[id] = total ? Math.round((done / total) * 100) : 0;
    }
  });
});
onUnmounted(() => {
  unlisten?.();
  clearInterval(phoneTimer);
});
</script>

<template>
  <div v-if="settings" class="r-v2-section-stack">
    <p v-if="error" class="aep-error">{{ error }}</p>
    <p v-if="notice" class="aep-notice">{{ notice }}</p>

    <SettingsSection title="Lancement des jeux" icon="mdi-rocket-launch-outline">
      <div class="aep-toggles">
        <SettingsToggleRow
          :model-value="settings.fullscreen"
          title="Plein écran"
          description="Démarre les émulateurs en plein écran."
          @update:model-value="(v: boolean) => run(() => app.setOption('fullscreen', v))"
        />
        <SettingsToggleRow
          :model-value="settings.emu_europe_fr"
          title="Région Europe, en français"
          description="Eden et Eglantine démarrent en région Europe et en français, tant que tu n'as pas choisi autre chose dans l'émulateur."
          @update:model-value="(v: boolean) => run(() => app.setOption('emu_europe_fr', v))"
        />
        <SettingsToggleRow
          v-if="phone?.os === 'linux'"
          :model-value="settings.prefer_flatpak"
          title="Installer en Flatpak"
          description="Sous Linux, « Installer » prend la version Flatpak de Flathub quand elle existe (sinon l'AppImage). Dolphin passe toujours par Flathub. Les émulateurs déjà installés en Flatpak sont détectés tout seuls."
          @update:model-value="(v: boolean) => run(() => app.setOption('prefer_flatpak', v))"
        />
      </div>
      <p class="aep-muted">Chaque jeu peut avoir ses propres réglages : bouton « Émulateur pour ce jeu » sur sa page.</p>
    </SettingsSection>

    <SettingsSection title="Affichage" icon="mdi-monitor">
      <div class="aep-toggles">
        <SettingsToggleRow
          :model-value="settings.app_fullscreen"
          title="AetherPlay en plein écran"
          description="Interface immersive façon console, sur tout l'écran. Bascule aussi avec F11 ou le bouton en haut à droite ; le choix est gardé au prochain démarrage."
          @update:model-value="(v: boolean) => run(() => app.setOption('app_fullscreen', v))"
        />
      </div>
      <div v-if="display" class="aep-row">
        <div class="aep-row__info">
          <div class="aep-row__title">Taille de l'interface</div>
          <div class="aep-muted">
            Auto : {{ Math.round(display.auto * 100) }} % sur cet appareil{{
              display.handheld ? " (console portable détectée)" : ""
            }}.
          </div>
        </div>
        <RSelect
          class="aep-scale"
          :model-value="display.chosen"
          :items="scaleItems"
          density="compact"
          hide-details
          @update:model-value="(v: unknown) => setScale(v as number)"
        />
      </div>
      <div v-if="display" class="aep-row">
        <div class="aep-row__info">
          <div class="aep-row__title">Résolution de la fenêtre</div>
          <div class="aep-muted">
            En mode fenêtré{{ display.monitor ? ` (écran : ${display.monitor[0]} × ${display.monitor[1]})` : "" }}. En plein
            écran, l'écran garde sa propre résolution.
          </div>
        </div>
        <RSelect
          class="aep-scale"
          :model-value="display.window ? `${display.window[0]}x${display.window[1]}` : ''"
          :items="resolutionItems"
          density="compact"
          hide-details
          @update:model-value="(v: unknown) => setResolution(v as string)"
        />
      </div>
      <div v-if="display" class="aep-toggles">
        <SettingsToggleRow
          :model-value="display.lite"
          title="Effets visuels allégés"
          description="Sans flous ni fond animé : l'interface reste fluide sur les machines modestes. Activé par défaut sous Linux (SteamOS, consoles portables)."
          @update:model-value="(v: boolean) => setLite(v)"
        />
      </div>
      <div class="aep-toggles">
        <SettingsToggleRow
          :model-value="retro"
          title="Barres de chargement rétro"
          description="Pendant la préparation d'un jeu, une barre au style de l'époque de sa console (Game Boy, SNES, XP, Windows 7…). Désactivé : bouton Jouer avec sa progression, comme avant."
          @update:model-value="(v: boolean) => { retro = v; setRetroBars(v); }"
        />
      </div>
    </SettingsSection>

    <SettingsSection title="Manette" icon="mdi-controller">
      <div class="aep-toggles">
        <SettingsToggleRow
          :model-value="settings.quit_combo"
          title="Quitter le jeu avec Select + Start"
          description="Maintenir Select + Start 1,5 seconde ferme l'émulateur et revient à AetherPlay. L'interface se pilote entièrement à la manette."
          @update:model-value="(v: boolean) => run(() => app.setOption('quit_combo', v))"
        />
        <div class="aep-legend">
          <span v-for="[button, action] in legend" :key="button" class="aep-legend__item">
            <kbd>{{ button }}</kbd> {{ action }}
          </span>
        </div>
      </div>
    </SettingsSection>

    <SettingsSection v-if="phone" title="Manette Android · RetroTogether" icon="mdi-cellphone-link">
      <template #header-actions>
        <RBtn size="small" variant="text" @click="forgetPhones">Oublier les téléphones</RBtn>
      </template>
      <div class="aep-row">
        <div class="aep-row__info">
          <div class="aep-row__title">Code d'association : <span class="aep-pin">{{ phone.pin }}</span></div>
          <div class="aep-muted">
            Dans l'app AetherPlay sur Android (même Wi-Fi), choisis cet ordinateur puis tape ce code, une seule fois.
            Chaque téléphone connecté est un joueur : plusieurs téléphones = partie à plusieurs.
          </div>
          <div class="aep-muted">
            Adresse de cet ordinateur : <span class="aep-pin">{{ phone.addresses.join(" · ") || "aucune" }}</span>.
            Réseau d'école ou public (appareils isolés) : active le partage de connexion USB du téléphone, ou connecte
            l'ordinateur au point d'accès du téléphone, puis tape cette adresse dans l'app si besoin.
          </div>
        </div>
      </div>
      <div class="aep-toggles">
        <SettingsToggleRow
          :model-value="settings?.web_pad ?? true"
          title="Manette web (sans app)"
          description="N'importe quel téléphone (iPhone, Android) devient une manette dans son navigateur, sur le même Wi-Fi : scanne le QR code. Même code d'association, Wi-Fi uniquement."
          @update:model-value="(v: boolean) => run(() => app.setOption('web_pad', v))"
        />
      </div>
      <div v-if="settings?.web_pad && webUrls.length" class="aep-row aep-web">
        <img v-if="webQr" :src="webQr" alt="QR code de la manette web" class="aep-web__qr" />
        <div class="aep-row__info">
          <div class="aep-row__title">Scanne avec l'appareil photo du téléphone</div>
          <div class="aep-muted">
            Ou ouvre dans son navigateur :
            <span class="aep-pin aep-web__url">{{ webUrl }}</span>
          </div>
          <div v-if="webUrls.length > 1" class="aep-web__addr">
            <RBtn
              v-for="(u, i) in webUrls"
              :key="u"
              size="x-small"
              :variant="i === webIndex ? 'flat' : 'text'"
              @click="webIndex = i"
              >{{ u.replace(/^http:\/\//, "").replace(/\/.*$/, "") }}</RBtn
            >
          </div>
          <div class="aep-muted">
            Sur iPhone : Partager › « Sur l'écran d'accueil » pour l'avoir en plein écran comme une app.
          </div>
        </div>
      </div>
      <div class="aep-row">
        <div class="aep-row__info">
          <div class="aep-row__title">
            Manette en Wi-Fi pour les jeux :
            {{ phone.virtual ? "disponible" : phone.os === "macos" ? "impossible sur Mac" : "indisponible" }}
          </div>
          <div class="aep-muted">
            <template v-if="phone.virtual">Sans Bluetooth, le téléphone pilote aussi les jeux en Wi-Fi.</template>
            <template v-else-if="phone.os === 'windows'">
              Sans Bluetooth, le téléphone ne pilote que les menus. Pour les jeux en Wi-Fi, installe le pilote gratuit
              ViGEmBus (Windows demandera l'autorisation), ou connecte le téléphone en Bluetooth.
            </template>
            <template v-else-if="phone.os === 'macos'">
              macOS n'autorise pas les manettes virtuelles : connecte le téléphone en Bluetooth pour jouer.
            </template>
            <template v-else>Accès à /dev/uinput refusé : connecte le téléphone en Bluetooth pour jouer.</template>
          </div>
        </div>
        <RBtn
          v-if="!phone.virtual && phone.os === 'windows'"
          size="small"
          :loading="installingVigem"
          prepend-icon="mdi-download"
          @click="installVigem"
        >
          Installer le pilote
        </RBtn>
      </div>
      <div class="aep-row">
        <div class="aep-row__info">
          <div class="aep-row__title">Téléphone en Bluetooth seul (sans réseau commun)</div>
          <div class="aep-muted">
            Le téléphone lit le jeu en cours et son numéro de joueur directement sur ton serveur RomM. À faire une fois :
            génère un code, puis dans l'app (Connexion > Serveur RomM) tape l'adresse du serveur et ce code.
          </div>
          <div v-if="serverCode" class="aep-muted">
            Serveur : <span class="aep-pin">{{ serverCode.server }}</span> · Code :
            <span class="aep-pin">{{ serverCode.code }}</span>
            <template v-if="serverCode.expires_in"> (valable {{ Math.round(serverCode.expires_in / 60) }} min)</template>
          </div>
        </div>
        <RBtn size="small" variant="outlined" prepend-icon="mdi-link-variant" @click="linkPhoneToServer">
          Générer un code
        </RBtn>
      </div>
      <div class="aep-row">
        <div class="aep-row__info">
          <div class="aep-row__title">Manettes détectées</div>
          <div v-for="(p, i) in detected" :key="i" class="aep-muted">
            <span class="aep-tag">{{ p.phone ? "Android · Bluetooth" : "manette" }}</span> {{ p.name }}
          </div>
          <div class="aep-muted">
            {{ detected.length ? "" : "Aucune pour l'instant. " }}Une manette Bluetooth apparaît après un appui sur l'un de
            ses boutons. En Bluetooth seul, l'émulateur numérote les joueurs dans l'ordre de connexion des manettes ;
            pour J1 / J2 garantis, connecte aussi les téléphones en Wi-Fi (ou partage de connexion USB).
          </div>
        </div>
      </div>
      <div class="aep-row">
        <div class="aep-row__info">
          <div class="aep-row__title">Ordre des joueurs</div>
          <div class="aep-muted">
            Toutes les manettes, dans l'ordre appliqué au prochain lancement (Eden, Eglantine, PCSX2, DuckStation,
            Dolphin). Une manette Android dont l'app est fermée est ignorée automatiquement.
          </div>
          <div v-for="(p, i) in order" :key="p.name + i" class="aep-order">
            <span class="aep-tag">{{ p.idle ? "ignorée" : "J" + (i + 1 - order.slice(0, i).filter((x) => x.idle).length) }}</span>
            <span :class="{ 'aep-muted': p.idle }">{{ p.name }}{{ p.phone ? " (Android, Bluetooth)" : "" }}</span>
            <RBtn size="x-small" variant="text" :disabled="i === 0" @click="movePad(i, -1)">↑</RBtn>
            <RBtn size="x-small" variant="text" :disabled="i === order.length - 1" @click="movePad(i, 1)">↓</RBtn>
          </div>
        </div>
        <div class="aep-row__actions">
          <RBtn size="small" variant="outlined" :loading="orderState === 'loading'" @click="loadOrder">
            {{ order.length ? "Actualiser" : "Afficher les manettes" }}
          </RBtn>
          <RBtn v-if="order.length" size="small" variant="text" @click="resetOrder">Ordre automatique</RBtn>
        </div>
      </div>
      <div v-for="p in phone.phones" :key="p.id" class="aep-row">
        <div class="aep-row__info">
          <div class="aep-row__title"><span class="aep-tag">J{{ p.player }}</span> {{ p.name }}</div>
        </div>
        <RSelect
          class="aep-player"
          :model-value="p.player"
          :items="playerItems"
          density="compact"
          hide-details
          @update:model-value="(v: unknown) => setPlayer(p.id, v as number)"
        />
      </div>
      <div v-for="name in phone.bluetooth_phones" :key="'btn' + name" class="aep-row">
        <div class="aep-row__info">
          <div class="aep-row__title">{{ name }} <span class="aep-tag">Bluetooth</span></div>
          <div class="aep-muted">
            Numéro de joueur appliqué au prochain lancement (Eden, Eglantine, PCSX2, DuckStation, Dolphin ; RetroArch
            numérote dans l'ordre de connexion des manettes).
          </div>
        </div>
        <RSelect
          class="aep-player"
          :model-value="phone.overrides[name] ?? 0"
          :items="[{ title: 'Auto', value: 0 }, ...playerItems]"
          density="compact"
          hide-details
          @update:model-value="(v: unknown) => setBtPlayer(name, v as number)"
        />
      </div>
      <div v-for="n in phone.bluetooth" :key="'bt' + n" class="aep-row">
        <div class="aep-row__info">
          <div class="aep-row__title"><span class="aep-tag">J{{ n }}</span> Téléphone en Bluetooth</div>
        </div>
      </div>
      <p v-if="!phone.phones.length && !phone.bluetooth.length" class="aep-muted aep-pad">Aucun téléphone connecté.</p>
    </SettingsSection>

    <SettingsSection title="Émulateurs" icon="mdi-gamepad-variant-outline">
      <div class="aep-list">
        <div v-for="emu in catalog" :key="emu.id" class="aep-row">
          <div class="aep-row__info">
            <div class="aep-row__title">
              {{ emu.name }}
              <span v-if="emu.experimental" class="aep-tag">expérimental</span>
            </div>
            <div class="aep-muted">{{ emu.platforms.join(", ") }}</div>
            <div class="aep-muted aep-path">
              {{ pathLabel(settings.emulator_paths[emu.id]) }}
            </div>
            <div class="aep-muted aep-path">
              Sauvegardes :
              {{ saveDirs[emu.id]?.join(" · ") || "pas de synchronisation" }}
            </div>
            <div v-if="typeof installs[emu.id] === 'string'" class="aep-error">{{ installs[emu.id] }}</div>
          </div>
          <div class="aep-row__actions">
            <RBtn
              v-if="installable.includes(emu.id)"
              size="small"
              :loading="typeof installs[emu.id] === 'number'"
              @click="install(emu)"
            >
              {{
                typeof installs[emu.id] === "number"
                  ? installs[emu.id] ? `${installs[emu.id]} %` : "Installation…"
                  : settings.emulator_paths[emu.id]
                    ? "Réinstaller"
                    : "Installer"
              }}
            </RBtn>
            <RBtn
              v-if="canImport(emu) && settings.emulator_paths[emu.id]"
              size="small"
              variant="outlined"
              prepend-icon="mdi-file-import-outline"
              @click="importSave(emu)"
            >
              Importer une sauvegarde…
            </RBtn>
            <RBtn size="small" variant="text" prepend-icon="mdi-folder-sync-outline" @click="pickSaves(emu)">
              Dossier de sauvegardes…
            </RBtn>
            <RBtn
              v-if="settings.save_dirs[emu.id]"
              size="small"
              variant="text"
              @click="run(() => app.setSaveDir(emu.id, null))"
            >
              Dossier par défaut
            </RBtn>
            <RBtn size="small" variant="outlined" @click="pickExe(emu)">
              {{ isMac ? "Choisir l'app…" : "Choisir…" }}
            </RBtn>
            <RBtn
              v-if="settings.emulator_paths[emu.id]"
              size="small"
              variant="text"
              @click="run(() => app.setEmulatorPath(emu.id, null))"
            >
              Retirer
            </RBtn>
          </div>
        </div>
      </div>
    </SettingsSection>

    <SettingsSection title="Émulateur par console" icon="mdi-swap-horizontal">
      <div class="aep-prefs">
        <div v-for="[platform, emus] in shared" :key="platform" class="aep-pref">
          <span class="aep-pref__label">{{ platform }}</span>
          <RSelect
            :model-value="settings.platform_emulators[platform] ?? ''"
            :items="preferredItems(emus)"
            density="compact"
            hide-details
            @update:model-value="(v: unknown) => run(() => app.setPlatformEmulator(platform, (v as string) || null))"
          />
        </div>
      </div>
    </SettingsSection>

    <SettingsSection v-if="switchKeys.length" title="Clés Switch" icon="mdi-key-variant">
      <template #header-actions>
        <RBtn size="small" variant="outlined" @click="importKeys">Importer mes clés…</RBtn>
      </template>
      <div class="aep-list">
        <p class="aep-muted aep-pad">
          Les jeux Switch ont besoin du fichier prod.keys de ta console (et de title.keys s'il est à côté). Il est
          installé dans tous tes émulateurs Switch. Au lancement, un émulateur sans clés reçoit celles d'un autre.
        </p>
        <div v-for="k in switchKeys" :key="k.id" class="aep-row">
          <div class="aep-row__info">
            <div class="aep-row__title">{{ k.name }}</div>
            <div class="aep-muted aep-path">{{ k.dir }}</div>
          </div>
          <span :class="k.keys ? 'aep-notice' : 'aep-error'">{{ k.keys ? "Clés présentes" : "Clés manquantes" }}</span>
        </div>
      </div>
    </SettingsSection>

    <SettingsSection title="Stockage local" icon="mdi-harddisk">
      <template #header-actions>
        <RBtn size="small" variant="outlined" :disabled="!cache.length" @click="clearCache">Tout supprimer</RBtn>
      </template>
      <div class="aep-list">
        <p class="aep-muted aep-pad">
          ROMs téléchargées : {{ formatSize(cacheTotal) }}. Les sauvegardes ne sont pas touchées.
        </p>
        <div class="aep-row">
          <div class="aep-row__info">
            <div class="aep-row__title">Jaquettes et images en cache : {{ formatSize(imageCache) }}</div>
            <div class="aep-muted">Gardées sur l'ordinateur pour faire défiler la bibliothèque sans les retélécharger.</div>
          </div>
          <RBtn size="small" variant="text" :disabled="!imageCache" @click="run(() => app.imageCacheClear())">Vider</RBtn>
        </div>
        <div v-for="item in cache" :key="item.path" class="aep-row">
          <div class="aep-row__info">
            <div class="aep-row__title aep-path">{{ item.name }}</div>
            <div class="aep-muted">{{ item.platform }} · {{ formatSize(item.bytes) }}</div>
          </div>
          <RBtn size="small" variant="text" @click="run(() => app.cacheDelete(item.path))">Supprimer</RBtn>
        </div>
      </div>
    </SettingsSection>

    <SettingsSection title="Serveur" icon="mdi-server-network">
      <div class="aep-row">
        <div class="aep-row__info">
          <div class="aep-row__title">{{ settings.server_url }}</div>
          <div class="aep-muted">Serveur RomM utilisé par AetherPlay.</div>
        </div>
        <RBtn size="small" variant="outlined" @click="app.openAppSettings()">Changer…</RBtn>
      </div>
    </SettingsSection>

    <SettingsSection title="Diagnostic" icon="mdi-file-document-outline">
      <div class="aep-row">
        <div class="aep-row__info">
          <div class="aep-row__title">Journal de diagnostic</div>
          <div class="aep-muted">
            Connexion au serveur, lancements et synchronisation des sauvegardes (sans mot de passe). À envoyer en cas de problème.
          </div>
        </div>
        <RBtn size="small" variant="outlined" @click="openLog">Afficher le fichier</RBtn>
      </div>
    </SettingsSection>
  </div>
</template>

<style scoped>
.aep-toggles {
  display: flex;
  flex-direction: column;
}
.aep-list {
  display: flex;
  flex-direction: column;
}
.aep-row {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 12px 16px;
  border-top: 1px solid var(--r-color-border);
}
.aep-list > .aep-row:first-child,
.aep-list > .aep-pad + .aep-row {
  border-top: none;
}
.aep-row__info {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.aep-row__title {
  color: var(--r-color-fg);
  font-weight: var(--r-font-weight-semibold, 600);
}
.aep-row__actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 6px;
  max-width: 60%;
}
.aep-player {
  max-width: 140px;
}
.aep-web {
  align-items: center;
  gap: 16px;
}
.aep-web__qr {
  width: 140px;
  height: 140px;
  border-radius: 8px;
  image-rendering: pixelated;
  flex-shrink: 0;
}
.aep-web__url {
  user-select: all;
  word-break: break-all;
}
.aep-web__addr {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  margin: 4px 0;
}
.aep-scale {
  max-width: 140px;
}
.aep-pin {
  font-family: var(--r-font-mono, monospace);
  letter-spacing: 0.2em;
  color: var(--r-color-brand-primary);
}
.aep-legend {
  display: flex;
  flex-wrap: wrap;
  gap: 8px 18px;
  padding: 4px 16px 14px;
  color: var(--r-color-fg-muted);
  font-size: var(--r-font-size-sm);
}
.aep-legend kbd {
  font: inherit;
  font-weight: var(--r-font-weight-semibold, 600);
  color: var(--r-color-fg);
  padding: 1px 8px;
  border-radius: var(--r-radius-pill);
  border: 1px solid var(--r-color-border);
}
.aep-muted {
  color: var(--r-color-fg-muted);
  font-size: var(--r-font-size-sm);
}
.aep-path {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.aep-pad {
  padding: 12px 16px 4px;
}
.aep-order {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-top: 4px;
}
.aep-tag {
  margin-left: 6px;
  font-size: var(--r-font-size-xs);
  padding: 1px 8px;
  border-radius: var(--r-radius-pill);
  color: var(--r-color-brand-accent);
  background: color-mix(in srgb, var(--r-color-brand-accent) 20%, transparent);
}
.aep-error {
  color: var(--r-color-status-error, #ff6b6b);
  font-size: var(--r-font-size-sm);
}
.aep-notice {
  color: var(--r-color-status-success, #4ade80);
  font-size: var(--r-font-size-sm);
}
.aep-prefs {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
  gap: 10px 24px;
  padding: 14px 16px;
}
.aep-pref {
  display: flex;
  align-items: center;
  gap: 12px;
}
.aep-pref__label {
  width: 120px;
  color: var(--r-color-fg-secondary);
}
.aep-pref :deep(> :last-child) {
  flex: 1;
}
</style>
