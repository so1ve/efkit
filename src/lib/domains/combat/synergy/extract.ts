import {
  OPERATOR_ID,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import {
  COMBO_TRIGGER_LABELS,
  isFinalStrikeComboTrigger,
  isReactiveComboTrigger,
  RESOLVED_ROLE_LABELS,
  ROLE_BADGE_LABELS,
} from "#lib/i18n/combat-core";
import {
  formatBuffKey,
  formatCueActionLabel,
} from "#lib/i18n/combat-keys";
import { formatBuffCoverageValue } from "#lib/i18n/combat-reports";
import type {
  BuffCoverageSpan,
  ComboTriggerKind,
  CueInstructionReport,
  OperatorPanelReport,
  SlotRoleReport,
  TierSolutionReport,
} from "../api.gen";
import {
  getCombatOperator,
  resolveInterpolatedTriggerHint,
  SP_NATURAL_REGEN_PER_SEC,
} from "../catalog";
import type { CombatElement, OperatorCombatLoadout } from "../types";
import type {
  SquadSynergyFacts,
  SynergyBuffCoverageItem,
  SynergyDeficitChargeItem,
  SynergyOperatorLoopItem,
  SynergyTriggerEdge,
  SynergyUnmetTrigger,
} from "./types";

interface PromptOpening {
  slot: number;
  trigger: ComboTriggerKind;
  openedElapsedMs: number;
  controllerSlot: number;
}

function resolveSlotOperatorId(
  squad: readonly OperatorCombatLoadout[],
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
    case "ultimate_p2":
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

function extractPromptOpenings(solution: TierSolutionReport): PromptOpening[] {
  const openings: PromptOpening[] = [];
  const prevBySlot = new Map<
    number,
    { remainSec: number; trigger: ComboTriggerKind }
  >();

  for (const kf of solution.multiLane.hudKeyframes) {
    const curSlots = new Set<number>();
    for (const p of kf.prompts) {
      curSlots.add(p.slot);
      const prev = prevBySlot.get(p.slot);
      const isFresh =
        !prev ||
        prev.trigger !== p.trigger ||
        p.remainSec > prev.remainSec + 0.18;
      if (isFresh) {
        openings.push({
          slot: p.slot,
          trigger: p.trigger,
          openedElapsedMs: kf.elapsedMs,
          controllerSlot: kf.controllerSlot,
        });
      }
      prevBySlot.set(p.slot, { remainSec: p.remainSec, trigger: p.trigger });
    }
    for (const slot of [...prevBySlot.keys()]) {
      if (!curSlots.has(slot)) {
        prevBySlot.delete(slot);
      }
    }
  }

  return openings;
}

function resolveTriggerSource(
  comboCue: CueInstructionReport,
  opening: PromptOpening | undefined,
  squad: readonly OperatorCombatLoadout[],
  solution: TierSolutionReport,
  roleBySlot: ReadonlyMap<number, SlotRoleReport>,
  panelBySlot: ReadonlyMap<number, OperatorPanelReport>,
): {
  fromSlot: number;
  fromOperatorId: OperatorId;
  sourceAction: string;
  reason: string;
  hasRuntimePromptReason: boolean;
} {
  const hasRuntimePromptReason = Boolean(opening);
  const comboOpId = resolveSlotOperatorId(
    squad,
    comboCue.slot,
    comboCue.operatorId,
  );
  const comboLinkage =
    comboCue.linkage?.kind === "combo_from_trigger" ? comboCue.linkage : undefined;
  const trigger =
    comboLinkage?.trigger ??
    opening?.trigger ??
    roleBySlot.get(comboCue.slot)?.comboTrigger;
  const catOp = getCombatOperator(comboOpId);
  const stanceBadge = panelBySlot.get(comboCue.slot)?.stanceBadge;
  const activeStanceLabel = stanceBadge ? ROLE_BADGE_LABELS[stanceBadge] : null;
  const reason = trigger
    ? COMBO_TRIGGER_LABELS[trigger]
    : resolveInterpolatedTriggerHint(catOp, undefined, activeStanceLabel);
  const openMs = opening?.openedElapsedMs ?? comboCue.pressElapsedMs;
  const sourceSlot = comboLinkage?.sourceSlot ?? comboCue.comboSourceSlot;
  if (comboLinkage?.sourceProgramIndex != null) {
    const srcCue = solution.cues.find(
      (c) => c.programIndex === comboLinkage.sourceProgramIndex,
    );
    if (srcCue) {
      return {
        fromSlot: srcCue.slot,
        fromOperatorId: resolveSlotOperatorId(squad, srcCue.slot, srcCue.operatorId),
        sourceAction: shortActionLabel(srcCue),
        reason,
        hasRuntimePromptReason: true,
      };
    }
  }
  if (trigger && isFinalStrikeComboTrigger(trigger)) {
    const ctrlSlot = sourceSlot ?? opening?.controllerSlot ?? solution.mainControlSlot;
    return {
      fromSlot: ctrlSlot,
      fromOperatorId: resolveSlotOperatorId(squad, ctrlSlot),
      sourceAction: "重击",
      reason,
      hasRuntimePromptReason,
    };
  }

  if (trigger === "ally_combo_hit") {
    const priorCombo = [...solution.cues]
      .reverse()
      .find(
        (c) =>
          c.programIndex < comboCue.programIndex &&
          c.action === "combo" &&
          c.slot !== comboCue.slot &&
          (sourceSlot == null || c.slot === sourceSlot) &&
          !c.blockedReason,
      );
    if (priorCombo) {
      return {
        fromSlot: priorCombo.slot,
        fromOperatorId: resolveSlotOperatorId(
          squad,
          priorCombo.slot,
          priorCombo.operatorId,
        ),
        sourceAction: "连携",
        reason,
        hasRuntimePromptReason,
      };
    }
  }

  const hitsNear = solution.multiLane.hits.filter(
    (h) => (sourceSlot == null || h.slot === sourceSlot) && h.elapsedMs <= openMs + 40 && openMs - h.elapsedMs <= 550,
  );
  if (hitsNear.length > 0) {
    const nonSelfHits = hitsNear.filter((h) => h.slot !== comboCue.slot);
    const chosen =
      nonSelfHits.length > 0
        ? nonSelfHits[nonSelfHits.length - 1]
        : hitsNear[hitsNear.length - 1];
    const matchedCue =
      chosen.programIndex != null
        ? solution.cues.find((c) => c.programIndex === chosen.programIndex)
        : undefined;
    return {
      fromSlot: chosen.slot,
      fromOperatorId: resolveSlotOperatorId(squad, chosen.slot, chosen.operatorId),
      sourceAction: matchedCue
        ? shortActionLabel(matchedCue)
        : chosen.isFinalStrike
          ? "重击"
          : "技能命中",
      reason,
      hasRuntimePromptReason,
    };
  }

  const priorCues = solution.cues.filter(
    (c) =>
      c.programIndex < comboCue.programIndex &&
      !c.blockedReason &&
      (sourceSlot == null || c.slot === sourceSlot) &&
      comboCue.pressElapsedMs - c.pressElapsedMs <= 4500,
  );
  if (priorCues.length > 0) {
    const nonSelf = priorCues.filter((c) => c.slot !== comboCue.slot);
    const chosen =
      nonSelf.length > 0
        ? nonSelf[nonSelf.length - 1]
        : priorCues[priorCues.length - 1];
    return {
      fromSlot: chosen.slot,
      fromOperatorId: resolveSlotOperatorId(
        squad,
        chosen.slot,
        chosen.operatorId,
      ),
      sourceAction: shortActionLabel(chosen),
      reason,
      hasRuntimePromptReason,
    };
  }

  return {
    fromSlot: sourceSlot ?? comboCue.slot,
    fromOperatorId: sourceSlot == null ? comboOpId : resolveSlotOperatorId(squad, sourceSlot),
    sourceAction: sourceSlot == null || sourceSlot === comboCue.slot ? "自触发" : "触发连携",
    reason,
    hasRuntimePromptReason,
  };
}

function buildTriggerEdges(
  squad: readonly OperatorCombatLoadout[],
  solution: TierSolutionReport,
  openings: readonly PromptOpening[],
  roleBySlot: ReadonlyMap<number, SlotRoleReport>,
  panelBySlot: ReadonlyMap<number, OperatorPanelReport>,
): SynergyTriggerEdge[] {
  const edgeMap = new Map<
    string,
    SynergyTriggerEdge & { hasRuntimePromptReason: boolean }
  >();

  for (const cue of solution.cues) {
    if (cue.action !== "combo" || cue.blockedReason) continue;
    let matchedOpening: PromptOpening | undefined;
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
      roleBySlot,
      panelBySlot,
    );
    const toOperatorId = resolveSlotOperatorId(squad, cue.slot, cue.operatorId);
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
  squad: readonly OperatorCombatLoadout[],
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
  squad: readonly OperatorCombatLoadout[],
  solution: TierSolutionReport,
): SquadSynergyFacts {
  const openings = extractPromptOpenings(solution);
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

  const roleBySlot = new Map<number, SlotRoleReport>();
  for (const r of solution.resolvedRoles) {
    roleBySlot.set(r.slot, r);
  }

  const edges = buildTriggerEdges(
    squad,
    solution,
    openings,
    roleBySlot,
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
    const roleReport = roleBySlot.get(slot);
    const stanceLabel = panel?.stanceBadge
      ? ROLE_BADGE_LABELS[panel.stanceBadge]
      : null;
    const comboTrigger = roleReport?.comboTrigger;
    const hint = comboTrigger
      ? COMBO_TRIGGER_LABELS[comboTrigger]
      : resolveInterpolatedTriggerHint(catOp, undefined, stanceLabel);
    const reactiveOnly = comboTrigger
      ? isReactiveComboTrigger(comboTrigger)
      : false;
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

    operatorLoops.push({
      slot,
      operatorId: s.operatorId,
      element: catOp?.element ?? "Physical",
      roleLabel: roleReport ? RESOLVED_ROLE_LABELS[roleReport.resolved] : "成员",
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
    .filter((c) => c.status === "deficit")
    .map((c) => ({
      slot: c.slot,
      operatorId: resolveSlotOperatorId(squad, c.slot, c.operatorId),
      actualEff: c.actualEff,
      requiredEff: c.requiredEff,
      marginPctPoints: c.marginPctPoints,
    }));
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
