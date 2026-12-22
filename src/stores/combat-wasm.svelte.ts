import { ensureCombatWasmReady, isCombatWasmReady } from "#lib/combat";

let ready = $state(isCombatWasmReady());
let error = $state<string | null>(null);

export const combatWasm = {
  get ready() {
    return ready;
  },
  get error() {
    return error;
  },
  ensureReady(): void {
    if (typeof window === "undefined" || ready) return;
    ensureCombatWasmReady()
      .then(() => {
        ready = true;
        error = null;
      })
      .catch((e) => {
        error = e instanceof Error ? e.message : String(e);
      });
  },
};
