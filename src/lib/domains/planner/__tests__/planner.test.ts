import { describe, expect, it } from "vitest";
import { OPERATOR_ID } from "#lib/domains/operators/operators.gen";
import { computeGoalCost, selectOperatorsByItem } from "#lib/domains/planner/cost";
import {
  applyGoalPreset,
  createGoalForOperator,
  defaultPlannerState,
  sanitizeGoal,
  sanitizePlannerState,
} from "#lib/domains/planner/goal";
import { computePlannerSummary } from "#lib/domains/planner/summary";
import { createDefaultProfileRoster, sanitizeProfileEntry } from "#lib/domains/roster/profile";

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
      weaponBreak: 0,
      weaponLevel: 1,
    });
    const mid = sanitizeProfileEntry({
      id: OPERATOR_ID.laevatain,
      owned: true,
      elite: 3,
      level: 60,
      skills: [6, 9, 6, 9],
      weaponBreak: 3,
      weaponLevel: 60,
    });
    const maxed = sanitizeProfileEntry({
      id: OPERATOR_ID.laevatain,
      owned: true,
      elite: 4,
      level: 90,
      skills: [12, 12, 12, 12],
      weaponBreak: 4,
      weaponLevel: 90,
    });

    const goal = applyGoalPreset(
      createGoalForOperator(OPERATOR_ID.laevatain, "grad_90", fresh),
      "grad_90",
      fresh,
    );
    const cFresh = computeGoalCost(goal, fresh);
    const cMid = computeGoalCost(goal, mid);
    const cMaxed = computeGoalCost(goal, maxed);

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

    const baseOutput = {
      baseOpExpDaily: 200_000,
      baseWpExpDaily: 200_000,
      currentMfg: ["op_exp", "wp_exp"] as ["op_exp", "wp_exp"],
      currentGrow: { crystal: 3, fungus: 3, mineral: 3 },
      maxGrowPlots: 9,
      growDailyEqHoursTotal: 216,
    };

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
});
