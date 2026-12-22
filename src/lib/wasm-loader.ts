import init, { initSync, type SyncInitInput } from "#lib/wasm/endfield_solver.js";
import wasmUrl from "#lib/wasm/endfield_solver_bg.wasm?url";

let wasmReady = false;
let initPromise: Promise<void> | null = null;
let compiledModule: WebAssembly.Module | null = null;

export function isWasmReady(): boolean {
  return wasmReady;
}

export function getCompiledWasmModule(): WebAssembly.Module | null {
  return compiledModule;
}

export function initWasmSync(module: SyncInitInput): void {
  if (module instanceof WebAssembly.Module) {
    compiledModule = module;
  }
  if (wasmReady) return;
  initSync({ module });
  wasmReady = true;
}

/**
 * Compiles & instantiates the unified endfield_solver WASM module once per thread.
 * Resets `initPromise` on failure so transient network/load errors can recover on retry.
 */
export async function ensureWasmReady(
  precompiled?: WebAssembly.Module,
): Promise<void> {
  if (wasmReady) return;
  if (precompiled) {
    initWasmSync(precompiled);
    return;
  }
  if (!initPromise) {
    initPromise = (async () => {
      if (typeof fetch === "function" && typeof WebAssembly !== "undefined") {
        const mod =
          typeof WebAssembly.compileStreaming === "function"
            ? await WebAssembly.compileStreaming(fetch(wasmUrl)).catch(async () =>
                WebAssembly.compile(await (await fetch(wasmUrl)).arrayBuffer()),
              )
            : await WebAssembly.compile(await (await fetch(wasmUrl)).arrayBuffer());
        compiledModule = mod;
        initSync({ module: mod });
        wasmReady = true;
        return;
      }
      await init({ module_or_path: wasmUrl });
      wasmReady = true;
    })().catch((err: unknown) => {
      initPromise = null;
      throw err;
    });
  }
  await initPromise;
}
