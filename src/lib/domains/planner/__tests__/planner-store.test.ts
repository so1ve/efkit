import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { buildEfkitArchive, parseImportedArchive } from "#lib/domains/archive";
import { createDefaultCombatState } from "#lib/domains/combat/state";
import { defaultDijiangConfig } from "#lib/domains/dijiang/config";
import { getShipCatalogOperator, maxSkillNodesFor } from "#lib/domains/dijiang/catalog";
import type { DijiangSolveOutput } from "#lib/domains/dijiang/types";
import { defaultEssenceState } from "#lib/domains/essence/catalog";
import { OPERATOR_ID } from "#lib/domains/operators/operators.gen";
import { getForesightOperators } from "#lib/domains/planner/catalog";
import { computeForesightGoalCost } from "#lib/domains/planner/cost";
import { defaultPlannerState, sanitizeGoal } from "#lib/domains/planner/goal";
import {
  createDefaultProfileRoster,
  projectProfileToCombatRoster,
} from "#lib/domains/roster/profile";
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

const { appHistory } = await import("#lib/stores/history.svelte");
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
    vi.useRealTimers();
    storageMap.clear();
    rosterStore.replaceRoster(
      createDefaultProfileRoster("fresh"),
      createDefaultWeaponProgressMap("fresh"),
    );
    inventoryStore.replaceAll({});
    plannerStore.replaceState(defaultPlannerState());
    essenceStore.replaceState(defaultEssenceState());
    dijiangStore.result = null;
    appHistory.clear();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("P-P0-3 & P-P1-2: graduateGoal switches weapon without inheriting old progress, writes back base skills, and undo/redo restores all 3 stores atomically in 1 single appHistory step", () => {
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
    appHistory.clear();

    const gradTxId = plannerStore.graduateGoal(OPERATOR_ID.endministrator);
    expect(gradTxId).not.toBeNull();
    // Exactly ONE unified history entry across roster + weapons + inventory + planner
    expect(appHistory.undoCount).toBe(1);
    expect(appHistory.undoEntry?.label).not.toContain("\u00b7");

    expect(rosterStore.roster[OPERATOR_ID.endministrator].weaponId).toBe("wpn_sword_0014");
    expect(rosterStore.weapons["wpn_sword_0014"]?.level).toBe(20);
    expect(rosterStore.weapons["wpn_sword_0014"]?.breakStage).toBe(0);
    expect(rosterStore.weapons["wpn_sword_0021"]?.level).toBe(90);
    expect(rosterStore.weapons["wpn_sword_0021"]?.breakStage).toBe(4);
    expect(inventoryStore.getCount("item_weapon_expcard_high")).toBe(4);
    expect(plannerStore.goals.length).toBe(0);

    // Atomic undo restores planner goal, old equipped weapon, weapon map entry, AND 5 weapon books
    expect(appHistory.canUndo).toBe(true);
    appHistory.undo();
    expect(appHistory.undoCount).toBe(0);
    expect(appHistory.redoCount).toBe(1);

    expect(plannerStore.goals.length).toBe(1);
    expect(rosterStore.roster[OPERATOR_ID.endministrator].weaponId).toBe("wpn_sword_0021");
    expect(rosterStore.weapons["wpn_sword_0021"]?.level).toBe(90);
    expect(rosterStore.weapons["wpn_sword_0021"]?.breakStage).toBe(4);
    expect(rosterStore.weapons["wpn_sword_0014"]).toBeUndefined();
    expect(inventoryStore.getCount("item_weapon_expcard_high")).toBe(5);

    // Atomic redo re-applies graduation cleanly
    expect(appHistory.canRedo).toBe(true);
    appHistory.redo();
    expect(appHistory.undoCount).toBe(1);

    expect(plannerStore.goals.length).toBe(0);
    expect(rosterStore.roster[OPERATOR_ID.endministrator].weaponId).toBe("wpn_sword_0014");
    expect(rosterStore.weapons["wpn_sword_0014"]?.level).toBe(20);
    expect(inventoryStore.getCount("item_weapon_expcard_high")).toBe(4);

    // 2) Perlica E0 with explicit empty base-skill nodes graduates base_e4 -> writes back 2/2 nodes
    rosterStore.updateEntry(OPERATOR_ID.perlica, {
      owned: true,
      elite: 0,
      level: 1,
      skills: [1, 1, 1, 1],
      latestSpaceshipSkillNodes: [],
    });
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
    appHistory.clear();

    plannerStore.graduateGoal(OPERATOR_ID.perlica);
    expect(appHistory.undoCount).toBe(1);
    expect(new Set(rosterStore.roster[OPERATOR_ID.perlica].latestSpaceshipSkillNodes)).toEqual(
      new Set(expectedFullNodes),
    );

    // Undo restores explicit empty [] base-skill nodes too
    appHistory.undo();
    expect(rosterStore.roster[OPERATOR_ID.perlica].elite).toBe(0);
    expect(rosterStore.roster[OPERATOR_ID.perlica].latestSpaceshipSkillNodes).toEqual([]);
  });

  it("P-P1-2: resolves missing weaponId on default goals in weaponIds, silent hydration (zero history pollution), and graduateGoal", () => {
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

    // Seed undo + redo state first to confirm hydrateMissingWeaponIds does not pollute either stack
    inventoryStore.setCount("item_gold", 1);
    inventoryStore.setCount("item_expcard_stage1_high", 2);
    appHistory.undo();
    expect(appHistory.undoCount).toBe(1);
    expect(appHistory.redoCount).toBe(1);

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
    expect(plannerStore.goals[0]?.weaponId).toBe(resolvedWeaponId);
    expect(appHistory.undoCount).toBe(1);
    expect(appHistory.redoCount).toBe(1);

    plannerStore.graduateGoal(OPERATOR_ID.kay);
    expect(rosterStore.roster[OPERATOR_ID.kay].weaponId).toBe(resolvedWeaponId);
  });

  it("P-P1-1: plannerStore.computeSummary refuses unverified or stale Dijiang output", () => {
    dijiangStore.result = makeMockDijiangOutput(false);
    expect(dijiangStore.verifiedDailyOutput).toBeNull();

    const summary = plannerStore.computeSummary()!;
    expect(summary.baseSavedSanity).toBe(0);
    expect(summary.daysSaved).toBe(0);
    expect(summary.growHasUnsolved).toBe(true);
  });

  it("E-P0-1: essenceStore.reconcileWithCatalog and ensureInitialized mutate silently without pushing history or clearing redo", () => {
    // Seed undo + redo stack before startup normalization
    inventoryStore.setCount("item_gold", 5);
    inventoryStore.setCount("item_expcard_stage1_high", 3);
    appHistory.undo();
    expect(appHistory.undoCount).toBe(1);
    expect(appHistory.redoCount).toBe(1);

    storageMap.set(
      "efkit:essence",
      JSON.stringify({
        selectedWeaponIds: ["constructor", "toString", "wpn_sword_0006"],
        graduatedWeaponIds: ["constructor", "wpn_sword_0006"],
        mode: "engrave",
        initialized: false,
      }),
    );
    essenceStore.reconcileWithCatalog();
    expect(essenceStore.selectedWeaponIds).toEqual(["wpn_sword_0006"]);
    expect(essenceStore.graduatedWeaponIds).toEqual(["wpn_sword_0006"]);
    expect(essenceStore.pendingCount).toBe(0);
    expect(appHistory.undoCount).toBe(1);
    expect(appHistory.redoCount).toBe(1);

    // ensureInitialized flips initialized -> true silently
    essenceStore.ensureInitialized(["wpn_sword_0014"]);
    expect(essenceStore.state.initialized).toBe(true);
    expect(essenceStore.selectedWeaponIds).toEqual(["wpn_sword_0014"]);
    expect(appHistory.undoCount).toBe(1);
    expect(appHistory.redoCount).toBe(1);
  });

  it("persists uiPrefs across exact efkit localStorage keys and formats", () => {
    uiPrefs.markTourSeen("planner");
    uiPrefs.markTourSeen("planner");

    expect(uiPrefs.hasSeenTour("planner")).toBe(true);
    expect(uiPrefs.hasSeenTour("essence")).toBe(false);
    expect(JSON.parse(storageMap.get("efkit:seen_tours")!)).toEqual(["planner"]);

    expect(inventoryStore.trackedCount).toBe(0);
    inventoryStore.setCount("item_gold", 12);
    expect(inventoryStore.trackedCount).toBe(1);
    expect(plannerStore.activeGoalCount).toBe(2);
    expect(plannerStore.plannedOperatorIds.size).toBe(2);
    expect(plannerStore.plannedGoalsByOperator.size).toBe(2);
  });

  it("supports bidirectional atomic undo/redo between essenceStore.toggleGraduated and rosterStore.setWeaponRanks", () => {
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
    appHistory.clear();

    essenceStore.setMode("raw");
    expect(essenceStore.state.initialized).toBe(false);
    expect(appHistory.undoCount).toBe(1);

    // Direction 1: essenceStore.toggleGraduated -> atomically updates essence + roster ranks
    const gradTx = essenceStore.toggleGraduated("wpn_sword_0006");
    expect(gradTx).not.toBeNull();
    expect(appHistory.undoCount).toBe(2);
    expect(essenceStore.state.initialized).toBe(false);
    expect(essenceStore.graduatedWeaponIds).toContain("wpn_sword_0006");
    expect(rosterStore.weapons["wpn_sword_0006"]?.ranks).toEqual([9, 9, 6]);

    // Single undo reverts BOTH graduated flag AND weapon ranks!
    appHistory.undo();
    expect(essenceStore.graduatedWeaponIds).not.toContain("wpn_sword_0006");
    expect(rosterStore.weapons["wpn_sword_0006"]?.ranks).toEqual([4, 4, 3]);

    // Single redo re-applies BOTH!
    appHistory.redo();
    expect(essenceStore.graduatedWeaponIds).toContain("wpn_sword_0006");
    expect(rosterStore.weapons["wpn_sword_0006"]?.ranks).toEqual([9, 9, 6]);

    // Un-graduating via toggleGraduated downgrades flawless -> transitional atomically
    essenceStore.toggleGraduated("wpn_sword_0006");
    expect(appHistory.undoCount).toBe(3);
    expect(essenceStore.graduatedWeaponIds).not.toContain("wpn_sword_0006");
    expect(rosterStore.weapons["wpn_sword_0006"]?.ranks).toEqual([6, 6, 4]);

    appHistory.undo();
    expect(essenceStore.graduatedWeaponIds).toContain("wpn_sword_0006");
    expect(rosterStore.weapons["wpn_sword_0006"]?.ranks).toEqual([9, 9, 6]);

    // Direction 2: rosterStore.setWeaponRanks -> atomically updates ranks + essence graduation
    appHistory.clear();
    const downTx = rosterStore.setWeaponRanks("wpn_sword_0006", [6, 6, 2]);
    expect(downTx).not.toBeNull();
    expect(appHistory.undoCount).toBe(1);
    expect(rosterStore.weapons["wpn_sword_0006"]?.ranks).toEqual([6, 6, 2]);
    expect(essenceStore.graduatedWeaponIds).not.toContain("wpn_sword_0006");

    // No-op setWeaponRanks returns null without pushing history
    expect(rosterStore.setWeaponRanks("wpn_sword_0006", [6, 6, 2])).toBeNull();
    expect(appHistory.undoCount).toBe(1);

    // Single undo restores BOTH [9, 9, 6] AND graduated!
    appHistory.undo();
    expect(rosterStore.weapons["wpn_sword_0006"]?.ranks).toEqual([9, 9, 6]);
    expect(essenceStore.graduatedWeaponIds).toContain("wpn_sword_0006");

    appHistory.redo();
    expect(rosterStore.weapons["wpn_sword_0006"]?.ranks).toEqual([6, 6, 2]);
    expect(essenceStore.graduatedWeaponIds).not.toContain("wpn_sword_0006");

    // Upgrading back to flawless ranks via setWeaponRanks re-graduates atomically (advance past merge window)
    vi.useFakeTimers();
    vi.setSystemTime(Date.now() + 1_000);
    const upTx = rosterStore.setWeaponRanks("wpn_sword_0006", [9, 9, 4]);
    expect(upTx).not.toBeNull();
    expect(appHistory.undoCount).toBe(2);
    expect(rosterStore.weapons["wpn_sword_0006"]?.ranks).toEqual([9, 9, 4]);
    expect(essenceStore.graduatedWeaponIds).toContain("wpn_sword_0006");

    appHistory.undo();
    expect(rosterStore.weapons["wpn_sword_0006"]?.ranks).toEqual([6, 6, 2]);
    expect(essenceStore.graduatedWeaponIds).not.toContain("wpn_sword_0006");
  });

  it("coalesces rapid inventoryStore.setCount and planner numeric edits via mergeKey and filters no-ops", () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-01-01T00:00:00Z"));

    const tx1 = inventoryStore.setCount("item_gold", 12.36);
    vi.advanceTimersByTime(200);
    const tx2 = inventoryStore.setCount("item_gold", 15.0);
    vi.advanceTimersByTime(200);
    const tx3 = inventoryStore.setCount("item_gold", 20.5);
    expect(tx1).not.toBeNull();
    expect(tx2).toBe(tx1);
    expect(tx3).toBe(tx1);
    expect(inventoryStore.getCount("item_gold")).toBe(20.5);
    expect(appHistory.undoCount).toBe(1);

    // No-op (identical after rounding 20.54 -> 20.5) returns null and does not mutate history
    expect(inventoryStore.setCount("item_gold", 20.54)).toBeNull();
    expect(appHistory.undoCount).toBe(1);

    // Different item creates a new entry
    const txOther = inventoryStore.setCount("item_expcard_stage1_high", 4.6);
    expect(txOther).not.toBeNull();
    expect(txOther).not.toBe(tx1);
    expect(inventoryStore.getCount("item_expcard_stage1_high")).toBe(5);
    expect(appHistory.undoCount).toBe(2);

    // Undo reverts item_expcard_stage1_high, second undo reverts all coalesced gold edits in 1 jump
    appHistory.undo();
    expect(inventoryStore.getCount("item_expcard_stage1_high")).toBe(0);
    expect(inventoryStore.getCount("item_gold")).toBe(20.5);

    // No-op while redo is available must NOT clear redo stack
    expect(inventoryStore.setCount("item_gold", 20.5)).toBeNull();
    expect(appHistory.canRedo).toBe(true);

    appHistory.undo();
    expect(inventoryStore.getCount("item_gold")).toBe(0);
    appHistory.redo();
    expect(inventoryStore.getCount("item_gold")).toBe(20.5);

    // Planner setDailySanity coalesces rapid slider/stepper edits
    appHistory.clear();
    const s1 = plannerStore.setDailySanity(220);
    vi.advanceTimersByTime(150);
    const s2 = plannerStore.setDailySanity(240);
    vi.advanceTimersByTime(150);
    const s3 = plannerStore.setDailySanity(260);
    expect(s1).not.toBeNull();
    expect(s2).toBe(s1);
    expect(s3).toBe(s1);
    expect(appHistory.undoCount).toBe(1);
    appHistory.undo();
    expect(plannerStore.state.dailySanity).toBe(defaultPlannerState().dailySanity);
  });

  it("equips an unowned weapon (and unowned operator) atomically in 1 single undo step", () => {
    // 1) Owned operator equips an unowned weapon
    rosterStore.updateEntry(OPERATOR_ID.laevatain, { owned: true, elite: 4, level: 90 });
    appHistory.clear();

    expect(rosterStore.isWeaponOwned("wpn_sword_0006")).toBe(false);
    const tx1 = rosterStore.equipWeapon(OPERATOR_ID.laevatain, "wpn_sword_0006");
    expect(tx1).not.toBeNull();
    expect(appHistory.undoCount).toBe(1);
    expect(rosterStore.roster[OPERATOR_ID.laevatain].weaponId).toBe("wpn_sword_0006");
    expect(rosterStore.isWeaponOwned("wpn_sword_0006")).toBe(true);

    appHistory.undo();
    expect(rosterStore.roster[OPERATOR_ID.laevatain].weaponId).toBe("");
    expect(rosterStore.isWeaponOwned("wpn_sword_0006")).toBe(false);
    expect(rosterStore.weapons["wpn_sword_0006"]).toBeUndefined();

    appHistory.redo();
    expect(rosterStore.roster[OPERATOR_ID.laevatain].weaponId).toBe("wpn_sword_0006");
    expect(rosterStore.isWeaponOwned("wpn_sword_0006")).toBe(true);

    // 2) Unowned operator equips an unowned recommended weapon -> BOTH become owned in 1 single step
    appHistory.clear();
    expect(rosterStore.roster[OPERATOR_ID.perlica].owned).toBe(false);
    expect(rosterStore.isWeaponOwned("wpn_funnel_0006")).toBe(false);
    const tx2 = rosterStore.equipWeapon(OPERATOR_ID.perlica, "wpn_funnel_0006");
    expect(tx2).not.toBeNull();
    expect(appHistory.undoCount).toBe(1);
    expect(rosterStore.roster[OPERATOR_ID.perlica].owned).toBe(true);
    expect(rosterStore.roster[OPERATOR_ID.perlica].weaponId).toBe("wpn_funnel_0006");
    expect(rosterStore.isWeaponOwned("wpn_funnel_0006")).toBe(true);

    appHistory.undo();
    expect(rosterStore.roster[OPERATOR_ID.perlica].owned).toBe(false);
    expect(rosterStore.roster[OPERATOR_ID.perlica].weaponId).toBe("");
    expect(rosterStore.isWeaponOwned("wpn_funnel_0006")).toBe(false);
  });

  it("supports foresight pre-farm goals, stage/weapon switching, archive round-trip, and isolated essence graduation", () => {
    const fsOps = getForesightOperators();
    const fsOp = fsOps.find((o) => o.weaponIds.length >= 2) ?? fsOps[0];
    if (!fsOp) return;

    const primaryWpn = fsOp.weaponIds[0]!;
    const altWpn = fsOp.weaponIds[1] ?? primaryWpn;

    plannerStore.clearAllGoals();
    expect(plannerStore.toggleForesightOperator(fsOp.id)).not.toBeNull();
    expect(plannerStore.foresightGoals).toHaveLength(1);
    expect(plannerStore.activeGoalCount).toBe(1);
    expect(plannerStore.weaponIds).toEqual([primaryWpn]);

    const fg = plannerStore.foresightGoals[0]!;
    expect(fg.stage).toBe(4);
    const stage4Cost = computeForesightGoalCost(fg);
    expect(stage4Cost.tcreds).toBeGreaterThan(0);

    const summary = plannerStore.computeSummary()!;
    expect(summary.activeGoalCount).toBe(1);
    expect(summary.grossTcreds).toBe(stage4Cost.tcreds);
    const consumers = plannerStore.computeOperatorsByItem();
    const sampleItemId = Object.keys(stage4Cost.items)[0]!;
    expect(consumers[sampleItemId]?.some((c) => c.foresight && c.operatorId === fsOp.id)).toBe(true);

    // Switch weapon & stage and verify undo/redo via appHistory
    plannerStore.updateForesightGoal(fsOp.id, {
      stage: 2,
      weaponId: altWpn,
    });
    expect(plannerStore.foresightGoals[0]?.stage).toBe(2);
    expect(plannerStore.weaponIds).toEqual([altWpn]);

    appHistory.undo();
    expect(plannerStore.foresightGoals[0]?.stage).toBe(4);
    expect(plannerStore.weaponIds).toEqual([primaryWpn]);
    appHistory.redo();
    expect(plannerStore.foresightGoals[0]?.stage).toBe(2);
    expect(plannerStore.weaponIds).toEqual([altWpn]);

    // Archive v2 round-trip preserves foresightGoals
    const baseRoster = createDefaultProfileRoster("fresh");
    const baseWeapons = createDefaultWeaponProgressMap("fresh");
    const archive = buildEfkitArchive({
      roster: baseRoster,
      weapons: baseWeapons,
      inventory: {},
      dijiang: defaultDijiangConfig(),
      planner: plannerStore.state,
      essence: defaultEssenceState([altWpn]),
      combat: createDefaultCombatState(projectProfileToCombatRoster(baseRoster, baseWeapons)),
    });
    const parsed = parseImportedArchive(JSON.stringify(archive), {
      roster: baseRoster,
      weapons: baseWeapons,
      inventory: {},
      dijiang: defaultDijiangConfig(),
      planner: defaultPlannerState(),
      essence: defaultEssenceState(),
      combat: createDefaultCombatState(projectProfileToCombatRoster(baseRoster, baseWeapons)),
    });
    expect(parsed.snapshot.planner.foresightGoals).toHaveLength(1);
    expect(parsed.snapshot.planner.foresightGoals[0]?.charId).toBe(fsOp.id);
    expect(parsed.snapshot.planner.foresightGoals[0]?.weaponId).toBe(altWpn);

    // Marking a foresight essence weapon graduated must NOT pollute live rosterStore.weapons
    essenceStore.replaceState({
      selectedWeaponIds: [primaryWpn],
      graduatedWeaponIds: [],
      mode: "engrave",
      initialized: true,
    });
    essenceStore.toggleGraduated(primaryWpn);
    expect(essenceStore.graduatedWeaponIds).toContain(primaryWpn);
    expect(rosterStore.weapons[primaryWpn]).toBeUndefined();
  });

  it("auto-migrates graduated foresight goals on archive import & startup hydration, and backfills graduated weapons on reconcile", () => {
    const baseRoster = createDefaultProfileRoster("fresh");
    const baseWeapons = createDefaultWeaponProgressMap("fresh");
    const liveOpId = OPERATOR_ID.kay;
    const liveWpnId = "wpn_sword_0006";

    // Simulate a Day-0 backup containing ONLY a foresightGoal whose charId is now a live operator
    const archive = buildEfkitArchive({
      roster: baseRoster,
      weapons: baseWeapons,
      inventory: {},
      dijiang: defaultDijiangConfig(),
      planner: {
        ...defaultPlannerState(),
        goals: [],
        foresightGoals: [
          {
            charId: liveOpId,
            enabled: true,
            stage: 2,
            includeWeapon: true,
            weaponId: liveWpnId,
          },
        ],
        dailySanity: 200,
        includeBaseOutput: true,
      },
      essence: defaultEssenceState([liveWpnId]),
      combat: createDefaultCombatState(projectProfileToCombatRoster(baseRoster, baseWeapons)),
    });

    // Must NOT reject the backup even though goals is [] and foresightGoals has no remaining foresight ops
    const parsed = parseImportedArchive(JSON.stringify(archive), {
      roster: baseRoster,
      weapons: baseWeapons,
      inventory: {},
      dijiang: defaultDijiangConfig(),
      planner: defaultPlannerState(),
      essence: defaultEssenceState(),
      combat: createDefaultCombatState(projectProfileToCombatRoster(baseRoster, baseWeapons)),
    });
    expect(parsed.snapshot.planner.foresightGoals).toEqual([]);
    expect(parsed.snapshot.planner.goals).toHaveLength(1);
    expect(parsed.snapshot.planner.goals[0]).toMatchObject({
      operatorId: liveOpId,
      enabled: true,
      targetElite: 3,
      targetLevel: 80,
      targetSkills: [9, 9, 9, 9],
      includeWeapon: true,
      weaponId: liveWpnId,
      targetWeaponBreak: 3,
      targetWeaponLevel: 80,
    });

    // Startup hydration also migrates graduated foresight goals silently
    storageMap.set(
      "efkit:planner",
      JSON.stringify({
        goals: [],
        foresightGoals: [
          {
            charId: liveOpId,
            enabled: true,
            stage: 4,
            includeWeapon: false,
            weaponId: "",
          },
        ],
        dailySanity: 200,
        includeBaseOutput: true,
      }),
    );
    plannerStore.hydrateMissingWeaponIds();
    expect(plannerStore.foresightGoals).toEqual([]);
    expect(plannerStore.goals).toHaveLength(1);
    expect(plannerStore.goals[0]?.operatorId).toBe(liveOpId);
    expect(plannerStore.goals[0]?.targetElite).toBe(4);
    expect(plannerStore.goals[0]?.targetSkills).toEqual([12, 12, 12, 12]);
    expect(plannerStore.goals[0]?.includeWeapon).toBe(false);

    // Reconciling a live weapon already in essenceStore.graduatedWeaponIds backfills flawless ranks in rosterStore silently
    rosterStore.applyFreshStart();
    expect(rosterStore.weapons[liveWpnId]).toBeUndefined();
    storageMap.set(
      "efkit:essence",
      JSON.stringify({
        selectedWeaponIds: [liveWpnId],
        graduatedWeaponIds: [liveWpnId],
        mode: "engrave",
        initialized: true,
      }),
    );
    appHistory.clear();
    essenceStore.reconcileWithCatalog();
    expect(rosterStore.weapons[liveWpnId]?.ranks).toEqual([9, 9, 4]);
    expect(appHistory.undoCount).toBe(0);
  });
});
