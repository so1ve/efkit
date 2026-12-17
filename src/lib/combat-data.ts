import rawCombatCatalog from "../data/combat-catalog.json";
import type { OperatorProfileEntry } from "./profile";

export type CombatElement = "Physical" | "Fire" | "Pulse" | "Cryst" | "Natural";
export type AttrKey = "str" | "agi" | "wisd" | "will";
export type CombatRole = "main_dps" | "sub_dps" | "battery" | "support";
export type BattleSkillRule = "auto" | "max_stack" | "conserve";
export type UltRule = "align_burst" | "asap";
export type StartMode = "cold" | "hot";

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

export const COMBAT_CATALOG = rawCombatCatalog as unknown as CombatCatalog;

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

export interface OperatorCombatLoadout {
  operatorName: string;
  level: number;
  elite: number;
  /** 干员潜能 P0..P5 (0 = 0潜, 5 = 满潜; 0+1 对应 P0 + weaponRanks [9,9,4], 5+6 对应 P5 + [9,9,9]) */
  potential: 0 | 1 | 2 | 3 | 4 | 5;
  /** [普攻, 战技, 连携, 终结] 1..12 */
  skillLevels: [number, number, number, number];
  weaponId: string;
  weaponLevel: number;
  /** Weapon 3 passive ranks 1..9 (default [9, 9, 4] = 专武精1/无瑕基质 0+1; [9, 9, 9] = 满精6阶 5+6) */
  weaponRanks: [number, number, number];
  /** 4 T4 equipment slots: [护甲, 护手, 配件1, 配件2] */
  equipIds: [string, string, string, string];
  /** 精锻等级 0..3 */
  equipForge: 0 | 1 | 2 | 3;
  role: CombatRole;
  battleRule: BattleSkillRule;
  ultRule: UltRule;
  /** Optional custom overrides (food/potentials/tactical buffs) */
  extraAtkPct: number;
  extraElemDmg: number;
  extraCritRate: number;
  extraCritDmg: number;
  extraUltCharge: number;
  extraArtsIntensity: number;
}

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

export const TIMELINE_ACTION_LABELS: Record<TimelineActionKind, string> = {
  attack_chain: "普攻连段 + 重击",
  plunging_attack: "下落攻击（可引爆古老图形）",
  battle_skill: "战技（含派生段）",
  liino_toggle: "穿插开关战技（0+25技力刷充能）",
  stance_cancel: "姿态中止 / 提前引爆收尾",
  combo_skill: "连携技",
  ultimate_skill: "终结技",
  ultimate_p2: "二段终结技（破晦诀明）",
  field_pickup: "场地拾武 / 拾取蜜饼点心",
  finisher: "失衡处决",
  wait_sp: "走位回技 / 等状态结算",
};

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

export interface CombatMicroTechConfig {
  /** 梨诺：攻击间隙后台穿插「姿态中止(0) → 闪耀焦点(25)」补齐能量缺口、叠曜夜/应龙，并在爆发末尾提前关高歌解锁下轮充能 */
  liinoToggleCharge: boolean;
  /** 诀：阵诀 意拉球聚怪双挂附着；阵诀 智战技提前引爆囹圄（+500%激光+返30技力）；破晦阵2次重击后秒接0耗能二段「破晦诀明」(1440%) */
  juePrisonPullAndDetonate: boolean;
  /** 汤汤：古老图形期间主控穿插下落攻击提前降下 700% 巨浪，并触发「呼风唤浪」免费生成+60%增伤水龙卷 */
  tangPlungeDetonate: boolean;
  /** 祀：河山共影后穿插 15 技力「起墨」拉出墨魂传导，爆发收尾施放 0 技力「收笔」提前引爆笔意记录的固定真伤 */
  jsspsiInkSoulDetonate: boolean;
  /** 小刻：主控走位顺路拾取掉落武器维持热切天性与无底武器库，失衡拾取蜜饼/大招点心额外回技力 */
  sweetpieFieldPickup: boolean;
  /** 派生与炸弹提前引爆：萤石大招提前引爆黏附炸弹(+30%)、卡缪大招派生0技力追猎(回40技力)、米米诺守备单元引爆 */
  earlyBombAndDerivedTech: boolean;
}

export const DEFAULT_MICRO_TECHS: CombatMicroTechConfig = {
  // 默认保持标准好记好操作的主流循环轴，不主动穿插复杂花哨的开关梨诺/起墨拉魂/走位捡饼微操
  liinoToggleCharge: false,
  juePrisonPullAndDetonate: true,
  tangPlungeDetonate: true,
  jsspsiInkSoulDetonate: false,
  sweetpieFieldPickup: false,
  earlyBombAndDerivedTech: true,
};

export const MICRO_TECH_ITEMS: ReadonlyArray<{
  key: keyof CombatMicroTechConfig;
  operatorHint: string;
  title: string;
  detail: string;
}> = [
  {
    key: "liinoToggleCharge",
    operatorHint: "梨诺",
    title: "梨诺 开关战技穿插充能",
    detail:
      "后台零卡手穿插「姿态中止 0技力 → 闪耀焦点 25技力」精确补齐终结能量、叠曜夜的首演/50式应龙，爆发后提前关高歌解锁下轮充能",
  },
  {
    key: "juePrisonPullAndDetonate",
    operatorHint: "诀",
    title: "诀 拉球聚怪 / 提前引爆囹圄 / 破晦诀明",
    detail:
      "阵诀 意拉球牵引双挂附着；阵诀 智战技命中囹圄提前引爆 500% 激光并返 30 技力；破晦阵 2 次重击后立即施放 1440% 二段破晦诀明",
  },
  {
    key: "tangPlungeDetonate",
    operatorHint: "汤汤",
    title: "汤汤 下落攻击提前爆浪 (+1层寒冷附着)",
    detail:
      "古老图形期间主控穿插下落攻击提前结算 700% 强化巨浪（原 400%），触发呼风唤浪卷起 +60% 增伤水龙卷并施加 1 层寒冷附着（多水龙卷额外挂法脆）",
  },
  {
    key: "jsspsiInkSoulDetonate",
    operatorHint: "祀",
    title: "祀 起墨拉魂 + 收笔 0技力提前引爆",
    detail:
      "河山共影后穿插 15 技力起墨拉出墨魂传导伤害，爆发收尾施放 0 技力收笔提前引爆笔意记录的 13% 固定真伤",
  },
  {
    key: "sweetpieFieldPickup",
    operatorHint: "小刻",
    title: "小刻 顺路拾武与蜜饼点心回转",
    detail:
      "主控移动顺路触碰场地武器叠热切天性与无底武器库全队增伤，失衡掉落蜜饼与大招点心拾取额外回技力",
  },
  {
    key: "earlyBombAndDerivedTech",
    operatorHint: "萤石 / 卡缪 / 米米诺",
    title: "黏附炸弹提前引爆与 0技力派生技",
    detail:
      "萤石大招提前引爆自制炸弹(+30%)、卡缪大招后自动衔接 0 技力追猎连携(回 40 技力)、米米诺守备单元连携击落/肃清引爆",
  },
];

export interface CombatPlannerState {
  version: 1 | 2 | 3 | 4 | 5 | 6;
  presetId: string;
  startMode: StartMode;
  horizonSeconds: number;
  /** 0 = 自动最优充能轮数 (1..3轮满能即进爆发); 1..3 = 指定重复 N 轮充能小循环后打一套爆发 */
  chargeRounds: 0 | 1 | 2 | 3;
  /** Explicit on-field player-controlled operator (实战主控干员, decoupled from 01号位 formation slot!) */
  mainControlOp: string;
  squad: [
    OperatorCombatLoadout,
    OperatorCombatLoadout,
    OperatorCombatLoadout,
    OperatorCombatLoadout,
  ];
  target: EnemyTargetConfig;
  microTechs: CombatMicroTechConfig;
  /** null = follow live multi-round auto-rotation solver; non-null = user customized timeline */
  customTimeline: RotationStepSpec[] | null;
}

export function weaponRefineFromRanks(
  ranks: readonly [number, number, number]
): 1 | 2 | 3 | 4 | 5 | 6 {
  const r = Math.round((ranks[2] ?? 4) - 3);
  return Math.max(1, Math.min(6, r)) as 1 | 2 | 3 | 4 | 5 | 6;
}

export function weaponRanksFromRefine(
  refine: 1 | 2 | 3 | 4 | 5 | 6
): [number, number, number] {
  return [9, 9, 3 + refine];
}

export function resolvePrimaryCarryLoadout(
  squad: readonly OperatorCombatLoadout[]
): OperatorCombatLoadout {
  const active = squad.filter(
    (s) => s.operatorName && COMBAT_CATALOG.operators[s.operatorName]
  );
  if (active.length === 0) return squad[0];
  const ultCostOf = (s: OperatorCombatLoadout) =>
    COMBAT_CATALOG.operators[s.operatorName]?.skills.ultimate.ultCost ?? 100;
  const mainDpsList = active.filter((s) => s.role === "main_dps");
  if (mainDpsList.length > 0) {
    return [...mainDpsList].sort((a, b) => ultCostOf(b) - ultCostOf(a))[0];
  }
  const subDpsList = active.filter((s) => s.role === "sub_dps");
  if (subDpsList.length > 0) {
    return [...subDpsList].sort((a, b) => ultCostOf(b) - ultCostOf(a))[0];
  }
  return active[0];
}

export function resolveMainControlOp(
  squad: readonly OperatorCombatLoadout[],
  preferredMainControlOp?: string
): string {
  const active = squad.filter(
    (s) => s.operatorName && COMBAT_CATALOG.operators[s.operatorName]
  );
  if (active.length === 0) return squad[0]?.operatorName ?? "";
  if (
    preferredMainControlOp &&
    active.some((s) => s.operatorName === preferredMainControlOp)
  ) {
    return preferredMainControlOp;
  }
  return resolvePrimaryCarryLoadout(active).operatorName;
}

export interface OperatorPanelStats {
  operatorName: string;
  element: CombatElement;
  mainAttr: AttrKey;
  subAttr: AttrKey;
  baseOpAtk: number;
  baseWeaponAtk: number;
  baseAtkTotal: number;
  hp: number;
  str: number;
  agi: number;
  wisd: number;
  will: number;
  mainStatVal: number;
  subStatVal: number;
  abilityAtkScalar: number;
  permanentAtkPct: number;
  flatAtk: number;
  panelAtk: number;
  critRate: number;
  critDmg: number;
  /** 1.0 = 100% baseline Ultimate charge efficiency */
  ultChargeEff: number;
  /** Effective Ultimate Energy requirement after Potential (e.g. P4 -15%) */
  effectiveUltCost: number;
  /** Flat Combo Cooldown delta from Potentials (e.g. -2.0s) */
  potentialComboCdDelta: number;
  /** 源石技艺强度 */
  artsIntensity: number;
  /** 0.15 = 15% cooldown reduction */
  comboCdReduction: number;
  poiseBonus: number;
  brokenDmgBonus: number;
  normalAttackDmgBonus: number;
  battleSkillDmgBonus: number;
  comboSkillDmgBonus: number;
  ultSkillDmgBonus: number;
  allSkillDmgBonus: number;
  allDmgBonus: number;
  spellDmgBonus: number;
  elemDmgBonus: Record<CombatElement, number>;
  activeSuit: CombatEquipSuit | null;
  /** Special stance for 诀 (`阵诀 智` | `阵诀 意`) */
  activeStance: "阵诀 智" | "阵诀 意" | null;
  weaponSkillId: string;
  weaponSkillBb: Record<string, number>;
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

/**
 * Picks 4 real T4 gold equipment pieces matching a target 3-piece suit + desired stat focus.
 */
export function pickEquipSetForSuit(
  suitId: string,
  preferAttr: AttrKey,
  preferMod:
    | "charge"
    | "arts_intensity"
    | "skill_dmg"
    | "crit"
    | "phys_dmg"
    | "elem_dmg"
): [string, string, string, string] {
  const scorePiece = (e: CombatT4Equip, wantSuit: boolean): number => {
    let s = wantSuit && e.suitId === suitId ? 1000 : 0;
    const attrCap =
      preferAttr === "str"
        ? "Str"
        : preferAttr === "agi"
          ? "Agi"
          : preferAttr === "wisd"
            ? "Wisd"
            : "Will";
    for (const m of e.mods) {
      const v3 = m.values[3] ?? m.values[0] ?? 0;
      if (m.attr === attrCap) s += v3 * 1.2;
      if (m.attr === "Main") s += v3 < 2 ? v3 * 650 : v3 * 1.2;
      if (m.attr === "Sub") s += v3 < 2 ? v3 * 360 : v3 * 0.7;
      if (preferMod === "charge" && m.attr === "UltimateSpGainScalar") s += 180;
      if (
        preferMod === "arts_intensity" &&
        m.attr === "PhysicalAndSpellInflictionEnhance"
      ) {
        s += 160;
      }
      if (preferMod === "crit" && m.attr === "CriticalRate") s += 170;
      if (
        preferMod === "phys_dmg" &&
        (m.attr === "PhysicalDamageIncrease" ||
          m.attr === "AllSkillDamageIncrease" ||
          m.attr === "NormalSkillDamageIncrease" ||
          m.attr === "UltimateSkillDamageIncrease")
      ) {
        s += 155;
      }
      if (
        preferMod === "elem_dmg" &&
        (m.attr === "CrystAndPulseDamageIncrease" ||
          m.attr === "FireAndNaturalDamageIncrease" ||
          m.attr === "SpellDamageIncrease" ||
          m.attr === "AllSkillDamageIncrease" ||
          m.attr === "NormalSkillDamageIncrease" ||
          m.attr === "ComboSkillDamageIncrease" ||
          m.attr === "UltimateSkillDamageIncrease")
      ) {
        s += 155;
      }
      if (
        preferMod === "skill_dmg" &&
        (m.attr === "AllSkillDamageIncrease" ||
          m.attr === "FireAndNaturalDamageIncrease" ||
          m.attr === "CrystAndPulseDamageIncrease" ||
          m.attr === "SpellDamageIncrease" ||
          m.attr === "NormalSkillDamageIncrease" ||
          m.attr === "ComboSkillDamageIncrease" ||
          m.attr === "UltimateSkillDamageIncrease" ||
          m.attr === "Atk")
      ) {
        s += 150;
      }
    }
    return s;
  };

  const bestBodySuit = [...EQUIPS_BY_PART[0]].sort(
    (a, b) => scorePiece(b, true) - scorePiece(a, true)
  )[0];
  const bestHandSuit = [...EQUIPS_BY_PART[1]].sort(
    (a, b) => scorePiece(b, true) - scorePiece(a, true)
  )[0];
  const edcSuitSorted = [...EQUIPS_BY_PART[2]].sort(
    (a, b) => scorePiece(b, true) - scorePiece(a, true)
  );
  const edcOffSorted = [...EQUIPS_BY_PART[2]].sort(
    (a, b) => scorePiece(b, false) - scorePiece(a, false)
  );

  const suitBodyOk = bestBodySuit?.suitId === suitId;
  const suitHandOk = bestHandSuit?.suitId === suitId;

  const body =
    (suitBodyOk
      ? bestBodySuit
      : [...EQUIPS_BY_PART[0]].sort(
          (a, b) => scorePiece(b, false) - scorePiece(a, false)
        )[0]
    )?.id ?? "";
  const hand =
    (suitHandOk
      ? bestHandSuit
      : [...EQUIPS_BY_PART[1]].sort(
          (a, b) => scorePiece(b, false) - scorePiece(a, false)
        )[0]
    )?.id ?? "";

  const suitHave = (suitBodyOk ? 1 : 0) + (suitHandOk ? 1 : 0);
  const suitEdcs = edcSuitSorted.filter((e) => e.suitId === suitId);
  const needEdcCount = Math.max(0, 3 - suitHave);
  const edc1 =
    (needEdcCount >= 1 && suitEdcs[0] ? suitEdcs[0] : edcOffSorted[0])?.id ?? "";
  const edc2 =
    (needEdcCount >= 2 && (suitEdcs[1] ?? suitEdcs[0])
      ? (suitEdcs[1] ?? suitEdcs[0])
      : edcOffSorted.find((e) => e.id !== edc1) ?? edcOffSorted[0]
    )?.id ?? "";

  return [body, hand, edc1, edc2];
}

/**
 * Operators whose kits are strictly dedicated to team buffing, infliction/anomaly setup,
 * SP battery, control, or survivability — never personal Main/Sub DPS.
 */
export const FIXED_UTILITY_OPERATORS: ReadonlySet<string> = new Set([
  "狼卫",
  "佩丽卡",
  "陈千语",
  "埃特拉",
  "萤石",
  "安塔尔",
  "赛希",
  "艾尔黛拉",
  "洁尔佩塔",
  "梨诺",
  "祀",
  "米米诺",
  "秋栗",
  "阿列什",
  "余烬",
  "昼雪",
  "噗切娜",
  "卡契尔",
]);

/**
 * Pure utility / 4-5★ applier / healer / defender operators who should only consider
 * team-aura, SP-refund, charge, or combo-CDR 3-piece suits (never personal DPS suits like 动火用 / 脉冲式).
 */
export const PURE_UTILITY_SUIT_OPERATORS: ReadonlySet<string> = new Set([
  "狼卫",
  "佩丽卡",
  "陈千语",
  "埃特拉",
  "萤石",
  "安塔尔",
  "赛希",
  "梨诺",
  "米米诺",
  "秋栗",
  "阿列什",
  "余烬",
  "昼雪",
  "噗切娜",
  "卡契尔",
]);

export function isFixedUtilityOperator(operatorName: string): boolean {
  return FIXED_UTILITY_OPERATORS.has(operatorName);
}

export function allowedRolesForOperator(
  operatorName: string
): readonly CombatRole[] {
  if (FIXED_UTILITY_OPERATORS.has(operatorName)) {
    return ["support", "battery"];
  }
  return ["main_dps", "sub_dps", "battery", "support"];
}

export function recommendRoleForOperator(operatorName: string): CombatRole {
  const op = COMBAT_CATALOG.operators[operatorName];
  if (!op) return "support";
  if (
    [
      "莱万汀",
      "提弗洛斯",
      "庄方宜",
      "伊冯",
      "别礼",
      "黎风",
      "弭弗",
      "管理员",
      "洛茜",
    ].includes(operatorName)
  ) {
    return "main_dps";
  }
  if (op.profession === 7) {
    return "battery";
  }
  if (FIXED_UTILITY_OPERATORS.has(operatorName) || operatorName === "诀") {
    return "support";
  }
  return "sub_dps";
}

export function recommendGearForRole(
  operatorName: string,
  role: CombatRole
): {
  weaponId: string;
  equipIds: [string, string, string, string];
  battleRule: BattleSkillRule;
  ultRule: UltRule;
} {
  const op = COMBAT_CATALOG.operators[operatorName];
  if (!op) {
    return {
      weaponId: "",
      equipIds: ["", "", "", ""],
      battleRule: "auto",
      ultRule: "align_burst",
    };
  }

  // Famous off-meta / specialized overrides!
  if (operatorName === "小刻" && (role === "sub_dps" || role === "main_dps")) {
    return {
      weaponId: "wpn_lance_0011", // J.E.T. (压制 太空物理学)
      equipIds: pickEquipSetForSuit("suit_fire_natr01", "str", "skill_dmg"), // 动火用 3件套
      battleRule: "max_stack",
      ultRule: "align_burst",
    };
  }

  if (operatorName === "诀") {
    if (role === "support" || role === "battery") {
      // 阵诀 意 (Will > Wisd): 6★专武「四二式 肃阵」(+46.4%充能+33.6%敌方法易伤) + 长息3件套高意志配装 (意志740 > 智识418)!
      const sigWpn = COMBAT_CATALOG.weapons["wpn_funnel_0016"]
        ? "wpn_funnel_0016"
        : (op.recommendedWeapons[0] ?? op.defaultWeaponId);
      const willChangxiEquips: [string, string, string, string] =
        EQUIP_BY_ID.has("item_equip_t4_suit_usp02_body_03") &&
        EQUIP_BY_ID.has("item_equip_t4_parts_wuling02_hand_02") &&
        EQUIP_BY_ID.has("item_equip_t4_suit_usp02_edc_04")
          ? [
              "item_equip_t4_suit_usp02_body_03", // 长息轻护甲 (意志+143, 充能+16%)
              "item_equip_t4_parts_wuling02_hand_02", // 涉渊手套 (意志+111)
              "item_equip_t4_suit_usp02_edc_04", // 长息加固板 (意志+53, 副能力+26.9%)
              "item_equip_t4_suit_usp02_edc_04", // 长息加固板 (凑齐长息3件套)
            ]
          : pickEquipSetForSuit("suit_will01", "will", "charge");
      return {
        weaponId: sigWpn,
        equipIds: willChangxiEquips,
        battleRule: "conserve",
        ultRule: "align_burst",
      };
    }
    // 阵诀 智 (Wisd >= Will, 智诀主C/副C): 四二式 肃阵 + 潮涌套
    return {
      weaponId: op.recommendedWeapons[0] ?? op.defaultWeaponId,
      equipIds: pickEquipSetForSuit("suit_burst01", "wisd", "skill_dmg"),
      battleRule: "auto",
      ultRule: "align_burst",
    };
  }

  const dedicatedSupportWpnByOp: Record<string, string> = {
    狼卫: "wpn_pistol_0013", // 明日之星: 施加法术附着后全队物法伤害+10.4%~18.2% (20s) + 充能副词条
    萤石: "wpn_pistol_0013", // 明日之星
    米米诺: "wpn_pistol_0013", // 明日之星
    佩丽卡: "wpn_funnel_0004", // 迷失荒野: 施加导电时全队物电伤害+12.8%~22.4% (15s)
    陈千语: "wpn_sword_0026", // 遥望: 进战20s全队伤害+8%~14% + 源石技艺+16~28
    噗切娜: "wpn_sword_0026", // 遥望
    秋栗: "wpn_sword_0012", // 热熔切割器: 回技力全队攻击力+16%~28%
    阿列什: "wpn_sword_0020", // 逐鳞3.0: 战技施加冻结使目标受寒伤+11.2%~19.6%
  };
  const preferredSupportWpn =
    (role === "support" || role === "battery") &&
    dedicatedSupportWpnByOp[operatorName] &&
    COMBAT_CATALOG.weapons[dedicatedSupportWpnByOp[operatorName]]
      ? dedicatedSupportWpnByOp[operatorName]
      : undefined;

  const defaultWpn =
    preferredSupportWpn ||
    op.recommendedWeapons[0] ||
    Object.values(COMBAT_CATALOG.weapons)
      .filter((w) => w.weaponType === op.weaponType)
      .sort((a, b) => b.rarity - a.rarity)[0]?.id ||
    op.defaultWeaponId;

  if (role === "battery") {
    return {
      weaponId: defaultWpn,
      equipIds: pickEquipSetForSuit("suit_atb01", op.mainAttr, "charge"),
      battleRule: operatorName === "狼卫" ? "conserve" : "auto",
      ultRule: "asap",
    };
  }

  if (role === "support") {
    if (operatorName === "祀") {
      // 祀: 01祀主控三充一爆无需充能词条(100.0%)，优先穿50式应龙3件套+生物辅助护板吃满连携技墨龙+60%增伤，避免与意诀重复穿戴非叠加长息套!
      const jsspsiYinglong: [string, string, string, string] =
        EQUIP_BY_ID.has("item_equip_t4_suit_atk02_body_05") &&
        EQUIP_BY_ID.has("item_equip_t4_suit_atk02_hand_03") &&
        EQUIP_BY_ID.has("item_equip_t4_suit_atk02_edc_06") &&
        EQUIP_BY_ID.has("item_equip_t4_suit_heal01_edc_03")
          ? [
              "item_equip_t4_suit_atk02_body_05", // 50式应龙软甲 (+26.9%连携伤)
              "item_equip_t4_suit_atk02_hand_03", // 50式应龙手套 (+44.9%连携伤)
              "item_equip_t4_suit_atk02_edc_06", // 50式应龙信标 (+53.8%连携伤)
              "item_equip_t4_suit_heal01_edc_03", // 生物辅助护板 (+26.9%主能力)
            ]
          : pickEquipSetForSuit("suit_atk02", op.mainAttr, "elem_dmg");
      return {
        weaponId: defaultWpn,
        equipIds: jsspsiYinglong,
        battleRule: "auto",
        ultRule: "align_burst",
      };
    }
    if (
      operatorName === "狼卫" ||
      operatorName === "佩丽卡" ||
      operatorName === "陈千语"
    ) {
      // 高频0技力连携挂附着/导电/破防工具人: 清波3件套 (-15%连携冷却) 提速后台免费连携与全队增伤武器覆盖!
      return {
        weaponId: defaultWpn,
        equipIds: pickEquipSetForSuit("suit_combo_cd01", op.mainAttr, "charge"),
        battleRule: operatorName === "狼卫" ? "conserve" : "auto",
        ultRule: "align_burst",
      };
    }
    const suit =
      operatorName === "艾尔黛拉" ||
      operatorName === "洁尔佩塔" ||
      operatorName === "安塔尔" ||
      operatorName === "梨诺" ||
      operatorName === "米米诺" ||
      operatorName === "余烬"
        ? "suit_usp02" // 长息: 施加增幅/庇护/脆弱/虚弱后全队+16%增伤
        : "suit_usp01"; // 天灾防护: +20% 充能效率 + 首战技返还50技力
    return {
      weaponId: defaultWpn,
      equipIds: pickEquipSetForSuit(suit, op.mainAttr, "charge"),
      battleRule: "auto",
      ultRule: "align_burst",
    };
  }

  // main_dps / sub_dps by element & kit
  let suitId = "suit_atk01";
  let modFocus:
    | "skill_dmg"
    | "phys_dmg"
    | "elem_dmg"
    | "arts_intensity"
    | "charge" = "skill_dmg";

  if (op.element === "Physical") {
    suitId = ["管理员", "大潘", "弭弗", "骏卫"].includes(operatorName)
      ? "suit_crush_fracture"
      : "suit_poise01";
    modFocus = "phys_dmg";
  } else if (op.element === "Fire") {
    suitId = "suit_fire_natr01";
    modFocus = "skill_dmg";
  } else if (op.element === "Pulse" || op.element === "Cryst") {
    suitId =
      operatorName === "别礼"
        ? "suit_burst01"
        : operatorName === "汤汤"
          ? "suit_attri01"
          : "suit_pulse_cryst01";
    modFocus = "elem_dmg";
  } else if (op.element === "Natural") {
    suitId =
      operatorName === "提弗洛斯" ? "suit_spellburst" : "suit_burst01";
    modFocus = "skill_dmg";
  }

  if (
    operatorName === "别礼" &&
    EQUIP_BY_ID.has("item_equip_t4_suit_burst01_body_03") &&
    EQUIP_BY_ID.has("item_equip_t4_suit_burst01_hand_01") &&
    EQUIP_BY_ID.has("item_equip_t4_suit_burst01_edc_01") &&
    EQUIP_BY_ID.has("item_equip_t4_suit_heal01_edc_03")
  ) {
    return {
      weaponId: defaultWpn,
      equipIds: [
        "item_equip_t4_suit_burst01_body_03", // 涌浪重装甲
        "item_equip_t4_suit_burst01_hand_01", // 潮涌手甲
        "item_equip_t4_suit_burst01_edc_01", // 悬河供氧栓
        "item_equip_t4_suit_heal01_edc_03", // 生物辅助护板 (+26.9%主能力)
      ],
      battleRule: "auto",
      ultRule: "align_burst",
    };
  }
  if (
    operatorName === "汤汤" &&
    EQUIP_BY_ID.has("item_equip_t4_suit_attri01_body_05") &&
    EQUIP_BY_ID.has("item_equip_t4_suit_criti01_hand_01") &&
    EQUIP_BY_ID.has("item_equip_t4_suit_attri01_edc_07")
  ) {
    return {
      weaponId: defaultWpn,
      equipIds: [
        "item_equip_t4_suit_attri01_body_05", // 碾骨重护甲 贰型
        "item_equip_t4_suit_criti01_hand_01", // M.I.警用手套 (+44.9%战技伤)
        "item_equip_t4_suit_attri01_edc_07", // 碾骨面具 贰型 (+53.8%战技伤)
        "item_equip_t4_suit_attri01_edc_07", // 碾骨面具 贰型 (+53.8%战技伤)
      ],
      battleRule: "auto",
      ultRule: "align_burst",
    };
  }

  return {
    weaponId: defaultWpn,
    equipIds: pickEquipSetForSuit(suitId, op.mainAttr, modFocus),
    battleRule: operatorName === "莱万汀" ? "max_stack" : "auto",
    ultRule: "align_burst",
  };
}

export function createOperatorLoadout(
  operatorName: string,
  rosterEntry?: OperatorProfileEntry,
  overrideRole?: CombatRole
): OperatorCombatLoadout {
  const allowedRoles = allowedRolesForOperator(operatorName);
  const rawRole = overrideRole ?? recommendRoleForOperator(operatorName);
  const role = allowedRoles.includes(rawRole)
    ? rawRole
    : recommendRoleForOperator(operatorName);
  const rec = recommendGearForRole(operatorName, role);
  const ownedEntry = rosterEntry?.owned ? rosterEntry : undefined;
  const level = ownedEntry ? ownedEntry.level : 90;
  const elite = ownedEntry ? ownedEntry.elite : 4;
  const skillLevels: [number, number, number, number] = ownedEntry
    ? [...ownedEntry.skills]
    : [12, 12, 12, 12];
  const rosterWpn = ownedEntry?.weaponId
    ? COMBAT_CATALOG.weapons[ownedEntry.weaponId]
    : undefined;
  const opMeta = COMBAT_CATALOG.operators[operatorName];
  const hasDedicatedUtilityWeapon =
    FIXED_UTILITY_OPERATORS.has(operatorName) &&
    rec.weaponId !== (opMeta?.recommendedWeapons[0] ?? opMeta?.defaultWeaponId);
  const useRosterWpn =
    Boolean(rosterWpn && rosterWpn.rarity >= 5) &&
    !hasDedicatedUtilityWeapon &&
    !(operatorName === "小刻" && role === "sub_dps") &&
    !(operatorName === "诀" && role === "support");

  return {
    operatorName,
    level,
    elite,
    potential: 0,
    skillLevels,
    weaponId: useRosterWpn ? ownedEntry!.weaponId : rec.weaponId,
    weaponLevel: ownedEntry ? Math.max(80, ownedEntry.weaponLevel) : 90,
    weaponRanks: [9, 9, 4],
    equipIds: rec.equipIds,
    equipForge: 3,
    role,
    battleRule: rec.battleRule,
    ultRule: rec.ultRule,
    extraAtkPct: 0,
    extraElemDmg: 0,
    extraCritRate: 0,
    extraCritDmg: 0,
    extraUltCharge: 0,
    extraArtsIntensity: 0,
  };
}

/**
 * Exact multi-source panel stat calculation following official TableCfg BattleConst.
 * Optional `squadNames` enables cross-operator passive aura talents (e.g. 洁尔佩塔 信使的歌声 +7% 充能效率).
 */
export function computeOperatorPanelStats(
  loadout: OperatorCombatLoadout,
  squadContext?: readonly (string | OperatorCombatLoadout)[]
): OperatorPanelStats | null {
  const op = COMBAT_CATALOG.operators[loadout.operatorName];
  if (!op) return null;

  const lvIdx = Math.max(0, Math.min(89, Math.round(loadout.level) - 1));
  const baseOpAtk = op.baseCurves.atk[lvIdx] ?? 300;
  let hp = op.baseCurves.hp[lvIdx] ?? 5000;
  const rawAttrs: Record<AttrKey, number> = {
    str: op.baseCurves.str[lvIdx] ?? 100,
    agi: op.baseCurves.agi[lvIdx] ?? 100,
    wisd: op.baseCurves.wisd[lvIdx] ?? 100,
    will: op.baseCurves.will[lvIdx] ?? 100,
  };

  for (let s = 0; s < Math.min(4, loadout.elite); s++) {
    rawAttrs[op.mainAttr] += op.attrNodeBonuses[s] ?? 0;
  }

  let ultCostMult = 1.0;
  let potentialComboCdDelta = 0;
  const potLv = Math.max(0, Math.min(5, Math.round(loadout.potential ?? 0)));

  const pctAttrs: Record<AttrKey, number> = {
    str: 0,
    agi: 0,
    wisd: 0,
    will: 0,
  };

  let permanentAtkPct = loadout.extraAtkPct / 100;
  let flatAtk = 0;
  let critRate = 0.05 + loadout.extraCritRate / 100;
  const critDmg = 0.5 + loadout.extraCritDmg / 100;
  let ultChargeEff = 1.0 + loadout.extraUltCharge / 100;
  let artsIntensity = loadout.extraArtsIntensity;
  let comboCdReduction = 0;
  let poiseBonus = 0;
  let brokenDmgBonus = 0;
  let normalAttackDmgBonus = 0;
  let battleSkillDmgBonus = 0;
  let comboSkillDmgBonus = 0;
  let ultSkillDmgBonus = 0;
  let allSkillDmgBonus = 0;
  let allDmgBonus = 0;
  let spellDmgBonus = 0;
  const elemDmgBonus: Record<CombatElement, number> = {
    Physical: 0,
    Fire: 0,
    Pulse: 0,
    Cryst: 0,
    Natural: 0,
  };
  elemDmgBonus[op.element] += loadout.extraElemDmg / 100;

  // Cross-operator field passive aura: 洁尔佩塔 信使的歌声 (近卫=1 / 术师=5 / 辅助=6 终结技充能效率+7%, P3加强至+12%)
  const aglinaEntry = squadContext?.find((item) =>
    typeof item === "string"
      ? item === "洁尔佩塔"
      : item.operatorName === "洁尔佩塔"
  );
  if (aglinaEntry && [1, 5, 6].includes(op.profession)) {
    const aglinaPot =
      typeof aglinaEntry === "string" ? 0 : (aglinaEntry.potential ?? 0);
    ultChargeEff += aglinaPot >= 3 ? 0.12 : 0.07;
  }

  // Operator Potentials P1..P5 permanent attribute & parameter modifiers
  if (potLv > 0 && op.potentials) {
    for (const p of op.potentials) {
      if (p.level > potLv) continue;
      if (p.ultCostMult && p.ultCostMult > 0) {
        ultCostMult *= p.ultCostMult;
      }
      if (p.comboCdDelta) {
        potentialComboCdDelta += p.comboCdDelta;
      }
      for (const am of p.attrMods ?? []) {
        switch (am.attr) {
          case "Str":
            rawAttrs.str += am.value;
            break;
          case "Agi":
            rawAttrs.agi += am.value;
            break;
          case "Wisd":
            rawAttrs.wisd += am.value;
            break;
          case "Will":
            rawAttrs.will += am.value;
            break;
          case "MaxHp":
            if (am.value < 5) hp *= 1 + am.value;
            else hp += am.value;
            break;
          case "CriticalRate":
            critRate += am.value;
            break;
          case "NormalAttackDamageIncrease":
            normalAttackDmgBonus += am.value;
            break;
          case "NormalSkillDamageIncrease":
            battleSkillDmgBonus += am.value;
            break;
          case "PhysicalDamageIncrease":
            elemDmgBonus.Physical += am.value;
            break;
          case "FireDamageIncrease":
            elemDmgBonus.Fire += am.value;
            break;
          case "PulseDamageIncrease":
            elemDmgBonus.Pulse += am.value;
            break;
          case "CrystDamageIncrease":
            elemDmgBonus.Cryst += am.value;
            break;
          case "NaturalDamageIncrease":
            elemDmgBonus.Natural += am.value;
            break;
          case "PhysicalAndSpellInflictionEnhance":
            artsIntensity += am.value;
            break;
        }
      }
    }
  }

  // Weapon base ATK + 3 passive skills
  const wpn = COMBAT_CATALOG.weapons[loadout.weaponId];
  const wLvIdx = Math.max(0, Math.min(89, Math.round(loadout.weaponLevel) - 1));
  const baseWeaponAtk = wpn ? (wpn.baseAtk[wLvIdx] ?? 400) : 0;
  let weaponSkillId = "";
  let weaponSkillBb: Record<string, number> = {};

  if (wpn) {
    wpn.skills.forEach((sk, idx) => {
      const rank = Math.max(
        1,
        Math.min(sk.ranks.length, Math.round(loadout.weaponRanks[idx] ?? 4))
      );
      const bb = sk.ranks[rank - 1] ?? {};
      if (idx === 2) {
        weaponSkillId = sk.id;
        weaponSkillBb = bb;
      }

      // For Passive 1 & 2, all keys are unconditional permanent panel stats.
      // For Passive 3, only keys referenced in the opening unconditional clause (before first "。" or newline, if not starting with "装备者"/"当") are permanent.
      const firstClause = sk.rawDesc.split(/[。\n]/)[0] ?? "";
      const isPermKey = (key: string): boolean => {
        if (idx < 2) return true;
        if (firstClause.includes("施放") || firstClause.includes("造成") || firstClause.includes("受到") || firstClause.includes("消耗") || firstClause.includes("通过")) {
          return false;
        }
        return firstClause.includes(`{${key}`);
      };

      if (bb.str && isPermKey("str")) rawAttrs.str += bb.str;
      if (bb.agi && isPermKey("agi")) rawAttrs.agi += bb.agi;
      if (bb.wisd && isPermKey("wisd")) rawAttrs.wisd += bb.wisd;
      if (bb.will && isPermKey("will")) rawAttrs.will += bb.will;
      if (bb.mainattr && isPermKey("mainattr")) rawAttrs[op.mainAttr] += bb.mainattr;
      if (bb.primary_attr_up && isPermKey("primary_attr_up")) {
        pctAttrs[op.mainAttr] += bb.primary_attr_up;
      }
      if (bb.second_attr_up && isPermKey("second_attr_up")) {
        pctAttrs[op.subAttr] += bb.second_attr_up;
      }
      if (bb.all_attr_up && isPermKey("all_attr_up")) {
        pctAttrs.str += bb.all_attr_up;
        pctAttrs.agi += bb.all_attr_up;
        pctAttrs.wisd += bb.all_attr_up;
        pctAttrs.will += bb.all_attr_up;
      }

      const addWeaponAtkBonus = (val: number) => {
        if (val < 2) permanentAtkPct += val;
        else flatAtk += val;
      };
      if (bb.atk && isPermKey("atk")) addWeaponAtkBonus(bb.atk);
      if (bb.atk_up && isPermKey("atk_up")) addWeaponAtkBonus(bb.atk_up);
      if (bb.atk_up1 && isPermKey("atk_up1")) addWeaponAtkBonus(bb.atk_up1);
      if (bb.crirate && isPermKey("crirate")) critRate += bb.crirate;
      if (bb.crit_up && isPermKey("crit_up")) critRate += bb.crit_up;
      if (bb.usgs && isPermKey("usgs")) ultChargeEff += bb.usgs;
      if (bb.usp && isPermKey("usp")) ultChargeEff += bb.usp;
      if (bb.ultimate_gain_up && isPermKey("ultimate_gain_up")) {
        ultChargeEff += bb.ultimate_gain_up;
      }
      if (bb.physpell && isPermKey("physpell")) artsIntensity += bb.physpell;
      if (bb.phy_spell_up && isPermKey("phy_spell_up")) {
        artsIntensity += bb.phy_spell_up;
      }
      if (bb.poise_up && isPermKey("poise_up")) poiseBonus += bb.poise_up;

      if (bb.phydam && isPermKey("phydam")) elemDmgBonus.Physical += bb.phydam;
      if (bb.phy_dmg_up && isPermKey("phy_dmg_up")) {
        elemDmgBonus.Physical += bb.phy_dmg_up;
      }
      if (bb.phy_damage_up && isPermKey("phy_damage_up")) {
        elemDmgBonus.Physical += bb.phy_damage_up;
      }
      if (bb.firedam && isPermKey("firedam")) elemDmgBonus.Fire += bb.firedam;
      if (bb.fire_dmg_up && isPermKey("fire_dmg_up")) {
        elemDmgBonus.Fire += bb.fire_dmg_up;
      }
      if (bb.electrondam && isPermKey("electrondam")) {
        elemDmgBonus.Pulse += bb.electrondam;
      }
      if (bb.pulse_dmg_up && isPermKey("pulse_dmg_up")) {
        elemDmgBonus.Pulse += bb.pulse_dmg_up;
      }
      if (bb.crystdam && isPermKey("crystdam")) elemDmgBonus.Cryst += bb.crystdam;
      if (bb.cryst_dmg_up && isPermKey("cryst_dmg_up")) {
        elemDmgBonus.Cryst += bb.cryst_dmg_up;
      }
      if (bb.naturaldam && isPermKey("naturaldam")) {
        elemDmgBonus.Natural += bb.naturaldam;
      }
      if (bb.nature_dmg_up && isPermKey("nature_dmg_up")) {
        elemDmgBonus.Natural += bb.nature_dmg_up;
      }
      if (bb.spelldam && isPermKey("spelldam")) spellDmgBonus += bb.spelldam;
      if (bb.spell_dmg_up && isPermKey("spell_dmg_up")) {
        spellDmgBonus += bb.spell_dmg_up;
      }
      if (bb.normal_atk_up && isPermKey("normal_atk_up")) {
        normalAttackDmgBonus += bb.normal_atk_up;
      }
      if (bb.combo_dmg_up && isPermKey("combo_dmg_up")) {
        comboSkillDmgBonus += bb.combo_dmg_up;
      }
      if (bb.dmg_up && isPermKey("dmg_up")) {
        allSkillDmgBonus += bb.dmg_up;
      }
    });
  }

  // 4 T4 Equipment Pieces (+0..+3 forging)
  const suitCounts = new Map<string, number>();
  const forgeIdx = Math.max(0, Math.min(3, loadout.equipForge));
  for (const eid of loadout.equipIds) {
    const eq = EQUIP_BY_ID.get(eid);
    if (!eq) continue;
    if (eq.suitId) {
      suitCounts.set(eq.suitId, (suitCounts.get(eq.suitId) ?? 0) + 1);
    }
    for (const m of eq.mods) {
      const val = m.values[forgeIdx] ?? m.values[0] ?? 0;
      switch (m.attr) {
        case "Str":
          rawAttrs.str += val;
          break;
        case "Agi":
          rawAttrs.agi += val;
          break;
        case "Wisd":
          rawAttrs.wisd += val;
          break;
        case "Will":
          rawAttrs.will += val;
          break;
        case "Main":
          if (val < 2) pctAttrs[op.mainAttr] += val;
          else rawAttrs[op.mainAttr] += val;
          break;
        case "Sub":
          if (val < 2) pctAttrs[op.subAttr] += val;
          else rawAttrs[op.subAttr] += val;
          break;
        case "Atk":
          if (val < 2) permanentAtkPct += val;
          else flatAtk += val;
          break;
        case "MaxHp":
          if (val < 5) hp *= 1 + val;
          else hp += val;
          break;
        case "CriticalRate":
          critRate += val;
          break;
        case "UltimateSpGainScalar":
          ultChargeEff += val;
          break;
        case "PhysicalAndSpellInflictionEnhance":
          artsIntensity += val;
          break;
        case "NormalAttackDamageIncrease":
          normalAttackDmgBonus += val;
          break;
        case "NormalSkillDamageIncrease":
          battleSkillDmgBonus += val;
          break;
        case "ComboSkillDamageIncrease":
          comboSkillDmgBonus += val;
          break;
        case "UltimateSkillDamageIncrease":
          ultSkillDmgBonus += val;
          break;
        case "AllSkillDamageIncrease":
          allSkillDmgBonus += val;
          break;
        case "SpellDamageIncrease":
          spellDmgBonus += val;
          break;
        case "PhysicalDamageIncrease":
          elemDmgBonus.Physical += val;
          break;
        case "FireAndNaturalDamageIncrease":
          elemDmgBonus.Fire += val;
          elemDmgBonus.Natural += val;
          break;
        case "CrystAndPulseDamageIncrease":
          elemDmgBonus.Cryst += val;
          elemDmgBonus.Pulse += val;
          break;
        case "DamageToBrokenUnitIncrease":
          brokenDmgBonus += val;
          break;
      }
    }
  }

  // Active 3-Piece Equipment Suit permanent bonuses
  let activeSuit: CombatEquipSuit | null = null;
  for (const [sid, cnt] of suitCounts.entries()) {
    const suit = COMBAT_CATALOG.suits[sid];
    if (suit && cnt >= suit.equipCount) {
      activeSuit = suit;
      break;
    }
  }

  if (activeSuit) {
    const bb = activeSuit.bb;
    if (bb.str_up) rawAttrs.str += bb.str_up;
    if (bb.agi_up) rawAttrs.agi += bb.agi_up;
    if (bb.wisd_up) rawAttrs.wisd += bb.wisd_up;
    if (bb.will_up) rawAttrs.will += bb.will_up;
    if (bb.hp_up) hp += bb.hp_up;
    if (bb.comboskill_cooldown) {
      comboCdReduction += Math.max(0, 1 - bb.comboskill_cooldown);
    }
    if (bb.ultimate_gain_up) ultChargeEff += bb.ultimate_gain_up;
    if (bb.phy_spell_up && activeSuit.id !== "suit_spellburst") {
      artsIntensity += bb.phy_spell_up;
    }
    if (bb.crit_up) critRate += bb.crit_up;
    if (bb.poise_up) poiseBonus += bb.poise_up;

    if (activeSuit.id === "suit_agi01" && bb.phy_dmg_up) {
      elemDmgBonus.Physical += bb.phy_dmg_up;
    } else if (activeSuit.id === "suit_wisd01" && bb.spell_dmg_up) {
      spellDmgBonus += bb.spell_dmg_up;
    } else if (activeSuit.id === "suit_atk01" && bb.dmg_up) {
      allSkillDmgBonus += bb.dmg_up;
    } else if (
      [
        "suit_atk02",
        "suit_attri01",
        "suit_crush_fracture",
        "suit_expend_spell01",
        "suit_poise01",
      ].includes(activeSuit.id) &&
      bb.atk_up
    ) {
      permanentAtkPct += bb.atk_up;
    } else if (activeSuit.id === "suit_burst01" && bb.skill_dmg_up) {
      allSkillDmgBonus += bb.skill_dmg_up;
    } else if (activeSuit.id === "suit_generaltype" && bb.dmg_up) {
      allDmgBonus += bb.dmg_up;
    } else if (activeSuit.id === "suit_spellburst" && bb.spell_dmg_up) {
      spellDmgBonus += bb.spell_dmg_up;
    }
  }

  const str = Math.floor(rawAttrs.str * (1 + pctAttrs.str));
  const agi = Math.floor(rawAttrs.agi * (1 + pctAttrs.agi));
  const wisd = Math.floor(rawAttrs.wisd * (1 + pctAttrs.wisd));
  const will = Math.floor(rawAttrs.will * (1 + pctAttrs.will));
  const finalAttrs: Record<AttrKey, number> = { str, agi, wisd, will };

  const mainStatVal = finalAttrs[op.mainAttr];
  const subStatVal = finalAttrs[op.subAttr];
  const { atkRateOfMain, atkRateOfSub } = COMBAT_CATALOG.battleConst;
  const abilityAtkScalar =
    mainStatVal * atkRateOfMain + subStatVal * atkRateOfSub;
  const baseAtkTotal = baseOpAtk + baseWeaponAtk;
  const panelAtk =
    (baseAtkTotal * (1 + permanentAtkPct) + flatAtk) * (1 + abilityAtkScalar);

  hp += str * 5;
  const activeStance =
    op.name === "诀" ? (wisd >= will ? "阵诀 智" : "阵诀 意") : null;

  const baseUltCost = Math.max(60, op.skills.ultimate.ultCost || 100);
  const effectiveUltCost = Math.round(baseUltCost * ultCostMult * 10) / 10;

  return {
    operatorName: op.name,
    element: op.element,
    mainAttr: op.mainAttr,
    subAttr: op.subAttr,
    baseOpAtk: Math.round(baseOpAtk),
    baseWeaponAtk,
    baseAtkTotal: Math.round(baseAtkTotal),
    hp: Math.round(hp),
    str,
    agi,
    wisd,
    will,
    mainStatVal,
    subStatVal,
    abilityAtkScalar,
    permanentAtkPct,
    flatAtk,
    panelAtk,
    critRate: Math.max(0, Math.min(1, critRate)),
    critDmg,
    ultChargeEff,
    effectiveUltCost,
    potentialComboCdDelta,
    artsIntensity: Math.round(artsIntensity),
    comboCdReduction,
    poiseBonus,
    brokenDmgBonus,
    normalAttackDmgBonus,
    battleSkillDmgBonus,
    comboSkillDmgBonus,
    ultSkillDmgBonus,
    allSkillDmgBonus,
    allDmgBonus,
    spellDmgBonus,
    elemDmgBonus,
    activeSuit,
    activeStance,
    weaponSkillId,
    weaponSkillBb,
  };
}

/* --- Squad Synergy Closed-Loop Graph & Off-Meta ("邪修/异构") Build Predictor --- */

export interface SynergyEdge {
  from: string;
  to: string;
  via: string;
}

export interface OffMetaBuildPrediction {
  id: string;
  operatorName: string;
  title: string;
  badge: string;
  active: boolean;
  summary: string;
  actionLabel?: string;
  applyPatch: (squad: CombatPlannerState["squad"]) => CombatPlannerState["squad"];
}

export interface SynergyConflictItem {
  title: string;
  detail: string;
}

export interface SynergyDimensionScore {
  label: string;
  score: number;
  max: number;
}

export interface SynergySimulationSnapshot {
  durationSeconds: number;
  spConsumedTotal: number;
  spRecoveredTotal: number;
  attackCastsTotal: number;
  skillCastsTotal: number;
  comboCastsByOp: Record<string, number>;
  ultReadyTimeByOp: Record<string, number | null>;
}

export interface SquadSynergyReport {
  edges: SynergyEdge[];
  unmetTriggers: Array<{ operatorName: string; reason: string }>;
  conflicts: SynergyConflictItem[];
  dimensionScores: SynergyDimensionScore[];
  closedLoopScore: number; // 0..100
  loopSummary: string;
  predictions: OffMetaBuildPrediction[];
}

export function analyzeSquadSynergy(
  squad: readonly OperatorCombatLoadout[],
  preferredMainControlOp?: string,
  simSnapshot?: SynergySimulationSnapshot
): SquadSynergyReport {
  const activeLoadouts = squad.filter(
    (s) => s.operatorName && COMBAT_CATALOG.operators[s.operatorName]
  );
  const squadNames = activeLoadouts.map((s) => s.operatorName);
  const mainControlName = resolveMainControlOp(
    activeLoadouts,
    preferredMainControlOp
  );
  const slot1Name = activeLoadouts[0]?.operatorName ?? "";
  const slot1Op = COMBAT_CATALOG.operators[slot1Name];

  const statsMap = new Map<string, OperatorPanelStats>();
  for (const l of activeLoadouts) {
    const st = computeOperatorPanelStats(l, activeLoadouts);
    if (st) statsMap.set(l.operatorName, st);
  }

  const emitsByOp = new Map<string, Set<string>>();
  const activeBattleInflicts = new Map<string, CombatElement>();

  for (const l of activeLoadouts) {
    const op = COMBAT_CATALOG.operators[l.operatorName];
    if (!op) continue;
    const emits = new Set<string>();
    const isDriver =
      l.operatorName === mainControlName ||
      l.operatorName === "莱万汀" ||
      l.operatorName === "伊冯";
    if (isDriver) {
      emits.add("lastcombo");
      emits.add("poiseknot");
    }

    const allTags = new Set([
      ...op.skills.battle.tags,
      ...op.skills.combo.tags,
      ...op.skills.ultimate.tags,
    ]);

    for (const tag of allTags) {
      if (op.name === "诀" && statsMap.get("诀")?.activeStance === "阵诀 意") {
        // 意诀作为后台辅助一般不开100技力战技挂自然附着，连携与大招复制队友已有法术附着!
        if (tag === "naturalinflict" || tag === "corrupt") continue;
      }
      emits.add(tag);
      if (["airborne", "knockdown"].includes(tag) || tag === "noguard") {
        emits.add("noguard");
        emits.add("physicalstatus");
      }
      if (["crush", "fracture"].includes(tag)) {
        emits.add("physicalstatus");
        emits.add("consume_noguard");
      }
      if (tag === "fireinflict") emits.add("spellinflict");
      if (tag === "pulseinflict") emits.add("spellinflict");
      if (tag === "crystinflict") emits.add("spellinflict");
      if (tag === "naturalinflict") emits.add("spellinflict");
      if (tag.endsWith("burst")) emits.add("spellburst");
      if (["burning", "conduct", "frozen", "corrupt"].includes(tag)) {
        emits.add("spellstatus");
      }
    }

    if (op.name === "诀") {
      const isWill = statsMap.get("诀")?.activeStance === "阵诀 意";
      if (isWill) {
        emits.add("jue_copy_inflict");
        emits.add("spellvul");
      } else {
        emits.add("naturalinflict");
        emits.add("spellinflict");
        emits.add("corrupt");
        emits.add("spellstatus");
        activeBattleInflicts.set("诀", "Natural");
      }
    } else if (op.name === "祀") {
      const s1Fire = slot1Op?.element === "Fire";
      emits.add(s1Fire ? "fireinflict" : "crystinflict");
      emits.add("spellinflict");
      emits.add("immobilize");
      activeBattleInflicts.set("祀", s1Fire ? "Fire" : "Cryst");
    } else {
      if (op.skills.battle.tags.includes("fireinflict")) {
        activeBattleInflicts.set(op.name, "Fire");
      } else if (op.skills.battle.tags.includes("crystinflict")) {
        activeBattleInflicts.set(op.name, "Cryst");
      } else if (op.skills.battle.tags.includes("pulseinflict")) {
        activeBattleInflicts.set(op.name, "Pulse");
      } else if (op.skills.battle.tags.includes("naturalinflict")) {
        activeBattleInflicts.set(op.name, "Natural");
      }
    }

    if (op.name === "莱万汀") {
      emits.add("fireinflict");
      emits.add("burning");
      emits.add("spellstatus");
      emits.add("fire_consumed");
    }
    if (op.name === "别礼") {
      emits.add("crystinflict");
      emits.add("spellinflict");
      emits.add("cryst_consumed");
    }
    if (op.name === "伊冯" || op.name === "阿列什") {
      emits.add("cryst_consumed");
      emits.add("frozen");
      emits.add("spellstatus");
    }
    if (op.name === "庄方宜") {
      emits.add("pulse_consumed");
      emits.add("conduct");
      emits.add("spellstatus");
    }
    emitsByOp.set(op.name, emits);
  }

  const countEmit = (tag: string) =>
    activeLoadouts.filter((l) => {
      const e = emitsByOp.get(l.operatorName);
      return e?.has(tag) || (tag.endsWith("inflict") && e?.has("jue_copy_inflict"));
    }).length;

  const fireAppliers = activeLoadouts.filter((l) =>
    emitsByOp.get(l.operatorName)?.has("fireinflict")
  ).length;
  const crystAppliers = activeLoadouts.filter((l) =>
    emitsByOp.get(l.operatorName)?.has("crystinflict")
  ).length;
  const pulseAppliers = activeLoadouts.filter((l) =>
    emitsByOp.get(l.operatorName)?.has("pulseinflict")
  ).length;
  const natAppliers = activeLoadouts.filter((l) =>
    emitsByOp.get(l.operatorName)?.has("naturalinflict")
  ).length;
  const noguardAppliers = activeLoadouts.filter((l) =>
    emitsByOp.get(l.operatorName)?.has("noguard")
  ).length;
  const hasJueWillCopy =
    squadNames.includes("诀") && statsMap.get("诀")?.activeStance === "阵诀 意";

  const distinctBattleElems = new Set(activeBattleInflicts.values());
  const hasCrossElemReaction = distinctBattleElems.size >= 2;

  const edges: SynergyEdge[] = [];
  const unmetTriggers: Array<{ operatorName: string; reason: string }> = [];
  const conflicts: SynergyConflictItem[] = [];

  const checkTriggerFrom = (
    targetOp: CombatCatalogOperator,
    sourceName: string,
    srcEmits: Set<string>
  ): string | null => {
    const nm = targetOp.name;
    if (nm === "管理员") {
      return sourceName !== nm ? "友方连携伤害 → 触发锁闭序列挂源石结晶" : null;
    }
    if (nm === "小刻") {
      if (srcEmits.has("naturalinflict")) {
        return "施加自然附着 → 触发小刻连携投武+强制自然爆发+回12技力";
      }
      if (
        srcEmits.has("spellburst") ||
        (srcEmits.has("jue_copy_inflict") &&
          fireAppliers + crystAppliers + pulseAppliers + natAppliers >= 1) ||
        (srcEmits.has("crystinflict") && crystAppliers >= 2) ||
        (srcEmits.has("fireinflict") && fireAppliers >= 2) ||
        (srcEmits.has("pulseinflict") && pulseAppliers >= 2)
      ) {
        return "同色叠层法术爆发 → 触发小刻连携投武+回12技力";
      }
      return null;
    }
    if (nm === "提弗洛斯") {
      if (srcEmits.has("naturalburst") || srcEmits.has("naturalinflict")) {
        return "自然附着/自然爆发 → 叠满8点启示触发野棘丛生转4猎矢";
      }
      return null;
    }
    if (nm === "诀") {
      const stance = statsMap.get("诀")?.activeStance ?? "阵诀 意";
      if (stance === "阵诀 意") {
        if (sourceName !== "诀" && srcEmits.has("spellinflict")) {
          return "队友法术附着 → 触发阵诀 意连携拉球聚怪+复制同色附着+双脆弱";
        }
        return null;
      }
      if (srcEmits.has("naturalinflict")) {
        return "自然附着 → 触发阵诀 智连携挂囹圄待战技提前引爆";
      }
      if (
        srcEmits.has("spellinflict") &&
        (crystAppliers >= 2 || fireAppliers >= 2 || pulseAppliers >= 2)
      ) {
        return "2层异系法术附着 → 触发阵诀 智连携挂囹圄";
      }
      return null;
    }
    if (nm === "莱万汀") {
      if (
        srcEmits.has("burning") ||
        srcEmits.has("corrupt") ||
        (hasCrossElemReaction &&
          (srcEmits.has("fireinflict") || srcEmits.has("naturalinflict")))
      ) {
        return "燃烧/腐蚀状态 → 触发莱万汀沸腾连携叠熔火+回终结能量";
      }
      if (sourceName !== "莱万汀" && srcEmits.has("fireinflict")) {
        return "队友灼热附着 → 主控重击灼心吸收叠4熔火引爆燃烧触发沸腾";
      }
      return null;
    }
    if (nm === "洁尔佩塔") {
      if (srcEmits.has("spellstatus") || hasCrossElemReaction) {
        return "法术异常状态 → 触发洁尔佩塔连携重力聚怪+强制击飞破防";
      }
      return null;
    }
    if (nm === "梨诺") {
      if (
        srcEmits.has("spellstatus") ||
        hasCrossElemReaction ||
        srcEmits.has("cryst_consumed") ||
        srcEmits.has("pulse_consumed")
      ) {
        return "演唱期间法术异常施加/消耗 → 触发梨诺连携回20能量+战技返10技力";
      }
      return null;
    }
    if (nm === "庄方宜" || nm === "艾维文娜") {
      if (
        sourceName !== nm &&
        (srcEmits.has("pulseinflict") ||
          srcEmits.has("conduct") ||
          (srcEmits.has("jue_copy_inflict") && pulseAppliers >= 1))
      ) {
        return `电磁附着/导电 + 主控重击 → 触发${nm}连携`;
      }
      return null;
    }
    if (nm === "弧光") {
      if (srcEmits.has("conduct")) {
        return "导电施加/消耗 → 触发弧光3秒短CD连携回10技力";
      }
      return null;
    }
    if (nm === "汤汤") {
      if (
        (sourceName !== "汤汤" && srcEmits.has("crystinflict")) ||
        (srcEmits.has("jue_copy_inflict") && crystAppliers >= 1) ||
        srcEmits.has("spellburst")
      ) {
        return "寒冷附着/法术爆发 → 触发汤汤连携生涡流（战技返20~40技力+法脆）";
      }
      return null;
    }
    if (nm === "伊冯") {
      if (
        sourceName !== "伊冯" &&
        (srcEmits.has("frozen") || srcEmits.has("crystinflict"))
      ) {
        return "寒冷附着转冻结 + 主控重击 → 触发伊冯速冻仔连携回20能量";
      }
      return null;
    }
    if (nm === "埃特拉") {
      if (srcEmits.has("frozen")) {
        return "冻结状态 → 触发埃特拉碎冰破防连携";
      }
      return null;
    }
    if (nm === "别礼") {
      const totalCrystSources = crystAppliers + (hasJueWillCopy ? 1 : 0);
      if (
        sourceName !== "别礼" &&
        totalCrystSources >= 2 &&
        (srcEmits.has("crystinflict") || srcEmits.has("jue_copy_inflict"))
      ) {
        return "协同叠满3层寒冷附着 → 触发别礼噬冬连携（+85~100终结能量+低温症寒脆）";
      }
      return null;
    }
    if (nm === "萤石") {
      if (
        (srcEmits.has("crystinflict") && countEmit("crystinflict") >= 2) ||
        (srcEmits.has("naturalinflict") && countEmit("naturalinflict") >= 2)
      ) {
        return "叠满2层寒冷/自然附着 → 触发萤石连携回10技力";
      }
      return null;
    }
    if (nm === "陈千语" || nm === "明河") {
      if (sourceName !== nm && srcEmits.has("noguard")) {
        return `队友施加破防 → 触发${nm}连携`;
      }
      return null;
    }
    if (nm === "大潘" || nm === "弭弗") {
      if (sourceName !== nm && noguardAppliers >= 2 && srcEmits.has("noguard")) {
        return `多层破防叠满3层 → 触发${nm}连携`;
      }
      return null;
    }
    if (nm === "骏卫") {
      if (srcEmits.has("consume_noguard") && noguardAppliers >= 1) {
        return "猛击/碎甲消耗破防 → 触发骏卫盈月邀击连携高额回技力";
      }
      return null;
    }
    if (nm === "黎风") {
      if (
        noguardAppliers >= 1 &&
        (srcEmits.has("physicalvul") || srcEmits.has("fracture"))
      ) {
        return "物理脆弱/碎甲 + 主控重击 → 触发黎风连携获连击增幅";
      }
      return null;
    }
    if (nm === "洛茜") {
      if (
        noguardAppliers >= 1 &&
        fireAppliers + crystAppliers + pulseAppliers + natAppliers >= 1 &&
        (srcEmits.has("noguard") || srcEmits.has("spellinflict"))
      ) {
        return "破防与法术附着同时存在 → 触发洛茜双段连携";
      }
      return null;
    }
    if (nm === "卡缪") {
      if (
        fireAppliers >= 1 &&
        (srcEmits.has("fire_consumed") ||
          (hasCrossElemReaction && srcEmits.has("spellinflict")))
      ) {
        return "灼热附着被消耗/吸收 → 触发卡缪锥心之棘连携回20技力";
      }
      return null;
    }
    if (nm === "祀") {
      const hasCrystConsumer =
        squadNames.includes("别礼") ||
        squadNames.includes("伊冯") ||
        squadNames.includes("阿列什") ||
        (crystAppliers >= 1 && hasCrossElemReaction);
      const hasFireConsumer =
        squadNames.includes("莱万汀") ||
        (fireAppliers >= 1 && hasCrossElemReaction);
      if (
        sourceName !== "祀" &&
        ((hasCrystConsumer && srcEmits.has("cryst_consumed")) ||
          (hasFireConsumer && srcEmits.has("fire_consumed")) ||
          (hasCrossElemReaction &&
            (crystAppliers >= 1 || fireAppliers >= 1) &&
            srcEmits.has("spellinflict")))
      ) {
        return "寒冷/灼热附着被消耗或吸收 → 触发祀成竹在胸750%墨龙连携";
      }
      return null;
    }
    if (nm === "阿列什") {
      if (
        srcEmits.has("cryst_consumed") ||
        srcEmits.has("pulse_consumed") ||
        squadNames.includes("管理员")
      ) {
        return "法术异常/源石结晶消耗 → 触发阿列什垂钓连携回技力";
      }
      return null;
    }
    if (nm === "米米诺") {
      if (
        sourceName !== "米米诺" &&
        (srcEmits.has("airborne") ||
          srcEmits.has("knockdown") ||
          srcEmits.has("frozen") ||
          srcEmits.has("immobilize"))
      ) {
        return "击飞/倒地/冻结/定身控制 → 触发米米诺连携强化引爆守备单元";
      }
      return null;
    }
    if (nm === "赛希") {
      return sourceName === mainControlName
        ? `主控（${mainControlName}）2次重击耗尽晶体 → 触发赛希压力测试挂寒冷附着`
        : null;
    }
    if (nm === "佩丽卡") {
      return sourceName === mainControlName
        ? `主控（${mainControlName}）重击 → 触发佩丽卡闪链强制导电`
        : null;
    }
    if (nm === "艾尔黛拉") {
      return sourceName === mainControlName
        ? `主控（${mainControlName}）对无附着/无破防目标重击 → 触发火山云强制腐蚀`
        : null;
    }
    if (nm === "狼卫" || nm === "安塔尔") {
      if (
        sourceName !== nm &&
        (srcEmits.has("spellinflict") ||
          (nm === "安塔尔" && srcEmits.has("physicalstatus")))
      ) {
        return `队友附着/异常 → 触发${nm}连携`;
      }
      return null;
    }
    if (nm === "秋栗") {
      return sourceName === mainControlName
        ? `主控（${mainControlName}）打出失衡节点 → 触发秋栗连携回技力`
        : null;
    }
    if (["余烬", "昼雪", "卡契尔", "噗切娜"].includes(nm)) {
      return sourceName === mainControlName
        ? `主控（${mainControlName}）受击/高压环境 → 触发${nm}援护连携`
        : null;
    }
    return null;
  };

  let structurallyTriggeredOps = 0;
  for (const targetLoadout of activeLoadouts) {
    const targetOp = COMBAT_CATALOG.operators[targetLoadout.operatorName];
    if (!targetOp) continue;
    let matched = false;
    for (const srcLoadout of activeLoadouts) {
      const srcEmits = emitsByOp.get(srcLoadout.operatorName);
      if (!srcEmits) continue;
      const reason = checkTriggerFrom(
        targetOp,
        srcLoadout.operatorName,
        srcEmits
      );
      if (reason && srcLoadout.operatorName !== targetOp.name) {
        edges.push({
          from: srcLoadout.operatorName,
          to: targetOp.name,
          via: reason,
        });
        matched = true;
      }
    }
    if (
      !matched &&
      targetOp.name === "诀" &&
      statsMap.get("诀")?.activeStance === "阵诀 智"
    ) {
      edges.push({
        from: "诀",
        to: "诀",
        via: "自身战技施加自然附着 → 自触发阵诀 智连携挂囹圄循环",
      });
      matched = true;
    }

    const simCombos = simSnapshot?.comboCastsByOp[targetOp.name];
    if (matched && (simCombos === undefined || simCombos > 0)) {
      structurallyTriggeredOps += 1;
    } else if (!matched) {
      const rawHint = (
        targetOp.skills.combo.triggerHint ||
        "当前队伍缺少该干员连携技所需的附着/破防/控制前置"
      )
        .replace(/\{count:0\}/g, "3")
        .replace(/\{[^{}]+\}/g, "");
      unmetTriggers.push({
        operatorName: targetOp.name,
        reason: rawHint,
      });
    } else if (simCombos === 0) {
      unmetTriggers.push({
        operatorName: targetOp.name,
        reason:
          "理论前置存在，但在当前单轮排轴内因技力竞争或附着被异色反应冲掉而 0 次触发连携",
      });
    }
  }

  /* --- Anti-Synergy & Formation Slot Conflict Diagnostics --- */
  if (
    squadNames.includes("祀") &&
    squadNames.includes("莱万汀") &&
    slot1Op?.element !== "Fire"
  ) {
    conflicts.push({
      title: "01号位非灼热干员（祀战技未转为灼热附着）",
      detail: `当前 01 号位为「${slot1Name}」（${
        slot1Op ? ELEMENT_LABELS[slot1Op.element] : ""
      }），祀的战技「河山共影」将默认施加寒冷附着而非灼热附着，会与莱万汀所需的火附着互冲成冻结/融毁，导致莱万汀无法灼心吸火叠 4 层熔火。建议将莱万汀或灼热队友移至 01 号位（无需改变实战主控）。`,
    });
  }

  if (
    squadNames.includes("别礼") &&
    squadNames.includes("诀") &&
    statsMap.get("诀")?.activeStance === "阵诀 智"
  ) {
    conflicts.push({
      title: "别礼冰队携带了「阵诀 智」形态的诀（异色腐蚀冲层）",
      detail:
        "别礼连携「噬冬」刚需叠满 3 层及以上纯寒冷附着才能触发并获取 85~100 终结能量；智诀高频施放自然战技会把寒冷附着转化为腐蚀清空层数。非智诀主C队请将诀切为「阵诀 意」（意志 > 智识）后台复制寒冷附着辅助。",
    });
  }

  if (squadNames.includes("别礼")) {
    const offElemPolluters = [...activeBattleInflicts.entries()].filter(
      ([nm, el]) => el !== "Cryst" && nm !== "诀"
    );
    if (offElemPolluters.length > 0) {
      conflicts.push({
        title: "异色法术附着干扰别礼 3 层寒冷叠层",
        detail: `队伍中「${offElemPolluters
          .map(([n]) => n)
          .join("、")}」的战技会施加非寒冷附着触发异色异常，清空正在累积的寒冷附着层数，拖慢别礼噬冬与 240 能量终结技回转。`,
      });
    }
    const totalCryst = crystAppliers + (hasJueWillCopy ? 1 : 0);
    if (totalCryst < 2) {
      conflicts.push({
        title: "寒冷附着源不足（别礼单挂冰难以速叠 3 层）",
        detail:
          "别礼自身仅能通过战技灌注+重击幻影缓慢单挂寒冷，建议搭配汤汤、祀或阵诀 意诀快速叠满 3~4 层寒冷附着。",
      });
    }
  }

  if (
    squadNames.includes("伊冯") &&
    noguardAppliers >= 2
  ) {
    conflicts.push({
      title: "高频物理异常容易提前「碎冰」打断伊冯冻结重击与大招加成",
      detail:
        "伊冯连携「速冻仔」需主控重击命中处于冻结状态的敌人，且终结技「冷冻射手」命中冻结目标额外+600%倍率；过多物理破防技能会触发碎冰提前消耗冻结状态。",
    });
  }

  /* --- 4-Dimension Honest Closed-Loop Score (0..100, NEVER fake-inflated!) --- */
  // Dim 1: Combo Activation Coverage (0..35)
  const totalSimCombos = simSnapshot
    ? Object.values(simSnapshot.comboCastsByOp).reduce((a, b) => a + b, 0)
    : edges.length;
  const comboCoverageRatio =
    activeLoadouts.length > 0
      ? structurallyTriggeredOps / activeLoadouts.length
      : 0;
  const comboFreqBonus = Math.min(7, Math.floor(totalSimCombos * 1.1));
  const dimCombo = Math.min(
    35,
    Math.max(0, Math.round(comboCoverageRatio * 28 + comboFreqBonus))
  );

  // Dim 2: Elemental / Physical Anomaly Coherence (0..25)
  let dimCoherence = 25 - conflicts.length * 10;
  if (
    distinctBattleElems.size >= 3 ||
    (noguardAppliers >= 1 &&
      noguardAppliers <= 1 &&
      !squadNames.includes("洛茜") &&
      !squadNames.includes("洁尔佩塔") &&
      fireAppliers + crystAppliers + pulseAppliers + natAppliers >= 2)
  ) {
    dimCoherence -= 5;
  }
  if (unmetTriggers.length > 0) {
    dimCoherence -= unmetTriggers.length * 4;
  }
  dimCoherence = Math.max(0, Math.min(25, dimCoherence));

  // Dim 3: SP Economy & Cadence (0..20)
  let dimSp = 14;
  if (simSnapshot) {
    const dur = Math.max(1, simSnapshot.durationSeconds);
    const activeRecovery = Math.max(
      0,
      simSnapshot.spRecoveredTotal - dur * 8.5
    );
    const refundRatio =
      simSnapshot.spConsumedTotal > 0
        ? activeRecovery / simSnapshot.spConsumedTotal
        : 0;
    const deadAirPenalty =
      simSnapshot.attackCastsTotal > simSnapshot.skillCastsTotal * 1.25 ? 5 : 0;
    dimSp = Math.round(
      Math.max(
        3,
        Math.min(20, 8 + Math.min(12, refundRatio * 22) - deadAirPenalty)
      )
    );
  }

  // Dim 4: Ultimate Charge Alignment (0..20)
  let dimUlt = 15;
  if (simSnapshot) {
    const readyTimes = activeLoadouts
      .map((s) => simSnapshot.ultReadyTimeByOp[s.operatorName])
      .filter((v): v is number => v != null && v > 0);
    const unreadyCount = activeLoadouts.filter(
      (s) => simSnapshot.ultReadyTimeByOp[s.operatorName] == null
    ).length;
    if (unreadyCount > 0) {
      dimUlt -= unreadyCount * 6;
    }
    if (readyTimes.length >= 2) {
      const spread = Math.max(...readyTimes) - Math.min(...readyTimes);
      if (spread <= 6) dimUlt += 5;
      else if (spread <= 12) dimUlt += 2;
      else if (spread > 20) dimUlt -= 4;
    } else if (
      readyTimes.length === 0 &&
      unreadyCount === 0
    ) {
      dimUlt = 18; // Hot start
    }
    dimUlt = Math.max(2, Math.min(20, dimUlt));
  }

  const dimensionScores: SynergyDimensionScore[] = [
    { label: "连携触发", score: dimCombo, max: 35 },
    { label: "体系协同", score: dimCoherence, max: 25 },
    { label: "技力回转", score: dimSp, max: 20 },
    { label: "充能对齐", score: dimUlt, max: 20 },
  ];

  const closedLoopScore = Math.max(
    0,
    Math.min(100, dimCombo + dimCoherence + dimSp + dimUlt)
  );

  const loopSummary =
    conflicts.length > 0
      ? `检测到 ${conflicts.length} 项站位或附着冲突（自洽度 ${closedLoopScore}%），请按下方诊断调整 01 号位或形态`
      : unmetTriggers.length > 0
        ? `存在 ${unmetTriggers.length} 名干员连携断链或零触发（自洽度 ${closedLoopScore}%），循环运转受阻`
        : closedLoopScore >= 85
          ? `四维循环高度自洽（${closedLoopScore}%）：连携触发、同系叠层、技力返还与充能窗口紧密咬合`
          : `连携链路可运转（${closedLoopScore}%），但技力回转或充能对齐仍有优化空间`;

  /* --- Proactive Off-Meta & Slot-01 / Dual-Stance Build Predictor --- */
  const predictions: OffMetaBuildPrediction[] = [];
  const names = new Set(activeLoadouts.map((s) => s.operatorName));

  // 1. 祀 × 01号位 专属双重联动预测 (附着自适应 + 终结技减01号位20s连携冷却!)
  if (names.has("祀")) {
    if (names.has("莱万汀") && slot1Op?.element !== "Fire") {
      predictions.push({
        id: "jsspsi-slot01-fire-fix",
        operatorName: "祀",
        title: "祀 × 01号位火系联动修正：将灼热干员移至 01 号位",
        badge: "关键站位联动",
        active: false,
        actionLabel: "一键将莱万汀移至 01 号位",
        summary:
          "祀的战技「河山共影」仅在 01 号位为灼热属性干员时才会变为施加【灼热附着】，且天赋「代理人的眷顾」在开大后会使 01 号位干员连携冷却 -20s。将莱万汀移至 01 号位即可同时激活祀战技挂火与刷新沸腾连携（实战仍可自由选择任意干员主控）！",
        applyPatch: (prev) => {
          const next = [...prev] as CombatPlannerState["squad"];
          const fireIdx = next.findIndex(
            (s) =>
              s.operatorName === "莱万汀" ||
              COMBAT_CATALOG.operators[s.operatorName]?.element === "Fire"
          );
          if (fireIdx > 0) {
            const tmp = next[0];
            next[0] = next[fireIdx];
            next[fireIdx] = tmp;
          }
          return next;
        },
      });
    } else if (!names.has("莱万汀")) {
      const jsspsiInSlot1 = slot1Name === "祀";
      const carryName = resolvePrimaryCarryLoadout(activeLoadouts).operatorName;
      predictions.push({
        id: "jsspsi-slot01-cd-choice",
        operatorName: "祀",
        title: jsspsiInSlot1
          ? "祀站 01 号位：终结技自减 20s 冷却实现「双墨龙 750% 连携」（实战主控可设为主C）"
          : `当前 01 号位为「${slot1Name}」：祀终结技将定向刷新「${slot1Name}」20s 连携冷却`,
        badge: "01号位减CD联动",
        active: true,
        actionLabel: jsspsiInSlot1
          ? `改将 ${carryName} 移至 01 号位`
          : "改将 祀 移至 01 号位打双墨龙",
        summary: jsspsiInSlot1
          ? `B站/NGA「祀别汤诀」主流进阶站位：将祀放在 01 号位（主控仍设为 ${mainControlName}），祀开启终结技「谁都不许扫兴」后自身「成竹在胸」连携立刻 -20s 冷却完毕，配合专武「玉中身」开大后下个连携 +70% 增伤，可在爆发窗内连喷两次 750% 倍率墨龙！`
          : `祀天赋「代理人的眷顾」在施放终结技后会使 01 号位（${slot1Name}）连携冷却 -20s；若想让祀吃满专武「玉中身」在爆发窗连喷双墨龙，也可将祀移至 01 号位并保持 ${mainControlName} 为实战主控。`,
        applyPatch: (prev) => {
          const next = [...prev] as CombatPlannerState["squad"];
          const targetSwapName = jsspsiInSlot1 ? carryName : "祀";
          const idx = next.findIndex((s) => s.operatorName === targetSwapName);
          if (idx > 0) {
            const tmp = next[0];
            next[0] = next[idx];
            next[idx] = tmp;
          }
          return next;
        },
      });
    }
  }

  // 2. 诀 双阵诀面板阈值与主C/辅助定位联动
  const jueLoadout = activeLoadouts.find((s) => s.operatorName === "诀");
  if (jueLoadout) {
    const jueStats = statsMap.get("诀");
    const isWillMode = jueStats?.activeStance === "阵诀 意";
    const hasOtherMainCarry = activeLoadouts.some(
      (s) => s.operatorName !== "诀" && s.role === "main_dps"
    );
    predictions.push({
      id: "jue-dual-stance",
      operatorName: "诀",
      title: isWillMode
        ? "诀：当前为「阵诀 意」通用辅助（专武四二式肃阵 + 长息高意志，意志 > 智识）"
        : "诀：当前为「阵诀 智」输出形态（智识 ≥ 意志，仅推荐智诀主C或纯自然双核队）",
      badge:
        !isWillMode && hasOtherMainCarry && !names.has("提弗洛斯")
          ? "建议切回阵诀 意辅助"
          : "面板阈值形态切换",
      active: isWillMode || !hasOtherMainCarry || names.has("提弗洛斯"),
      actionLabel: isWillMode
        ? "切换为「阵诀 智」输出配装"
        : "切换为「阵诀 意」专武长息辅助配装",
      summary: isWillMode
        ? `当前面板 意志(${jueStats?.will}) > 智识(${jueStats?.wisd})：保留 6★ 专武「四二式 肃阵」46.4% 充能与 33.6% 敌方法术易伤，连携被任意法术附着触发后自动拉球聚怪并复制队友同色附着（绝不乱丢自然战技污染冰/火/电叠层），终结技叠加自然/寒冷双脆弱！`
        : `当前面板 智识(${jueStats?.wisd}) ≥ 意志(${jueStats?.will})：主打前台高频战技提前引爆囹圄（1000%倍率+返30技力）与破晦阵强制 25s 腐蚀 + 1440% 破晦诀明；若在冰/火/电主C队做辅助，请一键切为「阵诀 意」避免自然附着冲层。`,
      applyPatch: (prev) =>
        prev.map((slot) => {
          if (slot.operatorName !== "诀") return slot;
          const nextRole: CombatRole = isWillMode ? "sub_dps" : "support";
          const rec = recommendGearForRole("诀", nextRole);
          return {
            ...slot,
            role: nextRole,
            weaponId: rec.weaponId,
            equipIds: rec.equipIds,
            battleRule: rec.battleRule,
          };
        }) as CombatPlannerState["squad"],
    });
  }

  // 3. 小刻 J.E.T. 邪修副C流
  const sweetLoadout = activeLoadouts.find((s) => s.operatorName === "小刻");
  if (sweetLoadout) {
    const isJetSubDps =
      sweetLoadout.weaponId === "wpn_lance_0011" &&
      statsMap.get("小刻")?.activeSuit?.id === "suit_fire_natr01";
    predictions.push({
      id: "xiaoke-jet-offmeta",
      operatorName: "小刻",
      title: "小刻 J.E.T. + 动火套 邪修副C流",
      badge: isJetSubDps ? "已启用邪修构筑" : "检测到高收益邪修潜力",
      active: isJetSubDps,
      summary:
        "小刻携带 6★ 长柄「J.E.T.」（主能力+132 / 攻击+39% / 战技+连携双独立法伤最高 +100.8%）与「动火用」3件套（源石技艺+30）：投满 3 把武器后施放 600% 倍率战技强制施加【燃烧】，同时点亮 J.E.T. 第二层法伤与动火套 +50% 自然伤害（10s），副C爆发直伤翻倍且不丢回技力功能！",
      applyPatch: (prev) =>
        prev.map((slot) => {
          if (slot.operatorName !== "小刻") return slot;
          const rec = recommendGearForRole("小刻", "sub_dps");
          return {
            ...slot,
            role: "sub_dps",
            weaponId: rec.weaponId,
            equipIds: rec.equipIds,
            battleRule: "max_stack",
            ultRule: "align_burst",
          };
        }) as CombatPlannerState["squad"],
    });
  }

  if (names.has("小刻") && names.has("莱万汀")) {
    const sweetMaxStack = sweetLoadout?.battleRule === "max_stack";
    predictions.push({
      id: "laevat-xiaoke-burn-corrupt",
      operatorName: "莱万汀",
      title: "莱万汀 × 小刻 燃腐双核跨系互拐流",
      badge: sweetMaxStack ? "燃腐闭环已激活" : "跨系邪修联动预测",
      active: Boolean(sweetMaxStack),
      summary:
        "小刻满 3 层热切天性战技强制施加【燃烧】，直接触发莱万汀「沸腾」连携（540%倍率 + 叠熔火 + 回 25~35 终结能量）；同时自然与灼热交错触发【腐蚀】削减敌方全属性抗性。",
      applyPatch: (prev) =>
        prev.map((slot) => {
          if (slot.operatorName === "小刻") {
            const rec = recommendGearForRole("小刻", "sub_dps");
            return {
              ...slot,
              role: "sub_dps",
              weaponId: rec.weaponId,
              equipIds: rec.equipIds,
              battleRule: "max_stack",
            };
          }
          if (slot.operatorName === "莱万汀") {
            return { ...slot, role: "main_dps", battleRule: "max_stack" };
          }
          return slot;
        }) as CombatPlannerState["squad"],
    });
  }

  const liinoLoadout = activeLoadouts.find((s) => s.operatorName === "梨诺");
  if (liinoLoadout) {
    const has50Yinglong = activeLoadouts.some(
      (s) => statsMap.get(s.operatorName)?.activeSuit?.id === "suit_atk02"
    );
    predictions.push({
      id: "liino-toggle-battery-tech",
      operatorName: "梨诺",
      title: "梨诺 25技力开关战技穿插充能 / 应龙速叠流",
      badge: has50Yinglong ? "应龙速叠已就绪" : "高频穿插细节手法",
      active: liinoLoadout.weaponId === "wpn_lance_0014",
      summary:
        "利用「姿态中止(0技力) → 闪耀焦点(25技力)」在主控攻击间隙后台穿插开关：既能用 25 真技力颗粒度精准补满全队最后缺口的终结能量，又能叠满队友「50式应龙」3 层连携增伤与「曜夜的首演」4 层全队攻刃！",
      applyPatch: (prev) =>
        prev.map((slot) => {
          if (slot.operatorName !== "梨诺") return slot;
          return {
            ...slot,
            weaponId: "wpn_lance_0014",
            equipIds: pickEquipSetForSuit("suit_usp02", "will", "charge"),
          };
        }) as CombatPlannerState["squad"],
    });
  }

  const endminLoadout = activeLoadouts.find((s) => s.operatorName === "管理员");
  if (endminLoadout && noguardAppliers >= 1) {
    predictions.push({
      id: "endmin-crystal-shatter",
      operatorName: "管理员",
      title: "管理员「源石结晶」终结技 1400% 核爆轴",
      badge: "连携轴序优化",
      active: endminLoadout.ultRule === "align_burst",
      summary:
        "友方连携命中触发管理员「锁闭序列」挂【源石结晶】；爆发轴保留结晶并对齐碎甲与连击增幅，用 80 终结能量的「轰击序列」直接引爆结晶打出 800%+600% = 1400% 单发核爆！",
      applyPatch: (prev) =>
        prev.map((slot) =>
          slot.operatorName === "管理员"
            ? { ...slot, ultRule: "align_burst" }
            : slot
        ) as CombatPlannerState["squad"],
    });
  }

  return {
    edges,
    unmetTriggers,
    conflicts,
    dimensionScores,
    closedLoopScore,
    loopSummary,
    predictions,
  };
}

/* --- Curated 1-Click Squad Presets (B站/NGA Meta & Off-Meta Benchmarks) --- */

export interface CombatSquadPreset {
  id: string;
  name: string;
  tag: string;
  description: string;
  mainControlOp: string;
  buildSquad: (
    roster?: Record<string, OperatorProfileEntry>
  ) => CombatPlannerState["squad"];
}

export const COMBAT_SQUAD_PRESETS: readonly CombatSquadPreset[] = [
  {
    id: "cryst_jsspsi_lastrite",
    name: "祀别汤诀 顶配轮椅冰队",
    tag: "01祀主控 + 三充一爆",
    description:
      "01号位祀（实战中距离安全主控/开大自减20s连携CD打双墨龙+笔意20s结算13%真伤）+ 别礼（3潮涌零充能三轮噬冬满能+低温脆性1.5倍寒脆核爆）+ 汤汤（3碾骨/涡流返技力+大招下落爆浪补冰）+ 诀（阵诀 意 3长息640+意志双技能复制寒附着）",
    mainControlOp: "祀",
    buildSquad: (r) => [
      createOperatorLoadout("祀", r?.["祀"], "support"),
      createOperatorLoadout("别礼", r?.["别礼"], "main_dps"),
      createOperatorLoadout("汤汤", r?.["汤汤"], "sub_dps"),
      createOperatorLoadout("诀", r?.["诀"], "support"),
    ],
  },
  {
    id: "fire_laevat_jsspsi",
    name: "莱万汀 × 祀 顶配熔火火队",
    tag: "01火位转祀挂火",
    description:
      "01号位莱万汀（主控/激活祀战技转挂灼热附着+开大减沸腾CD）+ 祀（挂火+36%火增幅+笔意真伤）+ 卡缪（吸火回20技力+大招0技力追猎回40技力）+ 诀（阵诀 意 复制火附着一击吸满熔火）",
    mainControlOp: "莱万汀",
    buildSquad: (r) => [
      createOperatorLoadout("莱万汀", r?.["莱万汀"], "main_dps"),
      createOperatorLoadout("祀", r?.["祀"], "support"),
      createOperatorLoadout("卡缪", r?.["卡缪"], "battery"),
      createOperatorLoadout("诀", r?.["诀"], "support"),
    ],
  },
  {
    id: "nature_jet_offmeta",
    name: "小刻 J.E.T. 邪修副C自然队",
    tag: "邪修双核 + 意诀拐",
    description:
      "提弗洛斯主控 + 小刻（J.E.T. + 动火套邪修副C，满3武强制燃烧点亮双乘区）+ 诀（阵诀 意 专武肃阵+长息复制自然附着速叠启示）+ 梨诺（25技力穿插开关战技刷充能）",
    mainControlOp: "提弗洛斯",
    buildSquad: (r) => [
      createOperatorLoadout("提弗洛斯", r?.["提弗洛斯"], "main_dps"),
      createOperatorLoadout("小刻", r?.["小刻"], "sub_dps"),
      createOperatorLoadout("诀", r?.["诀"], "support"),
      createOperatorLoadout("梨诺", r?.["梨诺"], "support"),
    ],
  },
  {
    id: "nature_jue_main",
    name: "智诀主C 囹圄高频引爆队",
    tag: "阵诀 智 1号位主控",
    description:
      "01号位诀（实战主控/阵诀 智 高频战技提前引爆囹圄返30技力+强制25s腐蚀+1440%破晦诀明）+ 小刻（J.E.T.邪修副C回技力）+ 洁尔佩塔（信使充能+重力场法脆）+ 梨诺（开关战技补能+高歌自然增幅）",
    mainControlOp: "诀",
    buildSquad: (r) => [
      createOperatorLoadout("诀", r?.["诀"], "main_dps"),
      createOperatorLoadout("小刻", r?.["小刻"], "sub_dps"),
      createOperatorLoadout("洁尔佩塔", r?.["洁尔佩塔"], "support"),
      createOperatorLoadout("梨诺", r?.["梨诺"], "support"),
    ],
  },
  {
    id: "pulse_zhuangfy_conduct",
    name: "庄方宜 青霆剑电磁导电队",
    tag: "高频连携雷暴",
    description:
      "庄方宜主控 + 佩丽卡（重击闪链常驻导电+电磁附着）+ 弧光（3秒CD连携+战技消导电高额回技力永动机）+ 诀（阵诀 意 复制电磁附着速充庄方宜）",
    mainControlOp: "庄方宜",
    buildSquad: (r) => [
      createOperatorLoadout("庄方宜", r?.["庄方宜"], "main_dps"),
      createOperatorLoadout("佩丽卡", r?.["佩丽卡"], "support"),
      createOperatorLoadout("弧光", r?.["弧光"], "battery"),
      createOperatorLoadout("诀", r?.["诀"], "support"),
    ],
  },
  {
    id: "cryst_yvonne_freeze",
    name: "伊冯 × 汤汤 寒霜爆浪碎冰队",
    tag: "冻结重击 + 下落爆浪",
    description:
      "伊冯主控（冰冰弹消多层寒强制冻结高额回能+冷冻射手碎冰核爆）+ 汤汤（下落提前引爆700%巨浪+1层寒+水龙卷法脆）+ 赛希（2重击晶体法术增幅+寒伤加深）+ 诀（阵诀 意 复制寒附着+寒冷脆弱）",
    mainControlOp: "伊冯",
    buildSquad: (r) => [
      createOperatorLoadout("伊冯", r?.["伊冯"], "main_dps"),
      createOperatorLoadout("汤汤", r?.["汤汤"], "sub_dps"),
      createOperatorLoadout("赛希", r?.["赛希"], "support"),
      createOperatorLoadout("诀", r?.["诀"], "support"),
    ],
  },
  {
    id: "phys_lifeng_pograni",
    name: "管理员 × 黎风 × 骏卫 物理破防队",
    tag: "4破防碎甲 + 1400%结晶",
    description:
      "管理员主控（连携挂源石结晶+80能量大招1400%核爆）+ 陈千语（破防追击辅助）+ 黎风（物理脆弱+连击增幅）+ 骏卫（消破防挂碎甲物易伤+高额回技力）",
    mainControlOp: "管理员",
    buildSquad: (r) => [
      createOperatorLoadout("管理员", r?.["管理员"], "main_dps"),
      createOperatorLoadout("陈千语", r?.["陈千语"], "support"),
      createOperatorLoadout("黎风", r?.["黎风"], "sub_dps"),
      createOperatorLoadout("骏卫", r?.["骏卫"], "battery"),
    ],
  },
];

const COMBAT_STORAGE_KEY = "efkit:combat:v1";

export function createDefaultCombatState(
  roster?: Record<string, OperatorProfileEntry>
): CombatPlannerState {
  const defaultEnemy = COMBAT_CATALOG.enemies[0];
  const defaultPreset = COMBAT_SQUAD_PRESETS[0];
  return {
    version: 6,
    presetId: defaultPreset.id,
    startMode: "cold",
    horizonSeconds: 0,
    chargeRounds: 0,
    mainControlOp: defaultPreset.mainControlOp,
    squad: defaultPreset.buildSquad(roster),
    target: {
      enemyId: defaultEnemy.id,
      level: 90,
      def: defaultEnemy.def,
      res: { ...defaultEnemy.res },
    },
    microTechs: { ...DEFAULT_MICRO_TECHS },
    customTimeline: null,
  };
}

export function sanitizeCombatState(
  raw: Partial<CombatPlannerState> | null | undefined,
  roster?: Record<string, OperatorProfileEntry>
): CombatPlannerState {
  const fallback = createDefaultCombatState(roster);
  if (!raw || typeof raw !== "object") return fallback;

  const squad =
    Array.isArray(raw.squad) && raw.squad.length === 4
      ? (raw.squad.map((slot, idx) => {
          if (!slot || !COMBAT_CATALOG.operators[slot.operatorName]) {
            return fallback.squad[idx];
          }
          const allowedRoles = allowedRolesForOperator(slot.operatorName);
          const roleWasInvalidUtilityDps =
            !allowedRoles.includes(slot.role);
          const sanitizedRole = roleWasInvalidUtilityDps
            ? recommendRoleForOperator(slot.operatorName)
            : slot.role;
          const base = createOperatorLoadout(
            slot.operatorName,
            roster?.[slot.operatorName],
            sanitizedRole
          );
          const rawPot = Math.max(
            0,
            Math.min(5, Math.round(Number(slot.potential ?? 0) || 0))
          ) as 0 | 1 | 2 | 3 | 4 | 5;
          const savedWpn = slot.weaponId
            ? COMBAT_CATALOG.weapons[slot.weaponId]
            : undefined;
          const isLegacyPresetStarterWpn =
            (raw.version ?? 1) < 3 &&
            typeof raw.presetId === "string" &&
            raw.presetId !== "custom" &&
            (!savedWpn || savedWpn.rarity <= 3);
          const isLegacyPresetEquipRefresh =
            (raw.version ?? 1) < 5 &&
            typeof raw.presetId === "string" &&
            raw.presetId !== "custom";
          const migrateUtilityGear =
            (raw.version ?? 1) < 6 && roleWasInvalidUtilityDps;
          return {
            ...base,
            ...slot,
            role: sanitizedRole,
            weaponId:
              !savedWpn || isLegacyPresetStarterWpn || migrateUtilityGear
                ? base.weaponId
                : slot.weaponId,
            equipIds:
              isLegacyPresetEquipRefresh || migrateUtilityGear
                ? base.equipIds
                : slot.equipIds,
            battleRule: migrateUtilityGear ? base.battleRule : slot.battleRule,
            ultRule: migrateUtilityGear ? base.ultRule : slot.ultRule,
            potential: rawPot,
            level: Math.max(1, Math.min(90, Number(slot.level) || 90)),
            elite: Math.max(0, Math.min(4, Number(slot.elite) ?? 4)),
            weaponLevel: Math.max(
              1,
              Math.min(90, Number(slot.weaponLevel) || 90)
            ),
            equipForge: Math.max(
              0,
              Math.min(3, Number(slot.equipForge) ?? 3)
            ) as 0 | 1 | 2 | 3,
          };
        }) as CombatPlannerState["squad"])
      : fallback.squad;

  const enemy =
    COMBAT_CATALOG.enemies.find((e) => e.id === raw.target?.enemyId) ??
    COMBAT_CATALOG.enemies[0];

  // Auto-migrate v1 cached microTechs so bizarre toggle-spam / qimo / pickup steps don't persist from v1!
  const isV2Plus = typeof raw.version === "number" && raw.version >= 2;
  const rawMicro: Partial<CombatMicroTechConfig> = isV2Plus
    ? (raw.microTechs ?? {})
    : {};
  const microTechs: CombatMicroTechConfig = {
    liinoToggleCharge:
      typeof rawMicro.liinoToggleCharge === "boolean"
        ? rawMicro.liinoToggleCharge
        : DEFAULT_MICRO_TECHS.liinoToggleCharge,
    juePrisonPullAndDetonate:
      typeof rawMicro.juePrisonPullAndDetonate === "boolean"
        ? rawMicro.juePrisonPullAndDetonate
        : DEFAULT_MICRO_TECHS.juePrisonPullAndDetonate,
    tangPlungeDetonate:
      typeof rawMicro.tangPlungeDetonate === "boolean"
        ? rawMicro.tangPlungeDetonate
        : DEFAULT_MICRO_TECHS.tangPlungeDetonate,
    jsspsiInkSoulDetonate:
      typeof rawMicro.jsspsiInkSoulDetonate === "boolean"
        ? rawMicro.jsspsiInkSoulDetonate
        : DEFAULT_MICRO_TECHS.jsspsiInkSoulDetonate,
    sweetpieFieldPickup:
      typeof rawMicro.sweetpieFieldPickup === "boolean"
        ? rawMicro.sweetpieFieldPickup
        : DEFAULT_MICRO_TECHS.sweetpieFieldPickup,
    earlyBombAndDerivedTech:
      typeof rawMicro.earlyBombAndDerivedTech === "boolean"
        ? rawMicro.earlyBombAndDerivedTech
        : DEFAULT_MICRO_TECHS.earlyBombAndDerivedTech,
  };

  const rawHorizon = Number(raw.horizonSeconds);
  const horizonSeconds =
    rawHorizon === 24 || rawHorizon === 45
      ? rawHorizon
      : 0;

  const rawRounds = Number(raw.chargeRounds ?? 0);
  const chargeRounds: 0 | 1 | 2 | 3 =
    rawRounds === 1 || rawRounds === 2 || rawRounds === 3 ? rawRounds : 0;

  const rawMainCtrl =
    (raw.version ?? 1) < 5 &&
    raw.presetId === "cryst_jsspsi_lastrite" &&
    raw.mainControlOp === "别礼"
      ? "祀"
      : typeof raw.mainControlOp === "string"
        ? raw.mainControlOp
        : undefined;
  const mainControlOp = resolveMainControlOp(squad, rawMainCtrl);

  return {
    version: 6,
    presetId:
      typeof raw.presetId === "string" ? raw.presetId : fallback.presetId,
    startMode: raw.startMode === "hot" ? "hot" : "cold",
    horizonSeconds,
    chargeRounds,
    mainControlOp,
    squad,
    target: {
      enemyId: enemy.id,
      level: Math.max(1, Math.min(90, Number(raw.target?.level) || 90)),
      def: Math.max(0, Math.min(2000, Number(raw.target?.def ?? enemy.def))),
      res: {
        Physical: Math.max(
          -80,
          Math.min(90, Number(raw.target?.res?.Physical ?? enemy.res.Physical))
        ),
        Fire: Math.max(
          -80,
          Math.min(90, Number(raw.target?.res?.Fire ?? enemy.res.Fire))
        ),
        Pulse: Math.max(
          -80,
          Math.min(90, Number(raw.target?.res?.Pulse ?? enemy.res.Pulse))
        ),
        Cryst: Math.max(
          -80,
          Math.min(90, Number(raw.target?.res?.Cryst ?? enemy.res.Cryst))
        ),
        Natural: Math.max(
          -80,
          Math.min(90, Number(raw.target?.res?.Natural ?? enemy.res.Natural))
        ),
      },
    },
    microTechs,
    customTimeline: Array.isArray(raw.customTimeline)
      ? raw.customTimeline.filter((step) => step && step.kind !== "finisher")
      : null,
  };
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
    if (
      (operatorName === "莱万汀" && actionLabel?.includes("强化")) ||
      (operatorName === "祀" && actionLabel?.includes("起墨"))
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

export function loadCombatState(
  roster?: Record<string, OperatorProfileEntry>
): CombatPlannerState {
  try {
    const raw = localStorage.getItem(COMBAT_STORAGE_KEY);
    if (!raw) return createDefaultCombatState(roster);
    return sanitizeCombatState(JSON.parse(raw), roster);
  } catch {
    return createDefaultCombatState(roster);
  }
}

export function saveCombatState(state: CombatPlannerState): void {
  try {
    localStorage.setItem(COMBAT_STORAGE_KEY, JSON.stringify(state));
  } catch {
    // ignore storage errors
  }
}
