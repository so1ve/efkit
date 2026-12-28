export type WasmSyncInitInput = BufferSource | WebAssembly.Module;

export interface WasmLoaderConfig {
  init: (opts: { module_or_path: string }) => Promise<unknown>;
  initSync: (opts: { module: WasmSyncInitInput }) => unknown;
  wasmUrl: string;
}

export interface WasmLoader {
  isReady(): boolean;
  initSync(module: WasmSyncInitInput): void;
  ensureReady(): Promise<void>;
}

/**
 * Creates a per-thread WASM instantiation guard for a single wasm-bindgen bundle.
 * Resets the in-flight promise on failure so transient network/load errors can recover on retry.
 */
export function createWasmLoader(config: WasmLoaderConfig): WasmLoader {
  let ready = false;
  let initPromise: Promise<void> | null = null;

  return {
    isReady(): boolean {
      return ready;
    },

    initSync(module: WasmSyncInitInput): void {
      if (ready) return;
      config.initSync({ module });
      ready = true;
    },

    async ensureReady(): Promise<void> {
      if (ready) return;
      if (!initPromise) {
        initPromise = (async () => {
          const moduleUrl = import.meta.env.DEV
            ? `${config.wasmUrl}${config.wasmUrl.includes("?") ? "&" : "?"}t=${Date.now()}`
            : config.wasmUrl;
          await config.init({ module_or_path: moduleUrl });
          ready = true;
        })().catch((err: unknown) => {
          initPromise = null;
          throw err;
        });
      }
      await initPromise;
    },
  };
}
