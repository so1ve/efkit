import { flushSync } from "svelte";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { getShipCatalogOperator, maxSkillNodesFor } from "#lib/domains/dijiang/catalog";
import type { DijiangSolveOutput } from "#lib/domains/dijiang/types";
import { OPERATOR_ID } from "#lib/domains/operators/operators.gen";
import { defaultPlannerState, sanitizeGoal } from "#lib/domains/planner/goal";
import { createDefaultProfileRoster, sanitizeProfileEntry } from "#lib/domains/roster/profile";
import { createDefaultWeaponProgressMap } from "#lib/domains/roster/weapons";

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
vi.mock("#lib/domains/dijiang/dijiang.worker?worker", () => ({
  default: class MockWorker {
    addEventListener() {}
    postMessage() {}
    terminate() {}
  },
}));

const storageMap = new Map<string, string>();
const mockLocalStorage: Storage = {
  get length() {
    return storageMap.size;
  },
  clear: () => storageMap.clear(),
  getItem: (key) => storageMap.get(key) ?? null,
  key: (idx) => [...storageMap.keys()][idx] ?? null,
  removeItem: (key) => {
    storageMap.delete(key);
  },
  setItem: (key, val) => {
    storageMap.set(key, val);
  },
};

vi.stubGlobal("window", {
  localStorage: mockLocalStorage,
  addEventListener: vi.fn(),
  removeEventListener: vi.fn(),
});

const { dijiangStore } = await import("#lib/stores/dijiang.svelte");
const { essenceStore } = await import("#lib/stores/essence.svelte");
const { inventoryStore } = await import("#lib/stores/inventory.svelte");
const { plannerStore } = await import("#lib/stores/planner.svelte");
const { rosterStore } = await import("#lib/stores/roster.svelte");
const { uiPrefs } = await import("#lib/stores/ui-prefs.svelte");

function makeMockDijiangOutput(verified: boolean): DijiangSolveOutput {
  return {
    ok: true,
    error: null,
    nodes_visited: 10,
    centers_evaluated: 1,
    search_complete: true,
    verified,
    verification_notes: [],
    center: null,
    rooms: [],
    clue_distribution: null,
    production: {
      op_exp_daily: 102_600,
      op_exp_sanity: 48.28,
      wp_exp_daily: 100_800,
      wp_exp_sanity: 47.44,
      total_exp_sanity: 95.72,
      clue_daily: 3.888,
      grow_items: [
        { kind: "crystal", grade: "gold", slots: 9, eq_hours: 200, daily_units: 4.8 },
      ],
    },
  };
}

describe("plannerStore & essenceStore cross-store behaviors", () => {
  beforeEach(() => {
    storageMap.clear();
    rosterStore.replaceRoster(
      createDefaultProfileRoster("fresh"),
      createDefaultWeaponProgressMap("fresh"),
    );
    inventoryStore.replaceAll({});
    plannerStore.replaceState(defaultPlannerState());
    dijiangStore.result = null;
    flushSync();
  });

  it("P-P0-3 & P-P1-2: graduateGoal switches weapon without inheriting old progress, writes back base skills, and undo/redo restores all 3 stores atomically", () => {
    const shipPerlica = getShipCatalogOperator(OPERATOR_ID.perlica)!;
    const expectedFullNodes = maxSkillNodesFor(shipPerlica, 4);

    // 1) Set up Endministrator with old Lv.90 B4 weapon and switch to 白夜新星 Lv.20 B0
    rosterStore.updateEntry(OPERATOR_ID.endministrator, {
      owned: true,
      elite: 4,
      level: 80,
      skills: [9, 9, 9, 9],
      weaponId: "wpn_sword_0021",
    });
    rosterStore.updateWeaponProgress("wpn_sword_0021", {
      breakStage: 4,
      level: 90,
      ranks: [9, 9, 4],
    });
    inventoryStore.replaceAll({
      item_weapon_expcard_high: 5,
      item_gold: 10,
    });
    const switchGoal = sanitizeGoal({
      operatorId: OPERATOR_ID.endministrator,
      enabled: true,
      targetLevel: 80,
      targetElite: 4,
      targetSkills: [9, 9, 9, 9],
      includeTalents: false,
      includeAttributes: false,
      includeBaseSkills: false,
      includeWeapon: true,
      weaponId: "wpn_sword_0014",
      targetWeaponLevel: 20,
      targetWeaponBreak: 0,
    });
    plannerStore.replaceState({ ...defaultPlannerState(), goals: [switchGoal] });
    flushSync();

    plannerStore.graduateGoal(OPERATOR_ID.endministrator);
    flushSync();

    expect(rosterStore.roster[OPERATOR_ID.endministrator].weaponId).toBe("wpn_sword_0014");
    expect(rosterStore.weapons["wpn_sword_0014"]?.level).toBe(20);
    expect(rosterStore.weapons["wpn_sword_0014"]?.breakStage).toBe(0);
    expect(rosterStore.weapons["wpn_sword_0021"]?.level).toBe(90);
    expect(rosterStore.weapons["wpn_sword_0021"]?.breakStage).toBe(4);
    expect(inventoryStore.getCount("item_weapon_expcard_high")).toBe(4);
    expect(plannerStore.goals.length).toBe(0);

    // Atomic undo restores planner goal, old equipped weapon, weapon map entry, AND 5 weapon books
    expect(plannerStore.canUndo).toBe(true);
    plannerStore.undo();
    flushSync();

    expect(plannerStore.goals.length).toBe(1);
    expect(rosterStore.roster[OPERATOR_ID.endministrator].weaponId).toBe("wpn_sword_0021");
    expect(rosterStore.weapons["wpn_sword_0021"]?.level).toBe(90);
    expect(rosterStore.weapons["wpn_sword_0021"]?.breakStage).toBe(4);
    expect(rosterStore.weapons["wpn_sword_0014"]).toBeUndefined();
    expect(inventoryStore.getCount("item_weapon_expcard_high")).toBe(5);

    // Atomic redo re-applies graduation cleanly
    expect(plannerStore.canRedo).toBe(true);
    plannerStore.redo();
    flushSync();

    expect(plannerStore.goals.length).toBe(0);
    expect(rosterStore.roster[OPERATOR_ID.endministrator].weaponId).toBe("wpn_sword_0014");
    expect(rosterStore.weapons["wpn_sword_0014"]?.level).toBe(20);
    expect(inventoryStore.getCount("item_weapon_expcard_high")).toBe(4);

    // 2) Perlica E0 with explicit empty base-skill nodes graduates base_e4 -> writes back 2/2 nodes
    rosterStore.restoreEntry(
      OPERATOR_ID.perlica,
      sanitizeProfileEntry({
        id: OPERATOR_ID.perlica,
        owned: true,
        elite: 0,
        level: 1,
        skills: [1, 1, 1, 1],
        latestSpaceshipSkillNodes: [],
      }),
    );
    inventoryStore.replaceAll({
      item_expcard_stage1_high: 2,
    });
    const perlicaGoal = sanitizeGoal({
      operatorId: OPERATOR_ID.perlica,
      enabled: true,
      targetLevel: 80,
      targetElite: 4,
      targetSkills: [1, 1, 1, 1],
      includeTalents: false,
      includeAttributes: false,
      includeBaseSkills: true,
      includeWeapon: false,
      weaponId: "",
      targetWeaponLevel: 1,
      targetWeaponBreak: 0,
    });
    plannerStore.replaceState({ ...defaultPlannerState(), goals: [perlicaGoal] });
    plannerStore.graduateGoal(OPERATOR_ID.perlica);
    flushSync();

    expect(new Set(rosterStore.roster[OPERATOR_ID.perlica].latestSpaceshipSkillNodes)).toEqual(
      new Set(expectedFullNodes),
    );

    // Undo restores explicit empty [] base-skill nodes too
    plannerStore.undo();
    flushSync();
    expect(rosterStore.roster[OPERATOR_ID.perlica].elite).toBe(0);
    expect(rosterStore.roster[OPERATOR_ID.perlica].latestSpaceshipSkillNodes).toEqual([]);
  });

  it("P-P1-2: resolves missing weaponId on default goals in weaponIds, hydration, and graduateGoal", () => {
    const rawEmptyWeaponGoal = {
      operatorId: OPERATOR_ID.kay,
      enabled: true,
      targetLevel: 80,
      targetElite: 4,
      targetSkills: [9, 12, 9, 12] as [number, number, number, number],
      includeTalents: true,
      includeAttributes: true,
      includeBaseSkills: true,
      includeWeapon: true,
      weaponId: "",
      targetWeaponLevel: 80,
      targetWeaponBreak: 4,
    };

    // Simulate pre-catalog persisted payload where weaponId was ""
    storageMap.set(
      "efkit:planner",
      JSON.stringify({
        version: 3,
        goals: [rawEmptyWeaponGoal],
        dailySanity: 200,
        includeBaseOutput: true,
      }),
    );

    expect(plannerStore.weaponIds.length).toBe(1);
    const resolvedWeaponId = plannerStore.weaponIds[0]!;
    expect(resolvedWeaponId.length).toBeGreaterThan(0);

    plannerStore.hydrateMissingWeaponIds();
    flushSync();
    expect(plannerStore.goals[0]?.weaponId).toBe(resolvedWeaponId);

    plannerStore.graduateGoal(OPERATOR_ID.kay);
    flushSync();
    expect(rosterStore.roster[OPERATOR_ID.kay].weaponId).toBe(resolvedWeaponId);
  });

  it("P-P1-1: plannerStore.computeSummary refuses unverified or stale Dijiang output", () => {
    // Unverified result must not leak base output into planner summary
    dijiangStore.result = makeMockDijiangOutput(false);
    flushSync();
    expect(dijiangStore.verifiedDailyOutput).toBeNull();

    const summary = plannerStore.computeSummary()!;
    expect(summary.baseSavedSanity).toBe(0);
    expect(summary.daysSaved).toBe(0);
    expect(summary.growHasUnsolved).toBe(true);
  });

  it("E-P0-1: essenceStore.reconcileWithCatalog purges invalid & prototype-key weapon IDs", () => {
    storageMap.set(
      "efkit:essence",
      JSON.stringify({
        selectedWeaponIds: ["constructor", "toString", "wpn_sword_0006"],
        graduatedWeaponIds: ["constructor", "wpn_sword_0006"],
        mode: "engrave",
        initialized: true,
      }),
    );
    essenceStore.reconcileWithCatalog();
    flushSync();
    expect(essenceStore.selectedWeaponIds).toEqual(["wpn_sword_0006"]);
    expect(essenceStore.graduatedWeaponIds).toEqual(["wpn_sword_0006"]);
    expect(essenceStore.pendingCount).toBe(0);
  });

  it("persists uiPrefs across exact efkit localStorage keys and formats", () => {
    uiPrefs.markTourSeen("planner");
    uiPrefs.markTourSeen("planner");
    flushSync();

    expect(uiPrefs.hasSeenTour("planner")).toBe(true);
    expect(uiPrefs.hasSeenTour("essence")).toBe(false);

    expect(JSON.parse(storageMap.get("efkit:seen_tours")!)).toEqual(["planner"]);

    expect(inventoryStore.trackedCount).toBe(0);
    inventoryStore.setCount("item_gold", 12);
    flushSync();
    expect(inventoryStore.trackedCount).toBe(1);
    expect(plannerStore.activeGoalCount).toBe(2);
    expect(plannerStore.plannedOperatorIds.size).toBe(2);
    expect(plannerStore.plannedGoalsByOperator.size).toBe(2);
  });

  it("syncs essenceStore graduation to rosterStore weapon ranks without prematurely flipping initialized, and supports inventoryStore undo/redo", () => {
    essenceStore.replaceState({
      selectedWeaponIds: ["wpn_sword_0006"],
      graduatedWeaponIds: [],
      mode: "engrave",
      initialized: false,
    });
    rosterStore.updateWeaponProgress("wpn_sword_0006", {
      breakStage: 4,
      level: 90,
      ranks: [4, 4, 3], // 2潜 无基质
    });

    essenceStore.setMode("raw");
    expect(essenceStore.state.initialized).toBe(false);

    essenceStore.toggleGraduated("wpn_sword_0006");
    flushSync();
    expect(essenceStore.state.initialized).toBe(false);
    expect(essenceStore.graduatedWeaponIds).toContain("wpn_sword_0006");
    expect(rosterStore.weapons["wpn_sword_0006"]?.ranks).toEqual([9, 9, 6]);

    inventoryStore.replaceAll({});
    inventoryStore.setCount("item_gold", 12.36);
    inventoryStore.setCount("item_expcard_stage1_high", 4.6);
    expect(inventoryStore.getCount("item_gold")).toBe(12.4);
    expect(inventoryStore.getCount("item_expcard_stage1_high")).toBe(5);
    expect(inventoryStore.canUndo).toBe(true);
    inventoryStore.undo();
    expect(inventoryStore.getCount("item_expcard_stage1_high")).toBe(0);
    inventoryStore.redo();
    expect(inventoryStore.getCount("item_expcard_stage1_high")).toBe(5);
  });
});
