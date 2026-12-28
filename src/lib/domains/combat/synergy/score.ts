import { formatSpBars } from "#lib/i18n/combat-core";
import { clamp } from "#lib/utils/math";
import type {
  SquadSynergyFacts,
  SynergyDimensionScore,
  SynergyPenaltyItem,
  SynergyScoreModel,
  SynergyScoreResult,
} from "./types";

/**
 * Declarative game-semantic scoring weights, saturation targets, and continuous
 * multiplicative structural integrity factors for squad synergy evaluation.
 */
export const SYNERGY_SCORE_MODEL: SynergyScoreModel = {
  weights: {
    combo: 30,
    coherence: 25,
    sp: 20,
    charge: 25,
  },
  combo: {
    participationMax: 10,
    participationPower: 3,
    coverageMax: 10,
    coveragePower: 2,
    crossPairMax: 5,
    crossPairTarget: 4,
    crossCastMax: 5,
    crossCastTarget: 10,
  },
  coherence: {
    buffUptimeMax: 12,
    buffUptimeTarget: 6,
    contribMax: 8,
    contribPower: 2.2,
    mechanicMax: 5,
    reactionShareTarget: 0.14,
    directTeamCrossPairThreshold: 3,
    directTeamCohesionFloor: 0.6,
    multiElemConflictPenalty: 3,
  },
  sp: {
    refundMax: 10,
    refundRatioTarget: 0.32,
    cadenceMax: 10,
    cadenceFloor: 1.5,
    cadenceTarget: 5.2,
    overflowMaxPenalty: 6,
    overflowSaturation: 330,
  },
  charge: {
    ultPartMax: 13,
    ultPartPower: 1.8,
    alignmentMax: 12,
    deficitStep: 0.35,
    tightStep: 0.1,
  },
  integrity: {
    unmetTriggerFactor: 0.86,
    chargeDeficitFactor: 0.9,
    blockingErrorFactor: 0.85,
  },
};

function normalize(value: number, target: number): number {
  if (target <= 0) return 0;
  return clamp(value / target, 0, 1);
}

/**
 * Evaluates extracted squad synergy facts using normalized 30/25/20/25 dimension
 * scoring followed by a single continuous multiplicative structural integrity factor.
 */
export function scoreSquadSynergy(
  facts: SquadSynergyFacts,
  model: SynergyScoreModel = SYNERGY_SCORE_MODEL,
): SynergyScoreResult {
  const denomSlots = Math.max(1, facts.totalSlots);
  const idleSlotCount = Math.max(0, facts.totalSlots - facts.activeNonIdleSlots);
  const activeRatio = clamp(facts.activeNonIdleSlots / denomSlots, 0, 1);
  const comboCoverageRatio =
    facts.eligibleComboSlots > 0
      ? clamp(facts.triggeredEligibleSlots / facts.eligibleComboSlots, 0, 1)
      : 1;

  // Dimension 1: Participation & Mutual Combo Chaining (max 30)
  const partPts =
    Math.pow(activeRatio, model.combo.participationPower) *
    model.combo.participationMax;
  const comboCovPts =
    Math.pow(comboCoverageRatio, model.combo.coveragePower) *
    model.combo.coverageMax;
  const crossPairPts =
    normalize(facts.distinctCrossPairs, model.combo.crossPairTarget) *
    model.combo.crossPairMax;
  const crossCastPts =
    normalize(facts.crossTeamComboCasts, model.combo.crossCastTarget) *
    model.combo.crossCastMax;
  const dimCombo = clamp(
    Math.round(partPts + comboCovPts + crossPairPts + crossCastPts),
    0,
    model.weights.combo,
  );

  // Dimension 2: Team Synergy Buffs & Roster Coherence (max 25)
  const buffPts =
    normalize(facts.uptimeWeightedBuffs, model.coherence.buffUptimeTarget) *
    model.coherence.buffUptimeMax;
  const contribRatio = clamp(facts.contributingSlotCount / denomSlots, 0, 1);
  const contribPts =
    Math.pow(contribRatio, model.coherence.contribPower) *
    model.coherence.contribMax;
  const reactionNorm = normalize(
    facts.reactionAndTrueShare,
    model.coherence.reactionShareTarget,
  );
  const mechNorm = Math.max(
    reactionNorm,
    facts.distinctCrossPairs >= model.coherence.directTeamCrossPairThreshold
      ? model.coherence.directTeamCohesionFloor
      : facts.reactionAndTrueShare > 0
        ? 0.4
        : 0.2,
  );
  const mechPts = mechNorm * model.coherence.mechanicMax;
  const multiElemPenalty =
    facts.battleInflictElemCount >= 3 &&
    (facts.activeUnmetCount > 0 || idleSlotCount > 0)
      ? model.coherence.multiElemConflictPenalty
      : 0;
  const dimCoherence = clamp(
    Math.round(buffPts + contribPts + mechPts - multiElemPenalty),
    0,
    model.weights.coherence,
  );

  // Dimension 3: SP Economy & Rotation Cadence (max 20)
  const refundRatio =
    facts.spConsumed > 0 ? facts.activeSpRecovery / facts.spConsumed : 0;
  const refundPts =
    normalize(refundRatio, model.sp.refundRatioTarget) * model.sp.refundMax;
  const cadenceSpan = Math.max(
    0.1,
    model.sp.cadenceTarget - model.sp.cadenceFloor,
  );
  const cadenceNorm = clamp(
    (facts.castsPer10s - model.sp.cadenceFloor) / cadenceSpan,
    0,
    1,
  );
  const cadencePts = cadenceNorm * model.sp.cadenceMax;
  const overflowPenalty =
    normalize(facts.spOverflow, model.sp.overflowSaturation) *
    model.sp.overflowMaxPenalty;
  const dimSp = clamp(
    Math.round(refundPts + cadencePts - overflowPenalty),
    0,
    model.weights.sp,
  );

  // Dimension 4: Ultimate Participation & Charge Alignment (max 25)
  const ultPartRatio = clamp(facts.slotsWithUlt / denomSlots, 0, 1);
  const ultPartPts =
    Math.pow(ultPartRatio, model.charge.ultPartPower) *
    model.charge.ultPartMax;
  const alignNorm =
    facts.slotsWithUlt === 0
      ? 0
      : clamp(
          1 -
            facts.chargeDeficits * model.charge.deficitStep -
            facts.chargeTights * model.charge.tightStep,
          0,
          1,
        );
  const alignPts = alignNorm * model.charge.alignmentMax;
  const dimCharge = clamp(
    Math.round(ultPartPts + alignPts),
    0,
    model.weights.charge,
  );

  const baseScore = clamp(dimCombo + dimCoherence + dimSp + dimCharge, 0, 100);

  // Single continuous multiplicative structural integrity factor
  const penalties: SynergyPenaltyItem[] = [];
  let integrityFactor = 1;

  if (idleSlotCount > 0) {
    integrityFactor *= activeRatio;
    penalties.push({
      label: "挂机占格",
      factor: activeRatio,
      detail: `含 ${idleSlotCount} 名全程挂机干员 (${facts.activeNonIdleSlots}/${denomSlots} = x${activeRatio.toFixed(2)})`,
    });
  }

  if (facts.activeUnmetCount > 0) {
    const factor = Math.pow(
      model.integrity.unmetTriggerFactor,
      facts.activeUnmetCount,
    );
    integrityFactor *= factor;
    penalties.push({
      label: "连携断链",
      factor,
      detail: `${facts.activeUnmetCount} 名干员连携未触发 (x${factor.toFixed(2)})`,
    });
  }

  if (facts.chargeDeficits > 0) {
    const factor = Math.pow(
      model.integrity.chargeDeficitFactor,
      facts.chargeDeficits,
    );
    integrityFactor *= factor;
    penalties.push({
      label: "充能缺口",
      factor,
      detail: `${facts.chargeDeficits} 名干员终结技充能不足 (x${factor.toFixed(2)})`,
    });
  }

  if (facts.errorIssueCount > 0) {
    const factor = Math.pow(
      model.integrity.blockingErrorFactor,
      facts.errorIssueCount,
    );
    integrityFactor *= factor;
    penalties.push({
      label: "阻塞错误",
      factor,
      detail: `${facts.errorIssueCount} 项阻塞排轴错误 (x${factor.toFixed(2)})`,
    });
  }

  const compatibilityScore = clamp(
    Math.round(baseScore * integrityFactor),
    0,
    100,
  );

  const verdictLabel =
    compatibilityScore >= 85
      ? "配队极佳"
      : compatibilityScore >= 72
        ? "配合顺畅"
        : compatibilityScore >= 55
          ? "略有短板"
          : "配合断层";

  const verdictTone: SynergyScoreResult["verdictTone"] =
    compatibilityScore >= 85
      ? "ok"
      : compatibilityScore >= 72
        ? "accent"
        : compatibilityScore >= 55
          ? "warn"
          : "danger";

  const penaltyNote =
    penalties.length > 0
      ? `基础分 ${baseScore} → 结构折扣 x${integrityFactor.toFixed(2)} → 最终 ${compatibilityScore} 分：${penalties.map((p) => p.detail).join("；")}`
      : undefined;

  const dimensionScores: SynergyDimensionScore[] = [
    {
      key: "combo",
      label: "连携与参与",
      score: dimCombo,
      max: model.weights.combo,
      note:
        idleSlotCount > 0
          ? `${facts.activeNonIdleSlots}/${denomSlots} 人参战 / ${idleSlotCount} 人挂机`
          : `${facts.triggeredEligibleSlots}/${Math.max(1, facts.eligibleComboSlots)} 人连携 / 共 ${facts.totalComboCasts} 次`,
    },
    {
      key: "coherence",
      label: "团队增益",
      score: dimCoherence,
      max: model.weights.coherence,
      note: `${facts.buffCoverage.length} 项团队增益/脆弱`,
    },
    {
      key: "sp",
      label: "技力回转",
      score: dimSp,
      max: model.weights.sp,
      note:
        facts.activeSpRecovery >= 10
          ? `主动回技 ${formatSpBars(facts.activeSpRecovery)}`
          : `耗技 ${formatSpBars(facts.spConsumed)}`,
    },
    {
      key: "charge",
      label: "充能与大招",
      score: dimCharge,
      max: model.weights.charge,
      note:
        facts.chargeDeficits > 0
          ? `${facts.chargeDeficits} 人充能缺口`
          : `${facts.slotsWithUlt}/${denomSlots} 人开终结（共 ${facts.totalUlts} 次）`,
    },
  ];

  return {
    baseScore,
    integrityFactor,
    penalties,
    compatibilityScore,
    verdictLabel,
    verdictTone,
    penaltyNote,
    dimensionScores,
  };
}
