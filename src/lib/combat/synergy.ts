import {
  ELEMENT_LABELS,
  formatSpBars,
  getCombatOperator,
  resolveInterpolatedTriggerHint,
  SP_NATURAL_REGEN_PER_SEC,
} from "./catalog";
import type {
  BuffCoverageSpan,
  CombatElement,
  CueInstructionReport,
  OperatorPanelReport,
  SlotLoadoutState,
  TierSolutionReport,
} from "./types";

export interface SynergyTriggerEdge {
  fromSlot: number;
  fromName: string;
  toSlot: number;
  toName: string;
  reason: string;
  sourceAction: string;
  castCount: number;
  isSelfTrigger: boolean;
}

export interface SynergyUnmetTrigger {
  slot: number;
  operatorName: string;
  kind: "idle_slot" | "missing_prereq" | "unused_prompt" | "reactive_hit";
  reason: string;
}

export interface SynergyBuffCoverageItem {
  key: string;
  label: string;
  category: string;
  ownerSlot: number | null;
  ownerName: string | null;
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
  operatorName: string;
  element: CombatElement;
  roleLabel: string;
  activeStance: string | null;
  slot0CdReduceSec: number;
  battleCasts: number;
  comboCasts: number;
  ultCasts: number;
  comboStatus: "active" | "reactive_hit" | "unmet" | "idle";
  triggerHint: string;
  triggeredBy: string[];
  triggersOthers: string[];
}

export interface SquadSynergyReport {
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

interface PromptOpening {
  slot: number;
  operatorName: string;
  reason: string;
  openedElapsedMs: number;
  controllerSlot: number;
}

function clamp(min: number, max: number, value: number): number {
  return Math.max(min, Math.min(max, value));
}

function cleanTriggerHint(raw: string): string {
  const cleaned = raw
    .replace(/\{trigger_hp_ratio:0%\}/g, "阈值")
    .replace(/\{count:0\}/g, "指定")
    .replace(/\{[^{}]+\}/g, "")
    .replace(/\u00b7/g, " ")
    .trim();
  return cleaned || "满足队伍附着、异常或破防前置条件后触发。";
}

function isReactiveHitHint(hint: string): boolean {
  return hint.includes("受到攻击") || hint.includes("敌人开始蓄力");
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
      return cue.shortLabel || cue.actionLabel;
  }
}

/**
 * Separates true team-facing synergy effects (enemy vuln/shred, team amps, fields, pools, team auras)
 * from personal equipment/weapon self-passives so personal gear never inflates squad synergy.
 */
function isTeamSynergyBuffSpan(
  sp: BuffCoverageSpan,
  idleSlots: ReadonlySet<number>
): boolean {
  if (sp.ownerSlot != null && idleSlots.has(sp.ownerSlot)) {
    return false;
  }
  if (sp.label.includes("自身")) {
    return false;
  }
  if (
    sp.category === "vuln" ||
    sp.category === "shred" ||
    sp.category === "field" ||
    sp.category === "pool" ||
    sp.category === "amp"
  ) {
    return true;
  }
  if (sp.key.startsWith("suit_")) {
    return (
      sp.key.startsWith("suit_changxi") ||
      sp.key.startsWith("suit_tuohuang") ||
      sp.key.startsWith("suit_heal") ||
      sp.label.includes("队友") ||
      sp.label.includes("全队")
    );
  }
  if (sp.key.startsWith("wpn_")) {
    return (
      sp.key.includes("team") ||
      sp.label.includes("队友") ||
      sp.label.includes("全队")
    );
  }
  return true;
}

function extractPromptOpenings(solution: TierSolutionReport): PromptOpening[] {
  const openings: PromptOpening[] = [];
  const prevBySlot = new Map<number, { remainSec: number; reason: string }>();

  for (const kf of solution.multiLane.hudKeyframes) {
    const curSlots = new Set<number>();
    for (const p of kf.prompts) {
      curSlots.add(p.slot);
      const prev = prevBySlot.get(p.slot);
      const isFresh =
        !prev ||
        prev.reason !== p.reason ||
        p.remainSec > prev.remainSec + 0.18;
      if (isFresh) {
        openings.push({
          slot: p.slot,
          operatorName: p.operatorName,
          reason: p.reason,
          openedElapsedMs: kf.elapsedMs,
          controllerSlot: kf.controllerSlot,
        });
      }
      prevBySlot.set(p.slot, { remainSec: p.remainSec, reason: p.reason });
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
  squad: readonly SlotLoadoutState[],
  solution: TierSolutionReport
): {
  fromSlot: number;
  fromName: string;
  sourceAction: string;
  reason: string;
  hasRuntimePromptReason: boolean;
} {
  const hasRuntimePromptReason = Boolean(opening?.reason);
  const catOp = getCombatOperator(comboCue.operatorId || comboCue.operatorName);
  const activeStance = solution.panels.find(
    (p) => p.operatorName === comboCue.operatorName
  )?.activeStance;
  const fallbackTrigger = resolveInterpolatedTriggerHint(catOp, undefined, activeStance);
  const reason = (opening?.reason || fallbackTrigger).replace(/\u00b7/g, " ");
  const openMs = opening?.openedElapsedMs ?? comboCue.pressElapsedMs;
  const ctrlSlot = opening?.controllerSlot ?? solution.mainControlSlot;
  const ctrlName =
    squad[ctrlSlot]?.operatorName || solution.mainControlOperator;

  if (
    reason.includes("重击") ||
    reason.includes("处决") ||
    reason.includes("终结一击")
  ) {
    return {
      fromSlot: ctrlSlot,
      fromName: ctrlName,
      sourceAction: "重击",
      reason,
      hasRuntimePromptReason,
    };
  }

  if (reason.includes("连携") && !reason.includes("触发")) {
    const priorCombo = [...solution.cues]
      .reverse()
      .find(
        (c) =>
          c.programIndex < comboCue.programIndex &&
          c.action === "combo" &&
          c.slot !== comboCue.slot &&
          !c.blockedReason
      );
    if (priorCombo) {
      return {
        fromSlot: priorCombo.slot,
        fromName: priorCombo.operatorName,
        sourceAction: "连携",
        reason,
        hasRuntimePromptReason,
      };
    }
  }

  const hitsNear = solution.multiLane.hits.filter(
    (h) => h.elapsedMs <= openMs + 40 && openMs - h.elapsedMs <= 550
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
      fromName: chosen.operatorName,
      sourceAction: matchedCue
        ? shortActionLabel(matchedCue)
        : chosen.label.includes("重击")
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
      comboCue.pressElapsedMs - c.pressElapsedMs <= 4500
  );
  if (priorCues.length > 0) {
    const nonSelf = priorCues.filter((c) => c.slot !== comboCue.slot);
    const chosen =
      nonSelf.length > 0
        ? nonSelf[nonSelf.length - 1]
        : priorCues[priorCues.length - 1];
    return {
      fromSlot: chosen.slot,
      fromName: chosen.operatorName,
      sourceAction: shortActionLabel(chosen),
      reason,
      hasRuntimePromptReason,
    };
  }

  return {
    fromSlot: comboCue.slot,
    fromName: comboCue.operatorName,
    sourceAction: "自身机制",
    reason,
    hasRuntimePromptReason,
  };
}

/**
 * Computes real-engine-grounded squad synergy logic, directed combo trigger chains,
 * team buff/reaction coverage, bottleneck diagnostics, and strictly calibrated
 * 4-dimension compatibility score (0..100).
 */
export function analyzeSquadSynergy(
  squad: readonly SlotLoadoutState[],
  solution: TierSolutionReport
): SquadSynergyReport {
  const openings = extractPromptOpenings(solution);
  const openingCountBySlot = new Map<number, number>();
  for (const op of openings) {
    openingCountBySlot.set(op.slot, (openingCountBySlot.get(op.slot) ?? 0) + 1);
  }

  // 1. Build merged runtime directed trigger edges from simulated combo casts.
  const edgeMap = new Map<
    string,
    SynergyTriggerEdge & { hasRuntimePromptReason: boolean }
  >();
  for (const cue of solution.cues) {
    if (cue.action !== "combo" || cue.blockedReason) continue;
    let matchedOpening: PromptOpening | undefined;
    for (let i = openings.length - 1; i >= 0; i -= 1) {
      const cand = openings[i];
      if (cand.slot === cue.slot && cand.openedElapsedMs <= cue.pressElapsedMs + 40) {
        matchedOpening = cand;
        break;
      }
    }

    const src = resolveTriggerSource(cue, matchedOpening, squad, solution);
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
        fromName: src.fromName,
        toSlot: cue.slot,
        toName: cue.operatorName,
        reason: src.reason,
        sourceAction: src.sourceAction,
        castCount: 1,
        isSelfTrigger: src.fromSlot === cue.slot,
        hasRuntimePromptReason: src.hasRuntimePromptReason,
      });
    }
  }

  const edges: SynergyTriggerEdge[] = [...edgeMap.values()]
    .map(({ hasRuntimePromptReason: _omit, ...edge }) => edge)
    .sort(
      (a, b) =>
        b.castCount - a.castCount ||
        a.fromSlot - b.fromSlot ||
        a.toSlot - b.toSlot
    );

  // 2. Per-operator participation, idle-slot detection & unmet triggers.
  const panelBySlot = new Map<number, OperatorPanelReport>();
  for (const p of solution.panels) {
    const idx = squad.findIndex((s) => s.operatorName === p.operatorName);
    if (idx >= 0) panelBySlot.set(idx, p);
  }
  const roleBySlot = new Map<number, string>();
  for (const r of solution.resolvedRoles) {
    roleBySlot.set(
      r.slot,
      r.resolved === "primary_core"
        ? "主C"
        : r.resolved === "sub_core"
          ? "副C"
          : "辅助"
    );
  }
  const contribBySlot = new Map(
    solution.byOperator.map((row) => [row.slot, row] as const)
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
  let totalSkillCastsAll = 0;

  for (let slot = 0; slot < squad.length; slot += 1) {
    const s = squad[slot];
    if (!s.operatorName) continue;
    totalSlots += 1;

    const catOp = getCombatOperator(s.operatorId || s.operatorName);
    const contrib = contribBySlot.get(slot);
    const panel = panelBySlot.get(slot);
    const hint = catOp
      ? resolveInterpolatedTriggerHint(catOp, undefined, panel?.activeStance)
      : cleanTriggerHint("");
    const reactiveOnly = isReactiveHitHint(hint);
    const isMain = slot === solution.mainControlSlot;

    const battleCasts = contrib?.battleCasts ?? 0;
    const comboCasts = contrib?.comboCasts ?? 0;
    const ultCasts = contrib?.ultCasts ?? 0;
    const totalSkillCasts = battleCasts + comboCasts + ultCasts;
    const isIdle = totalSkillCasts === 0 && !isMain;

    totalSkillCastsAll += totalSkillCasts;
    if (ultCasts > 0) slotsWithUlt += 1;
    totalUlts += ultCasts;

    if (isIdle) {
      idleSlots.add(slot);
    } else {
      activeNonIdleSlots += 1;
    }

    if (!reactiveOnly) {
      eligibleComboSlots += 1;
      if (comboCasts > 0) triggeredEligibleSlots += 1;
    }

    let comboStatus: SynergyOperatorLoopItem["comboStatus"] = "active";
    if (isIdle) {
      comboStatus = "idle";
      unmetTriggers.push({
        slot,
        operatorName: s.operatorName,
        kind: "idle_slot",
        reason: `整轮 0 战技 / 0 连携 / 0 终结（未参与循环）。连携条件：${hint}`,
      });
    } else if (comboCasts === 0) {
      if (reactiveOnly) {
        comboStatus = "reactive_hit";
        unmetTriggers.push({
          slot,
          operatorName: s.operatorName,
          kind: "reactive_hit",
          reason: `${hint}（标准测伤木桩不主动攻击，默认 0 次触发）`,
        });
      } else {
        comboStatus = "unmet";
        const openedCount = openingCountBySlot.get(slot) ?? 0;
        unmetTriggers.push({
          slot,
          operatorName: s.operatorName,
          kind: openedCount > 0 ? "unused_prompt" : "missing_prereq",
          reason:
            openedCount > 0
              ? `轴内曾亮起 ${openedCount} 次连携窗口，但受当前排轴节奏或收益权衡未编入`
              : hint,
        });
      }
    }

    const triggeredBy = [
      ...new Set(
        edges
          .filter((e) => e.toSlot === slot)
          .map((e) => (e.isSelfTrigger ? "自身" : e.fromName))
      ),
    ];
    const triggersOthers = [
      ...new Set(
        edges
          .filter((e) => e.fromSlot === slot && !e.isSelfTrigger)
          .map((e) => e.toName)
      ),
    ];

    operatorLoops.push({
      slot,
      operatorName: s.operatorName,
      element: catOp?.element ?? "Physical",
      roleLabel: roleBySlot.get(slot) ?? "成员",
      activeStance: panel?.activeStance ?? null,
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

  // 3. Aggregate ONLY genuine team synergy buff / vuln / shred / field / pool coverage.
  const combatMs = Math.max(1, solution.combatMs);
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
    const cleanLabel = sp.label.replace(/\u00b7/g, " ");
    const groupKey = `${sp.ownerSlot ?? "team"}::${cleanLabel}::${sp.category}`;
    const existing = buffGroupMap.get(groupKey);
    if (existing) {
      existing.intervals.push([sp.startCombatMs, sp.endCombatMs]);
      if (sp.valueLabel && sp.valueLabel.length > existing.valueLabel.length) {
        existing.valueLabel = sp.valueLabel;
      }
    } else {
      buffGroupMap.set(groupKey, {
        label: cleanLabel,
        category: sp.category,
        ownerSlot: sp.ownerSlot,
        element: sp.element,
        valueLabel: sp.valueLabel,
        intervals: [[sp.startCombatMs, sp.endCombatMs]],
      });
    }
  }

  const buffCoverage: SynergyBuffCoverageItem[] = [...buffGroupMap.entries()]
    .map(([key, g]) => {
      const coveredMs = mergeIntervalsMs(g.intervals);
      const uptimePct = Math.min(100, (coveredMs / combatMs) * 100);
      return {
        key,
        label: g.label,
        category: g.category,
        ownerSlot: g.ownerSlot,
        ownerName:
          g.ownerSlot != null ? (squad[g.ownerSlot]?.operatorName ?? null) : null,
        element: g.element,
        valueLabel: g.valueLabel,
        uptimePct,
      };
    })
    .filter((b) => b.uptimePct >= 1)
    .sort((a, b) => b.uptimePct - a.uptimePct);

  // 4. Real bottleneck & synergy diagnostics.
  const diagnostics: SynergyDiagnosticItem[] = [];

  for (const loop of operatorLoops) {
    if (loop.comboStatus === "idle") {
      diagnostics.push({
        severity: "warn",
        title: `0${loop.slot + 1} ${loop.operatorName} 全程未出手（挂机占格）`,
        detail: `本轮 0 战技 / 0 连携 / 0 终结，与当前队伍机制脱节。建议更换可与队伍互相触发连携或提供团队增益的干员。`,
      });
    }
  }

  for (const loop of operatorLoops) {
    if (loop.slot0CdReduceSec > 0 && squad[0]?.operatorName && !idleSlots.has(loop.slot)) {
      diagnostics.push({
        severity: "ok",
        title: `01 号位联动生效（${squad[0].operatorName}）`,
        detail: `${loop.operatorName} 与 01 号位 ${squad[0].operatorName} 联动，冷却缩减 ${loop.slot0CdReduceSec.toFixed(1)}s。`,
      });
    }
  }

  const deficitCharges = solution.chargeBySlot.filter(
    (c) => c.status === "deficit"
  );
  for (const c of deficitCharges) {
    diagnostics.push({
      severity: "warn",
      title: `${c.operatorName} 终结技充能存在缺口`,
      detail: `当前充能 ${(c.actualEff * 100).toFixed(1)}%，本轴需求 ${(
        c.requiredEff * 100
      ).toFixed(1)}%（差 ${Math.abs(c.marginPctPoints).toFixed(1)}%）。`,
    });
  }

  const battleInflictElems = new Set<CombatElement>();
  for (const s of squad) {
    const catOp = getCombatOperator(s.operatorId || s.operatorName);
    if (!catOp) continue;
    for (const tag of catOp.skills.battle.tags) {
      if (tag === "fireinflict") battleInflictElems.add("Fire");
      if (tag === "crystinflict") battleInflictElems.add("Cryst");
      if (tag === "pulseinflict") battleInflictElems.add("Pulse");
      if (tag === "naturalinflict") battleInflictElems.add("Natural");
    }
  }
  const activeUnmetTriggers = unmetTriggers.filter(
    (u) => u.kind === "missing_prereq" || u.kind === "unused_prompt"
  );
  if (
    battleInflictElems.size >= 3 &&
    (activeUnmetTriggers.length > 0 || idleSlots.size > 0)
  ) {
    diagnostics.push({
      severity: "warn",
      title: "多属性法术附着竞争",
      detail: `队伍战技同时包含 ${[...battleInflictElems]
        .map((e) => ELEMENT_LABELS[e])
        .join(" / ")} ${battleInflictElems.size} 种法术附着，容易互相消耗附着层数。`,
    });
  }

  if (solution.spOverflowTotal >= 80) {
    diagnostics.push({
      severity: "info",
      title: `存在 ${formatSpBars(solution.spOverflowTotal)} 技力溢出`,
      detail: "循环中技力达到上限后仍有富余，可考虑增加输出位战技频次或切换更激进的挡位。",
    });
  }

  const seenIssueTitles = new Set<string>();
  for (const issue of solution.issues) {
    if (issue.severity === "info" || seenIssueTitles.has(issue.title)) continue;
    seenIssueTitles.add(issue.title);
    diagnostics.push({
      severity: "warn",
      title: issue.title,
      detail: issue.detail,
    });
    if (diagnostics.length >= 6) break;
  }

  // 5. Zero-free-baseline, strictly calibrated 4-dimension scoring (0..100).
  const denomSlots = Math.max(1, totalSlots);
  const idleSlotCount = idleSlots.size;
  const activeRatio = activeNonIdleSlots / denomSlots;
  const comboCoverageRatio =
    eligibleComboSlots > 0 ? triggeredEligibleSlots / eligibleComboSlots : 1;

  const crossPairs = new Set<string>();
  let crossTeamComboCasts = 0;
  for (const e of edges) {
    if (!e.isSelfTrigger) {
      crossPairs.add(`${e.fromSlot}->${e.toSlot}`);
      crossTeamComboCasts += e.castCount;
    }
  }
  const distinctCrossPairs = crossPairs.size;

  // Dimension 1: Participation & Mutual Combo Chaining (max 30)
  const partPts = Math.round(Math.pow(activeRatio, 3) * 10);
  const comboCovPts = Math.round(Math.pow(comboCoverageRatio, 2) * 10);
  const crossPts =
    Math.min(5, Math.round(distinctCrossPairs * 1.25)) +
    Math.min(5, Math.round(crossTeamComboCasts * 0.5));
  const dimCombo = clamp(0, 30, partPts + comboCovPts + crossPts);

  // Dimension 2: Real Team Synergy Coverage & Roster Coherence (max 25)
  const buffOwners = new Set(
    buffCoverage.map((b) => b.ownerSlot).filter((s): s is number => s != null)
  );
  const contributingSlots = new Set<number>([...buffOwners]);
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
    0
  );
  const reactionAndTrueShare =
    solution.totalDamage > 0
      ? solution.byOperator.reduce(
          (acc, r) => acc + r.reactionDamage + r.trueDamage,
          0
        ) / solution.totalDamage
      : 0;
  const errorIssueCount = solution.issues.filter(
    (i) => i.severity === "error"
  ).length;
  const mechPts =
    reactionAndTrueShare >= 0.12
      ? 5
      : reactionAndTrueShare >= 0.05
        ? 3
        : distinctCrossPairs >= 3
          ? 3
          : reactionAndTrueShare > 0
            ? 2
            : 1;
  const multiElemPenalty =
    battleInflictElems.size >= 3 &&
    (activeUnmetTriggers.length > 0 || idleSlotCount > 0)
      ? 3
      : 0;
  const rawCoherence =
    Math.min(12, Math.round(uptimeWeightedBuffs * 2.0)) +
    Math.round(Math.pow(contributingSlots.size / denomSlots, 2.2) * 8) +
    mechPts -
    activeUnmetTriggers.length * 4 -
    errorIssueCount * 5 -
    multiElemPenalty;
  const dimCoherence = clamp(0, 25, rawCoherence);

  // Dimension 3: SP Economy & Rotation Cadence (max 20, zero free baseline)
  const durSec = combatMs / 1000;
  const naturalRegen = durSec * SP_NATURAL_REGEN_PER_SEC;
  const activeRecovery = Math.max(0, solution.spRecoveredTotal - naturalRegen);
  const refundRatio =
    solution.spConsumedTotal > 0 ? activeRecovery / solution.spConsumedTotal : 0;
  const refundPts = Math.min(10, Math.round(refundRatio * 32));
  const castsPer10s = totalSkillCastsAll / Math.max(1, durSec / 10);
  const cadencePts = clamp(0, 10, Math.round((castsPer10s - 1.5) * 2.7));
  const overflowPenalty = Math.min(6, Math.floor(solution.spOverflowTotal / 55));
  const dimSp = clamp(0, 20, refundPts + cadencePts - overflowPenalty);

  // Dimension 4: Ultimate Participation & Charge Threshold Alignment (max 25)
  const ultPartPts = Math.round(Math.pow(slotsWithUlt / denomSlots, 1.8) * 13);
  let marginPts = slotsWithUlt === 0 ? 0 : 12;
  for (const c of solution.chargeBySlot) {
    if (c.status === "deficit") {
      marginPts -= Math.min(7, 3 + Math.ceil(Math.abs(c.marginPctPoints) / 8));
    } else if (c.status === "tight") {
      marginPts -= 1;
    }
  }
  const dimCharge = clamp(0, 25, ultPartPts + Math.max(0, marginPts));

  // Multiplicative roster-integrity scaling & hard structural caps
  const rawTotal = dimCombo + dimCoherence + dimSp + dimCharge;
  let compatibilityScore = clamp(0, 100, rawTotal);
  const penaltyNotes: string[] = [];

  if (idleSlotCount >= 1) {
    compatibilityScore = Math.round(compatibilityScore * activeRatio);
    const cap = Math.max(15, 54 - (idleSlotCount - 1) * 20);
    compatibilityScore = Math.min(compatibilityScore, cap);
    penaltyNotes.push(
      `含 ${idleSlotCount} 名全程挂机干员，总分按编队完整度 ${activeNonIdleSlots}/${denomSlots} 折算且封顶 ${cap} 分`
    );
  } else if (activeUnmetTriggers.length >= 1) {
    const cap = Math.max(25, 74 - (activeUnmetTriggers.length - 1) * 12);
    if (compatibilityScore > cap) {
      compatibilityScore = cap;
      penaltyNotes.push(
        `存在 ${activeUnmetTriggers.length} 名干员连携未触发，适配度封顶 ${cap} 分`
      );
    }
  }

  if (deficitCharges.length >= 1 && compatibilityScore > 78) {
    compatibilityScore = 78;
    penaltyNotes.push("存在终结技充能缺口，适配度封顶 78 分");
  }

  const totalComboCasts = operatorLoops.reduce((acc, o) => acc + o.comboCasts, 0);
  const dimensionScores: SynergyDimensionScore[] = [
    {
      key: "combo",
      label: "连携与参与",
      score: dimCombo,
      max: 30,
      note:
        idleSlotCount > 0
          ? `${activeNonIdleSlots}/${denomSlots} 人参战 / ${idleSlotCount} 人挂机`
          : `${triggeredEligibleSlots}/${Math.max(1, eligibleComboSlots)} 人连携 / 共 ${totalComboCasts} 次`,
    },
    {
      key: "coherence",
      label: "团队增益",
      score: dimCoherence,
      max: 25,
      note: `${buffCoverage.length} 项团队增益/脆弱`,
    },
    {
      key: "sp",
      label: "技力回转",
      score: dimSp,
      max: 20,
      note:
        activeRecovery >= 10
          ? `主动回技 ${formatSpBars(activeRecovery)}`
          : `耗技 ${formatSpBars(solution.spConsumedTotal)}`,
    },
    {
      key: "charge",
      label: "充能与大招",
      score: dimCharge,
      max: 25,
      note:
        deficitCharges.length > 0
          ? `${deficitCharges.length} 人充能缺口`
          : `${slotsWithUlt}/${denomSlots} 人开终结（共 ${totalUlts} 次）`,
    },
  ];

  const verdictLabel =
    compatibilityScore >= 85
      ? "配队极佳"
      : compatibilityScore >= 72
        ? "配合顺畅"
        : compatibilityScore >= 55
          ? "略有短板"
          : "配合断层";

  const verdictTone: SquadSynergyReport["verdictTone"] =
    compatibilityScore >= 85
      ? "ok"
      : compatibilityScore >= 72
        ? "accent"
        : compatibilityScore >= 55
          ? "warn"
          : "danger";

  const idleNames = operatorLoops
    .filter((o) => o.comboStatus === "idle")
    .map((o) => o.operatorName);
  const summary =
    idleNames.length > 0
      ? `${idleNames.join("、")} 全程 0 次技能出手且未参与联动（存在挂机占格），建议更换同体系干员。`
      : activeUnmetTriggers.length > 0
        ? `${activeUnmetTriggers
            .map((u) => u.operatorName)
            .join("、")} 连携未在当前轴触发，建议检查前置附着或替换站位。`
        : deficitCharges.length > 0
          ? `连携可以正常衔接，但 ${deficitCharges
              .map((c) => c.operatorName)
              .join("、")} 终结技充能不足。`
          : compatibilityScore >= 85
            ? `全员参战，${edges.length} 条连携触发顺畅，团队增益、技力回转与终结技循环均达标。`
            : `全员可正常运行，但在跨干员连携、技力回转或终结技参与度上仍有提升空间。`;

  return {
    compatibilityScore,
    verdictLabel,
    verdictTone,
    summary,
    penaltyNote: penaltyNotes.length > 0 ? penaltyNotes.join("；") : undefined,
    dimensionScores,
    edges,
    unmetTriggers,
    buffCoverage,
    diagnostics,
    operatorLoops,
  };
}
