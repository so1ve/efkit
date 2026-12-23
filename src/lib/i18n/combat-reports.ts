import {
  formatSpBars,
  getCombatCatalog,
  getEquipById,
  isCombatCatalogLoaded,
} from "#lib/domains/combat/catalog";
import type {
  AuditIssueReport,
  BuffCoverageSpan,
  ComparisonNote,
  CoverageWarning,
  CueSectionReport,
  CycleSummaryKind,
  DamageBreakdownReport,
  DroppedBuffEntry,
  EnemyBadgeEntry,
  InfeasibleReason,
  LimitingCastKind,
  MasteryHighlight,
  ModifierSourceEntry,
  MoveBlockReason,
  SkillMasteryEntryReport,
  SkillSlotKey,
  SlotChargeReport,
} from "#lib/domains/combat/api.gen";
import {
  COMBO_TRIGGER_LABELS,
  DUMMY_TRIGGER_LABELS,
  ELEM_LABELS,
  PROGRAM_SECTION_LABELS,
  resolveOperatorName,
  SKILL_SLOT_FULL_LABELS,
  SKILL_SLOT_LABELS,
  TARGET_STATE_LABELS,
  TIER_LABELS,
} from "./combat-core";
import {
  ALREADY_IN_STANCE_LABELS,
  formatActionKeyShort,
  formatAttachmentKey,
  formatBadgeLabel,
  formatBuffKey,
  formatDamagePoolKey,
  formatFieldKey,
  formatHitKey,
  MODIFIER_SOURCE_LABELS,
  NEEDS_PRIOR_STATE_LABELS,
} from "./combat-keys";

function formatPctClean(pct: number): string {
  return Math.abs(pct - Math.round(pct)) < 0.05
    ? `${Math.round(pct)}%`
    : `${pct.toFixed(1)}%`;
}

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
      return `需满足连携触发条件：${COMBO_TRIGGER_LABELS[reason.trigger]}`;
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
        ? "场上无古老图形水阵，无法施放下落攻击"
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
      return "等待在途多段伤害全部命中后再收笔结算";
    case "cue_wait_ult_p2_open":
      return "等待二段终结技窗口解锁";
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
        case "end_takeover":
          return "提前切出";
      }
  }
}

export function formatDroppedBuffEntry(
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

export function formatLimitingCast(kind: LimitingCastKind): string {
  switch (kind.kind) {
    case "none":
      return "无终结技需求";
    case "hot_start_first":
      return "热启动首轮满能";
    case "first_cycle":
      return "首轮终结技";
    case "nth_cast":
      return `第${kind.cast_number}次终结技`;
  }
}

export function formatChargeMargin(points: number): string {
  if (Math.abs(points) < 0.05) return "刚好达标";
  return points < 0 ? `缺 ${(-points).toFixed(1)} 百分点` : `余 +${points.toFixed(1)} 百分点`;
}

export function formatChargeStatus(rep: SlotChargeReport): string {
  switch (rep.status) {
    case "hot_start_full":
      return "满能起手无需充能";
    case "surplus":
      return `需求 ${(rep.requiredEff * 100).toFixed(1)}% (${formatChargeMargin(rep.marginPctPoints)})`;
    case "tight":
      return `卡线 ${(rep.requiredEff * 100).toFixed(1)}% (${formatChargeMargin(rep.marginPctPoints)})`;
    case "deficit":
      return rep.ultCasts === 0
        ? `未攒满大招 (需 ${(rep.requiredEff * 100).toFixed(1)}%)`
        : `${formatChargeMargin(rep.marginPctPoints)} (需 ${(rep.requiredEff * 100).toFixed(1)}%)`;
    case "no_target":
      return "本轴不开终结技";
    case "unreachable":
      return "无法靠充能补足";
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
        detail: issue.valueB == null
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

export function formatCycleBadge(
  kind: CycleSummaryKind,
  rounds: number,
  elapsedMs: number,
  combatMs = elapsedMs,
): string {
  const combatSec = combatMs / 1000;
  const combatSecText =
    Math.abs(combatSec - Math.round(combatSec)) < 0.05
      ? `${Math.round(combatSec)}s`
      : `${combatSec.toFixed(1)}s`;
  switch (kind) {
    case "hot_burst":
      return `满能爆发 ${combatSecText}`;
    case "timed":
      return `限时 ${combatSecText} 挑战`;
    case "multi_charge_burst":
      return `${Math.max(1, rounds)}轮充能+爆发 (${(elapsedMs / 1000).toFixed(1)}s)`;
    case "sustained_loop":
      return `常态完整循环 (${(elapsedMs / 1000).toFixed(1)}s)`;
  }
}

export function formatTimingNote(elapsedMs: number, combatMs: number): string {
  const cinSec = Math.max(0, elapsedMs - combatMs) / 1000;
  return `实机总长 ${(elapsedMs / 1000).toFixed(1)}s (停表计时 ${(combatMs / 1000).toFixed(1)}s + 大招动画 ${cinSec.toFixed(1)}s)`;
}

export function formatPhaseTitle(section: CueSectionReport): string {
  if (section.kind === "charge_loop") {
    if (section.repeatCount <= 1) return "充能铺垫";
    if (section.hasTailVariation) return `充能铺垫 (${section.repeatCount}轮)`;
    return `充能循环 x${section.repeatCount}`;
  }
  return PROGRAM_SECTION_LABELS[section.kind];
}

export function formatEnemyBadge(entry: EnemyBadgeEntry): string {
  switch (entry.kind) {
    case "inflict":
      return `${ELEM_LABELS[entry.elem]}x${entry.stacks}`;
    case "armor_break":
      return `破防x${entry.stacks}`;
    case "burning":
      return "燃烧";
    case "conduct":
      return `导电${entry.level}阶`;
    case "frozen":
      return "冻结";
    case "corrupt":
      return `腐蚀-${Math.round(entry.shred)}%`;
    case "fracture":
      return "碎甲";
    case "stagger":
      return "失衡";
    case "attachment":
      return formatAttachmentKey(entry.key);
    case "field":
      return formatFieldKey(entry.key);
    case "damage_pool":
      return `${formatDamagePoolKey(entry.key)} ${Math.round(entry.amount)}`;
  }
}

export function formatModifierSource(entry: ModifierSourceEntry): string {
  if (entry.key === "panel_elem_dmg" && entry.elem) {
    return `面板${ELEM_LABELS[entry.elem]}增伤 +${(entry.value * 100).toFixed(1)}%`;
  }
  if (entry.key === "elem_vuln_amp" && entry.elem) {
    return `${ELEM_LABELS[entry.elem]}脆弱倍率放大 +${(entry.value * 100).toFixed(1)}%`;
  }
  if (entry.key === "status_conduct") {
    return `导电${entry.stacks ?? 1}阶易伤 +${(entry.value * 100).toFixed(1)}%`;
  }
  const label = MODIFIER_SOURCE_LABELS[entry.key] ?? formatBuffKey(entry.key);
  if (
    entry.key === "ignore_res" ||
    entry.key === "status_corrupt" ||
    entry.value < 0
  ) {
    return `${label} -${Math.abs(entry.value).toFixed(0)}%`;
  }
  const stackSuffix = entry.stacks && entry.stacks > 1 ? ` x${entry.stacks}` : "";
  return `${label}${stackSuffix} +${(entry.value * 100).toFixed(1)}%`;
}

export function formatBaseAtkFormula(bd: DamageBreakdownReport): string {
  return `基础${Math.round(bd.baseAtk)} x (1 + ${(bd.runtimeAtkPct * 100).toFixed(1)}%) x (1 + ${(bd.abilityAtkScalar * 100).toFixed(1)}%能力值)`;
}

export function formatMasteryHighlight(h: MasteryHighlight): string {
  switch (h.kind) {
    case "unused":
      switch (h.slot) {
        case "attack":
          return "后台不打普攻";
        case "battle":
          return "本轴不放战技";
        case "combo":
          return "本轴不放连携";
        case "ultimate":
          return "本轴不开终结";
      }
    case "cooldown_reduced":
      return `冷却 ${Math.round(h.from_sec)}s->${Math.round(h.to_sec)}s`;
    case "damage_pool_rate":
      return `笔意记录 ${formatPctClean(h.from_pct)}->${formatPctClean(h.to_pct)}`;
    case "vuln_or_shred":
      return `脆弱/减抗 ${formatPctClean(h.from_pct)}->${formatPctClean(h.to_pct)}`;
    case "buff_rate":
      return `增益 ${formatPctClean(h.from_pct)}->${formatPctClean(h.to_pct)}`;
    case "sp_gain":
      return `回技 ${Math.round(h.from_val)}->${Math.round(h.to_val)}`;
    case "crit_scaling":
      return "双暴加成提升";
    case "reaction_multiplier":
      return "爆发/反应倍率提升";
    case "multiplier_scaling":
      return "倍率提升";
  }
}

export function formatSkillMasteryNote(skill: SkillMasteryEntryReport): string {
  const base =
    skill.highlights.length > 0
      ? skill.highlights.map(formatMasteryHighlight).join(" / ")
      : "倍率提升";
  if (skill.isThresholdCritical) {
    return `刚需防卡轴 (${base})`;
  }
  if (skill.tightCdSavings) {
    return `${base} (紧凑轴省时)`;
  }
  return base;
}

export function formatMasteryExpression(
  groups: readonly (readonly SkillSlotKey[])[],
): string {
  if (groups.length === 0) return "暂无需专精";
  return groups
    .map((g) => g.map((slot) => SKILL_SLOT_LABELS[slot]).join(" = "))
    .join(" > ");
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

export function formatComparisonNote(n: ComparisonNote): string {
  switch (n.kind) {
    case "dps_higher":
      return `自定义轴实机秒伤较推荐方案高出 +${n.delta_pct.toFixed(1)}%（按键 ${n.manual_presses} 次 vs ${n.benchmark_presses} 次）`;
    case "dps_lower":
      return `自定义轴实机秒伤较推荐方案低 ${n.delta_pct.toFixed(1)}%（总耗时 ${n.manual_sec.toFixed(1)}s vs ${n.benchmark_sec.toFixed(1)}s）`;
    case "dps_even":
      return "自定义轴与推荐方案实机秒伤基本持平";
    case "blocked_steps":
      return `自定义轴存在 ${n.count} 处未满足前置条件的步骤，已在对应图标标红`;
    case "coverage_risks":
      return `自定义轴有 ${n.count} 处技能存在后段增益中断或时间偏紧风险`;
  }
}

export function formatBuffCoverageValue(span: BuffCoverageSpan): string {
  switch (span.stat) {
    case "res_shred":
      return `-${Math.round(span.value)}%抗`;
    case "dmg_reduction":
      return `减伤+${Math.round(span.value * 100)}%`;
    case "conduct_omni":
      return "全属性导电";
    case "crush_scale":
      return `猛击x${span.value.toFixed(2)}`;
    case "link":
      return `连击 ${span.value} 层`;
    case "arts_intensity":
      return `+${Math.round(span.value)}技艺`;
    case "damage_pool":
      return `记录${Math.round(span.value * 100)}%真伤`;
    case "field":
      return "场地激活";
    default:
      return `+${Math.round(span.value * 100)}%`;
  }
}

export function formatSpDeltaNote(
  spBefore: number,
  spAfter: number,
  blocked = false,
): string {
  if (blocked) return "受阻";
  const net = spAfter - spBefore;
  if (Math.abs(net) < 0.5) return "不变";
  return net > 0
    ? `+${formatSpBars(net)}`
    : `-${formatSpBars(Math.abs(net))}`;
}

export function formatChargePiecesLabel(chargePieces: number): string {
  return `${chargePieces}件充能装备`;
}

export function formatSuitDisplayName(
  suitId?: string | null,
  scatterLabel = "散搭无套装",
): string {
  if (!suitId) return scatterLabel;
  if (isCombatCatalogLoaded()) {
    const suit = getCombatCatalog().suits[suitId];
    if (suit) return suit.name;
  }
  return suitId;
}

export function formatEquipNames(equipIds: readonly string[]): string[] {
  return equipIds.map((id) => getEquipById(id)?.name ?? id);
}

export function formatWeaponDisplayName(weaponId: string): string {
  if (isCombatCatalogLoaded()) {
    const w = getCombatCatalog().weapons[weaponId];
    if (w) return w.name;
  }
  return weaponId;
}

export function formatWeaponSkillSummary(weaponId: string): string {
  if (!isCombatCatalogLoaded()) return "";
  const w = getCombatCatalog().weapons[weaponId];
  if (!w) return "";
  return w.skills.map((s) => s.name).join(" / ");
}

export function formatPotentialLadderLabel(
  potential: number,
  refine: number,
): string {
  return `${potential}+${refine}`;
}

export function formatPotentialLadderNote(
  potential: number,
  refine: number,
): string {
  if (potential === 0 && refine === 1) return "干员0潜 + 武器0潜 (基准)";
  if (potential >= 5 && refine >= 6) return "干员满潜 + 武器满潜";
  if (potential >= 5) return "干员满潜 + 武器0潜";
  return `干员${potential}潜 + 武器${Math.max(0, refine - 1)}潜`;
}
