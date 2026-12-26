import {
  OPERATOR_ID,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import { COMBO_TRIGGER_LABELS } from "#lib/i18n/combat-core";
import {
  formatBadgeLabel,
  formatBadgeValue,
  formatBuffKey,
  formatCueActionLabel,
  formatCueHint,
} from "#lib/i18n/combat-keys";
import {
  formatEnemyBadge,
  formatMoveBlockReason,
  formatPhaseTitle,
} from "#lib/i18n/combat-reports";
import type {
  ChainStageSpan,
  CueInstructionReport,
  HudEnemySnap,
  HudKeyframe,
  HudSkillReadySpec,
  TierSolutionReport,
} from "../api.gen";
import type {
  OperatorCombatLoadout,
  OperatorMechanismBadge,
  SimulatedTimelineStep,
} from "../types";

export const PLAYBACK_SPEED_OPTIONS = [0.5, 1, 1.5, 2] as const;
export type PlaybackSpeed = (typeof PLAYBACK_SPEED_OPTIONS)[number];

export interface PlaybackRoundZone {
  roundKey: string;
  label: string;
  startTime: number;
  endTime: number;
  axis: "charge" | "burst";
}

export interface PlaybackChainStage extends Omit<ChainStageSpan, "operatorId"> {
  operatorId: OperatorId;
}

export interface PlaybackHudPrompt {
  slot: number;
  operatorId: OperatorId;
  remainSec: number;
  reason: string;
}

export interface PlaybackUltWindow {
  slot: number;
  operatorId: OperatorId;
  label: string;
  remainSec: number;
  totalSec: number;
}

export interface PlaybackHudKeyframe {
  elapsedMs: number;
  combatMs: number;
  controllerSlot: number;
  sp: number;
  ultEnergy: [number, number, number, number];
  ultMax: [number, number, number, number];
  comboCdRemainSec: [number, number, number, number];
  prompts: PlaybackHudPrompt[];
  medallions: OperatorMechanismBadge[];
  ultWindows: PlaybackUltWindow[];
  skillStates: HudSkillReadySpec[];
  enemy: HudEnemySnap;
}

export interface PlaybackWindow {
  startSec: number;
  endSec: number;
  durationSec: number;
  mainControlOperatorId: OperatorId | null;
  steps: readonly SimulatedTimelineStep[];
  chains: readonly PlaybackChainStage[];
  keyframes: readonly PlaybackHudKeyframe[];
  rounds: readonly PlaybackRoundZone[];
}

type SquadSlotLike = Pick<OperatorCombatLoadout, "operatorId">;

/**
 * Resolves Rust FFI report actor identifiers to canonical `OperatorId` ONCE
 * at the playback ingestion boundary.
 */
function resolveReportOperatorId(
  squad: readonly SquadSlotLike[],
  slot: number,
  rawId?: string | null,
): OperatorId {
  return (
    resolveOperatorId(rawId) ??
    squad[slot]?.operatorId ??
    squad[0]?.operatorId ??
    OPERATOR_ID.endministrator
  );
}

export function cueToSimulatedStep(
  cue: CueInstructionReport,
  squad: readonly SquadSlotLike[],
): SimulatedTimelineStep {
  const startSec = cue.pressElapsedMs / 1000;
  const cinematicSec = cue.cinematicMs / 1000;
  const minDur =
    cue.action === "ultimate" || cue.action === "ultimate_p2"
      ? Math.max(0.6, cinematicSec)
      : 0.45;
  const endSec = Math.max(startSec + minDur, cue.releaseElapsedMs / 1000);
  const operatorId = resolveReportOperatorId(squad, cue.slot, cue.operatorId);
  const controllerOperatorId = resolveReportOperatorId(
    squad,
    cue.controllerSlotAtPress,
    squad[cue.controllerSlotAtPress]?.operatorId,
  );
  const followUpOperatorId = cue.followUpOperatorId
    ? (resolveOperatorId(cue.followUpOperatorId) ?? undefined)
    : undefined;
  const { actionLabel, shortLabel } = formatCueActionLabel(
    operatorId,
    cue.action,
    cue.actionKey,
    cue.variantKey,
  );

  return {
    index: cue.programIndex,
    pressNumber: cue.pressNumber,
    programIndex: cue.programIndex,
    slot: cue.slot,
    operatorId,
    controllerOperatorId,
    action: cue.action,
    formId: cue.formId || undefined,
    visualTag: cue.visualTag,
    iconKind: cue.iconKind,
    elemHint: cue.elemHint,
    actionLabel,
    shortLabel,
    timeStart: startSec,
    timeEnd: endSec,
    cinematicSec,
    isOffField: !cue.blockedReason && cue.isOffField,
    spBefore: cue.spBefore,
    spAfter: cue.spAfter,
    spCost: cue.spCost,
    directDamage: cue.directDamage,
    reactionDamage: cue.reactionDamage,
    followUpDamage: cue.followUpDamage,
    ...(followUpOperatorId ? { followUpOperatorId } : {}),
    totalDamage: cue.totalDamage,
    cumulativeDamage: cue.cumulativeDamage,
    ultPctAfter: cue.ultPctAfter,
    section: cue.section,
    loopRound: cue.loopRound,
    cueBadge: formatCueHint(cue.cueHintKey, cue.cueHintSec, {
      operatorId,
      action: cue.action,
      formId: cue.formId,
    }),
    enemyBadges: cue.enemyBadges.map(formatEnemyBadge),
    coveredBuffs: cue.coveredBuffs.map(formatBuffKey),
    ...(cue.blockedReason
      ? { blockedReason: formatMoveBlockReason(cue.blockedReason) }
      : {}),
  };
}

function normalizeHudKeyframe(
  kf: HudKeyframe,
  squad: readonly SquadSlotLike[],
): PlaybackHudKeyframe {
  return {
    elapsedMs: kf.elapsedMs,
    combatMs: kf.combatMs,
    controllerSlot: kf.controllerSlot,
    sp: kf.sp,
    ultEnergy: kf.ultEnergy,
    ultMax: kf.ultMax,
    comboCdRemainSec: kf.comboCdRemainSec,
    prompts: kf.prompts.map((p) => ({
      slot: p.slot,
      operatorId: resolveReportOperatorId(squad, p.slot, p.operatorId),
      remainSec: p.remainSec,
      reason: COMBO_TRIGGER_LABELS[p.trigger],
    })),
    medallions: kf.medallions.map((m) => ({
      slot: m.slot,
      operatorId: resolveReportOperatorId(squad, m.slot, m.operatorId),
      element: m.element,
      label: formatBadgeLabel(m.badgeKey),
      valueText: formatBadgeValue(m),
      iconSlot: m.iconSlot,
      ...(m.stacks !== undefined ? { stacks: m.stacks } : {}),
      ...(m.maxStacks !== undefined ? { maxStacks: m.maxStacks } : {}),
      ...(m.remainSec !== undefined ? { remainSec: m.remainSec } : {}),
      ...(m.totalSec !== undefined ? { totalSec: m.totalSec } : {}),
    })),
    ultWindows: kf.ultWindows.map((uw) => ({
      slot: uw.slot,
      operatorId: resolveReportOperatorId(squad, uw.slot, uw.operatorId),
      label: formatBadgeLabel(uw.badgeKey),
      remainSec: uw.remainSec,
      totalSec: uw.totalSec,
    })),
    skillStates: kf.skillStates,
    enemy: kf.enemy,
  };
}

export function buildPlaybackWindow(
  solution: TierSolutionReport | null,
  squad: readonly SquadSlotLike[] = [],
): PlaybackWindow {
  if (!solution || solution.elapsedMs <= 0) {
    return {
      startSec: 0,
      endSec: 1,
      durationSec: 1,
      mainControlOperatorId: squad[0]?.operatorId ?? null,
      steps: [],
      chains: [],
      keyframes: [],
      rounds: [],
    };
  }

  const endSec = Math.max(0.5, solution.elapsedMs / 1000);
  const steps = solution.cues.map((cue) => cueToSimulatedStep(cue, squad));
  const chains: PlaybackChainStage[] = solution.multiLane.controllerChains.map(
    (chain) => ({
      ...chain,
      operatorId: resolveReportOperatorId(squad, chain.slot, chain.operatorId),
    }),
  );
  const keyframes = solution.multiLane.hudKeyframes.map((kf) =>
    normalizeHudKeyframe(kf, squad),
  );
  const rounds: PlaybackRoundZone[] = solution.sections.map((s) => ({
    roundKey: s.key,
    label: formatPhaseTitle(s),
    startTime: s.startElapsedMs / 1000,
    endTime: Math.max(s.startElapsedMs / 1000 + 0.1, s.endElapsedMs / 1000),
    axis: s.kind === "burst_payoff" ? "burst" : "charge",
  }));
  const mainControlOperatorId = resolveReportOperatorId(
    squad,
    solution.mainControlSlot,
    solution.mainControlOperatorId,
  );

  return {
    startSec: 0,
    endSec,
    durationSec: endSec,
    mainControlOperatorId,
    steps,
    chains,
    keyframes,
    rounds,
  };
}
