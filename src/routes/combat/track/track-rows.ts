import type {
  CueInstructionReport,
  CueSectionReport,
  CycleSummaryKind,
} from "#lib/domains/combat/api.gen";
import { COMBAT_TRACK_LABELS } from "#lib/i18n/combat-core";
import {
  formatPhaseTitle,
  shouldShowCueWaitPill,
} from "#lib/i18n/combat-reports";

export interface TrackRow {
  key: string;
  title: string;
  rowKind: "opener" | "charge" | "burst";
  startElapsedMs: number;
  endElapsedMs: number;
  totalDamage: number;
  indices: readonly number[];
}

export interface CueDisplayRow extends TrackRow {
  sectionKey: string;
  repeatCount?: number;
  isCollapsedLoop?: boolean;
  canToggleLoop?: boolean;
  roundDurationMs?: number;
  collapsedRoundProgramIndices?: readonly (readonly number[])[];
}

export interface CueDisplayRowOptions {
  expandedSectionKeys?: ReadonlySet<string>;
  forceExpandAll?: boolean;
  selectedStepIndex?: number | null;
}

export interface CausalBeatStep {
  pIdx: number;
  cue: CueInstructionReport;
  showGap: boolean;
  isReactive: boolean;
  simulRole: "start" | "mid" | "end" | null;
  simulNext: boolean;
  directPrev: boolean;
}

export interface CausalBeat {
  key: string;
  lead: CausalBeatStep;
  followups: CausalBeatStep[];
  hasComboFollowup: boolean;
  causeKind: "combo" | "derived" | "plunge" | "simul_only" | null;
}

export function buildTrackRows(
  sections: readonly CueSectionReport[],
  cycleKind?: CycleSummaryKind,
): TrackRow[] {
  const totalBursts = sections.filter((s) => s.kind === "burst_payoff").length;
  const totalChargeSections = sections.filter((s) => s.kind === "charge_loop").length;
  let burstNo = 0;

  return sections.map((sec) => {
    const isBurst = sec.kind === "burst_payoff";
    const isChargeLoop = sec.kind === "charge_loop";
    const isTimedOutput =
      cycleKind === "timed" &&
      ((isChargeLoop && totalBursts === 0) ||
        (isBurst && totalChargeSections === 0 && totalBursts === 1));
    let title = formatPhaseTitle(sec);
    let rowKind: TrackRow["rowKind"] = "opener";
    if (isTimedOutput) {
      title = COMBAT_TRACK_LABELS.timedOutput;
      rowKind = "charge";
    } else if (isBurst) {
      rowKind = "burst";
      if (totalBursts > 1) title += ` ${++burstNo}`;
    } else if (isChargeLoop || sec.kind === "charge_tail") {
      rowKind = "charge";
    }

    return {
      key: sec.key,
      title,
      rowKind,
      startElapsedMs: sec.startElapsedMs,
      endElapsedMs: sec.endElapsedMs,
      totalDamage: sec.totalDamage,
      indices: isChargeLoop
        ? sec.rounds.flatMap((r) => r.programIndices)
        : sec.templateProgramIndices,
    };
  });
}

export function buildCueDisplayRows(
  sections: readonly CueSectionReport[],
  cycleKind?: CycleSummaryKind,
  opts?: CueDisplayRowOptions,
): CueDisplayRow[] {
  const totalBursts = sections.filter((s) => s.kind === "burst_payoff").length;
  const totalChargeSections = sections.filter((s) => s.kind === "charge_loop").length;
  let burstNo = 0;
  const rows: CueDisplayRow[] = [];

  for (const sec of sections) {
    const isBurst = sec.kind === "burst_payoff";
    const isChargeLoop = sec.kind === "charge_loop";
    const isTimedOutput =
      cycleKind === "timed" &&
      ((isChargeLoop && totalBursts === 0) ||
        (isBurst && totalChargeSections === 0 && totalBursts === 1));

    if (sec.kind === "opener") {
      if (
        sec.templateProgramIndices.length === 0 &&
        sec.rounds.every((r) => r.programIndices.length === 0)
      ) {
        continue;
      }
      rows.push({
        key: sec.key,
        sectionKey: sec.key,
        title: formatPhaseTitle(sec),
        rowKind: "opener",
        startElapsedMs: sec.startElapsedMs,
        endElapsedMs: sec.endElapsedMs,
        totalDamage: sec.totalDamage,
        indices: sec.templateProgramIndices,
      });
      continue;
    }

    if (isTimedOutput) {
      rows.push({
        key: sec.key,
        sectionKey: sec.key,
        title: COMBAT_TRACK_LABELS.timedOutput,
        rowKind: "charge",
        startElapsedMs: sec.startElapsedMs,
        endElapsedMs: sec.endElapsedMs,
        totalDamage: sec.totalDamage,
        indices: isChargeLoop
          ? sec.rounds.flatMap((r) => r.programIndices)
          : sec.templateProgramIndices,
      });
      continue;
    }

    if (isChargeLoop && sec.rounds.length > 1) {
      const isIsomorphic =
        sec.repeatCount > 1 &&
        !sec.hasTailVariation &&
        sec.rounds.length === sec.repeatCount &&
        sec.templateProgramIndices.length > 0;
      const selectedIdx = opts?.selectedStepIndex;
      const selectedInLaterRound =
        selectedIdx != null &&
        isIsomorphic &&
        !sec.templateProgramIndices.includes(selectedIdx) &&
        sec.rounds.some((r, rIdx) => rIdx > 0 && r.programIndices.includes(selectedIdx));
      const isExpanded = Boolean(
        opts?.forceExpandAll ||
          selectedInLaterRound ||
          opts?.expandedSectionKeys?.has(sec.key),
      );

      if (isIsomorphic && !isExpanded) {
        const r0 = sec.rounds[0];
        rows.push({
          key: `${sec.key}_tmpl`,
          sectionKey: sec.key,
          title: COMBAT_TRACK_LABELS.miniChargeLoop,
          rowKind: "charge",
          repeatCount: sec.repeatCount,
          isCollapsedLoop: true,
          canToggleLoop: !opts?.forceExpandAll,
          roundDurationMs: r0 ? Math.max(0, r0.endElapsedMs - r0.startElapsedMs) : undefined,
          collapsedRoundProgramIndices: sec.roundProgramIndices,
          startElapsedMs: sec.startElapsedMs,
          endElapsedMs: sec.endElapsedMs,
          totalDamage: sec.totalDamage,
          indices: sec.templateProgramIndices,
        });
      } else {
        for (let rIdx = 0; rIdx < sec.rounds.length; rIdx++) {
          const round = sec.rounds[rIdx]!;
          rows.push({
            key: `${sec.key}_r${round.roundIndex}`,
            sectionKey: sec.key,
            title: COMBAT_TRACK_LABELS.chargeRound(round.roundIndex + 1),
            rowKind: "charge",
            repeatCount: isIsomorphic ? sec.repeatCount : undefined,
            isCollapsedLoop: false,
            canToggleLoop:
              isIsomorphic &&
              rIdx === 0 &&
              !opts?.forceExpandAll &&
              !selectedInLaterRound,
            startElapsedMs: round.startElapsedMs,
            endElapsedMs: round.endElapsedMs,
            totalDamage: round.totalDamage,
            indices: round.programIndices,
          });
        }
      }
      continue;
    }

    let title = formatPhaseTitle(sec);
    let rowKind: TrackRow["rowKind"] = "opener";
    if (isBurst) {
      rowKind = "burst";
      if (totalBursts > 1) title += ` ${++burstNo}`;
    } else if (isChargeLoop || sec.kind === "charge_tail") {
      rowKind = "charge";
    }

    rows.push({
      key: sec.key,
      sectionKey: sec.key,
      title,
      rowKind,
      startElapsedMs: sec.startElapsedMs,
      endElapsedMs: sec.endElapsedMs,
      totalDamage: sec.totalDamage,
      indices: isChargeLoop
        ? sec.rounds.flatMap((r) => r.programIndices)
        : sec.templateProgramIndices,
    });
  }

  return rows;
}

export function areSimultaneousCombos(
  a: CueInstructionReport | undefined,
  b: CueInstructionReport | undefined,
): boolean {
  if (!a || !b || a.blockedReason || b.blockedReason) return false;
  if (shouldShowCueWaitPill(b)) return false;
  if (a.action !== "combo" || b.action !== "combo") return false;
  if (a.linkage?.kind !== "combo_from_trigger" || b.linkage?.kind !== "combo_from_trigger") {
    return false;
  }
  return a.linkage.triggerEventSeq > 0 && a.linkage.triggerEventSeq === b.linkage.triggerEventSeq;
}

function isDirectLinkFromPrev(
  prevPIdx: number | undefined,
  prevCue: CueInstructionReport | undefined,
  cue: CueInstructionReport,
): boolean {
  if (prevPIdx == null || !prevCue || cue.blockedReason || prevCue.blockedReason) return false;
  if (shouldShowCueWaitPill(cue) || areSimultaneousCombos(prevCue, cue)) return false;
  const lk = cue.linkage;
  if (!lk) return false;
  if (lk.kind === "combo_from_trigger") {
    return lk.sourceProgramIndex === prevPIdx;
  }
  if (lk.kind === "derived_follow_up") {
    return (
      lk.parentProgramIndex === prevPIdx ||
      (lk.parentProgramIndex == null && prevCue.slot === cue.slot)
    );
  }
  if (lk.kind === "field_interaction") {
    return lk.fieldProgramIndex === prevPIdx;
  }
  return false;
}

function canAttachToCausalBeat(
  beat: CausalBeat,
  prevStep: CausalBeatStep,
  currCue: CueInstructionReport,
  currShowGap: boolean,
): boolean {
  const currentBeatLen = 1 + beat.followups.length;
  if (currShowGap || currentBeatLen >= 5) return false;
  if (beat.lead.cue.blockedReason || prevStep.cue.blockedReason || currCue.blockedReason) {
    return false;
  }
  if (beat.lead.cue.action === "hold" || beat.lead.cue.action === "switch_controller") {
    return false;
  }
  if ((currCue.waitBefore?.finalStrikes ?? 0) > 0 || currCue.waitBefore?.hadFinisher) {
    return false;
  }

  if (areSimultaneousCombos(prevStep.cue, currCue)) {
    return true;
  }

  const beatPIdxs = [beat.lead.pIdx, ...beat.followups.map((f) => f.pIdx)];

  if (
    currCue.spCost <= 0.05 &&
    currCue.action !== "ultimate" &&
    currCue.action !== "ultimate_p2" &&
    currCue.linkage?.kind === "derived_follow_up"
  ) {
    const parentPIdx = currCue.linkage.parentProgramIndex;
    return parentPIdx != null
      ? beatPIdxs.includes(parentPIdx)
      : currCue.slot === prevStep.cue.slot;
  }

  if (
    currCue.action === "combo" &&
    currCue.linkage?.kind === "combo_from_trigger" &&
    currCue.linkage.sourceProgramIndex != null &&
    beatPIdxs.includes(currCue.linkage.sourceProgramIndex) &&
    (currCue.waitBefore?.waitCombatMs ?? 0) < 1100
  ) {
    return true;
  }

  if (
    currCue.action === "plunge" &&
    currCue.linkage?.kind === "field_interaction" &&
    currCue.linkage.fieldProgramIndex != null &&
    beatPIdxs.includes(currCue.linkage.fieldProgramIndex)
  ) {
    return true;
  }
  return false;
}

function resolveBeatCauseKind(beat: CausalBeat): CausalBeat["causeKind"] {
  if (beat.followups.length === 0) return null;
  if (
    beat.lead.cue.action === "combo" &&
    beat.followups.every((f) => areSimultaneousCombos(beat.lead.cue, f.cue))
  ) {
    return "simul_only";
  }
  if (beat.hasComboFollowup) return "combo";
  if (beat.followups.some((f) => f.cue.action === "plunge")) return "plunge";
  return "derived";
}

export function buildCausalBeats(
  indices: readonly number[],
  cueByProgramIdx: ReadonlyMap<number, CueInstructionReport>,
): CausalBeat[] {
  const rawSteps: CausalBeatStep[] = [];
  for (let i = 0; i < indices.length; i++) {
    const pIdx = indices[i]!;
    const cue = cueByProgramIdx.get(pIdx);
    if (!cue) continue;
    const prevPIdx = i > 0 ? indices[i - 1] : undefined;
    const nextPIdx = i + 1 < indices.length ? indices[i + 1] : undefined;
    const prevCue = prevPIdx != null ? cueByProgramIdx.get(prevPIdx) : undefined;
    const nextCue = nextPIdx != null ? cueByProgramIdx.get(nextPIdx) : undefined;
    const showGap = shouldShowCueWaitPill(cue);
    const simulPrev = areSimultaneousCombos(prevCue, cue);
    const simulNext = areSimultaneousCombos(cue, nextCue);
    const simulRole: "start" | "mid" | "end" | null =
      !simulPrev && simulNext
        ? "start"
        : simulPrev && simulNext
          ? "mid"
          : simulPrev && !simulNext
            ? "end"
            : null;
    const directPrev = isDirectLinkFromPrev(prevPIdx, prevCue, cue);
    rawSteps.push({
      pIdx,
      cue,
      showGap,
      isReactive: false,
      simulRole,
      simulNext,
      directPrev,
    });
  }

  const beats: CausalBeat[] = [];
  for (const step of rawSteps) {
    const lastBeat = beats.at(-1);
    const prevStep = lastBeat
      ? (lastBeat.followups.at(-1) ?? lastBeat.lead)
      : undefined;

    if (lastBeat && prevStep && canAttachToCausalBeat(lastBeat, prevStep, step.cue, step.showGap)) {
      step.isReactive = true;
      lastBeat.followups.push(step);
      if (step.cue.action === "combo") {
        lastBeat.hasComboFollowup = true;
      }
      lastBeat.causeKind = resolveBeatCauseKind(lastBeat);
    } else {
      beats.push({
        key: `beat-${step.pIdx}`,
        lead: step,
        followups: [],
        hasComboFollowup: false,
        causeKind: null,
      });
    }
  }

  return beats;
}
