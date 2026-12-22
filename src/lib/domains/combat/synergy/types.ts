import type { OperatorId } from "#lib/domains/operators/operators.gen";
import type { AuditIssueReport } from "../api.gen";
import type { CombatElement } from "../types";

export interface SynergyTriggerEdge {
  fromSlot: number;
  fromOperatorId: OperatorId;
  toSlot: number;
  toOperatorId: OperatorId;
  reason: string;
  sourceAction: string;
  castCount: number;
  isSelfTrigger: boolean;
}

export interface SynergyUnmetTrigger {
  slot: number;
  operatorId: OperatorId;
  kind: "idle_slot" | "missing_prereq" | "unused_prompt" | "reactive_hit";
  reason: string;
}

export interface SynergyBuffCoverageItem {
  key: string;
  label: string;
  category: string;
  ownerSlot: number | null;
  ownerOperatorId: OperatorId | null;
  element: CombatElement | null;
  valueLabel: string;
  uptimePct: number;
}

export interface SynergyDiagnosticItem {
  severity: "warn" | "info" | "ok";
  title: string;
  detail: string;
}

export interface SynergyDimensionScore {
  key: "combo" | "coherence" | "sp" | "charge";
  label: string;
  score: number;
  max: number;
  note: string;
}

export interface SynergyOperatorLoopItem {
  slot: number;
  operatorId: OperatorId;
  element: CombatElement;
  roleLabel: string;
  activeStance: string | null;
  slot0CdReduceSec: number;
  battleCasts: number;
  comboCasts: number;
  ultCasts: number;
  comboStatus: "active" | "reactive_hit" | "unmet" | "idle";
  triggerHint: string;
  triggeredBy: Array<OperatorId | "self">;
  triggersOthers: OperatorId[];
}

export interface SynergyDeficitChargeItem {
  slot: number;
  operatorId: OperatorId;
  actualEff: number;
  requiredEff: number;
  marginPctPoints: number;
}

export interface SynergyPenaltyItem {
  label: string;
  factor: number;
  detail: string;
}

export interface SquadSynergyFacts {
  edges: SynergyTriggerEdge[];
  unmetTriggers: SynergyUnmetTrigger[];
  buffCoverage: SynergyBuffCoverageItem[];
  operatorLoops: SynergyOperatorLoopItem[];
  activeNonIdleSlots: number;
  totalSlots: number;
  eligibleComboSlots: number;
  triggeredEligibleSlots: number;
  activeUnmetCount: number;
  distinctCrossPairs: number;
  crossTeamComboCasts: number;
  totalComboCasts: number;
  uptimeWeightedBuffs: number;
  contributingSlotCount: number;
  reactionAndTrueShare: number;
  errorIssueCount: number;
  battleInflictElems: CombatElement[];
  battleInflictElemCount: number;
  activeSpRecovery: number;
  spConsumed: number;
  spOverflow: number;
  castsPer10s: number;
  slotsWithUlt: number;
  totalUlts: number;
  chargeDeficits: number;
  chargeTights: number;
  deficitChargeRows: SynergyDeficitChargeItem[];
  slot0OperatorId: OperatorId | null;
  nonInfoIssues: AuditIssueReport[];
}

export interface SynergyScoreModel {
  readonly weights: {
    readonly combo: number;
    readonly coherence: number;
    readonly sp: number;
    readonly charge: number;
  };
  readonly combo: {
    readonly participationMax: number;
    readonly participationPower: number;
    readonly coverageMax: number;
    readonly coveragePower: number;
    readonly crossPairMax: number;
    readonly crossPairTarget: number;
    readonly crossCastMax: number;
    readonly crossCastTarget: number;
  };
  readonly coherence: {
    readonly buffUptimeMax: number;
    readonly buffUptimeTarget: number;
    readonly contribMax: number;
    readonly contribPower: number;
    readonly mechanicMax: number;
    readonly reactionShareTarget: number;
    readonly directTeamCrossPairThreshold: number;
    readonly directTeamCohesionFloor: number;
    readonly multiElemConflictPenalty: number;
  };
  readonly sp: {
    readonly refundMax: number;
    readonly refundRatioTarget: number;
    readonly cadenceMax: number;
    readonly cadenceFloor: number;
    readonly cadenceTarget: number;
    readonly overflowMaxPenalty: number;
    readonly overflowSaturation: number;
  };
  readonly charge: {
    readonly ultPartMax: number;
    readonly ultPartPower: number;
    readonly alignmentMax: number;
    readonly deficitStep: number;
    readonly tightStep: number;
  };
  readonly integrity: {
    readonly unmetTriggerFactor: number;
    readonly chargeDeficitFactor: number;
    readonly blockingErrorFactor: number;
  };
}

export interface SynergyScoreResult {
  baseScore: number;
  integrityFactor: number;
  penalties: SynergyPenaltyItem[];
  compatibilityScore: number;
  verdictLabel: string;
  verdictTone: "ok" | "accent" | "warn" | "danger";
  penaltyNote?: string;
  dimensionScores: SynergyDimensionScore[];
}

export interface SquadSynergyReport {
  baseScore: number;
  penalties: SynergyPenaltyItem[];
  compatibilityScore: number;
  verdictLabel: string;
  verdictTone: "ok" | "accent" | "warn" | "danger";
  summary: string;
  penaltyNote?: string;
  dimensionScores: SynergyDimensionScore[];
  edges: SynergyTriggerEdge[];
  unmetTriggers: SynergyUnmetTrigger[];
  buffCoverage: SynergyBuffCoverageItem[];
  diagnostics: SynergyDiagnosticItem[];
  operatorLoops: SynergyOperatorLoopItem[];
}
