import { sanitizeInventoryMap } from "#lib/domains/archive";
import { snapshotClone } from "#lib/utils/snapshot.svelte";
import { createPersistedSlice } from "#lib/utils/storage";

class InventoryStore {
  private readonly persisted = createPersistedSlice<Record<string, number>>({
    key: "efkit:inventory",
    label: "材料仓库",
    fallback: () => ({}),
    sanitize: sanitizeInventoryMap,
  });

  readonly trackedCount = $derived(Object.keys(this.persisted.current).length);

  get isMemoryFallback(): boolean {
    return this.persisted.isMemoryFallback;
  }

  get lastPersistError(): unknown {
    return this.persisted.lastPersistError;
  }

  clearLastPersistError(): void {
    this.persisted.clearLastPersistError();
  }

  get items(): Record<string, number> {
    return this.persisted.current;
  }

  getCount(itemId: string): number {
    return this.persisted.current[itemId] ?? 0;
  }

  setCount(itemId: string, rawCount: number): void {
    const cur = { ...snapshotClone(this.persisted.current) };
    const count = Math.max(0, Math.round(rawCount * 10) / 10);
    if (count <= 0) {
      delete cur[itemId];
    } else {
      cur[itemId] = count;
    }
    this.persisted.current = cur;
  }

  patchCounts(updates: Readonly<Record<string, number>>): void {
    const cur = { ...snapshotClone(this.persisted.current) };
    for (const [itemId, rawCount] of Object.entries(updates)) {
      const count = Math.max(0, Math.round(rawCount * 10) / 10);
      if (count <= 0) {
        delete cur[itemId];
      } else {
        cur[itemId] = count;
      }
    }
    this.persisted.current = cur;
  }

  replaceAll(next: Record<string, number>): void {
    this.persisted.current = sanitizeInventoryMap(next);
  }
}

export const inventoryStore = new InventoryStore();
