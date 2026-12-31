import {
  OPERATOR_META,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import type {
  CombatSolveResponse,
  Elem,
  OperatorPanelReport,
  ScenarioMode,
  TierKey,
  TierSolutionReport,
} from "./api.gen";
import type { CombatPlannerState, SlotUserInput } from "./types";

const MIN_DPS_GAIN_PCT = 0.015;
const MIN_DPS_GAIN_ABS = 500;

export interface Slot0ProviderInfo {
  operatorId: OperatorId;
  cdReduceSec: number;
}

export interface Slot0CandidateEvaluation {
  slotIndex: number;
  operatorId: OperatorId;
  signature: string;
  response: CombatSolveResponse;
}

export interface Slot0Recommendation {
  providerOperatorId: OperatorId;
  cdReduceSec: number;
  currentSlot0OperatorId: OperatorId;
  recommendedSlotIndex: number;
  recommendedOperatorId: OperatorId;
  currentDps: number;
  recommendedDps: number;
  dpsGain: number;
  dpsGainPct: number;
  fixesInfeasible: boolean;
  reasonTags: string[];
}

export function findSlot0Provider(
  panels: readonly (OperatorPanelReport | null | undefined)[],
  squad: readonly { operatorId: OperatorId }[],
): Slot0ProviderInfo | null {
  let best: Slot0ProviderInfo | null = null;
  for (let i = 0; i < squad.length; i += 1) {
    const opId = squad[i]?.operatorId;
    if (!opId) continue;
    const panel = panels.find((p) => p?.operatorId === opId) ?? panels[i];
    const cd = panel?.slot0CdReduceSec ?? 0;
    if (cd > 0 && (!best || cd > best.cdReduceSec)) {
      best = { operatorId: opId, cdReduceSec: cd };
    }
  }
  return best;
}

export function buildSwappedSlot0State(
  state: CombatPlannerState,
  targetSlotIndex: number,
): CombatPlannerState {
  if (targetSlotIndex <= 0 || targetSlotIndex >= state.squad.length) return state;
  const nextSquad = [...state.squad] as [
    SlotUserInput,
    SlotUserInput,
    SlotUserInput,
    SlotUserInput,
  ];
  const tmp = nextSquad[0];
  nextSquad[0] = nextSquad[targetSlotIndex];
  nextSquad[targetSlotIndex] = tmp;
  return {
    ...state,
    squad: nextSquad,
    customProgram: null,
  };
}

function pickTierReport(
  response: CombatSolveResponse,
  tier: TierKey,
): TierSolutionReport | null {
  if (!response.ok || response.tiers.length === 0) return null;
  return (
    response.tiers.find((t) => t.tier === tier) ??
    response.tiers.find((t) => t.tier === "standard") ??
    response.tiers[0] ??
    null
  );
}

function findProviderBattleElemHint(
  report: TierSolutionReport,
  providerOperatorId: OperatorId,
): Elem | null {
  for (const cue of report.cues) {
    if (
      cue.action === "battle" &&
      !cue.blockedReason &&
      resolveOperatorId(cue.operatorId) === providerOperatorId &&
      cue.elemHint
    ) {
      return cue.elemHint;
    }
  }
  return null;
}

function countComboCastsForOperator(
  report: TierSolutionReport,
  operatorId: OperatorId,
): number {
  const row = report.byOperator.find(
    (r) => resolveOperatorId(r.operatorId) === operatorId,
  );
  return row?.comboCasts ?? 0;
}

function countChargeDeficits(report: TierSolutionReport): number {
  return report.chargeBySlot.filter(
    (c) => c.status === "deficit" || c.status === "unreachable",
  ).length;
}

function formatElemInflictLabel(elem: Elem): string | null {
  switch (elem) {
    case "Fire":
      return "改挂灼热附着";
    case "Cryst":
      return "改挂寒冷附着";
    case "Pulse":
      return "改挂电磁附着";
    case "Natural":
      return "改挂自然附着";
    default:
      return null;
  }
}

function primaryMetricForScenario(
  report: TierSolutionReport,
  scenario: ScenarioMode,
): number {
  return scenario === "sustained" ? report.elapsedDps : report.totalDamage;
}

export function evaluateSlot0Recommendation(params: {
  provider: Slot0ProviderInfo;
  activeTier: TierKey;
  scenario?: ScenarioMode;
  currentSlot0OperatorId: OperatorId;
  evaluations: readonly Slot0CandidateEvaluation[];
}): Slot0Recommendation | null {
  const {
    provider,
    activeTier,
    scenario = "sustained",
    currentSlot0OperatorId,
    evaluations,
  } = params;
  const curEval = evaluations.find((e) => e.slotIndex === 0);
  if (!curEval) return null;
  const curTier = pickTierReport(curEval.response, activeTier);
  if (!curTier) return null;

  let bestEval: Slot0CandidateEvaluation | null = null;
  let bestTier: TierSolutionReport | null = null;

  for (const cand of evaluations) {
    if (cand.slotIndex === 0 || cand.operatorId === currentSlot0OperatorId) continue;
    const candTier = pickTierReport(cand.response, activeTier);
    if (!candTier) continue;
    if (!candTier.feasible) continue;

    if (!bestTier) {
      bestEval = cand;
      bestTier = candTier;
      continue;
    }
    if (
      primaryMetricForScenario(candTier, scenario) >
      primaryMetricForScenario(bestTier, scenario)
    ) {
      bestEval = cand;
      bestTier = candTier;
    }
  }

  if (!bestEval || !bestTier) return null;

  const fixesInfeasible = bestTier.feasible && !curTier.feasible;
  const curMetric = primaryMetricForScenario(curTier, scenario);
  const bestMetric = primaryMetricForScenario(bestTier, scenario);
  const metricGain = bestMetric - curMetric;
  const currentDps = curTier.elapsedDps;
  const recommendedDps = bestTier.elapsedDps;
  const dpsGain = recommendedDps - currentDps;
  const dpsGainPct = curMetric > 0 ? metricGain / curMetric : fixesInfeasible ? 1 : 0;

  if (
    !fixesInfeasible &&
    (dpsGainPct < MIN_DPS_GAIN_PCT || (scenario === "sustained" && dpsGain < MIN_DPS_GAIN_ABS))
  ) {
    return null;
  }

  const reasonTags: string[] = [];
  if (fixesInfeasible) {
    reasonTags.push("当前循环可闭环");
  }
  const curElem = findProviderBattleElemHint(curTier, provider.operatorId);
  const bestElem = findProviderBattleElemHint(bestTier, provider.operatorId);
  if (curElem && bestElem && curElem !== bestElem) {
    const label = formatElemInflictLabel(bestElem);
    if (label) reasonTags.push(label);
  }
  const curCombos = countComboCastsForOperator(curTier, bestEval.operatorId);
  const bestCombos = countComboCastsForOperator(bestTier, bestEval.operatorId);
  if (bestCombos > curCombos) {
    reasonTags.push(`${OPERATOR_META[bestEval.operatorId].name}连携 +${bestCombos - curCombos}次`);
  }
  const curDeficits = countChargeDeficits(curTier);
  const bestDeficits = countChargeDeficits(bestTier);
  if (bestDeficits < curDeficits) {
    reasonTags.push("缓解充能缺口");
  }

  return {
    providerOperatorId: provider.operatorId,
    cdReduceSec: provider.cdReduceSec,
    currentSlot0OperatorId,
    recommendedSlotIndex: bestEval.slotIndex,
    recommendedOperatorId: bestEval.operatorId,
    currentDps,
    recommendedDps,
    dpsGain,
    dpsGainPct,
    fixesInfeasible,
    reasonTags,
  };
}
