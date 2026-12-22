export const EMPTY_CELL = "-";

export const WEAPON_TYPE_LABEL: Record<number, string> = {
  1: "单手剑",
  2: "施术单元",
  3: "双手剑",
  5: "长柄武器",
  6: "手铳",
};

export const ELITE_LABELS = ["E0", "E1", "E2", "E3", "E4"] as const;
export const BREAK_LABELS = ["突0", "突1", "突2", "突3", "突4"] as const;

export function rarityColorVar(rarity: number): string {
  if (rarity >= 6) return "var(--rarity-6)";
  if (rarity === 5) return "var(--rarity-5)";
  if (rarity === 4) return "var(--rarity-4)";
  return "var(--cat-op)";
}

export function formatWan(val: number): string {
  if (val <= 0) return "0";
  if (val < 10_000) return `${(val / 1000).toFixed(1)}千`;
  return `${(val / 10_000).toFixed(1)}万`;
}

export interface FormattedAttrMod {
  label: string;
  shortLabel: string;
  valueText: string;
  tone: "attr" | "special" | "charge";
}

interface AttrModMeta {
  label: string;
  shortLabel: string;
  isPercent: boolean;
  tone: "attr" | "special" | "charge";
}

const ATTR_MOD_TABLE: Record<string, AttrModMeta> = {
  Str: { label: "力量", shortLabel: "力量", isPercent: false, tone: "attr" },
  Agi: { label: "敏捷", shortLabel: "敏捷", isPercent: false, tone: "attr" },
  Wisd: { label: "智识", shortLabel: "智识", isPercent: false, tone: "attr" },
  Will: { label: "意志", shortLabel: "意志", isPercent: false, tone: "attr" },
  Main: { label: "主能力", shortLabel: "主能力", isPercent: false, tone: "attr" },
  Sub: { label: "副能力", shortLabel: "副能力", isPercent: false, tone: "attr" },
  Atk: { label: "攻击力", shortLabel: "攻击", isPercent: false, tone: "attr" },
  AtkPct: { label: "攻击力", shortLabel: "攻击", isPercent: true, tone: "special" },
  MaxHp: { label: "生命值", shortLabel: "生命", isPercent: false, tone: "attr" },
  MaxHpPct: { label: "生命值", shortLabel: "生命", isPercent: true, tone: "attr" },
  Def: { label: "防御力", shortLabel: "防御", isPercent: false, tone: "attr" },
  CriticalRate: { label: "暴击率", shortLabel: "暴击", isPercent: true, tone: "special" },
  CriticalDamageIncrease: { label: "暴击伤害", shortLabel: "暴伤", isPercent: true, tone: "special" },
  UltimateSpGainScalar: { label: "终结技充能效率", shortLabel: "充能", isPercent: true, tone: "charge" },
  PhysicalAndSpellInflictionEnhance: { label: "源石技艺强度", shortLabel: "技艺", isPercent: false, tone: "special" },
  SpellInflictionEnhance: { label: "源石技艺强度", shortLabel: "技艺", isPercent: false, tone: "special" },
  ArtsIntensity: { label: "源石技艺强度", shortLabel: "技艺", isPercent: false, tone: "special" },
  NormalAttackDamageIncrease: { label: "普通攻击伤害", shortLabel: "普攻", isPercent: true, tone: "special" },
  NormalSkillDamageIncrease: { label: "战技伤害", shortLabel: "战技", isPercent: true, tone: "special" },
  BattleSkillDamageIncrease: { label: "战技伤害", shortLabel: "战技", isPercent: true, tone: "special" },
  ComboSkillDamageIncrease: { label: "连携技伤害", shortLabel: "连携", isPercent: true, tone: "special" },
  UltimateSkillDamageIncrease: { label: "终结技伤害", shortLabel: "终结", isPercent: true, tone: "special" },
  AllSkillDamageIncrease: { label: "所有技能伤害", shortLabel: "全技", isPercent: true, tone: "special" },
  AllDamageIncrease: { label: "全伤害", shortLabel: "全伤", isPercent: true, tone: "special" },
  PhysicalDamageIncrease: { label: "物理伤害", shortLabel: "物理", isPercent: true, tone: "special" },
  SpellDamageIncrease: { label: "法术伤害", shortLabel: "法术", isPercent: true, tone: "special" },
  FireDamageIncrease: { label: "灼热伤害", shortLabel: "灼热", isPercent: true, tone: "special" },
  CrystDamageIncrease: { label: "寒冷伤害", shortLabel: "寒冷", isPercent: true, tone: "special" },
  PulseDamageIncrease: { label: "电磁伤害", shortLabel: "电磁", isPercent: true, tone: "special" },
  NaturalDamageIncrease: { label: "自然伤害", shortLabel: "自然", isPercent: true, tone: "special" },
  FireAndNaturalDamageIncrease: { label: "灼热/自然伤害", shortLabel: "灼热/自然", isPercent: true, tone: "special" },
  CrystAndPulseDamageIncrease: { label: "寒冷/电磁伤害", shortLabel: "寒冷/电磁", isPercent: true, tone: "special" },
  DamageToBrokenUnitIncrease: { label: "对失衡目标伤害", shortLabel: "破防伤", isPercent: true, tone: "special" },
  BrokenDamageIncrease: { label: "对失衡目标伤害", shortLabel: "破防伤", isPercent: true, tone: "special" },
  PoiseDamageIncrease: { label: "失衡效率", shortLabel: "失衡", isPercent: true, tone: "special" },
  HealOutputIncrease: { label: "治疗效率", shortLabel: "治疗", isPercent: true, tone: "special" },
  HealTakenIncrease: { label: "受治疗加成", shortLabel: "受疗", isPercent: true, tone: "special" },
};

function fmtPct(v: number): string {
  return `+${(v * 100).toFixed(1).replace(/\.0$/, "")}%`;
}

export function formatAttrMod(
  attr: string,
  rawVal: number,
  mainLabel = "主能力",
  subLabel = "副能力",
): FormattedAttrMod | null {
  if (!rawVal) return null;
  if (attr === "AllDamageTakenScalar" || attr === "DamageTakenScalar") {
    const red = Math.max(0, 1 - rawVal);
    if (red <= 0) return null;
    return { label: "全伤害减免", shortLabel: "减伤", valueText: fmtPct(red), tone: "special" };
  }
  const meta = ATTR_MOD_TABLE[attr];
  if (!meta) {
    const isPct = Math.abs(rawVal) < 2;
    return {
      label: attr,
      shortLabel: attr,
      valueText: isPct ? fmtPct(rawVal) : `+${Math.round(rawVal)}`,
      tone: "special",
    };
  }
  const label = attr === "Main" ? mainLabel : attr === "Sub" ? subLabel : meta.label;
  const shortLabel = attr === "Main" ? mainLabel : attr === "Sub" ? subLabel : meta.shortLabel;
  const isPct =
    meta.isPercent ||
    ((attr === "Main" || attr === "Sub" || attr === "Atk") && Math.abs(rawVal) < 2) ||
    (attr === "MaxHp" && Math.abs(rawVal) < 5);
  const tone =
    (attr === "Main" || attr === "Sub" || attr === "Atk") && isPct ? "special" : meta.tone;
  return {
    label,
    shortLabel,
    valueText: isPct ? fmtPct(rawVal) : `+${Math.round(rawVal)}`,
    tone,
  };
}

export function downloadJson(filename: string, data: unknown): void {
  const blob = new Blob([JSON.stringify(data, null, 2)], { type: "application/json" });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
