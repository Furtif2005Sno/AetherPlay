// AetherPlay: keeps what the interface shows in step with RomM without
// restarting the app: a game's record (saves included) is read again when a
// save moved, when the game ends, when the server comes back, and regularly
// while its page is open.
import { onScopeDispose } from "vue";
import type { Router } from "vue-router";
import { onNativeLaunchState } from "@/services/native";
import { useRomSync } from "@/v2/composables/useRomSync";

const REFRESH_MS = 90_000;

function openRomId(router: Router): number | null {
  const match = router.currentRoute.value.path.match(/^\/rom\/(\d+)/);
  return match ? Number(match[1]) : null;
}

export function installLiveSync(router: Router): void {
  const { refetchRom } = useRomSync();
  const later = (romId: number, ms = 1500) => window.setTimeout(() => void refetchRom(romId), ms);

  const unsubscribe = onNativeLaunchState((state) => {
    // RomM has the new save (or the game ended): its record changed.
    if (state.status === "sync" || state.status === "exited") later(state.romId);
  });

  const refreshOpen = () => {
    const id = openRomId(router);
    if (id !== null && document.visibilityState === "visible") void refetchRom(id);
  };
  const timer = window.setInterval(refreshOpen, REFRESH_MS);
  const onServer = (e: Event) => {
    if ((e as CustomEvent<boolean>).detail) refreshOpen();
  };
  const onVisible = () => document.visibilityState === "visible" && refreshOpen();
  window.addEventListener("aep-server-status", onServer);
  document.addEventListener("visibilitychange", onVisible);

  onScopeDispose(() => {
    unsubscribe();
    clearInterval(timer);
    window.removeEventListener("aep-server-status", onServer);
    document.removeEventListener("visibilitychange", onVisible);
  });
}
