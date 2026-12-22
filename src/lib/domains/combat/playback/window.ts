import {
  OPERATOR_ID,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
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

export interface PlaybackChainStage extends Omit<ChainStageSpan, "operatorName"> {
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
  rawName?: string | null,
): OperatorId {
  return (
    resolveOperatorId(rawId) ??
    squad[slot]?.operatorId ??
    resolveOperatorId(rawName) ??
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
  const followUpOperatorId = cue.followUpOperator
    ? (resolveOperatorId(cue.followUpOperator) ?? undefined)
    : undefined;

  return {
    index: cue.programIndex,
    programIndex: cue.programIndex,
    slot: cue.slot,
    operatorId: resolveReportOperatorId(
      squad,
      cue.slot,
      cue.operatorId,
      cue.operatorName,
    ),
    action: cue.action,
    formId: cue.formId || undefined,
    visualTag: cue.visualTag,
    iconKind: cue.iconKind,
    elemHint: cue.elemHint,
    actionLabel: cue.actionLabel,
    shortLabel: cue.shortLabel,
    timeStart: startSec,
    timeEnd: endSec,
    cinematicSec,
    isOffField: cue.isOffField,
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
    cueBadge: cue.cueBadge,
    enemyBadges: cue.enemyBadges,
    coveredBuffs: cue.coveredBuffs,
    blockedReason: cue.blockedReason,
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
      operatorId: resolveReportOperatorId(squad, p.slot, undefined, p.operatorName),
      remainSec: p.remainSec,
      reason: p.reason,
    })),
    medallions: kf.medallions.map((m) => ({
      slot: m.slot,
      operatorId: resolveReportOperatorId(squad, m.slot, undefined, m.operatorName),
      element: m.element,
      label: m.label,
      valueText: m.valueText,
      iconSlot: m.iconSlot,
      ...(m.stacks !== undefined ? { stacks: m.stacks } : {}),
      ...(m.maxStacks !== undefined ? { maxStacks: m.maxStacks } : {}),
      ...(m.remainSec !== undefined ? { remainSec: m.remainSec } : {}),
      ...(m.totalSec !== undefined ? { totalSec: m.totalSec } : {}),
    })),
    ultWindows: kf.ultWindows.map((uw) => ({
      slot: uw.slot,
      operatorId: resolveReportOperatorId(squad, uw.slot, uw.operatorId, uw.operatorName),
      label: uw.label,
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
    ({ operatorName, ...rest }) => ({
      ...rest,
      operatorId: resolveReportOperatorId(squad, rest.slot, undefined, operatorName),
    }),
  );
  const keyframes = solution.multiLane.hudKeyframes.map((kf) =>
    normalizeHudKeyframe(kf, squad),
  );
  const rounds: PlaybackRoundZone[] = solution.sections.map((s) => ({
    roundKey: s.key,
    label: s.title,
    startTime: s.startElapsedMs / 1000,
    endTime: Math.max(s.startElapsedMs / 1000 + 0.1, s.endElapsedMs / 1000),
    axis: s.kind === "burst_payoff" ? "burst" : "charge",
  }));
  const mainControlOperatorId = resolveReportOperatorId(
    squad,
    solution.mainControlSlot,
    solution.mainControlOperatorId,
    solution.mainControlOperator,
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
