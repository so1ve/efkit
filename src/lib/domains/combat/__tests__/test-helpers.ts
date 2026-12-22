import { expect } from "vitest";
import type {
  CueInstructionReport,
  HudEnemySnap,
  HudKeyframe,
  TierSolutionReport,
} from "#lib/domains/combat/api.gen";
import { getCombatPresetById } from "#lib/domains/combat/presets";
import { createDefaultCombatState } from "#lib/domains/combat/state";
import type { CombatPlannerState, OperatorCombatLoadout } from "#lib/domains/combat/types";
import { OPERATOR_META } from "#lib/domains/operators/operators.gen";

export function stateForPreset(presetId: string): CombatPlannerState {
  const preset = getCombatPresetById(presetId);
  expect(preset, `preset ${presetId} not found`).toBeTruthy();
  const base = createDefaultCombatState();
  return {
    ...base,
    presetId: preset!.id,
    pinnedMainControl: preset!.pinnedMainControl,
    squad: preset!.buildSquad(),
    customProgram: null,
  };
}

export function makeEmptyEnemySnap(overrides: Partial<HudEnemySnap> = {}): HudEnemySnap {
  return {
    inflictElem: null,
    inflictStacks: 0,
    armorBreakStacks: 0,
    poiseRatio: 0,
    staggerRemainSec: 0,
    burningRemainSec: 0,
    conductRemainSec: 0,
    conductLevel: 0,
    conductIsOmni: false,
    frozenRemainSec: 0,
    corruptRemainSec: 0,
    corruptShred: 0,
    fractureRemainSec: 0,
    fractureVuln: 0,
    damagePoolAmount: 0,
    damagePoolRemainSec: 0,
    attachments: [],
    fields: [],
    ...overrides,
  };
}

export function makeCueReport(
  overrides: Partial<CueInstructionReport> &
    Pick<CueInstructionReport, "programIndex" | "slot" | "operatorId" | "operatorName" | "action">,
): CueInstructionReport {
  return {
    pressNumber: overrides.programIndex + 1,
    formId: "",
    actionLabel: overrides.action === "battle" ? "战技" : overrides.action === "combo" ? "连携" : "终结",
    shortLabel: overrides.action === "battle" ? "战技" : overrides.action === "combo" ? "连携" : "终结",
    iconKind: overrides.action,
    cueBadge: "就绪",
    visualTag: overrides.action,
    section: "charge_loop",
    loopRound: 0,
    isOffField: overrides.slot !== 0,
    isTailAdjustment: false,
    pressElapsedMs: 1000,
    releaseElapsedMs: 1800,
    pressCombatMs: 1000,
    releaseCombatMs: 1800,
    cinematicMs: 0,
    spBefore: 200,
    spAfter: 100,
    spCost: 100,
    spDeltaNote: "-100",
    ultPctAfter: [50, 50, 50, 50],
    directDamage: 20_000,
    reactionDamage: 0,
    followUpDamage: 0,
    totalDamage: 20_000,
    cumulativeDamage: 20_000,
    slackMs: 400,
    enemyBadges: [],
    coveredBuffs: [],
    ...overrides,
  };
}

export function makeHudKeyframe(
  elapsedMs: number,
  overrides: Partial<HudKeyframe> = {},
): HudKeyframe {
  return {
    elapsedMs,
    combatMs: elapsedMs,
    controllerSlot: 0,
    sp: 200,
    ultEnergy: [40, 40, 40, 40],
    ultMax: [80, 80, 80, 80],
    comboCdRemainSec: [0, 0, 0, 0],
    prompts: [],
    medallions: [],
    ultWindows: [],
    skillStates: [],
    enemy: makeEmptyEnemySnap(),
    ...overrides,
  };
}

export function makeSyntheticSolution(
  squad: readonly OperatorCombatLoadout[],
  overrides: Partial<TierSolutionReport> = {},
): TierSolutionReport {
  return {
    tier: "standard",
    tierLabel: "进阶标准",
    feasible: true,
    cycleBadge: "24.0s 循环",
    timingNote: "合成测试轴",
    mainControlSlot: 0,
    mainControlOperatorId: squad[0].operatorId,
    mainControlOperator: OPERATOR_META[squad[0].operatorId].name,
    resolvedRoles: squad.map((s, slot) => ({
      slot,
      operatorId: s.operatorId,
      operatorName: OPERATOR_META[s.operatorId].name,
      intent: "auto",
      resolved: slot === 0 ? "primary_core" : slot === 1 ? "sub_core" : "pure_support",
      badge: slot === 0 ? "主C" : slot === 1 ? "副C" : "辅助",
    })),
    squadLoadout: [],
    panels: [],
    chargeBySlot: squad.map((s, slot) => ({
      slot,
      operatorId: s.operatorId,
      operatorName: OPERATOR_META[s.operatorId].name,
      status: "surplus",
      label: "充能充裕",
      actualEff: 1.25,
      requiredEff: 1.1,
      marginPctPoints: 15,
      ultCost: 80,
      ultCasts: 1,
      limitingCastLabel: "第1次终结",
      baseFromBattle: 20,
      baseFromCombo: 25,
      baseFromSpConvert: 30,
      flatEnergy: 0,
      acceptsSpConvert: true,
    })),
    elapsedMs: 20_000,
    combatMs: 18_000,
    totalDamage: 600_000,
    burstDamage: 360_000,
    elapsedDps: 30_000,
    combatDps: 33_333,
    burstElapsedDps: 60_000,
    enemyHp: 1_500_000,
    hpCutPct: 40,
    spConsumedTotal: 600,
    spRecoveredTotal: 340,
    spOverflowTotal: 0,
    buttonPressCount: 10,
    chargeRepeatCount: 2,
    hasTailVariation: false,
    tightestSlackMs: 500,
    program: [],
    sections: [
      {
        key: "charge_loop",
        kind: "charge_loop",
        title: "充能循环 ×2",
        repeatCount: 2,
        hasTailVariation: false,
        startElapsedMs: 0,
        endElapsedMs: 12_000,
        startCombatMs: 0,
        endCombatMs: 12_000,
        totalDamage: 240_000,
        templateProgramIndices: [0, 1],
        roundProgramIndices: [[0, 1], [2, 3]],
      },
      {
        key: "burst_payoff",
        kind: "burst_payoff",
        title: "爆发收尾",
        repeatCount: 1,
        hasTailVariation: false,
        startElapsedMs: 12_000,
        endElapsedMs: 20_000,
        startCombatMs: 12_000,
        endCombatMs: 18_000,
        totalDamage: 360_000,
        templateProgramIndices: [4],
        roundProgramIndices: [[4]],
      },
    ],
    cues: [],
    multiLane: {
      totalElapsedMs: 20_000,
      totalCombatMs: 18_000,
      controllerChains: [],
      actorSpans: [],
      cinematicSpans: [],
      hits: [],
      buffSpans: [],
      hudKeyframes: [],
    },
    byOperator: squad.map((s, slot) => ({
      slot,
      operatorId: s.operatorId,
      operatorName: OPERATOR_META[s.operatorId].name,
      element: "Cryst",
      directDamage: slot === 0 ? 300_000 : 100_000,
      reactionDamage: slot === 1 ? 60_000 : 0,
      trueDamage: 0,
      totalDamage: slot === 0 ? 300_000 : slot === 1 ? 160_000 : 70_000,
      sharePct: slot === 0 ? 50 : slot === 1 ? 26.7 : 11.65,
      attackChains: slot === 0 ? 6 : 0,
      battleCasts: 2,
      comboCasts: 2,
      ultCasts: 1,
    })),
    resistanceCurve: [],
    masteryBySlot: [],
    issues: [],
    ...overrides,
  };
}
