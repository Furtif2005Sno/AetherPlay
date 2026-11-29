<script setup lang="ts">
// AetherPlay: the controller actions available right now, in the bottom
// corner (as in RetroArch / Big Picture). Read from where the focus is and
// what is open, so an action that would do nothing is never shown. Button
// names follow the controller in use (Xbox, PlayStation, Nintendo).
import { onMounted, onUnmounted, ref } from "vue";
import { useRoute } from "vue-router";
import storePlaying from "@/stores/playing";
import { focusLost } from "@/v2/aetherplay/focusGuard";
import { PLAYER_ROUTE } from "@/v2/composables/useGamepad";
import { hasOpenEscapable } from "@/v2/lib/overlays/RDialog/escapeStack";
import { isEditable } from "@/v2/utils/editable";

type Btn = "a" | "b" | "x" | "y" | "lb" | "rb" | "lt" | "start";
type Family = "xbox" | "ps" | "nintendo";
interface Hint {
  btn: Btn;
  pair?: Btn;
  label: string;
}

const GLYPHS: Record<Family, Record<Btn | "rb" | "rt", string>> = {
  xbox: { a: "A", b: "B", x: "X", y: "Y", lb: "LB", rb: "RB", lt: "LT", rt: "RT", start: "≡" },
  ps: { a: "✕", b: "○", x: "□", y: "△", lb: "L1", rb: "R1", lt: "L2", rt: "R2", start: "☰" },
  // Positional (W3C "standard" order): the bottom button is Nintendo's B.
  nintendo: { a: "B", b: "A", x: "Y", y: "X", lb: "L", rb: "R", lt: "ZL", rt: "ZR", start: "+" },
};

// `inline`: drawn inside the controller keyboard (its own shortcuts).
const props = defineProps<{ inline?: boolean }>();
const route = useRoute();
const playing = storePlaying();
const hints = ref<Hint[]>([]);
const family = ref<Family>("xbox");
let timer: number | undefined;
let signature = "";

function detectFamily() {
  for (const p of Array.from(navigator.getGamepads?.() ?? [])) {
    if (!p) continue;
    const id = p.id.toLowerCase();
    if (/054c|dualsense|dualshock|playstation|wireless controller/.test(id)) family.value = "ps";
    else if (/057e|nintendo|pro controller|joy-con/.test(id)) family.value = "nintendo";
    else family.value = "xbox";
    return;
  }
}

function scrollable(el: Element | null): boolean {
  const doc = document.scrollingElement;
  if (doc && doc.scrollHeight > window.innerHeight + 8) return true;
  for (let n = el?.parentElement; n; n = n.parentElement) {
    const o = getComputedStyle(n).overflowY;
    if ((o === "auto" || o === "scroll") && n.scrollHeight > n.clientHeight + 8) return true;
  }
  return false;
}

function compute(): Hint[] {
  if (props.inline && !document.getElementById("aep-osk")) return [];
  if (playing.playing || playing.stageActive) return [];
  if (document.getElementById("aep-osk")) {
    if (!props.inline) return [];
    return [
      { btn: "a", label: "Touche" },
      { btn: "x", label: "Effacer" },
      { btn: "y", label: "Espace" },
      { btn: "lb", label: "Maj" },
      { btn: "rb", label: "Symboles" },
      { btn: "start", label: "OK" },
      { btn: "b", label: "Fermer" },
    ];
  }
  const modal = hasOpenEscapable() || !!document.getElementById("aep-update");
  if (modal) {
    return [
      { btn: "a", label: "Valider" },
      { btn: "b", label: "Fermer" },
    ];
  }
  const out: Hint[] = [];
  const f = document.activeElement as HTMLElement | null;
  const lost = focusLost();
  if (lost) out.push({ btn: "a", label: "Sélectionner" });
  else if (
    f &&
    ((f instanceof HTMLInputElement && !f.readOnly && /^(text|search|email|url|tel|password|number|)$/.test(f.type)) ||
      (f instanceof HTMLTextAreaElement && !f.readOnly))
  ) {
    out.push({ btn: "a", label: "Clavier" });
  } else if (f && !isEditable(f)) {
    const card = f.closest(".r-gc");
    const toggles = f.matches("[role='switch'], [role='checkbox'], input[type='checkbox']");
    // A short button name says it best ("Jouer", "Télécharger"…).
    const name = (f.getAttribute("aria-label") || f.innerText || "").trim().replace(/\s+/g, " ");
    const label = card && f === card
      ? "Ouvrir"
      : toggles
        ? "Changer"
        : name && name.length <= 18 && f.matches("a[href], button, [role='button'], [role='menuitem'], [role='tab']")
          ? name
          : f.matches("a[href]")
            ? "Ouvrir"
            : "Valider";
    out.push({ btn: "a", label });
  }
  const canGoBack = !!(window.history.state as { back?: string } | null)?.back;
  if (canGoBack) out.push({ btn: "b", label: "Retour" });
  if (!lost && f?.closest(".r-gc")?.querySelector(".r-v2-game-btn--action-more")) {
    out.push({ btn: "x", label: "Options" });
  }
  if (route.path !== "/search" && !PLAYER_ROUTE.test(route.path)) out.push({ btn: "y", label: "Rechercher" });
  out.push({ btn: "lb", pair: "rb" as Btn, label: "Onglets" });
  if (scrollable(f)) out.push({ btn: "lt", pair: "rt" as Btn, label: "Page" });
  if (document.querySelector("[data-user-menu-trigger]")) out.push({ btn: "start", label: "Menu" });
  return out;
}

function tick() {
  detectFamily();
  const next = compute();
  const sig = family.value + JSON.stringify(next);
  if (sig !== signature) {
    signature = sig;
    hints.value = next;
  }
}

onMounted(() => {
  tick();
  timer = window.setInterval(tick, 200);
  document.addEventListener("focusin", tick);
});
onUnmounted(() => {
  clearInterval(timer);
  document.removeEventListener("focusin", tick);
});

const glyph = (b: Btn | "rb" | "rt") => GLYPHS[family.value][b];
</script>

<template>
  <Transition name="aep-hints">
    <div
      v-if="hints.length"
      :class="['aep-hints', { 'aep-hints--inline': inline }]"
      role="note"
      aria-label="Commandes de la manette"
    >
      <span v-for="h in hints" :key="h.btn" class="aep-hint">
        <kbd :class="['aep-glyph', `aep-glyph--${family}-${h.btn}`, { 'aep-glyph--wide': glyph(h.btn).length > 1 }]">{{
          glyph(h.btn)
        }}</kbd>
        <kbd
          v-if="h.pair"
          :class="['aep-glyph', 'aep-glyph--wide']"
          >{{ glyph(h.pair as Btn) }}</kbd
        >
        <span class="aep-hint__label">{{ h.label }}</span>
      </span>
    </div>
  </Transition>
</template>

<style scoped>
.aep-hints {
  position: fixed;
  right: calc(16px + var(--r-safe-r, 0px));
  bottom: calc(14px + var(--r-safe-b, 0px));
  z-index: 90;
  display: flex;
  align-items: center;
  gap: 16px;
  padding: 7px 14px;
  border-radius: var(--r-radius-pill, 999px);
  background: var(--r-glass-bar-bg, rgba(7, 7, 15, 0.78));
  backdrop-filter: var(--r-glass-bar-filter, blur(16px));
  border: 1px solid var(--r-color-border, rgba(255, 255, 255, 0.08));
  color: var(--r-color-fg-secondary, rgba(255, 255, 255, 0.75));
  font-size: 12.5px;
  font-weight: 500;
  pointer-events: none;
  user-select: none;
  box-shadow: 0 6px 24px rgba(0, 0, 0, 0.35);
}
.aep-hint {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  white-space: nowrap;
}
.aep-glyph {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 20px;
  height: 20px;
  padding: 0;
  border-radius: 50%;
  background: rgba(255, 255, 255, 0.12);
  color: var(--r-color-fg, #fff);
  font: 700 11px/1 var(--r-font-family-sans, system-ui, sans-serif);
  border: 0;
}
.aep-glyph--wide {
  border-radius: 6px;
  padding: 0 5px;
  font-size: 10px;
}
.aep-hint .aep-glyph + .aep-glyph {
  margin-left: -2px;
}
/* Discreet colour cue of each family's face buttons. */
.aep-glyph--xbox-a { color: #6bd68a; }
.aep-glyph--xbox-b { color: #ff7a7a; }
.aep-glyph--xbox-x { color: #74aefc; }
.aep-glyph--xbox-y { color: #f5cf5a; }
.aep-glyph--ps-a { color: #9fb6ff; }
.aep-glyph--ps-b { color: #ff8a93; }
.aep-glyph--ps-x { color: #f0a3df; }
.aep-glyph--ps-y { color: #6fe0bb; }
.aep-hints-enter-active,
.aep-hints-leave-active {
  transition: opacity var(--r-motion-fast, 0.15s) ease, transform var(--r-motion-fast, 0.15s) ease;
}
.aep-hints-enter-from,
.aep-hints-leave-to {
  opacity: 0;
  transform: translateY(6px);
}
.aep-hints--inline {
  position: static;
  align-self: flex-end;
  margin-top: 4px;
  box-shadow: none;
  background: transparent;
  backdrop-filter: none;
  border: 0;
  padding: 0 4px;
}
/* Phones: the bottom tab bar lives there. */
html[data-bp~="sm-and-down"] .aep-hints {
  display: none;
}
</style>
