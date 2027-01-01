import { expect } from "vitest";
import type {
  CombatReplayRequest,
  CombatReplayResponse,
  CombatTablesRequest,
  CombatTablesResponse,
  CueInstructionReport,
  SolveQuery,
  SolveResponse,
  TierSolutionReport,
} from "#lib/domains/combat/api.gen";
import { getCombatPresetById } from "#lib/domains/combat/presets";
import { createDefaultCombatState } from "#lib/domains/combat/state";
import type { CombatPlannerState, ResolvedSlotLoadout } from "#lib/domains/combat/types";
import {
  compute_combat_tables_json,
  replay_combat_json,
  SolveSession,
} from "#lib/wasm/combat/endfield_combat_solver.js";
import { combatWasm } from "#lib/domains/combat/wasm";

function assertTestWasmReady(): void {
  if (!combatWasm.isReady()) {
    throw new Error("Combat WASM 尚未初始化");
  }
}

export function solveQuerySync(query: SolveQuery): SolveResponse {
  assertTestWasmReady();
  const session = new SolveSession(JSON.stringify(query));
  try {
    while (!session.is_done()) {
      session.advance(10_000);
    }
    return JSON.parse(session.result()) as SolveResponse;
  } finally {
    session.free();
  }
}

export function replayCombatSync(req: CombatReplayRequest): CombatReplayResponse {
  assertTestWasmReady();
  return JSON.parse(replay_combat_json(JSON.stringify(req))) as CombatReplayResponse;
}

export function computeCombatTablesSync(
  req: CombatTablesRequest,
): CombatTablesResponse {
  assertTestWasmReady();
  return JSON.parse(
    compute_combat_tables_json(JSON.stringify(req)),
  ) as CombatTablesResponse;
}

export function stateForPreset(presetId: string): CombatPlannerState {
  const preset = getCombatPresetById(presetId);
  expect(preset, `preset ${presetId} not found`).toBeTruthy();
  const base = createDefaultCombatState();
  return {
    ...base,
    presetId: preset!.id,
    pinnedMainControl: null,
    squad: preset!.buildSquad(),
    customProgram: null,
  };
}

export function makeCueReport(
  overrides: Partial<CueInstructionReport> &
    Pick<CueInstructionReport, "programIndex" | "slot" | "operatorId" | "action">,
): CueInstructionReport {
  return {
    pressNumber: overrides.programIndex + 1,
    formId: "",
    actionKey: overrides.action,
    iconKind: overrides.action,
    cueHintKey: overrides.action === "combo" ? "on_prompt" : overrides.action === "ultimate" ? "burst_window" : "spend_1_sp",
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
    spDelta: 0,
    ultPctAfter: [50, 50, 50, 50],
    directDamage: 20_000,
    reactionDamage: 0,
    followUpDamage: 0,
    totalDamage: 20_000,
    cumulativeDamage: 20_000,
    slackMs: 400,
    enemyBadges: [],
    playerOps: [],
    hudBadges: [],
    defenseEvents: [],
    coveredBuffs: [],
    grantsLink: false,
    consumedLinkStacks: 0,
    controllerSlotAtPress: 0,
    controllerSlotAfter: 0,
    ...overrides,
  };
}

export function makeSyntheticSolution(
  squad: readonly ResolvedSlotLoadout[],
  overrides: Partial<TierSolutionReport> = {},
): TierSolutionReport {
  return {
    tier: "standard",
    feasible: true,
    cycleKind: "multi_charge_burst",
    mainControlSlot: 0,
    mainControlOperatorId: squad[0].operatorId,
    comboPrioritySlots: squad.map((_, slot) => slot),
    comboPriorityConstrained: false,
    slotCapabilities: squad.map((s, slot) => ({
      slot,
      operatorId: s.operatorId,
      comboTriggerKey: "arts_inflict_applied",
      isReactiveCombo: false,
      isFinalStrikeCombo: false,
    })),
    squadLoadout: [],
    panels: [],
    chargeBySlot: squad.map((s, slot) => ({
      slot,
      operatorId: s.operatorId,
      status: "surplus",
      actualEff: 1.25,
      requiredEff: 1.1,
      marginPctPoints: 15,
      ultCost: 80,
      ultCasts: 1,
      limitingCast: { kind: "nth_cast", cast_number: 1 },
      baseFromBattle: 20,
      baseFromCombo: 25,
      baseFromSpConvert: 30,
      flatEnergy: 0,
      tacticalItemEnergy: 0,
      tacticalItemUses: 0,
      acceptsSpConvert: true,
    })),
    tacticalItemEvents: [],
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
    expectedExtraSp: 0,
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
        repeatCount: 2,
        hasTailVariation: false,
        startElapsedMs: 0,
        endElapsedMs: 12_000,
        startCombatMs: 0,
        endCombatMs: 12_000,
        totalDamage: 240_000,
        templateProgramIndices: [0, 1],
        roundProgramIndices: [[0, 1], [2, 3]],
        rounds: [
          { roundIndex: 0, startElapsedMs: 0, endElapsedMs: 6000, totalDamage: 120_000, programIndices: [0, 1] },
          { roundIndex: 1, startElapsedMs: 6000, endElapsedMs: 12_000, totalDamage: 120_000, programIndices: [2, 3] },
        ],
      },
      {
        key: "burst_payoff",
        kind: "burst_payoff",
        repeatCount: 1,
        hasTailVariation: false,
        startElapsedMs: 12_000,
        endElapsedMs: 20_000,
        startCombatMs: 12_000,
        endCombatMs: 18_000,
        totalDamage: 360_000,
        templateProgramIndices: [4],
        roundProgramIndices: [[4]],
        rounds: [
          { roundIndex: 0, startElapsedMs: 12_000, endElapsedMs: 20_000, totalDamage: 360_000, programIndices: [4] },
        ],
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
      comboPromptSpans: [],
      controllerSpans: [],
      stanceSpans: [],
    },
    byOperator: squad.map((s, slot) => ({
      slot,
      operatorId: s.operatorId,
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
