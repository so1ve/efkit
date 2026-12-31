const FORBIDDEN_RECORD_KEYS = new Set(["__proto__", "prototype", "constructor"]);

export function isPlainObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function isSafeRecordKey(key: string): boolean {
  return (
    key.length > 0 &&
    !FORBIDDEN_RECORD_KEYS.has(key) &&
    !Object.hasOwn(Object.prototype, key)
  );
}

/**
 * Loads a dynamically imported JSON module and returns its payload typed as `T`,
 * avoiding repetitive double casts in catalog loaders.
 */
export async function loadJsonModule<T>(
  loader: () => Promise<unknown>,
): Promise<T> {
  const mod = await loader();
  if (mod && typeof mod === "object" && "default" in mod) {
    return (mod as { default: T }).default;
  }
  return mod as T;
}

export interface LazyCatalog<T> {
  ensure(): Promise<T>;
  isLoaded(): boolean;
  get(): T;
  peek(): T | null;
}

/**
 * Deduplicates lazy singleton JSON catalog loading with in-flight promise sharing
 * and automatic retry recovery after transient load failures.
 */
export function createLazyCatalog<T>(
  loader: () => Promise<T>,
  notLoadedMessage: string,
): LazyCatalog<T> {
  let cached: T | null = null;
  let pending: Promise<T> | null = null;

  return {
    ensure(): Promise<T> {
      if (cached !== null) return Promise.resolve(cached);
      if (!pending) {
        pending = loader()
          .then((value) => {
            cached = value;
            return value;
          })
          .catch((err: unknown) => {
            pending = null;
            throw err;
          });
      }
      return pending;
    },
    isLoaded(): boolean {
      return cached !== null;
    },
    get(): T {
      if (cached === null) {
        throw new Error(notLoadedMessage);
      }
      return cached;
    },
    peek(): T | null {
      return cached;
    },
  };
}
