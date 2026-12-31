import { flushSync } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { defaultDijiangConfig } from "#lib/domains/dijiang/config";
import type { DijiangSolveOutput } from "#lib/domains/dijiang/types";
import { OPERATOR_ID } from "#lib/domains/operators/operators.gen";

vi.mock("$app/env", () => ({ browser: true }));
vi.mock("svelte-sonner", () => ({
  toast: {
    info: vi.fn(),
    success: vi.fn(),
    warning: vi.fn(),
    error: vi.fn(),
  },
}));
vi.mock("#lib/wasm-hmr", () => ({ registerWasmHotReload: vi.fn() }));
vi.mock("#lib/domains/dijiang/catalog", async (importOriginal) => {
  const actual = await importOriginal<typeof import("#lib/domains/dijiang/catalog")>();
  return {
    ...actual,
    ensureShipCatalog: vi.fn(async () => [
      {
        id: OPERATOR_ID.perlica,
        name: "佩丽卡",
        enName: "Perlica",
        rarity: 5,
        profession: "术师",
        skills: [],
      },
      {
        id: OPERATOR_ID.arclight,
        name: "弧光",
        enName: "Arclight",
        rarity: 5,
        profession: "先锋",
        skills: [],
      },
    ]),
  };
});

type RpcCall = {
  id: string;
  method: "solve" | "evaluate";
  payload: unknown;
  worker: MockWorker;
};

const rpcLog: RpcCall[] = [];
const pendingResponders: Array<(output: DijiangSolveOutput) => void> = [];
let autoResolveOutput: ((method: "solve" | "evaluate", payload: unknown) => DijiangSolveOutput) | null =
  null;

class MockWorker {
  private listeners = new Set<(event: { data: unknown }) => void>();
  terminated = false;
  onerror: ((e: unknown) => void) | null = null;

  addEventListener(type: string, fn: (event: { data: unknown }) => void) {
    if (type === "message") this.listeners.add(fn);
  }

  removeEventListener(type: string, fn: (event: { data: unknown }) => void) {
    if (type === "message") this.listeners.delete(fn);
  }

  postMessage(data: unknown) {
    // Enforce browser structuredClone semantics so any leaked Svelte 5 Proxy throws DataCloneError!
    const cloned = structuredClone(data) as {
      t?: string;
      i?: string;
      m?: "solve" | "evaluate";
      a?: unknown[];
    };
    if (cloned.t === "q" && cloned.i && cloned.m) {
      const id = cloned.i;
      const method = cloned.m;
      const payload = cloned.a?.[0];
      rpcLog.push({ id, method, payload, worker: this });

      const respond = (output: DijiangSolveOutput) => {
        if (this.terminated) return;
        for (const fn of this.listeners) {
          fn({ data: { t: "s", i: id, r: output } });
        }
      };

      if (autoResolveOutput) {
        const out = autoResolveOutput(method, payload);
        queueMicrotask(() => respond(out));
      } else {
        pendingResponders.push(respond);
      }
    }
  }

  terminate() {
    this.terminated = true;
    this.listeners.clear();
  }
}

vi.mock("#lib/domains/dijiang/dijiang.worker?worker", () => ({
  default: MockWorker,
}));

vi.mock("runed", async (importOriginal) => {
  const runed = await importOriginal<typeof import("runed")>();
  const data = new Map<string, string>();
  const localStorage: Storage = {
    get length() {
      return data.size;
    },
    clear: () => data.clear(),
    getItem: (key) => data.get(key) ?? null,
    key: (index) => [...data.keys()][index] ?? null,
    removeItem: (key) => {
      data.delete(key);
    },
    setItem: (key, value) => {
      data.set(key, value);
    },
  };
  return {
    ...runed,
    PersistedState: class<T> extends runed.PersistedState<T> {
      constructor(
        key: string,
        initial: T,
        options?: ConstructorParameters<typeof runed.PersistedState<T>>[2],
      ) {
        super(key, initial, {
          ...options,
          syncTabs: false,
          window: { localStorage } as typeof globalThis & Window,
        });
      }
    },
  };
});

function makeSolveOutput(overrides: Partial<DijiangSolveOutput> = {}): DijiangSolveOutput {
  return {
    ok: true,
    error: null,
    nodes_visited: 10,
    centers_evaluated: 1,
    search_complete: true,
    verified: true,
    verification_notes: [{ code: "verified_clean" }],
    center: {
      hour: 12,
      a: [OPERATOR_ID.perlica],
      b: [OPERATOR_ID.arclight],
      recovery_a: 0,
      recovery_b: 0,
      timeline: [],
      mood_curves: [],
    },
    rooms: [
      {
        room_key: "reception",
        category: "clue",
        level: 3,
        slots: 3,
        hour: 12,
        a: [OPERATOR_ID.arclight],
        b: [OPERATOR_ID.perlica],
        bonus_a: 0.4,
        bonus_b: 0.4,
        drain_a: 0.072,
        drain_b: 0.072,
        stable_a: true,
        stable_b: true,
        daily_eq_hours: 33.6,
        avg_by_kind: [["clue", 33.6]],
        converged: true,
        cycle_len: 1,
        sim_days: 2,
        assist: {
          points: 1,
          shift: "A",
          cycle: [[OPERATOR_ID.arclight]],
        },
        mood_curves: [],
      },
    ],
    clue_distribution: null,
    production: {
      op_exp_daily: 102600,
      op_exp_sanity: 48.28,
      wp_exp_daily: 100800,
      wp_exp_sanity: 47.44,
      total_exp_sanity: 95.72,
      clue_daily: 3.888,
      grow_items: [
        { kind: "crystal", grade: "gold", slots: 6, eq_hours: 150.5, daily_units: 1.2 },
        { kind: "fungus", grade: "gold", slots: 3, eq_hours: 0, daily_units: 0 },
      ],
    },
    ...overrides,
  };
}

async function flushMicrotasks(ticks = 6): Promise<void> {
  for (let i = 0; i < ticks; i++) {
    await Promise.resolve();
  }
}

describe("DijiangStore regressions (D-P0-2, D-P0-3, D-P0-6, D-P1-3, P2 #17)", () => {
  beforeEach(() => {
    vi.stubGlobal("Worker", MockWorker);
    rpcLog.length = 0;
    pendingResponders.length = 0;
    autoResolveOutput = null;
  });

  afterEach(async () => {
    vi.useRealTimers();
    const { dijiangStore } = await import("#lib/stores/dijiang.svelte");
    const { appHistory } = await import("#lib/stores/history.svelte");
    dijiangStore.dispose();
    appHistory.clear();
  });

  it("D-P0-2: single-click quick snipe actually dispatches solve and restores daily via baselineFingerprint", async () => {
    vi.useFakeTimers();
    const { dijiangStore } = await import("#lib/stores/dijiang.svelte");
    const { rosterStore } = await import("#lib/stores/roster.svelte");
    rosterStore.applyMaxedAll();

    const dailyOut = makeSolveOutput({
      production: { ...makeSolveOutput().production, clue_daily: 3.888 },
    });
    const snipeOut = makeSolveOutput({
      production: { ...makeSolveOutput().production, clue_daily: 3.5 },
    });

    autoResolveOutput = (_m, payload) => {
      const p = payload as { clue_policy?: { snipe_clues?: number[] } };
      return (p.clue_policy?.snipe_clues?.length ?? 0) > 0 ? snipeOut : dailyOut;
    };

    // Initial daily solve populates baseline + baselineFingerprint
    await dijiangStore.runSolve();
    flushSync();
    expect(rpcLog.length).toBe(1);
    expect(dijiangStore.baseline).toEqual(dailyOut);

    // Single click "缺4" -> MUST fire solve after 120ms debounce (never self-cancel!)
    const cfg4 = {
      ...dijiangStore.config,
      cluePolicy: { ...dijiangStore.config.cluePolicy, snipe_clues: [4] },
    };
    dijiangStore.runQuickSnipe(cfg4, false);
    await vi.advanceTimersByTimeAsync(150);
    await flushMicrotasks();
    flushSync();

    expect(rpcLog.length).toBe(2);
    expect(dijiangStore.result).toEqual(snipeOut);

    // Clear snipe -> restores daily baseline instantly WITHOUT new worker RPC
    const cfgDaily = {
      ...dijiangStore.config,
      cluePolicy: { ...dijiangStore.config.cluePolicy, snipe_clues: [] },
    };
    dijiangStore.runQuickSnipe(cfgDaily, false);
    await vi.advanceTimersByTimeAsync(150);
    await flushMicrotasks();
    flushSync();

    expect(rpcLog.length).toBe(2);
    expect(dijiangStore.result).toEqual(dailyOut);
    expect(dijiangStore.verifiedDailyOutput?.clueDaily).toBe(3.888);

    // If config changed while sniping, clearing snipe must NOT restore stale baseline
    dijiangStore.runQuickSnipe(cfg4, false);
    await vi.advanceTimersByTimeAsync(150);
    await flushMicrotasks();
    expect(rpcLog.length).toBe(3);

    dijiangStore.updateConfig((cur) => ({ ...cur, mfg: ["wp_exp", "wp_exp"] }));
    dijiangStore.runQuickSnipe(
      {
        ...dijiangStore.config,
        cluePolicy: { ...dijiangStore.config.cluePolicy, snipe_clues: [] },
      },
      false,
    );
    await vi.advanceTimersByTimeAsync(150);
    await flushMicrotasks();
    expect(rpcLog.length).toBe(4);
  });

  it("D-P0-3: runManualEvaluate snapshots Svelte 5 Proxy assist payloads before postMessage", async () => {
    const { dijiangStore } = await import("#lib/stores/dijiang.svelte");
    const { rosterStore } = await import("#lib/stores/roster.svelte");
    rosterStore.applyMaxedAll();

    const out = makeSolveOutput();
    autoResolveOutput = (method) =>
      method === "evaluate"
        ? makeSolveOutput({
            rooms: [{ ...out.rooms[0]!, hour: 14 }],
          })
        : out;
    await dijiangStore.runSolve();
    flushSync();

    // Pass reactive result.rooms[0].assist directly — MockWorker.postMessage runs structuredClone!
    const room = dijiangStore.result!.rooms[0];
    await dijiangStore.runManualEvaluate([
      {
        room_key: "control_center",
        hour: 12,
        a: [...dijiangStore.result!.center!.a],
        b: [...dijiangStore.result!.center!.b],
        assist: null,
      },
      {
        room_key: room.room_key,
        hour: 14,
        a: [...room.a],
        b: [...room.b],
        assist: room.assist,
      },
    ]);
    flushSync();
    expect(dijiangStore.lastError).toBeNull();
    expect(rpcLog.at(-1)?.method).toBe("evaluate");
    expect(dijiangStore.result?.rooms[0]?.hour).toBe(14);
    expect(dijiangStore.solvedResult?.rooms[0]?.hour).toBe(12);
  });

  it("D-P0-6: verifiedDailyOutput exposes per-kind grow hours and returns null when stale or unverified", async () => {
    const { dijiangStore } = await import("#lib/stores/dijiang.svelte");
    const { rosterStore } = await import("#lib/stores/roster.svelte");
    rosterStore.applyMaxedAll();

    dijiangStore.result = null;
    flushSync();
    expect(dijiangStore.verifiedDailyOutput).toBeNull();

    // Unverified result must never leak into verifiedDailyOutput
    autoResolveOutput = () => makeSolveOutput({ verified: false });
    await dijiangStore.runSolve();
    flushSync();
    expect((dijiangStore.result as DijiangSolveOutput | null)?.verified).toBe(false);
    expect(dijiangStore.verifiedDailyOutput).toBeNull();

    // Verified fresh result exposes exact per-kind grow eq_hours (including explicit 0!)
    autoResolveOutput = () => makeSolveOutput({ verified: true });
    await dijiangStore.runSolve();
    flushSync();
    expect(dijiangStore.verifiedDailyOutput).toMatchObject({
      opExpDaily: 102600,
      wpExpDaily: 100800,
      clueDaily: 3.888,
      growLevel: dijiangStore.config.levels.grow,
      growDailyEqHoursByKind: { crystal: 150.5, fungus: 0, mineral: 0 },
      growDailyEqHoursTotal: 150.5,
    });

    // Editing config marks result stale -> verifiedDailyOutput becomes null immediately
    dijiangStore.updateConfig((cur) => ({ ...cur, assist: !cur.assist }));
    flushSync();
    expect(dijiangStore.isResultStale).toBe(true);
    expect(dijiangStore.verifiedDailyOutput).toBeNull();
  });

  it("D-P1-3: runManualEvaluate preempting runSolve never leaves solving stuck true", async () => {
    const { dijiangStore } = await import("#lib/stores/dijiang.svelte");
    const { rosterStore } = await import("#lib/stores/roster.svelte");
    rosterStore.applyMaxedAll();

    // Keep solve pending (manual responders)
    autoResolveOutput = null;
    const solvePromise = dijiangStore.runSolve();
    await flushMicrotasks();
    expect(dijiangStore.solving).toBe(true);
    expect(rpcLog.length).toBe(1);
    const solveWorker = rpcLog[0].worker;

    // Preempt with runManualEvaluate while runSolve is still in flight
    const manualPromise = dijiangStore.runManualEvaluate([
      {
        room_key: "control_center",
        hour: 12,
        a: [OPERATOR_ID.perlica],
        b: [OPERATOR_ID.arclight],
        assist: null,
      },
    ]);
    await flushMicrotasks();
    expect(solveWorker.terminated).toBe(true);
    expect(rpcLog.length).toBe(2);

    // Resolve manual evaluate
    const manualResponder = pendingResponders[1];
    manualResponder(makeSolveOutput());
    await Promise.all([solvePromise, manualPromise]);
    flushSync();

    expect(dijiangStore.solving).toBe(false);
    expect(dijiangStore.verifiedDailyOutput).not.toBeNull();
  });

  it("P2 #17: ensureInitialSolve retries after an initial empty-roster attempt", async () => {
    const { dijiangStore } = await import("#lib/stores/dijiang.svelte");
    const { rosterStore } = await import("#lib/stores/roster.svelte");

    // Start with empty roster
    dijiangStore.result = null;
    for (const id of Object.keys(rosterStore.roster) as Array<keyof typeof rosterStore.roster>) {
      rosterStore.updateEntry(id, { owned: false });
    }
    flushSync();

    autoResolveOutput = () => makeSolveOutput();
    await dijiangStore.ensureInitialSolve();
    expect(rpcLog.length).toBe(0);
    expect(dijiangStore.result).toBeNull();

    // User later enables operators and revisits page -> ensureInitialSolve MUST retry
    rosterStore.applyMaxedAll();
    flushSync();
    await dijiangStore.ensureInitialSolve();
    flushSync();
    expect(rpcLog.length).toBe(1);
    expect(dijiangStore.verifiedDailyOutput).not.toBeNull();
  });

  it("P1-12: computes daily baseline automatically on snipe reload and prunes unowned operator locks before solve", async () => {
    vi.useFakeTimers();
    const { dijiangStore } = await import("#lib/stores/dijiang.svelte");
    const { rosterStore } = await import("#lib/stores/roster.svelte");
    rosterStore.applyMaxedAll();

    const dailyOut = makeSolveOutput({
      center: {
        hour: 12,
        a: [OPERATOR_ID.perlica],
        b: [],
        recovery_a: 0,
        recovery_b: 0,
        timeline: [],
        mood_curves: [],
      },
      rooms: [
        {
          ...makeSolveOutput().rooms[0]!,
          room_key: "manufacture1",
          category: "op_exp",
          hour: 12,
          a: [OPERATOR_ID.arclight],
          b: [],
        },
      ],
      production: { ...makeSolveOutput().production, clue_daily: 3.888 },
    });
    const snipeOut = makeSolveOutput({
      center: {
        hour: 12,
        a: [OPERATOR_ID.arclight],
        b: [],
        recovery_a: 0,
        recovery_b: 0,
        timeline: [],
        mood_curves: [],
      },
      rooms: [
        {
          ...makeSolveOutput().rooms[0]!,
          room_key: "manufacture1",
          category: "op_exp",
          hour: 16,
          a: [OPERATOR_ID.perlica],
          b: [],
        },
      ],
      production: { ...makeSolveOutput().production, clue_daily: 3.5 },
    });

    autoResolveOutput = (_m, payload) => {
      const p = payload as { clue_policy?: { snipe_clues?: number[]; snipe_mode?: string } };
      if ((p.clue_policy?.snipe_clues?.length ?? 0) > 0) {
        return p.clue_policy?.snipe_mode === "zero_loss"
          ? { ...snipeOut, baseline: dailyOut }
          : snipeOut;
      }
      return dailyOut;
    };

    // Simulate reload with persisted snipe_clues=[4], baseline=null, and a stale lock on an unowned operator
    rosterStore.updateEntry(OPERATOR_ID.arclight, { owned: false });
    dijiangStore.baseline = null;
    dijiangStore.result = null;
    dijiangStore.updateConfig((cur) => ({
      ...cur,
      cluePolicy: { ...cur.cluePolicy, snipe_clues: [4] },
      locks: [
        {
          room_key: "reception",
          hour: null,
          locked_a: [OPERATOR_ID.arclight],
          locked_b: [],
        },
      ],
    }));

    await dijiangStore.runSolve();
    flushSync();

    // Stale unowned lock on Arclight was pruned; zero_loss snipe runs in 1 RPC and caches Rust's embedded daily baseline!
    expect(dijiangStore.config.locks).toEqual([]);
    expect(rpcLog.length).toBe(1);
    expect((rpcLog[0]!.payload as { locks: unknown[] }).locks).toEqual([]);
    expect(
      (rpcLog[0]!.payload as { clue_policy: { snipe_clues: number[] } }).clue_policy
        .snipe_clues,
    ).toEqual([4]);
    expect(dijiangStore.baseline).toEqual(dailyOut);
    expect(dijiangStore.result).toEqual({ ...snipeOut, baseline: dailyOut });

    // Re-own Arclight, reset baseline=null to simulate reload, and toggle keepOtherRooms=true directly
    rosterStore.updateEntry(OPERATOR_ID.arclight, { owned: true });
    dijiangStore.baseline = null;
    rpcLog.length = 0;

    dijiangStore.runQuickSnipe(dijiangStore.config, true);
    await vi.advanceTimersByTimeAsync(150);
    await flushMicrotasks();
    flushSync();

    // Must solve dailyOut first and lock manufacture1 to dailyOut (Arclight @ 12h), NOT snipeOut (Perlica @ 16h)!
    expect(rpcLog.length).toBe(2);
    const snipePayloadLocks = (
      rpcLog[1]!.payload as {
        locks: Array<{ room_key: string; hour: number; locked_a: string[] }>;
      }
    ).locks;
    const mfgLock = snipePayloadLocks.find((l) => l.room_key === "manufacture1");
    expect(mfgLock).toMatchObject({
      room_key: "manufacture1",
      hour: 12,
      locked_a: [OPERATOR_ID.arclight],
    });
  });

  it("scheduleAutoSolve batches rapid edits, respects quick-snipe & manual evaluate, and avoids looping on error", async () => {
    vi.useFakeTimers();
    const { dijiangStore } = await import("#lib/stores/dijiang.svelte");
    const { rosterStore } = await import("#lib/stores/roster.svelte");
    rosterStore.applyMaxedAll();
    dijiangStore.updateConfig(defaultDijiangConfig());
    dijiangStore.setKeepOtherRooms(false);
    dijiangStore.clearManualAssignments();
    dijiangStore.baseline = null;
    dijiangStore.solvedResult = null;
    dijiangStore.result = null;

    const out = makeSolveOutput();
    autoResolveOutput = () => out;
    await dijiangStore.runSolve();
    flushSync();
    expect(rpcLog.length).toBe(1);

    // Rapid config edits collapse into a single debounced solve
    dijiangStore.updateConfig((cur) => ({ ...cur, assist: !cur.assist }));
    dijiangStore.scheduleAutoSolve();
    dijiangStore.updateConfig((cur) => ({ ...cur, mfg: ["wp_exp", "wp_exp"] }));
    dijiangStore.scheduleAutoSolve();
    expect(dijiangStore.pendingAutoSolve).toBe(true);
    expect(rpcLog.length).toBe(1);

    await vi.advanceTimersByTimeAsync(260);
    await flushMicrotasks();
    flushSync();
    expect(rpcLog.length).toBe(2);
    expect(dijiangStore.pendingAutoSolve).toBe(false);
    expect(dijiangStore.isResultStale).toBe(false);

    // Manual evaluate invoked right after pruning a lock must not be clobbered by scheduleAutoSolve
    dijiangStore.updateConfig((cur) => ({
      ...cur,
      locks: [
        {
          room_key: "reception",
          hour: null,
          locked_a: [OPERATOR_ID.arclight],
          locked_b: [],
        },
      ],
    }));
    const evalPromise = dijiangStore.runManualEvaluate([
      {
        room_key: "control_center",
        hour: 12,
        a: [OPERATOR_ID.perlica],
        b: [OPERATOR_ID.arclight],
        assist: null,
      },
    ]);
    dijiangStore.scheduleAutoSolve();
    await evalPromise;
    await vi.advanceTimersByTimeAsync(300);
    await flushMicrotasks();
    flushSync();
    expect(rpcLog.length).toBe(3);
    expect(rpcLog.at(-1)?.method).toBe("evaluate");

    // Calling scheduleAutoSolve while quick-snipe is already scheduled must not duplicate or clobber it
    dijiangStore.runQuickSnipe(
      {
        ...dijiangStore.config,
        cluePolicy: { ...dijiangStore.config.cluePolicy, snipe_clues: [4] },
      },
      true,
    );
    dijiangStore.scheduleAutoSolve();
    await vi.advanceTimersByTimeAsync(260);
    await flushMicrotasks();
    flushSync();
    expect(rpcLog.length).toBe(4);

    // Clear snipe before testing failed solve non-looping behavior
    dijiangStore.runQuickSnipe(
      {
        ...dijiangStore.config,
        cluePolicy: { ...dijiangStore.config.cluePolicy, snipe_clues: [] },
      },
      false,
    );
    await vi.advanceTimersByTimeAsync(260);
    await flushMicrotasks();
    const countBeforeFailure = rpcLog.length;

    // Failed solve records failedFingerprint so repeated scheduleAutoSolve does not loop, until next edit
    autoResolveOutput = () => makeSolveOutput({ ok: false, error: { code: "no_feasible_schedule" } });
    dijiangStore.updateConfig((cur) => ({ ...cur, assist: !cur.assist }));
    dijiangStore.scheduleAutoSolve();
    await vi.advanceTimersByTimeAsync(260);
    await flushMicrotasks();
    flushSync();
    expect(rpcLog.length).toBe(countBeforeFailure + 1);

    dijiangStore.scheduleAutoSolve();
    await vi.advanceTimersByTimeAsync(300);
    await flushMicrotasks();
    expect(rpcLog.length).toBe(countBeforeFailure + 1);

    // Reverting to the already-valid config clears lastError without redundant RPC
    dijiangStore.updateConfig((cur) => ({ ...cur, assist: !cur.assist }));
    dijiangStore.scheduleAutoSolve();
    flushSync();
    expect(dijiangStore.lastError).toBeNull();
    expect(rpcLog.length).toBe(countBeforeFailure + 1);

    // Editing to a brand-new config automatically retries
    autoResolveOutput = () => out;
    dijiangStore.updateConfig((cur) => ({ ...cur, mfg: ["op_exp", "op_exp"] }));
    dijiangStore.scheduleAutoSolve();
    await vi.advanceTimersByTimeAsync(260);
    await flushMicrotasks();
    flushSync();
    expect(rpcLog.length).toBe(countBeforeFailure + 2);
    expect(dijiangStore.lastError).toBeNull();

    // Toggling a setting ON, starting an in-flight solve, then reverting OFF before completion
    // MUST immediately terminate the obsolete worker and keep the settled result fresh (not stale).
    autoResolveOutput = null;
    pendingResponders.length = 0;
    const prevAssist = dijiangStore.config.assist;
    dijiangStore.updateConfig((cur) => ({ ...cur, assist: !prevAssist }));
    dijiangStore.scheduleAutoSolve();
    await vi.advanceTimersByTimeAsync(260);
    await flushMicrotasks();
    expect(dijiangStore.solving).toBe(true);
    const inFlightWorker = rpcLog.at(-1)!.worker;
    const staleResponder = pendingResponders.at(-1)!;

    // Revert back to prevAssist while the assist=!prevAssist solve is still in flight
    dijiangStore.updateConfig((cur) => ({ ...cur, assist: prevAssist }));
    dijiangStore.scheduleAutoSolve();
    flushSync();
    expect(inFlightWorker.terminated).toBe(true);
    expect(dijiangStore.solving).toBe(false);
    expect(dijiangStore.isResultStale).toBe(false);

    // Even if the obsolete responder fired late, it cannot overwrite the settled result
    staleResponder(makeSolveOutput({ production: { ...out.production, clue_daily: 9.999 } }));
    await flushMicrotasks();
    flushSync();
    expect((dijiangStore.result as DijiangSolveOutput | null)?.production.clue_daily).toBe(
      out.production.clue_daily,
    );
    expect(dijiangStore.isResultStale).toBe(false);
  });
});

describe("DijiangStore unified appHistory undo/redo", () => {
  beforeEach(async () => {
    vi.stubGlobal("Worker", MockWorker);
    rpcLog.length = 0;
    pendingResponders.length = 0;
    autoResolveOutput = null;

    const { dijiangStore } = await import("#lib/stores/dijiang.svelte");
    const { rosterStore } = await import("#lib/stores/roster.svelte");
    const { appHistory } = await import("#lib/stores/history.svelte");
    dijiangStore.dispose();
    rosterStore.applyMaxedAll();
    dijiangStore.updateConfig(defaultDijiangConfig());
    dijiangStore.setShiftStartHour(0);
    dijiangStore.setKeepOtherRooms(false);
    dijiangStore.clearManualAssignments();
    dijiangStore.baseline = null;
    dijiangStore.solvedResult = null;
    dijiangStore.result = null;
    dijiangStore.lastError = null;
    appHistory.clear();
    rpcLog.length = 0;
  });

  afterEach(async () => {
    vi.useRealTimers();
    const { dijiangStore } = await import("#lib/stores/dijiang.svelte");
    const { appHistory } = await import("#lib/stores/history.svelte");
    dijiangStore.dispose();
    appHistory.clear();
  });

  it("supports undo and redo for facility, recipe, shift start, clue snipe, and weight edits", async () => {
    vi.useFakeTimers();
    const { dijiangStore } = await import("#lib/stores/dijiang.svelte");
    const { appHistory } = await import("#lib/stores/history.svelte");

    const dailyOut = makeSolveOutput({
      production: { ...makeSolveOutput().production, clue_daily: 3.888 },
    });
    const snipeOut = makeSolveOutput({
      production: { ...makeSolveOutput().production, clue_daily: 3.5 },
    });
    autoResolveOutput = (_m, payload) => {
      const p = payload as { clue_policy?: { snipe_clues?: number[] } };
      return (p.clue_policy?.snipe_clues?.length ?? 0) > 0 ? snipeOut : dailyOut;
    };

    await dijiangStore.runSolve();
    flushSync();
    expect(appHistory.undoCount).toBe(0);

    // 1) Facility level edit
    const txLevel = dijiangStore.updateConfig((prev) => ({
      ...prev,
      levels: { ...prev.levels, guest: 2 },
    }));
    expect(txLevel).not.toBeNull();
    expect(appHistory.undoEntry?.label).toBe("调整舱室等级");
    expect(appHistory.undoEntry?.label).not.toContain("\u00b7");

    // 2) Recipe edit
    await vi.advanceTimersByTimeAsync(700);
    await flushMicrotasks();
    const txMfg = dijiangStore.updateConfig((prev) => ({
      ...prev,
      mfg: ["wp_exp", "wp_exp"],
    }));
    expect(txMfg).not.toBeNull();
    expect(appHistory.undoEntry?.label).toBe("调整制造舱配方");

    // 3) Shift start hour edit
    await vi.advanceTimersByTimeAsync(700);
    const txStart = dijiangStore.setShiftStartHour(4);
    expect(txStart).not.toBeNull();
    expect(dijiangStore.shiftStartHour).toBe(4);
    expect(appHistory.undoEntry?.label).toBe("调整排班起始时刻");
    // No-op returns null and does not push history
    expect(dijiangStore.setShiftStartHour(4)).toBeNull();

    // 4) Weight edit
    await vi.advanceTimersByTimeAsync(700);
    const txWeight = dijiangStore.updateConfig((prev) => ({
      ...prev,
      weights: { ...prev.weights, clue: 2.5 },
    }));
    expect(txWeight).not.toBeNull();
    expect(appHistory.undoEntry?.label).toBe("调整线索权重");

    // 5) Quick snipe + keepOtherRooms atomically
    await vi.advanceTimersByTimeAsync(700);
    await flushMicrotasks();
    const txSnipe = dijiangStore.runQuickSnipe(
      {
        ...dijiangStore.config,
        cluePolicy: { ...dijiangStore.config.cluePolicy, snipe_clues: [4] },
      },
      true,
    );
    expect(txSnipe).not.toBeNull();
    expect(dijiangStore.config.cluePolicy.snipe_clues).toEqual([4]);
    expect(dijiangStore.keepOtherRooms).toBe(true);
    expect(appHistory.undoCount).toBe(5);

    await vi.advanceTimersByTimeAsync(200);
    await flushMicrotasks();
    expect(dijiangStore.result).toEqual(snipeOut);

    // Undo step 5 (snipe + keepOtherRooms together)
    appHistory.undo();
    expect(dijiangStore.config.cluePolicy.snipe_clues).toEqual([]);
    expect(dijiangStore.keepOtherRooms).toBe(false);
    await flushMicrotasks();
    await vi.advanceTimersByTimeAsync(260);
    await flushMicrotasks();
    expect(dijiangStore.result).toEqual(dailyOut);

    // Undo step 4 (weight)
    appHistory.undo();
    expect(dijiangStore.config.weights.clue).toBe(1.0);

    // Undo step 3 (shift start)
    appHistory.undo();
    expect(dijiangStore.shiftStartHour).toBe(0);

    // Undo step 2 (recipe)
    appHistory.undo();
    expect(dijiangStore.config.mfg).toEqual(["op_exp", "wp_exp"]);

    // Undo step 1 (facility level)
    appHistory.undo();
    expect(dijiangStore.config.levels.guest).toBe(3);
    expect(appHistory.canUndo).toBe(false);
    expect(appHistory.redoCount).toBe(5);

    // Redo all 5 steps back
    for (let i = 0; i < 5; i++) {
      appHistory.redo();
    }
    expect(dijiangStore.config.levels.guest).toBe(2);
    expect(dijiangStore.config.mfg).toEqual(["wp_exp", "wp_exp"]);
    expect(dijiangStore.shiftStartHour).toBe(4);
    expect(dijiangStore.config.weights.clue).toBe(2.5);
    expect(dijiangStore.config.cluePolicy.snipe_clues).toEqual([4]);
    expect(dijiangStore.keepOtherRooms).toBe(true);
    await flushMicrotasks();
    await vi.advanceTimersByTimeAsync(260);
    await flushMicrotasks();
    expect(dijiangStore.result).toEqual(snipeOut);
  });

  it("coalesces rapid weight, grow, shift-start, clue-snipe, and manual-hour edits via mergeKey", async () => {
    vi.useFakeTimers();
    const { dijiangStore } = await import("#lib/stores/dijiang.svelte");
    const { appHistory } = await import("#lib/stores/history.svelte");

    autoResolveOutput = () => makeSolveOutput();
    await dijiangStore.runSolve();
    flushSync();

    // Rapid weight edits coalesce into 1 step
    const w1 = dijiangStore.updateConfig((p) => ({
      ...p,
      weights: { ...p.weights, clue: 1.5 },
    }));
    await vi.advanceTimersByTimeAsync(100);
    const w2 = dijiangStore.updateConfig((p) => ({
      ...p,
      weights: { ...p.weights, clue: 2.0 },
    }));
    await vi.advanceTimersByTimeAsync(100);
    const w3 = dijiangStore.updateConfig((p) => ({
      ...p,
      weights: { ...p.weights, clue: 2.5 },
    }));
    expect(w1).not.toBeNull();
    expect(w2).toBe(w1);
    expect(w3).toBe(w1);
    expect(appHistory.undoCount).toBe(1);

    appHistory.undo();
    expect(dijiangStore.config.weights.clue).toBe(1.0);
    appHistory.redo();
    expect(dijiangStore.config.weights.clue).toBe(2.5);

    // Rapid grow plot edits coalesce into 1 step
    await vi.advanceTimersByTimeAsync(700);
    const g1 = dijiangStore.updateConfig((p) => ({
      ...p,
      grow: { crystal: 7, fungus: 2, mineral: 0 },
    }));
    await vi.advanceTimersByTimeAsync(100);
    const g2 = dijiangStore.updateConfig((p) => ({
      ...p,
      grow: { crystal: 5, fungus: 4, mineral: 0 },
    }));
    expect(g2).toBe(g1);
    expect(appHistory.undoCount).toBe(2);
    appHistory.undo();
    expect(dijiangStore.config.grow).toEqual({ crystal: 9, fungus: 0, mineral: 0 });

    // Rapid shift start hour edits coalesce into 1 step
    await vi.advanceTimersByTimeAsync(700);
    const s1 = dijiangStore.setShiftStartHour(2);
    await vi.advanceTimersByTimeAsync(100);
    const s2 = dijiangStore.setShiftStartHour(6);
    await vi.advanceTimersByTimeAsync(100);
    const s3 = dijiangStore.setShiftStartHour(8);
    expect(s2).toBe(s1);
    expect(s3).toBe(s1);
    expect(appHistory.undoCount).toBe(2);
    appHistory.undo();
    expect(dijiangStore.shiftStartHour).toBe(0);

    // Rapid quick-snipe clue additions coalesce into 1 step
    await vi.advanceTimersByTimeAsync(700);
    const sn1 = dijiangStore.runQuickSnipe(
      {
        ...dijiangStore.config,
        cluePolicy: { ...dijiangStore.config.cluePolicy, snipe_clues: [2] },
      },
      false,
    );
    await vi.advanceTimersByTimeAsync(80);
    const sn2 = dijiangStore.runQuickSnipe(
      {
        ...dijiangStore.config,
        cluePolicy: { ...dijiangStore.config.cluePolicy, snipe_clues: [2, 5] },
      },
      false,
    );
    expect(sn2).toBe(sn1);
    expect(appHistory.undoCount).toBe(2);
    appHistory.undo();
    expect(dijiangStore.config.cluePolicy.snipe_clues).toEqual([]);

    // Rapid manual room hour slider steps coalesce into 1 step, then after merge window create a new step
    await vi.advanceTimersByTimeAsync(700);
    await flushMicrotasks();
    const h1 = dijiangStore.setManualRoomHour("reception", 14);
    await vi.advanceTimersByTimeAsync(100);
    const h2 = dijiangStore.setManualRoomHour("reception", 16);
    expect(h1).not.toBeNull();
    expect(h2).toBe(h1);
    expect(appHistory.undoCount).toBe(2);

    await vi.advanceTimersByTimeAsync(700);
    const h3 = dijiangStore.setManualRoomHour("reception", 18);
    expect(h3).not.toBe(h1);
    expect(appHistory.undoCount).toBe(3);

    appHistory.undo();
    expect(
      dijiangStore.manualAssignments?.find((a) => a.room_key === "reception")?.hour,
    ).toBe(16);
    appHistory.undo();
    expect(dijiangStore.manualAssignments).toBeNull();
  });

  it("atomically undoes and redoes manual operator swap together with pruned conflicting locks in a single step", async () => {
    const { dijiangStore } = await import("#lib/stores/dijiang.svelte");
    const { appHistory } = await import("#lib/stores/history.svelte");

    const baseOut = makeSolveOutput();
    autoResolveOutput = (method, payload) => {
      if (method === "evaluate") {
        const p = payload as {
          assignments: Array<{
            room_key: string;
            hour: number;
            a: typeof baseOut.center extends null ? never : NonNullable<typeof baseOut.center>["a"];
            b: typeof baseOut.center extends null ? never : NonNullable<typeof baseOut.center>["b"];
          }>;
        };
        const centerAsgn = p.assignments.find((a) => a.room_key === "control_center")!;
        const recAsgn = p.assignments.find((a) => a.room_key === "reception")!;
        return makeSolveOutput({
          center: {
            ...baseOut.center!,
            hour: centerAsgn.hour,
            a: [...centerAsgn.a],
            b: [...centerAsgn.b],
          },
          rooms: [
            {
              ...baseOut.rooms[0]!,
              hour: recAsgn.hour,
              a: [...recAsgn.a],
              b: [...recAsgn.b],
            },
          ],
        });
      }
      return baseOut;
    };

    // Seed a lock on reception shift A = arclight and solve
    dijiangStore.updateConfig((prev) => ({
      ...prev,
      locks: [
        {
          room_key: "reception",
          hour: 12,
          locked_a: [OPERATOR_ID.arclight],
          locked_b: [],
        },
      ],
    }));
    await dijiangStore.runSolve();
    flushSync();
    appHistory.clear();
    rpcLog.length = 0;

    // Swap reception A (arclight) <-> control_center A (perlica):
    // must update manualAssignments AND prune arclight from reception.locked_a in ONE step!
    const txId = dijiangStore.swapManualOperator(
      "reception",
      "A",
      OPERATOR_ID.arclight,
      OPERATOR_ID.perlica,
    );
    await dijiangStore.waitForIdle();
    await flushMicrotasks();
    flushSync();

    expect(txId).not.toBeNull();
    expect(appHistory.undoCount).toBe(1);
    expect(dijiangStore.hasManualEdits).toBe(true);
    expect(dijiangStore.config.locks).toEqual([
      {
        room_key: "reception",
        hour: 12,
        locked_a: [],
        locked_b: [],
      },
    ]);
    expect(dijiangStore.result?.rooms[0]?.a).toEqual([OPERATOR_ID.perlica]);
    expect(dijiangStore.result?.center?.a).toEqual([OPERATOR_ID.arclight]);
    expect(rpcLog.at(-1)?.method).toBe("evaluate");

    const rpcsBeforeUndo = rpcLog.length;

    // Single undo MUST restore BOTH manualAssignments (= null) AND pruned lock (arclight),
    // and immediately restore the auto-solved schedule without extra solver RPC!
    appHistory.undo();
    await flushMicrotasks();
    flushSync();

    expect(dijiangStore.hasManualEdits).toBe(false);
    expect(dijiangStore.manualAssignments).toBeNull();
    expect(dijiangStore.config.locks).toEqual([
      {
        room_key: "reception",
        hour: 12,
        locked_a: [OPERATOR_ID.arclight],
        locked_b: [],
      },
    ]);
    expect(dijiangStore.result?.rooms[0]?.a).toEqual([OPERATOR_ID.arclight]);
    expect(dijiangStore.result?.center?.a).toEqual([OPERATOR_ID.perlica]);
    expect(rpcLog.length).toBe(rpcsBeforeUndo);

    // Single redo MUST re-apply manual swap, re-prune lock, and re-evaluate!
    appHistory.redo();
    await flushMicrotasks();
    await dijiangStore.waitForIdle();
    await flushMicrotasks();
    flushSync();

    expect(dijiangStore.hasManualEdits).toBe(true);
    expect(dijiangStore.config.locks).toEqual([
      {
        room_key: "reception",
        hour: 12,
        locked_a: [],
        locked_b: [],
      },
    ]);
    expect(dijiangStore.result?.rooms[0]?.a).toEqual([OPERATOR_ID.perlica]);
    expect(dijiangStore.result?.center?.a).toEqual([OPERATOR_ID.arclight]);
    expect(rpcLog.length).toBe(rpcsBeforeUndo + 1);
    expect(rpcLog.at(-1)?.method).toBe("evaluate");
  });

  it("atomically clears and restores manualAssignments on updateConfig (including archive replace) and clearManualAssignments", async () => {
    vi.useFakeTimers();
    const { dijiangStore } = await import("#lib/stores/dijiang.svelte");
    const { appHistory } = await import("#lib/stores/history.svelte");

    const baseOut = makeSolveOutput();
    autoResolveOutput = (method, payload) => {
      if (method === "evaluate") {
        const p = payload as {
          assignments: Array<{ room_key: string; hour: number }>;
        };
        const recHour =
          p.assignments.find((a) => a.room_key === "reception")?.hour ?? 12;
        return makeSolveOutput({
          rooms: [{ ...baseOut.rooms[0]!, hour: recHour }],
        });
      }
      return baseOut;
    };

    await dijiangStore.runSolve();
    flushSync();
    appHistory.clear();

    // 1) Make a manual hour edit -> 15h
    const txHour = dijiangStore.setManualRoomHour("reception", 15);
    await dijiangStore.waitForIdle();
    await flushMicrotasks();
    flushSync();
    expect(txHour).not.toBeNull();
    expect(dijiangStore.hasManualEdits).toBe(true);
    expect(dijiangStore.result?.rooms[0]?.hour).toBe(15);

    // 2) clearManualAssignments() is reversible via appHistory
    const txClear = dijiangStore.clearManualAssignments();
    expect(txClear).not.toBeNull();
    expect(dijiangStore.hasManualEdits).toBe(false);
    expect(dijiangStore.result?.rooms[0]?.hour).toBe(12);
    expect(dijiangStore.clearManualAssignments()).toBeNull();

    // Undo clearManualAssignments restores 15h and re-evaluates
    appHistory.undo();
    await flushMicrotasks();
    await dijiangStore.waitForIdle();
    await flushMicrotasks();
    flushSync();
    expect(dijiangStore.hasManualEdits).toBe(true);
    expect(dijiangStore.result?.rooms[0]?.hour).toBe(15);

    // 3) Archive/full config updateConfig(nextConfig) clears manualAssignments in the SAME transaction
    const archiveCfg = {
      ...defaultDijiangConfig(),
      assist: true,
      mfg: ["wp_exp", "wp_exp"] as ["wp_exp", "wp_exp"],
    };
    const countBeforeReplace = appHistory.undoCount;
    const txArchive = dijiangStore.updateConfig(archiveCfg);
    expect(txArchive).not.toBeNull();
    expect(appHistory.undoCount).toBe(countBeforeReplace + 1);
    expect(dijiangStore.config.assist).toBe(true);
    expect(dijiangStore.config.mfg).toEqual(["wp_exp", "wp_exp"]);
    expect(dijiangStore.manualAssignments).toBeNull();

    await vi.advanceTimersByTimeAsync(260);
    await flushMicrotasks();
    flushSync();
    expect(dijiangStore.result?.rooms[0]?.hour).toBe(12);

    // Single undo restores BOTH previous config AND manualAssignments (15h) and re-evaluates!
    appHistory.undo();
    await flushMicrotasks();
    await dijiangStore.waitForIdle();
    await flushMicrotasks();
    flushSync();
    expect(dijiangStore.config.assist).toBe(false);
    expect(dijiangStore.config.mfg).toEqual(["op_exp", "wp_exp"]);
    expect(dijiangStore.hasManualEdits).toBe(true);
    expect(
      dijiangStore.manualAssignments?.find((a) => a.room_key === "reception")?.hour,
    ).toBe(15);
    expect(dijiangStore.result?.rooms[0]?.hour).toBe(15);

    // Redo re-applies archiveCfg and clears manualAssignments again!
    appHistory.redo();
    await flushMicrotasks();
    await vi.advanceTimersByTimeAsync(260);
    await flushMicrotasks();
    flushSync();
    expect(dijiangStore.config.assist).toBe(true);
    expect(dijiangStore.manualAssignments).toBeNull();
    expect(dijiangStore.result?.rooms[0]?.hour).toBe(12);
  });

  it("prunes stale locks silently via setSilent without polluting appHistory or clearing redo stack", async () => {
    const { dijiangStore } = await import("#lib/stores/dijiang.svelte");
    const { rosterStore } = await import("#lib/stores/roster.svelte");
    const { appHistory } = await import("#lib/stores/history.svelte");

    autoResolveOutput = () => makeSolveOutput();

    // Establish 2 history steps and undo 1 so both undoCount and redoCount are non-zero
    dijiangStore.updateConfig((prev) => ({
      ...prev,
      locks: [
        {
          room_key: "reception",
          hour: null,
          locked_a: [OPERATOR_ID.arclight],
          locked_b: [],
        },
      ],
    }));
    dijiangStore.updateConfig((prev) => ({ ...prev, assist: true }));
    appHistory.undo();

    expect(appHistory.undoCount).toBe(1);
    expect(appHistory.redoCount).toBe(1);
    expect(dijiangStore.config.locks).toHaveLength(1);

    // Silent prune directly via pruneLocksForOwnedOperators
    const prunedDirect = dijiangStore.pruneLocksForOwnedOperators(
      new Set([OPERATOR_ID.perlica]),
    );
    expect(prunedDirect).toBe(true);
    expect(dijiangStore.config.locks).toEqual([]);
    expect(appHistory.undoCount).toBe(1);
    expect(appHistory.redoCount).toBe(1);

    // Re-add stale lock and verify runSolve() also prunes via setSilent without touching history
    dijiangStore.updateConfig((prev) => ({
      ...prev,
      locks: [
        {
          room_key: "reception",
          hour: null,
          locked_a: [OPERATOR_ID.arclight],
          locked_b: [],
        },
      ],
    }));
    dijiangStore.updateConfig((prev) => ({ ...prev, mfg: ["wp_exp", "wp_exp"] }));
    appHistory.undo();

    const undoBeforeSolve = appHistory.undoCount;
    const redoBeforeSolve = appHistory.redoCount;
    expect(redoBeforeSolve).toBe(1);

    // Mark arclight unowned silently in test setup without clearing dijiang redo check:
    // Use rosterStore.updateEntry first, then restore redo stack check via a fresh undo
    rosterStore.updateEntry(OPERATOR_ID.arclight, { owned: false });
    dijiangStore.updateConfig((prev) => ({
      ...prev,
      locks: [
        {
          room_key: "reception",
          hour: null,
          locked_a: [OPERATOR_ID.arclight],
          locked_b: [],
        },
      ],
    }));
    dijiangStore.setShiftStartHour(3);
    appHistory.undo();

    const undoSnap = appHistory.undoCount;
    const redoSnap = appHistory.redoCount;
    expect(undoSnap).toBeGreaterThan(undoBeforeSolve);
    expect(redoSnap).toBe(1);

    await dijiangStore.runSolve();
    flushSync();

    expect(dijiangStore.config.locks).toEqual([]);
    expect(appHistory.undoCount).toBe(undoSnap);
    expect(appHistory.redoCount).toBe(redoSnap);
  });

  it("refreshes schedule automatically when roster edits are undone or redone", async () => {
    const { dijiangStore } = await import("#lib/stores/dijiang.svelte");
    const { rosterStore } = await import("#lib/stores/roster.svelte");
    const { appHistory } = await import("#lib/stores/history.svelte");

    autoResolveOutput = (_m, payload) => {
      const p = payload as { operators: Array<{ id: string }> };
      return makeSolveOutput({
        production: {
          ...makeSolveOutput().production,
          clue_daily: p.operators.length,
        },
      });
    };

    await dijiangStore.runSolve();
    flushSync();
    expect(dijiangStore.result?.production.clue_daily).toBe(2);
    appHistory.clear();
    rpcLog.length = 0;

    // Un-own arclight -> triggers automatic refreshIfStale via onRosterAfterWrite
    rosterStore.updateEntry(OPERATOR_ID.arclight, { owned: false });
    await flushMicrotasks(12);
    flushSync();
    expect(dijiangStore.result?.production.clue_daily).toBe(1);
    expect(rpcLog.length).toBe(1);

    // Undo roster edit -> automatically refreshes back to 2 operators!
    appHistory.undo();
    await flushMicrotasks(12);
    flushSync();
    expect(dijiangStore.result?.production.clue_daily).toBe(2);
    expect(rpcLog.length).toBe(2);
  });

  it("atomically updates and reverts locked room hour, optimal hour reset, same-config archive replace, and recommended presets", async () => {
    vi.useFakeTimers();
    const { dijiangStore } = await import("#lib/stores/dijiang.svelte");
    const { appHistory } = await import("#lib/stores/history.svelte");

    const baseOut = makeSolveOutput();
    autoResolveOutput = (method, payload) => {
      if (method === "evaluate") {
        const p = payload as {
          assignments: Array<{ room_key: string; hour: number }>;
        };
        const recHour =
          p.assignments.find((a) => a.room_key === "reception")?.hour ?? 12;
        return makeSolveOutput({
          rooms: [{ ...baseOut.rooms[0]!, hour: recHour }],
        });
      }
      return baseOut;
    };

    // Lock reception hour at 12, then solve
    dijiangStore.toggleHourLock("reception", 12);
    await dijiangStore.runSolve();
    flushSync();
    appHistory.clear();

    // Changing locked room hour updates BOTH manualAssignments AND lock hour in ONE undo step
    const txLockedHour = dijiangStore.setManualRoomHour("reception", 16);
    await dijiangStore.waitForIdle();
    await flushMicrotasks();
    flushSync();

    expect(txLockedHour).not.toBeNull();
    expect(appHistory.undoCount).toBe(1);
    expect(dijiangStore.config.locks).toEqual([
      { room_key: "reception", hour: 16, locked_a: [], locked_b: [] },
    ]);
    expect(dijiangStore.result?.rooms[0]?.hour).toBe(16);

    appHistory.undo();
    await flushMicrotasks();
    flushSync();
    expect(dijiangStore.config.locks).toEqual([
      { room_key: "reception", hour: 12, locked_a: [], locked_b: [] },
    ]);
    expect(dijiangStore.manualAssignments).toBeNull();
    expect(dijiangStore.result?.rooms[0]?.hour).toBe(12);

    // Clear lock, enter manual 15h, then replace with identical config -> clears manualAssignments atomically
    dijiangStore.toggleHourLock("reception", 12);
    await dijiangStore.runSolve();
    flushSync();
    appHistory.clear();

    dijiangStore.setManualRoomHour("reception", 15);
    await dijiangStore.waitForIdle();
    await flushMicrotasks();
    expect(dijiangStore.hasManualEdits).toBe(true);

    const sameConfigSnapshot = structuredClone(dijiangStore.config);
    const txSameReplace = dijiangStore.updateConfig(sameConfigSnapshot);
    expect(txSameReplace).not.toBeNull();
    expect(dijiangStore.hasManualEdits).toBe(false);

    appHistory.undo();
    await flushMicrotasks();
    await dijiangStore.waitForIdle();
    await flushMicrotasks();
    expect(dijiangStore.hasManualEdits).toBe(true);
    expect(dijiangStore.result?.rooms[0]?.hour).toBe(15);

    // Resetting room hour back to optimal 12h collapses manualAssignments to null reversibly
    const txBackOptimal = dijiangStore.setManualRoomHour("reception", 12);
    expect(txBackOptimal).not.toBeNull();
    expect(dijiangStore.hasManualEdits).toBe(false);
    expect(dijiangStore.result?.rooms[0]?.hour).toBe(12);

    appHistory.undo();
    await flushMicrotasks();
    await dijiangStore.waitForIdle();
    await flushMicrotasks();
    expect(dijiangStore.hasManualEdits).toBe(true);
    expect(dijiangStore.result?.rooms[0]?.hour).toBe(15);

    // applyRecommendedMfg & applyRecommendedGrow return TxId and undo cleanly
    appHistory.clear();
    const txRecMfg = dijiangStore.applyRecommendedMfg(["wp_exp", "wp_exp"]);
    expect(txRecMfg).not.toBeNull();
    expect(dijiangStore.config.mfg).toEqual(["wp_exp", "wp_exp"]);
    expect(dijiangStore.hasManualEdits).toBe(false);

    const txRecGrow = dijiangStore.applyRecommendedGrow({
      crystal: 3,
      fungus: 3,
      mineral: 3,
    });
    expect(txRecGrow).not.toBeNull();
    expect(dijiangStore.config.grow).toEqual({ crystal: 3, fungus: 3, mineral: 3 });

    appHistory.undo();
    expect(dijiangStore.config.grow).toEqual({ crystal: 9, fungus: 0, mineral: 0 });
    appHistory.undo();
    expect(dijiangStore.config.mfg).toEqual(["op_exp", "wp_exp"]);
    expect(dijiangStore.hasManualEdits).toBe(true);
  });
});
