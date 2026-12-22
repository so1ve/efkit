import { snapshotClone } from "#lib/utils/snapshot.svelte";
import { PersistedState } from "runed";
import { sanitizeInventoryMap } from "#lib/domains/archive";
import { createMemoizedJsonSerializer } from "#lib/utils/storage";

class InventoryStore {
  private readonly persisted = new PersistedState<Record<string, number>>(
    "efkit:inventory",
    {},
    {
      serializer: createMemoizedJsonSerializer<Record<string, number>>({
        label: "材料仓库",
        fallback: () => ({}),
        sanitize: sanitizeInventoryMap,
      }),
    },
  );

  get items(): Record<string, number> {
    return this.persisted.current;
  }

  get trackedCount(): number {
    return Object.keys(this.persisted.current).length;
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

  adjustCount(itemId: string, delta: number): void {
    this.setCount(itemId, this.getCount(itemId) + delta);
  }

  deductItems(costs: Record<string, number>): void {
    const cur = { ...snapshotClone(this.persisted.current) };
    for (const [itemId, amount] of Object.entries(costs)) {
      if (amount <= 0) continue;
      const rem = Math.max(0, Math.round(((cur[itemId] ?? 0) - amount) * 10) / 10);
      if (rem <= 0) delete cur[itemId];
      else cur[itemId] = rem;
    }
    this.persisted.current = cur;
  }

  replaceAll(next: Record<string, number>): void {
    this.persisted.current = sanitizeInventoryMap(next);
  }
}

export const inventoryStore = new InventoryStore();
