import { flushSync } from "svelte";
import { expect, it, vi } from "vitest";
import { createNeutralEquipIds, createNeutralWeaponId } from "../loadout";
import { replayCombatSync, computeCombatPanelsSync, computeCombatTablesSync } from "../client";
import { buildCombatReplayRequest, buildCombatTablesRequest, createDefaultCombatState } from "../state";

vi.mock("$app/env", () => ({ browser: true }));
vi.mock("#lib/domains/combat/combat-worker-client", () => ({}));
vi.mock("svelte-sonner", () => ({ toast: {} }));

vi.mock("runed", async (importOriginal) => {
  const runed = await importOriginal<typeof import("runed")>();
  const data = new Map<string, string>();
  const localStorage: Storage = {
    get length() { return data.size; },
    clear: () => data.clear(),
    getItem: (key) => data.get(key) ?? null,
    key: (index) => [...data.keys()][index] ?? null,
    removeItem: (key) => { data.delete(key); },
    setItem: (key, value) => { data.set(key, value); },
  };
  return {
    ...runed,
    PersistedState: class<T> extends runed.PersistedState<T> {
      constructor(key: string, initial: T, options?: ConstructorParameters<typeof runed.PersistedState<T>>[2]) {
        super(key, initial, { ...options, syncTabs: false, window: { localStorage } as typeof globalThis & Window });
      }
    },
  };
});

const tacticalItemId = "item_dog_1_slimeml_1_1";
const potionId = "item_agrange_1_erhound_1_sp_1_1";

it("syncs or clears consumables across the squad in one state edit", async () => {
  const { combatStore } = await import("#lib/stores/combat.svelte");
  const state = createDefaultCombatState();
  state.squad[0].tacticalItemId = tacticalItemId;
  state.squad[0].extraAtkPct = 5;
  combatStore.replaceState(state);
  flushSync();

  const beforeSync = combatStore.revision;
  combatStore.applyPrebattlePotionToSquad(potionId);
  flushSync();
  expect(combatStore.revision).toBe(beforeSync + 1);
  expect(combatStore.state.squad.map((slot) => slot.prebattlePotionId)).toEqual(Array(4).fill(potionId));
  expect(combatStore.state.squad.every((slot) => !slot.prebattlePotionAuto)).toBe(true);
  expect(combatStore.state.squad[0].tacticalItemId).toBe(tacticalItemId);

  combatStore.undo();
  flushSync();
  expect(combatStore.state).toEqual(state);
  combatStore.redo();
  flushSync();
  expect(combatStore.state.squad.map((slot) => slot.prebattlePotionId)).toEqual(Array(4).fill(potionId));

  combatStore.setSquadAutoConsumablesScope("all");
  combatStore.applyPrebattlePotionToSquad(null);
  expect(combatStore.state.squad.map((slot) => slot.prebattlePotionId)).toEqual(Array(4).fill(null));
  expect(combatStore.state.squad.every((slot) => !slot.prebattlePotionAuto)).toBe(true);
  expect(combatStore.state.squad[0].tacticalItemId).toBe(tacticalItemId);
  expect(combatStore.state.squad[1].tacticalItemAuto).toBe(true);

  combatStore.applyPrebattlePotionToSquad(potionId);
  const beforeClear = combatStore.revision;
  combatStore.clearAllConsumables();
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
  first.roleIntent = "pure_support";
  first.weaponOverride = createNeutralWeaponId(first.operatorId);
  first.suitOverride = "__scatter__";
  first.equipOverrides[0] = createNeutralEquipIds(first.operatorId)[0];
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
])("$name changes only its intended state and supports undo and redo", async ({ apply, expected }) => {
  const { combatStore } = await import("#lib/stores/combat.svelte");
  combatStore.replaceState(constrainedState());
  flushSync();
  const before = JSON.parse(JSON.stringify(combatStore.state));
  const after = structuredClone(before);
  expected(after);

  apply(combatStore);
  flushSync();
  expect(combatStore.state).toEqual(after);
  combatStore.undo();
  flushSync();
  expect(combatStore.state).toEqual(before);
  combatStore.redo();
  flushSync();
  expect(combatStore.state).toEqual(after);
});

it("supports per-slot auto toggling and invalidates resolved outputs without resurrecting cleared items", async () => {
  const { combatStore } = await import("#lib/stores/combat.svelte");
  const state = createDefaultCombatState();
  combatStore.replaceState(state);
  expect(combatStore.hasAutoConsumables).toBe(false);
  expect(combatStore.autoConsumableSlotCount).toBe(0);

  // Enable auto for ONLY slot 1's tactical item
  combatStore.setSlotTacticalItem(1, null, true);
  expect(combatStore.hasAutoConsumables).toBe(true);
  expect(combatStore.autoConsumableSlotCount).toBe(1);
  expect(combatStore.activeConsumablesBySlot[1]).toMatchObject({ tacticalItemAuto: true, tacticalItemSource: "auto", prebattlePotionAuto: false });
  expect(combatStore.activeConsumablesBySlot[0]).toMatchObject({ tacticalItemAuto: false, prebattlePotionAuto: false });

  // Equip manual item on slot 0, verify invalidation when switching to auto
  combatStore.setSlotTacticalItem(0, tacticalItemId, false);
  const { resolvedSquad } = combatStore;
  const options = { squad: resolvedSquad, program: [], mainControlOperatorId: resolvedSquad[0].operatorId };
  combatStore.panelsResponse = computeCombatPanelsSync(resolvedSquad);
  combatStore.tablesResponse = computeCombatTablesSync(buildCombatTablesRequest(combatStore.state, { ...options, focusSlot: 0 }));
  combatStore.customReplay = replayCombatSync(buildCombatReplayRequest(combatStore.state, options));
  combatStore.setSlotTacticalItem(0, null, true);
  expect(combatStore.panelsResponse).toBeNull();
  expect(combatStore.tablesResponse).toBeNull();
  expect(combatStore.customReplay).toBeNull();
  expect(combatStore.state.squad[0]).toMatchObject({ tacticalItemId: null, tacticalItemAuto: true });

  // Disabling auto does NOT resurrect the old manual tacticalItemId
  combatStore.clearAutoConsumables();
  expect(combatStore.hasAutoConsumables).toBe(false);
  expect(combatStore.state.squad[0]).toMatchObject({ tacticalItemId: null, tacticalItemAuto: false });
});
