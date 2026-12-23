import type { TacticalItemTriggerReport } from "#lib/domains/combat/api.gen";
import type { CombatPrebattlePotion, CombatTacticalItem, PrebattlePotionCategory } from "#lib/domains/combat/catalog";

export const PREBATTLE_POTION_CATEGORY_LABELS: Record<PrebattlePotionCategory, string> = {
  atk: "攻击",
  dmg: "增伤",
  crit: "暴击",
  charge: "充能",
  cdr: "连携冷却",
  attrs: "全能力",
};

export const CONSUMABLE_LABELS = {
  tactical: "战术物品（战中自动回能）",
  potion: "战前料理 / 秘剂（300s 面板增益）",
  noTactical: "未佩戴",
  noPotion: "未使用",
  removeTactical: "无佩戴",
  removePotion: "不使用",
  clearTactical: "卸下战术物品",
  clearPotion: "清除战前料理 / 秘剂",
  syncPotion: "同步全队",
  allCategories: "全部",
  filterCategories: "料理与秘剂分类",
  ineligible: "该干员仅能通过自身技能获取终结技能量，佩戴回能战术物品不会触发。",
  manualStats: "自定义额外面板",
  clearAll: "清除全队消耗品",
  triggerLog: "战中战术物品触发记录",
  flatAttack: "固定攻",
  chargeBadge: "药",
  chargeDetail: "药品",
};

export function formatEquippedConsumables(count: number): string {
  return `含药品佩戴 (${count})`;
}

export function formatTacticalItemSummary(item: CombatTacticalItem): string {
  return `${item.isTeam ? "全队" : "单人"} +${(item.energyRatio * 100).toFixed(0)}% 能量 / ${item.charges}次`;
}

export function formatTacticalItemRule(item: CombatTacticalItem): string {
  return `能量 <${(item.thresholdRatio * 100).toFixed(0)}% 自动触发 / 读条 ${item.castTimeSec}s / 冷却 ${item.cooldownSec}s / 耗尽后 ${item.recoverTimeSec}s 恢复 1 次`;
}

export function formatPrebattlePotionEffects(potion: CombatPrebattlePotion): string[] {
  const effects: [label: string, value: number, percent: boolean][] = [
    ["攻击", potion.atkPct, true],
    ["攻击", potion.flatAtk, false],
    ["全伤害", potion.allDmgBonus, true],
    ["物理伤害", potion.physDmgBonus, true],
    ["暴击", potion.critRate, true],
    ["终结技充能", potion.ultChargeEff, true],
    ["连携冷却", potion.comboCdMult - 1, true],
    ["全能力", potion.allAttrs, false],
    ["防御", potion.defPct, true],
  ];
  return effects.filter(([, value]) => value !== 0).map(([label, value, percent]) =>
    `${label} ${value > 0 ? "+" : ""}${percent ? `${(value * 100).toFixed(1)}%` : value}`,
  );
}

export function formatTacticalItemTriggerEnergy(event: TacticalItemTriggerReport, ultimate = false): string {
  return `${event.isTeam ? "全队 " : ""}+${(event.energyRatio * 100).toFixed(0)}% ${ultimate ? "终结技能量" : "能量"}`;
}

export function formatTacticalItemTriggerTime(event: TacticalItemTriggerReport, digits: number): string {
  return `${(event.triggerElapsedMs / 1000).toFixed(digits)}s → ${(event.landElapsedMs / 1000).toFixed(digits)}s`;
}

export function formatTacticalItemTriggerTitle(name: string, event: TacticalItemTriggerReport, use: number): string {
  return `${name} 第${use}次 (${formatTacticalItemTriggerTime(event, 2)}) ${formatTacticalItemTriggerEnergy(event, true)}`;
}
