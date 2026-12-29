import { sanitizeInventoryMap } from "#lib/domains/inventory";
import { getPlannerCatalog, isPlannerCatalogLoaded } from "#lib/domains/planner/catalog";
import { createReversibleSlice } from "#lib/utils/history.svelte";
import { appHistory, type TxId } from "./history.svelte";

function normalizeInventoryCount(itemId: string, rawCount: number): number {
  if (!Number.isFinite(rawCount) || rawCount <= 0) return 0;
  return itemId === "item_gold"
    ? Math.max(0, Math.round(rawCount * 10) / 10)
    : Math.max(0, Math.round(rawCount));
}

function itemLabelFor(itemId: string): string | null {
  if (!isPlannerCatalogLoaded()) return null;
  return getPlannerCatalog().items[itemId]?.name ?? null;
}

class InventoryStore {
  private readonly slice = createReversibleSlice<Record<string, number>>(appHistory, {
    key: "efkit:inventory",
    label: "材料仓库",
    fallback: () => ({}),
    sanitize: sanitizeInventoryMap,
  });

  readonly trackedCount = $derived(Object.keys(this.slice.current).length);

  get isMemoryFallback(): boolean {
    return this.slice.isMemoryFallback;
  }

  get lastPersistError(): unknown {
    return this.slice.lastPersistError;
  }

  clearLastPersistError(): void {
    this.slice.clearLastPersistError();
  }

  get items(): Record<string, number> {
    return this.slice.current;
  }

  getCount(itemId: string): number {
    return this.slice.current[itemId] ?? 0;
  }

  setCount(itemId: string, rawCount: number): TxId | null {
    const count = normalizeInventoryCount(itemId, rawCount);
    const prev = this.slice.current[itemId] ?? 0;
    if (count === prev) return null;
    const itemName = itemLabelFor(itemId);
    const label = itemName ? `调整「${itemName}」库存` : "调整材料库存";
    return this.slice.update(
      (draft) => {
        if (count <= 0) {
          delete draft[itemId];
        } else {
          draft[itemId] = count;
        }
        return draft;
      },
      {
        label,
        mergeKey: `inventory:${itemId}`,
      },
    );
  }

  patchCounts(
    updates: Readonly<Record<string, number>>,
    label = "更新材料库存",
  ): TxId | null {
    return this.slice.update(
      (draft) => {
        for (const [itemId, rawCount] of Object.entries(updates)) {
          const count = normalizeInventoryCount(itemId, rawCount);
          if (count <= 0) {
            delete draft[itemId];
          } else {
            draft[itemId] = count;
          }
        }
        return draft;
      },
      { label },
    );
  }

  replaceAll(next: Record<string, number>, label?: string): TxId | null {
    const resolvedLabel =
      label ?? (Object.keys(next).length === 0 ? "清空材料库存" : "替换材料库存");
    return this.slice.update(next, { label: resolvedLabel });
  }
}

export const inventoryStore = new InventoryStore();
