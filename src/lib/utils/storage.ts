import { toast } from "svelte-sonner";

export interface JsonSerializer<T> {
  serialize: (value: T) => string;
  deserialize: (raw: string) => T;
}

export interface MemoizedStorageOptions<T> {
  label: string;
  fallback: () => T;
  sanitize: (raw: unknown) => T;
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
