import type {
  CueInstructionReport,
  ScenarioMode,
  TierSolutionReport,
} from "#lib/domains/combat/api.gen";
import {
  deriveCombatPlaybookPlan,
  type CombatPlaybookPlan,
  type PlaybookBurstPlan,
  type PlaybookComboPlan,
  type PlaybookControllerPlan,
  type PlaybookSpGroupPlan,
  type PlaybookSpPlan,
} from "#lib/domains/combat/playbook";
import { resolveOperatorId, type OperatorId } from "#lib/domains/operators/operators.gen";
import { formatCueActionLabel } from "./combat-action-keys";
import { ACTION_KIND_SHORT_LABELS, resolveOperatorName } from "./combat-core";
import { formatOrbEffectiveNote } from "./combat-timeline";

export interface PlaybookComboOrder {
  readonly operatorIds: readonly OperatorId[];
  readonly operatorNames: readonly string[];
  readonly constrained: boolean;
  readonly hasConflict: boolean;
  readonly tailSummary?: string;
}

export interface PlaybookRuleItem {
  readonly key: "controller" | "sp" | "combo" | "burst";
  readonly label: string;
  readonly summary: string;
  readonly comboOrder?: PlaybookComboOrder;
}

const SP_PHASE_LABELS: Record<PlaybookSpGroupPlan["phase"], string> = {
  opener: "起手",
  charge_round: "充能每轮",
  charge: "充能",
  timed: "限时",
  burst: "爆发",
};

function shortMoveLabel(cue: CueInstructionReport): string {
  const formatted = formatCueActionLabel(
    cue.operatorId,
    cue.action,
    cue.actionKey,
    cue.variantKey,
  );
  return formatted.shortLabel || ACTION_KIND_SHORT_LABELS[cue.action] || "战技";
}

function formatControllerRule(plan: PlaybookControllerPlan): string {
  const mainName = resolveOperatorName(plan.mainOperatorId);
  const takeoverNames = plan.takeoverOperatorIds
    .map((id) => resolveOperatorName(id))
    .filter(Boolean);

  const parts: string[] = [];
  if (plan.usesHeavyTrigger) {
    parts.push(
      plan.needsSpRegen
        ? `${mainName} 驻场普攻打重击（回技力 + 触发连携）`
        : `${mainName} 驻场普攻打重击触发连携`,
    );
  } else if (plan.needsSpRegen || takeoverNames.length === 0) {
    parts.push(
      plan.needsSpRegen ? `${mainName} 驻场普攻回技力` : `${mainName} 驻场主控起手`,
    );
  }

  if (takeoverNames.length > 0) {
    parts.push(`爆发期切 ${takeoverNames.join("、")} 驻场输出`);
  } else if (plan.mainHasEnhancedStance) {
    parts.push("大招期保持驻场打满强化攻击");
  }

  if (plan.hasPickup) {
    parts.push("顺路走位拾取场上掉落物");
  }

  return parts.join("；");
}

function formatSpRule(plan: PlaybookSpPlan): string {
  if (plan.noSpend) return "本轴不消耗技力";

  const parts: string[] = [];
  for (const group of plan.groups) {
    const tokens = group.operatorCounts.map(
      ({ operatorId, count }) => `${resolveOperatorName(operatorId)}(${count}次)`,
    );
    if (tokens.length > 0) {
      parts.push(`${SP_PHASE_LABELS[group.phase]}耗技 ${tokens.join("、")}`);
    }
  }
  const skippedNames = plan.skippedOperatorIds
    .map((id) => resolveOperatorName(id))
    .filter(Boolean);
  if (skippedNames.length > 0) {
    parts.push(`${skippedNames.join("、")} 不按战技`);
  }
  return parts.join("；");
}

function formatCueStepLabel(cue: CueInstructionReport): string {
  return cue.pressNumber != null
    ? `#${cue.pressNumber}`
    : resolveOperatorName(cue.operatorId);
}

function formatComboRule(
  plan: PlaybookComboPlan,
): { summary: string; comboOrder?: PlaybookComboOrder } {
  const timingNotes: string[] = [];
  for (const note of plan.timingNotes) {
    const label = formatCueStepLabel(note.cue);
    switch (note.kind) {
      case "precise_window":
        timingNotes.push(`${label} 等精准窗口再按`);
        break;
      case "after_final_strike":
        timingNotes.push(`${label} 等${note.strikes}次重击后按`);
        break;
      case "at_stacks":
        timingNotes.push(
          `${label} 等${note.count}层${note.stackKind === "break" ? "破防" : "附着"}后按`,
        );
        break;
      case "inside_field":
        timingNotes.push(`${label} 在领域内按`);
        break;
      case "after_hold":
        timingNotes.push(`${label} 等待结束后按`);
        break;
    }
  }

  if (plan.delayedCues.length > 0) {
    const delayedLabels = plan.delayedCues.map(formatCueStepLabel);
    timingNotes.push(`${delayedLabels.join("、")} 按轴顺序接连携`);
  }

  const derivedChainTokens: string[] = [];
  for (const chain of plan.derivedChains) {
    const op = resolveOperatorName(chain.operatorId);
    const token = `${op}${shortMoveLabel(chain.parent)}接${shortMoveLabel(chain.child)}`;
    if (!derivedChainTokens.includes(token)) derivedChainTokens.push(token);
  }
  if (derivedChainTokens.length > 0) {
    timingNotes.push(derivedChainTokens.slice(0, 2).join("、"));
  }

  if (!plan.order) {
    const soloNotes = timingNotes.length > 0 ? timingNotes : ["连携亮E即点"];
    return { summary: soloNotes.join("；") };
  }

  const operatorIds = plan.order.operatorIds
    .map((id) => resolveOperatorId(id))
    .filter((id): id is OperatorId => id !== null);
  const operatorNames = plan.order.operatorIds
    .map((id) => resolveOperatorName(id))
    .filter(Boolean);
  if (operatorNames.length < 2) {
    const soloNotes = timingNotes.length > 0 ? timingNotes : ["连携亮E即点"];
    return { summary: soloNotes.join("；") };
  }

  const tailSummary = timingNotes.length > 0 ? timingNotes.join("；") : "亮E即点";
  const prefix = plan.order.hasConflict
    ? "存在冲突（同亮先后矛盾，无法用单一设置复现）"
    : `${operatorNames.join(" > ")}${plan.order.constrained ? "" : "（默认即可）"}`;
  return {
    summary: `${prefix}；${tailSummary}`,
    comboOrder: {
      operatorIds,
      operatorNames,
      constrained: plan.order.constrained,
      hasConflict: plan.order.hasConflict,
      tailSummary,
    },
  };
}

function formatBurstRule(plan: PlaybookBurstPlan): string | null {
  const rawTokens = plan.steps.map(({ cue, isStanceWindowBattle }) => {
    const op = resolveOperatorName(cue.operatorId);
    if (cue.action === "switch_controller") return `切${op}`;
    if (cue.action === "hold") {
      return `${shortMoveLabel(cue)} ${formatOrbEffectiveNote(cue)}`.trim();
    }
    if (cue.action === "ultimate") {
      return `${op}${cue.formId === "ult_p2" ? "二段" : "终结"}`;
    }
    return `${op}${isStanceWindowBattle ? "强化战技" : shortMoveLabel(cue)}`;
  });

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

  if (plan.tailControllerOperatorId) {
    const tailOp = resolveOperatorName(plan.tailControllerOperatorId);
    if (tailOp) {
      collapsed.push(`${tailOp}驻场连击收尾`);
    }
  }

  return collapsed.length > 0 ? collapsed.join(" → ") : null;
}

export function formatCombatPlaybook(plan: CombatPlaybookPlan): PlaybookRuleItem[] {
  const rules: PlaybookRuleItem[] = [
    {
      key: "controller",
      label: "驻场主控",
      summary: formatControllerRule(plan.controller),
    },
  ];

  if (plan.sp) {
    rules.push({
      key: "sp",
      label: "技力分配",
      summary: formatSpRule(plan.sp),
    });
  }

  if (plan.combo) {
    const comboRule = formatComboRule(plan.combo);
    rules.push({
      key: "combo",
      label: comboRule.comboOrder ? "游戏内连携顺序" : "连携处理",
      summary: comboRule.summary,
      comboOrder: comboRule.comboOrder,
    });
  }

  if (plan.burst) {
    const burstSummary = formatBurstRule(plan.burst);
    if (burstSummary) {
      rules.push({
        key: "burst",
        label: "爆发序列",
        summary: burstSummary,
      });
    }
  }

  return rules;
}

export function deriveCombatPlaybook(
  solution: TierSolutionReport,
  scenario: ScenarioMode,
): PlaybookRuleItem[] {
  const plan = deriveCombatPlaybookPlan(solution, scenario);
  return plan ? formatCombatPlaybook(plan) : [];
}
