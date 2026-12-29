import { jsonValuesEqual } from "#lib/utils/json-equal";
import { snapshotClone } from "#lib/utils/snapshot.svelte";
import {
  createPersistedSlice,
  type PersistedSliceOptions,
} from "#lib/utils/storage";

export type TxId = number;

export type WriteReason = "edit" | "undo" | "redo" | "silent" | "external";

export interface TransactionMeta {
  label: string;
  route?: string;
  mergeKey?: string;
  mergeWindowMs?: number;
}

export interface HistoryEntryInfo {
  readonly id: TxId;
  readonly label: string;
  readonly route?: string;
  readonly timestamp: number;
}

export interface ReversibleChange {
  target?: object;
  readonly isNoop?: boolean;
  apply(): void;
  revert(): void;
  coalesce?(next: ReversibleChange): ReversibleChange | null;
}

export type UndoByIdResult =
  | { status: "undone"; entry: HistoryEntryInfo }
  | { status: "stale" }
  | { status: "empty" };

export type RedoByIdResult =
  | { status: "redone"; entry: HistoryEntryInfo }
  | { status: "stale" }
  | { status: "empty" };

export interface HistoryEngineOptions {
  limit?: number;
  defaultRoute?: () => string | undefined;
  now?: () => number;
}

export interface ReversibleSliceOptions<T> extends PersistedSliceOptions<T> {
  defaultLabel?: string;
  onAfterWrite?: (next: T, prev: T, reason: WriteReason) => void;
}

export interface ReversibleSlice<T> {
  readonly current: T;
  readonly isMemoryFallback: boolean;
  readonly lastPersistError: unknown;
  clearLastPersistError(): void;
  update(
    nextOrUpdater: T | ((draft: T) => T),
    meta?: TransactionMeta,
  ): TxId | null;
  setSilent(nextOrUpdater: T | ((draft: T) => T)): boolean;
}

export interface ReversibleAtomOptions<T> {
  sanitize?: (raw: T) => T;
  defaultLabel?: string;
  onAfterWrite?: (next: T, prev: T, reason: WriteReason) => void;
}

export interface ReversibleAtom<T> {
  readonly current: T;
  update(
    nextOrUpdater: T | ((draft: T) => T),
    meta?: TransactionMeta,
  ): TxId | null;
  setSilent(nextOrUpdater: T | ((draft: T) => T)): boolean;
}

interface HistoryEntry {
  readonly id: TxId;
  readonly label: string;
  readonly route: string | undefined;
  readonly timestamp: number;
  readonly mergeKey: string | undefined;
  readonly changes: readonly ReversibleChange[];
}

const DEFAULT_HISTORY_LIMIT = 60;
const DEFAULT_MERGE_WINDOW_MS = 600;
const DEFAULT_CHANGE_LABEL = "修改";

function toEntryInfo(entry: HistoryEntry): HistoryEntryInfo {
  return entry.route !== undefined
    ? {
        id: entry.id,
        label: entry.label,
        route: entry.route,
        timestamp: entry.timestamp,
      }
    : {
        id: entry.id,
        label: entry.label,
        timestamp: entry.timestamp,
      };
}

function coalesceChanges(
  existing: readonly ReversibleChange[],
  incoming: readonly ReversibleChange[],
): ReversibleChange[] {
  const merged = [...existing];
  for (const next of incoming) {
    if (next.isNoop) continue;
    let coalesced = false;
    if (next.target !== undefined) {
      for (let i = merged.length - 1; i >= 0; i--) {
        const prev = merged[i]!;
        if (prev.target === next.target && typeof prev.coalesce === "function") {
          const combined = prev.coalesce(next);
          if (combined !== null) {
            if (combined.isNoop) {
              merged.splice(i, 1);
            } else {
              merged[i] = combined;
            }
            coalesced = true;
            break;
          }
        }
      }
    }
    if (!coalesced) {
      merged.push(next);
    }
  }
  return merged;
}

export class HistoryEngine {
  private readonly limit: number;
  private readonly defaultRoute?: () => string | undefined;
  private readonly now: () => number;

  private undoStack = $state.raw<readonly HistoryEntry[]>([]);
  private redoStack = $state.raw<readonly HistoryEntry[]>([]);
  private replaying = $state(false);
  private txDepth = $state(0);

  private nextId = 1;
  private activeMeta: TransactionMeta | null = null;
  private activeChanges: ReversibleChange[] = [];

  readonly canUndo = $derived(this.undoStack.length > 0);
  readonly canRedo = $derived(this.redoStack.length > 0);
  readonly undoCount = $derived(this.undoStack.length);
  readonly redoCount = $derived(this.redoStack.length);
  readonly undoEntry: HistoryEntryInfo | null = $derived(
    this.undoStack.length > 0
      ? toEntryInfo(this.undoStack[this.undoStack.length - 1]!)
      : null,
  );
  readonly redoEntry: HistoryEntryInfo | null = $derived(
    this.redoStack.length > 0
      ? toEntryInfo(this.redoStack[this.redoStack.length - 1]!)
      : null,
  );
  readonly isReplaying = $derived(this.replaying);
  readonly inTransaction = $derived(this.txDepth > 0);

  constructor(options?: HistoryEngineOptions) {
    this.limit =
      options?.limit !== undefined && Number.isFinite(options.limit)
        ? Math.max(0, Math.floor(options.limit))
        : DEFAULT_HISTORY_LIMIT;
    this.defaultRoute = options?.defaultRoute;
    this.now = options?.now ?? (() => Date.now());
  }

  private rollbackChanges(changes: readonly ReversibleChange[]): void {
    if (changes.length === 0) return;
    this.replaying = true;
    try {
      for (let i = changes.length - 1; i >= 0; i--) {
        changes[i]!.revert();
      }
    } finally {
      this.replaying = false;
    }
  }

  private commitChanges(
    meta: TransactionMeta,
    rawChanges: readonly ReversibleChange[],
  ): TxId | null {
    const coalescedIncoming = coalesceChanges([], rawChanges);
    if (coalescedIncoming.length === 0) {
      return null;
    }

    const timestamp = this.now();
    const route = meta.route !== undefined ? meta.route : this.defaultRoute?.();
    const mergeKey = meta.mergeKey;
    const mergeWindowMs = meta.mergeWindowMs ?? DEFAULT_MERGE_WINDOW_MS;

    if (mergeKey !== undefined && this.undoStack.length > 0) {
      const top = this.undoStack[this.undoStack.length - 1]!;
      const elapsed = timestamp - top.timestamp;
      if (
        top.mergeKey === mergeKey &&
        top.route === route &&
        elapsed >= 0 &&
        elapsed <= mergeWindowMs
      ) {
        const mergedChanges = coalesceChanges(top.changes, coalescedIncoming);
        if (mergedChanges.length === 0) {
          this.undoStack = this.undoStack.slice(0, -1);
          this.redoStack = [];
          return null;
        }
        const mergedEntry: HistoryEntry = {
          id: top.id,
          label: meta.label,
          route,
          timestamp,
          mergeKey,
          changes: mergedChanges,
        };
        this.undoStack = [...this.undoStack.slice(0, -1), mergedEntry];
        this.redoStack = [];
        return top.id;
      }
    }

    const id = this.nextId++;
    const entry: HistoryEntry = {
      id,
      label: meta.label,
      route,
      timestamp,
      mergeKey,
      changes: coalescedIncoming,
    };

    if (this.limit <= 0) {
      this.undoStack = [];
      this.redoStack = [];
      return id;
    }

    const nextUndo = [...this.undoStack, entry];
    this.undoStack =
      nextUndo.length > this.limit
        ? nextUndo.slice(nextUndo.length - this.limit)
        : nextUndo;
    this.redoStack = [];
    return id;
  }

  transaction(meta: TransactionMeta, fn: () => void): TxId | null {
    if (this.replaying) {
      fn();
      return null;
    }

    const isOutermost = this.txDepth === 0;
    if (isOutermost) {
      this.activeMeta = meta;
      this.activeChanges = [];
    }
    const startIndex = this.activeChanges.length;
    this.txDepth += 1;

    try {
      fn();
    } catch (err) {
      const toRollback = this.activeChanges.splice(startIndex);
      this.txDepth -= 1;
      if (isOutermost) {
        this.activeMeta = null;
        this.activeChanges = [];
      }
      this.rollbackChanges(toRollback);
      throw err;
    }

    this.txDepth -= 1;
    if (!isOutermost) {
      return null;
    }

    const committedMeta = this.activeMeta ?? meta;
    const changes = this.activeChanges;
    this.activeMeta = null;
    this.activeChanges = [];

    if (changes.length === 0) {
      return null;
    }

    return this.commitChanges(committedMeta, changes);
  }

  record(change: ReversibleChange, meta?: TransactionMeta): TxId | null {
    if (this.replaying) {
      return null;
    }
    if (this.txDepth > 0) {
      this.activeChanges.push(change);
      return null;
    }
    return this.transaction(meta ?? { label: DEFAULT_CHANGE_LABEL }, () => {
      this.activeChanges.push(change);
    });
  }

  undo(): HistoryEntryInfo | null {
    if (this.replaying || this.txDepth > 0 || this.undoStack.length === 0) {
      return null;
    }
    const entry = this.undoStack[this.undoStack.length - 1]!;
    this.undoStack = this.undoStack.slice(0, -1);

    this.replaying = true;
    try {
      for (let i = entry.changes.length - 1; i >= 0; i--) {
        entry.changes[i]!.revert();
      }
    } finally {
      this.replaying = false;
    }

    this.redoStack = [...this.redoStack, entry];
    return toEntryInfo(entry);
  }

  redo(): HistoryEntryInfo | null {
    if (this.replaying || this.txDepth > 0 || this.redoStack.length === 0) {
      return null;
    }
    const entry = this.redoStack[this.redoStack.length - 1]!;
    this.redoStack = this.redoStack.slice(0, -1);

    this.replaying = true;
    try {
      for (let i = 0; i < entry.changes.length; i++) {
        entry.changes[i]!.apply();
      }
    } finally {
      this.replaying = false;
    }

    if (this.limit > 0) {
      const nextUndo = [...this.undoStack, entry];
      this.undoStack =
        nextUndo.length > this.limit
          ? nextUndo.slice(nextUndo.length - this.limit)
          : nextUndo;
    }
    return toEntryInfo(entry);
  }

  undoById(txId: TxId): UndoByIdResult {
    if (this.undoStack.length === 0) {
      return { status: "empty" };
    }
    const top = this.undoStack[this.undoStack.length - 1]!;
    if (top.id !== txId) {
      return { status: "stale" };
    }
    const entry = this.undo();
    if (!entry) {
      return { status: "stale" };
    }
    return { status: "undone", entry };
  }

  redoById(txId: TxId): RedoByIdResult {
    if (this.redoStack.length === 0) {
      return { status: "empty" };
    }
    const top = this.redoStack[this.redoStack.length - 1]!;
    if (top.id !== txId) {
      return { status: "stale" };
    }
    const entry = this.redo();
    if (!entry) {
      return { status: "stale" };
    }
    return { status: "redone", entry };
  }

  clear(): void {
    if (this.undoStack.length === 0 && this.redoStack.length === 0) {
      return;
    }
    this.undoStack = [];
    this.redoStack = [];
  }
}

function createValueChangeFactory<T>(
  readCurrent: () => T,
  writeRestored: (value: T) => void,
  onAfterWrite?: (next: T, prev: T, reason: WriteReason) => void,
): (before: T, after: T) => ReversibleChange {
  const targetToken = {};
  const changeMap = new WeakMap<
    ReversibleChange,
    { readonly before: T; readonly after: T }
  >();

  const makeChange = (before: T, after: T): ReversibleChange => {
    const change: ReversibleChange = {
      target: targetToken,
      isNoop: jsonValuesEqual(before, after),
      apply() {
        const prev = snapshotClone(readCurrent());
        const next = snapshotClone(after);
        writeRestored(next);
        onAfterWrite?.(snapshotClone(next), prev, "redo");
      },
      revert() {
        const prev = snapshotClone(readCurrent());
        const next = snapshotClone(before);
        writeRestored(next);
        onAfterWrite?.(snapshotClone(next), prev, "undo");
      },
      coalesce(nextChange: ReversibleChange): ReversibleChange | null {
        const nextMeta = changeMap.get(nextChange);
        if (!nextMeta) return null;
        return makeChange(before, nextMeta.after);
      },
    };
    changeMap.set(change, { before, after });
    return change;
  };

  return makeChange;
}

export function createReversibleSlice<T>(
  history: HistoryEngine,
  options: ReversibleSliceOptions<T>,
): ReversibleSlice<T> {
  let lastSnapshot: T;

  const persisted = createPersistedSlice<T>({
    ...options,
    onExternalChange: (rawNext) => {
      const prev = lastSnapshot;
      const next = snapshotClone(rawNext);
      lastSnapshot = snapshotClone(next);
      history.clear();
      options.onAfterWrite?.(snapshotClone(next), prev, "external");
      options.onExternalChange?.(next);
    },
  });

  lastSnapshot = snapshotClone(persisted.current);

  const makeChange = createValueChangeFactory<T>(
    () => persisted.current,
    (value) => {
      persisted.current = value;
      lastSnapshot = snapshotClone(value);
    },
    options.onAfterWrite,
  );

  return {
    get current(): T {
      return persisted.current;
    },
    get isMemoryFallback(): boolean {
      return persisted.isMemoryFallback;
    },
    get lastPersistError(): unknown {
      return persisted.lastPersistError;
    },
    clearLastPersistError(): void {
      persisted.clearLastPersistError();
    },
    update(
      nextOrUpdater: T | ((draft: T) => T),
      meta?: TransactionMeta,
    ): TxId | null {
      const before = snapshotClone(persisted.current);
      const rawNext =
        typeof nextOrUpdater === "function"
          ? (nextOrUpdater as (draft: T) => T)(snapshotClone(before))
          : nextOrUpdater;
      const after = snapshotClone(options.sanitize(rawNext));
      if (jsonValuesEqual(before, after)) {
        return null;
      }
      const resolvedMeta: TransactionMeta = meta ?? {
        label: options.defaultLabel ?? options.label,
      };
      return history.transaction(resolvedMeta, () => {
        persisted.current = snapshotClone(after);
        lastSnapshot = snapshotClone(after);
        history.record(makeChange(before, after), resolvedMeta);
        options.onAfterWrite?.(
          snapshotClone(after),
          snapshotClone(before),
          "edit",
        );
      });
    },
    setSilent(nextOrUpdater: T | ((draft: T) => T)): boolean {
      const before = snapshotClone(persisted.current);
      const rawNext =
        typeof nextOrUpdater === "function"
          ? (nextOrUpdater as (draft: T) => T)(snapshotClone(before))
          : nextOrUpdater;
      const after = snapshotClone(options.sanitize(rawNext));
      if (jsonValuesEqual(before, after)) {
        return false;
      }
      persisted.current = snapshotClone(after);
      lastSnapshot = snapshotClone(after);
      options.onAfterWrite?.(
        snapshotClone(after),
        snapshotClone(before),
        "silent",
      );
      return true;
    },
  };
}

export function createReversibleAtom<T>(
  history: HistoryEngine,
  initial: T,
  options?: ReversibleAtomOptions<T>,
): ReversibleAtom<T> {
  const sanitize = options?.sanitize;
  let value = $state.raw<T>(
    snapshotClone(sanitize ? sanitize(initial) : initial),
  );

  const makeChange = createValueChangeFactory<T>(
    () => value,
    (next) => {
      value = next;
    },
    options?.onAfterWrite,
  );

  return {
    get current(): T {
      return value;
    },
    update(
      nextOrUpdater: T | ((draft: T) => T),
      meta?: TransactionMeta,
    ): TxId | null {
      const before = snapshotClone(value);
      const rawNext =
        typeof nextOrUpdater === "function"
          ? (nextOrUpdater as (draft: T) => T)(snapshotClone(before))
          : nextOrUpdater;
      const after = snapshotClone(sanitize ? sanitize(rawNext) : rawNext);
      if (jsonValuesEqual(before, after)) {
        return null;
      }
      const resolvedMeta: TransactionMeta = meta ?? {
        label: options?.defaultLabel ?? DEFAULT_CHANGE_LABEL,
      };
      return history.transaction(resolvedMeta, () => {
        value = snapshotClone(after);
        history.record(makeChange(before, after), resolvedMeta);
        options?.onAfterWrite?.(
          snapshotClone(after),
          snapshotClone(before),
          "edit",
        );
      });
    },
    setSilent(nextOrUpdater: T | ((draft: T) => T)): boolean {
      const before = snapshotClone(value);
      const rawNext =
        typeof nextOrUpdater === "function"
          ? (nextOrUpdater as (draft: T) => T)(snapshotClone(before))
          : nextOrUpdater;
      const after = snapshotClone(sanitize ? sanitize(rawNext) : rawNext);
      if (jsonValuesEqual(before, after)) {
        return false;
      }
      value = snapshotClone(after);
      options?.onAfterWrite?.(
        snapshotClone(after),
        snapshotClone(before),
        "silent",
      );
      return true;
    },
  };
}
