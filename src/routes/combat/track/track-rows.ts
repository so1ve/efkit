import type { CueSectionReport, CycleSummaryKind } from "#lib/domains/combat/api.gen";
import { COMBAT_TRACK_LABELS } from "#lib/i18n/combat-core";
import { formatPhaseTitle } from "#lib/i18n/combat-reports";

export interface TrackRow {
  key: string;
  title: string;
  rowKind: "opener" | "charge" | "burst";
  startElapsedMs: number;
  endElapsedMs: number;
  totalDamage: number;
  indices: readonly number[];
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
    const isTimedOutput = cycleKind === "timed" && (
      (isChargeLoop && totalBursts === 0)
      || (isBurst && totalChargeSections === 0 && totalBursts === 1)
    );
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
      indices: isChargeLoop ? sec.rounds.flatMap((r) => r.programIndices) : sec.templateProgramIndices,
    };
  });
}
