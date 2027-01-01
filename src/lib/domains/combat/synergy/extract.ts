import {
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import {
  CAUSAL_FACT_LABELS,
  formatBuildRegionBadge,
  formatComboTriggerLabel,
} from "#lib/i18n/combat-core";
import { formatCueActionLabel } from "#lib/i18n/combat-action-keys";
import { formatBuffKey } from "#lib/i18n/combat-buff-keys";
import { formatBuffCoverageValue } from "#lib/i18n/combat-reports";
import type {
  BuffCoverageSpan,
  ComboPromptSpan,
  CueInstructionReport,
  OperatorPanelReport,
  SlotCapabilityReport,
  TierSolutionReport,
} from "../api.gen";
import {
  getCombatOperator,
  resolveInterpolatedTriggerHint,
  SP_NATURAL_REGEN_PER_SEC,
} from "../catalog";
import type { CombatElement, ResolvedSlotLoadout } from "../types";
import type {
  SquadSynergyFacts,
  SynergyBuffCoverageItem,
  SynergyDeficitChargeItem,
  SynergyOperatorLoopItem,
  SynergyTriggerEdge,
  SynergyUnmetTrigger,
} from "./types";

function resolveSlotOperatorId(
  squad: readonly ResolvedSlotLoadout[],
  slot: number,
  rawId?: string | null,
): OperatorId | null {
  return resolveOperatorId(rawId) ?? squad[slot]?.operatorId ?? null;
}

function mergeIntervalsMs(intervals: Array<[number, number]>): number {
  if (intervals.length === 0) return 0;
  const sorted = [...intervals].sort((a, b) => a[0] - b[0]);
  let total = 0;
  let curStart = sorted[0][0];
  let curEnd = sorted[0][1];
  for (let i = 1; i < sorted.length; i += 1) {
    const [s, e] = sorted[i];
    if (s <= curEnd) {
      curEnd = Math.max(curEnd, e);
    } else {
      total += Math.max(0, curEnd - curStart);
      curStart = s;
      curEnd = e;
    }
  }
  total += Math.max(0, curEnd - curStart);
  return total;
}

function shortActionLabel(cue: CueInstructionReport): string {
  switch (cue.action) {
    case "battle":
      return "战技";
    case "combo":
      return "连携";
    case "ultimate":
      return "终结";
    case "plunge":
      return "下落";
    default:
      return formatCueActionLabel(
        cue.operatorId,
        cue.action,
        cue.actionKey,
        cue.variantKey,
      ).shortLabel;
  }
}

/**
 * Keeps only genuine team-facing or enemy-debuff synergy spans from active slots.
 */
function isTeamSynergyBuffSpan(
  sp: BuffCoverageSpan,
  idleSlots: ReadonlySet<number>,
): boolean {
  if (sp.ownerSlot != null && idleSlots.has(sp.ownerSlot)) {
    return false;
  }
  return sp.scope === "team" || sp.scope === "enemy";
}

/**
 * Resolves combo trigger source directly from engine-emitted causal provenance
 * (`linkage.sourceProgramIndex`, `linkage.sourceSlot`, `linkage.causalFactKey`,
 * and `opening.sourceSlot` / `opening.causalFactKey`) without post-hoc guesswork.
 */
function resolveTriggerSource(
  comboCue: CueInstructionReport,
  opening: ComboPromptSpan | undefined,
  squad: readonly ResolvedSlotLoadout[],
  solution: TierSolutionReport,
  capBySlot: ReadonlyMap<number, SlotCapabilityReport>,
  panelBySlot: ReadonlyMap<number, OperatorPanelReport>,
): {
  fromSlot: number;
  fromOperatorId: OperatorId;
  sourceAction: string;
  reason: string;
  hasRuntimePromptReason: boolean;
} | null {
  const comboOpId = resolveSlotOperatorId(
    squad,
    comboCue.slot,
    comboCue.operatorId,
  );
  if (!comboOpId) return null;

  const comboLinkage =
    comboCue.linkage?.kind === "combo_from_trigger" ? comboCue.linkage : undefined;
  const cap = capBySlot.get(comboCue.slot);
  const triggerKey =
    comboLinkage?.triggerKey ??
    opening?.triggerKey ??
    cap?.comboTriggerKey;
  const catOp = getCombatOperator(comboOpId);
  const activeStanceLabel = formatBuildRegionBadge(
    panelBySlot.get(comboCue.slot)?.stanceBadge ?? cap?.buildRegionBadge,
  );
  const reason = triggerKey
    ? formatComboTriggerLabel(triggerKey)
    : resolveInterpolatedTriggerHint(catOp, undefined, activeStanceLabel);

  const srcProgIdx =
    comboLinkage?.sourceProgramIndex ?? opening?.sourceProgramIndex;
  const causalFactKey =
    comboLinkage?.causalFactKey ?? opening?.causalFactKey;
  const sourceSlot =
    comboLinkage?.sourceSlot ?? opening?.sourceSlot ?? comboCue.comboSourceSlot;

  // 1. Exact triggering button press recorded by the simulator.
  if (srcProgIdx != null) {
    const srcCue = solution.cues.find((c) => c.programIndex === srcProgIdx);
    if (srcCue) {
      const fromOp = resolveSlotOperatorId(squad, srcCue.slot, srcCue.operatorId);
      if (fromOp) {
        return {
          fromSlot: srcCue.slot,
          fromOperatorId: fromOp,
          sourceAction: shortActionLabel(srcCue),
          reason,
          hasRuntimePromptReason: true,
        };
      }
    }
  }

  // 2. Exact triggering causal event & actor recorded by the simulator (e.g. Final Strike / reaction).
  const factLabel = causalFactKey ? CAUSAL_FACT_LABELS[causalFactKey] : undefined;
  if (causalFactKey === "final_strike_impact" || cap?.isFinalStrikeCombo) {
    const ctrlSlot = sourceSlot ?? opening?.controllerSlot ?? solution.mainControlSlot;
    const ctrlOp = resolveSlotOperatorId(squad, ctrlSlot);
    if (ctrlOp) {
      return {
        fromSlot: ctrlSlot,
        fromOperatorId: ctrlOp,
        sourceAction: factLabel ?? "重击",
        reason,
        hasRuntimePromptReason: Boolean(opening || comboLinkage),
      };
    }
  }

  const resolvedFromSlot = sourceSlot ?? comboCue.slot;
  const fromOp = resolveSlotOperatorId(squad, resolvedFromSlot) ?? comboOpId;
  return {
    fromSlot: resolvedFromSlot,
    fromOperatorId: fromOp,
    sourceAction:
      factLabel ??
      (resolvedFromSlot === comboCue.slot ? "自触发" : "触发连携"),
    reason,
    hasRuntimePromptReason: Boolean(opening || comboLinkage),
  };
}

function buildTriggerEdges(
  squad: readonly ResolvedSlotLoadout[],
  solution: TierSolutionReport,
  openings: readonly ComboPromptSpan[],
  capBySlot: ReadonlyMap<number, SlotCapabilityReport>,
  panelBySlot: ReadonlyMap<number, OperatorPanelReport>,
): SynergyTriggerEdge[] {
  const edgeMap = new Map<
    string,
    SynergyTriggerEdge & { hasRuntimePromptReason: boolean }
  >();

  for (const cue of solution.cues) {
    if (cue.action !== "combo" || cue.blockedReason) continue;
    let matchedOpening: ComboPromptSpan | undefined;
    for (let i = openings.length - 1; i >= 0; i -= 1) {
      const cand = openings[i];
      if (
        cand.slot === cue.slot &&
        cand.openedElapsedMs <= cue.pressElapsedMs + 40
      ) {
        matchedOpening = cand;
        break;
      }
    }

    const src = resolveTriggerSource(
      cue,
      matchedOpening,
      squad,
      solution,
      capBySlot,
      panelBySlot,
    );
    const toOperatorId = resolveSlotOperatorId(squad, cue.slot, cue.operatorId);
    if (!src || !toOperatorId) continue;

    const key = `${src.fromSlot}->${cue.slot}::${src.sourceAction}`;
    const existing = edgeMap.get(key);
    if (existing) {
      existing.castCount += 1;
      if (!existing.hasRuntimePromptReason && src.hasRuntimePromptReason) {
        existing.reason = src.reason;
        existing.hasRuntimePromptReason = true;
      }
    } else {
      edgeMap.set(key, {
        fromSlot: src.fromSlot,
        fromOperatorId: src.fromOperatorId,
        toSlot: cue.slot,
        toOperatorId,
        reason: src.reason,
        sourceAction: src.sourceAction,
        castCount: 1,
        isSelfTrigger: src.fromSlot === cue.slot,
        hasRuntimePromptReason: src.hasRuntimePromptReason,
      });
    }
  }

  return [...edgeMap.values()]
    .map(({ hasRuntimePromptReason: _omit, ...edge }) => edge)
    .sort(
      (a, b) =>
        b.castCount - a.castCount ||
        a.fromSlot - b.fromSlot ||
        a.toSlot - b.toSlot,
    );
}

function extractBuffCoverage(
  squad: readonly ResolvedSlotLoadout[],
  solution: TierSolutionReport,
  idleSlots: ReadonlySet<number>,
): SynergyBuffCoverageItem[] {
  const combatMs = solution.combatMs;
  const buffGroupMap = new Map<
    string,
    {
      label: string;
      category: string;
      ownerSlot: number | null;
      element: CombatElement | null;
      valueLabel: string;
      intervals: Array<[number, number]>;
    }
  >();

  for (const sp of solution.multiLane.buffSpans) {
    if (!isTeamSynergyBuffSpan(sp, idleSlots)) continue;
    const start = Math.max(0, sp.startCombatMs);
    const end = Math.min(combatMs, sp.endCombatMs);
    if (end <= start) continue;
    const label = formatBuffKey(sp.buffKey);
    const valueLabel = formatBuffCoverageValue(sp);
    const groupKey = `${sp.ownerSlot ?? "team"}::${sp.buffKey}::${sp.category}`;
    const existing = buffGroupMap.get(groupKey);
    if (existing) {
      existing.intervals.push([start, end]);
      if (valueLabel.length > existing.valueLabel.length) {
        existing.valueLabel = valueLabel;
      }
    } else {
      buffGroupMap.set(groupKey, {
        label,
        category: sp.category,
        ownerSlot: sp.ownerSlot,
        element: sp.element,
        valueLabel,
        intervals: [[start, end]],
      });
    }
  }

  return [...buffGroupMap.entries()]
    .map(([key, g]) => {
      const coveredMs = mergeIntervalsMs(g.intervals);
      const uptimePct = (coveredMs / combatMs) * 100;
      return {
        key,
        label: g.label,
        category: g.category,
        ownerSlot: g.ownerSlot,
        ownerOperatorId:
          g.ownerSlot != null ? (squad[g.ownerSlot]?.operatorId ?? null) : null,
        element: g.element,
        valueLabel: g.valueLabel,
        uptimePct,
      };
    })
    .filter((b) => b.uptimePct >= 1)
    .sort((a, b) => b.uptimePct - a.uptimePct);
}

/**
 * Extracts pure objective synergy facts from a simulated solution and squad loadout.
 */
export function extractSquadSynergyFacts(
  squad: readonly ResolvedSlotLoadout[],
  solution: TierSolutionReport,
): SquadSynergyFacts {
  const openings = solution.multiLane.comboPromptSpans;
  const openingCountBySlot = new Map<number, number>();
  for (const op of openings) {
    openingCountBySlot.set(op.slot, (openingCountBySlot.get(op.slot) ?? 0) + 1);
  }

  const panelBySlot = new Map<number, OperatorPanelReport>();
  solution.panels.forEach((p, panelIdx) => {
    const pid = resolveOperatorId(p.operatorId);
    const idx = pid ? squad.findIndex((s) => s.operatorId === pid) : -1;
    if (idx >= 0) {
      panelBySlot.set(idx, p);
    } else if (panelIdx < squad.length) {
      panelBySlot.set(panelIdx, p);
    }
  });

  const capBySlot = new Map<number, SlotCapabilityReport>();
  for (const c of solution.slotCapabilities) {
    capBySlot.set(c.slot, c);
  }

  const edges = buildTriggerEdges(
    squad,
    solution,
    openings,
    capBySlot,
    panelBySlot,
  );

  const contribBySlot = new Map(
    solution.byOperator.map((row) => [row.slot, row] as const),
  );

  const unmetTriggers: SynergyUnmetTrigger[] = [];
  const operatorLoops: SynergyOperatorLoopItem[] = [];
  const idleSlots = new Set<number>();

  let totalSlots = 0;
  let activeNonIdleSlots = 0;
  let eligibleComboSlots = 0;
  let triggeredEligibleSlots = 0;
  let slotsWithUlt = 0;
  let totalUlts = 0;
  let totalComboCasts = 0;
  let totalSkillCastsAll = 0;

  for (let slot = 0; slot < squad.length; slot += 1) {
    const s = squad[slot];
    totalSlots += 1;

    const catOp = getCombatOperator(s.operatorId);
    const contrib = contribBySlot.get(slot);
    const panel = panelBySlot.get(slot);
    const cap = capBySlot.get(slot);
    const stanceLabel = formatBuildRegionBadge(
      panel?.stanceBadge ?? cap?.buildRegionBadge,
    );
    const comboTriggerKey = cap?.comboTriggerKey;
    const hint = comboTriggerKey
      ? formatComboTriggerLabel(comboTriggerKey)
      : resolveInterpolatedTriggerHint(catOp, undefined, stanceLabel);
    const reactiveOnly = Boolean(cap?.isReactiveCombo);
    const isMain = slot === solution.mainControlSlot;

    const battleCasts = contrib?.battleCasts ?? 0;
    const comboCasts = contrib?.comboCasts ?? 0;
    const ultCasts = contrib?.ultCasts ?? 0;
    const totalSkillCasts = battleCasts + comboCasts + ultCasts;
    const isIdle = totalSkillCasts === 0 && !isMain;

    totalSkillCastsAll += totalSkillCasts;
    totalComboCasts += comboCasts;
    if (ultCasts > 0) slotsWithUlt += 1;
    totalUlts += ultCasts;

    if (isIdle) {
      idleSlots.add(slot);
    } else {
      activeNonIdleSlots += 1;
    }

    const openedCount = openingCountBySlot.get(slot) ?? 0;

    if (!reactiveOnly || openedCount > 0 || comboCasts > 0) {
      eligibleComboSlots += 1;
      if (comboCasts > 0) triggeredEligibleSlots += 1;
    }

    let comboStatus: SynergyOperatorLoopItem["comboStatus"] = "active";
    if (isIdle) {
      comboStatus = "idle";
      unmetTriggers.push({
        slot,
        operatorId: s.operatorId,
        kind: "idle_slot",
        reason: `整轮 0 战技 / 0 连携 / 0 终结（未参与循环）。连携条件：${hint}`,
      });
    } else if (comboCasts === 0) {
      if (openedCount > 0) {
        comboStatus = "unmet";
        unmetTriggers.push({
          slot,
          operatorId: s.operatorId,
          kind: "unused_prompt",
          reason: `轴内曾亮起 ${openedCount} 次连携窗口，但受当前排轴节奏或收益权衡未编入`,
        });
      } else if (reactiveOnly) {
        comboStatus = "reactive_hit";
        unmetTriggers.push({
          slot,
          operatorId: s.operatorId,
          kind: "reactive_hit",
          reason: `${hint}（标准测伤木桩不主动攻击，默认 0 次触发）`,
        });
      } else {
        comboStatus = "unmet";
        unmetTriggers.push({
          slot,
          operatorId: s.operatorId,
          kind: "missing_prereq",
          reason: hint,
        });
      }
    }

    const triggeredBy: Array<OperatorId | "self"> = [
      ...new Set(
        edges
          .filter((e) => e.toSlot === slot)
          .map((e) => (e.isSelfTrigger ? ("self" as const) : e.fromOperatorId)),
      ),
    ];
    const triggersOthers: OperatorId[] = [
      ...new Set(
        edges
          .filter((e) => e.fromSlot === slot && !e.isSelfTrigger)
          .map((e) => e.toOperatorId),
      ),
    ];

    const dmgShare = contrib?.sharePct ?? 0;
    const roleLabel =
      stanceLabel ??
      (isMain ? "驻场主控" : dmgShare >= 35 ? "核心输出" : dmgShare >= 18 ? "副核" : "协战");

    operatorLoops.push({
      slot,
      operatorId: s.operatorId,
      element: catOp?.element ?? "Physical",
      roleLabel,
      activeStance: stanceLabel,
      slot0CdReduceSec: panel?.slot0CdReduceSec ?? 0,
      battleCasts,
      comboCasts,
      ultCasts,
      comboStatus,
      triggerHint: hint,
      triggeredBy,
      triggersOthers,
    });
  }

  const combatMs = Math.max(1, solution.combatMs);
  const buffCoverage = extractBuffCoverage(squad, solution, idleSlots);

  const crossPairs = new Set<string>();
  let crossTeamComboCasts = 0;
  for (const e of edges) {
    if (!e.isSelfTrigger) {
      crossPairs.add(`${e.fromSlot}->${e.toSlot}`);
      crossTeamComboCasts += e.castCount;
    }
  }

  const contributingSlots = new Set<number>();
  for (const b of buffCoverage) {
    if (b.ownerSlot != null) contributingSlots.add(b.ownerSlot);
  }
  for (const e of edges) {
    if (!e.isSelfTrigger) {
      contributingSlots.add(e.fromSlot);
      contributingSlots.add(e.toSlot);
    }
  }
  for (const loop of operatorLoops) {
    if (loop.comboStatus !== "idle") {
      const dmgShare = contribBySlot.get(loop.slot)?.sharePct ?? 0;
      if (dmgShare >= 25) contributingSlots.add(loop.slot);
    }
  }

  const uptimeWeightedBuffs = buffCoverage.reduce(
    (acc, b) => acc + Math.min(1, b.uptimePct / 50),
    0,
  );
  const reactionAndTrueShare =
    solution.totalDamage > 0
      ? solution.byOperator.reduce(
          (acc, r) => acc + r.reactionDamage + r.trueDamage,
          0,
        ) / solution.totalDamage
      : 0;

  const battleInflictElemSet = new Set<CombatElement>();
  for (const s of squad) {
    const catOp = getCombatOperator(s.operatorId);
    if (!catOp) continue;
    for (const tag of catOp.skills.battle.tags) {
      if (tag === "fireinflict") battleInflictElemSet.add("Fire");
      if (tag === "crystinflict") battleInflictElemSet.add("Cryst");
      if (tag === "pulseinflict") battleInflictElemSet.add("Pulse");
      if (tag === "naturalinflict") battleInflictElemSet.add("Natural");
    }
  }
  const battleInflictElems = [...battleInflictElemSet];

  const durSec = combatMs / 1000;
  const naturalRegen = durSec * SP_NATURAL_REGEN_PER_SEC;
  const activeSpRecovery = Math.max(0, solution.spRecoveredTotal - naturalRegen);
  const castsPer10s = totalSkillCastsAll / Math.max(1, durSec / 10);

  const deficitChargeRows: SynergyDeficitChargeItem[] = solution.chargeBySlot
    .filter((c) => c.status === "deficit" || c.status === "unreachable")
    .flatMap((c) => {
      const opId = resolveSlotOperatorId(squad, c.slot, c.operatorId);
      if (!opId) return [];
      return [
        {
          slot: c.slot,
          operatorId: opId,
          actualEff: c.actualEff,
          requiredEff: c.requiredEff,
          marginPctPoints: c.marginPctPoints,
        },
      ];
    });
  const chargeTights = solution.chargeBySlot.filter(
    (c) => c.status === "tight",
  ).length;
  const activeUnmetCount = unmetTriggers.filter(
    (u) => u.kind === "missing_prereq" || u.kind === "unused_prompt",
  ).length;
  const errorIssueCount = solution.issues.filter(
    (i) => i.severity === "error",
  ).length;
  const nonInfoIssues = solution.issues.filter((i) => i.severity !== "info");

  return {
    edges,
    unmetTriggers,
    buffCoverage,
    operatorLoops,
    activeNonIdleSlots,
    totalSlots,
    eligibleComboSlots,
    triggeredEligibleSlots,
    activeUnmetCount,
    distinctCrossPairs: crossPairs.size,
    crossTeamComboCasts,
    totalComboCasts,
    uptimeWeightedBuffs,
    contributingSlotCount: contributingSlots.size,
    reactionAndTrueShare,
    errorIssueCount,
    battleInflictElems,
    battleInflictElemCount: battleInflictElems.length,
    activeSpRecovery,
    spConsumed: solution.spConsumedTotal,
    spOverflow: solution.spOverflowTotal,
    castsPer10s,
    slotsWithUlt,
    totalUlts,
    chargeDeficits: deficitChargeRows.length,
    chargeTights,
    deficitChargeRows,
    slot0OperatorId: squad[0]?.operatorId ?? null,
    nonInfoIssues,
  };
}
