import { sanitizeInventoryMap } from "#lib/domains/inventory";
import { snapshotClone } from "#lib/utils/snapshot.svelte";
import { createPersistedSlice } from "#lib/utils/storage";

const HISTORY_CAPACITY = 40;

function normalizeInventoryCount(itemId: string, rawCount: number): number {
  if (!Number.isFinite(rawCount) || rawCount <= 0) return 0;
  return itemId === "item_gold"
    ? Math.max(0, Math.round(rawCount * 10) / 10)
    : Math.max(0, Math.round(rawCount));
}

class InventoryStore {
  private readonly persisted = createPersistedSlice<Record<string, number>>({
    key: "efkit:inventory",
    label: "材料仓库",
    fallback: () => ({}),
    sanitize: sanitizeInventoryMap,
  });

  private undoStack = $state.raw<Record<string, number>[]>([]);
  private redoStack = $state.raw<Record<string, number>[]>([]);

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

  get canUndo(): boolean {
    return this.undoStack.length > 0;
  }

  get canRedo(): boolean {
    return this.redoStack.length > 0;
  }

  private pushUndo(): void {
    const snap = snapshotClone(this.persisted.current);
    const next = [...this.undoStack, snap];
    this.undoStack =
      next.length > HISTORY_CAPACITY ? next.slice(next.length - HISTORY_CAPACITY) : next;
    this.redoStack = [];
  }

  undo(): void {
    if (this.undoStack.length === 0) return;
    const prev = this.undoStack[this.undoStack.length - 1];
    this.undoStack = this.undoStack.slice(0, -1);
    this.redoStack = [...this.redoStack, snapshotClone(this.persisted.current)];
    this.persisted.current = sanitizeInventoryMap(prev);
  }

  redo(): void {
    if (this.redoStack.length === 0) return;
    const next = this.redoStack[this.redoStack.length - 1];
    this.redoStack = this.redoStack.slice(0, -1);
    this.undoStack = [...this.undoStack, snapshotClone(this.persisted.current)];
    this.persisted.current = sanitizeInventoryMap(next);
  }

  getCount(itemId: string): number {
    return this.persisted.current[itemId] ?? 0;
  }

  setCount(itemId: string, rawCount: number): void {
    const count = normalizeInventoryCount(itemId, rawCount);
    const prev = this.persisted.current[itemId] ?? 0;
    if (count === prev) return;
    this.pushUndo();
    const cur = { ...snapshotClone(this.persisted.current) };
    if (count <= 0) {
      delete cur[itemId];
    } else {
      cur[itemId] = count;
    }
    this.persisted.current = cur;
  }

  patchCounts(updates: Readonly<Record<string, number>>, recordHistory = true): void {
    if (recordHistory) this.pushUndo();
    const cur = { ...snapshotClone(this.persisted.current) };
    for (const [itemId, rawCount] of Object.entries(updates)) {
      const count = normalizeInventoryCount(itemId, rawCount);
      if (count <= 0) {
        delete cur[itemId];
      } else {
        cur[itemId] = count;
      }
    }
    this.persisted.current = cur;
  }

  replaceAll(next: Record<string, number>, recordHistory = false): void {
    if (recordHistory) {
      this.pushUndo();
    } else {
      this.undoStack = [];
      this.redoStack = [];
    }
    this.persisted.current = sanitizeInventoryMap(next);
  }
}

export const inventoryStore = new InventoryStore();
