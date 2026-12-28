import {
  formatSpBars,
  getCombatCatalog,
  getCombatOperator,
  getEquipById,
  isCombatCatalogLoaded,
  stripTriggerSentenceFromDesc,
} from "#lib/domains/combat/catalog";
import type { AtlasOperator } from "#lib/domains/operators/atlas";
import type {
  AuditIssueReport,
  BuffCoverageSpan,
  ChargeUltReport,
  ComboTriggerKind,
  ComparisonNote,
  CoverageWarning,
  CueInstructionReport,
  CueSectionReport,
  CueWaitReport,
  CycleSummaryKind,
  DamageBreakdownReport,
  DroppedBuffEntry,
  EnemyBadgeEntry,
  InfeasibleReason,
  LimitingCastKind,
  MasteryHighlight,
  ModifierSourceEntry,
  MoveBlockReason,
  PlayerOperationKind,
  SecondaryTargetSummary,
  SlotHealthShieldSnap,
  StepDefenseSupportEvent,
  SkillMasteryEntryReport,
  SkillSlotKey,
  SlotChargeReport,
  TailExecutionReport,
} from "#lib/domains/combat/api.gen";
import {
  COMBO_TRIGGER_LABELS,
  COMBO_TRIGGER_SHORT_LABELS,
  DUMMY_TRIGGER_LABELS,
  ELEM_LABELS,
  HOLD_KIND_SHORT_LABELS,
  PROGRAM_SECTION_LABELS,
  resolveOperatorName,
  SKILL_SLOT_FULL_LABELS,
  SKILL_SLOT_LABELS,
  TARGET_STATE_LABELS,
  TIER_LABELS,
} from "./combat-core";
import {
  ALREADY_IN_STANCE_LABELS,
  BADGE_KEY_LABELS,
  DEFENSE_EVENT_LABELS,
  formatActionKeyShort,
  formatAttachmentKey,
  formatBadgeLabel,
  formatBuffKey,
  formatCueActionLabel,
  formatDamagePoolKey,
  formatFieldKey,
  formatFollowUpWindowLabel,
  formatHitKey,
  MODIFIER_SOURCE_LABELS,
  NEEDS_PRIOR_STATE_LABELS,
  STANCE_DIRECTIVE_LABELS,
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
    case "sustained_loop":
      return `常态循环 (${(elapsedMs / 1000).toFixed(1)}s)`;
  }
}

export function formatTimingNote(elapsedMs: number, combatMs: number): string {
  const cinSec = Math.max(0, elapsedMs - combatMs) / 1000;
  return `实机总长 ${(elapsedMs / 1000).toFixed(1)}s (停表计时 ${(combatMs / 1000).toFixed(1)}s + 大招动画 ${cinSec.toFixed(1)}s)`;
}

export function isIsomorphicChargeLoop(section: CueSectionReport): boolean {
  return section.kind === "charge_loop" && section.repeatCount > 1 && !section.hasTailVariation &&
    section.rounds.length === section.repeatCount && section.templateProgramIndices.length > 0;
}

export function formatPhaseTitle(section: CueSectionReport): string {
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

// --- Causal Wait Pills, Player Operation Capsules, Charge Ults & Tail Span ---

export const CAUSAL_WAIT_MIN_COMBAT_MS = 450;
export const SP_REGEN_WAIT_MIN_COMBAT_MS = 1800;

function formatStanceLockoutShort(stanceKey: string): string {
  switch (stanceKey) {
    case "typhoeus_revelation_8":
      return COMBO_TRIGGER_SHORT_LABELS.revelation_eight_stacks;
    case "camille_ult_hunt":
      return "等追猎";
    case "si_ink_pool":
      return "笔意未结";
    case "ult_p2":
    case "arcane_ult_p2":
      return "等二段";
    case "yvonne_ult":
      return "连射期";
    case "typhoeus_aerial":
      return "浮空期";
    case "forced_controller_lock":
      return "等接管结束";
    case "active_controller":
      return "已主控";
    case "switch_controller":
      return "切人CD";
    case "stance":
    case "liino_cancel":
      return "姿态CD";
    case "mifu_chain_window":
    case "mifu_s2_window":
    case "mifu_s3_window":
      return "派生窗";
    case "mimino_unit_active":
      return "等守备";
    case "purrchena_guard":
      return "等立盾";
    default:
      return "等状态";
  }
}

function formatStanceLockoutDetail(
  stanceKey: string,
  targetName: string,
): string {
  switch (stanceKey) {
    case "typhoeus_revelation_8":
      return targetName
        ? `等待吞噬自然附着攒满 8 点启示解锁 ${targetName} 连携技`
        : "等待吞噬自然附着攒满 8 点启示解锁连携技";
    case "camille_ult_hunt":
      return "等待终结技开启追猎窗口";
    case "si_ink_pool":
      return targetName
        ? `等待 ${targetName} 笔意录伤池结算结束`
        : "等待笔意录伤池结算结束";
    case "ult_p2":
    case "arcane_ult_p2":
      return "等待重击集束解锁二段终结技";
    case "yvonne_ult":
      return targetName
        ? `等待 ${targetName} 冷冻射手连射状态结束`
        : "等待冷冻射手连射状态结束";
    case "typhoeus_aerial":
      return targetName
        ? `等待 ${targetName} 浮空连射状态结束`
        : "等待浮空连射状态结束";
    case "forced_controller_lock":
      return "等待当前干员强制驻场姿态结束后接管主控";
    case "active_controller":
      return targetName
        ? `${targetName} 已是当前驻场主控，无需重复切换`
        : "该干员已是当前驻场主控，无需重复切换";
    case "switch_controller":
      return "等待切换主控冷却结束后接管驻场";
    case "stance":
    case "liino_cancel":
      return "等待姿态切换冷却结束后施放";
    case "mifu_chain_window":
      return "等待当前多段战技派生窗口结束后重新起手";
    case "mimino_unit_active":
      return "等待场上便携式守备单元状态满足条件";
    case "purrchena_guard":
      return "等待立盾庇护姿态满足触发条件";
    default:
      if (
        stanceKey in ALREADY_IN_STANCE_LABELS &&
        !(stanceKey in NEEDS_PRIOR_STATE_LABELS)
      ) {
        return `等待「${formatBadgeLabel(stanceKey)}」状态结束后解锁技能`;
      }
      if (stanceKey in BADGE_KEY_LABELS) {
        return `等待前置状态（${formatBadgeLabel(stanceKey)}）就绪后解锁技能`;
      }
      return "等待前置状态就绪后解锁技能";
  }
}

export function shouldShowCueWaitPill(cue: CueInstructionReport): boolean {
  if (cue.action === "hold" || cue.blockedReason || !cue.waitBefore) {
    return false;
  }
  const { reason, waitCombatMs, waitElapsedMs } = cue.waitBefore;
  switch (reason.kind) {
    case "sp_regen":
      return waitCombatMs >= SP_REGEN_WAIT_MIN_COMBAT_MS;
    case "actor_animation_lock":
    case "global_input_lock":
      return waitCombatMs >= 1100 || waitElapsedMs >= 1500;
    case "combo_trigger":
    case "skill_cooldown":
    case "stance_lockout":
    case "final_strike_unlock":
    case "field_window":
    case "target_stacks":
    case "tactical_energy":
    case "inflight_energy":
    case "inflight_damage_drain":
    case "enemy_reaction_window":
    case "explicit_hold":
      return waitCombatMs >= CAUSAL_WAIT_MIN_COMBAT_MS;
  }
}

function comboWaitLabel(trigger: ComboTriggerKind, squad: readonly string[] = []): string {
  const elements = new Set(squad.map((id) => getCombatOperator(id)?.element));
  const cold = elements.has("Cryst");
  const fire = elements.has("Fire");
  const natural = elements.has("Natural");
  switch (trigger) {
    case "cryst_or_fire_inflict_consumed":
      if (cold !== fire) return cold ? "等吞寒冷" : "等吞灼热";
      break;
    case "target_cryst_or_natural_two_stacks":
      if (cold !== natural) return cold ? "等2层寒冷" : "等2层自然";
      break;
    case "natural_or_two_arts_inflict":
      if (natural) return "等挂自然";
      if (elements.size && !elements.has(undefined)) return "等2层附着";
      break;
    case "target_burning_or_corrupt":
      if (fire !== natural) return fire ? "等燃烧" : "等腐蚀";
      break;
  }
  return COMBO_TRIGGER_SHORT_LABELS[trigger];
}

function resolveSpRegenTarget(ctx: CueWaitDetailContext): {
  targetText: string;
  rangeText: string | null;
} | null {
  const cue = ctx.targetCue;
  if (!cue) return null;
  const spBefore = Math.max(0, cue.spBefore);
  const spCost = Math.max(0, cue.spCost);
  const threshold =
    spCost > 0 && spBefore <= spCost + 25 ? spCost : Math.max(spCost, spBefore);
  if (threshold <= 0) return null;
  const targetText = formatSpBars(threshold);
  const prev =
    cue.programIndex > 0 ? ctx.cueByProgramIdx?.get(cue.programIndex - 1) : undefined;
  const rangeText =
    prev && spBefore > prev.spAfter + 1
      ? `${formatSpBars(prev.spAfter)} → ${formatSpBars(spBefore)}`
      : null;
  return { targetText, rangeText };
}

export function formatCueWaitPill(wait: CueWaitReport, ctx: CueWaitDetailContext = {}): {
  top: string;
  bottom: string;
  isCausal: boolean;
} {
  let actionTop: string | null = null;
  if (wait.aerialAttacks > 0) {
    actionTop = `空射×${wait.aerialAttacks}`;
  } else if (wait.enhancedAttacks > 0 && wait.finalStrikes === 0) {
    actionTop = `连射×${wait.enhancedAttacks}`;
  } else if (wait.hadFinisher && wait.finalStrikes === 0) {
    actionTop = "处决";
  } else if (wait.finalStrikes > 0) {
    actionTop = `重击×${wait.finalStrikes}`;
  } else if (wait.enhancedAttacks > 0) {
    actionTop = `强普×${wait.enhancedAttacks}`;
  }

  const sec = (wait.waitCombatMs / 1000).toFixed(1);
  let reasonShort: string;
  let reasonTop: string | null = null;
  let isCausal = true;
  switch (wait.reason.kind) {
    case "sp_regen": {
      const sp = resolveSpRegenTarget(ctx);
      reasonShort = sp ? `回至${sp.targetText}` : "回技";
      reasonTop = sp ? `回至${sp.targetText}` : "等回技";
      isCausal = false;
      break;
    }
    case "global_input_lock":
      reasonShort = "衔接";
      reasonTop = "等衔接";
      isCausal = false;
      break;
    case "combo_trigger":
      reasonShort = comboWaitLabel(wait.reason.trigger, ctx.squadOperatorIds);
      break;
    case "skill_cooldown":
      reasonShort = `${SKILL_SLOT_LABELS[wait.reason.skill]}CD`;
      reasonTop = `等${SKILL_SLOT_LABELS[wait.reason.skill]}CD`;
      break;
    case "stance_lockout":
      reasonShort = formatStanceLockoutShort(wait.reason.stanceKey);
      break;
    case "final_strike_unlock":
      reasonShort = ctx.targetCue?.action === "ultimate" && ctx.targetCue.formId === "ult_p2"
        ? "解锁二段" : "解锁技能";
      break;
    case "field_window":
      reasonShort = `等${formatFieldKey(wait.reason.fieldKey)}`;
      break;
    case "target_stacks":
      reasonShort = `叠${wait.reason.targetStacks}层`;
      reasonTop = `等叠${wait.reason.targetStacks}层`;
      break;
    case "tactical_energy":
      reasonShort = "等道具回能";
      break;
    case "inflight_energy":
      reasonShort = "在途回能";
      reasonTop = "等在途回能";
      break;
    case "inflight_damage_drain":
      reasonShort = "等命中再收笔";
      break;
    case "enemy_reaction_window":
      reasonShort = "等敌攻";
      break;
    case "actor_animation_lock":
      reasonShort = ctx.targetCue?.action === "plunge" ? "等落位跳劈" : "等收招";
      break;
    case "explicit_hold":
      reasonShort = HOLD_KIND_SHORT_LABELS[wait.reason.holdKind];
      break;
  }

  if (actionTop) {
    return {
      top: actionTop,
      bottom: `+${sec}s ${reasonShort}`,
      isCausal,
    };
  }
  return {
    top: reasonTop ?? reasonShort,
    bottom: `+${sec}s`,
    isCausal,
  };
}

export interface CueWaitDetailContext {
  targetCue?: CueInstructionReport;
  targetOperatorId?: string;
  squadOperatorIds?: readonly string[];
  cueByProgramIdx?: ReadonlyMap<number, CueInstructionReport>;
}

export function formatWaitAttackBreakdown(wait: Pick<
  CueWaitReport,
  "basicStages" | "finalStrikes" | "enhancedAttacks" | "aerialAttacks" | "hadFinisher"
>): string {
  const parts: string[] = [];
  if (wait.enhancedAttacks > 0) parts.push(`强化攻击 ${wait.enhancedAttacks} 次`);
  if (wait.aerialAttacks > 0) parts.push(`浮空连射 ${wait.aerialAttacks} 发`);
  if (wait.basicStages > 0) parts.push(`普攻 ${wait.basicStages} 段`);
  if (wait.finalStrikes > 0) parts.push(`重击 ${wait.finalStrikes} 次`);
  if (wait.hadFinisher) parts.push("失衡处决 1 次");
  return parts.length > 0 ? parts.join(" / ") : "无普攻出手（等待飞行物或动画结算）";
}

function describeStepRef(
  programIndex: number | undefined,
  slot: number | undefined,
  ctx: CueWaitDetailContext,
): string {
  const refCue =
    programIndex != null ? ctx.cueByProgramIdx?.get(programIndex) : undefined;
  if (refCue) {
    const op = resolveOperatorName(refCue.operatorId);
    const act = formatCueActionLabel(
      refCue.operatorId,
      refCue.action,
      refCue.actionKey,
      refCue.variantKey,
    ).shortLabel;
    const prefix = refCue.pressNumber != null ? `#${refCue.pressNumber} ` : "";
    return `${prefix}${op}${act}`;
  }
  if (slot != null) {
    const op = resolveOperatorName(ctx.squadOperatorIds?.[slot]);
    if (op) return op;
  }
  return "";
}

export function formatCueWaitDetail(
  wait: CueWaitReport,
  ctx: CueWaitDetailContext = {},
): {
  timingLine: string;
  reasonLine: string;
  controllerLine: string;
  attackLine: string;
} {
  const combatSec = (wait.waitCombatMs / 1000).toFixed(2);
  const elapsedSec = (wait.waitElapsedMs / 1000).toFixed(2);
  const timingLine = `停表 +${combatSec}s / 实机 +${elapsedSec}s`;

  const ctrlOpId = ctx.squadOperatorIds?.[wait.controllerSlot];
  const ctrlName =
    resolveOperatorName(ctrlOpId) || `${wait.controllerSlot + 1}号位主控`;
  const targetName = resolveOperatorName(ctx.targetCue?.operatorId ?? ctx.targetOperatorId);

  let reasonLine: string;
  switch (wait.reason.kind) {
    case "sp_regen": {
      const sp = resolveSpRegenTarget(ctx);
      const targetSuffix = sp ? `至 ${sp.targetText}` : "";
      const rangeSuffix = sp?.rangeText ? `（${sp.rangeText}）` : "";
      reasonLine =
        wait.finalStrikes > 0
          ? `通过重击与自然恢复补足队伍技力${targetSuffix}${rangeSuffix}`
          : `等待队伍技力自然恢复${targetSuffix}${rangeSuffix}`;
      break;
    }
    case "global_input_lock":
      reasonLine = "等待前一步全局按键衔接窗口完成";
      break;
    case "actor_animation_lock":
      reasonLine = ctx.targetCue?.isOffField
        ? `等 ${targetName} 完成当前技能动作后再施放下一招`
        : `等驻场主控 ${ctrlName} 完成当前技能动作后${ctx.targetCue?.action === "plunge" ? "再起跳下劈" : "再接下一招"}`;
      break;
    case "combo_trigger": {
      const srcRef = describeStepRef(
        wait.reason.sourceProgramIndex,
        wait.reason.sourceSlot,
        ctx,
      );
      const triggerDesc = COMBO_TRIGGER_LABELS[wait.reason.trigger];
      reasonLine = srcRef
        ? `等待 ${srcRef} 达成连携触发条件（${triggerDesc}）`
        : `等待主控 ${ctrlName} 达成连携触发条件（${triggerDesc}）`;
      break;
    }
    case "skill_cooldown":
      reasonLine = `${targetName ? `${targetName} ` : ""}${SKILL_SLOT_FULL_LABELS[wait.reason.skill]}冷却转好后施放`;
      break;
    case "stance_lockout":
      reasonLine = formatStanceLockoutDetail(wait.reason.stanceKey, targetName);
      break;
    case "final_strike_unlock":
      reasonLine = `等待驻场主控累计打出 ${wait.reason.requiredStrikes} 次重击解锁技能`;
      break;
    case "field_window":
      reasonLine = `等待「${formatFieldKey(wait.reason.fieldKey)}」领域展开生效`;
      break;
    case "target_stacks":
      reasonLine = `等待目标叠满 ${wait.reason.targetStacks} 层${TARGET_STATE_LABELS[wait.reason.state]}`;
      break;
    case "tactical_energy": {
      const itemOwner = resolveOperatorName(
        ctx.squadOperatorIds?.[wait.reason.itemSlot],
      );
      reasonLine = itemOwner
        ? `等待 ${itemOwner} 携带的战术道具落地补足终结技能量`
        : "等待战术道具落地补足终结技能量";
      break;
    }
    case "inflight_energy":
      reasonLine = targetName
        ? `等待在途技能命中或耗技转化补足 ${targetName} 终结技能量`
        : "等待在途技能命中或耗技转化补足终结技能量";
      break;
    case "inflight_damage_drain":
      reasonLine = "等待在途多段伤害全部命中入池后再收笔结算";
      break;
    case "enemy_reaction_window":
      reasonLine = "等待敌方蓄力或攻击命中主控触发被动反击窗口";
      break;
    case "explicit_hold":
      reasonLine = wait.reason.holdKind === "custom_duration"
        ? "暂缓按技，主控持续平A" : HOLD_KIND_SHORT_LABELS[wait.reason.holdKind];
      break;
  }

  return {
    timingLine,
    reasonLine,
    controllerLine: `驻场主控：${ctrlName}`,
    attackLine: formatWaitAttackBreakdown(wait),
  };
}

export function getCuePlayerOps(cue: CueInstructionReport): readonly PlayerOperationKind[] {
  return cue.playerOps?.length ? cue.playerOps : cue.playerOp ? [cue.playerOp] : [];
}

export function formatDefenseEvent(event: StepDefenseSupportEvent): string {
  const label = DEFENSE_EVENT_LABELS[event.kind];
  switch (event.kind) {
    case "shield_applied":
      return `${event.targetSlot + 1}号位 ${label} +${Math.round(event.amount)}`;
    case "healed":
      return event.wasFull
        ? `${event.targetSlot + 1}号位 满血治疗`
        : `${event.targetSlot + 1}号位 ${label} +${Math.round(event.amount)}`;
    case "controller_damaged":
      return `${label} −${Math.round(event.amount)}`;
    case "guarded":
      return `${label} ${(event.windowCombatMs / 1000).toFixed(1)}s`;
    default:
      return label;
  }
}

export function formatHealthShield(snap: SlotHealthShieldSnap): string {
  return [
    snap.missingHp > 0 && `缺血 ${Math.ceil(snap.missingHp)}`,
    snap.shield > 0 && `护盾 ${Math.round(snap.shield)}`,
  ].filter(Boolean).join(" / ");
}

export function formatSecondarySummary(summary: SecondaryTargetSummary): string {
  const parts = [`副目标 ×${summary.count}`];
  for (const elem of new Set(summary.inflictions)) {
    const count = summary.inflictions.filter((e) => e === elem).length;
    parts.push(`${ELEM_LABELS[elem]}附着 ×${count}`);
  }
  for (const [label, count] of [
    ["燃烧", summary.burning], ["导电", summary.conduct],
    ["冻结", summary.frozen], ["腐蚀", summary.corrupt],
  ] as const) {
    if (count) parts.push(`${label} ×${count}`);
  }
  return parts.join(" / ");
}

export type StanceCapsuleOperation =
  | Extract<PlayerOperationKind, { kind: "enhanced_basic_stance" }>
  | (Extract<PlayerOperationKind, { kind: "channeled_cast" }> & {
      grantsTransientLink: true;
    });

export function isStanceCapsuleOp(
  op?: PlayerOperationKind | null,
): op is StanceCapsuleOperation {
  if (!op) return false;
  if (op.kind === "enhanced_basic_stance") return true;
  if (op.kind === "channeled_cast") return op.grantsTransientLink;
  return false;
}

export function formatStanceCapsuleWing(
  op: StanceCapsuleOperation,
  isControlledAtEnd = true,
): {
  badge: string;
  directive: string;
  detailLines: string[];
} {
  switch (op.kind) {
    case "enhanced_basic_stance": {
      const effMs =
        op.actualDurationCombatMs > 0
          ? op.actualDurationCombatMs
          : op.durationCombatMs;
      const modeLabel = op.takesForcedControl
        ? "切主控"
        : isControlledAtEnd
          ? "驻场"
          : "待切主控";
      const badge = `${modeLabel} ${(effMs / 1000).toFixed(1)}s`;
      const directive =
        STANCE_DIRECTIVE_LABELS[op.stanceKey] ??
        (op.hasAutoFinisher ? "强普→自动尾刀" : "驻场强化普攻");
      const stanceName = formatBadgeLabel(op.stanceKey);
      return {
        badge,
        directive,
        detailLines: [
          `${stanceName}：设定 ${(op.durationCombatMs / 1000).toFixed(1)}s / 实测 ${(effMs / 1000).toFixed(2)}s`,
          op.takesForcedControl
            ? "自动强制切至主控，结束后保持驻场直至手动切人"
            : isControlledAtEnd
              ? "需该干员处于驻场主控方可打出强化普攻循环"
              : "当前为后台开启姿态，需后续切换该干员为主控方可打出强化普攻循环",
          `落地统计：完成普攻 ${op.chainsCompleted} 套 / 强化段 ${op.enhancedStages} 次${op.hasAutoFinisher ? " / 含自动终结重击" : ""}`,
        ],
      };
    }
    case "channeled_cast": {
      const sec = (op.durationCombatMs / 1000).toFixed(1);
      return {
        badge: `引导 ${sec}s`,
        directive: "引导抢按连击",
        detailLines: [
          `持续引导施法 ${(op.durationCombatMs / 1000).toFixed(2)}s`,
          "引导期间全队享有临时连击，后续战技或终结技请及时抢按",
        ],
      };
    }
  }
}

export function formatCompactOpNote(
  op?: PlayerOperationKind | null,
): { note: string; detailLines: string[] } | null {
  if (!op || isStanceCapsuleOp(op)) return null;
  if (op.kind === "aerial_volley_window") {
    if (op.shotsFired <= 0) return null;
    const note = `点射${op.shotsFired}发`;
    return {
      note,
      detailLines: [
        `浮空连射窗口 ${(op.durationCombatMs / 1000).toFixed(2)}s`,
        `实测发射 ${op.shotsFired}/${op.maxShots} 发猎矢${op.endedWithControllerHeavy ? `（第${op.shotsFired}箭化为主控重击回技）` : ""}`,
      ],
    };
  }
  if (op.kind === "channeled_cast") {
    return {
      note: `引导 ${(op.durationCombatMs / 1000).toFixed(1)}s`,
      detailLines: [
        `持续引导施法 ${(op.durationCombatMs / 1000).toFixed(2)}s`,
        "持续引导期间保持动作完整",
      ],
    };
  }
  return null;
}

export function formatChargeUltSummary(cu: ChargeUltReport): {
  topBadge: string;
  note: string;
  detail: string;
} {
  const topBadge =
    cu.role === "sp_battery"
      ? "+回技"
      : cu.role === "combo_cd_accelerator"
        ? "+减CD"
        : "+挂异常";

  let note: string;
  if (cu.spRecovered >= 5) {
    note = `回${(cu.spRecovered / 100).toFixed(1)}格技力`;
  } else if (cu.comboCdReducedMs > 0) {
    note = `减${Math.round(cu.comboCdReducedMs / 1000)}s连携CD`;
  } else {
    note = "挂异常促连携";
  }

  const details: string[] = [];
  if (cu.spRecovered > 0) {
    details.push(
      `回技 ${formatSpBars(cu.spRecovered)} / 折算全队回能 +${cu.spConvertTeamEnergy.toFixed(1)}`,
    );
  }
  if (cu.comboCdReducedMs > 0) {
    details.push(`缩减友方连携冷却 ${(cu.comboCdReducedMs / 1000).toFixed(1)}s`);
  }
  if (details.length === 0) {
    details.push("施加附着或异常状态以驱动充能期连携循环");
  }
  return {
    topBadge,
    note,
    detail: details.join("；"),
  };
}

export function formatOrbTopTag(
  cue: CueInstructionReport,
  isChargeRow = false,
): { text: string; tone: "off" | "footwork" | "plunge" | "switch" | "charge" } | null {
  if (cue.blockedReason) return null;
  if (
    cue.action === "ultimate" &&
    (isChargeRow || cue.section === "charge_loop" || cue.section === "charge_tail") &&
    cue.chargeUlt
  ) {
    return {
      text: formatChargeUltSummary(cue.chargeUlt).topBadge,
      tone: "charge",
    };
  }
  if (
    cue.action === "pickup" ||
    getCuePlayerOps(cue).some((op) => op.kind === "controller_ground_pickup")
  ) {
    return { text: "主控走位", tone: "footwork" };
  }
  if (cue.action === "plunge") {
    return { text: "主控跳劈", tone: "plunge" };
  }
  if (
    cue.action === "switch_controller" ||
    getCuePlayerOps(cue).some((op) => op.kind === "manual_controller_switch")
  ) {
    return { text: "切主控", tone: "switch" };
  }
  if (cue.isOffField) {
    return { text: "脱手", tone: "off" };
  }
  return null;
}

export function formatOrbEffectiveNote(
  cue: CueInstructionReport,
  opts: { isChargeRow?: boolean } = {},
): string {
  if (
    cue.action === "ultimate" &&
    (opts.isChargeRow || cue.section === "charge_loop" || cue.section === "charge_tail") &&
    cue.chargeUlt
  ) {
    return formatChargeUltSummary(cue.chargeUlt).note;
  }
  const ops = getCuePlayerOps(cue);
  const compactOp = ops.map(formatCompactOpNote).find(Boolean);
  if (compactOp) return compactOp.note;
  const pickup = ops.find((op) => op.kind === "controller_ground_pickup");
  if (pickup) return `拾取 +${(pickup.footworkMs / 1000).toFixed(1)}s`;
  if (cue.action === "pickup") {
    const durMs = Math.max(0, cue.releaseCombatMs - cue.pressCombatMs);
    return durMs > 0
      ? `拾取 +${(durMs / 1000).toFixed(1)}s`
      : "走位拾取";
  }
  if (
    cue.action === "switch_controller" ||
    ops.some((op) => op.kind === "manual_controller_switch")
  ) {
    return "接管主控";
  }
  for (const op of ops) {
    switch (op.kind) {
      case "plunge_field_window":
        return `铺${formatFieldKey(op.fieldKey)}待跳劈`;
      case "final_strike_counter_window":
        if (op.windowKey === "arcane_matrix" || op.windowKey === "ult_p2") {
          return `需${op.requiredFinalStrikes}重击解二段`;
        }
        if (op.windowKey === "xaihi_crystal") {
          return `需${op.requiredFinalStrikes}重击亮连携`;
        }
        return `需${op.requiredFinalStrikes}重击触发`;
      case "guard_counter_window":
        return op.triggeredCounter ? "成功弹反" : "立盾待受击";
    }
  }

  if (cue.action === "hold") {
    const seconds = cue.cueHintSec ?? (cue.releaseCombatMs - cue.pressCombatMs) / 1000;
    return seconds > 0 ? `${seconds}s` : "";
  }
  return "";
}

export function formatTailSpanCard(tail: TailExecutionReport): {
  badge: string;
  summary: string;
  detailLines: string[];
} {
  const sec = (tail.durationCombatMs / 1000).toFixed(1);
  const badge = `驻场收尾 +${sec}s`;
  const op = resolveOperatorName(tail.controllerOperatorId);

  let summary: string;
  if (tail.aerialAttacks > 0) {
    summary = `${op}空射×${tail.aerialAttacks}${tail.finalStrikes > 0 ? "→重击" : ""}`;
  } else if (tail.enhancedAttacks > 0 && tail.hasAutoFinisher) {
    summary = `${op}连射×${tail.enhancedAttacks}→终结重击`;
  } else if (tail.enhancedAttacks > 0 && tail.finalStrikes > 0) {
    summary = `${op}强普×${tail.enhancedAttacks}(重击×${tail.finalStrikes})`;
  } else if (tail.enhancedAttacks > 0) {
    summary = `${op}继续强普×${tail.enhancedAttacks}`;
  } else if (tail.hasAutoFinisher) {
    summary = `${op}等待自动终结重击`;
  } else if (tail.finalStrikes > 0) {
    summary = `${op}打出重击×${tail.finalStrikes}`;
  } else {
    summary = `${op}等待伤害结算`;
  }

  const stanceText = tail.activeStanceKey
    ? `（${formatBadgeLabel(tail.activeStanceKey)}）`
    : "";
  const detailLines = [
    `收尾区间：${(tail.startElapsedMs / 1000).toFixed(2)}s - ${(tail.endElapsedMs / 1000).toFixed(2)}s（停表 +${(tail.durationCombatMs / 1000).toFixed(2)}s）`,
    `驻场主控：${op}${stanceText}`,
    `收尾动作：${formatWaitAttackBreakdown({
      basicStages: tail.basicStages,
      finalStrikes: tail.finalStrikes,
      enhancedAttacks: tail.enhancedAttacks,
      aerialAttacks: tail.aerialAttacks,
      hadFinisher: false,
    })}${tail.hasAutoFinisher ? " / 含姿态自动终结重击" : ""}`,
    "提示：最后一按后请继续驻场输出，切勿提前停手或切人以免丢失尾刀伤害",
  ];

  return { badge, summary, detailLines };
}

export function formatInspectorPreLinkage(
  cue: CueInstructionReport,
  ctx: CueWaitDetailContext,
): string {
  const parts: string[] = [];
  if (cue.linkage) {
    switch (cue.linkage.kind) {
      case "combo_from_trigger": {
        const srcRef = describeStepRef(
          cue.linkage.sourceProgramIndex,
          cue.linkage.sourceSlot,
          ctx,
        );
        const trig = COMBO_TRIGGER_LABELS[cue.linkage.trigger];
        parts.push(srcRef ? `由 ${srcRef} 触发（${trig}）` : `触发条件：${trig}`);
        break;
      }
      case "derived_follow_up": {
        const parentRef = describeStepRef(
          cue.linkage.parentProgramIndex,
          cue.slot,
          ctx,
        );
        const winLabel = formatFollowUpWindowLabel(
          cue.linkage.windowKey,
          cue.operatorId,
          cue.variantKey,
        );
        const prec = cue.linkage.isPreciseTiming ? "，精准衔接窗口" : "";
        parts.push(
          parentRef
            ? `承接 ${parentRef} 派生窗口（${winLabel}${prec}）`
            : `处于 ${winLabel} 派生窗口${prec}`,
        );
        break;
      }
      case "field_interaction": {
        const fieldRef = describeStepRef(
          cue.linkage.fieldProgramIndex,
          cue.linkage.fieldOwnerSlot,
          ctx,
        );
        const rem = (cue.linkage.remainCombatMs / 1000).toFixed(1);
        parts.push(
          `${fieldRef ? `${fieldRef} ` : ""}${formatFieldKey(cue.linkage.fieldKey)}内施放（剩余 ${rem}s）`,
        );
        break;
      }
    }
  }

  if (cue.waitBefore && cue.waitBefore.waitCombatMs >= 100) {
    const wd = formatCueWaitDetail(cue.waitBefore, {
      ...ctx,
      targetCue: cue,
    });
    if (parts.length === 0) {
      parts.push(`${wd.reasonLine}（${wd.timingLine}，${wd.attackLine}）`);
    } else {
      parts.push(`前置等待 ${wd.timingLine}（${wd.attackLine}）`);
    }
  } else if (parts.length === 0) {
    if (cue.programIndex === 0) {
      parts.push("开局起手第 1 步");
    } else {
      const prevRef = describeStepRef(cue.programIndex - 1, undefined, ctx);
      parts.push(prevRef ? `紧接 ${prevRef} 无缝施放` : "紧接上一步施放");
    }
  }

  return parts.join("；");
}

export function formatInspectorHandsOnGuide(
  cue: CueInstructionReport,
  squadOperatorIds: readonly string[],
): string {
  if (cue.action === "hold") {
    const controller = resolveOperatorName(squadOperatorIds[cue.controllerSlotAtPress]) || "主控";
    return `暂缓按技，${controller}持续平A ${formatOrbEffectiveNote(cue)}`.trim();
  }
  const opName = resolveOperatorName(cue.operatorId);
  const notes: string[] = [];

  for (const op of getCuePlayerOps(cue)) {
    if (isStanceCapsuleOp(op)) {
      const wing = formatStanceCapsuleWing(op, cue.controllerSlotAfter === cue.slot);
      notes.push(`[${wing.badge}] ${wing.directive}（${wing.detailLines[2] ?? wing.detailLines[1] ?? ""}）`);
    } else {
      switch (op.kind) {
        case "aerial_volley_window": {
          const compact = formatCompactOpNote(op);
          if (compact) {
            notes.push(
              `[浮空 ${(op.durationCombatMs / 1000).toFixed(1)}s] ${compact.note}（${compact.detailLines[1]}）`,
            );
          } else {
            notes.push(`${opName} 驻场施放技能`);
          }
          break;
        }
        case "channeled_cast":
          notes.push(
            `持续引导施法 ${(op.durationCombatMs / 1000).toFixed(2)}s，持续引导期间保持动作完整`,
          );
          break;
        case "controller_ground_pickup": {
          const ctrl =
            resolveOperatorName(squadOperatorIds[op.controllerSlot]) || "当前主控";
          notes.push(
            `由驻场主控 ${ctrl} 走位触碰地面掉落物（打断当前普攻，耗时 ${(op.footworkMs / 1000).toFixed(2)}s）`,
          );
          break;
        }
        case "manual_controller_switch": {
          const fromOp =
            resolveOperatorName(squadOperatorIds[op.fromSlot]) || `${op.fromSlot + 1}号位`;
          const toOp =
            resolveOperatorName(squadOperatorIds[op.toSlot]) || opName;
          notes.push(`手动将驻场主控从 ${fromOp} 切换至 ${toOp}，接管后续驻场普攻`);
          break;
        }
        case "plunge_field_window":
          notes.push(
            `展开 ${(op.windowCombatMs / 1000).toFixed(1)}s ${formatFieldKey(op.fieldKey)}，保持当前主控在领域内跳跃接普攻打出下落攻击`,
          );
          break;
        case "final_strike_counter_window":
          if (op.windowKey === "arcane_matrix" || op.windowKey === "ult_p2") {
            notes.push(
              `开启 ${(op.windowCombatMs / 1000).toFixed(1)}s ${formatBadgeLabel(op.windowKey)}，需驻场主控打出 ${op.requiredFinalStrikes} 次重击解锁二段终结技`,
            );
          } else if (op.windowKey === "xaihi_crystal") {
            notes.push(
              `召唤 ${(op.windowCombatMs / 1000).toFixed(1)}s 辅晶，需驻场主控打出 ${op.requiredFinalStrikes} 次重击消耗晶球触发连携`,
            );
          } else {
            notes.push(
              `开启 ${(op.windowCombatMs / 1000).toFixed(1)}s ${formatBadgeLabel(op.windowKey)}计数窗口，需驻场主控打出 ${op.requiredFinalStrikes} 次重击触发后续联动`,
            );
          }
          break;
        case "guard_counter_window":
          notes.push(
            op.triggeredCounter && !cue.defenseEvents?.some((event) => event.kind === "counter_triggered")
              ? `举盾 ${(op.windowCombatMs / 1000).toFixed(2)}s 拦截敌方攻击并触发弹反`
              : `在敌方攻击前 ${(op.windowCombatMs / 1000).toFixed(2)}s 内举盾`,
          );
          break;
      }
    }
  }
  if (!notes.length) {
    if (cue.action === "plunge") {
      notes.push("保持当前驻场主控在领域内起跳并按下普攻施放下落攻击");
    } else if (cue.action === "pickup") {
      const ctrl =
        resolveOperatorName(squadOperatorIds[cue.controllerSlotAtPress]) || "当前主控";
      const dur = Math.max(0, cue.releaseCombatMs - cue.pressCombatMs);
      notes.push(
        `由驻场主控 ${ctrl} 走位拾取地面掉落物${dur > 0 ? `（耗时 ${(dur / 1000).toFixed(2)}s）` : ""}`,
      );
    } else if (cue.action === "switch_controller") {
      notes.push(`切换 ${opName} 为驻场主控接管后续普攻`);
    } else if (cue.isOffField && !cue.blockedReason) {
      const ctrl =
        resolveOperatorName(squadOperatorIds[cue.controllerSlotAtPress]) || "当前主控";
      notes.push(`后台脱手施放，不打断驻场主控 ${ctrl} 的当前普攻段数`);
    } else {
      notes.push(`${opName} 驻场施放技能`);
    }
  }

  if (
    cue.action === "ultimate" &&
    (cue.section === "charge_loop" || cue.section === "charge_tail") &&
    cue.chargeUlt
  ) {
    notes.push(`充能期加速收益：${formatChargeUltSummary(cue.chargeUlt).detail}`);
  }
  if (cue.grantsLink) {
    notes.push("赋予全队「连击」层数，下一步高倍率战技或终结技将消耗该加成");
  }
  if (cue.consumedLinkStacks > 0) {
    notes.push(`本步消耗 ${cue.consumedLinkStacks} 层「连击」强化倍率`);
  }

  return notes.join("；");
}

export interface StepSkillOverview {
  name: string;
  description: string;
}

function extractNamedSubParagraph(desc: string, candidates: readonly string[]): {
  matchedName: string;
  body: string;
} | null {
  const lines = desc
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);
  for (const candidate of candidates) {
    const clean = candidate.trim();
    if (clean.length < 2) continue;
    const prefixFull = `${clean}：`;
    const prefixAscii = `${clean}:`;
    for (let i = 0; i < lines.length; i++) {
      const line = lines[i]!;
      if (line === prefixFull || line === prefixAscii) {
        const next = lines[i + 1];
        if (next) return { matchedName: clean, body: next };
      } else if (line.startsWith(prefixFull) || line.startsWith(prefixAscii)) {
        const body = line.slice(clean.length + 1).trim();
        if (body) return { matchedName: clean, body };
      }
    }
  }
  return null;
}

export function resolveStepSkillOverview(
  atlasOp: Pick<AtlasOperator, "skills"> | null | undefined,
  cue: Pick<CueInstructionReport, "operatorId" | "action" | "actionKey" | "variantKey" | "formId" | "linkage">,
  activeStance?: string | null,
): StepSkillOverview | null {
  if (cue.action === "hold") {
    return {
      name: "自定义等待",
      description: "暂缓施放主动技能，期间主控维持常规普攻，待设定条件达成或时长结束后再执行下一步。",
    };
  }
  if (cue.action === "switch_controller") {
    return {
      name: "切换主控",
      description: "将当前场上驻场主控切换为该干员，由其接管后续普攻、重击与走位操作。",
    };
  }
  if (cue.action === "pickup") {
    return {
      name: "走位拾取",
      description: "控制当前主控走位拾取场上掉落物，触发对应干员的拾取增益或技力回复效果。",
    };
  }
  if (cue.action === "plunge") {
    const attackDesc = atlasOp?.skills.attack.desc ?? "";
    const plungePara = extractNamedSubParagraph(attackDesc, ["下落攻击"]);
    const baseDesc =
      plungePara?.body ?? "处于空中或水阵/领域内使用普通攻击，下落并攻击附近敌人。";
    const fieldNote =
      cue.linkage?.kind === "field_interaction"
        ? ` 当前在${formatFieldKey(cue.linkage.fieldKey)}内施放，可提前触发水阵强化巨浪。`
        : "";
    return {
      name: "下落攻击",
      description: `${baseDesc}${fieldNote}`,
    };
  }

  const skill =
    cue.action === "battle"
      ? atlasOp?.skills.battle
      : cue.action === "combo"
        ? atlasOp?.skills.combo
        : cue.action === "ultimate"
          ? atlasOp?.skills.ultimate
          : undefined;
  if (!skill) return null;

  let rawDesc = skill.desc;
  let skillName = skill.name;
  if (activeStance && skill.dualForms?.length) {
    const matched = skill.dualForms.find((f) => f.name === activeStance);
    if (matched?.desc) {
      rawDesc = matched.desc;
      skillName = `${skill.name}（${matched.name}）`;
    }
  }

  const cleanedDesc =
    cue.action === "combo" && skill.triggerHint
      ? stripTriggerSentenceFromDesc(rawDesc, skill.triggerHint)
      : rawDesc.trim();

  const labels = formatCueActionLabel(
    cue.operatorId,
    cue.action,
    cue.actionKey,
    cue.variantKey,
  );
  const isNamedSubForm = Boolean(
    cue.variantKey ||
      (cue.formId && !["battle", "combo", "ult", "ultimate"].includes(cue.formId)),
  );
  if (isNamedSubForm) {
    const subCandidates = [
      labels.shortLabel,
      labels.actionLabel,
      ...labels.actionLabel.split(/\s+/).filter((t) => t.length >= 2),
    ];
    const sub = extractNamedSubParagraph(cleanedDesc, subCandidates);
    if (sub) {
      return {
        name: sub.matchedName === skillName ? skillName : `${skillName} / ${sub.matchedName}`,
        description: sub.body,
      };
    }
  }

  return {
    name: skillName,
    description: cleanedDesc,
  };
}

const NON_OFFENSIVE_BUFF_STATS = new Set<BuffCoverageSpan["stat"]>([
  "dmg_reduction",
  "defense_pct",
  "heal_output",
  "damage_pool",
  "field",
  "link",
]);

function isOffensiveTeamSkillBuff(span: BuffCoverageSpan): boolean {
  if (span.scope === "self") return false;
  if (span.category === "pool" || span.category === "field") return false;
  if (NON_OFFENSIVE_BUFF_STATS.has(span.stat)) return false;
  if (
    span.buffKey.startsWith("wpn_") ||
    span.buffKey.startsWith("suit_") ||
    span.buffKey === "link"
  ) {
    return false;
  }
  return span.endCombatMs > span.startCombatMs + 500;
}

function findCueGrantedSkillBuffSpans(
  cue: Pick<CueInstructionReport, "slot" | "pressCombatMs" | "releaseCombatMs" | "blockedReason">,
  buffSpans: readonly BuffCoverageSpan[] | undefined,
): BuffCoverageSpan[] {
  if (cue.blockedReason || !buffSpans?.length) return [];
  const winStart = cue.pressCombatMs - 60;
  const winEnd = Math.max(cue.releaseCombatMs + 300, cue.pressCombatMs + 900);
  return buffSpans.filter(
    (sp) =>
      sp.ownerSlot === cue.slot &&
      isOffensiveTeamSkillBuff(sp) &&
      sp.startCombatMs >= winStart &&
      sp.startCombatMs <= winEnd,
  );
}

function formatCompactDurationSec(ms: number): string {
  const sec = Math.round(ms / 100) / 10;
  return Number.isInteger(sec) ? `${sec}s` : `${sec.toFixed(1)}s`;
}

function buffCategoryPriority(cat: BuffCoverageSpan["category"]): number {
  if (cat === "amp") return 4;
  if (cat === "vuln") return 3;
  if (cat === "shred") return 2;
  return 1;
}

function buffCategoryShortLabel(cat: BuffCoverageSpan["category"]): string {
  if (cat === "amp") return "增幅";
  if (cat === "vuln") return "脆弱";
  if (cat === "shred") return "减抗";
  return "增益";
}

export function formatUltBuffDurationNote(
  cue: Pick<
    CueInstructionReport,
    "action" | "slot" | "pressCombatMs" | "releaseCombatMs" | "blockedReason"
  >,
  buffSpans: readonly BuffCoverageSpan[] | undefined,
): string {
  if (cue.blockedReason || cue.action !== "ultimate") return "";
  const granted = findCueGrantedSkillBuffSpans(cue, buffSpans);
  if (!granted.length) return "";
  const best = [...granted].sort((a, b) => {
    const prio = buffCategoryPriority(b.category) - buffCategoryPriority(a.category);
    if (prio !== 0) return prio;
    return (a.endCombatMs - a.startCombatMs) - (b.endCombatMs - b.startCombatMs);
  })[0]!;
  const durMs = best.endCombatMs - best.startCombatMs;
  return `${buffCategoryShortLabel(best.category)} ${formatCompactDurationSec(durMs)}`;
}

export interface CueBuffCoverageGroup {
  readonly keys: readonly string[];
  readonly labels: readonly string[];
  readonly category: BuffCoverageSpan["category"];
  readonly startCombatMs: number;
  readonly endCombatMs: number;
  readonly durationCombatMs: number;
  readonly coveredProgramIndices: readonly number[];
  readonly firstPressNumber: number | null;
  readonly lastPressNumber: number | null;
}

export interface CueBuffCoverageSummary {
  readonly groups: readonly CueBuffCoverageGroup[];
  readonly coveredProgramIndices: ReadonlySet<number>;
}

export function computeCueBuffCoverage(
  cue: Pick<
    CueInstructionReport,
    "programIndex" | "slot" | "pressCombatMs" | "releaseCombatMs" | "blockedReason"
  >,
  cues: readonly CueInstructionReport[],
  buffSpans: readonly BuffCoverageSpan[] | undefined,
): CueBuffCoverageSummary {
  const granted = findCueGrantedSkillBuffSpans(cue, buffSpans);
  if (!granted.length) {
    return { groups: [], coveredProgramIndices: new Set<number>() };
  }

  const buckets = new Map<
    string,
    {
      keys: Set<string>;
      labels: Set<string>;
      category: BuffCoverageSpan["category"];
      startCombatMs: number;
      endCombatMs: number;
    }
  >();

  for (const sp of granted) {
    const bucketKey = `${sp.category}|${Math.round(sp.startCombatMs / 150)}|${Math.round(sp.endCombatMs / 150)}`;
    const existing = buckets.get(bucketKey);
    if (existing) {
      existing.keys.add(sp.buffKey);
      existing.labels.add(formatBuffKey(sp.buffKey));
      existing.startCombatMs = Math.min(existing.startCombatMs, sp.startCombatMs);
      existing.endCombatMs = Math.max(existing.endCombatMs, sp.endCombatMs);
    } else {
      buckets.set(bucketKey, {
        keys: new Set([sp.buffKey]),
        labels: new Set([formatBuffKey(sp.buffKey)]),
        category: sp.category,
        startCombatMs: sp.startCombatMs,
        endCombatMs: sp.endCombatMs,
      });
    }
  }

  const allCovered = new Set<number>();
  const groups: CueBuffCoverageGroup[] = [];

  for (const bucket of [...buckets.values()].sort(
    (a, b) => buffCategoryPriority(b.category) - buffCategoryPriority(a.category),
  )) {
    const coveredIndices: number[] = [];
    let firstPress: number | null = null;
    let lastPress: number | null = null;
    for (const other of cues) {
      if (other.programIndex === cue.programIndex || other.blockedReason) continue;
      if (
        other.pressCombatMs < bucket.startCombatMs - 200 ||
        other.pressCombatMs > bucket.endCombatMs + 250
      ) {
        continue;
      }
      if (!other.coveredBuffs.some((k) => bucket.keys.has(k))) continue;
      coveredIndices.push(other.programIndex);
      allCovered.add(other.programIndex);
      if (other.pressNumber != null) {
        if (firstPress == null) firstPress = other.pressNumber;
        lastPress = other.pressNumber;
      }
    }
    groups.push({
      keys: [...bucket.keys],
      labels: [...bucket.labels],
      category: bucket.category,
      startCombatMs: bucket.startCombatMs,
      endCombatMs: bucket.endCombatMs,
      durationCombatMs: Math.max(0, bucket.endCombatMs - bucket.startCombatMs),
      coveredProgramIndices: coveredIndices,
      firstPressNumber: firstPress,
      lastPressNumber: lastPress,
    });
  }

  return { groups, coveredProgramIndices: allCovered };
}

export function resolveBuffRemainingCombatMs(
  buffKey: string,
  cue: Pick<CueInstructionReport, "pressCombatMs">,
  buffSpans: readonly BuffCoverageSpan[] | undefined,
): number | null {
  if (!buffSpans?.length) return null;
  let bestRemain: number | null = null;
  for (const sp of buffSpans) {
    if (sp.buffKey !== buffKey) continue;
    if (sp.startCombatMs > cue.pressCombatMs + 350) continue;
    const remain = sp.endCombatMs - cue.pressCombatMs;
    if (remain < 100) continue;
    if (sp.endCombatMs - sp.startCombatMs > 30_500) continue;
    if (bestRemain == null || remain > bestRemain) bestRemain = remain;
  }
  return bestRemain;
}
