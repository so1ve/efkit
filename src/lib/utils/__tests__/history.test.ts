import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { jsonValuesEqual } from "#lib/utils/json-equal";
import {
  createReversibleAtom,
  createReversibleSlice,
  HistoryEngine,
  type ReversibleChange,
  type WriteReason,
} from "#lib/utils/history.svelte";

const toastMocks = vi.hoisted(() => ({
  info: vi.fn(),
  success: vi.fn(),
  warning: vi.fn(),
  error: vi.fn(),
}));

vi.mock("svelte-sonner", () => ({
  toast: toastMocks,
}));

interface CounterState {
  count: number;
  note?: string;
}

function sanitizeCounter(raw: unknown): CounterState {
  const obj = (raw && typeof raw === "object" ? raw : {}) as Partial<CounterState>;
  const count =
    typeof obj.count === "number" && Number.isFinite(obj.count)
      ? Math.max(0, Math.round(obj.count))
      : 0;
  return obj.note !== undefined ? { count, note: String(obj.note) } : { count };
}

function createMockBrowserWindow() {
  const localData = new Map<string, string>();
  const sessionData = new Map<string, string>();
  const listeners = new Set<(event: StorageEvent) => void>();

  const makeStorage = (map: Map<string, string>): Storage => ({
    get length() {
      return map.size;
    },
    clear: () => map.clear(),
    getItem: (key) => map.get(key) ?? null,
    key: (idx) => [...map.keys()][idx] ?? null,
    removeItem: (key) => {
      map.delete(key);
    },
    setItem: (key, val) => {
      map.set(key, val);
    },
  });

  const localStorage = makeStorage(localData);
  const sessionStorage = makeStorage(sessionData);

  const mockWindow = {
    localStorage,
    sessionStorage,
    addEventListener: (type: string, listener: EventListenerOrEventListenerObject) => {
      if (type === "storage" && typeof listener === "function") {
        listeners.add(listener as (event: StorageEvent) => void);
      }
    },
    removeEventListener: (type: string, listener: EventListenerOrEventListenerObject) => {
      if (type === "storage" && typeof listener === "function") {
        listeners.delete(listener as (event: StorageEvent) => void);
      }
    },
  };

  const dispatchStorage = (opts: {
    key: string | null;
    newValue: string | null;
    storageArea?: Storage | null;
  }) => {
    const event = {
      type: "storage",
      key: opts.key,
      newValue: opts.newValue,
      storageArea: opts.storageArea,
      target: mockWindow,
      currentTarget: mockWindow,
      composedPath: () => [mockWindow],
    } as unknown as StorageEvent;
    for (const listener of [...listeners]) {
      listener.call(mockWindow, event);
    }
  };

  return { mockWindow, localData, localStorage, sessionStorage, dispatchStorage };
}

describe("jsonValuesEqual", () => {
  it("handles primitives, arrays, nested objects, and omitted vs undefined keys", () => {
    expect(jsonValuesEqual(1, 1)).toBe(true);
    expect(jsonValuesEqual(0, -0)).toBe(true);
    expect(jsonValuesEqual(Number.NaN, Number.NaN)).toBe(true);
    expect(jsonValuesEqual(null, null)).toBe(true);
    expect(jsonValuesEqual(null, undefined)).toBe(false);
    expect(jsonValuesEqual([1, { a: "x" }], [1, { a: "x" }])).toBe(true);
    expect(jsonValuesEqual([1, 2], [1, 2, 3])).toBe(false);
    expect(jsonValuesEqual({ a: 1, b: undefined }, { a: 1 })).toBe(true);
    expect(jsonValuesEqual({ a: 1, b: undefined }, { a: 1, c: undefined })).toBe(true);
    expect(jsonValuesEqual({ a: 1, b: undefined }, { a: 1, b: null })).toBe(false);
    expect(jsonValuesEqual({ a: 1 }, { a: 1, b: null })).toBe(false);
  });
});

describe("HistoryEngine, createReversibleSlice, and createReversibleAtom", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("supports single slice and atom edit, undo, redo, reactive getters, and limit eviction", () => {
    let clock = 1000;
    const engine = new HistoryEngine({
      limit: 3,
      defaultRoute: () => "planner",
      now: () => clock,
    });

    const slice = createReversibleSlice<CounterState>(engine, {
      key: "test:counter",
      label: "计数器",
      fallback: () => ({ count: 0 }),
      sanitize: sanitizeCounter,
    });
    const atom = createReversibleAtom<string>(engine, "init", {
      defaultLabel: "标签",
    });

    expect(engine.canUndo).toBe(false);
    expect(engine.canRedo).toBe(false);
    expect(engine.undoEntry).toBeNull();
    expect(engine.redoEntry).toBeNull();
    expect(engine.undoCount).toBe(0);
    expect(engine.redoCount).toBe(0);
    expect(engine.isReplaying).toBe(false);
    expect(engine.inTransaction).toBe(false);

    const id1 = slice.update((d) => ({ ...d, count: 1 }), { label: "步1" });
    clock += 10;
    const id2 = atom.update("v2", { label: "步2" });
    clock += 10;
    const id3 = slice.update({ count: 3 }, { label: "步3" });
    clock += 10;
    const id4 = slice.update({ count: 4 }, { label: "步4" });

    expect([id1, id2, id3, id4]).toEqual([1, 2, 3, 4]);
    // Limit is 3, so entry 1 was evicted
    expect(engine.undoCount).toBe(3);
    expect(engine.canUndo).toBe(true);
    expect(engine.canRedo).toBe(false);
    expect(engine.undoEntry).toEqual({
      id: 4,
      label: "步4",
      route: "planner",
      timestamp: 1030,
    });

    const undone4 = engine.undo();
    expect(undone4?.id).toBe(4);
    expect(slice.current).toEqual({ count: 3 });
    expect(engine.undoCount).toBe(2);
    expect(engine.redoCount).toBe(1);
    expect(engine.redoEntry?.id).toBe(4);

    const undone3 = engine.undo();
    expect(undone3?.id).toBe(3);
    expect(slice.current).toEqual({ count: 1 });

    const undone2 = engine.undo();
    expect(undone2?.id).toBe(2);
    expect(atom.current).toBe("init");
    expect(engine.canUndo).toBe(false);
    expect(engine.undo()).toBeNull();

    const redone2 = engine.redo();
    expect(redone2?.id).toBe(2);
    expect(atom.current).toBe("v2");

    // New edit clears redo stack
    const id5 = atom.update("v3", { label: "步5" });
    expect(id5).toBe(5);
    expect(engine.canRedo).toBe(false);
    expect(engine.redoCount).toBe(0);
    expect(engine.redoEntry).toBeNull();

    // clear() empties stacks while keeping TxId monotonic
    engine.clear();
    expect(engine.canUndo).toBe(false);
    expect(engine.canRedo).toBe(false);
    const id6 = atom.update("v4", { label: "步6" });
    expect(id6).toBe(6);
  });

  it("filters structural no-op updates without pushing history or clearing redo", () => {
    const engine = new HistoryEngine();
    const writes: Array<[CounterState, CounterState, WriteReason]> = [];
    const slice = createReversibleSlice<CounterState>(engine, {
      key: "test:noop",
      label: "测试",
      fallback: () => ({ count: 5 }),
      sanitize: sanitizeCounter,
      onAfterWrite: (next, prev, reason) => writes.push([next, prev, reason]),
    });
    const atom = createReversibleAtom<{ a: number; b?: string }>(engine, { a: 1 });

    expect(slice.update({ count: 10 }, { label: "改到10" })).toBe(1);
    expect(slice.update({ count: 20 }, { label: "改到20" })).toBe(2);
    engine.undo();
    expect(engine.canRedo).toBe(true);
    expect(engine.undoCount).toBe(1);
    writes.length = 0;

    // Identical value, undefined optional key, and post-sanitize identical value (e.g. 10.2 -> 10)
    expect(slice.update({ count: 10 })).toBeNull();
    expect(slice.update({ count: 10, note: undefined })).toBeNull();
    expect(slice.update({ count: 10.2 })).toBeNull();
    expect(atom.update({ a: 1, b: undefined })).toBeNull();

    expect(writes).toEqual([]);
    expect(engine.undoCount).toBe(1);
    expect(engine.canRedo).toBe(true);
  });

  it("combines nested transactions across slices and atoms into 1 atomic step with exact revert/apply order", () => {
    const engine = new HistoryEngine({ defaultRoute: () => "planner" });
    const order: string[] = [];

    const sliceA = createReversibleSlice<CounterState>(engine, {
      key: "test:tx-a",
      label: "A",
      fallback: () => ({ count: 0 }),
      sanitize: sanitizeCounter,
      onAfterWrite: (_n, _p, r) => order.push(`A:${r}`),
    });
    const sliceB = createReversibleSlice<CounterState>(engine, {
      key: "test:tx-b",
      label: "B",
      fallback: () => ({ count: 10 }),
      sanitize: sanitizeCounter,
      onAfterWrite: (_n, _p, r) => order.push(`B:${r}`),
    });
    const atomC = createReversibleAtom<boolean>(engine, false, {
      onAfterWrite: (_n, _p, r) => order.push(`C:${r}`),
    });

    const customChange: ReversibleChange = {
      apply: () => order.push("custom:redo"),
      revert: () => order.push("custom:undo"),
    };

    const txId = engine.transaction({ label: "毕业干员", route: "planner" }, () => {
      expect(engine.inTransaction).toBe(true);
      expect(sliceA.update({ count: 1 }, { label: "内层A" })).toBeNull();
      const innerId = engine.transaction({ label: "内层事务", route: "inventory" }, () => {
        expect(sliceB.update({ count: 20 }, { label: "内层B" })).toBeNull();
        expect(atomC.update(true, { label: "内层C" })).toBeNull();
        expect(engine.record(customChange)).toBeNull();
      });
      expect(innerId).toBeNull();
    });

    expect(engine.inTransaction).toBe(false);
    expect(txId).toBe(1);
    expect(engine.undoCount).toBe(1);
    // Outermost meta wins
    expect(engine.undoEntry?.label).toBe("毕业干员");
    expect(engine.undoEntry?.route).toBe("planner");
    expect(sliceA.current.count).toBe(1);
    expect(sliceB.current.count).toBe(20);
    expect(atomC.current).toBe(true);

    // Empty transaction returns null and leaves redo intact
    engine.undo();
    expect(order.slice(-4)).toEqual(["custom:undo", "C:undo", "B:undo", "A:undo"]);
    expect(sliceA.current.count).toBe(0);
    expect(sliceB.current.count).toBe(10);
    expect(atomC.current).toBe(false);

    expect(engine.transaction({ label: "空事务" }, () => {})).toBeNull();
    expect(engine.canRedo).toBe(true);

    order.length = 0;
    engine.redo();
    expect(order).toEqual(["A:redo", "B:redo", "C:redo", "custom:redo"]);
    expect(sliceA.current.count).toBe(1);
    expect(sliceB.current.count).toBe(20);
    expect(atomC.current).toBe(true);
  });

  it("rolls back partial edits cleanly in reverse order when a transaction throws", () => {
    const engine = new HistoryEngine();
    const events: string[] = [];

    const slice = createReversibleSlice<CounterState>(engine, {
      key: "test:rollback",
      label: "回滚测试",
      fallback: () => ({ count: 1 }),
      sanitize: sanitizeCounter,
      onAfterWrite: (next, _prev, reason) => {
        events.push(`slice:${reason}:${next.count}:replaying=${engine.isReplaying}`);
      },
    });
    const atom = createReversibleAtom<string>(engine, "start", {
      onAfterWrite: (next, _prev, reason) => {
        events.push(`atom:${reason}:${next}:replaying=${engine.isReplaying}`);
      },
    });

    // Seed an existing undo + redo state to verify stacks remain untouched on rollback
    slice.update({ count: 2 }, { label: "前置1" });
    slice.update({ count: 3 }, { label: "前置2" });
    engine.undo();
    expect(slice.current.count).toBe(2);
    expect(engine.undoCount).toBe(1);
    expect(engine.redoCount).toBe(1);
    events.length = 0;

    expect(() =>
      engine.transaction({ label: "失败事务" }, () => {
        slice.update({ count: 99 });
        atom.update("mutated");
        throw new Error("boom");
      }),
    ).toThrow("boom");

    expect(engine.inTransaction).toBe(false);
    expect(engine.isReplaying).toBe(false);
    expect(slice.current.count).toBe(2);
    expect(atom.current).toBe("start");
    expect(engine.undoCount).toBe(1);
    expect(engine.redoCount).toBe(1);
    expect(events).toEqual([
      "slice:edit:99:replaying=false",
      "atom:edit:mutated:replaying=false",
      "atom:undo:start:replaying=true",
      "slice:undo:2:replaying=true",
    ]);

    // Nested transaction caught by outer rolls back only the inner frame
    engine.transaction({ label: "外层捕获内层异常" }, () => {
      slice.update({ count: 5 });
      try {
        engine.transaction({ label: "内层失败" }, () => {
          atom.update("temp");
          throw new Error("inner-fail");
        });
      } catch {
        // Recover inside outer transaction
      }
    });
    expect(slice.current.count).toBe(5);
    expect(atom.current).toBe("start");
    expect(engine.undoCount).toBe(2);
  });

  it("coalesces rapid mergeKey edits within mergeWindowMs into 1 write on undo/redo", () => {
    let clock = 5000;
    let route: string | undefined = "planner";
    const engine = new HistoryEngine({
      defaultRoute: () => route,
      now: () => clock,
    });
    const writes: Array<[number, number, WriteReason]> = [];
    const slice = createReversibleSlice<CounterState>(engine, {
      key: "test:merge",
      label: "理智",
      fallback: () => ({ count: 180 }),
      sanitize: sanitizeCounter,
      onAfterWrite: (next, prev, reason) =>
        writes.push([next.count, prev.count, reason]),
    });

    const id1 = slice.update(
      { count: 200 },
      { label: "调整理智 200", mergeKey: "daily-sanity", mergeWindowMs: 600 },
    );
    clock += 300;
    const id2 = slice.update(
      { count: 220 },
      { label: "调整理智 220", mergeKey: "daily-sanity", mergeWindowMs: 600 },
    );
    clock += 600; // Exactly at boundary (<= 600) from updated timestamp
    const id3 = slice.update(
      { count: 240 },
      { label: "调整理智 240", mergeKey: "daily-sanity", mergeWindowMs: 600 },
    );

    expect(id1).toBe(1);
    expect(id2).toBe(1);
    expect(id3).toBe(1);
    expect(engine.undoCount).toBe(1);
    expect(engine.undoEntry).toEqual({
      id: 1,
      label: "调整理智 240",
      route: "planner",
      timestamp: 5900,
    });

    // Undo jumps directly 240 -> 180 in ONE single write!
    writes.length = 0;
    engine.undo();
    expect(slice.current.count).toBe(180);
    expect(writes).toEqual([[180, 240, "undo"]]);

    // Redo jumps directly 180 -> 240 in ONE single write!
    writes.length = 0;
    engine.redo();
    expect(slice.current.count).toBe(240);
    expect(writes).toEqual([[240, 180, "redo"]]);

    // Expired window creates a new entry
    clock += 601;
    const id4 = slice.update(
      { count: 260 },
      { label: "调整理智 260", mergeKey: "daily-sanity", mergeWindowMs: 600 },
    );
    expect(id4).toBe(2);
    expect(engine.undoCount).toBe(2);

    // Different route creates a new entry even within window
    route = "inventory";
    clock += 100;
    const id5 = slice.update(
      { count: 280 },
      { label: "另一路由", mergeKey: "daily-sanity", mergeWindowMs: 600 },
    );
    expect(id5).toBe(3);
    expect(engine.undoCount).toBe(3);

    // Different mergeKey creates a new entry even within window on same route
    clock += 100;
    const id6 = slice.update(
      { count: 300 },
      { label: "另一键", mergeKey: "other-key", mergeWindowMs: 600 },
    );
    expect(id6).toBe(4);
    expect(engine.undoCount).toBe(4);
  });

  it("supports setSilent without recording history or clearing redo, firing exact onAfterWrite reasons", () => {
    const engine = new HistoryEngine();
    const sliceLog: Array<[CounterState, CounterState, WriteReason]> = [];
    const atomLog: Array<[number, number, WriteReason]> = [];

    const slice = createReversibleSlice<CounterState>(engine, {
      key: "test:silent",
      label: "静默测试",
      fallback: () => ({ count: 0 }),
      sanitize: sanitizeCounter,
      onAfterWrite: (next, prev, reason) => sliceLog.push([next, prev, reason]),
    });
    const atom = createReversibleAtom<number>(engine, 10, {
      onAfterWrite: (next, prev, reason) => atomLog.push([next, prev, reason]),
    });

    slice.update({ count: 1 }, { label: "一" });
    slice.update({ count: 2 }, { label: "二" });
    engine.undo();
    expect(slice.current.count).toBe(1);
    expect(engine.undoCount).toBe(1);
    expect(engine.redoCount).toBe(1);

    // Silent no-op returns false
    expect(slice.setSilent({ count: 1 })).toBe(false);
    expect(atom.setSilent(10)).toBe(false);

    // Silent change updates state, preserves undo/redo stacks, and emits "silent"
    expect(slice.setSilent({ count: 42 })).toBe(true);
    expect(atom.setSilent(99)).toBe(true);
    expect(slice.current.count).toBe(42);
    expect(atom.current).toBe(99);
    expect(engine.undoCount).toBe(1);
    expect(engine.redoCount).toBe(1);

    engine.redo();
    expect(slice.current.count).toBe(2);

    expect(sliceLog).toEqual([
      [{ count: 1 }, { count: 0 }, "edit"],
      [{ count: 2 }, { count: 1 }, "edit"],
      [{ count: 1 }, { count: 2 }, "undo"],
      [{ count: 42 }, { count: 1 }, "silent"],
      [{ count: 2 }, { count: 42 }, "redo"],
    ]);
    expect(atomLog).toEqual([[99, 10, "silent"]]);
  });

  it("handles undoById for empty, top match, and stale transaction ids", () => {
    const engine = new HistoryEngine();
    const atom = createReversibleAtom<number>(engine, 0);

    expect(engine.undoById(1)).toEqual({ status: "empty" });

    const tx1 = atom.update(1, { label: "步骤1" })!;
    const tx2 = atom.update(2, { label: "步骤2" })!;

    // tx1 is not on top -> stale without mutating state
    expect(engine.undoById(tx1)).toEqual({ status: "stale" });
    expect(atom.current).toBe(2);
    expect(engine.undoCount).toBe(2);

    // tx2 IS on top -> undone cleanly
    const res2 = engine.undoById(tx2);
    expect(res2.status).toBe("undone");
    if (res2.status === "undone") {
      expect(res2.entry.id).toBe(tx2);
      expect(res2.entry.label).toBe("步骤2");
    }
    expect(atom.current).toBe(1);

    // Now tx1 is on top -> undone cleanly
    const res1 = engine.undoById(tx1);
    expect(res1.status).toBe("undone");
    expect(atom.current).toBe(0);

    // Stack is now empty
    expect(engine.undoById(tx1)).toEqual({ status: "empty" });
  });

  it("drops coalesced cancel-out no-ops in mergeKey edits and intra-transaction edits without leaving ghost entries", () => {
    let clock = 1000;
    const engine = new HistoryEngine({
      defaultRoute: () => "inventory",
      now: () => clock,
    });
    const slice = createReversibleSlice<CounterState>(engine, {
      key: "test:cancel-out",
      label: "计数",
      fallback: () => ({ count: 5 }),
      sanitize: sanitizeCounter,
    });
    const atom = createReversibleAtom<boolean>(engine, false);

    // 1) Seed an earlier entry so we verify popping only removes the cancelled top entry
    const baseTx = slice.update({ count: 10 }, { label: "基线" });
    expect(baseTx).toBe(1);
    clock += 1000;

    // 2) Rapid +1 then -1 within mergeWindowMs cancels out -> pops the merged entry cleanly
    const txInc = slice.update(
      { count: 11 },
      { label: "+1", mergeKey: "step", mergeWindowMs: 600 },
    );
    expect(txInc).toBe(2);
    expect(engine.undoCount).toBe(2);
    clock += 200;
    const txDec = slice.update(
      { count: 10 },
      { label: "-1", mergeKey: "step", mergeWindowMs: 600 },
    );
    expect(txDec).toBeNull();
    expect(slice.current.count).toBe(10);
    expect(engine.undoCount).toBe(1);
    expect(engine.undoEntry?.id).toBe(1);
    expect(engine.redoCount).toBe(0);

    // 3) Multi-target mergeKey: one target cancels out while the other stays changed
    clock += 1000;
    const multi1 = engine.transaction(
      { label: "双变更1", mergeKey: "multi", mergeWindowMs: 600 },
      () => {
        slice.update({ count: 15 });
        atom.update(true);
      },
    );
    expect(multi1).toBe(3);
    clock += 200;
    const multi2 = engine.transaction(
      { label: "双变更2", mergeKey: "multi", mergeWindowMs: 600 },
      () => {
        slice.update({ count: 12 });
        atom.update(false); // cancels atom back to false, slice stays 10 -> 12
      },
    );
    expect(multi2).toBe(3);
    expect(engine.undoCount).toBe(2);
    // Cancel remaining slice diff back to 10 -> entire merged entry pops cleanly
    clock += 200;
    const multi3 = engine.transaction(
      { label: "双变更3", mergeKey: "multi", mergeWindowMs: 600 },
      () => {
        slice.update({ count: 10 });
      },
    );
    expect(multi3).toBeNull();
    expect(engine.undoCount).toBe(1);
    expect(engine.undoEntry?.id).toBe(1);

    // 4) Intra-transaction cancel-out produces no history entry and preserves redo
    engine.undo();
    expect(engine.canRedo).toBe(true);
    const noopTx = engine.transaction({ label: "事务内抵消" }, () => {
      slice.update({ count: 99 });
      slice.update({ count: 5 });
    });
    expect(noopTx).toBeNull();
    expect(engine.undoCount).toBe(0);
    expect(engine.canRedo).toBe(true);
  });

  it("handles redoById for empty, top match, and stale transaction ids", () => {
    const engine = new HistoryEngine();
    const atom = createReversibleAtom<number>(engine, 0);

    expect(engine.redoById(1)).toEqual({ status: "empty" });

    const tx1 = atom.update(1, { label: "步骤1" })!;
    const tx2 = atom.update(2, { label: "步骤2" })!;
    engine.undo(); // redoStack: [tx2]
    engine.undo(); // redoStack: [tx2, tx1]

    // tx2 is buried under tx1 -> stale without mutating state
    expect(engine.redoById(tx2)).toEqual({ status: "stale" });
    expect(atom.current).toBe(0);
    expect(engine.redoCount).toBe(2);

    // tx1 IS on top -> redone cleanly
    const res1 = engine.redoById(tx1);
    expect(res1.status).toBe("redone");
    if (res1.status === "redone") {
      expect(res1.entry.id).toBe(tx1);
      expect(res1.entry.label).toBe("步骤1");
    }
    expect(atom.current).toBe(1);

    // Now tx2 is on top -> redone cleanly
    const res2 = engine.redoById(tx2);
    expect(res2.status).toBe("redone");
    expect(atom.current).toBe(2);

    // Redo stack is now empty
    expect(engine.redoById(tx2)).toEqual({ status: "empty" });
  });

  it("ignores re-entrant record() calls during replay", () => {
    const engine = new HistoryEngine();
    let count = 0;
    const change: ReversibleChange = {
      apply() {
        count = 1;
        expect(engine.record({ apply() {}, revert() {} })).toBeNull();
      },
      revert() {
        count = 0;
        expect(engine.record({ apply() {}, revert() {} })).toBeNull();
      },
    };
    count = 1;
    engine.record(change, { label: "test" });
    expect(engine.undoCount).toBe(1);

    engine.undo();
    expect(count).toBe(0);
    expect(engine.undoCount).toBe(0);
    expect(engine.redoCount).toBe(1);

    engine.redo();
    expect(count).toBe(1);
    expect(engine.undoCount).toBe(1);
    expect(engine.redoCount).toBe(0);
  });

  it("clears history and emits external reason on cross-tab localStorage events", () => {
    const { mockWindow, localData, localStorage, sessionStorage, dispatchStorage } =
      createMockBrowserWindow();
    vi.stubGlobal("window", mockWindow);

    const engine = new HistoryEngine();
    const log: Array<[CounterState, CounterState, WriteReason]> = [];
    const slice = createReversibleSlice<CounterState>(engine, {
      key: "efkit:test-sync",
      label: "跨标签同步",
      fallback: () => ({ count: 0 }),
      sanitize: sanitizeCounter,
      onAfterWrite: (next, prev, reason) => log.push([next, prev, reason]),
    });

    slice.update({ count: 5 }, { label: "本地编辑" });
    expect(engine.canUndo).toBe(true);
    log.length = 0;

    // Unrelated key and sessionStorage events must be ignored
    dispatchStorage({
      key: "efkit:other",
      newValue: JSON.stringify({ count: 999 }),
      storageArea: localStorage,
    });
    dispatchStorage({
      key: "efkit:test-sync",
      newValue: JSON.stringify({ count: 888 }),
      storageArea: sessionStorage,
    });
    expect(engine.canUndo).toBe(true);
    expect(log).toEqual([]);

    // Matching localStorage update clears history and fires "external"
    const nextPayload = JSON.stringify({ count: 77 });
    localData.set("efkit:test-sync", nextPayload);
    dispatchStorage({
      key: "efkit:test-sync",
      newValue: nextPayload,
      storageArea: localStorage,
    });
    expect(slice.current).toEqual({ count: 77 });
    expect(engine.canUndo).toBe(false);
    expect(log).toEqual([[{ count: 77 }, { count: 5 }, "external"]]);

    // Cross-tab localStorage.clear() (key === null) also clears history and fires "external"
    slice.update({ count: 80 }, { label: "再次编辑" });
    expect(engine.canUndo).toBe(true);
    log.length = 0;
    localData.clear();
    dispatchStorage({
      key: null,
      newValue: null,
      storageArea: localStorage,
    });
    expect(engine.canUndo).toBe(false);
    expect(log).toHaveLength(1);
    expect(log[0]![2]).toBe("external");
  });
});

describe("stores/history.svelte.ts helpers", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("maps route labels, handles cross-route undo/redo toasts without middot, and supports toastWithUndo", async () => {
    const {
      appHistory,
      getActiveHistoryRoute,
      getRouteLabel,
      performRedo,
      performUndo,
      setActiveHistoryRoute,
      toastWithUndo,
    } = await import("#lib/stores/history.svelte");

    appHistory.clear();
    setActiveHistoryRoute(null);
    expect(getActiveHistoryRoute()).toBeUndefined();

    expect(getRouteLabel("essence")).toBe("基质刷取");
    expect(getRouteLabel("dijiang")).toBe("帝江号排班");
    expect(getRouteLabel("planner")).toBe("养成规划");
    expect(getRouteLabel("combat")).toBe("战斗排轴");
    expect(getRouteLabel("operators")).toBe("干员名册");
    expect(getRouteLabel("weapons")).toBe("武器库");
    expect(getRouteLabel("inventory")).toBe("材料仓库");
    expect(getRouteLabel("home")).toBe("首页");
    expect(getRouteLabel("unknown")).toBeNull();
    expect(getRouteLabel(undefined)).toBeNull();

    setActiveHistoryRoute("dijiang");
    expect(getActiveHistoryRoute()).toBe("dijiang");

    const atom = createReversibleAtom<number>(appHistory, 0);
    const tx1 = atom.update(1, { label: "切换制造舱" })!;
    expect(appHistory.undoEntry?.route).toBe("dijiang");

    // Same-route undo shows no cross-route toast
    performUndo("dijiang");
    expect(toastMocks.info).not.toHaveBeenCalled();

    // Cross-route redo from planner shows lightweight toast without middot
    performRedo("planner");
    expect(toastMocks.info).toHaveBeenCalledTimes(1);
    const [redoMsg, redoOpts] = toastMocks.info.mock.calls[0]!;
    expect(redoMsg).toBe("已重做「帝江号排班」：切换制造舱");
    expect(redoMsg).not.toContain("\u00b7");
    expect(redoOpts.action.label).toBe("撤销");

    // Cross-route undo from planner shows toast with 重做 button
    toastMocks.info.mockClear();
    performUndo("planner");
    expect(toastMocks.info).toHaveBeenCalledTimes(1);
    const [undoMsg, undoOpts] = toastMocks.info.mock.calls[0]!;
    expect(undoMsg).toBe("已撤销「帝江号排班」：切换制造舱");
    expect(undoMsg).not.toContain("\u00b7");
    expect(undoOpts.action.label).toBe("重做");

    // Clicking 重做 button in toast redoes the entry
    undoOpts.action.onClick();
    expect(atom.current).toBe(1);

    // toastWithUndo with null omits action
    toastMocks.success.mockClear();
    toastWithUndo("无变化", null);
    expect(toastMocks.success).toHaveBeenCalledWith("无变化");

    // toastWithUndo with active txId undoes when top, warns when stale
    toastMocks.success.mockClear();
    toastMocks.info.mockClear();
    const tx2 = atom.update(2, { label: "设2" })!;
    const tx3 = atom.update(3, { label: "设3" })!;
    toastWithUndo("已设为 2", tx2, "success");
    const [, toastOpts2] = toastMocks.success.mock.calls[0]!;
    toastOpts2.action.onClick();
    expect(atom.current).toBe(3);
    expect(toastMocks.info).toHaveBeenCalledWith(
      "已有后续修改，请使用顶部撤销按序回退",
    );

    toastMocks.warning.mockClear();
    toastWithUndo("已设为 3", tx3, "warning");
    const [, toastOpts3] = toastMocks.warning.mock.calls[0]!;
    toastOpts3.action.onClick();
    expect(atom.current).toBe(2);
    expect(tx1).toBeLessThan(tx2);

    appHistory.clear();
    setActiveHistoryRoute(null);
  });

  it("guards cross-route toast undo/redo buttons with ById stale protection and reads live active route", async () => {
    const {
      appHistory,
      performRedo,
      performUndo,
      setActiveHistoryRoute,
    } = await import("#lib/stores/history.svelte");

    appHistory.clear();
    setActiveHistoryRoute("dijiang");
    const atom = createReversibleAtom<number>(appHistory, 0);
    const tx1 = atom.update(1, { label: "改1" })!;
    const tx2 = atom.update(2, { label: "改2" })!;
    expect(tx1).toBeLessThan(tx2);

    // Navigate to planner and undo tx2 -> cross-route toast has 重做 action for tx2
    setActiveHistoryRoute("planner");
    toastMocks.info.mockClear();
    performUndo("planner");
    expect(atom.current).toBe(1);
    expect(toastMocks.info).toHaveBeenCalledTimes(1);
    const [, undoOpts1] = toastMocks.info.mock.calls[0]!;

    // User undoes tx1 as well -> tx2 is no longer top of redoStack (tx1 is!)
    toastMocks.info.mockClear();
    performUndo("planner");
    expect(atom.current).toBe(0);

    // Clicking stale 重做 button from tx2's toast MUST NOT redo tx1; shows safe notice
    toastMocks.info.mockClear();
    undoOpts1.action.onClick();
    expect(atom.current).toBe(0);
    expect(toastMocks.info).toHaveBeenCalledWith(
      "已有后续修改，请使用顶部重做按序恢复",
    );

    // User makes a new edit tx3 on planner (clears redoStack completely)
    const tx3 = atom.update(3, { label: "新改3" })!;
    expect(tx3).toBeGreaterThan(tx2);
    toastMocks.info.mockClear();
    undoOpts1.action.onClick();
    expect(atom.current).toBe(3);
    expect(toastMocks.info).toHaveBeenCalledWith(
      "已有后续修改，请使用顶部重做按序恢复",
    );

    // Now test performRedo toast's 撤销 button stale guard
    appHistory.clear();
    setActiveHistoryRoute("dijiang");
    atom.update(10, { label: "改10" });
    setActiveHistoryRoute("planner");
    performUndo("planner");
    toastMocks.info.mockClear();
    performRedo("planner");
    expect(atom.current).toBe(10);
    const [, redoOpts] = toastMocks.info.mock.calls[0]!;

    // Make a newer edit on planner before clicking old 撤销 button
    atom.update(20, { label: "改20" });
    toastMocks.info.mockClear();
    redoOpts.action.onClick();
    expect(atom.current).toBe(20);
    expect(toastMocks.info).toHaveBeenCalledWith(
      "已有后续修改，请使用顶部撤销按序回退",
    );

    // Navigating back to entry.route ("dijiang") before clicking toast action suppresses spurious cross-route toast
    appHistory.clear();
    setActiveHistoryRoute("dijiang");
    atom.update(30, { label: "改30" });
    setActiveHistoryRoute("planner");
    toastMocks.info.mockClear();
    performUndo("planner");
    expect(atom.current).toBe(20);
    const [, undoOptsBack] = toastMocks.info.mock.calls[0]!;

    setActiveHistoryRoute("dijiang");
    toastMocks.info.mockClear();
    undoOptsBack.action.onClick();
    expect(atom.current).toBe(30);
    expect(toastMocks.info).not.toHaveBeenCalled();

    appHistory.clear();
    setActiveHistoryRoute(null);
  });
});
