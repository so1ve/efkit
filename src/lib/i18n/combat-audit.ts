import type {
  AuditIssueReport,
  CoverageWarning,
  DroppedBuffEntry,
  InfeasibleReason,
  MoveBlockReason,
} from "#lib/domains/combat/api.gen";
import {
  ALREADY_IN_STANCE_LABELS,
  formatActionKeyShort,
  NEEDS_PRIOR_STATE_LABELS,
} from "./combat-action-keys";
import {
  formatBadgeLabel,
  formatBuffKey,
  formatFieldKey,
} from "./combat-buff-keys";
import {
  formatComboTriggerLabel,
  DUMMY_TRIGGER_LABELS,
  formatSpBars,
  resolveOperatorName,
  SKILL_SLOT_FULL_LABELS,
  TARGET_STATE_LABELS,
  TIER_LABELS,
} from "./combat-core";
import { formatHitKey } from "./combat-hit-keys";
import { formatChargeMargin, formatLimitingCast } from "./combat-reports";

export function formatMoveBlockReason(reason: MoveBlockReason): string {
  switch (reason.kind) {
    case "insufficient_sp":
      return `队伍技力不足（需 ${formatSpBars(reason.required)}）`;
    case "insufficient_energy":
      return `终结技能量差 ${reason.deficit.toFixed(1)} 点，可先用战技或连携回能`;
    case "actor_busy":
      return `干员动作未结束（剩余 ${(reason.remain_ms / 1000).toFixed(2)}s）`;
    case "requires_on_field_controller":
      return "仅可由当前驻场主控干员施放";
    case "skill_on_cooldown":
      return `${SKILL_SLOT_FULL_LABELS[reason.skill]}冷却中（剩余 ${(reason.remain_ms / 1000).toFixed(1)}s）`;
    case "stance_switch_cooldown":
      return `姿态切换冷却中（剩余 ${(reason.remain_ms / 1000).toFixed(1)}s）`;
    case "missing_combo_prompt":
      return `需满足连携触发条件：${formatComboTriggerLabel(reason.trigger_key)}`;
    case "needs_final_strikes":
      return `${SKILL_SLOT_FULL_LABELS[reason.skill]}尚需主控重击 ${reason.remaining} 次`;
    case "needs_target_state": {
      const stateLabel = TARGET_STATE_LABELS[reason.state];
      return reason.min_stacks
        ? `目标${stateLabel}层数不足（需 ${reason.min_stacks} 层）`
        : `目标需处于${stateLabel}`;
    }
    case "needs_field":
      return reason.key === "plunge_field"
        ? `当前场上无${formatFieldKey(reason.key)}，无法施放下落攻击`
        : `当前场上无${formatFieldKey(reason.key)}`;
    case "needs_damage_pool":
      return "当前场上没有开启中的真伤记录池";
    case "already_in_stance":
      return (
        ALREADY_IN_STANCE_LABELS[reason.key] ??
        `已处于${formatBadgeLabel(reason.key)}状态`
      );
    case "needs_prior_state":
      return (
        NEEDS_PRIOR_STATE_LABELS[reason.key] ??
        `前置状态未就绪（${formatBadgeLabel(reason.key)}）`
      );
    case "dummy_unsupported_trigger":
      return `标准木桩不会触发该被动连携（需${DUMMY_TRIGGER_LABELS[reason.trigger]}）`;
    case "cue_wait_inflight_damage":
      return "等待在途多段伤害全部命中后再结算";
    case "cue_wait_final_strike":
      return "等待主控重击命中";
    case "horizon_exceeded":
      return "超出设定的爆发/限时窗口，动作未能施放";
    case "operator_not_in_squad":
      return `干员 ${resolveOperatorName(reason.operator_id)} 不在当前编队中`;
    case "derived_unavailable":
      return "当前状态无法派生该动作";
    case "prerequisite_not_met":
      return "前置条件未满足，该派生动作未解锁";
    case "wait_timeout":
      return "动作超时未能满足触发条件";
    case "hold_timeout":
      switch (reason.hold_kind) {
        case "max_stacks":
          return "等待超时，目标未能叠满4层状态";
        case "pool_settle":
          return "等待超时，真伤池未能在窗口内结算";
        case "custom_duration":
          return "等待超时";
      }
  }
}

function formatDroppedBuffEntry(
  entry: DroppedBuffEntry,
  operatorId?: string,
): string {
  const hitLabel = formatHitKey(entry.hitKey, operatorId);
  const buffLabel = formatBuffKey(entry.buffKey);
  return entry.expiredBeforePress
    ? `${hitLabel} 施放前 ${buffLabel} 已过期中断`
    : `${hitLabel} 掉出 ${buffLabel} 覆盖`;
}

export function formatCoverageWarning(
  warn: CoverageWarning,
  operatorId?: string,
): string {
  switch (warn.kind) {
    case "dropped_buffs":
      return warn.entries
        .map((e) => formatDroppedBuffEntry(e, operatorId))
        .join("；");
    case "tight_slack":
      return `增益覆盖剩余 ${warn.slack_ms}ms，低于${TIER_LABELS[warn.tier]}建议余量 ${warn.recommended_ms}ms`;
  }
}

export function formatAuditIssue(issue: AuditIssueReport): {
  category: string;
  title: string;
  detail: string;
  suggestion?: string;
} {
  const actorName = resolveOperatorName(issue.operatorId);
  const actionLabel = issue.actionKey
    ? formatActionKeyShort(issue.operatorId, issue.actionKey)
    : "";

  switch (issue.code) {
    case "action_blocked":
      return {
        category: "触发受阻",
        title: `${actorName} ${actionLabel} 未能触发`.trim(),
        detail: issue.blockReason
          ? formatMoveBlockReason(issue.blockReason)
          : "前置条件未满足，该步骤未能正常施放",
        suggestion: "请检查前置附着/破防层数、终结技能量或连携触发事件顺序",
      };
    case "buff_coverage_dropped":
      return {
        category: "增益中断",
        title: `${actionLabel || actorName} 后段命中掉出增益窗口`.trim(),
        detail: issue.coverageWarning
          ? formatCoverageWarning(issue.coverageWarning, issue.operatorId)
          : "部分核心伤害命中时前置增益已提前结束",
        suggestion: "建议将短时脆弱/增幅延后至主C终结技前施放，缩短爆发前置耗时",
      };
    case "tight_coverage_slack": {
      const slack = Math.round(issue.valueA ?? 0);
      return {
        category: "时间偏紧",
        title: `${actionLabel || actorName} 覆盖余量偏紧 (${slack}ms)`.trim(),
        detail: issue.coverageWarning
          ? formatCoverageWarning(issue.coverageWarning, issue.operatorId)
          : `增益覆盖剩余 ${slack}ms`,
        suggestion: "实战容错偏低，若延迟按键可能丢失尾刀增益，可切换省心循环",
      };
    }
    case "coverage_slack_info": {
      const slack = Math.round(issue.valueA ?? 0);
      return {
        category: "余量提示",
        title: `${actionLabel || actorName} 覆盖余量 ${slack}ms`.trim(),
        detail: issue.coverageWarning
          ? formatCoverageWarning(issue.coverageWarning, issue.operatorId)
          : `增益覆盖剩余 ${slack}ms`,
        suggestion: "当前窗口仍可稳定覆盖，注意按提示及时衔接即可",
      };
    }
    case "charge_unreachable":
      return {
        category: "充能不足",
        title: `${actorName} 无法攒满终结技能量`,
        detail: "本轮没有受充能效率加成的回能，固定回能不足以施放终结技",
      };
    case "tactical_item_finite_charges":
      return {
        category: "战术道具",
        title: `${actorName} 依赖战术道具回能`,
        detail:
          issue.valueB == null
            ? "道具次数有限，耗尽后无法攒满终结技能量"
            : `道具次数有限，耗尽后需要 ${issue.valueB.toFixed(1)}% 充能效率`,
      };
    case "charge_deficit": {
      const actual = (issue.valueA ?? 0).toFixed(1);
      const req = (issue.valueB ?? 0).toFixed(1);
      const lim = issue.limitingCast
        ? formatLimitingCast(issue.limitingCast)
        : "终结技";
      return {
        category: "充能缺口",
        title: `${actorName} 终结技充能存在缺口`.trim(),
        detail: `当前充能效率 ${actual}%，${lim} 实际需要 ${req}%`,
        suggestion: "可启用自动配装补足充能散件，或在循环中多编入1轮战技补能",
      };
    }
    case "sp_overflow": {
      const overflow = Math.round(issue.valueA ?? 0);
      return {
        category: "技力溢出",
        title: `整轮自然技力溢出 ${overflow} 点`,
        detail: "部分时段技力达到300上限未及时泄放",
        suggestion: "可在满3格技力前穿插后台战技以提升全队大招充能转化",
      };
    }
    case "combo_priority_conflict": {
      const count = Math.max(1, Math.round(issue.valueA ?? 1));
      return {
        category: "连携顺序冲突",
        title: `同亮连携先后顺序存在 ${count} 处冲突`,
        detail:
          "整场战斗中同一组同时亮起的连携出现了相反的先后顺序，游戏内单一连携优先级设置无法同时满足",
        suggestion: "调整手动轴中同亮连携的先后顺序，使其与同一套游戏内连携优先级保持一致",
      };
    }
    case "healthy_with_coverage": {
      const slack = Math.round(issue.valueA ?? 0);
      return {
        category: "排轴健康",
        title: "全部步骤合法，核心爆发增益覆盖完整",
        detail: `最紧增益余量 ${slack}ms，所有连携与充能均达标`,
        suggestion: "可直接按排轴提示实战操作",
      };
    }
    case "healthy_clean":
      return {
        category: "排轴健康",
        title: "全部步骤合法，充能与技力充足",
        detail: "当前排轴未检测到受阻动作、增益中断或充能缺口",
        suggestion: "可直接按排轴提示实战操作",
      };
  }
}

export function formatInfeasibleReason(r: InfeasibleReason): string {
  switch (r.kind) {
    case "action_blocked": {
      const name = resolveOperatorName(r.operator_id);
      const reason = formatMoveBlockReason(r.reason);
      return name ? `${name}: ${reason}` : reason;
    }
    case "charge_deficit": {
      const name = resolveOperatorName(r.operator_id);
      const margin = (r.actual_eff - r.required_eff) * 100;
      return `${name} ${formatChargeMargin(margin)} (需 ${(r.required_eff * 100).toFixed(1)}%)`;
    }
    case "charge_unreachable":
      return `${resolveOperatorName(r.operator_id)} 仅靠充能效率无法攒满终结技能量`;
    case "primary_missing_ult":
      return "核心主C未能攒满终结技能量完成爆发";
  }
}

export function formatDamageDelta(pct: number | null, manual: number): string {
  if (pct == null) return manual > 0 ? "新增" : "—";
  return `${pct >= 0 ? "+" : ""}${pct.toFixed(1)}%`;
}
