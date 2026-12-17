export interface MutationMeta {
  label?: string;
  coalesceKey?: string;
  undoNotice?: string;
}

export interface HistoryPastEntry<T> {
  snapshot: T;
  label: string;
  coalesceKey?: string;
  timestamp: number;
}

export interface HistoryFutureEntry<T> {
  snapshot: T;
  label: string;
}

export interface HistoryState<T> {
  present: T;
  past: HistoryPastEntry<T>[];
  future: HistoryFutureEntry<T>[];
}

const MAX_HISTORY = 50;
const COALESCE_WINDOW_MS = 900;

export function createHistoryState<T>(initial: T): HistoryState<T> {
  return {
    present: initial,
    past: [],
    future: [],
  };
}

export function applyHistoryUpdate<T>(
  store: HistoryState<T>,
  updater: (prev: T) => T,
  label: string,
  coalesceKey?: string
): HistoryState<T> {
  const nextPresent = updater(store.present);
  if (
    nextPresent === store.present ||
    JSON.stringify(nextPresent) === JSON.stringify(store.present)
  ) {
    return store;
  }

  const now = Date.now();
  const last = store.past[store.past.length - 1];
  if (
    coalesceKey &&
    last &&
    last.coalesceKey === coalesceKey &&
    now - last.timestamp <= COALESCE_WINDOW_MS
  ) {
    const nextPast = [...store.past];
    nextPast[nextPast.length - 1] = {
      ...last,
      label,
      timestamp: now,
    };
    return {
      present: nextPresent,
      past: nextPast,
      future: [],
    };
  }

  const nextPast = [
    ...store.past.slice(-(MAX_HISTORY - 1)),
    {
      snapshot: store.present,
      label,
      coalesceKey,
      timestamp: now,
    },
  ];

  return {
    present: nextPresent,
    past: nextPast,
    future: [],
  };
}

export function undoHistory<T>(store: HistoryState<T>): HistoryState<T> {
  if (store.past.length === 0) return store;
  const last = store.past[store.past.length - 1];
  return {
    present: last.snapshot,
    past: store.past.slice(0, -1),
    future: [
      ...store.future,
      {
        snapshot: store.present,
        label: last.label,
      },
    ],
  };
}

export function redoHistory<T>(store: HistoryState<T>): HistoryState<T> {
  if (store.future.length === 0) return store;
  const nextEntry = store.future[store.future.length - 1];
  return {
    present: nextEntry.snapshot,
    past: [
      ...store.past.slice(-(MAX_HISTORY - 1)),
      {
        snapshot: store.present,
        label: nextEntry.label,
        timestamp: Date.now(),
      },
    ],
    future: store.future.slice(0, -1),
  };
}
