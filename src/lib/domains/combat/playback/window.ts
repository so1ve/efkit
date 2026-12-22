import type { CueInstructionReport, TierSolutionReport } from "../api.gen";
import type { SimulatedTimelineStep } from "../types";

export const PLAYBACK_SPEED_OPTIONS = [0.5, 1, 1.5, 2] as const;
export type PlaybackSpeed = (typeof PLAYBACK_SPEED_OPTIONS)[number];

export interface PlaybackRoundZone {
  roundKey: string;
  label: string;
  startTime: number;
  endTime: number;
  axis: "charge" | "burst";
}

export interface PlaybackWindow {
  startSec: number;
  endSec: number;
  durationSec: number;
  steps: readonly SimulatedTimelineStep[];
  rounds: readonly PlaybackRoundZone[];
}

export function cueToSimulatedStep(
  cue: CueInstructionReport,
): SimulatedTimelineStep {
  const startSec = cue.pressElapsedMs / 1000;
  const cinematicSec = cue.cinematicMs / 1000;
  const minDur =
    cue.action === "ultimate" || cue.action === "ultimate_p2"
      ? Math.max(0.6, cinematicSec)
      : 0.45;
  const endSec = Math.max(startSec + minDur, cue.releaseElapsedMs / 1000);

  return {
    index: cue.programIndex,
    programIndex: cue.programIndex,
    slot: cue.slot,
    operatorId: cue.operatorId,
    operatorName: cue.operatorName,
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

export function buildPlaybackWindow(
  solution: TierSolutionReport | null,
): PlaybackWindow {
  if (!solution || solution.elapsedMs <= 0) {
    return {
      startSec: 0,
      endSec: 1,
      durationSec: 1,
      steps: [],
      rounds: [],
    };
  }

  const endSec = Math.max(0.5, solution.elapsedMs / 1000);
  const steps = solution.cues.map(cueToSimulatedStep);
  const rounds: PlaybackRoundZone[] = solution.sections.map((s) => ({
    roundKey: s.key,
    label: s.title,
    startTime: s.startElapsedMs / 1000,
    endTime: Math.max(s.startElapsedMs / 1000 + 0.1, s.endElapsedMs / 1000),
    axis: s.kind === "burst_payoff" ? "burst" : "charge",
  }));

  return {
    startSec: 0,
    endSec,
    durationSec: endSec,
    steps,
    rounds,
  };
}
