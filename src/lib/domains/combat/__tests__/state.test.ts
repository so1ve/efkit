import { describe, expect, it } from "vitest";
import {
  buildOpenDiscoveryQuery,
  buildSlotSubstituteQuery,
} from "#lib/domains/combat/query";
import { resolveSquadLoadout, toSolverSlotInput } from "#lib/domains/combat/loadout";
import {
  applyProgressionSourceToSquad,
  applySavedSquadSnapshot,
  buildCombatReplayRequest,
  buildCombatSolveQuery,
  areTierSolutionsIdentical,
  countActiveSceneConditions,
  countSquadRosterDiffs,
  createDefaultCombatState,
  createSavedSquadSnapshot,
  DEFAULT_PICKUP_FOOTWORK_MS,
  EXTRA_STAT_BOUNDS,
  getTierAvailability,
  MAX_SAVED_SQUADS,
  needsFullSolveForTargetChange,
  sanitizeCombatState,
  sanitizeConditions,
  sanitizePinnedComboPriority,
  solveContextSignature,
} from "#lib/domains/combat/state";
import { deleteProgramInstruction, insertProgramInstruction } from "#lib/domains/combat/timeline-editor";
import type {
  CombatPlannedGoalMap,
  CombatPlannerState,
  CombatRosterEntry,
  CombatWeaponMap,
} from "#lib/domains/combat/types";
import { OPERATOR_ID } from "#lib/domains/operators/operators.gen";
import { makeSyntheticSolution, replayCombatSync, stateForPreset } from "./test-helpers";

describe("custom rotation state", () => {
  it("preserves an empty editable draft after deleting the last instruction", () => {
    const state = stateForPreset("cryst_si_last_rite");
    const insert = () => insertProgramInstruction(state.customProgram ?? [], state.squad, {
      action: "battle", operatorId: state.squad[0].operatorId,
      scenario: state.scenario, afterProgramIndex: null,
    });
    const first = insert();
    expect(first.program[0].loopRound).toBe(1);
    const deleted = deleteProgramInstruction(first.program, 0, 0);
    expect(deleted).toEqual({ program: [], nextSelectedIndex: null });
    state.customProgram = deleted!.program;
    expect(sanitizeCombatState(JSON.parse(JSON.stringify(state))).customProgram).toEqual([]);
    expect(insert()).toEqual(first);
    expect(sanitizeCombatState({ ...state, customProgram: null }).customProgram).toBeNull();
  });

  it("keys the benchmark on solver inputs, independent of draft edits and policy insertion order", () => {
    const state = stateForPreset("hybrid_si_rossi_arcane_gilberta");
    state.progressionSource = "custom";
    state.derivedPolicies = { a: "prefer", b: "forbid" };
    const key = (value: CombatPlannerState) => solveContextSignature(value, buildCombatSolveQuery(value));
    const initial = key(state);
    expect(key({ ...state, customProgram: [], derivedPolicies: { b: "forbid", a: "prefer" } })).toBe(initial);
    const changes: Array<(s: CombatPlannerState) => void> = [
      (s) => { s.scenario = "timed"; },
      (s) => { s.timedSeconds += 1; },
      (s) => { s.hotBurstSeconds += 1; },
      (s) => { s.squad[0].level -= 1; },
      (s) => { s.squad[0].extraCritRate += 0.1; },
      (s) => { s.squad.reverse(); },
      (s) => { s.pinnedMainControl = s.squad[1].operatorId; },
      (s) => { s.progressionSource = "benchmark_56"; },
      (s) => { s.gearScope = "weapons_and_equips"; },
      (s) => { s.squad[0].tacticalItemAuto = true; },
      (s) => { s.squad[0].prebattlePotionId = "item_inn_drink_5"; },
      (s) => { s.target.conditions.enemyAttacks = true; },
      (s) => { s.target.conditions.pickupFootworkMs = 600; },
      (s) => { s.derivedPolicies.a = "forbid"; },
    ];
    for (const change of changes) {
      const next = structuredClone(state);
      change(next);
      expect(key(next)).not.toBe(initial);
    }
  });

  it("replays the selected tier and omits missing or infeasible benchmarks", () => {
    const state = stateForPreset("hybrid_si_rossi_arcane_gilberta");
    state.activeTier = "limit";
    const squad = resolveSquadLoadout(state.squad);
    const autoSolution = makeSyntheticSolution(squad, { tier: "limit" });
    const program = insertProgramInstruction([], squad, {
      action: "battle", operatorId: squad[0].operatorId, afterProgramIndex: null, scenario: state.scenario,
    }).program;
    autoSolution.program = program;
    const request = buildCombatReplayRequest(state, { squad, program, autoSolution });
    expect(request.tier).toBe("limit");
    expect(request.benchmarkProgram).toEqual(program);
    const response = replayCombatSync(request);
    expect(response.report?.tier).toBe("limit");
    expect(response.report?.slotCapabilities).toHaveLength(4);
    expect(response.comparison?.elapsedDpsDeltaPct).toBe(0);
    const blockedBenchmark = replayCombatSync({
      ...request, benchmarkProgram: [{ ...program[0], action: "plunge" }],
    });
    expect(blockedBenchmark.report?.feasible).toBe(true);
    expect(blockedBenchmark.comparison).toBeUndefined();
    autoSolution.feasible = false;
    expect(buildCombatReplayRequest(state, { squad, program, autoSolution }).benchmarkProgram).toBeUndefined();
    const stale = buildCombatReplayRequest(state, { squad, program });
    expect(stale.benchmarkProgram).toBeUndefined();
  });
});

describe("automatic consumable state", () => {
  it("round-trips per-slot auto flags", () => {
    const state = stateForPreset("cryst_si_last_rite");
    expect(buildCombatSolveQuery(state).teams[0]!.autoConsumables).toBe(false);
    state.squad[0].tacticalItemAuto = true;
    state.squad[0].prebattlePotionId = "item_inn_drink_5";
    state.squad[1].prebattlePotionAuto = true;
    const restored = sanitizeCombatState(JSON.parse(JSON.stringify(state)));
    expect(restored).toEqual(state);
    const query = buildCombatSolveQuery(restored);
    const team0 = query.teams[0]!;
    const slots = team0.members.kind === "fixed" ? team0.members.slots : [];
    expect(team0.autoConsumables).toBe(true);
    expect(slots[0]).toMatchObject({ tacticalItemLocked: false, prebattlePotionId: "item_inn_drink_5", prebattlePotionLocked: true });
    expect(slots[1]).toMatchObject({ tacticalItemLocked: true, prebattlePotionLocked: false });
    expect(slots[2]).toMatchObject({ tacticalItemLocked: true, prebattlePotionLocked: true });
  });

  it.each([
    ["tacticalItemId", "item_dog_1_slimeml_1_1"],
    ["prebattlePotionId", "item_inn_drink_5"],
  ] as const)("keeps tiers distinct when only %s differs", (key, id) => {
    const { squad } = stateForPreset("cryst_si_last_rite");
    const { operatorId, weaponId, equipIds } = toSolverSlotInput(squad[0]);
    const gear = { slot: 0, operatorId, weaponId, equipIds, changedWeapon: false, changedEquips: false };
    const resolved = resolveSquadLoadout(squad);
    const standard = makeSyntheticSolution(resolved, { tier: "standard", squadLoadout: [gear] });
    const easy = makeSyntheticSolution(resolved, { tier: "easy", squadLoadout: [{ ...gear, [key]: id }] });
    expect(areTierSolutionsIdentical(standard, easy)).toBe(false);
    expect(getTierAvailability([standard, easy]).easy.disabled).toBe(false);
  });
});

describe("extra stat clamping and roster weapon adoption", () => {
  it("clamps extreme negative/overflow extra* stats and keeps panels/damage positive", () => {
    const raw = stateForPreset("cryst_si_last_rite");
    raw.squad[0].extraAtkPct = -500;
    raw.squad[0].extraElemDmg = -900;
    raw.squad[0].extraCritRate = 999;
    raw.squad[0].extraCritDmg = -300;
    raw.squad[0].extraUltCharge = -200;
    raw.squad[0].extraArtsIntensity = -50;
    raw.squad[1].extraAtkPct = Number.NaN;
    raw.squad[1].extraUltCharge = Number.POSITIVE_INFINITY;

    const sanitized = sanitizeCombatState(raw);
    expect(sanitized.squad[0]).toMatchObject({
      extraAtkPct: EXTRA_STAT_BOUNDS.extraAtkPct.min,
      extraElemDmg: EXTRA_STAT_BOUNDS.extraElemDmg.min,
      extraCritRate: EXTRA_STAT_BOUNDS.extraCritRate.max,
      extraCritDmg: EXTRA_STAT_BOUNDS.extraCritDmg.min,
      extraUltCharge: EXTRA_STAT_BOUNDS.extraUltCharge.min,
      extraArtsIntensity: EXTRA_STAT_BOUNDS.extraArtsIntensity.min,
    });
    expect(sanitized.squad[1].extraAtkPct).toBe(0);
    expect(sanitized.squad[1].extraUltCharge).toBe(0);

    const squad = resolveSquadLoadout(sanitized.squad);
    const program = insertProgramInstruction([], squad, {
      action: "battle",
      operatorId: squad[0].operatorId,
      afterProgramIndex: null,
      scenario: sanitized.scenario,
    }).program;
    const replay = replayCombatSync(buildCombatReplayRequest(sanitized, { squad, program }));
    expect(replay.ok).toBe(true);
    expect(replay.report!.panels[0].panelAtk).toBeGreaterThan(0);
    expect(replay.report!.panels[0].ultChargeEff).toBeGreaterThan(0);
    expect(replay.report!.totalDamage).toBeGreaterThan(0);
  });

  it("adopts compatible roster weapons under progressionSource='roster' while respecting type validation and manual overrides", () => {
    const state = stateForPreset("cryst_si_last_rite");
    state.progressionSource = "roster";
    state.gearScope = "keep_weapons";
    const siId = OPERATOR_ID.si;
    const lrId = OPERATOR_ID.last_rite;
    const roster: Partial<Record<typeof siId, CombatRosterEntry>> = {
      [siId]: {
        owned: true,
        elite: 3,
        level: 70,
        skills: [8, 9, 8, 10],
        weaponId: "wpn_claym_0008",
        weaponLevel: 63,
      },
      [lrId]: {
        owned: true,
        elite: 3,
        level: 70,
        skills: [8, 8, 8, 8],
        // Wrong weapon type (funnel instead of claymore/sword)
        weaponId: "wpn_funnel_0001",
        weaponLevel: 60,
      },
    };

    const query = buildCombatSolveQuery(state, roster);
    const slots = query.teams[0]!.members.kind === "fixed" ? query.teams[0]!.members.slots : [];
    expect(slots[0].weaponId).toBe("wpn_claym_0008");
    expect(slots[0].weaponLevel).toBe(63);
    expect(slots[0].weaponLocked).toBe(false);
    // Incompatible roster weapon falls back to neutral weapon
    expect(slots[1].weaponId).not.toBe("wpn_funnel_0001");

    const resolved = resolveSquadLoadout(
      applyProgressionSourceToSquad(state.squad, "roster", roster),
      null,
      roster,
    );
    expect(resolved[0].weaponId).toBe("wpn_claym_0008");
    expect(resolved[0].weaponSource).toBe("auto");

    // Manual override always takes precedence over roster weapon
    state.squad[0].weaponOverride = "wpn_claym_0004";
    const queryWithOverride = buildCombatSolveQuery(state, roster);
    const overrideSlots =
      queryWithOverride.teams[0]!.members.kind === "fixed" ? queryWithOverride.teams[0]!.members.slots : [];
    expect(overrideSlots[0].weaponId).toBe("wpn_claym_0004");
    expect(overrideSlots[0].weaponLocked).toBe(true);

    // Materializing roster -> custom preserves the valid roster weapon
    state.squad[0].weaponOverride = null;
    const materialized = applyProgressionSourceToSquad(state.squad, "roster", roster, {
      materializeRosterWeapon: true,
    });
    expect(materialized[0].weaponOverride).toBe("wpn_claym_0008");
    expect(materialized[1].weaponOverride).toBeNull();

    // Full-field roster sync: owned adopts potential, weaponRanks, equipIds, equipForge;
    // unowned resets cleanly to benchmark_01 defaults (zero leak from previous benchmark_56/custom state!)
    const dirtySquad = applyProgressionSourceToSquad(state.squad, "benchmark_56");
    const equipSet: [string, string, string, string] = [
      "item_equip_t4_suit_atk02_body_01",
      "item_equip_t4_suit_atk02_hand_01",
      "item_equip_t4_suit_atk02_edc_01",
      "item_equip_t4_suit_atk02_edc_05",
    ];
    const richRoster: Partial<Record<typeof siId | typeof lrId, CombatRosterEntry>> = {
      [siId]: {
        owned: true,
        elite: 4,
        level: 85,
        potential: 3,
        skills: [9, 12, 10, 12],
        weaponId: "wpn_claym_0008",
        weaponLevel: 85,
        weaponRanks: [9, 9, 6],
        equipIds: equipSet,
        equipForge: 2,
      },
      [lrId]: {
        owned: false,
        elite: 0,
        level: 1,
        potential: 0,
        skills: [1, 1, 1, 1],
        weaponId: "",
        weaponLevel: 1,
      },
    };
    const synced = applyProgressionSourceToSquad(dirtySquad, "roster", richRoster);
    expect(synced[0]).toMatchObject({
      elite: 4,
      level: 85,
      potential: 3,
      skillLevels: [9, 12, 10, 12],
      weaponLevel: 85,
      weaponRanks: [9, 9, 6],
      equipForge: 2,
    });
    // Unowned slot resets cleanly to 0+1 baseline instead of leaking benchmark_56 P5 / [9,9,9]
    expect(synced[1]).toMatchObject({
      elite: 4,
      level: 90,
      potential: 0,
      skillLevels: [12, 12, 12, 12],
      weaponLevel: 90,
      weaponRanks: [9, 9, 4],
      equipForge: 3,
    });
    const resolvedRich = resolveSquadLoadout(synced, null, richRoster);
    expect(resolvedRich[0].equipIds).toEqual(equipSet);
    const materializedRich = applyProgressionSourceToSquad(dirtySquad, "roster", richRoster, {
      materializeRosterWeapon: true,
    });
    expect(materializedRich[0].equipOverrides).toEqual(equipSet);
  });

  it("defaults pickupFootworkMs to 1100, clamps to 0..5000, and excludes default 1100 from active condition count", () => {
    const fresh = sanitizeConditions();
    expect(fresh.pickupFootworkMs).toBe(DEFAULT_PICKUP_FOOTWORK_MS);
    expect(fresh.pickupFootworkMs).toBe(1100);
    expect(countActiveSceneConditions(fresh)).toBe(0);

    expect(sanitizeConditions({ pickupFootworkMs: -250 }).pickupFootworkMs).toBe(0);
    expect(sanitizeConditions({ pickupFootworkMs: 0 }).pickupFootworkMs).toBe(0);
    expect(countActiveSceneConditions(sanitizeConditions({ pickupFootworkMs: 0 }))).toBe(1);

    expect(sanitizeConditions({ pickupFootworkMs: 8888 }).pickupFootworkMs).toBe(5000);
    expect(sanitizeConditions({ pickupFootworkMs: 649.6 }).pickupFootworkMs).toBe(650);
    expect(sanitizeConditions({ pickupFootworkMs: Number.NaN }).pickupFootworkMs).toBe(1100);

    const twoActive = sanitizeConditions({ enemyAttacks: true, pickupFootworkMs: 1800 });
    expect(countActiveSceneConditions(twoActive)).toBe(2);
  });

  it("resolves weapon level and potential dynamically by selected weaponId in roster mode and detects personal roster diffs", () => {
    const state = stateForPreset("cryst_si_last_rite");
    state.progressionSource = "roster";
    const siId = OPERATOR_ID.si;
    const roster: Partial<Record<typeof siId, CombatRosterEntry>> = {
      [siId]: {
        owned: true,
        elite: 4,
        level: 90,
        potential: 2,
        skills: [12, 12, 12, 12],
        weaponId: "wpn_claym_0008",
        weaponLevel: 90,
        weaponRanks: [9, 9, 4],
        equipForge: 3,
      },
    };
    const weapons: CombatWeaponMap = {
      wpn_claym_0008: { owned: true, level: 90, ranks: [9, 9, 4] },
      wpn_claym_0004: { owned: true, level: 75, ranks: [9, 9, 7] },
      wpn_claym_0003: { owned: false, level: 1, ranks: [1, 1, 1] },
    };

    // No override -> uses roster-equipped weapon's armory stats
    const baseQuery = buildCombatSolveQuery(state, roster, { weapons });
    const baseSlots = baseQuery.teams[0]!.members.kind === "fixed" ? baseQuery.teams[0]!.members.slots : [];
    expect(baseSlots[0].weaponId).toBe("wpn_claym_0008");
    expect(baseSlots[0].weaponLevel).toBe(90);
    expect(baseSlots[0].weaponRanks).toEqual([9, 9, 4]);

    // Switching weaponOverride to another owned armory weapon dynamically pulls its level & potential
    state.squad[0].weaponOverride = "wpn_claym_0004";
    const swappedQuery = buildCombatSolveQuery(state, roster, { weapons });
    const swappedSlots = swappedQuery.teams[0]!.members.kind === "fixed" ? swappedQuery.teams[0]!.members.slots : [];
    expect(swappedSlots[0].weaponId).toBe("wpn_claym_0004");
    expect(swappedSlots[0].weaponLevel).toBe(75);
    expect(swappedSlots[0].weaponRanks).toEqual([9, 9, 7]);

    // Switching weaponOverride to an unowned weapon falls back cleanly to Lv.90 0-potential baseline
    state.squad[0].weaponOverride = "wpn_claym_0003";
    const unownedQuery = buildCombatSolveQuery(state, roster, { weapons });
    const unownedSlots = unownedQuery.teams[0]!.members.kind === "fixed" ? unownedQuery.teams[0]!.members.slots : [];
    expect(unownedSlots[0].weaponId).toBe("wpn_claym_0003");
    expect(unownedSlots[0].weaponLevel).toBe(90);
    expect(unownedSlots[0].weaponRanks).toEqual([9, 9, 4]);

    // Default combat state respects defaultToRoster flag
    expect(createDefaultCombatState(roster).progressionSource).toBe("benchmark_01");
    expect(createDefaultCombatState(roster, { defaultToRoster: true }).progressionSource).toBe("roster");

    // countSquadRosterDiffs detects potential/weapon differences under benchmark_01 and returns 0 under roster
    state.squad[0].weaponOverride = "wpn_claym_0004";
    state.progressionSource = "benchmark_01";
    const benchWorking = applyProgressionSourceToSquad(state.squad, "benchmark_01", roster, { weapons });
    expect(countSquadRosterDiffs(state, benchWorking, roster, weapons)).toBeGreaterThanOrEqual(1);
    state.progressionSource = "roster";
    const rosterWorking = applyProgressionSourceToSquad(state.squad, "roster", roster, { weapons });
    expect(countSquadRosterDiffs(state, rosterWorking, roster, weapons)).toBe(0);
  });

  it("applies rosterStage (actual/planned/maxed), owned weaponPool + weaponCopyLimits, pinnedComboPriority, and target.level invariance", () => {
    const state = stateForPreset("cryst_si_last_rite");
    state.progressionSource = "roster";
    state.gearScope = "weapons_and_equips";
    state.weaponPoolMode = "owned";
    state.weaponCopyStrict = true;

    const siId = OPERATOR_ID.si;
    const lrId = OPERATOR_ID.last_rite;
    const roster: Partial<Record<typeof siId | typeof lrId, CombatRosterEntry>> = {
      [siId]: {
        owned: true,
        elite: 2,
        level: 50,
        potential: 1,
        skills: [6, 6, 6, 6],
        weaponId: "wpn_claym_0008",
        weaponLevel: 50,
        weaponRanks: [4, 4, 1],
        equipForge: 1,
      },
      [lrId]: {
        owned: true,
        elite: 4,
        level: 90,
        potential: 0,
        skills: [12, 12, 12, 12],
        weaponId: "wpn_claym_0004",
        weaponLevel: 90,
        weaponRanks: [9, 9, 4],
        equipForge: 3,
      },
    };
    const weapons: CombatWeaponMap = {
      wpn_claym_0008: { owned: true, count: 1, level: 50, ranks: [4, 4, 1] },
      wpn_claym_0004: { owned: true, count: 2, level: 90, ranks: [9, 9, 4] },
      wpn_claym_0003: { owned: false, count: 0, level: 1, ranks: [1, 1, 1] },
    };
    const plannedGoals: CombatPlannedGoalMap = {
      [siId]: {
        elite: 4,
        level: 90,
        skills: [9, 12, 10, 12],
        includeWeapon: true,
        weaponId: "wpn_claym_0004",
        weaponLevel: 85,
      },
    };

    // Actual stage uses real roster level & owned pool with copy limits
    state.rosterStage = "actual";
    const actualQuery = buildCombatSolveQuery(state, roster, { weapons, plannedGoals });
    const actualSlots = actualQuery.teams[0]!.members.kind === "fixed" ? actualQuery.teams[0]!.members.slots : [];
    expect(actualSlots[0].level).toBe(50);
    expect(actualSlots[0].weaponPool?.map((w) => w.weaponId)).toEqual(
      expect.arrayContaining(["wpn_claym_0008", "wpn_claym_0004"]),
    );
    expect(actualSlots[0].weaponPool?.some((w) => w.weaponId === "wpn_claym_0003")).toBe(false);
    expect(actualQuery.inventory.mode).toBe("owned_with_copy_limits");
    expect(actualQuery.inventory.weaponCopies).toEqual({
      wpn_claym_0008: 1,
      wpn_claym_0004: 2,
    });

    // Planned stage overlays planner target levels/skills
    state.rosterStage = "planned";
    const plannedQuery = buildCombatSolveQuery(state, roster, { weapons, plannedGoals });
    const plannedSlots = plannedQuery.teams[0]!.members.kind === "fixed" ? plannedQuery.teams[0]!.members.slots : [];
    expect(plannedSlots[0].elite).toBe(4);
    expect(plannedSlots[0].level).toBe(90);
    expect(plannedSlots[0].skillLevels).toEqual([9, 12, 10, 12]);

    // Maxed stage projects owned operators to Lv.90 M3 while keeping owned potential
    state.rosterStage = "maxed";
    const maxedQuery = buildCombatSolveQuery(state, roster, { weapons, plannedGoals });
    const maxedSlots = maxedQuery.teams[0]!.members.kind === "fixed" ? maxedQuery.teams[0]!.members.slots : [];
    expect(maxedSlots[0].level).toBe(90);
    expect(maxedSlots[0].potential).toBe(1);
    expect(maxedSlots[0].skillLevels).toEqual([12, 12, 12, 12]);

    // pinnedComboPriority sanitizes to exact squad permutation and propagates to solve + replay
    const reversedOrder = [...state.squad.map((s) => s.operatorId)].reverse();
    expect(sanitizePinnedComboPriority(reversedOrder, state.squad)).toEqual(reversedOrder);
    expect(sanitizePinnedComboPriority([siId, siId, lrId, lrId], state.squad)).toBeNull();
    state.pinnedComboPriority = reversedOrder;
    const pinnedQuery = buildCombatSolveQuery(state, roster, { weapons });
    expect(pinnedQuery.teams[0]!.pinnedComboPriority).toEqual(reversedOrder);
    const replayReq = buildCombatReplayRequest(state, {
      squad: resolveSquadLoadout(state.squad, null, roster, state.gearScope),
      program: [],
    });
    expect(replayReq.pinnedComboPriority).toEqual(reversedOrder);

    // solveContextSignature ignores target.level so Lv slider never triggers a worker re-solve
    const sigLv90 = solveContextSignature(
      { ...state, target: { ...state.target, level: 90 } },
      buildCombatSolveQuery({ ...state, target: { ...state.target, level: 90 } }, roster, { weapons }),
    );
    const sigLv60 = solveContextSignature(
      { ...state, target: { ...state.target, level: 60 } },
      buildCombatSolveQuery({ ...state, target: { ...state.target, level: 60 } }, roster, { weapons }),
    );
    expect(sigLv60).toBe(sigLv90);

    // needsFullSolveForTargetChange skips background solve under locked_only or uniform res scaling
    const baseTarget = state.target;
    const defOnlyTarget = { ...baseTarget, def: baseTarget.def + 200 };
    const diffResTarget = {
      ...baseTarget,
      res: { ...baseTarget.res, Cryst: baseTarget.res.Cryst + 30 },
    };
    expect(needsFullSolveForTargetChange(baseTarget, diffResTarget, "locked_only")).toBe(false);
    expect(needsFullSolveForTargetChange(baseTarget, defOnlyTarget, "weapons_and_equips")).toBe(false);
    expect(needsFullSolveForTargetChange(baseTarget, diffResTarget, "weapons_and_equips")).toBe(true);
  });

  it("builds unified SolveQuery for open discovery (0..3 locked, excluded, multi-team) and 1-slot substitution", () => {
    const state = stateForPreset("cryst_si_last_rite");
    const [op0, op1, op2, op3] = state.squad.map((s) => s.operatorId);
    const partialRoster: Partial<Record<typeof op0, CombatRosterEntry>> = {
      [op0]: { owned: true, elite: 4, level: 90 },
      [op1]: { owned: true, elite: 4, level: 90 },
      [op2]: { owned: true, elite: 4, level: 90 },
      [op3]: { owned: false, elite: 0, level: 1 },
      [OPERATOR_ID.xaihi]: { owned: true, elite: 4, level: 80 },
      [OPERATOR_ID.snowshine]: { owned: true, elite: 3, level: 70 },
    };

    const subQuery = buildSlotSubstituteQuery({
      state,
      slotIndex: 3,
      roster: partialRoster,
      ownedOnly: true,
    });
    expect(subQuery.teams).toHaveLength(1);
    expect(subQuery.teams[0]!.members).toEqual({
      kind: "complete",
      required: [op0, op1, op2],
      excluded: [op3],
      size: 4,
    });
    expect(subQuery.roster.operators.map((o) => o.operatorId)).toEqual(
      expect.arrayContaining([op0, op1, op2, OPERATOR_ID.xaihi, OPERATOR_ID.snowshine]),
    );

    const openQuery = buildOpenDiscoveryQuery({
      state,
      requiredOperators: [op0, op1],
      excludedOperators: [OPERATOR_ID.snowshine],
      teamCount: 2,
      ownedOnly: true,
      optimizeFormation: true,
      roster: partialRoster,
    });
    expect(openQuery.teams).toHaveLength(2);
    expect(openQuery.teams[0]!.members).toEqual({
      kind: "complete",
      required: [op0, op1],
      excluded: [OPERATOR_ID.snowshine],
      size: 4,
    });
    expect(openQuery.teams[0]!.formation).toBe("optimize_slot0");
    expect(openQuery.teams[1]!.members).toEqual({
      kind: "complete",
      required: [],
      excluded: [OPERATOR_ID.snowshine],
      size: 4,
    });
    expect(openQuery.roster.operators.some((o) => o.operatorId === OPERATOR_ID.snowshine)).toBe(false);
  });

  it("projects protocol_lv85, unifies auto-weapon armory ranks inside resolveSquadLoadout, and caps savedSquads at 15", () => {
    const state = stateForPreset("cryst_si_last_rite");
    const lv85 = applyProgressionSourceToSquad(state.squad, "protocol_lv85");
    for (const slot of lv85) {
      expect(slot.level).toBe(85);
      expect(slot.elite).toBe(4);
      expect(slot.potential).toBe(0);
      expect(slot.skillLevels).toEqual([9, 9, 9, 9]);
      expect(slot.weaponLevel).toBe(85);
      expect(slot.weaponRanks).toEqual([9, 9, 4]);
      expect(slot.equipForge).toBe(3);
    }

    // Unified resolveSquadLoadout projects auto-solved weapon armory stats without store patching
    const siId = OPERATOR_ID.si;
    const weapons: CombatWeaponMap = {
      wpn_claym_0008: { owned: true, level: 74, ranks: [6, 5, 2] },
    };
    const roster: Partial<Record<typeof siId, CombatRosterEntry>> = {
      [siId]: {
        owned: true,
        elite: 4,
        level: 90,
        skills: [12, 12, 12, 12],
        weaponId: "wpn_claym_0004",
        weaponLevel: 90,
      },
    };
    const resolved = resolveSquadLoadout(
      applyProgressionSourceToSquad(state.squad, "roster", roster, { weapons }),
      [
        {
          slot: 0,
          operatorId: siId,
          weaponId: "wpn_claym_0008",
          equipIds: ["", "", "", ""],
          changedWeapon: true,
          changedEquips: false,
        },
      ],
      { source: "roster", rosterStage: "actual", roster, weapons },
      "weapons_and_equips",
    );
    expect(resolved[0].weaponId).toBe("wpn_claym_0008");
    expect(resolved[0].weaponLevel).toBe(74);
    expect(resolved[0].weaponRanks).toEqual([6, 5, 2]);

    // Saved squad snapshots round-trip, apply cleanly, and cap at MAX_SAVED_SQUADS (15)
    const savedList = Array.from({ length: MAX_SAVED_SQUADS + 3 }, (_, i) =>
      createSavedSquadSnapshot(
        { ...state, scenario: i % 2 === 0 ? "hot_burst" : "sustained", progressionSource: "protocol_lv85" },
        { id: `slot_${i}`, name: `测试编队 ${i + 1}`, now: 1_700_000_000_000 + i },
      ),
    );
    const sanitized = sanitizeCombatState({ ...state, version: 11, savedSquads: savedList });
    expect(sanitized.version).toBe(11);
    expect(sanitized.savedSquads).toHaveLength(MAX_SAVED_SQUADS);
    expect(sanitized.savedSquads[0].progressionSource).toBe("protocol_lv85");

    const applied = applySavedSquadSnapshot(state, sanitized.savedSquads[0]);
    expect(applied.presetId).toBe("saved:slot_0");
    expect(applied.scenario).toBe("hot_burst");
    expect(applied.progressionSource).toBe("protocol_lv85");
  });
});
