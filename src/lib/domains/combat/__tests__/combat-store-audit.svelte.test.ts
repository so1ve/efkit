import { flushSync, untrack } from "svelte";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type {
  CombatReplayRequest,
  CombatReplayResponse,
  CombatSolveRequest,
  CombatSolveResponse,
  CombatTablesRequest,
  CombatTablesResponse,
  ComputePanelsResponse,
  SlotGearChoice,
  SlotLoadoutInput,
} from "../api.gen";
import {
  computeCombatPanelsSync,
  computeCombatTablesSync,
  replayCombatSync,
  solveCombatSync,
} from "../client";
import type { CombatSolveStats } from "../combat-worker-client";
import { getActiveT4Suits } from "../catalog";
import { pickRecommendedEquipSetForSuit, resolveSquadLoadout } from "../loadout";
import { buildTheorycraftMarkdown } from "../../../../routes/combat/sheets/markdown-export";
import { createCombatPlayback } from "../../../../routes/combat/stage/playback.svelte";
import { OPERATOR_ID } from "#lib/domains/operators/operators.gen";
import { makeCueReport, makeSyntheticSolution, stateForPreset } from "./test-helpers";

type SolveOutcome = { response: CombatSolveResponse; stats: CombatSolveStats } | null;

interface Deferred<T> {
  promise: Promise<T>;
  resolve: (value: T) => void;
  reject: (err: unknown) => void;
}

function createDeferred<T>(): Deferred<T> {
  let resolve!: (value: T) => void;
  let reject!: (err: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

const storageData = new Map<string, string>();
const storageListeners = new Set<(event: StorageEvent) => void>();

const mockWindow = {
  localStorage: {
    get length() {
      return storageData.size;
    },
    clear: () => storageData.clear(),
    getItem: (key: string) => storageData.get(key) ?? null,
    key: (index: number) => [...storageData.keys()][index] ?? null,
    removeItem: (key: string) => {
      storageData.delete(key);
    },
    setItem: (key: string, value: string) => {
      storageData.set(key, value);
    },
  } as Storage,
  addEventListener: (type: string, listener: EventListenerOrEventListenerObject) => {
    if (type === "storage" && typeof listener === "function") {
      storageListeners.add(listener as (event: StorageEvent) => void);
    }
  },
  removeEventListener: (type: string, listener: EventListenerOrEventListenerObject) => {
    if (type === "storage" && typeof listener === "function") {
      storageListeners.delete(listener as (event: StorageEvent) => void);
    }
  },
};

function dispatchCrossTabStorage(key: string, newValue: string): void {
  storageData.set(key, newValue);
  const event = {
    type: "storage",
    key,
    newValue,
    target: mockWindow,
    currentTarget: mockWindow,
    composedPath: () => [mockWindow],
  } as unknown as StorageEvent;
  for (const listener of [...storageListeners]) {
    listener.call(mockWindow, event);
  }
}

const workerMocks = vi.hoisted(() => ({
  solveCombatAsync: vi.fn<
    (req: CombatSolveRequest, isStale?: () => boolean) => Promise<SolveOutcome>
  >(),
  replayCombatAsync: vi.fn<(req: CombatReplayRequest) => Promise<CombatReplayResponse>>(),
  computeCombatTablesAsync: vi.fn<(req: CombatTablesRequest) => Promise<CombatTablesResponse>>(),
  computeCombatPanelsAsync: vi.fn<
    (squad: readonly SlotLoadoutInput[]) => Promise<ComputePanelsResponse>
  >(),
  invalidateCombatWorkerForWasm: vi.fn<(version: number) => void>(),
  warmCombatWorker: vi.fn<() => void>(),
}));

vi.mock("$app/env", () => ({ browser: true }));
vi.mock("#lib/domains/combat/combat-worker-client", () => workerMocks);
vi.mock("svelte-sonner", () => ({
  toast: {
    success: vi.fn(),
    error: vi.fn(),
    info: vi.fn(),
  },
}));

vi.mock("runed", async (importOriginal) => {
  const runed = await importOriginal<typeof import("runed")>();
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
          syncTabs: true,
          window: mockWindow as unknown as typeof globalThis & Window,
        });
      }
    },
  };
});

async function loadStore() {
  const { combatStore } = await import("#lib/stores/combat.svelte");
  combatStore.catalogReady = true;
  return combatStore;
}

function makeSyntheticSolveResponse(
  req: CombatSolveRequest,
  overrides?: {
    mainControlSlot?: number;
    squadLoadout?: SlotGearChoice[];
  },
): CombatSolveResponse {
  const dummyState = stateForPreset("cryst_si_last_rite");
  const resolved = resolveSquadLoadout(dummyState.squad);
  const mainSlot = overrides?.mainControlSlot ?? 0;
  const mainId = req.squad[mainSlot]?.operatorId ?? resolved[0].operatorId;
  const loadout: SlotGearChoice[] =
    overrides?.squadLoadout ??
    req.squad.map((s, slot) => ({
      slot,
      operatorId: s.operatorId,
      weaponId: s.weaponId,
      equipIds: [...s.equipIds] as [string, string, string, string],
      changedWeapon: false,
      changedEquips: false,
    }));
  const prog = [
    {
      slot: 0,
      operatorId: req.squad[0].operatorId,
      action: "battle" as const,
      cue: "on_ready" as const,
      cueValue: 0,
      section: "charge_loop" as const,
      loopRound: 1,
    },
  ];
  return {
    ok: true,
    tiers: (["easy", "standard", "limit"] as const).map((tier, i) =>
      makeSyntheticSolution(resolved, {
        tier,
        mainControlSlot: mainSlot,
        mainControlOperatorId: mainId,
        squadLoadout: loadout,
        program: prog,
        totalDamage: 500_000 + i * 50_000,
        elapsedDps: 25_000 + i * 2_500,
      }),
    ),
    derivedPolicies: [],
    simsEvaluated: 42,
    searchComplete: true,
  };
}

function defaultWorkerImpls() {
  workerMocks.solveCombatAsync.mockImplementation(async (req, isStale) => {
    if (isStale?.()) return null;
    const response = makeSyntheticSolveResponse(req);
    if (isStale?.()) return null;
    return {
      response,
      stats: { wasmElapsedMs: 1, totalElapsedMs: 1, simsEvaluated: response.simsEvaluated },
    };
  });
  workerMocks.replayCombatAsync.mockImplementation(async (req) => replayCombatSync(req));
  workerMocks.computeCombatTablesAsync.mockImplementation(async (req) =>
    computeCombatTablesSync(req),
  );
  workerMocks.computeCombatPanelsAsync.mockImplementation(async (squad) =>
    computeCombatPanelsSync(squad),
  );
}

describe("CombatStore audit regression suite", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    defaultWorkerImpls();
  });

  it("F-P0-1: failed theorycraft tables do not trigger an infinite effect RPC loop", async () => {
    const store = await loadStore();
    store.replaceState(stateForPreset("cryst_si_last_rite"));
    await store.syncCompute();
    flushSync();

    workerMocks.computeCombatTablesAsync.mockResolvedValue({
      ok: false,
      error: { code: "no_feasible_solution" },
      focusOperatorId: store.state.squad[0].operatorId,
      requiredChargeEff: 0,
      chargeRows: [],
      weaponRows: [],
      suitRows: [],
      potentialRows: [],
    });

    const dispose = $effect.root(() => {
      $effect(() => {
        const ready = store.catalogReady;
        const busy = store.isSolving || store.isReplaying;
        const key = store.currentTablesKey;
        const slot = store.tablesFocusSlot;
        if (ready && !busy && key) {
          untrack(() => {
            void store.loadTablesForSlot(slot);
          });
        }
      });
    });

    flushSync();
    await Promise.resolve();
    await Promise.resolve();
    flushSync();
    await Promise.resolve();
    flushSync();

    expect(workerMocks.computeCombatTablesAsync).toHaveBeenCalledTimes(1);
    expect(store.activeTablesResponse?.ok).toBe(false);

    // Repeating loadTablesForSlot without force does not re-dispatch identical failed key
    await store.loadTablesForSlot(0);
    expect(workerMocks.computeCombatTablesAsync).toHaveBeenCalledTimes(1);

    // Explicit user retry (force = true) dispatches once more
    await store.loadTablesForSlot(0, true);
    expect(workerMocks.computeCombatTablesAsync).toHaveBeenCalledTimes(2);

    dispose();
  });

  it("F-P1-11: binds tablesResponse to the full request key and awaits fresh tables before Markdown export", async () => {
    const store = await loadStore();
    const state = stateForPreset("cryst_si_last_rite");
    state.customProgram = [
      { slot: 0, operatorId: state.squad[0].operatorId, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 1 },
      { slot: 1, operatorId: state.squad[1].operatorId, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 1 },
      { slot: 2, operatorId: state.squad[2].operatorId, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 1 },
    ];
    store.replaceState(state);
    await store.syncCompute();

    const tables100 = await store.loadTablesForSlot(0);
    expect(tables100?.ok).toBe(true);
    const dps100 = tables100!.weaponRows[0]!.tiers[0]!.teamElapsedDps;
    expect(store.activeTablesResponse).toEqual(tables100);

    // Change enemy DEF from 100 to 1000: old tables must immediately stop being active
    store.patchTarget({ def: 1000 });
    expect(store.activeTablesResponse).toBeNull();

    await store.syncCompute();
    expect(store.activeTablesResponse).toBeNull();

    const tables1000 = await store.loadTablesForSlot(0);
    expect(tables1000?.ok).toBe(true);
    const dps1000 = tables1000!.weaponRows[0]!.tiers[0]!.teamElapsedDps;
    expect(dps1000).toBeLessThan(dps100 * 0.5);

    const md = buildTheorycraftMarkdown({
      focusSlot: store.resolvedSquad[0],
      squad: store.resolvedSquad,
      solution: store.activeSolution!,
      tables: store.activeTablesResponse,
    });
    expect(md).toContain("武器对比");

    // Failed tables are rejected by markdown-export as well
    const mdFailed = buildTheorycraftMarkdown({
      focusSlot: store.resolvedSquad[0],
      squad: store.resolvedSquad,
      solution: store.activeSolution!,
      tables: { ...tables1000!, ok: false },
    });
    expect(mdFailed).not.toContain("武器对比");
  });

  it(
    "F-P1-2: optimizeGearForCustomProgram atomically saves solved mainControl and resolvedRoles so replay matches solved DPS",
    async () => {
      const store = await loadStore();
      const state = stateForPreset("cryst_si_last_rite");
      state.gearScope = "locked_only";
      state.pinnedMainControl = null;
      for (const slot of state.squad) {
        slot.prebattlePotionAuto = true;
      }
      state.customProgram = [
        { slot: 0, operatorId: state.squad[0].operatorId, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 1 },
        { slot: 1, operatorId: state.squad[1].operatorId, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 1 },
        { slot: 2, operatorId: state.squad[2].operatorId, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 1 },
      ];
      store.replaceState(state);
      await store.syncCompute();

      let solvedPinned: CombatSolveResponse["pinnedSolution"];
      workerMocks.solveCombatAsync.mockImplementationOnce(async (req) => {
        const response = solveCombatSync(req);
        solvedPinned = response.pinnedSolution;
        return {
          response,
          stats: { wasmElapsedMs: 1, totalElapsedMs: 1, simsEvaluated: response.simsEvaluated },
        };
      });

      await store.optimizeGearForCustomProgram();
      expect(solvedPinned).toBeTruthy();
      expect(store.mainControlOperatorId).toBe(solvedPinned!.mainControlOperatorId);
      expect(store.activeSolution?.totalDamage).toBeCloseTo(solvedPinned!.totalDamage, 1);
    },
    30_000,
  );

  it("F-P1-3: invalidates in-flight auto-solve when entering custom mode and resets busy flags on cancellation", async () => {
    const store = await loadStore();
    const baseState = stateForPreset("cryst_si_last_rite");
    baseState.gearScope = "locked_only";
    store.replaceState(baseState);

    const lateSolve = createDeferred<SolveOutcome>();
    let capturedReq!: CombatSolveRequest;
    workerMocks.solveCombatAsync.mockImplementationOnce((req) => {
      capturedReq = req;
      return lateSolve.promise;
    });

    const solvePromise = store.runAutoSolve();
    expect(store.isSolving).toBe(true);

    // Switch into custom mode while auto-solve is still in flight
    const customProg = [
      { slot: 0, operatorId: baseState.squad[0].operatorId, action: "battle" as const, cue: "on_ready" as const, cueValue: 0, section: "charge_loop" as const, loopRound: 1 },
    ];
    store.setCustomProgram(customProg);
    expect(store.isSolving).toBe(false);
    await store.runCustomReplay();

    // Late auto-solve returns with a different mainControlSlot (slot 1)
    const lateAuto = makeSyntheticSolveResponse(capturedReq, { mainControlSlot: 1 });
    lateSolve.resolve({
      response: lateAuto,
      stats: { wasmElapsedMs: 1, totalElapsedMs: 1, simsEvaluated: lateAuto.simsEvaluated },
    });
    await solvePromise;

    // Late auto-solve must NOT overwrite solveResponse or change custom mainControl
    expect(store.solveResponse).toBeNull();
    expect(store.mainControlOperatorId).toBe(baseState.squad[0].operatorId);
    expect(store.isSolving).toBe(false);

    // Cancelled optimizeGearForCustomProgram (outcome === null) resets isOptimizingCustomGear cleanly
    workerMocks.solveCombatAsync.mockResolvedValueOnce(null);
    await store.optimizeGearForCustomProgram();
    expect(store.isOptimizingCustomGear).toBe(false);

    // Cancelled runAutoSolve (outcome === null) resets isSolving cleanly
    store.exitCustomProgram();
    workerMocks.solveCombatAsync.mockResolvedValueOnce(null);
    await store.runAutoSolve();
    expect(store.isSolving).toBe(false);
  });

  it("F-P1-4: blocks stale-index custom edits while replay for the previous mutation is still pending", async () => {
    const store = await loadStore();
    const state = stateForPreset("cryst_si_last_rite");
    const [s0, s1, s2] = state.squad;
    state.customProgram = [
      { slot: 0, operatorId: s0.operatorId, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 1 },
      { slot: 1, operatorId: s1.operatorId, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 1 },
      { slot: 2, operatorId: s2.operatorId, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 1 },
    ];
    store.replaceState(state);
    await store.runCustomReplay();
    expect(store.isCustomReplayStale).toBe(false);

    // Delete step 0 (s0) -> program becomes [s1, s2], replay is immediately stale!
    store.deleteInstruction(0, 0);
    expect(store.state.customProgram?.map((i) => i.operatorId)).toEqual([s1.operatorId, s2.operatorId]);
    expect(store.isCustomReplayStale).toBe(true);

    // Attempting a second delete at stale index 1 (formerly s1, now s2) must be blocked!
    store.deleteInstruction(1, 1);
    expect(store.state.customProgram?.map((i) => i.operatorId)).toEqual([s1.operatorId, s2.operatorId]);

    // After fresh replay resolves, editing is unblocked
    await store.runCustomReplay();
    expect(store.isCustomReplayStale).toBe(false);
    store.deleteInstruction(0, 0);
    expect(store.state.customProgram?.map((i) => i.operatorId)).toEqual([s2.operatorId]);
  });

  it("F-P1-5: cross-tab localStorage updates bump revision and invalidate stale replay/tables", async () => {
    const store = await loadStore();
    const state = stateForPreset("cryst_si_last_rite");
    state.customProgram = [
      { slot: 0, operatorId: state.squad[0].operatorId, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 1 },
      { slot: 1, operatorId: state.squad[1].operatorId, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 1 },
    ];
    store.replaceState(state);
    flushSync();
    await store.syncCompute();
    await store.loadTablesForSlot(0);
    flushSync();

    const revBefore = store.revision;
    const sigBefore = store.stateSignature;
    expect(store.customReplay).not.toBeNull();
    expect(store.activeTablesResponse).not.toBeNull();

    const externalNext = structuredClone(state);
    externalNext.target.level = 65;
    externalNext.customProgram = [externalNext.customProgram![0]];
    dispatchCrossTabStorage("efkit:combat", JSON.stringify(externalNext));
    flushSync();

    expect(store.state.target.level).toBe(65);
    expect(store.state.customProgram).toHaveLength(1);
    expect(store.revision).toBeGreaterThan(revBefore);
    expect(store.stateSignature).not.toBe(sigBefore);
    expect(store.customReplay).toBeNull();
    expect(store.activeTablesResponse).toBeNull();
  });

  it("F-P1-6: setGearScope('locked_only') materializes displayed recommended gear while preserving manual locks and consumables", async () => {
    const store = await loadStore();
    const suits = getActiveT4Suits();
    const lockedSuitId = suits[0]!.id;
    const altSuitId = suits[1]!.id;

    const state = stateForPreset("cryst_si_last_rite");
    state.gearScope = "keep_weapons";
    state.squad[0].suitOverride = lockedSuitId;
    state.squad[1].tacticalItemAuto = true;
    state.squad[2].prebattlePotionId = "item_inn_drink_5";
    store.replaceState(state);

    const recommendedEquips = state.squad.map((slot, idx) =>
      pickRecommendedEquipSetForSuit(slot, idx === 0 ? lockedSuitId : altSuitId),
    );
    workerMocks.solveCombatAsync.mockImplementationOnce(async (req) => {
      const loadout: SlotGearChoice[] = req.squad.map((s, slot) => ({
        slot,
        operatorId: s.operatorId,
        weaponId: slot === 0 ? "wpn_claym_0008" : s.weaponId,
        equipIds: recommendedEquips[slot]!,
        changedWeapon: slot === 0,
        changedEquips: true,
      }));
      return {
        response: makeSyntheticSolveResponse(req, { squadLoadout: loadout }),
        stats: { wasmElapsedMs: 1, totalElapsedMs: 1, simsEvaluated: 10 },
      };
    });

    await store.syncCompute();

    const beforeWeapons = store.resolvedSquad.map((s) => s.weaponId);
    const beforeEquips = store.resolvedSquad.map((s) => [...s.equipIds]);

    store.setGearScope("locked_only");
    expect(store.state.gearScope).toBe("locked_only");
    expect(store.state.squad.map((s) => s.weaponOverride)).toEqual(beforeWeapons);
    expect(store.state.squad.map((s) => s.equipOverrides)).toEqual(beforeEquips);
    // Existing manual suit lock and consumable settings are preserved intact
    expect(store.state.squad[0].suitOverride).toBe(lockedSuitId);
    expect(store.state.squad[1].tacticalItemAuto).toBe(true);
    expect(store.state.squad[2].prebattlePotionId).toBe("item_inn_drink_5");

    // Narrowing weapons_and_equips -> keep_weapons also preserves solver-recommended weapons
    const state2 = stateForPreset("cryst_si_last_rite");
    state2.gearScope = "weapons_and_equips";
    store.replaceState(state2);
    workerMocks.solveCombatAsync.mockImplementationOnce(async (req) => ({
      response: makeSyntheticSolveResponse(req, {
        squadLoadout: req.squad.map((s, slot) => ({
          slot,
          operatorId: s.operatorId,
          weaponId: slot === 0 ? "wpn_claym_0008" : s.weaponId,
          equipIds: recommendedEquips[slot]!,
          changedWeapon: slot === 0,
          changedEquips: true,
        })),
      }),
      stats: { wasmElapsedMs: 1, totalElapsedMs: 1, simsEvaluated: 10 },
    }));
    await store.syncCompute();
    store.setGearScope("keep_weapons");
    expect(store.state.squad[0].weaponOverride).toBe("wpn_claym_0008");
    expect(store.state.squad[0].equipOverrides).toEqual([null, null, null, null]);
  });

  it("F-P1-7: replaceSlotOperator is a no-op on same operator and delegates teammate swap while preserving customProgram", async () => {
    const store = await loadStore();
    const state = stateForPreset("cryst_si_last_rite");
    const [s0, s1] = state.squad;
    state.squad[0].weaponOverride = "wpn_claym_0004";
    state.customProgram = [
      { slot: 0, operatorId: s0.operatorId, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 1 },
      { slot: 1, operatorId: s1.operatorId, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 1 },
    ];
    store.replaceState(state);

    const revBefore = store.revision;
    // Re-selecting same operator does nothing
    store.replaceSlotOperator(0, s0.operatorId);
    expect(store.revision).toBe(revBefore);
    expect(store.state.squad[0].weaponOverride).toBe("wpn_claym_0004");
    expect(store.state.customProgram).toHaveLength(2);

    // Selecting teammate swaps slots AND preserves customProgram with updated slot indices
    store.replaceSlotOperator(0, s1.operatorId);
    expect(store.state.squad[0].operatorId).toBe(s1.operatorId);
    expect(store.state.squad[1].operatorId).toBe(s0.operatorId);
    expect(store.state.squad[1].weaponOverride).toBe("wpn_claym_0004");
    expect(store.state.customProgram).toHaveLength(2);
    expect(store.state.customProgram![0]).toMatchObject({ operatorId: s0.operatorId, slot: 1 });
    expect(store.state.customProgram![1]).toMatchObject({ operatorId: s1.operatorId, slot: 0 });

    // Selecting a genuinely new operator replaces slot and clears customProgram
    store.replaceSlotOperator(0, OPERATOR_ID.perlica);
    expect(store.state.squad[0].operatorId).toBe(OPERATOR_ID.perlica);
    expect(store.state.customProgram).toBeNull();
  });

  it("F-P1-9: setActiveTier and exitCustomProgram reuse matching solveResponse without re-running WASM solve", async () => {
    const store = await loadStore();
    const state = stateForPreset("cryst_si_last_rite");
    store.replaceState(state);
    await store.syncCompute();
    expect(workerMocks.solveCombatAsync).toHaveBeenCalledTimes(1);

    // Switching tiers reuses the existing 3-tier solveResponse
    store.setActiveTier("limit");
    await store.syncCompute();
    expect(workerMocks.solveCombatAsync).toHaveBeenCalledTimes(1);
    expect(store.activeSolution?.tier).toBe("limit");

    // Entering and exiting custom mode without changing solve inputs skips re-solve
    store.setCustomProgram([
      { slot: 0, operatorId: state.squad[0].operatorId, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 1 },
    ]);
    await store.syncCompute();
    store.exitCustomProgram();
    await store.syncCompute();
    expect(workerMocks.solveCombatAsync).toHaveBeenCalledTimes(1);
  });

  it("WASM HMR invalidates lastSolve so custom mode does not submit stale auto benchmarks", async () => {
    const store = await loadStore();
    const state = stateForPreset("cryst_si_last_rite");
    store.replaceState(state);
    await store.syncCompute();
    expect(store.solveResponse).not.toBeNull();

    store.setCustomProgram([
      { slot: 0, operatorId: state.squad[0].operatorId, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 1 },
    ]);
    await store.syncCompute();
    expect(store.activeAutoSolution).not.toBeNull();

    workerMocks.replayCombatAsync.mockClear();
    store.handleWasmHotReload(2);
    expect(store.solveResponse).toBeNull();
    expect(store.activeAutoSolution).toBeNull();

    await new Promise((r) => setTimeout(r, 10));
    expect(workerMocks.replayCombatAsync).toHaveBeenCalledTimes(1);
    const replayReq = workerMocks.replayCombatAsync.mock.calls[0]![0];
    expect(replayReq.benchmarkProgram).toBeUndefined();
  });

  it("P2 playback controller: paused step cursor steps cleanly across same-timestamp steps and gaps", () => {
    const squad = resolveSquadLoadout(stateForPreset("cryst_si_last_rite").squad);
    const solution = makeSyntheticSolution(squad, {
      elapsedMs: 8000,
      cues: [
        makeCueReport({ programIndex: 0, slot: 0, operatorId: squad[0].operatorId, action: "battle", pressElapsedMs: 500, releaseElapsedMs: 900 }),
        makeCueReport({ programIndex: 1, slot: 1, operatorId: squad[1].operatorId, action: "combo", pressElapsedMs: 1757, releaseElapsedMs: 1757, blockedReason: { kind: "missing_combo_prompt", trigger: "arts_inflict_applied" } }),
        makeCueReport({ programIndex: 2, slot: 2, operatorId: squad[2].operatorId, action: "battle", pressElapsedMs: 1757, releaseElapsedMs: 2200 }),
        makeCueReport({ programIndex: 3, slot: 3, operatorId: squad[3].operatorId, action: "battle", pressElapsedMs: 5000, releaseElapsedMs: 5600 }),
      ],
    });

    let selected: number | null = 2;
    const dispose = $effect.root(() => {
      const ctrl = createCombatPlayback({
        getSolution: () => solution,
        getSquad: () => squad,
        getMainControlOperatorId: () => squad[0].operatorId,
        getSelectedStepIndex: () => selected,
        onSelectStepIndex: (idx) => {
          selected = idx;
        },
      });
      flushSync();

      ctrl.seekToStep(2);
      flushSync();
      expect(ctrl.playbackFrame.activeStep?.programIndex).toBe(2);

      // Stepping back lands on blocked step 1 at identical 1.757s without jamming back to step 2
      ctrl.stepJump(-1);
      flushSync();
      expect(ctrl.playbackFrame.activeStep?.programIndex).toBe(1);
      expect(ctrl.playbackFrame.prevStep?.programIndex).toBe(0);
      expect(ctrl.playbackFrame.nextStep?.programIndex).toBe(2);

      // Stepping back again reaches step 0
      ctrl.stepJump(-1);
      flushSync();
      expect(ctrl.playbackFrame.activeStep?.programIndex).toBe(0);

      // Gap at 3.5s allows stepping both forward to step 3 and backward to step 2
      ctrl.seekTime(3.5);
      flushSync();
      expect(ctrl.playbackFrame.activeStep).toBeNull();
      expect(ctrl.playbackFrame.prevStep?.programIndex).toBe(2);
      expect(ctrl.playbackFrame.nextStep?.programIndex).toBe(3);

      ctrl.stepJump(1);
      flushSync();
      expect(ctrl.playbackFrame.activeStep?.programIndex).toBe(3);

      ctrl.seekTime(3.5);
      flushSync();
      ctrl.stepJump(-1);
      flushSync();
      expect(ctrl.playbackFrame.activeStep?.programIndex).toBe(2);
    });
    dispose();
  });
});
