import { beforeEach, expect, it, vi } from "vitest";
import { appHistory } from "#lib/stores/history.svelte";
import { computeCombatPanelsSync } from "../client";
import { resolveSquadLoadout } from "../loadout";
import { createDefaultCombatState } from "../state";
import { computeCombatTablesSync, replayCombatSync } from "./test-helpers";

const envMock = vi.hoisted(() => ({ browser: false }));

vi.mock("$app/env", () => envMock);
vi.mock("#lib/domains/combat/combat-worker-client", () => ({
  computeCombatPanelsAsync: vi.fn(async (squad) => computeCombatPanelsSync(squad)),
  computeCombatTablesAsync: vi.fn(async (req) => computeCombatTablesSync(req)),
  replayCombatAsync: vi.fn(async (req) => replayCombatSync(req)),
  solveCombatAsync: vi.fn(async () => null),
  invalidateCombatWorkerForWasm: vi.fn(),
  warmCombatWorker: vi.fn(),
}));
vi.mock("svelte-sonner", () => ({
  toast: {
    success: vi.fn(),
    info: vi.fn(),
    warning: vi.fn(),
    error: vi.fn(),
  },
}));

const tacticalItemId = "item_dog_1_slimeml_1_1";
const potionId = "item_agrange_1_erhound_1_sp_1_1";

beforeEach(() => {
  envMock.browser = false;
  appHistory.clear();
  vi.clearAllMocks();
});

it("syncs or clears consumables across the squad in one synchronous undoable edit in pure Node", async () => {
  expect(typeof window).toBe("undefined");
  expect(envMock.browser).toBe(false);

  const { combatStore } = await import("#lib/stores/combat.svelte");
  const state = createDefaultCombatState();
  state.squad[0].tacticalItemId = tacticalItemId;
  state.squad[0].extraAtkPct = 5;
  combatStore.replaceState(state);
  appHistory.clear();

  const beforeSync = combatStore.revision;
  const syncTx = combatStore.applyPrebattlePotionToSquad(potionId);
  expect(syncTx).not.toBeNull();
  expect(appHistory.canUndo).toBe(true);
  expect(appHistory.undoCount).toBe(1);
  expect(combatStore.revision).toBe(beforeSync + 1);
  expect(combatStore.state.squad.map((slot) => slot.prebattlePotionId)).toEqual(Array(4).fill(potionId));
  expect(combatStore.state.squad.every((slot) => !slot.prebattlePotionAuto)).toBe(true);
  expect(combatStore.state.squad[0].tacticalItemId).toBe(tacticalItemId);

  const revBeforeUndo = combatStore.revision;
  expect(appHistory.undo()).not.toBeNull();
  expect(combatStore.state).toEqual(state);
  expect(combatStore.revision).toBe(revBeforeUndo + 1);
  expect(appHistory.canUndo).toBe(false);
  expect(appHistory.canRedo).toBe(true);

  const revBeforeRedo = combatStore.revision;
  expect(appHistory.redo()).not.toBeNull();
  expect(combatStore.state.squad.map((slot) => slot.prebattlePotionId)).toEqual(Array(4).fill(potionId));
  expect(combatStore.revision).toBe(revBeforeRedo + 1);
  expect(appHistory.canRedo).toBe(false);

  combatStore.setSquadAutoConsumablesScope("all");
  combatStore.applyPrebattlePotionToSquad(null);
  expect(combatStore.state.squad.map((slot) => slot.prebattlePotionId)).toEqual(Array(4).fill(null));
  expect(combatStore.state.squad.every((slot) => !slot.prebattlePotionAuto)).toBe(true);
  expect(combatStore.state.squad[0].tacticalItemId).toBe(tacticalItemId);
  expect(combatStore.state.squad[1].tacticalItemAuto).toBe(true);

  combatStore.applyPrebattlePotionToSquad(potionId);
  const beforeClear = combatStore.revision;
  const clearTx = combatStore.clearAllConsumables();
  expect(clearTx).not.toBeNull();
  expect(combatStore.revision).toBe(beforeClear + 1);
  for (const slot of combatStore.state.squad) {
    expect(slot).toMatchObject({ tacticalItemId: null, prebattlePotionId: null, tacticalItemAuto: false, prebattlePotionAuto: false });
  }
  expect(combatStore.state.squad[0].extraAtkPct).toBe(5);
});

function constrainedState() {
  const state = createDefaultCombatState();
  const [first, second, third, fourth] = state.squad;
  state.gearScope = "weapons_and_equips";
  state.pinnedMainControl = first.operatorId;
  state.derivedPolicies = { sample: "forbid" };
  state.customProgram = [];
  const resolvedBase = resolveSquadLoadout(state.squad, null);
  first.roleIntent = "pure_support";
  first.weaponOverride = resolvedBase[0].weaponId;
  first.suitOverride = "__scatter__";
  first.equipOverrides[0] = resolvedBase[0].equipIds[0];
  first.tacticalItemAuto = false;
  first.prebattlePotionAuto = true;
  second.tacticalItemAuto = true;
  second.prebattlePotionId = potionId;
  second.prebattlePotionAuto = false;
  second.extraAtkPct = 5;
  third.tacticalItemAuto = true;
  third.prebattlePotionAuto = true;
  fourth.tacticalItemAuto = true;
  fourth.prebattlePotionAuto = true;
  return state;
}

type Store = typeof import("#lib/stores/combat.svelte").combatStore;
type Action = {
  name: string;
  apply: (store: Store) => void;
  expected: (state: ReturnType<typeof constrainedState>) => void;
};

it.each<Action>([
  { name: "clearPinnedMainControl", apply: (s) => s.clearPinnedMainControl(), expected: (s) => { s.pinnedMainControl = null; } },
  { name: "clearRoleIntents", apply: (s) => s.clearRoleIntents(), expected: (s) => { for (const slot of s.squad) slot.roleIntent = "auto"; } },
  { name: "clearWeaponOverrides", apply: (s) => s.clearWeaponOverrides(), expected: (s) => { for (const slot of s.squad) slot.weaponOverride = null; } },
  {
    name: "clearEquipOverrides", apply: (s) => s.clearEquipOverrides(), expected: (s) => {
      for (const slot of s.squad) {
        slot.suitOverride = null;
        slot.equipOverrides = [null, null, null, null];
      }
    },
  },
  {
    name: "clearManualConsumables", apply: (s) => s.clearManualConsumables(), expected: (s) => {
      s.squad[1].prebattlePotionId = null;
    },
  },
  {
    name: "clearAutoConsumables", apply: (s) => s.clearAutoConsumables(), expected: (s) => {
      for (const slot of s.squad) {
        slot.tacticalItemAuto = false;
        slot.prebattlePotionAuto = false;
      }
    },
  },
  {
    name: "setSlotConsumablesAuto(single operator)", apply: (s) => s.setSlotConsumablesAuto(0, true), expected: (s) => {
      s.squad[0].tacticalItemAuto = true;
      s.squad[0].prebattlePotionAuto = true;
    },
  },
  {
    name: "setSquadAutoConsumablesScope(tactical)", apply: (s) => s.setSquadAutoConsumablesScope("tactical"), expected: (s) => {
      for (const slot of s.squad) {
        slot.tacticalItemAuto = true;
        slot.prebattlePotionAuto = false;
      }
    },
  },
  { name: "clearDerivedPolicies", apply: (s) => s.clearDerivedPolicies(), expected: (s) => { s.derivedPolicies = {}; } },
  {
    name: "clearAllConstraints", apply: (s) => s.clearAllConstraints(), expected: (s) => {
      s.pinnedMainControl = null;
      s.derivedPolicies = {};
      s.customProgram = null;
      for (const slot of s.squad) {
        slot.roleIntent = "auto";
        slot.weaponOverride = null;
        slot.suitOverride = null;
        slot.equipOverrides = [null, null, null, null];
        slot.tacticalItemId = null;
        slot.tacticalItemAuto = false;
        slot.prebattlePotionId = null;
        slot.prebattlePotionAuto = false;
      }
    },
  },
])("$name changes only its intended state and supports synchronous undo and redo", async ({ apply, expected }) => {
  const { combatStore } = await import("#lib/stores/combat.svelte");
  combatStore.replaceState(constrainedState());
  appHistory.clear();
  const before = JSON.parse(JSON.stringify(combatStore.state));
  const after = structuredClone(before);
  expected(after);

  apply(combatStore);
  expect(combatStore.state).toEqual(after);
  expect(appHistory.canUndo).toBe(true);
  expect(appHistory.undoCount).toBe(1);

  appHistory.undo();
  expect(combatStore.state).toEqual(before);
  expect(appHistory.canUndo).toBe(false);
  expect(appHistory.canRedo).toBe(true);

  appHistory.redo();
  expect(combatStore.state).toEqual(after);
  expect(appHistory.canUndo).toBe(true);
  expect(appHistory.canRedo).toBe(false);
});

it("coalesces rapid continuous numeric edits and ignores no-op mutations in pure Node", async () => {
  const { combatStore } = await import("#lib/stores/combat.svelte");
  const state = createDefaultCombatState();
  combatStore.replaceState(state);
  appHistory.clear();

  // Rapid target level adjustments coalesce into 1 history entry
  const lvTx1 = combatStore.patchTarget({ level: 85 });
  const lvTx2 = combatStore.patchTarget({ level: 80 });
  const lvTx3 = combatStore.patchTarget({ level: 75 });
  expect(lvTx1).not.toBeNull();
  expect(lvTx2).toBe(lvTx1);
  expect(lvTx3).toBe(lvTx1);
  expect(appHistory.undoCount).toBe(1);

  // Rapid single-element resistance adjustments coalesce into 1 entry
  const resTx1 = combatStore.patchTarget({
    res: { ...combatStore.state.target.res, Fire: 20 },
  });
  const resTx2 = combatStore.patchTarget({
    res: { ...combatStore.state.target.res, Fire: 35 },
  });
  expect(resTx1).not.toBeNull();
  expect(resTx2).toBe(resTx1);
  expect(appHistory.undoCount).toBe(2);

  // Rapid hot-burst window duration adjustments coalesce into 1 entry
  const burstTx1 = combatStore.setHotBurstSeconds(25);
  const burstTx2 = combatStore.setHotBurstSeconds(30);
  expect(burstTx1).not.toBeNull();
  expect(burstTx2).toBe(burstTx1);
  expect(appHistory.undoCount).toBe(3);

  // Rapid slot extra stat adjustments coalesce into 1 entry
  const extraTx1 = combatStore.updateSlot(0, { extraAtkPct: 10 });
  const extraTx2 = combatStore.updateSlot(0, { extraAtkPct: 25 });
  expect(extraTx1).not.toBeNull();
  expect(extraTx2).toBe(extraTx1);
  expect(appHistory.undoCount).toBe(4);

  // Undo once so both undo and redo stacks are non-empty, then test no-ops
  appHistory.undo();
  expect(combatStore.state.squad[0].extraAtkPct).toBe(0);
  expect(appHistory.undoCount).toBe(3);
  expect(appHistory.redoCount).toBe(1);

  const revBeforeNoop = combatStore.revision;
  expect(combatStore.patchTarget({ level: 75 })).toBeNull();
  expect(combatStore.setGearScope(combatStore.state.gearScope)).toBeNull();
  expect(combatStore.setHotBurstSeconds(30)).toBeNull();
  expect(combatStore.replaceSlotOperator(0, combatStore.state.squad[0].operatorId)).toBeNull();
  expect(combatStore.replaceState(structuredClone(combatStore.state))).toBeNull();
  expect(combatStore.revision).toBe(revBeforeNoop);
  expect(appHistory.undoCount).toBe(3);
  expect(appHistory.redoCount).toBe(1);

  // Redo jumps directly back to 25%; subsequent undos jump directly across merged ranges
  appHistory.redo();
  expect(combatStore.state.squad[0].extraAtkPct).toBe(25);
  appHistory.undo();
  expect(combatStore.state.squad[0].extraAtkPct).toBe(0);
  appHistory.undo();
  expect(combatStore.state.hotBurstSeconds).toBe(20);
  appHistory.undo();
  expect(combatStore.state.target.res.Fire).toBe(0);
  appHistory.undo();
  expect(combatStore.state.target.level).toBe(90);
  expect(appHistory.canUndo).toBe(false);
});

it("supports per-slot auto toggling and invalidates resolved outputs on edit and undo without resurrecting cleared items", async () => {
  const { combatStore } = await import("#lib/stores/combat.svelte");
  const state = createDefaultCombatState();
  combatStore.replaceState(state);
  appHistory.clear();
  expect(combatStore.hasAutoConsumables).toBe(false);
  expect(combatStore.autoConsumableSlotCount).toBe(0);

  // Enable auto for ONLY slot 1's tactical item
  combatStore.setSlotTacticalItem(1, null, true);
  expect(combatStore.hasAutoConsumables).toBe(true);
  expect(combatStore.autoConsumableSlotCount).toBe(1);
  expect(combatStore.activeConsumablesBySlot[1]).toMatchObject({ tacticalItemAuto: true, tacticalItemSource: "auto", prebattlePotionAuto: false });
  expect(combatStore.activeConsumablesBySlot[0]).toMatchObject({ tacticalItemAuto: false, prebattlePotionAuto: false });

  // Equip manual item on slot 0, verify invalidation when switching to auto and on undo
  combatStore.setSlotTacticalItem(0, tacticalItemId, false);
  combatStore.catalogReady = true;
  combatStore.setCustomProgram([
    { slot: 0, operatorId: combatStore.state.squad[0].operatorId, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 1 },
  ]);

  envMock.browser = true;
  try {
    await combatStore.syncCompute();
    await combatStore.loadTablesForSlot(0);
    expect(combatStore.panelsResponse).not.toBeNull();
    expect(combatStore.tablesResponse).not.toBeNull();
    expect(combatStore.customReplay).not.toBeNull();

    combatStore.setSlotTacticalItem(0, null, true);
    expect(combatStore.panelsResponse).toBeNull();
    expect(combatStore.tablesResponse).toBeNull();
    expect(combatStore.customReplay).toBeNull();
    expect(combatStore.state.squad[0]).toMatchObject({ tacticalItemId: null, tacticalItemAuto: true });

    // Recompute under auto consumables, then verify undo also clears consumable caches
    await combatStore.syncCompute();
    await combatStore.loadTablesForSlot(0);
    expect(combatStore.panelsResponse).not.toBeNull();
    expect(combatStore.customReplay).not.toBeNull();

    appHistory.undo();
    expect(combatStore.panelsResponse).toBeNull();
    expect(combatStore.tablesResponse).toBeNull();
    expect(combatStore.customReplay).toBeNull();
    expect(combatStore.state.squad[0]).toMatchObject({ tacticalItemId, tacticalItemAuto: false });

    // Redo back to auto, then disabling auto does NOT resurrect the old manual tacticalItemId
    appHistory.redo();
    combatStore.clearAutoConsumables();
    expect(combatStore.hasAutoConsumables).toBe(false);
    expect(combatStore.state.squad[0]).toMatchObject({ tacticalItemId: null, tacticalItemAuto: false });
  } finally {
    envMock.browser = false;
  }
});
