// AetherPlay: the controller never loses the focus.
//
// RomM's pad navigation moves focus from the focused element, so a focus
// that fell on <body> (the focused card re-rendered, a dialog closed, a page
// changed under it) left the D-pad dead until a mouse click. Here:
//   * recoverFocus(): puts the focus back on something sensible: the last
//     focused control if it is still there, else the first visible control
//     of the open dialog / of the page;
//   * going back to a page focuses again what was focused there (by link
//     target or label), as on a console;
//   * after any navigation with the pad, a page left without focus gets one.
import type { Router } from "vue-router";
import { useInputModality } from "@/v2/composables/useInputModality";
import { topEscapablePanel } from "@/v2/lib/overlays/RDialog/escapeStack";
import { focusFromInput } from "@/v2/utils/autofocus";
import { FOCUSABLE_SELECTOR } from "@/v2/utils/spatialNav";

let last: HTMLElement | null = null;

function usable(el: Element | null): el is HTMLElement {
  if (!(el instanceof HTMLElement) || !el.isConnected) return false;
  if (el.closest("[inert], [aria-hidden='true']")) return false;
  if ((el as HTMLButtonElement).disabled) return false;
  const r = el.getBoundingClientRect();
  if (r.width === 0 || r.height === 0) return false;
  return getComputedStyle(el).visibility !== "hidden";
}

function inView(el: HTMLElement): boolean {
  const r = el.getBoundingClientRect();
  return r.bottom > 0 && r.top < window.innerHeight && r.right > 0 && r.left < window.innerWidth;
}

/** Where the controller may go: the open dialog, else the page. */
export function focusScope(): HTMLElement {
  const update = document.getElementById("aep-update");
  if (update) return update;
  return topEscapablePanel() ?? (document.getElementById("r-v2-main") || document.body);
}

/** True when the focus is lost (on <body>, gone, or outside the open dialog). */
export function focusLost(): boolean {
  const active = document.activeElement;
  if (!usable(active) || active === document.body) return true;
  const scope = focusScope();
  // The page scope also covers the top bar (outside <main>).
  if (scope.id === "r-v2-main") return false;
  return !scope.contains(active);
}

/** Focuses a sensible control in the current scope; returns it. */
export function recoverFocus(): HTMLElement | null {
  const scope = focusScope();
  const pick = (): HTMLElement | null => {
    if (last && usable(last) && scope.contains(last) && inView(last)) return last;
    const all = Array.from(scope.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR)).filter(usable);
    return (
      all.find((el) => el.matches("[autofocus], [data-autofocus]")) ??
      all.find(inView) ??
      all[0] ??
      // Page without controls of its own: the top bar.
      (scope.id === "r-v2-main"
        ? Array.from(document.querySelectorAll<HTMLElement>(`.r-v2-nav ${FOCUSABLE_SELECTOR}`)).find(usable) ?? null
        : null)
    );
  };
  const el = pick();
  if (el) {
    focusFromInput(el, { preventScroll: true });
    if (!inView(el)) el.scrollIntoView({ block: "center", behavior: "smooth" });
  }
  return el;
}

/** A stable description of `el`, to find it again after a page change. */
function keyOf(el: HTMLElement): string | null {
  const link = el.closest("a[href]")?.getAttribute("href");
  if (link) return `href:${link}`;
  const label = el.getAttribute("aria-label") || el.textContent?.trim().slice(0, 60);
  return label ? `label:${el.tagName}:${label}` : null;
}

function findByKey(key: string): HTMLElement | null {
  const main = document.getElementById("r-v2-main") ?? document.body;
  if (key.startsWith("href:")) {
    const href = key.slice(5);
    return Array.from(main.querySelectorAll<HTMLElement>("a[href]")).find((a) => a.getAttribute("href") === href) ?? null;
  }
  const [, tag, label] = key.match(/^label:([^:]+):(.*)$/s) ?? [];
  if (!tag) return null;
  return (
    Array.from(main.querySelectorAll<HTMLElement>(tag)).find(
      (el) => (el.getAttribute("aria-label") || el.textContent?.trim().slice(0, 60)) === label,
    ) ?? null
  );
}

let installed = false;

export function installFocusGuard(router: Router): () => void {
  if (installed) return () => {};
  installed = true;
  const { modality } = useInputModality();
  const saved = new Map<string, string>();
  let popped = false;
  const timers: number[] = [];

  const onFocusIn = (e: FocusEvent) => {
    if (e.target instanceof HTMLElement && e.target !== document.body) last = e.target;
  };
  const onPop = () => (popped = true);
  document.addEventListener("focusin", onFocusIn, true);
  window.addEventListener("popstate", onPop);

  const offBefore = router.beforeEach((_to, from) => {
    const active = document.activeElement;
    if (active instanceof HTMLElement && active !== document.body) {
      const key = keyOf(active);
      if (key) saved.set(from.fullPath, key);
    }
  });
  const offAfter = router.afterEach((to) => {
    const back = popped;
    popped = false;
    timers.splice(0).forEach(clearTimeout);
    if (modality.value !== "pad" && modality.value !== "key") return;
    const key = back ? saved.get(to.fullPath) : undefined;
    // The page fills in over a few hundred milliseconds (lists, covers).
    let tries = 0;
    const attempt = () => {
      tries++;
      if (key) {
        const el = findByKey(key);
        if (el && usable(el)) {
          focusFromInput(el, { preventScroll: true });
          el.scrollIntoView({ block: "center", inline: "center" });
          return;
        }
      } else if (!focusLost()) return;
      if (tries < 12) timers.push(window.setTimeout(attempt, 120));
      else if (focusLost()) recoverFocus();
    };
    timers.push(window.setTimeout(attempt, 80));
  });

  return () => {
    installed = false;
    document.removeEventListener("focusin", onFocusIn, true);
    window.removeEventListener("popstate", onPop);
    offBefore();
    offAfter();
    timers.forEach(clearTimeout);
  };
}
