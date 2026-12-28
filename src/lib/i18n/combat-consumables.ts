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
  sectionTitle: "消耗品",
  tactical: "战术物品",
  potion: "战前料理 / 秘剂",
  potionShort: "战前料理",
  auto: "自动配药",
  autoScopeTitle: "自动配药范围",
  autoScopeTrigger: "按干员或槽位配置自动配药",
  autoHelp: "可一键全队自动配药，或按干员与槽位分别开启自动推荐",
  autoOption: "自动推荐",
  autoAll: "全队自动",
  autoTacticalOnly: "仅战术物品",
  autoPotionOnly: "仅战前药",
  autoOff: "关闭自动",
  autoOperator: "本干员自动",
  autoPending: "自动推荐",
  autoNoneShort: "无需",
  disableAuto: "关闭全部自动配药",
  noTactical: "未佩戴",
  noPotion: "未使用",
  autoRecommended: "自动推荐",
  currentRecommended: "当前推荐",
  locked: "手动指定",
  syncPotion: "同步全队",
  allCategories: "全部",
  filterCategories: "料理与秘剂分类",
  ineligible: "该干员仅能通过自身技能获取终结技能量，佩戴回能战术物品不会触发。",
  ineligibleShort: "不吃回能",
  manualStats: "自定义额外面板",
  clearAll: "清除全队消耗品",
  clearManual: "清除手动指定药品",
  lockedPill: "锁药品",
  equippedPill: "含药品",
  allSquadBadge: "全队",
  triggerLog: "战中战术物品触发记录",
  flatAttack: "固定攻",
  chargeBadge: "药",
  chargeDetail: "药品",
};

export const CONSUMABLE_EDITOR_LABELS = {
  tactical: {
    label: CONSUMABLE_LABELS.tactical,
    shortLabel: "战术",
    empty: CONSUMABLE_LABELS.noTactical,
    autoEmpty: "自动（无需佩戴）",
    remove: "未佩戴",
    enableAuto: "开启战术物品自动推荐",
    disableAuto: "关闭战术物品自动推荐",
    switchToAuto: "已手动指定，点击改由自动推荐",
    clearManual: "卸下战术物品",
  },
  potion: {
    label: CONSUMABLE_LABELS.potion,
    shortLabel: "料理",
    empty: CONSUMABLE_LABELS.noPotion,
    autoEmpty: "自动（未使用）",
    remove: "不使用",
    enableAuto: "开启战前料理 / 秘剂自动推荐",
    disableAuto: "关闭战前料理 / 秘剂自动推荐",
    switchToAuto: "已手动指定，点击改由自动推荐",
    clearManual: "清除战前料理 / 秘剂",
  },
};

export const CONSTRAINT_LABELS = {
  mainControl: "锁主控",
  role: "锁定位",
  weapon: "锁武器",
  equip: "锁金装",
  policies: "高级约束",
  customProgram: "自定义轴",
  clearMainControl: "解除主控锁定",
  clearRoles: "解除定位锁定",
  clearWeapons: "解除武器锁定",
  clearEquips: "解除金装锁定",
  clearPolicies: "清除高级约束",
  exitCustomProgram: "恢复自动排轴",
  clearAll: "全部解锁",
  group: "当前锁定与约束",
  loadoutLocked: "已锁定当前推荐配装",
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
