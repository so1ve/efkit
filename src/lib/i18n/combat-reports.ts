import type {
  BuffCoverageSpan,
  CueSectionReport,
  CycleSummaryKind,
  DamageBreakdownReport,
  LimitingCastKind,
  MasteryHighlight,
  ModifierSourceEntry,
  SkillMasteryEntryReport,
  SkillSlotKey,
  SlotChargeReport,
} from "#lib/domains/combat/api.gen";
import {
  getCombatCatalog,
  getEquipById,
  isCombatCatalogLoaded,
} from "#lib/domains/combat/catalog";
import { formatModifierSourceLabel } from "./combat-buff-keys";
import {
  ELEM_LABELS,
  PROGRAM_SECTION_LABELS,
  SKILL_SLOT_LABELS,
} from "./combat-core";

function formatPctClean(pct: number): string {
  return Math.abs(pct - Math.round(pct)) < 0.05
    ? `${Math.round(pct)}%`
    : `${pct.toFixed(1)}%`;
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
  return points < 0
    ? `缺 ${(-points).toFixed(1)} 百分点`
    : `余 +${points.toFixed(1)} 百分点`;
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

export function formatPhaseTitle(section: CueSectionReport): string {
  return PROGRAM_SECTION_LABELS[section.kind];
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
  const label = formatModifierSourceLabel(entry.key);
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

function formatMasteryHighlight(h: MasteryHighlight): string {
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
