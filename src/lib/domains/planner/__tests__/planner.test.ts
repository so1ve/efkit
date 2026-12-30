import { describe, expect, it } from "vitest";
import { getShipCatalogOperator, maxSkillNodesFor } from "#lib/domains/dijiang/catalog";
import { OPERATOR_ID } from "#lib/domains/operators/operators.gen";
import {
  computeGoalCost,
  resolveGraduatedSpaceshipSkillNodes,
  selectOperatorsByItem,
} from "#lib/domains/planner/cost";
import {
  applyGoalPreset,
  createGoalForOperator,
  defaultPlannerState,
  resolveGoalWithRoster,
  sanitizeGoal,
  sanitizePlannerState,
} from "#lib/domains/planner/goal";
import {
  computePlannerSummary,
  type PlannerBaseOutput,
} from "#lib/domains/planner/summary";
import { createDefaultProfileRoster, sanitizeProfileEntry } from "#lib/domains/roster/profile";
import type { WeaponProgressMap } from "#lib/domains/roster/weapons";

function makeBaseOutput(overrides?: Partial<PlannerBaseOutput>): PlannerBaseOutput {
  return {
    baseOpExpDaily: 0,
    baseWpExpDaily: 0,
    currentMfg: ["op_exp", "wp_exp"],
    currentGrow: { crystal: 3, fungus: 3, mineral: 3 },
    growLevel: 3,
    maxGrowPlots: 9,
    growDailyEqHoursByKind: { crystal: 72, fungus: 72, mineral: 72 },
    ...overrides,
  };
}

describe("planner domain calculations (target-only goals + live roster baseline)", () => {
  it("keys goals by canonical OperatorId with no synthetic id or cur* mirror", () => {
    const freshRoster = createDefaultProfileRoster("fresh");
    const goal = createGoalForOperator(OPERATOR_ID.laevatain, "core_m3", freshRoster[OPERATOR_ID.laevatain]);
    expect(goal.operatorId).toBe(OPERATOR_ID.laevatain);
    expect("id" in goal).toBe(false);
    expect("curLevel" in goal).toBe(false);
    expect(goal.targetElite).toBe(4);
    expect(goal.targetLevel).toBe(80);
  });

  it("computes strictly lower cost as current roster progression increases", () => {
    const fresh = sanitizeProfileEntry({
      id: OPERATOR_ID.laevatain,
      owned: true,
      elite: 0,
      level: 1,
      skills: [1, 1, 1, 1],
    });
    const mid = sanitizeProfileEntry({
      id: OPERATOR_ID.laevatain,
      owned: true,
      elite: 3,
      level: 60,
      skills: [6, 9, 6, 9],
    });
    const maxed = sanitizeProfileEntry({
      id: OPERATOR_ID.laevatain,
      owned: true,
      elite: 4,
      level: 90,
      skills: [12, 12, 12, 12],
    });

    const goal = applyGoalPreset(
      createGoalForOperator(OPERATOR_ID.laevatain, "grad_90", fresh),
      "grad_90",
      fresh,
    );
    const wid = goal.weaponId;
    const wFresh: WeaponProgressMap = {
      [wid]: { weaponId: wid, owned: true, count: 1, breakStage: 0, level: 1, ranks: [4, 4, 1] },
    };
    const wMid: WeaponProgressMap = {
      [wid]: { weaponId: wid, owned: true, count: 1, breakStage: 3, level: 60, ranks: [6, 6, 2] },
    };
    const wMaxed: WeaponProgressMap = {
      [wid]: { weaponId: wid, owned: true, count: 1, breakStage: 4, level: 90, ranks: [9, 9, 4] },
    };
    const cFresh = computeGoalCost(goal, fresh, wFresh);
    const cMid = computeGoalCost(goal, mid, wMid);
    const cMaxed = computeGoalCost(goal, maxed, wMaxed);

    expect(cFresh.combatExp).toBeGreaterThan(cMid.combatExp);
    expect(cFresh.tcreds).toBeGreaterThan(cMid.tcreds);
    expect(cFresh.sanityEquiv).toBeGreaterThan(cMid.sanityEquiv);
    expect(cMaxed.combatExp).toBe(0);
    expect(cMaxed.cognitiveExp).toBe(0);
    expect(cMaxed.tcreds).toBe(0);
  });

  it("deducts shared inventory and reflects base output toggle in summary", () => {
    const roster = createDefaultProfileRoster("fresh");
    const goal = createGoalForOperator(OPERATOR_ID.laevatain, "core_m3", roster[OPERATOR_ID.laevatain]);
    const state = sanitizePlannerState({
      ...defaultPlannerState(),
      goals: [goal],
      dailySanity: 200,
      includeBaseOutput: true,
    });

    const baseOutput = makeBaseOutput({
      baseOpExpDaily: 200_000,
      baseWpExpDaily: 200_000,
    });

    const withBase = computePlannerSummary(state, roster, {}, baseOutput);
    const withoutBase = computePlannerSummary(
      { ...state, includeBaseOutput: false },
      roster,
      {},
      baseOutput,
    );
    const withLargeGoldInv = computePlannerSummary(
      state,
      roster,
      { item_gold: 999 },
      baseOutput,
    );

    expect(withBase.activeGoalCount).toBe(1);
    expect(withBase.pureFarmSanity).toBeGreaterThan(0);
    expect(withBase.withBaseDays).toBeLessThanOrEqual(withoutBase.withBaseDays);
    expect(withLargeGoldInv.pureFarmSanity).toBeLessThan(withBase.pureFarmSanity);

    const byItem = selectOperatorsByItem(state.goals, roster);
    expect(byItem.item_gold?.[0]?.operatorId).toBe(OPERATOR_ID.laevatain);
    expect(sanitizeGoal({ operatorId: "invalid_op" })).toBeNull();
  });

  it("P-P0-2 & P-P1-1: matches boss yield sanity between goal cost and summary, and separates equivalent sanity from integer-run route stamina & days", () => {
    const roster = createDefaultProfileRoster("maxed");
    roster[OPERATOR_ID.endministrator] = sanitizeProfileEntry({
      id: OPERATOR_ID.endministrator,
      owned: true,
      elite: 4,
      level: 80,
      skills: [9, 9, 9, 9],
    });

    const goal = sanitizeGoal({
      operatorId: OPERATOR_ID.endministrator,
      enabled: true,
      targetLevel: 80,
      targetElite: 4,
      targetSkills: [10, 9, 9, 9],
      includeTalents: false,
      includeAttributes: false,
      includeBaseSkills: false,
      includeWeapon: false,
      weaponId: "",
      targetWeaponLevel: 80,
      targetWeaponBreak: 4,
    });

    const cost = computeGoalCost(goal, roster[OPERATOR_ID.endministrator]);
    const summary = computePlannerSummary(
      sanitizePlannerState({
        ...defaultPlannerState(),
        goals: [goal],
        dailySanity: 200,
        includeBaseOutput: false,
      }),
      roster,
      {},
      makeBaseOutput(),
    );

    // 6 boss mats at yield=9, stamina=120 => 80 equiv sanity, 1 run = 120 route sanity
    // 15 prisms at yield=17, stamina=80 => 70.59 equiv sanity, 1 run = 80 route sanity
    // 24,000 T-Creds at 34,000/80 => 56.47 equiv sanity, 1 run = 80 route sanity
    expect(cost.sanityEquiv).toBeCloseTo(207.06, 1);
    expect(summary.pureFarmEquivSanity).toBeCloseTo(cost.sanityEquiv, 4);
    expect(summary.pureFarmSanity).toBe(280);
    expect(summary.pureFarmDays).toBeCloseTo(1.4, 6);
    expect(summary.withBaseDays).toBeCloseTo(1.4, 6);

    const bossRow = summary.dungeonPlan.find((d) => d.kind === "boss");
    expect(bossRow?.runs).toBe(1);
    expect(bossRow?.sanity).toBe(120);
    expect(summary.dungeonPlan.reduce((s, d) => s + d.sanity, 0)).toBe(280);
  });

  it("P-P0-3: only inherits weapon progress for the same weapon, and diffs/writes back base-skill nodes accurately", () => {
    // Independent weapon progress: wpn_sword_0021 is Lv.90 B4, wpn_sword_0014 is untouched -> Lv.1 B0
    const endmin = sanitizeProfileEntry({
      id: OPERATOR_ID.endministrator,
      owned: true,
      elite: 4,
      level: 80,
      skills: [9, 9, 9, 9],
      weaponId: "wpn_sword_0021",
    });
    const weapons: WeaponProgressMap = {
      wpn_sword_0021: {
        weaponId: "wpn_sword_0021",
        owned: true,
        count: 1,
        breakStage: 4,
        level: 90,
        ranks: [9, 9, 4],
      },
    };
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
    const resolvedSwitch = resolveGoalWithRoster(switchGoal, endmin, weapons);
    expect(resolvedSwitch.curWeaponLevel).toBe(1);
    expect(resolvedSwitch.curWeaponBreak).toBe(0);
    expect(resolvedSwitch.targetWeaponLevel).toBe(20);
    expect(resolvedSwitch.targetWeaponBreak).toBe(0);

    const switchCost = computeGoalCost(switchGoal, endmin, weapons);
    expect(switchCost.weaponExp).toBe(8_890);

    // Keeping same weapon inherits Lv.90 B4 from weapons map
    const sameGoal = sanitizeGoal({ ...switchGoal, weaponId: "wpn_sword_0021" });
    const resolvedSame = resolveGoalWithRoster(sameGoal, endmin, weapons);
    expect(resolvedSame.curWeaponLevel).toBe(90);
    expect(resolvedSame.curWeaponBreak).toBe(4);
    expect(resolvedSame.targetWeaponLevel).toBe(90);
    expect(resolvedSame.targetWeaponBreak).toBe(4);

    // Base-skill node diff on Perlica: E4 with only slot 1 unlocked charges only slot 2 nodes
    const shipPerlica = getShipCatalogOperator(OPERATOR_ID.perlica)!;
    const slot1Lv2 = shipPerlica.skills.find((s) => s.slot === 1 && s.level === 2)!.skillId;
    const perlicaPartial = sanitizeProfileEntry({
      id: OPERATOR_ID.perlica,
      owned: true,
      elite: 4,
      level: 80,
      skills: [1, 1, 1, 1],
      latestSpaceshipSkillNodes: [slot1Lv2],
    });
    const baseGoal = sanitizeGoal({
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
    const partialCost = computeGoalCost(baseGoal, perlicaPartial);
    // Slot 2 lv1 (3000 gold, 12 low prisms) + Slot 2 lv2 (20000 gold, 20 high prisms)
    expect(partialCost.tcredsByPart.nodes).toBe(23_000);
    expect(partialCost.items.item_char_skill_level_1_6).toBe(12);
    expect(partialCost.items.item_char_skill_level_7_12).toBe(20);

    const upgradedNodes = resolveGraduatedSpaceshipSkillNodes(
      OPERATOR_ID.perlica,
      4,
      true,
      perlicaPartial,
    );
    expect(new Set(upgradedNodes)).toEqual(new Set(maxSkillNodesFor(shipPerlica, 4)));

    // When includeBaseSkills is false, unpaid nodes are NOT silently granted
    const preservedNodes = resolveGraduatedSpaceshipSkillNodes(
      OPERATOR_ID.perlica,
      4,
      false,
      perlicaPartial,
    );
    expect(preservedNodes).toEqual([slot1Lv2]);
  });

  it("P-P1-1: unifies per-goal EXP book rounding between summary and graduation deduction", () => {
    const roster = createDefaultProfileRoster("fresh");
    roster[OPERATOR_ID.laevatain] = sanitizeProfileEntry({
      id: OPERATOR_ID.laevatain,
      owned: true,
      elite: 0,
      level: 1,
      skills: [1, 1, 1, 1],
    });
    roster[OPERATOR_ID.perlica] = sanitizeProfileEntry({
      id: OPERATOR_ID.perlica,
      owned: true,
      elite: 0,
      level: 1,
      skills: [1, 1, 1, 1],
    });

    const mkLv2Goal = (opId: typeof OPERATOR_ID.laevatain | typeof OPERATOR_ID.perlica) =>
      sanitizeGoal({
        operatorId: opId,
        enabled: true,
        targetLevel: 2,
        targetElite: 0,
        targetSkills: [1, 1, 1, 1],
        includeTalents: false,
        includeAttributes: false,
        includeBaseSkills: false,
        includeWeapon: false,
        weaponId: "",
        targetWeaponLevel: 1,
        targetWeaponBreak: 0,
      });

    const state = sanitizePlannerState({
      ...defaultPlannerState(),
      goals: [mkLv2Goal(OPERATOR_ID.laevatain), mkLv2Goal(OPERATOR_ID.perlica)],
      includeBaseOutput: false,
    });

    // Each goal needs 20 EXP => 1 combat book each => 2 books gross, with 1 owned => 1 book net deficit
    const summary = computePlannerSummary(
      state,
      roster,
      { item_expcard_stage1_high: 1 },
      makeBaseOutput(),
    );
    const combatRow = summary.materials.currencyExp.find(
      (r) => r.item.id === "item_expcard_stage1_high",
    );
    expect(combatRow?.gross).toBe(2);
    expect(combatRow?.net).toBe(1);
    expect(summary.netCombatExp).toBe(10_000);
  });

  it("P-P1-1: distinguishes unsolved, verified zero output, per-category rates, and insufficient grow chamber level", () => {
    const roster = createDefaultProfileRoster("maxed");
    roster[OPERATOR_ID.endministrator] = sanitizeProfileEntry({
      id: OPERATOR_ID.endministrator,
      owned: true,
      elite: 4,
      level: 80,
      skills: [9, 9, 9, 9],
    });
    // Basic 9 -> 10 requires 3x gold crystal plant (1 batch = 125 base hours, cabinLevel = 3)
    const goal = sanitizeGoal({
      operatorId: OPERATOR_ID.endministrator,
      enabled: true,
      targetLevel: 80,
      targetElite: 4,
      targetSkills: [10, 9, 9, 9],
      includeTalents: false,
      includeAttributes: false,
      includeBaseSkills: false,
      includeWeapon: false,
      weaponId: "",
      targetWeaponLevel: 80,
      targetWeaponBreak: 4,
    });
    const state = sanitizePlannerState({
      ...defaultPlannerState(),
      goals: [goal],
      includeBaseOutput: true,
    });

    // 1) Verified 0 actual output with 9 crystal plots must NOT fall back to 24h/plot
    const zeroOut = computePlannerSummary(
      state,
      roster,
      {},
      makeBaseOutput({
        currentGrow: { crystal: 9, fungus: 0, mineral: 0 },
        growLevel: 3,
        growDailyEqHoursByKind: { crystal: 0, fungus: 0, mineral: 0 },
      }),
    );
    expect(zeroOut.growStatusByKind.crystal).toBe("zero_output");
    expect(zeroOut.growDaysByKind.crystal).toBe(Number.POSITIVE_INFINITY);
    expect(zeroOut.growZeroOutputKinds).toEqual(["晶植"]);

    // 2) Mixed per-category rates: crystal 219.25 eq_hours => 125 / 219.25 = 0.570 days (not averaged)
    const perKind = computePlannerSummary(
      state,
      roster,
      {},
      makeBaseOutput({
        currentGrow: { crystal: 3, fungus: 3, mineral: 3 },
        growLevel: 3,
        growDailyEqHoursByKind: { crystal: 219.25, fungus: 225.06, mineral: 238.92 },
      }),
    );
    expect(perKind.growStatusByKind.crystal).toBe("ready");
    expect(perKind.growDaysByKind.crystal).toBeCloseTo(125 / 219.25, 4);

    // 3) Unsolved Dijiang (null) is distinct from verified 0 output
    const unsolved = computePlannerSummary(
      state,
      roster,
      {},
      makeBaseOutput({
        currentGrow: { crystal: 3, fungus: 3, mineral: 3 },
        growLevel: 3,
        growDailyEqHoursByKind: null,
      }),
    );
    expect(unsolved.growStatusByKind.crystal).toBe("unsolved");
    expect(unsolved.growDaysByKind.crystal).toBeNull();
    expect(unsolved.growTotalDays).toBeNull();
    expect(unsolved.growHasUnsolved).toBe(true);

    // 4) Insufficient growth chamber level (< 3 for gold crystal plant)
    const lowLv = computePlannerSummary(
      state,
      roster,
      {},
      makeBaseOutput({
        currentGrow: { crystal: 3, fungus: 0, mineral: 0 },
        growLevel: 1,
        maxGrowPlots: 3,
        growDailyEqHoursByKind: { crystal: 120, fungus: 0, mineral: 0 },
      }),
    );
    expect(lowLv.growStatusByKind.crystal).toBe("insufficient_level");
    expect(lowLv.growInsufficientLevelKinds).toEqual([
      { kind: "crystal", label: "晶植", requiredLevel: 3 },
    ]);
    expect(lowLv.growTotalDays).toBe(Number.POSITIVE_INFINITY);
  });
});
