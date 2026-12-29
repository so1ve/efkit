import { PersistedState } from "runed";
import { toast } from "svelte-sonner";
import { createSubscriber } from "svelte/reactivity";

export interface JsonSerializer<T> {
  serialize: (value: T) => string;
  deserialize: (raw: string) => T;
}

export interface MemoizedStorageOptions<T> {
  label: string;
  fallback: () => T;
  sanitize: (raw: unknown) => T;
}

export interface SafeStorageOptions {
  onStorageUnavailable?: (error: unknown) => void;
  onWriteError?: (key: string, error: unknown) => void;
}

export interface SafeStorageState {
  readonly memoryFallback: boolean;
  readonly lastWriteError: unknown;
  clearLastWriteError(): void;
}

export interface SafeStorageWindowResult {
  window: (typeof globalThis & Window) | undefined;
  state: SafeStorageState;
}

export interface PersistedSliceOptions<T> {
  key: string;
  label: string;
  initial?: T;
  fallback: () => T;
  sanitize: (raw: unknown) => T;
  warnOnUnavailable?: boolean;
  onExternalChange?: (next: T) => void;
}

export interface PersistedSlice<T> {
  current: T;
  readonly isMemoryFallback: boolean;
  readonly lastPersistError: unknown;
  clearLastPersistError(): void;
}

function isSecurityStorageError(err: unknown): boolean {
  if (!err || typeof err !== "object") return false;
  const name = "name" in err ? String((err as { name?: unknown }).name ?? "") : "";
  return name === "SecurityError" || /security/i.test(name);
}

/**
 * Checks whether real `window.localStorage` can be read without throwing `SecurityError`.
 */
export function isRealLocalStorageAvailable(): boolean {
  if (typeof globalThis.window === "undefined") return false;
  try {
    const storage = globalThis.window.localStorage;
    if (!storage) return false;
    storage.getItem("__efkit_storage_probe__");
    return true;
  } catch {
    return false;
  }
}

/**
 * Wraps `window.localStorage` for `runed` `PersistedState` so:
 * - `SecurityError` during storage access or `getItem` cleanly degrades into a reactive in-memory store.
 * - Non-security write errors (e.g. `QuotaExceededError`) record `lastWriteError` and propagate to the caller
 *   instead of silently overwriting memory state with unpersisted values.
 * - Non-browser environments return `window: undefined` without synthesizing a fake `Window`.
 */
export function createSafeLocalStorageWindow(
  options?: SafeStorageOptions,
): SafeStorageWindowResult {
  const mem = new Map<string, string>();
  let memoryFallback = false;
  let notifiedUnavailable = false;
  let lastWriteError: unknown = null;

  const enterMemoryFallback = (err: unknown) => {
    memoryFallback = true;
    if (!notifiedUnavailable) {
      notifiedUnavailable = true;
      options?.onStorageUnavailable?.(err);
    }
  };

  const getRealStorage = (): Storage | null => {
    if (memoryFallback || typeof globalThis.window === "undefined") return null;
    try {
      return globalThis.window.localStorage ?? null;
    } catch (err) {
      enterMemoryFallback(err);
      return null;
    }
  };

  const safeStorage: Storage = {
    get length(): number {
      const real = getRealStorage();
      if (!real) return mem.size;
      try {
        return real.length;
      } catch (err) {
        enterMemoryFallback(err);
        return mem.size;
      }
    },
    clear(): void {
      mem.clear();
      const real = getRealStorage();
      if (!real) return;
      try {
        real.clear();
      } catch (err) {
        if (isSecurityStorageError(err)) enterMemoryFallback(err);
      }
    },
    key(index: number): string | null {
      const real = getRealStorage();
      if (!real) return [...mem.keys()][index] ?? null;
      try {
        return real.key(index);
      } catch (err) {
        enterMemoryFallback(err);
        return [...mem.keys()][index] ?? null;
      }
    },
    getItem(key: string): string | null {
      const real = getRealStorage();
      if (!real) return mem.get(key) ?? null;
      try {
        const val = real.getItem(key);
        if (val !== null) mem.set(key, val);
        return val;
      } catch (err) {
        enterMemoryFallback(err);
        return mem.get(key) ?? null;
      }
    },
    setItem(key: string, value: string): void {
      lastWriteError = null;
      const real = getRealStorage();
      if (!real) {
        mem.set(key, value);
        return;
      }
      try {
        real.setItem(key, value);
        mem.set(key, value);
      } catch (err) {
        if (isSecurityStorageError(err)) {
          enterMemoryFallback(err);
          mem.set(key, value);
          return;
        }
        lastWriteError = err;
        options?.onWriteError?.(key, err);
        throw err;
      }
    },
    removeItem(key: string): void {
      mem.delete(key);
      const real = getRealStorage();
      if (!real) return;
      try {
        real.removeItem(key);
      } catch (err) {
        if (isSecurityStorageError(err)) enterMemoryFallback(err);
      }
    },
  };

  const hostWindow =
    typeof globalThis.window !== "undefined" ? globalThis.window : undefined;

  const safeWindow = hostWindow
    ? new Proxy(hostWindow, {
        get(target, prop) {
          if (prop === "localStorage") return safeStorage;
          if (prop === "addEventListener") {
            return (
              type: string,
              listener: EventListenerOrEventListenerObject,
              opts?: boolean | AddEventListenerOptions,
            ) => {
              try {
                target.addEventListener?.(type, listener, opts);
              } catch {
                // Ignore restricted environments
              }
            };
          }
          if (prop === "removeEventListener") {
            return (
              type: string,
              listener: EventListenerOrEventListenerObject,
              opts?: boolean | AddEventListenerOptions,
            ) => {
              try {
                target.removeEventListener?.(type, listener, opts);
              } catch {
                // Ignore restricted environments
              }
            };
          }
          const value = Reflect.get(target, prop, target);
          return typeof value === "function" ? value.bind(target) : value;
        },
      })
    : undefined;

  return {
    window: safeWindow,
    state: {
      get memoryFallback() {
        return memoryFallback;
      },
      get lastWriteError() {
        return lastWriteError;
      },
      clearLastWriteError() {
        lastWriteError = null;
      },
    },
  };
}

/**
 * Memoized serializer for `runed` `PersistedState`:
 * - Avoids re-parsing JSON on repeated reactive reads when localStorage text is unchanged.
 * - Surfaces corrupted localStorage payloads via a non-intrusive warning toast instead of silently discarding data.
 */
export function createMemoizedJsonSerializer<T>(
  options: MemoizedStorageOptions<T>,
): JsonSerializer<T> {
  let lastRaw: string | null = null;
  let lastParsed: T | null = null;
  let warnedRaw: string | null = null;

  return {
    serialize(value: T): string {
      const json = JSON.stringify(value);
      lastRaw = json;
      lastParsed = value;
      return json;
    },
    deserialize(raw: string): T {
      if (raw === lastRaw && lastParsed !== null) {
        return lastParsed;
      }
      try {
        const parsed = JSON.parse(raw) as unknown;
        const sanitized = options.sanitize(parsed);
        lastRaw = raw;
        lastParsed = sanitized;
        return sanitized;
      } catch {
        if (typeof window !== "undefined" && warnedRaw !== raw) {
          warnedRaw = raw;
          toast.warning(`本地「${options.label}」存档损坏，已回退至默认配置`);
        }
        const fb = options.fallback();
        lastRaw = raw;
        lastParsed = fb;
        return fb;
      }
    },
  };
}

/**
 * Unified persisted reactive slice used by all efkit stores:
 * - In browser/window environments, backs state with `runed` `PersistedState`,
 *   memoized JSON sanitization, and `SecurityError`/`QuotaExceededError` tracking.
 * - In non-browser environments (SSR / pure Node unit tests), uses a reactive
 *   `createSubscriber` memory cell without synthesizing a fake `Window`.
 */
export function createPersistedSlice<T>(
  options: PersistedSliceOptions<T>,
): PersistedSlice<T> {
  const initialValue = options.initial !== undefined ? options.initial : options.fallback();
  const warnOnUnavailable = options.warnOnUnavailable !== false;

  const storage = createSafeLocalStorageWindow({
    onStorageUnavailable: () => {
      if (warnOnUnavailable && typeof window !== "undefined") {
        toast.warning(
          `本地存储不可用，${options.label}已切换为仅内存模式（刷新后不保留）`,
          { id: "efkit-storage-unavailable" },
        );
      }
    },
  });

  if (storage.window) {
    const onExternalChange = options.onExternalChange;
    const persistedStorageListeners = new Set<EventListenerOrEventListenerObject>();

    const persistedWindow = onExternalChange
      ? new Proxy(storage.window, {
          get(target, prop) {
            if (prop === "addEventListener") {
              return (
                type: string,
                listener: EventListenerOrEventListenerObject,
                opts?: boolean | AddEventListenerOptions,
              ) => {
                if (type === "storage") {
                  persistedStorageListeners.add(listener);
                  return;
                }
                target.addEventListener(type, listener, opts);
              };
            }
            if (prop === "removeEventListener") {
              return (
                type: string,
                listener: EventListenerOrEventListenerObject,
                opts?: boolean | AddEventListenerOptions,
              ) => {
                if (type === "storage") {
                  persistedStorageListeners.delete(listener);
                  return;
                }
                target.removeEventListener(type, listener, opts);
              };
            }
            return Reflect.get(target, prop, target);
          },
        })
      : storage.window;

    const persisted = new PersistedState<T>(options.key, initialValue, {
      window: persistedWindow,
      serializer: createMemoizedJsonSerializer<T>({
        label: options.label,
        fallback: options.fallback,
        sanitize: options.sanitize,
      }),
    });

    if (onExternalChange) {
      const handleStorage = (rawEvent: Event) => {
        if (storage.state.memoryFallback) return;
        const event = rawEvent as StorageEvent;
        if (event.key !== null && event.key !== options.key) return;
        if (event.storageArea != null) {
          let realStorage: Storage | undefined;
          try {
            realStorage = globalThis.window?.localStorage;
          } catch {
            return;
          }
          if (
            event.storageArea !== realStorage &&
            event.storageArea !== storage.window?.localStorage
          ) {
            return;
          }
        }
        for (const listener of [...persistedStorageListeners]) {
          if (typeof listener === "function") {
            listener.call(persistedWindow, event);
          } else {
            listener.handleEvent(event);
          }
        }
        onExternalChange(persisted.current);
      };
      storage.window.addEventListener("storage", handleStorage);
    }

    return {
      get current(): T {
        return persisted.current;
      },
      set current(value: T) {
        persisted.current = value;
      },
      get isMemoryFallback(): boolean {
        return storage.state.memoryFallback;
      },
      get lastPersistError(): unknown {
        return storage.state.lastWriteError;
      },
      clearLastPersistError(): void {
        storage.state.clearLastWriteError();
      },
    };
  }

  let value = initialValue;
  let notify: (() => void) | undefined;
  const subscribe = createSubscriber((update) => {
    notify = update;
    return () => {
      notify = undefined;
    };
  });

  return {
    get current(): T {
      subscribe();
      return value;
    },
    set current(next: T) {
      value = next;
      notify?.();
    },
    get isMemoryFallback(): boolean {
      return false;
    },
    get lastPersistError(): unknown {
      return null;
    },
    clearLastPersistError(): void {
      // No-op in memory-only mode
    },
  };
}
