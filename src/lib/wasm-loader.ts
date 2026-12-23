import init, { initSync, type SyncInitInput } from "#lib/wasm/endfield_solver.js";
import wasmUrl from "#lib/wasm/endfield_solver_bg.wasm?url";

let wasmReady = false;
let initPromise: Promise<void> | null = null;

export function isWasmReady(): boolean {
  return wasmReady;
}

export function initWasmSync(module: SyncInitInput): void {
  if (wasmReady) return;
  initSync({ module });
  wasmReady = true;
}

/**
 * Instantiates the unified endfield_solver WASM module once per thread.
 * Resets `initPromise` on failure so transient network/load errors can recover on retry.
 */
export async function ensureWasmReady(): Promise<void> {
  if (wasmReady) return;
  if (!initPromise) {
    initPromise = (async () => {
      const moduleUrl = import.meta.env.DEV
        ? `${wasmUrl}${wasmUrl.includes("?") ? "&" : "?"}t=${Date.now()}`
        : wasmUrl;
      await init({ module_or_path: moduleUrl });
      wasmReady = true;
    })().catch((err: unknown) => {
      initPromise = null;
      throw err;
    });
  }
  await initPromise;
}
