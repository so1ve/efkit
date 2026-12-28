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
import { formatOrbEffectiveNote, getCuePlayerOps, isIsomorphicChargeLoop } from "./combat-reports";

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
    const stance = getCuePlayerOps(cue).find((op) => op.kind === "enhanced_basic_stance");
    if (cue.slot === solution.mainControlSlot) {
      if (stance) mainHasEnhancedStance = true;
      continue;
    }
    const switchesToSlot =
      cue.action === "switch_controller" ||
      (stance && (stance.takesForcedControl || cue.controllerSlotAfter === cue.slot));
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
  if (solution.resolvedRoles.length <= 1) return null;
  const paid = executed.filter((c) => c.spCost > 0.05);
  if (!paid.length) return "本轴不消耗技力";

  const parts: string[] = [];
  function summarize(label: string, casts: CueInstructionReport[]) {
    const counts = new Map<string, number>();
    for (const cue of casts) counts.set(cue.operatorId, (counts.get(cue.operatorId) ?? 0) + 1);
    const tokens = [...counts].sort((a, b) => b[1] - a[1])
      .map(([id, count]) => `${resolveOperatorName(id)}(${count}次)`);
    if (tokens.length) parts.push(`${label}耗技 ${tokens.join("、")}`);
  }

  const charge = solution.sections.find(isIsomorphicChargeLoop);
  const inCharge = paid.filter((c) => c.section === "charge_loop" || c.section === "charge_tail");
  summarize("起手", paid.filter((c) => c.section === "opener"));
  if (charge && inCharge.every((c) => charge.roundProgramIndices.some((r) => r.includes(c.programIndex))) &&
      !solution.cues.some((c) => c.section === "charge_loop" && c.blockedReason)) {
    summarize("充能每轮", inCharge.filter((c) => charge.templateProgramIndices.includes(c.programIndex)));
  } else {
    summarize(scenario === "timed" ? "限时" : "充能", inCharge);
  }
  summarize("爆发", paid.filter((c) => c.section === "burst_payoff"));
  const skipped = solution.resolvedRoles
    .filter((r) => !executed.some((c) => c.slot === r.slot && (c.action === "battle" || c.spCost > 0.05)))
    .map((r) => resolveOperatorName(r.operatorId));
  if (skipped.length) parts.push(`${skipped.join("、")} 不按战技`);
  return parts.join("；");
}

function buildComboRule(
  solution: TierSolutionReport,
  executed: readonly CueInstructionReport[],
): string | null {
  if (!executed.some((cue) => cue.action === "combo")) return null;

  const notes: string[] = [];
  const delayed: string[] = [];
  for (const [index, cue] of executed.entries()) {
    if (cue.action !== "combo") continue;
    const inst = solution.program[cue.programIndex];
    const prev = executed[index - 1];
    const reason = cue.waitBefore?.reason;
    const name = resolveOperatorName(cue.operatorId);
    const label = cue.pressNumber != null ? `#${cue.pressNumber}` : name;
    if (cue.linkage?.kind === "derived_follow_up" && cue.linkage.isPreciseTiming) {
      notes.push(`${label} 等精准窗口再按`);
    } else if (inst?.cue === "after_final_strike") {
      notes.push(`${label} 等${inst.cueValue || 1}次重击后按`);
    } else if (reason?.kind === "final_strike_unlock") {
      notes.push(`${label} 等${reason.requiredStrikes}次重击后按`);
    } else if (inst?.cue === "at_inflict_stacks" || inst?.cue === "at_break_stacks") {
      notes.push(`${label} 等${inst.cueValue}层${inst.cue === "at_break_stacks" ? "破防" : "附着"}后按`);
    } else if (inst?.cue === "inside_field") {
      notes.push(`${label} 在领域内按`);
    } else if (prev?.action === "hold" || reason?.kind === "explicit_hold") {
      notes.push(`${label} 等待结束后按`);
    } else if (prev && !(prev.linkage?.kind === "combo_from_trigger" &&
        cue.linkage?.kind === "combo_from_trigger" &&
        prev.linkage.triggerEventSeq === cue.linkage.triggerEventSeq) &&
        solution.multiLane.comboPromptSpans.some((p) =>
          p.slot === cue.slot &&
          p.openedElapsedMs < prev.pressElapsedMs &&
          p.readyCombatMs < p.expiresCombatMs &&
          (p.readyCombatMs === p.openedCombatMs || p.readyCombatMs < prev.pressCombatMs) &&
          p.expiresCombatMs >= cue.pressCombatMs)) {
      delayed.push(label);
    }
  }
  if (delayed.length) notes.push(`${delayed.join("、")} 按轴顺序接连携`);
  if (!notes.length) notes.push("连携亮E即点");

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
  const burstCues = executed.filter((c) => c.section === "burst_payoff");
  if (burstCues.length === 0) return null;

  // Keep the order of actual presses. Only adjacent repeats can be combined.
  const rawTokens = burstCues.map((cue) => {
    const op = resolveOperatorName(cue.operatorId);
    if (cue.action === "switch_controller") return `切${op}`;
    if (cue.action === "hold") return `${shortMoveLabel(cue)} ${formatOrbEffectiveNote(cue)}`.trim();
    if (cue.action === "ultimate") return `${op}${cue.formId === "ult_p2" ? "二段" : "终结"}`;
    return `${op}${isStanceWindowBattle(cue) ? "强化战技" : shortMoveLabel(cue)}`;
  });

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
    !burstCues.some((cue) => cue.slot === solution.tailSpan?.controllerSlot && isStanceWindowBattle(cue))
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
