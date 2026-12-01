<script setup lang="ts">
// AetherPlay: a game's launch progress (ROM, save, core, launch) as a bar in
// the style of its console's era: Game Boy pixels (8 bits), SNES stripes
// (16 bits), XP-like sliding blocks (32/64 bits), glossy Windows 7-like
// green (2000s), AetherPlay's thin bar (modern). Light effects stop the
// animations.
import { computed, ref, watch } from "vue";
import { useNativeStore } from "@/stores/native";
import { useEventListener } from "@vueuse/core";
import { LAUNCH_STEPS, eraFor, retroBars, stepLabel, stepOf } from "@/v2/aetherplay/eras";

const props = withDefaults(defineProps<{ romId: number; platform?: string; compact?: boolean }>(), {
  platform: "",
  compact: false,
});

const store = useNativeStore();
const state = computed(() => store.launchStateFor(props.romId));
const retro = ref(retroBars());
useEventListener(window, "aep-retro-bars", () => (retro.value = retroBars()));
const era = computed(() => (retro.value ? eraFor(props.platform || store.platformFor(props.romId)) : "modern"));
const step = computed(() => stepOf(state.value));
const label = computed(() => stepLabel(state.value));

/** Whole launch, the ROM download weighing most. */
const percent = computed(() => {
  const s = state.value;
  if (!s) return 0;
  if (s.status === "running") return 100;
  // Download 0–75 %, unpacking (folder games) 75–85 %.
  if (s.stage === "extract") return Math.round(75 + (s.progress ?? 0) * 10);
  if (step.value === 0) return Math.round((s.progress ?? 0) * 75);
  return [85, 88, 93, 98][step.value] ?? 98;
});

// Transfer rate, smoothed, when the shell does not send one.
const rate = ref(0);
let last: { at: number; bytes: number } | null = null;
watch(
  () => state.value?.received,
  (bytes) => {
    if (bytes == null) {
      last = null;
      return;
    }
    const now = performance.now();
    if (last && now > last.at && bytes >= last.bytes) {
      const r = ((bytes - last.bytes) * 1000) / (now - last.at);
      rate.value = rate.value ? rate.value * 0.8 + r * 0.2 : r;
    }
    last = { at: now, bytes };
  },
);
const mb = (b: number) => (b / 1048576).toFixed(b < 10485760 ? 1 : 0);
const detail = computed(() => {
  const s = state.value;
  if (!s || step.value !== 0 || s.received == null) return "";
  if (s.stage === "extract") {
    return s.total ? `${mb(s.received)} / ${mb(s.total)} Mo décompressés` : "";
  }
  const speed = s.bytesPerSecond ?? rate.value;
  let out = s.total ? `${mb(s.received)} / ${mb(s.total)} Mo` : `${mb(s.received)} Mo`;
  if (speed > 0) {
    out += ` · ${mb(speed)} Mo/s`;
    if (s.total) {
      const left = Math.max(0, Math.round((s.total - s.received) / speed));
      out += ` · ${left < 60 ? `${left} s` : `${Math.round(left / 60)} min`}`;
    }
  }
  return out;
});
const cells = computed(() => (props.compact ? 10 : 16));
</script>

<template>
  <div class="aep-lb" :class="[`aep-lb--${era}`, { 'aep-lb--compact': compact }]" role="progressbar"
    :aria-valuenow="percent" aria-valuemin="0" aria-valuemax="100" :aria-label="label">
    <!-- 8 bits: Game Boy pixel blocks. -->
    <div v-if="era === '8bit'" class="aep-lb__gb">
      <span v-for="i in cells" :key="i" :class="{ on: i <= Math.round((percent / 100) * cells) }" />
    </div>
    <!-- 16 bits: striped bar. -->
    <div v-else-if="era === '16bit'" class="aep-lb__snes"><div :style="{ width: `${percent}%` }" /></div>
    <!-- 32/64 bits: three blocks sliding in a black capsule. -->
    <div v-else-if="era === '32bit'" class="aep-lb__xp"><div><span /><span /><span /></div></div>
    <!-- 2000s: glossy green bar with a passing shine. -->
    <div v-else-if="era === '2000s'" class="aep-lb__w7"><div :style="{ width: `${percent}%` }"><i /></div></div>
    <!-- Modern: AetherPlay's thin bar. -->
    <div v-else class="aep-lb__thin"><div :style="{ width: `${percent}%` }" /></div>

    <div class="aep-lb__info">
      <span class="aep-lb__label">{{ era === "8bit" && !compact ? "NOW LOADING…" : label }}</span>
      <span class="aep-lb__pct">{{ percent }} %</span>
    </div>
    <div v-if="!compact" class="aep-lb__sub">
      <span v-if="era === '8bit'">{{ label }}</span>
      <span v-if="detail">{{ detail }}</span>
    </div>
    <div v-if="!compact" class="aep-lb__steps">
      <span v-for="(s, i) in LAUNCH_STEPS" :key="s" :class="{ done: i < step, cur: i === step }">{{ s }}</span>
    </div>
  </div>
</template>

<style scoped>
.aep-lb {
  display: flex;
  flex-direction: column;
  gap: 6px;
  width: 100%;
  color: var(--r-color-fg, #fff);
}
.aep-lb__info {
  display: flex;
  justify-content: space-between;
  gap: 8px;
  font-size: 13px;
  font-weight: 600;
}
.aep-lb--compact .aep-lb__info {
  font-size: 12px;
  font-weight: 500;
}
.aep-lb__label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.aep-lb__pct {
  font-variant-numeric: tabular-nums;
  flex-shrink: 0;
}
.aep-lb__sub {
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  gap: 2px 8px;
  font-size: 12px;
  color: var(--r-color-fg-secondary, rgba(255, 255, 255, 0.7));
}
.aep-lb__steps {
  display: flex;
  gap: 6px;
  flex-wrap: wrap;
}
.aep-lb__steps span {
  font-size: 11px;
  padding: 2px 8px;
  border-radius: 999px;
  border: 1px solid color-mix(in srgb, currentColor 18%, transparent);
  color: var(--r-color-fg-muted, rgba(255, 255, 255, 0.5));
}
.aep-lb__steps span.done {
  color: var(--r-color-fg, #fff);
  border-color: color-mix(in srgb, var(--aep-lb-accent) 60%, transparent);
}
.aep-lb__steps span.cur {
  color: var(--r-color-fg, #fff);
  background: color-mix(in srgb, var(--aep-lb-accent) 30%, transparent);
  border-color: var(--aep-lb-accent);
}

/* 8 bits */
.aep-lb--8bit {
  --aep-lb-accent: #8bac0f;
}
.aep-lb--8bit .aep-lb__label {
  font-family: var(--r-font-mono, monospace);
  color: #9bbc0f;
}
.aep-lb--8bit:not(.aep-lb--compact) .aep-lb__label {
  animation: aep-blink 1s steps(1) infinite;
}
.aep-lb__gb {
  display: flex;
  gap: 2px;
  padding: 5px;
  background: #9bbc0f;
  image-rendering: pixelated;
}
.aep-lb__gb span {
  flex: 1;
  height: 14px;
  background: #0f380f;
  border: 2px solid #0f380f;
}
.aep-lb__gb span.on {
  background: #8bac0f;
}
.aep-lb--compact .aep-lb__gb span {
  height: 9px;
  border-width: 1px;
}

/* 16 bits */
.aep-lb--16bit {
  --aep-lb-accent: #7b6fe0;
}
.aep-lb__snes {
  height: 18px;
  border: 2px solid #b8b8c8;
  border-radius: 3px;
  background: #22223a;
  overflow: hidden;
}
.aep-lb__snes div {
  height: 100%;
  background: repeating-linear-gradient(45deg, #7b6fe0 0 8px, #5446c0 8px 16px);
  background-size: 23px 23px;
  animation: aep-stripes 0.6s linear infinite;
  transition: width 0.3s ease;
}
.aep-lb--compact .aep-lb__snes {
  height: 12px;
}

/* 32/64 bits */
.aep-lb--32bit {
  --aep-lb-accent: #3a6fd8;
}
.aep-lb__xp {
  position: relative;
  height: 16px;
  max-width: 180px;
  border: 2px solid #b2b2b2;
  border-radius: 6px;
  background: #000;
  overflow: hidden;
}
.aep-lb__xp div {
  position: absolute;
  top: 2px;
  display: flex;
  gap: 2px;
  animation: aep-xp 1.6s linear infinite;
}
.aep-lb__xp span {
  width: 9px;
  height: 8px;
  border-radius: 1px;
  background: linear-gradient(#a8c8ff, #2a5bd7);
}
.aep-lb--compact .aep-lb__xp {
  max-width: 120px;
  height: 14px;
}
.aep-lb--compact .aep-lb__xp span {
  height: 6px;
}

/* 2000s */
.aep-lb--2000s {
  --aep-lb-accent: #3fbf2a;
}
.aep-lb__w7 {
  position: relative;
  height: 16px;
  border: 1px solid #8a8a8a;
  border-radius: 3px;
  background: linear-gradient(#f3f3f3, #d6d6d6);
  overflow: hidden;
}
.aep-lb__w7 div {
  position: absolute;
  inset: 0 auto 0 0;
  overflow: hidden;
  background: linear-gradient(#bdf0b0 0%, #5ed24a 45%, #2fb31b 50%, #57d13f 100%);
  transition: width 0.3s ease;
}
.aep-lb__w7 i {
  position: absolute;
  top: 0;
  bottom: 0;
  width: 30%;
  background: linear-gradient(90deg, transparent, rgba(255, 255, 255, 0.7), transparent);
  animation: aep-sweep 1.8s ease-in-out infinite;
}
.aep-lb--compact .aep-lb__w7 {
  height: 11px;
}

/* Modern */
.aep-lb--modern {
  --aep-lb-accent: var(--r-color-brand-primary, #8b5cf6);
}
.aep-lb__thin {
  height: 4px;
  border-radius: 2px;
  background: rgba(255, 255, 255, 0.12);
  overflow: hidden;
}
.aep-lb__thin div {
  height: 100%;
  border-radius: 2px;
  background: var(--r-color-brand-primary, #8b5cf6);
  transition: width 0.3s ease;
}

@keyframes aep-blink {
  50% {
    opacity: 0;
  }
}
@keyframes aep-stripes {
  to {
    background-position: 23px 0;
  }
}
@keyframes aep-xp {
  from {
    left: -36px;
  }
  to {
    left: 100%;
  }
}
@keyframes aep-sweep {
  from {
    left: -35%;
  }
  to {
    left: 110%;
  }
}
:global(html.aep-lite) .aep-lb * {
  animation: none !important;
}
:global(html.aep-lite) .aep-lb__xp div {
  left: 40%;
}
</style>
