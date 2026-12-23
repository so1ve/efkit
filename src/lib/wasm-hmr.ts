export const WASM_HMR_EVENT = "efkit:wasm-updated";

export interface WasmHmrPayload {
  version: number;
}

/**
 * Subscribes to Vite dev-only WASM hot reload notifications and automatically
 * cleans up when the calling module is disposed during normal TS HMR.
 */
export function registerWasmHotReload(
  hot: ImportMeta["hot"],
  handler: (payload: WasmHmrPayload) => void,
): void {
  if (!hot) return;
  const listener = (data: unknown) => {
    const rawVersion =
      typeof data === "object" && data !== null && "version" in data
        ? Number((data as { version: unknown }).version)
        : NaN;
    handler({
      version: Number.isFinite(rawVersion) && rawVersion > 0 ? rawVersion : Date.now(),
    });
  };
  hot.on(WASM_HMR_EVENT, listener);
  hot.dispose(() => {
    hot.off(WASM_HMR_EVENT, listener);
  });
}
