<script setup lang="ts">
// AetherPlay: on-screen keyboard for the controller. A on a text field
// opens it (useGamepad dispatches "aep-osk-open"); the text goes into the
// field as it is typed, so a search filters live. Console-style shortcuts:
// A key · B close · X erase · Y space · LB shift · RB symbols · Start OK.
// Works with the mouse too.
import { nextTick, onMounted, onUnmounted, ref } from "vue";
import ConsoleHints from "@/v2/aetherplay/ConsoleHints.vue";
import { focusFromInput } from "@/v2/utils/autofocus";
import {
  popEscapable,
  pushEscapable,
  type EscapableEntry,
} from "@/v2/lib/overlays/RDialog/escapeStack";

type Field = HTMLInputElement | HTMLTextAreaElement;
type Key = { k: string; label?: string; wide?: number; act?: "shift" | "symbols" | "back" | "space" | "ok" | "left" | "right" };

const LETTERS: string[][] = [
  ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
  ["a", "z", "e", "r", "t", "y", "u", "i", "o", "p"],
  ["q", "s", "d", "f", "g", "h", "j", "k", "l", "m"],
  ["w", "x", "c", "v", "b", "n", "'", "-", ",", "."],
];
const SYMBOLS: string[][] = [
  ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
  ["é", "è", "ê", "à", "â", "ç", "ù", "ô", "î", "ï"],
  ["&", "@", "#", "_", ":", ";", "!", "?", "(", ")"],
  ["/", "+", "*", "=", '"', "%", "€", "$", "<", ">"],
];

const open = ref(false);
const shift = ref(false);
const symbols = ref(false);
const text = ref("");
const label = ref("");
const root = ref<HTMLElement | null>(null);
let target: Field | null = null;
const cur = ref(0);

const entry: EscapableEntry = {
  close: () => close(false),
  persistent: false,
  panel: () => root.value,
};

function rows(): Key[][] {
  const base = (symbols.value ? SYMBOLS : LETTERS).map((r) =>
    r.map((k) => ({ k: shift.value && !symbols.value ? k.toUpperCase() : k })),
  );
  return [
    ...base,
    [
      { k: "shift", label: shift.value ? "⇧ MAJ" : "⇧ Maj", wide: 1.5, act: "shift" },
      { k: "symbols", label: symbols.value ? "abc" : "?123 é", wide: 1.5, act: "symbols" },
      { k: "left", label: "◀", act: "left" },
      { k: "space", label: "Espace", wide: 3, act: "space" },
      { k: "right", label: "▶", act: "right" },
      { k: "back", label: "⌫", wide: 1.5, act: "back" },
      { k: "ok", label: "OK", wide: 1.5, act: "ok" },
    ],
  ];
}

/** Writes into the field the way typing would, so v-model / search follow. */
function push(value: string) {
  if (!target) return;
  text.value = value;
  const proto = target instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(proto, "value")?.set?.call(target, value);
  target.dispatchEvent(new Event("input", { bubbles: true }));
}

function insert(s: string) {
  const v = text.value;
  push(v.slice(0, cur.value) + s + v.slice(cur.value));
  cur.value += s.length;
  // Shift is for one letter, as on a phone.
  if (shift.value && s.length === 1 && s !== " ") shift.value = false;
}

function erase() {
  if (cur.value <= 0) return;
  const v = text.value;
  push(v.slice(0, cur.value - 1) + v.slice(cur.value));
  cur.value--;
}

function press(key: Key) {
  switch (key.act) {
    case "shift":
      shift.value = !shift.value;
      break;
    case "symbols":
      symbols.value = !symbols.value;
      break;
    case "back":
      erase();
      break;
    case "space":
      insert(" ");
      break;
    case "left":
      cur.value = Math.max(0, cur.value - 1);
      break;
    case "right":
      cur.value = Math.min(text.value.length, cur.value + 1);
      break;
    case "ok":
      close(true);
      break;
    default:
      insert(key.k);
  }
}

async function show(el: Field) {
  if (open.value) return;
  target = el;
  text.value = el.value ?? "";
  cur.value = text.value.length;
  label.value = el.getAttribute("aria-label") || el.placeholder || "Texte";
  shift.value = false;
  symbols.value = false;
  open.value = true;
  pushEscapable(entry);
  await nextTick();
  lastKey = root.value?.querySelector<HTMLElement>("[data-osk-first]") ?? null;
  focusFromInput(lastKey, { preventScroll: true });
  // A field that blurs itself leaves the focus on <body> (no focusin).
  for (const ms of [60, 200]) {
    window.setTimeout(() => {
      if (open.value && root.value && !root.value.contains(document.activeElement)) {
        focusFromInput(lastKey, { preventScroll: true });
      }
    }, ms);
  }
}

// While open the focus stays on the keys: the search field (or anything
// else) taking it back used to leave the controller typing nowhere.
let lastKey: HTMLElement | null = null;
function onFocusIn(e: FocusEvent) {
  if (!open.value || !root.value) return;
  const t = e.target as Node | null;
  if (t && root.value.contains(t)) {
    if (t instanceof HTMLElement) lastKey = t;
    return;
  }
  const back = lastKey?.isConnected ? lastKey : root.value.querySelector<HTMLElement>("[data-osk-first]");
  queueMicrotask(() => focusFromInput(back, { preventScroll: true }));
}

function close(submit: boolean) {
  if (!open.value) return;
  open.value = false;
  popEscapable(entry);
  const field = target;
  target = null;
  if (!field?.isConnected) return;
  focusFromInput(field, { preventScroll: true });
  try {
    field.setSelectionRange(cur.value, cur.value);
  } catch {
    // Some input types have no caret.
  }
  // OK = Enter in the field (forms submit, searches run).
  if (submit) {
    for (const type of ["keydown", "keyup"]) {
      field.dispatchEvent(new KeyboardEvent(type, { key: "Enter", code: "Enter", bubbles: true, cancelable: true }));
    }
  }
}

function onOpen(e: Event) {
  const el = (e as CustomEvent<Field>).detail;
  if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) void show(el);
}

function onButton(e: CustomEvent<{ name?: string }>) {
  if (!open.value) return;
  switch (e.detail?.name) {
    case "x":
      erase();
      break;
    case "y":
      insert(" ");
      break;
    case "lb":
      shift.value = !shift.value;
      break;
    case "rb":
      symbols.value = !symbols.value;
      break;
    case "start":
      close(true);
      break;
  }
}

onMounted(() => {
  window.addEventListener("aep-osk-open", onOpen);
  document.addEventListener("focusin", onFocusIn, true);
  window.addEventListener("gamepad:buttondown", onButton);
});
onUnmounted(() => {
  window.removeEventListener("aep-osk-open", onOpen);
  document.removeEventListener("focusin", onFocusIn, true);
  window.removeEventListener("gamepad:buttondown", onButton);
  if (open.value) popEscapable(entry);
});

</script>

<template>
  <Teleport to="body">
    <Transition name="aep-osk">
      <div v-if="open" id="aep-osk" ref="root" class="aep-osk" role="dialog" aria-modal="true" :aria-label="`Clavier : ${label}`">
        <div class="aep-osk__panel">
          <div class="aep-osk__field">
            <span class="aep-osk__label">{{ label }}</span>
            <span class="aep-osk__text">{{ text.slice(0, cur) }}<i class="aep-osk__caret" />{{ text.slice(cur) }}</span>
          </div>
          <div v-for="(row, r) in rows()" :key="r" class="aep-osk__row">
            <button
              v-for="(key, c) in row"
              :key="`${r}-${c}`"
              type="button"
              class="aep-osk__key"
              :class="{ 'aep-osk__key--fn': !!key.act, 'aep-osk__key--on': (key.act === 'shift' && shift) || (key.act === 'symbols' && symbols), 'aep-osk__key--ok': key.act === 'ok' }"
              :style="{ flexGrow: key.wide ?? 1 }"
              :data-osk-first="r === 1 && c === 0 ? '' : undefined"
              @click="press(key)"
            >
              {{ key.label ?? key.k }}
            </button>
          </div>
          <ConsoleHints inline />
        </div>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
.aep-osk {
  position: fixed;
  inset: auto 0 0 0;
  z-index: 2400;
  display: flex;
  justify-content: center;
  padding: 0 16px calc(16px + var(--r-safe-b, 0px));
  pointer-events: none;
}
.aep-osk__panel {
  pointer-events: auto;
  width: min(860px, 100%);
  padding: 16px;
  border-radius: var(--r-radius-card, 16px);
  background: linear-gradient(var(--r-color-panel, #100c1c), var(--r-color-panel, #100c1c)), var(--r-color-bg, #07070f);
  border: 1px solid var(--r-color-panel-border, rgba(255, 255, 255, 0.1));
  box-shadow: 0 -10px 40px rgba(0, 0, 0, 0.5);
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.aep-osk__field {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 10px 14px;
  margin-bottom: 4px;
  border-radius: 10px;
  background: var(--r-color-bg, #07070f);
  border: 1px solid var(--r-color-border, rgba(255, 255, 255, 0.08));
}
.aep-osk__label {
  font-size: 11px;
  text-transform: uppercase;
  letter-spacing: 0.06em;
  color: var(--r-color-fg-secondary, rgba(255, 255, 255, 0.6));
}
.aep-osk__text {
  min-height: 24px;
  font-size: 18px;
  color: var(--r-color-fg, #fff);
  white-space: pre;
  overflow: hidden;
  text-overflow: ellipsis;
}
.aep-osk__caret {
  display: inline-block;
  width: 2px;
  height: 20px;
  margin-left: 1px;
  vertical-align: -3px;
  background: var(--r-color-brand-primary, #8b5cf6);
  animation: aep-osk-blink 1s steps(1) infinite;
}
@keyframes aep-osk-blink {
  50% {
    opacity: 0;
  }
}
.aep-osk__row {
  display: flex;
  gap: 6px;
}
.aep-osk__key {
  flex: 1 1 0;
  min-width: 0;
  height: 44px;
  border-radius: 9px;
  border: 1px solid transparent;
  background: var(--r-color-surface, rgba(255, 255, 255, 0.07));
  color: var(--r-color-fg, #fff);
  font: 600 16px/1 var(--r-font-family-sans, system-ui, sans-serif);
  cursor: pointer;
  transition:
    background var(--r-motion-fast, 0.12s) ease,
    transform var(--r-motion-fast, 0.12s) ease;
}
.aep-osk__key--fn {
  font-size: 13px;
  color: var(--r-color-fg-secondary, rgba(255, 255, 255, 0.75));
}
.aep-osk__key--on {
  color: var(--r-color-fg, #fff);
  border-color: var(--r-color-brand-primary, #8b5cf6);
}
.aep-osk__key--ok {
  background: var(--r-color-brand-primary, #8b5cf6);
  color: #fff;
}
.aep-osk__key:hover {
  background: rgba(255, 255, 255, 0.14);
}
.aep-osk__key--ok:hover {
  background: var(--r-color-brand-primary, #8b5cf6);
}
.aep-osk__key:focus-visible {
  outline: 2px solid var(--r-color-brand-primary, #8b5cf6);
  outline-offset: 1px;
  background: rgba(255, 255, 255, 0.16);
  transform: scale(1.04);
}
.aep-osk-enter-active,
.aep-osk-leave-active {
  transition:
    opacity var(--r-motion-fast, 0.15s) ease,
    transform var(--r-motion-fast, 0.15s) ease;
}
.aep-osk-enter-from,
.aep-osk-leave-to {
  opacity: 0;
  transform: translateY(16px);
}
</style>
