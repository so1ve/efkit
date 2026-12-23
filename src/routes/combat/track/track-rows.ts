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
  totalDamage: number;
  indices: readonly number[];
  expandKey?: string;
  toggleLabel?: string;
  nextExpanded?: boolean;
}

export function buildTrackRows(
  sections: readonly CueSectionReport[],
  cueByProgramIdx: ReadonlyMap<number, CueInstructionReport>,
  expandedSections?: Readonly<Record<string, boolean>>,
  scopeKey = "",
): TrackRow[] {
  const totalBursts = sections.filter((s) => s.kind === "burst_payoff").length;
  const totalChargeRounds = sections.reduce(
    (count, s) => count + (s.kind === "charge_loop" ? s.rounds.length : 0), 0,
  );
  const hasUltimate = (indices: readonly number[]) => indices.some((idx) => {
    const action = cueByProgramIdx.get(idx)?.action;
    return action === "ultimate" || action === "ultimate_p2";
  });
  let chargeRoundNo = 0;
  let burstNo = 0;
  const rows: TrackRow[] = [];

  for (const sec of sections) {
    if (sec.kind !== "charge_loop") {
      const isBurst = sec.kind === "burst_payoff";
      if (isBurst) burstNo += 1;
      rows.push({
        key: sec.key,
        title: isBurst && totalBursts > 1 ? `第 ${burstNo} 轮爆发` : formatPhaseTitle(sec),
        rowKind: isBurst ? "burst" : "opener",
        isBurst,
        startElapsedMs: sec.startElapsedMs,
        endElapsedMs: sec.endElapsedMs,
        totalDamage: sec.totalDamage,
        indices: sec.templateProgramIndices,
      });
      continue;
    }

    const expandKey = `${scopeKey}:${sec.key}`;
    const canCollapse = expandedSections && !sec.hasTailVariation && sec.rounds.length >= 5;
    if (canCollapse && !expandedSections[expandKey]) {
      chargeRoundNo += sec.rounds.length;
      rows.push({
        key: sec.key,
        title: hasUltimate(sec.templateProgramIndices) ? "循环" : "充能循环",
        rowKind: "charge",
        isBurst: false,
        repeatBadge: `x${sec.rounds.length}`,
        startElapsedMs: sec.startElapsedMs,
        endElapsedMs: sec.endElapsedMs,
        totalDamage: sec.totalDamage,
        indices: sec.templateProgramIndices,
        expandKey,
        toggleLabel: `展开${sec.rounds.length}轮`,
        nextExpanded: true,
      });
      continue;
    }

    for (const round of sec.rounds) {
      chargeRoundNo += 1;
      const numbered = `第 ${chargeRoundNo} 轮`;
      rows.push({
        key: `${sec.key}-r-${round.roundIndex}`,
        title: hasUltimate(round.programIndices)
          ? totalChargeRounds > 1 ? numbered : "循环"
          : totalChargeRounds > 1 ? `充能${numbered}` : "充能铺垫",
        rowKind: "charge",
        isBurst: false,
        startElapsedMs: round.startElapsedMs,
        endElapsedMs: round.endElapsedMs,
        totalDamage: round.totalDamage,
        indices: round.programIndices,
        ...(canCollapse && round.roundIndex === 0
          ? { expandKey, toggleLabel: "折叠循环", nextExpanded: false }
          : {}),
      });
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
