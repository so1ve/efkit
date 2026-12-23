import type { CueInstructionReport, CueSectionReport, TierKey } from "#lib/domains/combat/api.gen";
import { formatPhaseTitle } from "#lib/i18n/combat-reports";

export interface TrackRow {
  key: string;
  title: string;
  rowKind: "opener" | "charge" | "burst";
  isBurst: boolean;
  repeatBadge?: string;
  startElapsedMs: number;
  endElapsedMs: number;
  prevCursorMs: number;
  totalDamage: number;
  indices: readonly number[];
  expandKey?: string;
  toggleLabel?: string;
  nextExpanded?: boolean;
}

export function buildTrackRows(
  sections: readonly CueSectionReport[],
  cueByProgramIdx: ReadonlyMap<number, CueInstructionReport>,
  expandedSections: Readonly<Record<string, boolean>>,
  scopeKey: string,
): TrackRow[] {
  const totalBursts = sections.filter((s) => s.kind === "burst_payoff").length;
  const totalChargeRounds = sections
    .filter((s) => s.kind === "charge_loop")
    .reduce((acc, s) => acc + Math.max(1, s.roundProgramIndices.length), 0);

  let chargeRoundNo = 0;
  let burstNo = 0;
  let prevRowCursorMs = 0;
  const rows: TrackRow[] = [];

  for (const sec of sections) {
    if (sec.kind === "charge_loop") {
      const roundCount = sec.roundProgramIndices.length;
      const expandKey = `${scopeKey}:${sec.key}`;
      const canCollapse = !sec.hasTailVariation && sec.repeatCount >= 5 && roundCount >= 5;
      const isExpanded = canCollapse ? (expandedSections[expandKey] ?? false) : true;

      if (canCollapse && !isExpanded) {
        chargeRoundNo += roundCount;
        rows.push({
          key: sec.key,
          title: "充能循环",
          rowKind: "charge",
          isBurst: false,
          repeatBadge: `x${sec.repeatCount}`,
          startElapsedMs: sec.startElapsedMs,
          endElapsedMs: sec.endElapsedMs,
          prevCursorMs: prevRowCursorMs,
          totalDamage: sec.totalDamage,
          indices: sec.templateProgramIndices,
          expandKey,
          toggleLabel: `展开${sec.repeatCount}轮`,
          nextExpanded: true,
        });
        prevRowCursorMs = sec.endElapsedMs;
        continue;
      }

      const rounds = roundCount > 0 ? sec.roundProgramIndices : [sec.templateProgramIndices];
      rounds.forEach((rIndices, rIdx) => {
        chargeRoundNo += 1;
        const firstCue = rIndices.length > 0 ? cueByProgramIdx.get(rIndices[0]!) : undefined;
        const lastCue =
          rIndices.length > 0 ? cueByProgramIdx.get(rIndices[rIndices.length - 1]!) : undefined;
        const nextRound = rounds[rIdx + 1];
        const nextRoundFirstCue =
          nextRound && nextRound.length > 0 ? cueByProgramIdx.get(nextRound[0]!) : undefined;
        const roundDamage = rIndices.reduce(
          (sum, pIdx) => sum + (cueByProgramIdx.get(pIdx)?.totalDamage ?? 0),
          0,
        );
        const rowStartMs = firstCue?.pressElapsedMs ?? sec.startElapsedMs;
        const upperBoundMs = nextRoundFirstCue?.pressElapsedMs ?? sec.endElapsedMs;
        const rowEndMs = Math.max(
          rowStartMs,
          Math.min(lastCue?.releaseElapsedMs ?? upperBoundMs, upperBoundMs),
        );
        const rowPrevCursorMs = prevRowCursorMs;
        prevRowCursorMs = lastCue
          ? lastCue.isOffField
            ? lastCue.pressElapsedMs
            : lastCue.releaseElapsedMs
          : rowEndMs;

        rows.push({
          key: `${sec.key}-r-${rIdx}`,
          title: totalChargeRounds <= 1 ? "充能铺垫" : `充能第 ${chargeRoundNo} 轮`,
          rowKind: "charge",
          isBurst: false,
          startElapsedMs: rowStartMs,
          endElapsedMs: rowEndMs,
          prevCursorMs: rowPrevCursorMs,
          totalDamage: roundDamage,
          indices: rIndices,
          ...(canCollapse && rIdx === 0
            ? { expandKey, toggleLabel: "折叠循环", nextExpanded: false }
            : {}),
        });
      });
    } else {
      const isBurst = sec.kind === "burst_payoff";
      if (isBurst) burstNo += 1;
      rows.push({
        key: sec.key,
        title: isBurst && totalBursts > 1 ? `第 ${burstNo} 轮爆发` : formatPhaseTitle(sec),
        rowKind: isBurst ? "burst" : "opener",
        isBurst,
        startElapsedMs: sec.startElapsedMs,
        endElapsedMs: sec.endElapsedMs,
        prevCursorMs: prevRowCursorMs,
        totalDamage: sec.totalDamage,
        indices: sec.templateProgramIndices,
      });
      prevRowCursorMs = sec.endElapsedMs;
    }
  }

  return rows;
}

export function buildExpandScopeKey(
  squadIds: readonly string[],
  isCustom: boolean,
  activeTier: TierKey,
): string {
  return `${squadIds.join(",")}:${isCustom ? "custom" : activeTier}`;
}
