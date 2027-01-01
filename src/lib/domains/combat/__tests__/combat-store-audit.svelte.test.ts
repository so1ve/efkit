import { flushSync, untrack } from "svelte";
import { afterAll, beforeEach, describe, expect, it, vi } from "vitest";
import type {
  CombatReplayRequest,
  CombatReplayResponse,
  CombatTablesRequest,
  CombatTablesResponse,
  ComputePanelsResponse,
  OperatorPanelReport,
  SlotGearChoice,
  SlotLoadoutInput,
  SolveQuery,
  SolveResponse,
  SquadRecommendation,
} from "../api.gen";
import * as combatCatalog from "../catalog";
import { getActiveT4Suits } from "../catalog";
import { computeCombatPanelsSync } from "../client";
import type { SolveSessionHandle, SolveSessionOptions } from "../combat-worker-client";
import { pickRecommendedEquipSetForSuit, resolveSquadLoadout } from "../loadout";
import { buildTheorycraftMarkdown } from "../../../../routes/combat/sheets/markdown-export";
import { OPERATOR_ID } from "#lib/domains/operators/operators.gen";
import { appHistory } from "#lib/stores/history.svelte";
import {
  computeCombatTablesSync,
  makeSyntheticSolution,
  replayCombatSync,
  solveQuerySync,
  stateForPreset,
} from "./test-helpers";

type SolveOutcome = SolveResponse | null;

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
  solveQueryAsync: vi.fn<
    (query: SolveQuery, options?: SolveSessionOptions) => Promise<SolveOutcome>
  >(),
  startSolveSession: vi.fn<
    (query: SolveQuery, options?: SolveSessionOptions) => SolveSessionHandle
  >(),
  replayCombatAsync: vi.fn<(req: CombatReplayRequest) => Promise<CombatReplayResponse>>(),
  computeCombatTablesAsync: vi.fn<(req: CombatTablesRequest) => Promise<CombatTablesResponse>>(),
  computeCombatPanelsAsync: vi.fn<
    (squad: readonly SlotLoadoutInput[]) => Promise<ComputePanelsResponse>
  >(),
  getEnemyHpCurveAsync: vi.fn<(enemyId: string) => Promise<number[]>>(),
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
    warning: vi.fn(),
  },
}));

vi.stubGlobal("window", mockWindow);

afterAll(() => {
  vi.unstubAllGlobals();
});

async function loadStore() {
  const { combatStore } = await import("#lib/stores/combat.svelte");
  combatStore.catalogReady = true;
  return combatStore;
}

function querySlots(query: SolveQuery): SlotLoadoutInput[] {
  const members = query.teams[0]?.members;
  return members && members.kind === "fixed" ? members.slots : [];
}

function makeSyntheticSolveResponse(
  query: SolveQuery,
  overrides?: {
    mainControlSlot?: number;
    squadLoadout?: SlotGearChoice[];
    operatorIds?: string[];
  },
): SolveResponse {
  const slots = querySlots(query);
  const dummyState = stateForPreset("cryst_si_last_rite");
  const resolved = resolveSquadLoadout(dummyState.squad);
  const mainSlot = overrides?.mainControlSlot ?? 0;
  const mainId = slots[mainSlot]?.operatorId ?? resolved[0].operatorId;
  const loadout: SlotGearChoice[] =
    overrides?.squadLoadout ??
    slots.map((s, slot) => ({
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
      operatorId: slots[0]?.operatorId ?? resolved[0].operatorId,
      action: "battle" as const,
      cue: "on_ready" as const,
      cueValue: 0,
      section: "charge_loop" as const,
      loopRound: 1,
    },
  ];
  const tiers = (["easy", "standard", "limit"] as const).map((tier, i) =>
    makeSyntheticSolution(resolved, {
      tier,
      mainControlSlot: mainSlot,
      mainControlOperatorId: mainId,
      squadLoadout: loadout,
      program: prog,
      totalDamage: 500_000 + i * 50_000,
      elapsedDps: 25_000 + i * 2_500,
    }),
  );
  const rec: SquadRecommendation = {
    rank: 0,
    status: "solved",
    operatorIds: overrides?.operatorIds ?? slots.map((s) => s.operatorId),
    squadInputs: slots,
    primaryMetric: tiers[1].elapsedDps,
    f0ProxyScore: 1,
    diversityDistance: 0,
    tiers,
    derivedPolicies: [],
    causalSignature: [],
    simsEvaluated: 42,
  };
  return {
    ok: true,
    cancelled: false,
    searchComplete: true,
    simsEvaluated: 42,
    candidatesScreened: 1,
    rawTop: [rec],
    diversifiedTop: [rec],
    multiTeamSplits: [],
    derivedPolicies: [],
  };
}

let mockSessionSeq = 1;

function defaultWorkerImpls() {
  workerMocks.solveQueryAsync.mockImplementation(async (query, options) => {
    if (options?.isStale?.()) return null;
    const response = makeSyntheticSolveResponse(query);
    if (options?.isStale?.()) return null;
    return response;
  });
  workerMocks.startSolveSession.mockImplementation((query, options) => ({
    sessionId: mockSessionSeq++,
    promise: Promise.resolve().then(() =>
      options?.isStale?.() ? null : makeSyntheticSolveResponse(query),
    ),
    cancel: vi.fn(),
  }));
  workerMocks.replayCombatAsync.mockImplementation(async (req) => replayCombatSync(req));
  workerMocks.computeCombatTablesAsync.mockImplementation(async (req) =>
    computeCombatTablesSync(req),
  );
  workerMocks.computeCombatPanelsAsync.mockImplementation(async (squad) =>
    computeCombatPanelsSync(squad),
  );
  workerMocks.getEnemyHpCurveAsync.mockResolvedValue([]);
}

describe("CombatStore audit regression suite", () => {
  beforeEach(() => {
    appHistory.clear();
    vi.clearAllMocks();
    defaultWorkerImpls();
  });

  it("F-P0-1: failed theorycraft tables do not trigger an infinite effect RPC loop", async () => {
    const store = await loadStore();
    store.replaceState(stateForPreset("cryst_si_last_rite"));
    await store.syncCompute();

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

      let solvedPinned: SquadRecommendation["pinnedSolution"];
      workerMocks.solveQueryAsync.mockImplementationOnce(async (query) => {
        const response = solveQuerySync(query);
        solvedPinned = response.rawTop[0]?.pinnedSolution;
        return response;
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
    let capturedQuery!: SolveQuery;
    workerMocks.solveQueryAsync.mockImplementationOnce((query) => {
      capturedQuery = query;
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
    const lateAuto = makeSyntheticSolveResponse(capturedQuery, { mainControlSlot: 1 });
    lateSolve.resolve(lateAuto);
    await solvePromise;

    // Late auto-solve must NOT overwrite solveResponse or change custom mainControl
    expect(store.solveResponse).toBeNull();
    expect(store.mainControlOperatorId).toBe(baseState.squad[0].operatorId);
    expect(store.isSolving).toBe(false);

    // Cancelled optimizeGearForCustomProgram (outcome === null) resets isOptimizingCustomGear cleanly
    workerMocks.solveQueryAsync.mockResolvedValueOnce(null);
    await store.optimizeGearForCustomProgram();
    expect(store.isOptimizingCustomGear).toBe(false);

    // Cancelled runAutoSolve (outcome === null) resets isSolving cleanly
    store.exitCustomProgram();
    workerMocks.solveQueryAsync.mockResolvedValueOnce(null);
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
    store.editCustomProgram({ type: "delete", programIndex: 0, prevSelected: 0 });
    expect(store.state.customProgram?.map((i) => i.operatorId)).toEqual([s1.operatorId, s2.operatorId]);
    expect(store.isCustomReplayStale).toBe(true);

    // Attempting a second delete at stale index 1 (formerly s1, now s2) must be blocked!
    store.editCustomProgram({ type: "delete", programIndex: 1, prevSelected: 1 });
    expect(store.state.customProgram?.map((i) => i.operatorId)).toEqual([s1.operatorId, s2.operatorId]);

    // After fresh replay resolves, editing is unblocked
    await store.runCustomReplay();
    expect(store.isCustomReplayStale).toBe(false);
    store.editCustomProgram({ type: "delete", programIndex: 0, prevSelected: 0 });
    expect(store.state.customProgram?.map((i) => i.operatorId)).toEqual([s2.operatorId]);
  });

  it("F-P1-5: cross-tab localStorage updates bump revision, clear history, and invalidate stale replay/tables synchronously", async () => {
    const store = await loadStore();
    const state = stateForPreset("cryst_si_last_rite");
    state.customProgram = [
      { slot: 0, operatorId: state.squad[0].operatorId, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 1 },
      { slot: 1, operatorId: state.squad[1].operatorId, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 1 },
    ];
    store.replaceState(state);
    await store.syncCompute();
    await store.loadTablesForSlot(0);
    expect(appHistory.canUndo).toBe(true);

    const revBefore = store.revision;
    const sigBefore = store.stateSignature;
    expect(store.customReplay).not.toBeNull();
    expect(store.activeTablesResponse).not.toBeNull();

    const externalNext = structuredClone(state);
    externalNext.target.level = 65;
    externalNext.customProgram = [externalNext.customProgram![0]];
    dispatchCrossTabStorage("efkit:combat", JSON.stringify(externalNext));

    expect(store.state.target.level).toBe(65);
    expect(store.state.customProgram).toHaveLength(1);
    expect(store.revision).toBeGreaterThan(revBefore);
    expect(store.stateSignature).not.toBe(sigBefore);
    expect(store.customReplay).toBeNull();
    expect(store.activeTablesResponse).toBeNull();
    expect(appHistory.canUndo).toBe(false);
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
    workerMocks.solveQueryAsync.mockImplementationOnce(async (query) => {
      const loadout: SlotGearChoice[] = querySlots(query).map((s, slot) => ({
        slot,
        operatorId: s.operatorId,
        weaponId: slot === 0 ? "wpn_claym_0008" : s.weaponId,
        equipIds: recommendedEquips[slot]!,
        changedWeapon: slot === 0,
        changedEquips: true,
      }));
      return makeSyntheticSolveResponse(query, { squadLoadout: loadout });
    });

    await store.syncCompute();

    const beforeWeapons = store.resolvedSquad.map((s) => s.weaponId);
    const beforeEquips = store.resolvedSquad.map((s) => [...s.equipIds]);

    store.setGearScope("locked_only");
    expect(store.state.gearScope).toBe("locked_only");
    expect(store.state.squad.map((s) => s.weaponOverride)).toEqual(beforeWeapons);
    expect(store.state.squad.map((s) => s.equipOverrides)).toEqual(beforeEquips);
    // Stale suitOverride is cleared on locked_only while consumables remain intact
    expect(store.state.squad[0].suitOverride).toBeNull();
    expect(store.state.squad[1].tacticalItemAuto).toBe(true);
    expect(store.state.squad[2].prebattlePotionId).toBe("item_inn_drink_5");

    // Widening locked_only -> keep_weapons unlocks equips cleanly (no stuck 16-piece lock)
    store.setGearScope("keep_weapons");
    expect(store.state.gearScope).toBe("keep_weapons");
    expect(store.state.squad.map((s) => s.weaponOverride)).toEqual(beforeWeapons);
    expect(store.state.squad.every((s) => s.equipOverrides.every((eq) => eq === null))).toBe(true);

    // Narrowing weapons_and_equips -> keep_weapons also preserves solver-recommended weapons
    const state2 = stateForPreset("cryst_si_last_rite");
    state2.gearScope = "weapons_and_equips";
    store.replaceState(state2);
    workerMocks.solveQueryAsync.mockImplementationOnce(async (query) =>
      makeSyntheticSolveResponse(query, {
        squadLoadout: querySlots(query).map((s, slot) => ({
          slot,
          operatorId: s.operatorId,
          weaponId: slot === 0 ? "wpn_claym_0008" : s.weaponId,
          equipIds: recommendedEquips[slot]!,
          changedWeapon: slot === 0,
          changedEquips: true,
        })),
      }),
    );
    await store.syncCompute();
    store.setGearScope("keep_weapons");
    expect(store.state.squad[0].weaponOverride).toBe("wpn_claym_0008");
    expect(store.state.squad[0].equipOverrides).toEqual([null, null, null, null]);

    // Widening keep_weapons -> weapons_and_equips unlocks weapons so auto-weapon resumes cleanly
    store.setGearScope("weapons_and_equips");
    expect(store.state.squad.every((s) => s.weaponOverride === null)).toBe(true);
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
    expect(workerMocks.solveQueryAsync).toHaveBeenCalledTimes(1);

    // Switching tiers reuses the existing 3-tier solveResponse
    store.setActiveTier("limit");
    await store.syncCompute();
    expect(workerMocks.solveQueryAsync).toHaveBeenCalledTimes(1);
    expect(store.activeSolution?.tier).toBe("limit");

    // Entering and exiting custom mode without changing solve inputs skips re-solve
    store.setCustomProgram([
      { slot: 0, operatorId: state.squad[0].operatorId, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 1 },
    ]);
    await store.syncCompute();
    store.exitCustomProgram();
    await store.syncCompute();
    expect(workerMocks.solveQueryAsync).toHaveBeenCalledTimes(1);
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

  it("ensureLoaded hydration and runAutoSolve activeTier auto-downgrade are silent and preserve undo/redo stacks", async () => {
    const store = await loadStore();
    const baseState = stateForPreset("cryst_si_last_rite");

    // 1. Cold-boot catalog hydration via ensureLoaded() must repair invalid IDs silently
    const loadedSpy = vi
      .spyOn(combatCatalog, "isCombatCatalogLoaded")
      .mockReturnValue(false);
    try {
      const stale = structuredClone(baseState);
      stale.squad[0].weaponOverride = "legacy_deleted_weapon";
      store.replaceState(stale);
      appHistory.clear();

      store.patchTarget({ level: 85 });
      store.patchTarget({ def: 200 });
      appHistory.undo();
      expect(store.state.squad[0].weaponOverride).toBe("legacy_deleted_weapon");
      expect(appHistory.undoCount).toBe(1);
      expect(appHistory.redoCount).toBe(1);
    } finally {
      loadedSpy.mockRestore();
    }

    const revBeforeHydrate = store.revision;
    await store.ensureLoaded();
    expect(store.state.squad[0].weaponOverride).toBeNull();
    expect(appHistory.undoCount).toBe(1);
    expect(appHistory.redoCount).toBe(1);
    expect(store.revision).toBe(revBeforeHydrate);

    // 2. runAutoSolve() automatic activeTier downgrade must NOT push history or clear redo
    store.replaceState(baseState);
    appHistory.clear();
    store.setActiveTier("limit");
    store.patchTarget({ level: 80 });
    appHistory.undo();
    expect(store.state.activeTier).toBe("limit");
    expect(appHistory.undoCount).toBe(1);
    expect(appHistory.redoCount).toBe(1);

    workerMocks.solveQueryAsync.mockImplementationOnce(async (query) => {
      const full = makeSyntheticSolveResponse(query);
      const rec = full.rawTop[0]!;
      const filteredRec = { ...rec, tiers: rec.tiers.filter((t) => t.tier !== "limit") };
      return {
        ...full,
        rawTop: [filteredRec],
        diversifiedTop: [filteredRec],
      };
    });

    const revBeforeDowngrade = store.revision;
    await store.runAutoSolve();
    expect(store.state.activeTier).toBe("standard");
    expect(store.solveResponse?.ok).toBe(true);
    expect(appHistory.undoCount).toBe(1);
    expect(appHistory.redoCount).toBe(1);
    expect(store.revision).toBe(revBeforeDowngrade);
  });

  it("coalesces rapid custom step holdMs edits and bumps revision on undo/redo", async () => {
    const store = await loadStore();
    const state = stateForPreset("cryst_si_last_rite");
    state.customProgram = [
      {
        slot: 0,
        operatorId: state.squad[0].operatorId,
        action: "hold",
        cue: "immediate",
        cueValue: 0,
        holdKind: "custom_duration",
        holdMs: 1500,
        section: "charge_loop",
        loopRound: 1,
      },
    ];
    store.replaceState(state);
    await store.runCustomReplay();
    appHistory.clear();

    store.editCustomProgram({ type: "patch", programIndex: 0, patch: { holdMs: 2000 } });
    await store.runCustomReplay();
    store.editCustomProgram({ type: "patch", programIndex: 0, patch: { holdMs: 2500 } });

    expect(appHistory.undoCount).toBe(1);
    expect(store.state.customProgram?.[0]?.holdMs).toBe(2500);

    const revBeforeUndo = store.revision;
    appHistory.undo();
    expect(store.state.customProgram?.[0]?.holdMs).toBe(1500);
    expect(store.revision).toBe(revBeforeUndo + 1);

    const revBeforeRedo = store.revision;
    appHistory.redo();
    expect(store.state.customProgram?.[0]?.holdMs).toBe(2500);
    expect(store.revision).toBe(revBeforeRedo + 1);
  });

  it("syncSlotFromRoster keeps roster mode intact and saveSlotToRoster is atomically undoable via appHistory", async () => {
    const store = await loadStore();
    const { rosterStore } = await import("#lib/stores/roster.svelte");
    const { essenceStore } = await import("#lib/stores/essence.svelte");

    const state = stateForPreset("cryst_si_last_rite");
    const opId = state.squad[0].operatorId;
    rosterStore.updateEntry(opId, {
      owned: true,
      elite: 4,
      level: 85,
      potential: 2,
      skills: [9, 11, 9, 12],
      weaponId: "wpn_claym_0008",
      equipForge: 2,
    });
    rosterStore.updateWeaponProgress("wpn_claym_0008", {
      breakStage: 4,
      level: 85,
      ranks: [9, 9, 5],
    });
    essenceStore.syncGraduationFromRanks("wpn_claym_0008", false);

    store.replaceState({ ...state, progressionSource: "roster" });
    store.setSlotWeaponOverride(0, "wpn_claym_0004");
    appHistory.clear();

    // syncSlotFromRoster clears overrides while STAYING in "roster" mode and is undoable
    const syncTx = store.syncSlotFromRoster(0);
    expect(syncTx).not.toBeNull();
    expect(store.state.progressionSource).toBe("roster");
    expect(store.state.squad[0].weaponOverride).toBeNull();
    expect(store.resolvedSquad[0].weaponId).toBe("wpn_claym_0008");
    expect(store.resolvedSquad[0].potential).toBe(2);
    expect(store.resolvedSquad[0].weaponRanks).toEqual([9, 9, 5]);

    appHistory.undo();
    expect(store.state.squad[0].weaponOverride).toBe("wpn_claym_0004");
    appHistory.redo();
    expect(store.state.squad[0].weaponOverride).toBeNull();

    // Edit slot in custom mode and saveSlotToRoster -> writes back to rosterStore + essenceStore in 1 atomic transaction
    store.updateSlot(
      0,
      {
        potential: 4,
        equipForge: 3,
        weaponOverride: "wpn_claym_0008",
        weaponLevel: 90,
        weaponRanks: [9, 9, 7], // 3潜 毕业基质
      },
      true,
    );
    const undoBeforeSave = appHistory.undoCount;
    const saveTx = store.saveSlotToRoster(0);
    expect(saveTx).not.toBeNull();
    expect(appHistory.undoCount).toBe(undoBeforeSave + 1);

    expect(rosterStore.roster[opId].potential).toBe(4);
    expect(rosterStore.roster[opId].equipForge).toBe(3);
    expect(rosterStore.weapons["wpn_claym_0008"]?.level).toBe(90);
    expect(rosterStore.weapons["wpn_claym_0008"]?.ranks).toEqual([9, 9, 7]);
    expect(essenceStore.graduatedWeaponIds).toContain("wpn_claym_0008");

    // One single appHistory.undo() atomically reverts roster, weapon progress, AND essence graduation!
    appHistory.undo();
    expect(appHistory.undoCount).toBe(undoBeforeSave);
    expect(rosterStore.roster[opId].potential).toBe(2);
    expect(rosterStore.roster[opId].equipForge).toBe(2);
    expect(rosterStore.weapons["wpn_claym_0008"]?.level).toBe(85);
    expect(rosterStore.weapons["wpn_claym_0008"]?.ranks).toEqual([9, 9, 5]);
    expect(essenceStore.graduatedWeaponIds).not.toContain("wpn_claym_0008");

    // Redo atomically re-applies all three
    appHistory.redo();
    expect(rosterStore.roster[opId].potential).toBe(4);
    expect(rosterStore.roster[opId].equipForge).toBe(3);
    expect(rosterStore.weapons["wpn_claym_0008"]?.level).toBe(90);
    expect(rosterStore.weapons["wpn_claym_0008"]?.ranks).toEqual([9, 9, 7]);
    expect(essenceStore.graduatedWeaponIds).toContain("wpn_claym_0008");
  });

  it("dynamically reads armory weapon potential/level for weaponOverride in roster mode and exposes personalRosterPrompt", async () => {
    const store = await loadStore();
    const { rosterStore } = await import("#lib/stores/roster.svelte");

    const state = stateForPreset("cryst_si_last_rite");
    const opId = state.squad[0].operatorId;
    rosterStore.applyMaxedAll();
    expect(rosterStore.hasPersonalData).toBe(false);

    rosterStore.updateEntry(opId, {
      owned: true,
      elite: 4,
      level: 90,
      potential: 3,
      weaponId: "wpn_claym_0008",
    });
    rosterStore.updateWeaponProgress("wpn_claym_0008", {
      owned: true,
      breakStage: 4,
      level: 90,
      ranks: [9, 9, 4],
    });
    rosterStore.updateWeaponProgress("wpn_claym_0004", {
      owned: true,
      breakStage: 3,
      level: 78,
      ranks: [9, 9, 7], // 3潜
    });

    expect(rosterStore.hasPersonalData).toBe(true);
    store.replaceState({ ...state, progressionSource: "benchmark_01" });
    expect(store.personalRosterPrompt).toEqual({
      diffCount: 1,
      currentSource: "benchmark_01",
    });

    // Switching to "roster" clears prompt and adopts operator potential
    store.setProgressionSource("roster");
    expect(store.personalRosterPrompt).toBeNull();
    expect(store.resolvedSquad[0].potential).toBe(3);
    expect(store.resolvedSquad[0].weaponId).toBe("wpn_claym_0008");
    expect(store.resolvedSquad[0].weaponRanks).toEqual([9, 9, 4]);

    // Switching slot weaponOverride dynamically reads wpn_claym_0004's armory level & potential
    store.setSlotWeaponOverride(0, "wpn_claym_0004");
    expect(store.resolvedSquad[0].weaponId).toBe("wpn_claym_0004");
    expect(store.resolvedSquad[0].weaponLevel).toBe(78);
    expect(store.resolvedSquad[0].weaponRanks).toEqual([9, 9, 7]);

    // Updating wpn_claym_0004 in weapon armory reactively updates resolvedSquad & stateSignature
    const prevSig = store.stateSignature;
    rosterStore.setWeaponRanks("wpn_claym_0004", [9, 9, 8]);
    expect(store.resolvedSquad[0].weaponRanks).toEqual([9, 9, 8]);
    expect(store.stateSignature).not.toBe(prevSig);
  });

  it("triggers unified optimize_slot0 session for slot-0 sensitive squads and cancels it when a new solve starts", async () => {
    const store = await loadStore();
    const state = stateForPreset("cryst_si_last_rite");
    store.replaceState(state);

    const probeDeferred = createDeferred<SolveOutcome>();
    const cancelSpy = vi.fn();
    let capturedProbeQuery = null as SolveQuery | null;

    const makeSiResponse = (query: SolveQuery, elapsedDps: number, operatorIds?: string[]): SolveResponse => {
      const base = makeSyntheticSolveResponse(query, { operatorIds });
      const slots = querySlots(query);
      const rec = base.rawTop[0]!;
      const updatedRec: SquadRecommendation = {
        ...rec,
        primaryMetric: elapsedDps,
        tiers: rec.tiers.map((t) => ({
          ...t,
          elapsedMs: 20_000,
          totalDamage: elapsedDps * 20,
          elapsedDps,
          panels: slots.map(
            (s) =>
              ({
                operatorId: s.operatorId,
                slot0CdReduceSec: s.operatorId === OPERATOR_ID.si ? 20 : 0,
              }) as OperatorPanelReport,
          ),
        })),
      };
      return { ...base, rawTop: [updatedRec], diversifiedTop: [updatedRec] };
    };

    workerMocks.solveQueryAsync.mockImplementation(async (query) => makeSiResponse(query, 100_000));
    workerMocks.startSolveSession.mockImplementation((query, options) => {
      capturedProbeQuery = query;
      return {
        sessionId: mockSessionSeq++,
        promise: probeDeferred.promise.then((res) => (options?.isStale?.() ? null : res)),
        cancel: cancelSpy,
      };
    });

    await store.runAutoSolve();
    await Promise.resolve();

    expect(store.isProbingSlot0).toBe(true);
    expect(store.slot0ProbeProgress).toEqual({ done: 0, total: 1 });
    expect(capturedProbeQuery?.teams[0]?.formation).toBe("optimize_slot0");

    // Starting a new solve immediately cancels the in-flight slot-0 session
    const nextSolveDeferred = createDeferred<SolveOutcome>();
    workerMocks.solveQueryAsync.mockImplementationOnce(async () => nextSolveDeferred.promise);
    const nextSolvePromise = store.runAutoSolve();
    expect(cancelSpy).toHaveBeenCalledTimes(1);
    expect(store.isProbingSlot0).toBe(false);
    expect(store.slot0ProbeProgress).toBeNull();

    probeDeferred.resolve(null);
    nextSolveDeferred.resolve(null);
    await nextSolvePromise;
  });

  it("computes and applies slot-0 swap recommendation from unified optimize_slot0 solve cleanly", async () => {
    const store = await loadStore();
    const state = { ...stateForPreset("cryst_si_last_rite"), timedSeconds: 48 };
    store.replaceState(state);
    appHistory.clear();

    const makeSiResponse = (
      query: SolveQuery,
      elapsedDps: number,
      operatorIds?: string[],
    ): SolveResponse => {
      const base = makeSyntheticSolveResponse(query, { operatorIds });
      const slots = querySlots(query);
      const rec = base.rawTop[0]!;
      const updatedRec: SquadRecommendation = {
        ...rec,
        primaryMetric: elapsedDps,
        tiers: rec.tiers.map((t) => ({
          ...t,
          elapsedMs: 20_000,
          totalDamage: elapsedDps * 20,
          elapsedDps,
          panels: slots.map(
            (s) =>
              ({
                operatorId: s.operatorId,
                slot0CdReduceSec: s.operatorId === OPERATOR_ID.si ? 20 : 0,
              }) as OperatorPanelReport,
          ),
        })),
      };
      return { ...base, rawTop: [updatedRec], diversifiedTop: [updatedRec] };
    };

    const swappedIds = [
      state.squad[3].operatorId,
      state.squad[1].operatorId,
      state.squad[2].operatorId,
      state.squad[0].operatorId,
    ];

    workerMocks.solveQueryAsync.mockImplementation(async (query) =>
      makeSiResponse(query, 100_000),
    );
    workerMocks.startSolveSession.mockImplementation((query) => ({
      sessionId: mockSessionSeq++,
      promise: Promise.resolve(makeSiResponse(query, 125_000, swappedIds)),
      cancel: vi.fn(),
    }));

    await store.runAutoSolve();
    for (let i = 0; i < 6; i++) await Promise.resolve();

    expect(store.isProbingSlot0).toBe(false);
    expect(store.slot0Recommendation?.recommendedIndex).toBe(3);
    expect(store.slot0Recommendation?.recommendedOperatorId).toBe(state.squad[3].operatorId);
    expect(store.slot0Recommendation?.dpsGainPct).toBeCloseTo(0.25, 2);

    // Apply recommendation -> atomically swaps slot 0 and slot 3, undo restores original order
    store.applySlot0Recommendation();
    expect(store.state.squad[0].operatorId).toBe(state.squad[3].operatorId);
    expect(store.state.squad[3].operatorId).toBe(state.squad[0].operatorId);
    expect(store.slot0Recommendation).toBeNull();

    appHistory.undo();
    expect(store.state.squad[0].operatorId).toBe(state.squad[0].operatorId);
    expect(store.state.squad[3].operatorId).toBe(state.squad[3].operatorId);
  });
});
