<script setup lang="ts">
// AetherPlay: this game's own emulator settings (emulator, fullscreen, extra
// options), kept by AetherPlay; empty = the console's settings. Choices are
// buttons (not native selects) so the controller moves through them.
import { RBtn } from "@v2/lib";
import { computed, ref } from "vue";
import { app, isAetherPlay, type GameSettings } from "@/v2/aetherplay/api";

const props = defineProps<{ rom: { id: number; platform_slug: string } }>();
const open = ref(false);
const loaded = ref(false);
const emulators = ref<[string, string][]>([]);
const consoleEmu = ref<string | null>(null);
const settings = ref<GameSettings>({ emulator: null, fullscreen: null, args: "" });
const status = ref("");
const error = ref("");

const custom = computed(
  () => !!settings.value.emulator || settings.value.fullscreen !== null || !!settings.value.args.trim(),
);

async function toggle() {
  open.value = !open.value;
  // Reloaded on every opening: emulators may have been installed meanwhile.
  if (!open.value) return;
  try {
    const r = await app.gameSettings(props.rom.id, props.rom.platform_slug);
    emulators.value = r.emulators;
    consoleEmu.value = r.console_emulator;
    settings.value = { ...r.settings, args: r.settings.args ?? "" };
    loaded.value = true;
  } catch (e) {
    error.value = String((e as { message?: string })?.message ?? e);
  }
}

async function save(patch: Partial<GameSettings>) {
  settings.value = { ...settings.value, ...patch };
  error.value = "";
  try {
    await app.setGameSettings(props.rom.id, settings.value);
    status.value = "Enregistré";
    setTimeout(() => (status.value = ""), 1500);
  } catch (e) {
    error.value = String((e as { message?: string })?.message ?? e);
  }
}

async function openEmulator() {
  error.value = "";
  try {
    const name = await app.openEmulator(props.rom.platform_slug, settings.value.emulator);
    status.value = `${name} ouvert`;
    setTimeout(() => (status.value = ""), 2500);
  } catch (e) {
    error.value = String((e as { message?: string })?.message ?? e);
  }
}

const fullscreenChoices: { label: string; value: boolean | null }[] = [
  { label: "Comme réglé", value: null },
  { label: "Oui", value: true },
  { label: "Non", value: false },
];
</script>

<template>
  <div v-if="isAetherPlay()" class="aep-gemu">
    <RBtn size="small" variant="outlined" prepend-icon="mdi-tune-variant" @click="toggle">
      Émulateur pour ce jeu{{ custom ? " •" : "" }}
    </RBtn>
    <div v-if="open && loaded" class="aep-gemu__panel">
      <div class="aep-gemu__title">Émulateur</div>
      <div class="aep-gemu__chips">
        <button
          type="button"
          class="aep-gemu__chip"
          :class="{ 'aep-gemu__chip--on': !settings.emulator }"
          @click="save({ emulator: null })"
        >
          Celui de la console{{ consoleEmu ? ` (${consoleEmu})` : "" }}
        </button>
        <button
          v-for="[id, name] in emulators"
          :key="id"
          type="button"
          class="aep-gemu__chip"
          :class="{ 'aep-gemu__chip--on': settings.emulator === id }"
          @click="save({ emulator: id })"
        >
          {{ name }}
        </button>
      </div>
      <p v-if="!emulators.length" class="aep-gemu__hint">Aucun émulateur configuré pour cette console.</p>

      <div class="aep-gemu__title">Plein écran</div>
      <div class="aep-gemu__chips">
        <button
          v-for="c in fullscreenChoices"
          :key="String(c.value)"
          type="button"
          class="aep-gemu__chip"
          :class="{ 'aep-gemu__chip--on': settings.fullscreen === c.value }"
          @click="save({ fullscreen: c.value })"
        >
          {{ c.label }}
        </button>
      </div>

      <div class="aep-gemu__title">Options de lancement</div>
      <input
        v-model="settings.args"
        class="aep-gemu__input"
        placeholder="Options en plus (facultatif)"
        @change="save({})"
        @keydown.enter="save({})"
      />
      <p class="aep-gemu__hint">Ajoutées avant celles d'AetherPlay, pour ce jeu seulement.</p>

      <div class="aep-gemu__actions">
        <RBtn size="small" variant="flat" prepend-icon="mdi-cog-outline" @click="openEmulator">
          Ouvrir l'émulateur
        </RBtn>
        <RBtn
          v-if="custom"
          size="small"
          variant="text"
          @click="save({ emulator: null, fullscreen: null, args: '' })"
        >
          Réinitialiser
        </RBtn>
        <span v-if="status" class="aep-gemu__hint">{{ status }}</span>
      </div>
      <p class="aep-gemu__hint">
        Ouvre l'émulateur seul pour changer ses propres réglages. Eden et Eglantine gardent des réglages par jeu
        (clic droit sur le jeu &gt; Propriétés).
      </p>
    </div>
    <span v-if="error" class="aep-gemu__error">{{ error }}</span>
  </div>
</template>

<style scoped>
.aep-gemu {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 8px;
  margin-top: 8px;
}
.aep-gemu__panel {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 12px 14px;
  border-radius: 12px;
  background: linear-gradient(var(--r-color-panel), var(--r-color-panel)), var(--r-color-bg, #07070f);
  border: 1px solid color-mix(in srgb, var(--r-color-brand-accent, #8b5cf6) 40%, transparent);
  min-width: 300px;
  max-width: 520px;
}
.aep-gemu__title {
  font-weight: 600;
  margin-top: 4px;
}
.aep-gemu__chips {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
.aep-gemu__chip {
  padding: 5px 12px;
  border-radius: var(--r-radius-pill, 999px);
  border: 1px solid color-mix(in srgb, currentColor 25%, transparent);
  background: transparent;
  color: inherit;
  font: inherit;
  font-size: var(--r-font-size-sm, 13px);
  cursor: pointer;
}
.aep-gemu__chip--on {
  background: var(--r-color-brand-primary, #8b5cf6);
  border-color: var(--r-color-brand-primary, #8b5cf6);
  color: #fff;
}
.aep-gemu__chip:focus-visible {
  outline: 2px solid var(--r-color-brand-primary, #8b5cf6);
  outline-offset: 2px;
}
.aep-gemu__input {
  padding: 6px 10px;
  border-radius: 8px;
  border: 1px solid color-mix(in srgb, currentColor 30%, transparent);
  background: transparent;
  color: inherit;
  font-family: var(--r-font-mono, monospace);
}
.aep-gemu__actions {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 6px;
}
.aep-gemu__hint {
  margin: 0;
  font-size: var(--r-font-size-xs);
  opacity: 0.7;
}
.aep-gemu__error {
  color: var(--r-color-status-error, #ff6b6b);
  font-size: var(--r-font-size-sm);
}
</style>
