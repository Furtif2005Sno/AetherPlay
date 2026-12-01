<script setup lang="ts">
// AetherPlay: console-like status in the top bar: controllers (with their
// battery when they report it), connection to the RomM server, date and
// time, and the fullscreen switch (also F11).
import { RIcon, RTooltip } from "@v2/lib";
import { computed, onMounted, onUnmounted, ref } from "vue";
import { app, isAetherPlay, type PadPower } from "@/v2/aetherplay/api";

/** `clock`: date and time (next to the logo); `icons`: the rest (right). */
const props = withDefaults(defineProps<{ part?: "clock" | "icons" }>(), { part: "icons" });
const now = ref(new Date());
const online = ref(true);
const pads = ref<PadPower[]>([]);
/** This machine's battery (handheld, laptop). */
const system = ref<{ level: number; charging: boolean } | null>(null);
const padCount = ref(0);
const fullscreen = ref(false);
let clock: number | undefined;
let slow: number | undefined;

const time = computed(() => now.value.toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" }));
const date = computed(() =>
  now.value.toLocaleDateString("fr-FR", { weekday: "short", day: "numeric", month: "short" }),
);

/** The lowest known battery, for the icon. */
const battery = computed(() => {
  const known = pads.value.filter((p) => p.level !== null);
  if (!known.length) return null;
  const low = known.reduce((a, b) => ((a.level ?? 100) <= (b.level ?? 100) ? a : b));
  return low;
});
// Built icon names, listed so the build keeps them (scripts/trimMdiIcons.ts):
// mdi-battery-10 mdi-battery-20 mdi-battery-30 mdi-battery-40 mdi-battery-50
// mdi-battery-60 mdi-battery-70 mdi-battery-80 mdi-battery-90
function iconFor(level: number | null, charging: boolean): string {
  if (level === null) return "";
  if (charging) return "mdi-battery-charging";
  const step = Math.max(1, Math.min(10, Math.round(level / 10))) * 10;
  return step === 100 ? "mdi-battery" : `mdi-battery-${step}`;
}
const batteryIcon = computed(() => iconFor(battery.value?.level ?? null, !!battery.value?.charging));
const systemIcon = computed(() => (system.value ? iconFor(system.value.level, system.value.charging) : ""));
const padsLabel = computed(() => {
  if (!padCount.value) return "Aucune manette";
  const lines = pads.value.map(
    (p) => `${p.name}${p.level !== null ? ` · ${p.level} %${p.charging ? " (en charge)" : ""}` : p.wired ? " · filaire" : ""}`,
  );
  return lines.length ? lines.join("\n") : `${padCount.value} manette(s)`;
});

function countPads() {
  padCount.value = Array.from(navigator.getGamepads?.() ?? []).filter(Boolean).length || pads.value.length;
}

let ticks = 0;
async function refresh() {
  // The RomM server answers (through AetherPlay), every 15 s.
  if (ticks++ % 3 === 0) {
    try {
      const res = await fetch("/api/heartbeat", { cache: "no-store" });
      // AetherPlay answers from its cache when the server cannot be reached.
      online.value = res.ok && !res.headers.get("x-aetherplay-offline");
    } catch {
      online.value = false;
    }
  }
  if (isAetherPlay()) {
    try {
      pads.value = await app.padsPower();
    } catch {
      pads.value = [];
    }
    system.value = await app.systemBattery().catch(() => null);
  }
  countPads();
}

async function toggleFullscreen() {
  if (!isAetherPlay()) return;
  // The state comes back through "aep-fullscreen" (app-fullscreen event).
  fullscreen.value = await app.toggleFullscreen();
}

const onFs = (e: Event) => (fullscreen.value = !!(e as CustomEvent<boolean>).detail);
const onNet = () => {
  ticks = 0;
  void refresh();
};
const onServer = (e: Event) => (online.value = !!(e as CustomEvent<boolean>).detail);

onMounted(async () => {
  if (props.part === "clock") {
    clock = window.setInterval(() => (now.value = new Date()), 1000);
    return;
  }
  slow = window.setInterval(refresh, 5000);
  void refresh();
  window.addEventListener("aep-fullscreen", onFs);
  window.addEventListener("online", onNet);
  window.addEventListener("offline", onNet);
  window.addEventListener("aep-server-status", onServer);
  window.addEventListener("gamepadconnected", countPads);
  window.addEventListener("gamepaddisconnected", countPads);
  if (isAetherPlay()) fullscreen.value = await app.fullscreenState().catch(() => false);
});
onUnmounted(() => {
  clearInterval(clock);
  clearInterval(slow);
  window.removeEventListener("aep-fullscreen", onFs);
  window.removeEventListener("online", onNet);
  window.removeEventListener("offline", onNet);
  window.removeEventListener("aep-server-status", onServer);
  window.removeEventListener("gamepadconnected", countPads);
  window.removeEventListener("gamepaddisconnected", countPads);
});
</script>

<template>
  <div v-if="part === 'clock'" class="aep-status aep-status--clock">
    <span class="aep-status__clock">
      <span class="aep-status__time">{{ time }}</span>
      <span class="aep-status__date">{{ date }}</span>
    </span>
  </div>
  <div v-else class="aep-status">
    <RTooltip :text="padsLabel" location="bottom">
      <template #activator="{ props: tip }">
        <span v-bind="tip" class="aep-status__item" :class="{ 'aep-status__item--off': !padCount }">
          <RIcon icon="mdi-controller" size="17" />
          <span v-if="padCount > 1" class="aep-status__count">{{ padCount }}</span>
          <RIcon v-if="batteryIcon" :icon="batteryIcon" size="15" :class="{ 'aep-status__low': (battery?.level ?? 100) <= 20 }" />
        </span>
      </template>
    </RTooltip>
    <RTooltip
      :text="online ? 'Serveur RomM connecté' : 'Hors ligne : jeux téléchargés jouables, sauvegardes envoyées au retour de la connexion'"
      location="bottom"
    >
      <template #activator="{ props: tip }">
        <span v-bind="tip" class="aep-status__item" :class="{ 'aep-status__keep': !online }">
          <RIcon :icon="online ? 'mdi-wifi' : 'mdi-wifi-off'" size="16" />
          <span v-if="!online" class="aep-status__offline">Hors ligne</span>
        </span>
      </template>
    </RTooltip>
    <RTooltip
      v-if="system"
      :text="`Batterie : ${system.level} %${system.charging ? ' (en charge)' : ''}`"
      location="bottom"
    >
      <template #activator="{ props: tip }">
        <span v-bind="tip" class="aep-status__item aep-status__battery" :class="{ 'aep-status__low': system.level <= 20 && !system.charging }">
          <RIcon :icon="systemIcon" size="17" />
          <span class="aep-status__count">{{ system.level }} %</span>
        </span>
      </template>
    </RTooltip>
    <RTooltip v-if="isAetherPlay()" :text="fullscreen ? 'Quitter le plein écran (F11)' : 'Plein écran (F11)'" location="bottom">
      <template #activator="{ props: tip }">
        <button
          v-bind="tip"
          type="button"
          class="aep-status__btn"
          :aria-label="fullscreen ? 'Quitter le plein écran' : 'Plein écran'"
          @click="toggleFullscreen"
        >
          <RIcon :icon="fullscreen ? 'mdi-fullscreen-exit' : 'mdi-fullscreen'" size="19" />
        </button>
      </template>
    </RTooltip>
  </div>
</template>

<style scoped>
.aep-status {
  display: flex;
  flex-shrink: 0;
  white-space: nowrap;
  align-items: center;
  gap: 12px;
  margin-right: 6px;
  color: var(--r-color-fg-secondary, rgba(255, 255, 255, 0.72));
  font-size: 13px;
  user-select: none;
}
.aep-status__item {
  display: inline-flex;
  align-items: center;
  gap: 3px;
}
.aep-status__item--off {
  opacity: 0.45;
}
.aep-status__count {
  font-size: 11px;
  font-weight: 700;
}
.aep-status__offline {
  font-size: 11px;
  font-weight: 700;
  color: var(--r-color-status-warning, #f5a524);
}
.aep-status__low {
  color: var(--r-color-status-error, #ff6b6b);
}
.aep-status__clock {
  display: inline-flex;
  white-space: nowrap;
  align-items: baseline;
  gap: 8px;
  font-variant-numeric: tabular-nums;
}
.aep-status__date {
  text-transform: capitalize;
  opacity: 0.75;
}
.aep-status__time {
  color: var(--r-color-fg, #fff);
  font-weight: 600;
  font-size: 14px;
}
.aep-status__btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 32px;
  height: 32px;
  border-radius: 50%;
  border: 0;
  background: transparent;
  color: inherit;
  cursor: pointer;
  transition: background var(--r-motion-fast, 0.15s) ease;
}
.aep-status__btn:hover,
.aep-status__btn:focus-visible {
  background: var(--r-color-surface, rgba(255, 255, 255, 0.08));
  color: var(--r-color-fg, #fff);
}
.aep-status__btn:focus-visible {
  outline: 2px solid var(--r-color-brand-primary, #8b5cf6);
  outline-offset: 2px;
}
.aep-status--clock {
  margin: 0 0 0 14px;
  padding-left: 14px;
  border-left: 1px solid var(--r-color-border, rgba(255, 255, 255, 0.12));
  height: 22px;
}
/* Narrow windows: time and battery only. */
html[data-bp~="sm-and-down"] .aep-status__date,
html[data-bp~="sm-and-down"] .aep-status__item:not(.aep-status__battery):not(.aep-status__keep) {
  display: none;
}
html[data-bp~="xs"] .aep-status--clock {
  margin-left: 8px;
  padding-left: 8px;
}
</style>
