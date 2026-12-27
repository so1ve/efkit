import type {
  CueInstructionReport,
  ScenarioMode,
  TierSolutionReport,
} from "#lib/domains/combat/api.gen";
import {
  ACTION_KIND_SHORT_LABELS,
  isFinalStrikeComboTrigger,
  resolveOperatorName,
} from "./combat-core";
import { formatCueActionLabel } from "./combat-keys";

export interface PlaybookRuleItem {
  readonly key: "controller" | "sp" | "combo" | "burst";
  readonly label: string;
  readonly summary: string;
}

function shortMoveLabel(cue: CueInstructionReport): string {
  const formatted = formatCueActionLabel(
    cue.operatorId,
    cue.action,
    cue.actionKey,
    cue.variantKey,
  );
  return formatted.shortLabel || ACTION_KIND_SHORT_LABELS[cue.action] || "战技";
}

function buildControllerRule(
  solution: TierSolutionReport,
  scenario: ScenarioMode,
  executed: readonly CueInstructionReport[],
): string {
  const mainName =
    resolveOperatorName(solution.mainControlOperatorId) ||
    resolveOperatorName(solution.resolvedRoles[0]?.operatorId);
  const roleBySlot = new Map(solution.resolvedRoles.map((r) => [r.slot, r]));

  const usesHeavyTrigger = executed.some((cue) => {
    if (cue.action === "combo") {
      const trig =
        cue.linkage?.kind === "combo_from_trigger"
          ? cue.linkage.trigger
          : roleBySlot.get(cue.slot)?.comboTrigger;
      if (trig && isFinalStrikeComboTrigger(trig)) return true;
    }
    const reason = cue.waitBefore?.reason;
    if (!reason) return false;
    if (reason.kind === "final_strike_unlock") return true;
    return reason.kind === "combo_trigger" && (cue.waitBefore?.finalStrikes ?? 0) > 0;
  });

  const takeoverNames: string[] = [];
  let mainHasEnhancedStance = false;
  for (const cue of executed) {
    const op = cue.playerOp;
    const isStance = op?.kind === "enhanced_basic_stance";
    if (cue.slot === solution.mainControlSlot) {
      if (isStance) mainHasEnhancedStance = true;
      continue;
    }
    const switchesToSlot =
      cue.action === "switch_controller" ||
      (op?.kind === "enhanced_basic_stance" &&
        (op.takesForcedControl || cue.controllerSlotAfter === cue.slot));
    if (switchesToSlot) {
      const name = resolveOperatorName(cue.operatorId);
      if (name && !takeoverNames.includes(name)) takeoverNames.push(name);
    }
  }

  const needsSpRegen =
    scenario !== "hot_burst" ||
    executed.some((c) => c.waitBefore?.reason.kind === "sp_regen");

  const parts: string[] = [];
  if (usesHeavyTrigger) {
    parts.push(
      needsSpRegen
        ? `${mainName} 驻场普攻打重击（回技力 + 触发连携）`
        : `${mainName} 驻场普攻打重击触发连携`,
    );
  } else if (needsSpRegen || takeoverNames.length === 0) {
    parts.push(
      needsSpRegen ? `${mainName} 驻场普攻回技力` : `${mainName} 驻场主控起手`,
    );
  }

  if (takeoverNames.length > 0) {
    parts.push(`爆发期切 ${takeoverNames.join("、")} 驻场输出`);
  } else if (mainHasEnhancedStance) {
    parts.push("大招期保持驻场打满强化攻击");
  }

  if (executed.some((c) => c.action === "pickup")) {
    parts.push("顺路走位拾取场上掉落物");
  }

  return parts.join("；");
}

function buildSpRule(
  solution: TierSolutionReport,
  scenario: ScenarioMode,
  executed: readonly CueInstructionReport[],
): string | null {
  const occupiedSlots = solution.resolvedRoles;
  if (occupiedSlots.length <= 1) {
    return null;
  }

  const totalSpCastsBySlot = new Map<number, number>();
  const totalSpSumBySlot = new Map<number, number>();
  const openerSpCastsBySlot = new Map<number, number>();
  const loopSpCastsBySlot = new Map<number, number>();
  const loopSpSumBySlot = new Map<number, number>();
  let totalPaidCasts = 0;

  for (const cue of executed) {
    if (cue.spCost <= 0.05) continue;
    totalPaidCasts += 1;
    totalSpCastsBySlot.set(cue.slot, (totalSpCastsBySlot.get(cue.slot) ?? 0) + 1);
    totalSpSumBySlot.set(cue.slot, (totalSpSumBySlot.get(cue.slot) ?? 0) + cue.spCost);
    if (cue.section === "opener") {
      openerSpCastsBySlot.set(cue.slot, (openerSpCastsBySlot.get(cue.slot) ?? 0) + 1);
    } else if (cue.section === "charge_loop" || cue.section === "charge_tail") {
      loopSpCastsBySlot.set(cue.slot, (loopSpCastsBySlot.get(cue.slot) ?? 0) + 1);
      loopSpSumBySlot.set(cue.slot, (loopSpSumBySlot.get(cue.slot) ?? 0) + cue.spCost);
    }
  }

  const zeroSpNames = occupiedSlots
    .filter((r) => (totalSpCastsBySlot.get(r.slot) ?? 0) === 0)
    .map((r) => resolveOperatorName(r.operatorId))
    .filter(Boolean);

  if (scenario === "hot_burst") {
    const burstSpenders = occupiedSlots
      .filter((r) => (totalSpCastsBySlot.get(r.slot) ?? 0) > 0)
      .sort((a, b) => (totalSpCastsBySlot.get(b.slot) ?? 0) - (totalSpCastsBySlot.get(a.slot) ?? 0))
      .map((r) => resolveOperatorName(r.operatorId))
      .filter(Boolean);
    if (burstSpenders.length === 0) {
      return "零耗技爆发，直接施放终结技与触发连携";
    }
    const base = `技力优先给 ${burstSpenders.join("、")}`;
    return zeroSpNames.length > 0
      ? `${base}；${zeroSpNames.join("、")} 省技力不按战技`
      : base;
  }

  const hasAnyUlt = executed.some(
    (c) => c.action === "ultimate" || c.action === "ultimate_p2",
  );
  const chargeSec = solution.sections.find((s) => s.kind === "charge_loop");
  const isIsomorphicMultiRound =
    Boolean(chargeSec) &&
    (chargeSec?.repeatCount ?? 0) > 1 &&
    !chargeSec?.hasTailVariation;
  const templateSet = isIsomorphicMultiRound
    ? new Set(chargeSec!.templateProgramIndices)
    : null;
  const perRoundCastsBySlot = new Map<number, number>();
  if (templateSet) {
    for (const cue of executed) {
      if (cue.spCost > 0.05 && templateSet.has(cue.programIndex)) {
        perRoundCastsBySlot.set(cue.slot, (perRoundCastsBySlot.get(cue.slot) ?? 0) + 1);
      }
    }
  }

  const isOneTimeOpenerSlot = (slot: number): boolean => {
    const totalCasts = totalSpCastsBySlot.get(slot) ?? 0;
    if (totalCasts === 0) return false;
    const totalSum = totalSpSumBySlot.get(slot) ?? 0;
    const openerCasts = openerSpCastsBySlot.get(slot) ?? 0;
    const loopCasts = loopSpCastsBySlot.get(slot) ?? 0;
    return (
      (openerCasts > 0 && loopCasts === 0) ||
      (totalCasts === 1 && totalSum <= 30.05 && totalPaidCasts >= 3)
    );
  };

  const parts: string[] = [];
  const openerOnlySlots = occupiedSlots.filter((r) => isOneTimeOpenerSlot(r.slot));
  if (openerOnlySlots.length > 0) {
    const singleOpenerNames: string[] = [];
    for (const r of openerOnlySlots) {
      const name = resolveOperatorName(r.operatorId);
      if (!name) continue;
      const cnt = totalSpCastsBySlot.get(r.slot) ?? 1;
      if (cnt === 1) singleOpenerNames.push(name);
      else parts.push(`${name}开局${cnt}次战技`);
    }
    if (singleOpenerNames.length > 0) {
      parts.unshift(`${singleOpenerNames.join("、")}开局1次战技`);
    }
  }

  const activeLoopSlots = occupiedSlots
    .filter((r) => (loopSpCastsBySlot.get(r.slot) ?? 0) > 0 && !isOneTimeOpenerSlot(r.slot))
    .sort((a, b) => (loopSpSumBySlot.get(b.slot) ?? 0) - (loopSpSumBySlot.get(a.slot) ?? 0));

  if (activeLoopSlots.length > 0) {
    const spenderTokens = activeLoopSlots.map((r) => {
      const name = resolveOperatorName(r.operatorId);
      const perRound = perRoundCastsBySlot.get(r.slot) ?? 0;
      return perRound > 1 ? `${name}(每轮${perRound}次)` : name;
    });
    const verb = hasAnyUlt ? "主耗技回能" : "主耗技输出";
    parts.push(`${spenderTokens.join("、")} ${verb}`);
  } else {
    const fallbackSpenders = occupiedSlots
      .filter(
        (r) =>
          (totalSpCastsBySlot.get(r.slot) ?? 0) > 0 && !isOneTimeOpenerSlot(r.slot),
      )
      .map((r) => resolveOperatorName(r.operatorId))
      .filter(Boolean);
    if (fallbackSpenders.length > 0) {
      parts.push(`技力留给 ${fallbackSpenders.join("、")}`);
    }
  }

  if (zeroSpNames.length > 0) {
    parts.push(`${zeroSpNames.join("、")} 省技力不按战技`);
  }

  return parts.join("；") || "按轴顺序消耗共享技力";
}

function buildComboRule(
  solution: TierSolutionReport,
  executed: readonly CueInstructionReport[],
): string | null {
  const comboCues = executed.filter((c) => c.action === "combo");
  if (comboCues.length === 0 && solution.resolvedRoles.length <= 1) {
    return null;
  }
  if (comboCues.length === 0) {
    return "本轴无需等待连携触发，按序施放主动技能即可";
  }

  const notes: string[] = ["连携亮E即点"];

  // Detect consistent simultaneous combo ordering (`triggerEventSeq` shared by adjacent combos)
  const pairCounts = new Map<string, { first: string; second: string; count: number }>();
  const reversedPairs = new Set<string>();
  for (let i = 1; i < executed.length; i++) {
    const prev = executed[i - 1]!;
    const curr = executed[i]!;
    if (
      prev.action === "combo" &&
      curr.action === "combo" &&
      prev.slot !== curr.slot &&
      prev.linkage?.kind === "combo_from_trigger" &&
      curr.linkage?.kind === "combo_from_trigger" &&
      prev.linkage.triggerEventSeq > 0 &&
      prev.linkage.triggerEventSeq === curr.linkage.triggerEventSeq
    ) {
      const fwdKey = `${prev.operatorId}>${curr.operatorId}`;
      const revKey = `${curr.operatorId}>${prev.operatorId}`;
      if (pairCounts.has(revKey)) {
        reversedPairs.add(fwdKey);
        reversedPairs.add(revKey);
      }
      const entry = pairCounts.get(fwdKey);
      if (entry) entry.count += 1;
      else pairCounts.set(fwdKey, { first: prev.operatorId, second: curr.operatorId, count: 1 });
    }
  }
  const consistentPairs = [...pairCounts.entries()]
    .filter(([key]) => !reversedPairs.has(key))
    .sort((a, b) => b[1].count - a[1].count)
    .slice(0, 2);
  if (consistentPairs.length > 0) {
    const orderText = consistentPairs
      .map(([, p]) => `先${resolveOperatorName(p.first)}后${resolveOperatorName(p.second)}`)
      .join("、");
    notes.push(`同亮${orderText}`);
  }

  // Detect immediate 0-SP derived follow-ups genuinely linked to a Combo
  const cueByProgramIdx = new Map(executed.map((c) => [c.programIndex, c]));
  const derivedChains: string[] = [];
  for (let i = 1; i < executed.length; i++) {
    const prev = executed[i - 1]!;
    const curr = executed[i]!;
    if (
      curr.spCost <= 0.05 &&
      curr.action !== "ultimate" &&
      curr.action !== "ultimate_p2" &&
      curr.linkage?.kind === "derived_follow_up"
    ) {
      const parentIdx = curr.linkage.parentProgramIndex;
      const parent =
        parentIdx != null
          ? cueByProgramIdx.get(parentIdx)
          : prev.slot === curr.slot
            ? prev
            : undefined;
      if (
        parent &&
        parent.slot === curr.slot &&
        !MICRO_TOGGLE_FORMS.has(curr.formId) &&
        !MICRO_TOGGLE_FORMS.has(parent.formId) &&
        (parent.action === "combo" || curr.action === "combo")
      ) {
        const op = resolveOperatorName(curr.operatorId);
        const token = `${op}${shortMoveLabel(parent)}接${shortMoveLabel(curr)}`;
        if (!derivedChains.includes(token)) derivedChains.push(token);
      }
    }
  }
  if (derivedChains.length > 0) {
    notes.push(derivedChains.slice(0, 2).join("、"));
  }

  return notes.join("；");
}

const MICRO_TOGGLE_FORMS = new Set([
  "si_ink_open",
  "si_ink_close",
  "liino_cancel",
]);

function isStanceWindowBattle(cue: CueInstructionReport): boolean {
  if (cue.action !== "battle") return false;
  return (
    cue.activeStanceOwnerSlot === cue.slot ||
    cue.actionKey.endsWith("_battle_ult") ||
    cue.actionKey.endsWith("_battle_free")
  );
}

function buildBurstRule(
  solution: TierSolutionReport,
  executed: readonly CueInstructionReport[],
): string | null {
  let burstCues = executed.filter((c) => c.section === "burst_payoff");
  if (burstCues.length === 0) {
    const firstUltIdx = executed.findIndex((c) => c.action === "ultimate");
    if (firstUltIdx >= 0) {
      burstCues = executed.slice(firstUltIdx);
    }
  }
  if (burstCues.length === 0) return null;

  const primarySlots = new Set(
    solution.resolvedRoles
      .filter((r) => r.resolved === "primary_core")
      .map((r) => r.slot),
  );
  const hasAnyUlt = burstCues.some(
    (c) => c.action === "ultimate" || c.action === "ultimate_p2",
  );

  // Consolidate enhanced-stance Battles of each carry into one tutorial-grade token
  const stanceBattleIndicesBySlot = new Map<number, number[]>();
  for (let idx = 0; idx < burstCues.length; idx++) {
    const cue = burstCues[idx]!;
    if (isStanceWindowBattle(cue)) {
      const list = stanceBattleIndicesBySlot.get(cue.slot);
      if (list) list.push(idx);
      else stanceBattleIndicesBySlot.set(cue.slot, [idx]);
    }
  }

  const firstTrailingP2Idx = (() => {
    let p2Idx = -1;
    for (let idx = burstCues.length - 1; idx >= 0; idx--) {
      const act = burstCues[idx]!.action;
      if (act === "ultimate_p2") {
        p2Idx = idx;
      } else if (act === "ultimate") {
        break;
      }
    }
    return p2Idx;
  })();

  const stanceEmitIdxBySlot = new Map<number, number>();
  for (const [slot, indices] of stanceBattleIndicesBySlot) {
    const beforeTrailingP2 =
      firstTrailingP2Idx >= 0
        ? indices.filter((i) => i < firstTrailingP2Idx)
        : indices;
    const anchorIdx =
      beforeTrailingP2.length > 0
        ? beforeTrailingP2[beforeTrailingP2.length - 1]!
        : indices[indices.length - 1]!;
    stanceEmitIdxBySlot.set(slot, anchorIdx);
  }

  const rawTokens: string[] = [];
  let seenAnyUlt = false;

  for (let idx = 0; idx < burstCues.length; idx++) {
    const cue = burstCues[idx]!;
    const op = resolveOperatorName(cue.operatorId);
    if (cue.action === "ultimate") {
      seenAnyUlt = true;
      rawTokens.push(`${op}终结`);
    } else if (cue.action === "ultimate_p2") {
      seenAnyUlt = true;
      rawTokens.push(`${op}二段`);
    } else if (cue.action === "plunge") {
      rawTokens.push(`${op}下落`);
    } else if (cue.action === "switch_controller") {
      rawTokens.push(`切${op}`);
    } else if (cue.action === "battle") {
      if (hasAnyUlt && MICRO_TOGGLE_FORMS.has(cue.formId)) {
        continue;
      }
      if (stanceBattleIndicesBySlot.has(cue.slot) && isStanceWindowBattle(cue)) {
        if (stanceEmitIdxBySlot.get(cue.slot) === idx) {
          const count = stanceBattleIndicesBySlot.get(cue.slot)!.length;
          rawTokens.push(
            count > 1 ? `${op}强化战技×${count}` : `${op}强化战技`,
          );
        }
        continue;
      }
      const isDerivedBattle =
        Boolean(cue.variantKey) ||
        Boolean(cue.formId && cue.formId !== "battle") ||
        cue.linkage?.kind === "derived_follow_up";
      if (isDerivedBattle) {
        if (
          !hasAnyUlt ||
          primarySlots.has(cue.slot) ||
          stanceBattleIndicesBySlot.size === 0 ||
          (solution.burstDamage > 0 && cue.totalDamage >= solution.burstDamage * 0.12)
        ) {
          rawTokens.push(`${op}${shortMoveLabel(cue)}`);
        }
      } else if (
        !hasAnyUlt ||
        (seenAnyUlt &&
          !stanceBattleIndicesBySlot.has(cue.slot) &&
          (primarySlots.has(cue.slot) ||
            cue.consumedLinkStacks > 0 ||
            (solution.burstDamage > 0 && cue.totalDamage >= solution.burstDamage * 0.18)))
      ) {
        rawTokens.push(`${op}${shortMoveLabel(cue)}`);
      }
    } else if (cue.action === "combo") {
      const isDerivedCombo =
        cue.linkage?.kind === "derived_follow_up" ||
        Boolean(cue.formId && cue.formId !== "combo");
      if (!isDerivedCombo && stanceBattleIndicesBySlot.has(cue.slot)) {
        continue;
      }
      if (
        isDerivedCombo ||
        (primarySlots.has(cue.slot) &&
          solution.burstDamage > 0 &&
          cue.totalDamage >= solution.burstDamage * 0.25)
      ) {
        rawTokens.push(`${op}${shortMoveLabel(cue)}`);
      }
    }
  }

  // Collapse consecutive identical tokens
  const collapsed: string[] = [];
  let runToken = "";
  let runCount = 0;
  const flush = () => {
    if (!runToken) return;
    collapsed.push(runCount > 1 ? `${runToken}×${runCount}` : runToken);
    runToken = "";
    runCount = 0;
  };
  for (const tok of rawTokens) {
    if (tok === runToken) {
      runCount += 1;
    } else {
      flush();
      runToken = tok;
      runCount = 1;
    }
  }
  flush();

  if (
    solution.tailSpan &&
    solution.tailSpan.enhancedAttacks > 0 &&
    !stanceBattleIndicesBySlot.has(solution.tailSpan.controllerSlot)
  ) {
    const tailOp = resolveOperatorName(solution.tailSpan.controllerOperatorId);
    if (tailOp) {
      collapsed.push(`${tailOp}驻场连击收尾`);
    }
  }

  return collapsed.length > 0 ? collapsed.join(" → ") : null;
}

export function deriveCombatPlaybook(
  solution: TierSolutionReport,
  scenario: ScenarioMode,
): PlaybookRuleItem[] {
  const executed = solution.cues.filter((c) => !c.blockedReason);
  if (executed.length === 0) return [];

  const rules: PlaybookRuleItem[] = [
    {
      key: "controller",
      label: "驻场主控",
      summary: buildControllerRule(solution, scenario, executed),
    },
  ];

  const spSummary = buildSpRule(solution, scenario, executed);
  if (spSummary) {
    rules.push({
      key: "sp",
      label: "技力分配",
      summary: spSummary,
    });
  }

  const comboSummary = buildComboRule(solution, executed);
  if (comboSummary) {
    rules.push({
      key: "combo",
      label: "连携处理",
      summary: comboSummary,
    });
  }

  const burstSummary = buildBurstRule(solution, executed);
  if (burstSummary) {
    rules.push({
      key: "burst",
      label: "爆发序列",
      summary: burstSummary,
    });
  }

  return rules;
}
