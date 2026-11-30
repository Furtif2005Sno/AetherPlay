<script setup lang="ts">
// AetherPlay: launches still preparing (ROM download, save, core), top
// right under the bar, so the player keeps browsing while following them.
// Hidden on that game's own launch page, which shows the full bar. A click
// opens the launch page; the cross cancels.
import { computed } from "vue";
import { useRoute, useRouter } from "vue-router";
import { useNativeStore } from "@/stores/native";
import LaunchBar from "@/v2/aetherplay/LaunchBar.vue";

const store = useNativeStore();
const route = useRoute();
const router = useRouter();

const shown = computed(() =>
  store.active.filter((id) => !new RegExp(`^/rom/${id}/ejs`).test(route.path)),
);

function open(id: number) {
  void router.push(`/rom/${id}/ejs`);
}
function cancel(id: number) {
  void store.cancel(id);
}
</script>

<template>
  <TransitionGroup v-if="shown.length" tag="div" name="aep-track" class="aep-track" aria-live="polite">
    <div v-for="id in shown" :key="id" class="aep-track__item">
      <button type="button" class="aep-track__main" :aria-label="`Voir le lancement de ${store.nameFor(id)}`" @click="open(id)">
        <img v-if="store.coverFor(id)" :src="store.coverFor(id)" alt="" class="aep-track__cover" />
        <span class="aep-track__body">
          <span class="aep-track__name">{{ store.nameFor(id) }}</span>
          <LaunchBar :rom-id="id" compact />
        </span>
      </button>
      <button type="button" class="aep-track__cancel" aria-label="Annuler le lancement" @click="cancel(id)">×</button>
    </div>
  </TransitionGroup>
</template>

<style scoped>
.aep-track {
  position: fixed;
  top: calc(var(--r-nav-h, 64px) + var(--r-safe-t, 0px) + 8px);
  right: calc(var(--r-row-pad, 20px) + var(--r-safe-r, 0px));
  z-index: 99;
  display: flex;
  flex-direction: column;
  gap: 8px;
  width: min(320px, calc(100vw - 32px));
}
.aep-track__item {
  display: flex;
  align-items: stretch;
  border-radius: 12px;
  background: linear-gradient(var(--r-color-panel), var(--r-color-panel)), var(--r-color-bg, #07070f);
  border: 1px solid var(--r-color-border-strong, rgba(255, 255, 255, 0.16));
  box-shadow: 0 8px 24px rgba(0, 0, 0, 0.45);
  overflow: hidden;
}
.aep-track__main {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 8px 4px 8px 8px;
  border: 0;
  background: transparent;
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
}
.aep-track__cover {
  width: 34px;
  height: 46px;
  border-radius: 4px;
  object-fit: cover;
  flex-shrink: 0;
}
.aep-track__body {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 5px;
}
.aep-track__name {
  font-size: 13px;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.aep-track__cancel {
  width: 34px;
  border: 0;
  background: transparent;
  color: var(--r-color-fg-muted, rgba(255, 255, 255, 0.55));
  font-size: 20px;
  cursor: pointer;
}
.aep-track__main:hover,
.aep-track__cancel:hover,
.aep-track__main:focus-visible,
.aep-track__cancel:focus-visible {
  background: var(--r-color-surface-hover, rgba(255, 255, 255, 0.06));
  outline: none;
}
.aep-track__cancel:hover {
  color: var(--r-color-status-error, #ff6b6b);
}
.aep-track-enter-active,
.aep-track-leave-active {
  transition: opacity 0.2s ease, transform 0.2s ease;
}
.aep-track-enter-from,
.aep-track-leave-to {
  opacity: 0;
  transform: translateX(24px);
}
</style>
