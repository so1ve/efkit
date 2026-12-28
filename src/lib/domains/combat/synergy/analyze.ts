import type { TierSolutionReport } from "../api.gen";
import type { Slot0Recommendation } from "../slot0-advice";
import type { OperatorCombatLoadout } from "../types";
import { buildSynergyDiagnostics, buildSynergySummary } from "./diagnostics";
import { extractSquadSynergyFacts } from "./extract";
import { scoreSquadSynergy, SYNERGY_SCORE_MODEL } from "./score";
import type { SquadSynergyReport, SynergyScoreModel } from "./types";

/**
 * Computes real-engine-grounded squad synergy facts, normalized 4-dimension scores,
 * continuous structural integrity discounts, and actionable bottleneck diagnostics.
 */
export function analyzeSquadSynergy(
  squad: readonly OperatorCombatLoadout[],
  solution: TierSolutionReport,
  model: SynergyScoreModel = SYNERGY_SCORE_MODEL,
  slot0Recommendation: Slot0Recommendation | null = null,
): SquadSynergyReport {
  const facts = extractSquadSynergyFacts(squad, solution);
  const scored = scoreSquadSynergy(facts, model);
  const diagnostics = buildSynergyDiagnostics(facts, slot0Recommendation);
  const summary = buildSynergySummary(facts, scored);

  return {
    baseScore: scored.baseScore,
    penalties: scored.penalties,
    compatibilityScore: scored.compatibilityScore,
    verdictLabel: scored.verdictLabel,
    verdictTone: scored.verdictTone,
    summary,
    penaltyNote: scored.penaltyNote,
    dimensionScores: scored.dimensionScores,
    edges: facts.edges,
    unmetTriggers: facts.unmetTriggers,
    buffCoverage: facts.buffCoverage,
    diagnostics,
    operatorLoops: facts.operatorLoops,
  };
}
