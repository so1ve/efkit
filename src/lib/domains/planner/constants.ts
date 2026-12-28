export const DEFAULT_DAILY_SANITY = 200;

export type GoalPresetId = "combat_80" | "core_m3" | "grad_90" | "base_e4";

export const PROTOCOL_STAGE_STAMINA = 80;
export const CURRENCY_EXP_UNIT_VALUE = 10_000;

export interface CurrencyExpStageMeta {
  readonly itemId: string;
  readonly unit: "本" | "万";
  readonly rawPerRun: number;
  readonly unitsPerRun: number;
  readonly staminaPerRun: number;
  readonly dungeonName: string;
  readonly partLabel: string;
  readonly icon: string;
}

export const CURRENCY_EXP_STAGES = {
  combatExp: {
    itemId: "item_expcard_stage1_high",
    unit: "本",
    rawPerRun: 170_000,
    unitsPerRun: 17,
    staminaPerRun: PROTOCOL_STAGE_STAMINA,
    dungeonName: "协议空间 干员经验（噩梦昭显之地）",
    partLabel: "作战记录",
    icon: "/images/items/item_expcard_stage1_high.png",
  },
  cognitiveExp: {
    itemId: "item_expcard_stage2_high",
    unit: "本",
    rawPerRun: 68_000,
    unitsPerRun: 6.8,
    staminaPerRun: PROTOCOL_STAGE_STAMINA,
    dungeonName: "协议空间 干员经验（噩梦昭显之地）",
    partLabel: "认知载体",
    icon: "/images/items/item_expcard_stage2_high.png",
  },
  weaponExp: {
    itemId: "item_weapon_expcard_high",
    unit: "本",
    rawPerRun: 170_000,
    unitsPerRun: 17,
    staminaPerRun: PROTOCOL_STAGE_STAMINA,
    dungeonName: "协议空间 武器经验（铳匠们的埋骨冢）",
    partLabel: "武器经验",
    icon: "/images/items/item_weapon_expcard_high.png",
  },
  tcreds: {
    itemId: "item_gold",
    unit: "万",
    rawPerRun: 34_000,
    unitsPerRun: 3.4,
    staminaPerRun: PROTOCOL_STAGE_STAMINA,
    dungeonName: "协议空间 钱币收集（金币之祝）",
    partLabel: "折金票",
    icon: "/images/items/item_gold.png",
  },
} as const satisfies Record<string, CurrencyExpStageMeta>;

export const EXP_EQUIV_PER_SANITY =
  CURRENCY_EXP_STAGES.combatExp.rawPerRun / CURRENCY_EXP_STAGES.combatExp.staminaPerRun;
export const COGNITIVE_EQUIV_FACTOR =
  CURRENCY_EXP_STAGES.combatExp.rawPerRun / CURRENCY_EXP_STAGES.cognitiveExp.rawPerRun;
export const TCREDS_PER_SANITY =
  CURRENCY_EXP_STAGES.tcreds.rawPerRun / CURRENCY_EXP_STAGES.tcreds.staminaPerRun;
