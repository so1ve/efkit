import rawCombatCatalog from "../../data/combat-catalog.json";

export type CombatElement = "Physical" | "Fire" | "Pulse" | "Cryst" | "Natural";
export type AttrKey = "str" | "agi" | "wisd" | "will";
export type CombatRole = "main_dps" | "sub_dps" | "battery" | "support";
export type BattleSkillRule = "auto" | "max_stack" | "conserve";
export type UltRule = "align_burst" | "asap";
export type StartMode = "cold" | "hot";

export type TimelineActionKind =
  | "attack_chain"
  | "plunging_attack"
  | "battle_skill"
  | "liino_toggle"
  | "stance_cancel"
  | "combo_skill"
  | "ultimate_skill"
  | "ultimate_p2"
  | "field_pickup"
  | "finisher"
  | "wait_sp";

export interface RotationStepSpec {
  id: string;
  operatorName: string;
  kind: TimelineActionKind;
  /** Wait duration in seconds when kind === "wait_sp" */
  waitSeconds?: number;
  /** Optional explicit phase & round grouping preserved from Rust Beam-Search solver */
  phase?: "charge" | "ready" | "setup" | "burst";
  roundKey?: string;
  roundLabel?: string;
}

export interface EnemyTargetConfig {
  enemyId: string;
  level: number;
  def: number;
  res: Record<CombatElement, number>;
}

export const ELEMENT_LABELS: Record<CombatElement, string> = {
  Physical: "物理",
  Fire: "灼热",
  Pulse: "电磁",
  Cryst: "寒冷",
  Natural: "自然",
};

export const ELEMENT_COLORS: Record<CombatElement, string> = {
  Physical: "var(--ink-secondary)",
  Fire: "#d94e34",
  Pulse: "#c78d0a",
  Cryst: "#2d87b8",
  Natural: "#2c9665",
};

export const ATTR_LABELS: Record<AttrKey, string> = {
  str: "力量",
  agi: "敏捷",
  wisd: "智识",
  will: "意志",
};

export const ROLE_LABELS: Record<CombatRole, string> = {
  main_dps: "核心主C",
  sub_dps: "速切副C",
  battery: "充能回技",
  support: "增伤减抗",
};

export const TIMELINE_ACTION_LABELS: Record<TimelineActionKind, string> = {
  attack_chain: "普攻连段 + 重击",
  plunging_attack: "下落攻击（引爆水阵）",
  battle_skill: "战技",
  liino_toggle: "开关战技（耗0.25格刷充能）",
  stance_cancel: "收笔 / 提前引爆",
  combo_skill: "连携技",
  ultimate_skill: "终结技",
  ultimate_p2: "二段大招（破晦诀明）",
  field_pickup: "顺路拾武 / 捡点心",
  finisher: "失衡处决",
  wait_sp: "走位攒技力 / 等CD",
};

/**
 * Formats internal 0..300 SP points into Endfield HUD SP bars (`1 格 = 100 技力`, max `3 格`).
 */
export function formatSpBars(spPoints: number, withUnit = true): string {
  const bars = Math.max(0, spPoints) / 100;
  let numStr: string;
  if (Math.abs(bars - Math.round(bars)) < 0.04) {
    numStr = String(Math.round(bars));
  } else if (Math.abs(bars * 4 - Math.round(bars * 4)) < 0.04 && bars < 1) {
    numStr = bars.toFixed(2).replace(/0$/, "");
  } else {
    numStr = bars.toFixed(1).replace(/\.0$/, "");
  }
  return withUnit ? `${numStr}格` : numStr;
}

export interface CombatSubSkill {
  id: string;
  icon?: string;
  costType: number;
  costValue: number;
  cds: number[];
  levels: Record<string, number>[];
}

export interface CombatSkillEntry {
  name: string;
  icon: string;
  desc: string;
  triggerHint: string;
  tags: string[];
  spCost: number;
  ultCost: number;
  cd: number;
  subSkills: CombatSubSkill[];
  dualForms?: Array<{ name: string; desc: string; tags: string[] }>;
}

export interface CombatTalentTier {
  name: string;
  level: number;
  breakStage: number;
  desc: string;
  tags: string[];
  bb: Record<string, number>;
}

export interface CombatPotentialBbMod {
  slot: "attack" | "battle" | "combo" | "ultimate";
  key: string;
  op: "add" | "mul" | "set";
  value: number;
}

export interface CombatPotentialTier {
  level: number;
  name: string;
  desc: string;
  attrMods: Array<{ attr: string; value: number }>;
  ultCostMult?: number;
  comboCdDelta?: number;
  bbMods?: CombatPotentialBbMod[];
}

export interface CombatCatalogOperator {
  id: string;
  name: string;
  rarity: number;
  element: CombatElement;
  profession: number;
  weaponType: number;
  mainAttr: AttrKey;
  subAttr: AttrKey;
  recommendedWeapons: string[];
  defaultWeaponId: string;
  attrNodeBonuses: [number, number, number, number];
  baseCurves: {
    atk: number[];
    hp: number[];
    str: number[];
    agi: number[];
    wisd: number[];
    will: number[];
  };
  skills: {
    attack: CombatSkillEntry;
    battle: CombatSkillEntry;
    combo: CombatSkillEntry;
    ultimate: CombatSkillEntry;
  };
  talents: CombatTalentTier[][];
  potentials?: CombatPotentialTier[];
}

export interface CombatCatalogWeaponSkill {
  id: string;
  name: string;
  desc: string;
  rawDesc: string;
  tags: string[];
  ranks: Record<string, number>[];
}

export interface CombatCatalogWeapon {
  id: string;
  name: string;
  rarity: number;
  weaponType: number;
  icon: string;
  baseAtk: number[];
  skills: CombatCatalogWeaponSkill[];
}

export interface CombatEquipSuit {
  id: string;
  name: string;
  equipCount: number;
  skillId: string;
  desc: string;
  tags: string[];
  bb: Record<string, number>;
}

export interface CombatT4Equip {
  id: string;
  name: string;
  /** 0 = 护甲, 1 = 护手, 2 = 配件 */
  part: number;
  suitId: string;
  mods: Array<{
    attr: string;
    values: [number, number, number, number];
  }>;
}

export interface CombatEnemyTemplate {
  id: string;
  name: string;
  tier: "dummy" | "boss" | "elite";
  def: number;
  poise: number;
  breakAtb: number;
  res: Record<CombatElement, number>;
  hpByLevel: number[];
}

export interface CombatCatalog {
  version: string;
  battleConst: {
    atkRateOfMain: number;
    atkRateOfSub: number;
    efficiencyOfDEF: number;
    maxResistance: number;
    equipEnhanceRatios: number[];
  };
  operators: Record<string, CombatCatalogOperator>;
  weapons: Record<string, CombatCatalogWeapon>;
  suits: Record<string, CombatEquipSuit>;
  t4Equips: CombatT4Equip[];
  enemies: CombatEnemyTemplate[];
}

/**
 * Normalizes interpuncts (\u00b7) to plain spaces once at catalog ingress so
 * downstream simulation labels and UI views never need defensive string stripping.
 */
function normalizeCatalogStrings<T>(value: T): T {
  if (typeof value === "string") {
    return (value.includes("\u00b7")
      ? value.replace(/\u00b7/g, " ")
      : value) as unknown as T;
  }
  if (Array.isArray(value)) {
    return value.map((item) => normalizeCatalogStrings(item)) as unknown as T;
  }
  if (value && typeof value === "object") {
    const out: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(value as Record<string, unknown>)) {
      out[k] = normalizeCatalogStrings(v);
    }
    return out as T;
  }
  return value;
}

export const COMBAT_CATALOG: CombatCatalog = normalizeCatalogStrings(
  rawCombatCatalog as unknown as CombatCatalog
);

export const EQUIP_BY_ID = new Map<string, CombatT4Equip>(
  COMBAT_CATALOG.t4Equips.map((e) => [e.id, e])
);

export const EQUIPS_BY_PART: Record<0 | 1 | 2, CombatT4Equip[]> = {
  0: COMBAT_CATALOG.t4Equips.filter((e) => e.part === 0),
  1: COMBAT_CATALOG.t4Equips.filter((e) => e.part === 1),
  2: COMBAT_CATALOG.t4Equips.filter((e) => e.part === 2),
};

export const RESISTANCE_GRADES: readonly {
  grade: string;
  label: string;
  value: number;
  multiplierLabel: string;
}[] = [
  { grade: "弱点", label: "弱点 (-20)", value: -20, multiplierLabel: "120%" },
  { grade: "D", label: "D级 (0)", value: 0, multiplierLabel: "100%" },
  { grade: "C", label: "C级 (20)", value: 20, multiplierLabel: "80%" },
  { grade: "B", label: "B级 (35)", value: 35, multiplierLabel: "65%" },
  { grade: "A", label: "A级 (50)", value: 50, multiplierLabel: "50%" },
  { grade: "S", label: "S级 (70)", value: 70, multiplierLabel: "30%" },
];

export function resistanceToGrade(res: number): string {
  if (res < 0) return "弱点";
  if (res <= 5) return "D";
  if (res <= 25) return "C";
  if (res <= 42) return "B";
  if (res <= 58) return "A";
  return "S";
}

export function getSkillBlackboard(
  skill: CombatSkillEntry | undefined,
  subIndex: number,
  level: number,
  operatorName?: string,
  potentialLevel = 0,
  slotKey?: "attack" | "battle" | "combo" | "ultimate"
): Record<string, number> {
  const sub = skill?.subSkills?.[subIndex];
  if (!sub || !sub.levels.length) return {};
  const idx = Math.max(0, Math.min(sub.levels.length - 1, Math.round(level) - 1));
  const base = sub.levels[idx] ?? {};
  if (!operatorName || potentialLevel <= 0 || !slotKey) return base;
  const pots = COMBAT_CATALOG.operators[operatorName]?.potentials;
  if (!pots?.length) return base;
  const out: Record<string, number> = { ...base };
  for (const p of pots) {
    if (p.level > potentialLevel || !p.bbMods) continue;
    for (const mod of p.bbMods) {
      if (mod.slot !== slotKey) continue;
      if (mod.op === "add") {
        out[mod.key] = (out[mod.key] ?? 0) + mod.value;
      } else if (mod.op === "mul") {
        if (out[mod.key] !== undefined) {
          out[mod.key] = out[mod.key] * mod.value;
        }
      } else if (mod.op === "set") {
        out[mod.key] = mod.value;
      }
    }
  }
  return out;
}

export function getSkillCooldown(
  skill: CombatSkillEntry | undefined,
  level: number
): number {
  const sub = skill?.subSkills?.[0];
  if (!sub || !sub.cds.length) return skill?.cd ?? 0;
  if (sub.cds.length === 1) return sub.cds[0];
  const idx = Math.max(0, Math.min(sub.cds.length - 1, Math.round(level) - 1));
  return sub.cds[idx] ?? skill?.cd ?? 0;
}

export function resolveStepSkillIcon(
  operatorName: string,
  kind: TimelineActionKind,
  actionLabel?: string
): string {
  const op = COMBAT_CATALOG.operators[operatorName];
  if (!op) return "/images/skills/icon_attack_sword.png";

  if (kind === "plunging_attack") {
    return "/images/skills/icon_attackskillbig_down.png";
  }
  if (kind === "attack_chain" || kind === "finisher") {
    return op.skills.attack.icon;
  }
  if (kind === "combo_skill") {
    return op.skills.combo.icon;
  }
  if (kind === "ultimate_p2") {
    return (
      op.skills.ultimate.subSkills.find((s) => s.icon)?.icon ??
      op.skills.ultimate.icon
    );
  }
  if (kind === "ultimate_skill") {
    return op.skills.ultimate.icon;
  }
  if (kind === "liino_toggle" || kind === "stance_cancel") {
    return (
      op.skills.battle.subSkills.find((s) => s.icon)?.icon ??
      op.skills.battle.icon
    );
  }
  if (kind === "battle_skill") {
    if (operatorName === "弭弗") {
      if (
        actionLabel?.startsWith("清波 追形") ||
        (actionLabel?.includes("追形") && !actionLabel?.startsWith("清波 开天"))
      ) {
        return (
          op.skills.battle.subSkills[1]?.icon ??
          "/images/skills/icon_skill_mifu_02.png"
        );
      }
      if (actionLabel?.includes("开天")) {
        return (
          op.skills.battle.subSkills[2]?.icon ??
          "/images/skills/icon_skill_mifu_03.png"
        );
      }
    }
    if (operatorName === "卡缪" && actionLabel?.includes("追猎")) {
      return op.skills.combo.icon;
    }
    if (
      (operatorName === "莱万汀" &&
        (actionLabel?.includes("强化") || actionLabel?.includes("黄昏"))) ||
      (operatorName === "明河" && actionLabel?.includes("奔霆")) ||
      (operatorName === "祀" && actionLabel?.includes("起墨")) ||
      (operatorName === "米米诺" && actionLabel?.includes("区域肃清")) ||
      (operatorName === "噗切娜" && actionLabel?.includes("离我的朋友远点"))
    ) {
      return (
        op.skills.battle.subSkills.find((s) => s.icon)?.icon ??
        op.skills.battle.icon
      );
    }
    return op.skills.battle.icon;
  }
  return op.skills.attack.icon;
}
