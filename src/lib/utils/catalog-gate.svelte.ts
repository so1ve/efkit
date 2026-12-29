import { browser } from "$app/env";
import { untrack } from "svelte";

export interface CatalogGate {
  readonly ready: boolean;
  readonly error: string | null;
  retry(): void;
}

export function useCatalogGate(
  isReady: () => boolean,
  load: () => Promise<unknown>,
): CatalogGate {
  let ready = $state(isReady());
  let error = $state<string | null>(null);
  let attempt = $state(0);

  $effect(() => {
    void attempt;
    if (untrack(isReady)) {
      ready = true;
      error = null;
      return;
    }
    if (!browser) return;

    let cancelled = false;
    ready = false;
    error = null;

    void untrack(load).then(
      () => {
        if (!cancelled) {
          ready = true;
        }
      },
      (err: unknown) => {
        if (!cancelled) {
          error = err instanceof Error ? err.message : "数据加载失败";
        }
      },
    );

    return () => {
      cancelled = true;
    };
  });

  return {
    get ready() {
      return ready;
    },
    get error() {
      return error;
    },
    retry() {
      attempt += 1;
    },
  };
}
