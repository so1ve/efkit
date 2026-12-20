import rawCatalog from "../data/planner-catalog.json";
import { OPERATOR_ID, resolveOperatorId, type OperatorId, type OperatorSlug } from "./operators.gen";
import type { GrowAllocation, MfgKind } from "./types";

export const LEVEL_MILESTONES = [1, 20, 40, 60, 80, 90] as const;
export const ELITE_MAX_LEVEL = [20, 40, 60, 80, 90] as const;
export const ELITE_MIN_LEVEL = [1, 20, 40, 60, 80] as const;
export const ELITE_MAX_SKILL = [1, 3, 6, 9, 12] as const;

/** Stage V (80 sanity) exact protocol space benchmarks from RewardTable */
export const COMBAT_EXP_PER_80 = 170_000; // 17x 高级作战记录
export const COGNITIVE_RAW_EXP_PER_80 = 68_000; // 6x 高级认知载体 + 8x 初级认知载体
export const WEAPON_EXP_PER_80 = 170_000; // 16x 套组 + 10x 装置
export const TCREDS_PER_80 = 34_000; // dung01_gold05
export const EXP_EQUIV_PER_SANITY = COMBAT_EXP_PER_80 / 80; // 2125 battle-record-equiv EXP / sanity
export const COGNITIVE_EQUIV_FACTOR = COMBAT_EXP_PER_80 / COGNITIVE_RAW_EXP_PER_80; // 2.5x exact
export const TCREDS_PER_SANITY = TCREDS_PER_80 / 80; // 425 T-Creds / sanity
export const DEFAULT_DAILY_SANITY = 200;
export const PROGRESS_PER_HOUR = 360_000;

export interface CatalogItem {
  id: string;
  name: string;
  rarity: number;
  category: "currency_exp" | "grow_cabin" | "dungeon" | "rare";
  icon: string;
  grow?: {
    kind: "crystal" | "fungus" | "mineral";
    cabinLevel: number;
    outputCount: number;
    totalProgress: number;
  };
  dungeon?: {
    dungeon: string;
    stamina: number;
    yield: number;
  };
  boss?: {
    bossStage: string;
    bossSubStage: string;
    stamina: number;
    yield: number;
    altStage: string;
    altStamina: number;
    altYield: number;
  };
  sourceHint?: string;
}

export interface CatalogWeapon {
  id: string;
  name: string;
  rarity: number;
  weaponType: number;
  icon: string;
  levelTemplate: string;
  breakTemplate: string;
}

export interface CostStep {
  gold: number;
  items: [string, number][];
}

export interface OperatorNodeCost extends CostStep {
  id: string;
  name?: string;
  breakStage: number;
  slot?: number;
  index?: number;
  level?: number;
}

export interface OperatorSkillCatalog {
  type: string; // "普攻" | "战技" | "连携" | "终结"
  name: string;
  levels: Record<string, CostStep>;
}

export interface PlannerOperatorCatalog {
  id: OperatorId;
  slug: OperatorSlug;
  name: string;
  enName: string;
  portrait: string;
  rarity: number;
  weaponType: number;
  recommendedWeapons: string[];
  defaultWeaponId: string;
  breaks: Record<string, CostStep>;
  equipBreaks: Record<string, CostStep>;
  skills: OperatorSkillCatalog[];
  talents: OperatorNodeCost[];
  attributes: OperatorNodeCost[];
  baseSkills: OperatorNodeCost[];
}

interface RawPlannerCatalog {
  version: string;
  charLevelUp: [number, number][];
  items: Record<string, CatalogItem>;
  weapons: Record<string, CatalogWeapon>;
  weaponLevelCurves: Record<string, [number, number][]>;
  weaponBreakTemplates: Record<string, Record<string, CostStep>>;
  operators: Record<string, PlannerOperatorCatalog>;
}

export const PLANNER_CATALOG = rawCatalog as unknown as RawPlannerCatalog;

export function getPlannerOperator(
  idOrName: string | null | undefined
): PlannerOperatorCatalog | undefined {
  const id = resolveOperatorId(idOrName);
  return id ? PLANNER_CATALOG.operators[id] : undefined;
}

export const PLANNER_OPERATORS: PlannerOperatorCatalog[] = Object.values(
  PLANNER_CATALOG.operators
).sort((a, b) => {
  if (a.id === OPERATOR_ID.mimino) return -1;
  if (b.id === OPERATOR_ID.mimino) return 1;
  if (a.id === OPERATOR_ID.kay) return -1;
  if (b.id === OPERATOR_ID.kay) return 1;
  return b.rarity - a.rarity || a.name.localeCompare(b.name, "zh-CN");
});

export function weaponsForOperator(operatorIdOrName: string): CatalogWeapon[] {
  const op = getPlannerOperator(operatorIdOrName);
  if (!op) return [];
  const recSet = new Set(op.recommendedWeapons);
  const matching = Object.values(PLANNER_CATALOG.weapons).filter(
    (w) => w.weaponType === op.weaponType
  );
  return matching.sort((a, b) => {
    const aRec = op.recommendedWeapons.indexOf(a.id);
    const bRec = op.recommendedWeapons.indexOf(b.id);
    if (aRec !== -1 && bRec !== -1) return aRec - bRec;
    if (aRec !== -1) return -1;
    if (bRec !== -1) return 1;
    if (recSet.has(a.id) !== recSet.has(b.id)) return recSet.has(a.id) ? -1 : 1;
    return b.rarity - a.rarity || a.name.localeCompare(b.name, "zh-CN");
  });
}

export function defaultWeaponForOperator(operatorName: string): string {
  const op = getPlannerOperator(operatorName);
  if (!op) return "";
  for (const wid of op.recommendedWeapons) {
    if (PLANNER_CATALOG.weapons[wid]) return wid;
  }
  const all = weaponsForOperator(operatorName);
  return all[0]?.id ?? "";
}

export function minBreakForLevel(lv: number): number {
  if (lv > 80) return 4;
  if (lv > 60) return 3;
  if (lv > 40) return 2;
  if (lv > 20) return 1;
  return 0;
}

export function maxLevelForBreak(brk: number): number {
  return ELITE_MAX_LEVEL[Math.max(0, Math.min(4, brk))];
}

export function maxSkillForElite(elite: number): number {
  return ELITE_MAX_SKILL[Math.max(0, Math.min(4, elite))];
}

export function formatSkillLevel(lv: number): string {
  if (lv === 10) return "专一";
  if (lv === 11) return "专二";
  if (lv === 12) return "专三";
  return `Lv.${lv}`;
}

export type GoalPresetId = "combat_80" | "core_m3" | "grad_90" | "base_e4";

export interface UpgradeGoal {
  id: string;
  enabled: boolean;
  operatorName: string;
  curLevel: number;
  curElite: number;
  targetLevel: number;
  targetElite: number;
  /** [普攻, 战技, 连携, 终结] levels 1..12 */
  curSkills: [number, number, number, number];
  targetSkills: [number, number, number, number];
  includeTalents: boolean;
  includeAttributes: boolean;
  includeBaseSkills: boolean;
  includeWeapon: boolean;
  weaponId: string;
  curWeaponLevel: number;
  curWeaponBreak: number;
  targetWeaponLevel: number;
  targetWeaponBreak: number;
}

export interface PlannerState {
  version: 2;
  goals: UpgradeGoal[];
  /**
   * Inventory keyed by itemId:
   * - item_expcard_stage1_high: books (10,000 EXP each)
   * - item_expcard_stage2_high: books (10,000 raw cognitive EXP each)
   * - item_weapon_expcard_high: books (10,000 weapon EXP each)
   * - item_gold: units of 10,000 T-Creds (万折金票)
   * - all other items: exact item count (个)
   */
  inventory: Record<string, number>;
  dailySanity: number;
  includeBaseOutput?: boolean;
}

export function createGoalForOperator(
  operatorName: string,
  preset: GoalPresetId = "core_m3"
): UpgradeGoal {
  const base: UpgradeGoal = {
    id: `goal-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
    enabled: true,
    operatorName,
    curLevel: 1,
    curElite: 0,
    targetLevel: 80,
    targetElite: 4,
    curSkills: [1, 1, 1, 1],
    targetSkills: [9, 12, 9, 12],
    includeTalents: true,
    includeAttributes: true,
    includeBaseSkills: true,
    includeWeapon: true,
    weaponId: defaultWeaponForOperator(operatorName),
    curWeaponLevel: 1,
    curWeaponBreak: 0,
    targetWeaponLevel: 80,
    targetWeaponBreak: 4,
  };
  return applyGoalPreset(base, preset);
}

export function applyGoalPreset(goal: UpgradeGoal, preset: GoalPresetId): UpgradeGoal {
  const clampSkills = (targets: [number, number, number, number]): [number, number, number, number] =>
    [
      Math.max(goal.curSkills[0], targets[0]),
      Math.max(goal.curSkills[1], targets[1]),
      Math.max(goal.curSkills[2], targets[2]),
      Math.max(goal.curSkills[3], targets[3]),
    ];

  const weaponId = goal.weaponId || defaultWeaponForOperator(goal.operatorName);

  if (preset === "grad_90") {
    return {
      ...goal,
      targetLevel: Math.max(goal.curLevel, 90),
      targetElite: 4,
      targetSkills: clampSkills([12, 12, 12, 12]),
      includeTalents: true,
      includeAttributes: true,
      includeBaseSkills: true,
      includeWeapon: Boolean(weaponId),
      weaponId,
      targetWeaponLevel: Math.max(goal.curWeaponLevel, 90),
      targetWeaponBreak: 4,
    };
  }
  if (preset === "core_m3") {
    return {
      ...goal,
      targetLevel: Math.max(goal.curLevel, 80),
      targetElite: 4,
      targetSkills: clampSkills([9, 12, 9, 12]),
      includeTalents: true,
      includeAttributes: true,
      includeBaseSkills: true,
      includeWeapon: Boolean(weaponId),
      weaponId,
      targetWeaponLevel: Math.max(goal.curWeaponLevel, 80),
      targetWeaponBreak: Math.max(goal.curWeaponBreak, 4),
    };
  }
  if (preset === "combat_80") {
    const te = Math.max(goal.curElite, 3);
    const maxSk = maxSkillForElite(te);
    return {
      ...goal,
      targetLevel: Math.max(goal.curLevel, 80),
      targetElite: te,
      targetSkills: clampSkills([
        Math.min(9, maxSk),
        Math.min(9, maxSk),
        Math.min(9, maxSk),
        Math.min(9, maxSk),
      ]),
      includeTalents: true,
      includeAttributes: true,
      includeBaseSkills: true,
      includeWeapon: Boolean(weaponId),
      weaponId,
      targetWeaponLevel: Math.max(goal.curWeaponLevel, 80),
      targetWeaponBreak: Math.max(goal.curWeaponBreak, 3),
    };
  }
  // base_e4: 基建精四工具人（只升到精四门槛 Lv.80 + 精四突破 + 基建技能节点）
  return {
    ...goal,
    targetLevel: Math.max(goal.curLevel, 80),
    targetElite: 4,
    targetSkills: [...goal.curSkills] as [number, number, number, number],
    includeTalents: false,
    includeAttributes: false,
    includeBaseSkills: true,
    includeWeapon: false,
    weaponId,
  };
}

export function sanitizeGoal(goal: UpgradeGoal): UpgradeGoal {
  const rawCurLevel = Math.max(1, Math.min(90, Math.round(goal.curLevel || 1)));
  const curElite = Math.max(
    minBreakForLevel(rawCurLevel),
    Math.min(4, Math.round(goal.curElite ?? minBreakForLevel(rawCurLevel)))
  );
  const curLevel = Math.max(
    ELITE_MIN_LEVEL[curElite],
    Math.min(ELITE_MAX_LEVEL[curElite], rawCurLevel)
  );

  const rawTargetLevel = Math.max(curLevel, Math.min(90, Math.round(goal.targetLevel || curLevel)));
  const targetElite = Math.max(
    curElite,
    minBreakForLevel(rawTargetLevel),
    Math.min(4, Math.round(goal.targetElite ?? minBreakForLevel(rawTargetLevel)))
  );
  const targetLevel = Math.max(
    curLevel,
    ELITE_MIN_LEVEL[targetElite],
    Math.min(ELITE_MAX_LEVEL[targetElite], rawTargetLevel)
  );

  const curMaxSk = maxSkillForElite(curElite);
  const tgtMaxSk = maxSkillForElite(targetElite);
  const curSkills = (goal.curSkills ?? [1, 1, 1, 1]).map((v) =>
    Math.max(1, Math.min(curMaxSk, Math.round(v || 1)))
  ) as [number, number, number, number];
  const targetSkills = (goal.targetSkills ?? [9, 9, 9, 9]).map((v, i) =>
    Math.max(curSkills[i], Math.min(tgtMaxSk, Math.round(v || curSkills[i])))
  ) as [number, number, number, number];

  const rawCurWpnLevel = Math.max(1, Math.min(90, Math.round(goal.curWeaponLevel || 1)));
  const curWeaponBreak = Math.max(
    minBreakForLevel(rawCurWpnLevel),
    Math.min(4, Math.round(goal.curWeaponBreak ?? minBreakForLevel(rawCurWpnLevel)))
  );
  const curWeaponLevel = Math.max(
    ELITE_MIN_LEVEL[curWeaponBreak],
    Math.min(ELITE_MAX_LEVEL[curWeaponBreak], rawCurWpnLevel)
  );

  const rawTgtWpnLevel = Math.max(
    curWeaponLevel,
    Math.min(90, Math.round(goal.targetWeaponLevel || curWeaponLevel))
  );
  const targetWeaponBreak = Math.max(
    curWeaponBreak,
    minBreakForLevel(rawTgtWpnLevel),
    Math.min(4, Math.round(goal.targetWeaponBreak ?? minBreakForLevel(rawTgtWpnLevel)))
  );
  const targetWeaponLevel = Math.max(
    curWeaponLevel,
    ELITE_MIN_LEVEL[targetWeaponBreak],
    Math.min(ELITE_MAX_LEVEL[targetWeaponBreak], rawTgtWpnLevel)
  );

  const weaponId =
    goal.weaponId && PLANNER_CATALOG.weapons[goal.weaponId]
      ? goal.weaponId
      : defaultWeaponForOperator(goal.operatorName);

  return {
    ...goal,
    enabled: goal.enabled !== false,
    curLevel,
    curElite,
    targetLevel,
    targetElite,
    curSkills,
    targetSkills,
    includeTalents: goal.includeTalents !== false,
    includeAttributes: goal.includeAttributes !== false,
    includeBaseSkills: goal.includeBaseSkills !== false,
    weaponId,
    curWeaponLevel,
    curWeaponBreak,
    targetWeaponLevel,
    targetWeaponBreak,
  };
}

export interface GoalCostBreakdown {
  combatExp: number;
  cognitiveExp: number;
  weaponExp: number;
  tcreds: number;
  tcredsByPart: {
    level: number;
    elite: number;
    skills: number;
    nodes: number;
    weapon: number;
  };
  /** Exact material counts (excluding EXP & T-Creds) */
  items: Record<string, number>;
  /** Equivalent sanity if everything in this goal were farmed in Protocol Space Stage V */
  sanityEquiv: number;
}

export function computeGoalCost(rawGoal: UpgradeGoal): GoalCostBreakdown {
  const goal = sanitizeGoal(rawGoal);
  const op = getPlannerOperator(goal.operatorName);

  let combatExp = 0;
  let cognitiveExp = 0;
  let weaponExp = 0;
  const tcredsByPart = { level: 0, elite: 0, skills: 0, nodes: 0, weapon: 0 };
  const items: Record<string, number> = {};

  const addItems = (pairs: [string, number][]) => {
    for (const [iid, cnt] of pairs) {
      if (cnt > 0) items[iid] = (items[iid] ?? 0) + cnt;
    }
  };

  // 1. Operator leveling (1..90 exact table)
  for (let lv = goal.curLevel; lv < goal.targetLevel; lv++) {
    const row = PLANNER_CATALOG.charLevelUp[lv - 1];
    if (!row) continue;
    if (lv < 60) {
      combatExp += row[0];
    } else {
      cognitiveExp += row[0];
    }
    tcredsByPart.level += row[1];
  }

  if (op) {
    // 2. Elite breakthroughs + equip tier breaks
    for (let e = goal.curElite + 1; e <= goal.targetElite; e++) {
      const brk = op.breaks[String(e)];
      if (brk) {
        tcredsByPart.elite += brk.gold;
        addItems(brk.items);
      }
      const eq = op.equipBreaks[String(e)];
      if (eq && (goal.includeTalents || goal.includeAttributes)) {
        tcredsByPart.nodes += eq.gold;
        addItems(eq.items);
      }
    }

    // 3. Four battle skills (Lv.2..12)
    for (let s = 0; s < Math.min(4, op.skills.length); s++) {
      const sk = op.skills[s];
      for (let lv = goal.curSkills[s] + 1; lv <= goal.targetSkills[s]; lv++) {
        const step = sk.levels[String(lv)];
        if (step) {
          tcredsByPart.skills += step.gold;
          addItems(step.items);
        }
      }
    }

    // 4. Optional Talent / Attribute / BaseSkill nodes unlocked in (curElite, targetElite]
    if (goal.includeTalents) {
      for (const n of op.talents) {
        if (n.breakStage > goal.curElite && n.breakStage <= goal.targetElite) {
          tcredsByPart.nodes += n.gold;
          addItems(n.items);
        }
      }
    }
    if (goal.includeAttributes) {
      for (const n of op.attributes) {
        if (n.breakStage > goal.curElite && n.breakStage <= goal.targetElite) {
          tcredsByPart.nodes += n.gold;
          addItems(n.items);
        }
      }
    }
    if (goal.includeBaseSkills) {
      for (const n of op.baseSkills) {
        if (n.breakStage > goal.curElite && n.breakStage <= goal.targetElite) {
          tcredsByPart.nodes += n.gold;
          addItems(n.items);
        }
      }
    }
  }

  // 5. Companion weapon exact leveling & tuning breakthroughs
  if (goal.includeWeapon && goal.weaponId) {
    const wpn = PLANNER_CATALOG.weapons[goal.weaponId];
    if (wpn) {
      const curve = PLANNER_CATALOG.weaponLevelCurves[wpn.levelTemplate] ?? [];
      for (let lv = goal.curWeaponLevel; lv < goal.targetWeaponLevel; lv++) {
        const row = curve[lv - 1];
        if (row) {
          weaponExp += row[0];
          tcredsByPart.weapon += row[1];
        }
      }
      const brkTpl = PLANNER_CATALOG.weaponBreakTemplates[wpn.breakTemplate] ?? {};
      for (let b = goal.curWeaponBreak + 1; b <= goal.targetWeaponBreak; b++) {
        const step = brkTpl[String(b)];
        if (step) {
          tcredsByPart.weapon += step.gold;
          addItems(step.items);
        }
      }
    }
  }

  const tcreds =
    tcredsByPart.level +
    tcredsByPart.elite +
    tcredsByPart.skills +
    tcredsByPart.nodes +
    tcredsByPart.weapon;

  // Equivalent sanity (EXP + T-Creds + farmable dungeon mats + boss hunter mats)
  let matSanity = 0;
  for (const [iid, cnt] of Object.entries(items)) {
    const meta = PLANNER_CATALOG.items[iid];
    if (meta?.dungeon) {
      matSanity += (cnt / meta.dungeon.yield) * meta.dungeon.stamina;
    } else if (iid.startsWith("item_char_skill_specialize_")) {
      // Boss hunter mode: 120 sanity for ~3 drops
      matSanity += (cnt / 3) * 120;
    }
  }

  const sanityEquiv =
    (combatExp + cognitiveExp * COGNITIVE_EQUIV_FACTOR + weaponExp) / EXP_EQUIV_PER_SANITY +
    tcreds / TCREDS_PER_SANITY +
    matSanity;

  return {
    combatExp,
    cognitiveExp,
    weaponExp,
    tcreds,
    tcredsByPart,
    items,
    sanityEquiv,
  };
}

export interface MaterialRequirementRow {
  item: CatalogItem;
  gross: number;
  owned: number;
  net: number;
  /** Display unit ("本" | "万" | "个") */
  unit: string;
  /** Dungeon runs if farmable */
  runs: number | null;
  sanity: number | null;
  /** Growth cabin days if growable (null if not a plant/fungus/mineral, Infinity if 0 plots assigned) */
  growDays: number | null;
  growBaseHours: number | null;
}

export interface DungeonPlanRow {
  name: string;
  runs: number;
  sanity: number;
  detail: string;
  altNote?: string;
  icons?: string[];
  kind: "boss" | "protocol";
}

export interface PlannerSummary {
  activeGoalCount: number;
  grossCombatExp: number;
  grossCognitiveExp: number;
  grossWeaponExp: number;
  grossTcreds: number;
  netCombatExp: number;
  netCognitiveExp: number;
  netWeaponExp: number;
  netTcreds: number;
  /** Battle-record-equivalent net operator EXP (netCombatExp + 2.5 * netCognitiveExp) */
  netOpExpEquiv: number;
  /** Total protocol space sanity without Dijiang manufacturing */
  pureFarmSanity: number;
  pureFarmDays: number;
  /** Sanity spent strictly on non-manufacturing dungeons (T-Creds + Break + Skill + Boss) */
  fixedDungeonSanity: number;
  /** Estimated graduation days combining daily sanity + Dijiang manufacturing */
  withBaseDays: number;
  baseSavedSanity: number;
  daysSaved: number;
  /** Growth cabin bottlenecks & recommendations */
  growBaseHoursByKind: { crystal: number; fungus: number; mineral: number };
  growDaysByKind: { crystal: number; fungus: number; mineral: number };
  growTotalDays: number;
  growMissingPlotKinds: ("晶植" | "菌类" | "矿物")[];
  recommendedGrow: GrowAllocation | null;
  recommendedGrowLabel: string | null;
  /** Manufacturing cabin recommendation */
  recommendedMfg: [MfgKind, MfgKind] | null;
  recommendedMfgLabel: string | null;
  /** Grouped material rows for the interactive checklist & inventory grid */
  materials: {
    currencyExp: MaterialRequirementRow[];
    dungeon: MaterialRequirementRow[];
    growCabin: MaterialRequirementRow[];
    rare: MaterialRequirementRow[];
  };
  /** Actionable dungeon run breakdown */
  dungeonPlan: DungeonPlanRow[];
}

export function computePlannerSummary(
  state: PlannerState,
  baseOpExpDaily: number,
  baseWpExpDaily: number,
  currentMfg: [MfgKind, MfgKind],
  currentGrow: GrowAllocation,
  maxGrowPlots: number,
  growDailyEqHoursTotal: number
): PlannerSummary {
  let grossCombatExp = 0;
  let grossCognitiveExp = 0;
  let grossWeaponExp = 0;
  let grossTcreds = 0;
  const grossItems: Record<string, number> = {};
  let activeGoalCount = 0;

  for (const g of state.goals) {
    if (g.enabled === false) continue;
    activeGoalCount++;
    const c = computeGoalCost(g);
    grossCombatExp += c.combatExp;
    grossCognitiveExp += c.cognitiveExp;
    grossWeaponExp += c.weaponExp;
    grossTcreds += c.tcreds;
    for (const [iid, cnt] of Object.entries(c.items)) {
      grossItems[iid] = (grossItems[iid] ?? 0) + cnt;
    }
  }

  const inv = state.inventory ?? {};
  const ownedCombatBooks = Math.max(0, Number(inv.item_expcard_stage1_high) || 0);
  const ownedCognitiveBooks = Math.max(0, Number(inv.item_expcard_stage2_high) || 0);
  const ownedWeaponBooks = Math.max(0, Number(inv.item_weapon_expcard_high) || 0);
  const ownedTcredsWan = Math.max(0, Number(inv.item_gold) || 0);

  const netCombatExp = Math.max(0, grossCombatExp - ownedCombatBooks * 10_000);
  const netCognitiveExp = Math.max(0, grossCognitiveExp - ownedCognitiveBooks * 10_000);
  const netWeaponExp = Math.max(0, grossWeaponExp - ownedWeaponBooks * 10_000);
  const netTcreds = Math.max(0, grossTcreds - ownedTcredsWan * 10_000);
  const netOpExpEquiv = netCombatExp + netCognitiveExp * COGNITIVE_EQUIV_FACTOR;

  // Growth cabin effective hours per plot per day
  const curUsedPlots = currentGrow.crystal + currentGrow.fungus + currentGrow.mineral;
  const eqHoursPerPlotPerDay =
    curUsedPlots > 0 && growDailyEqHoursTotal > 0
      ? growDailyEqHoursTotal / curUsedPlots
      : 24;

  const growBaseHoursByKind = { crystal: 0, fungus: 0, mineral: 0 };

  // Build MaterialRequirementRows
  const currencyExpRows: MaterialRequirementRow[] = [];
  const pushExpOrGold = (
    itemId: string,
    grossUnits: number,
    ownedUnits: number,
    unit: string,
    unitsPerRun: number,
    staminaPerRun: number
  ) => {
    if (grossUnits <= 0.001) return;
    const item = PLANNER_CATALOG.items[itemId];
    if (!item) return;
    const net = Math.max(0, grossUnits - ownedUnits);
    const runs = net > 0 ? net / unitsPerRun : 0;
    currencyExpRows.push({
      item,
      gross: Math.ceil(grossUnits * 10) / 10,
      owned: ownedUnits,
      net: Math.ceil(net * 10) / 10,
      unit,
      runs,
      sanity: runs * staminaPerRun,
      growDays: null,
      growBaseHours: null,
    });
  };

  pushExpOrGold(
    "item_expcard_stage1_high",
    Math.ceil(grossCombatExp / 10_000),
    ownedCombatBooks,
    "本",
    17,
    80
  );
  pushExpOrGold(
    "item_expcard_stage2_high",
    Math.ceil(grossCognitiveExp / 10_000),
    ownedCognitiveBooks,
    "本",
    6.8,
    80
  );
  pushExpOrGold(
    "item_weapon_expcard_high",
    Math.ceil(grossWeaponExp / 10_000),
    ownedWeaponBooks,
    "本",
    17,
    80
  );
  pushExpOrGold(
    "item_gold",
    Math.round((grossTcreds / 10_000) * 10) / 10,
    ownedTcredsWan,
    "万",
    3.4,
    80
  );

  const dungeonRows: MaterialRequirementRow[] = [];
  const growCabinRows: MaterialRequirementRow[] = [];
  const rareRows: MaterialRequirementRow[] = [];

  let dungeonMatSanity = 0;
  let bossMatSanity = 0;
  const dungeonPlanMap = new Map<
    string,
    {
      runs: number;
      sanity: number;
      parts: string[];
      altNote?: string;
      icons: string[];
      kind: "boss" | "protocol";
    }
  >();

  const addDungeonPlan = (
    name: string,
    intRuns: number,
    exactSanity: number,
    partText: string,
    opts?: { altNote?: string; icon?: string; kind?: "boss" | "protocol" }
  ) => {
    if (intRuns <= 0) return;
    const prev = dungeonPlanMap.get(name) ?? {
      runs: 0,
      sanity: 0,
      parts: [],
      altNote: opts?.altNote,
      icons: [],
      kind: opts?.kind ?? "protocol",
    };
    prev.runs += intRuns;
    prev.sanity += exactSanity;
    prev.parts.push(partText);
    if (opts?.altNote) prev.altNote = opts.altNote;
    if (opts?.icon && !prev.icons.includes(opts.icon)) {
      prev.icons.push(opts.icon);
    }
    dungeonPlanMap.set(name, prev);
  };

  if (netCognitiveExp > 0) {
    const exactR = netCognitiveExp / COGNITIVE_RAW_EXP_PER_80;
    const intR = Math.ceil(exactR);
    addDungeonPlan(
      "协议空间 干员经验（噩梦昭显之地）",
      intR,
      exactR * 80,
      `认知载体 缺 ${(netCognitiveExp / 10_000).toFixed(1)}万 (${intR}把)`,
      { icon: "/images/items/item_expcard_stage2_high.png", kind: "protocol" }
    );
  }
  if (netCombatExp > 0) {
    const exactR = netCombatExp / COMBAT_EXP_PER_80;
    const intR = Math.ceil(exactR);
    addDungeonPlan(
      "协议空间 干员经验（噩梦昭显之地）",
      intR,
      exactR * 80,
      `作战记录 缺 ${(netCombatExp / 10_000).toFixed(1)}万 (${intR}把)`,
      { icon: "/images/items/item_expcard_stage1_high.png", kind: "protocol" }
    );
  }
  if (netWeaponExp > 0) {
    const exactR = netWeaponExp / WEAPON_EXP_PER_80;
    const intR = Math.ceil(exactR);
    addDungeonPlan(
      "协议空间 武器经验（铳匠们的埋骨冢）",
      intR,
      exactR * 80,
      `武器经验 缺 ${(netWeaponExp / 10_000).toFixed(1)}万`,
      { icon: "/images/items/item_weapon_expcard_high.png", kind: "protocol" }
    );
  }
  if (netTcreds > 0) {
    const exactR = netTcreds / TCREDS_PER_80;
    const intR = Math.ceil(exactR);
    addDungeonPlan(
      "协议空间 钱币收集（金币之祝）",
      intR,
      exactR * 80,
      `折金票 缺 ${(netTcreds / 10_000).toFixed(1)}万`,
      { icon: "/images/items/item_gold.png", kind: "protocol" }
    );
  }

  // Sort items higher-rarity first so higher-tier choices (e.g. 协议棱柱组) list before lower-tier
  const sortedGrossIds = Object.keys(grossItems).sort((a, b) => {
    const ra = PLANNER_CATALOG.items[a]?.rarity ?? 0;
    const rb = PLANNER_CATALOG.items[b]?.rarity ?? 0;
    return rb - ra || a.localeCompare(b);
  });

  for (const iid of sortedGrossIds) {
    const gross = grossItems[iid];
    if (gross <= 0) continue;
    const item = PLANNER_CATALOG.items[iid];
    if (!item) continue;
    const owned = Math.max(0, Math.round(Number(inv[iid]) || 0));
    const net = Math.max(0, gross - owned);

    if (item.category === "dungeon" && item.dungeon) {
      const runs = net > 0 ? Math.ceil(net / item.dungeon.yield) : 0;
      const exactSanity = (net / item.dungeon.yield) * item.dungeon.stamina;
      dungeonMatSanity += exactSanity;
      if (net > 0) {
        addDungeonPlan(
          item.dungeon.dungeon,
          runs,
          exactSanity,
          `${item.name} ×${net} (${runs}把)`,
          { icon: item.icon, kind: "protocol" }
        );
      }
      dungeonRows.push({
        item,
        gross,
        owned,
        net,
        unit: "个",
        runs,
        sanity: exactSanity,
        growDays: null,
        growBaseHours: null,
      });
    } else if (item.category === "grow_cabin" && item.grow) {
      const batches = net > 0 ? Math.ceil(net / item.grow.outputCount) : 0;
      const baseHours = batches * (item.grow.totalProgress / PROGRESS_PER_HOUR);
      growBaseHoursByKind[item.grow.kind] += baseHours;
      const assignedPlots = currentGrow[item.grow.kind];
      const growDays =
        net === 0
          ? 0
          : assignedPlots > 0
            ? baseHours / (assignedPlots * eqHoursPerPlotPerDay)
            : Number.POSITIVE_INFINITY;
      growCabinRows.push({
        item,
        gross,
        owned,
        net,
        unit: "个",
        runs: null,
        sanity: null,
        growDays,
        growBaseHours: baseHours,
      });
    } else {
      const bossMeta = item.boss;
      const runs =
        bossMeta && net > 0 ? Math.ceil(net / bossMeta.yield) : null;
      const sanity =
        bossMeta && net > 0
          ? (net / bossMeta.yield) * bossMeta.stamina
          : null;
      if (bossMeta && runs && sanity && net > 0) {
        bossMatSanity += sanity;
        const altRuns = Math.ceil(net / bossMeta.altYield);
        addDungeonPlan(
          `${bossMeta.bossStage}（深潜）`,
          runs,
          sanity,
          `${item.name} ×${net}（120理智/把，保底 ${bossMeta.yield} 个）`,
          {
            altNote: `或刷 ${bossMeta.altStage}（80理智 × ${altRuns} 把，保底 ${bossMeta.altYield} 个）`,
            icon: item.icon,
            kind: "boss",
          }
        );
      }
      rareRows.push({
        item,
        gross,
        owned,
        net,
        unit: "个",
        runs,
        sanity,
        growDays: null,
        growBaseHours: null,
      });
    }
  }

  // Sort rows: higher rarity / incomplete items first
  const sortMatRows = (rows: MaterialRequirementRow[]) =>
    rows.sort((a, b) => {
      const aDone = a.net === 0 ? 1 : 0;
      const bDone = b.net === 0 ? 1 : 0;
      if (aDone !== bDone) return aDone - bDone;
      return b.item.rarity - a.item.rarity || a.item.id.localeCompare(b.item.id);
    });
  sortMatRows(dungeonRows);
  sortMatRows(growCabinRows);
  sortMatRows(rareRows);

  const fixedDungeonSanity =
    netTcreds / TCREDS_PER_SANITY + dungeonMatSanity + bossMatSanity;
  const pureFarmSanity =
    fixedDungeonSanity + (netOpExpEquiv + netWeaponExp) / EXP_EQUIV_PER_SANITY;
  const dailySanity = Math.max(40, state.dailySanity || DEFAULT_DAILY_SANITY);
  const pureFarmDays = pureFarmSanity / dailySanity;

  // Binary search exact graduation days combining daily sanity + Dijiang manufacturing
  let lo = 0;
  let hi = pureFarmDays;
  for (let iter = 0; iter < 45; iter++) {
    const mid = (lo + hi) * 0.5;
    const remOpEquiv = Math.max(0, netOpExpEquiv - baseOpExpDaily * mid);
    const remWp = Math.max(0, netWeaponExp - baseWpExpDaily * mid);
    const neededSanity =
      fixedDungeonSanity + (remOpEquiv + remWp) / EXP_EQUIV_PER_SANITY;
    if (neededSanity <= mid * dailySanity) {
      hi = mid;
    } else {
      lo = mid;
    }
  }
  const withBaseDays = hi;
  const baseCoveredOp = Math.min(netOpExpEquiv, baseOpExpDaily * withBaseDays);
  const baseCoveredWp = Math.min(netWeaponExp, baseWpExpDaily * withBaseDays);
  const baseSavedSanity = (baseCoveredOp + baseCoveredWp) / EXP_EQUIV_PER_SANITY;
  const daysSaved = Math.max(0, pureFarmDays - withBaseDays);

  // Growth cabin days by category & smart 9-plot allocation recommendation
  const calcKindDays = (kind: "crystal" | "fungus" | "mineral") => {
    const hrs = growBaseHoursByKind[kind];
    if (hrs <= 0) return 0;
    const plots = currentGrow[kind];
    if (plots <= 0) return Number.POSITIVE_INFINITY;
    return hrs / (plots * eqHoursPerPlotPerDay);
  };
  const growDaysByKind = {
    crystal: calcKindDays("crystal"),
    fungus: calcKindDays("fungus"),
    mineral: calcKindDays("mineral"),
  };
  const growTotalDays = Math.max(
    growDaysByKind.crystal,
    growDaysByKind.fungus,
    growDaysByKind.mineral
  );

  const growMissingPlotKinds: ("晶植" | "菌类" | "矿物")[] = [];
  if (growBaseHoursByKind.crystal > 0 && currentGrow.crystal === 0) {
    growMissingPlotKinds.push("晶植");
  }
  if (growBaseHoursByKind.fungus > 0 && currentGrow.fungus === 0) {
    growMissingPlotKinds.push("菌类");
  }
  if (growBaseHoursByKind.mineral > 0 && currentGrow.mineral === 0) {
    growMissingPlotKinds.push("矿物");
  }

  let recommendedGrow: GrowAllocation | null = null;
  let recommendedGrowLabel: string | null = null;
  const totalGrowHrs =
    growBaseHoursByKind.crystal +
    growBaseHoursByKind.fungus +
    growBaseHoursByKind.mineral;

  if (totalGrowHrs > 0 && maxGrowPlots >= 3) {
    const kinds = (["crystal", "fungus", "mineral"] as const).filter(
      (k) => growBaseHoursByKind[k] > 0
    );
    const alloc: GrowAllocation = { crystal: 0, fungus: 0, mineral: 0 };
    let remPlots = maxGrowPlots;
    // Guarantee at least 1 plot for every needed kind
    for (const k of kinds) {
      if (remPlots > 0) {
        alloc[k] = 1;
        remPlots--;
      }
    }
    // Distribute remaining plots greedily to whichever kind currently has the longest completion time
    while (remPlots > 0) {
      let bottleneck = kinds[0];
      let worstTime = -1;
      for (const k of kinds) {
        const t = growBaseHoursByKind[k] / alloc[k];
        if (t > worstTime) {
          worstTime = t;
          bottleneck = k;
        }
      }
      alloc[bottleneck]++;
      remPlots--;
    }

    const sameAsCurrent =
      alloc.crystal === currentGrow.crystal &&
      alloc.fungus === currentGrow.fungus &&
      alloc.mineral === currentGrow.mineral;
    const recMaxDays = Math.max(
      alloc.crystal > 0 ? growBaseHoursByKind.crystal / (alloc.crystal * eqHoursPerPlotPerDay) : 0,
      alloc.fungus > 0 ? growBaseHoursByKind.fungus / (alloc.fungus * eqHoursPerPlotPerDay) : 0,
      alloc.mineral > 0 ? growBaseHoursByKind.mineral / (alloc.mineral * eqHoursPerPlotPerDay) : 0
    );
    // Recommend if current is missing a needed plot OR new allocation saves >= 1.0 day
    if (!sameAsCurrent && (!Number.isFinite(growTotalDays) || growTotalDays - recMaxDays >= 1.0)) {
      recommendedGrow = alloc;
      recommendedGrowLabel = `晶植 ${alloc.crystal} / 菌类 ${alloc.fungus} / 矿物 ${alloc.mineral}`;
    }
  }

  // Manufacturing cabin recommendation
  let recommendedMfg: [MfgKind, MfgKind] | null = null;
  let recommendedMfgLabel: string | null = null;
  const totalExpNeed = netOpExpEquiv + netWeaponExp;
  if (totalExpNeed > 100_000) {
    const wpShare = netWeaponExp / totalExpNeed;
    let ideal: [MfgKind, MfgKind];
    let label: string;
    if (wpShare >= 0.7) {
      ideal = ["wp_exp", "wp_exp"];
      label = "双武器经验";
    } else if (wpShare <= 0.3) {
      ideal = ["op_exp", "op_exp"];
      label = "双干员经验";
    } else {
      ideal = ["op_exp", "wp_exp"];
      label = "干员经验 + 武器经验";
    }
    const curOpCount = currentMfg.filter((k) => k === "op_exp").length;
    const idealOpCount = ideal.filter((k) => k === "op_exp").length;
    if (curOpCount !== idealOpCount) {
      recommendedMfg = ideal;
      recommendedMfgLabel = label;
    }
  }

  const dungeonPlan: DungeonPlanRow[] = [...dungeonPlanMap.entries()]
    .map(([name, info]) => ({
      name,
      runs: Math.ceil(info.runs),
      sanity: Math.ceil(info.sanity),
      detail: info.parts.join(" / "),
      altNote: info.altNote,
      icons: info.icons,
      kind: info.kind,
    }))
    .sort((a, b) => {
      // Group bosses together or sort strictly by sanity cost
      return b.sanity - a.sanity;
    });

  return {
    activeGoalCount,
    grossCombatExp,
    grossCognitiveExp,
    grossWeaponExp,
    grossTcreds,
    netCombatExp,
    netCognitiveExp,
    netWeaponExp,
    netTcreds,
    netOpExpEquiv,
    pureFarmSanity,
    pureFarmDays,
    fixedDungeonSanity,
    withBaseDays,
    baseSavedSanity,
    daysSaved,
    growBaseHoursByKind,
    growDaysByKind,
    growTotalDays,
    growMissingPlotKinds,
    recommendedGrow,
    recommendedGrowLabel,
    recommendedMfg,
    recommendedMfgLabel,
    materials: {
      currencyExp: currencyExpRows,
      dungeon: dungeonRows,
      growCabin: growCabinRows,
      rare: rareRows,
    },
    dungeonPlan,
  };
}

const PLANNER_STORAGE_KEY_V2 = "efkit:planner:v2";
const LEGACY_STORAGE_KEY_V1 = "efkit:planner:v1";

export function createDefaultPlannerState(): PlannerState {
  return {
    version: 2,
    goals: [
      createGoalForOperator(PLANNER_CATALOG.operators[OPERATOR_ID.mimino].name, "base_e4"),
      createGoalForOperator(PLANNER_CATALOG.operators[OPERATOR_ID.kay].name, "core_m3"),
    ],
    inventory: {},
    dailySanity: DEFAULT_DAILY_SANITY,
    includeBaseOutput: true,
  };
}

export function loadPlannerState(): PlannerState {
  try {
    const rawV2 = localStorage.getItem(PLANNER_STORAGE_KEY_V2);
    if (rawV2) {
      const parsed = JSON.parse(rawV2) as Partial<PlannerState>;
      if (Array.isArray(parsed.goals)) {
        return {
          version: 2,
          goals: parsed.goals
            .filter((g) => g && Boolean(getPlannerOperator(g.operatorName)))
            .map(sanitizeGoal),
          inventory:
            parsed.inventory && typeof parsed.inventory === "object"
              ? parsed.inventory
              : {},
          dailySanity: Number(parsed.dailySanity) || DEFAULT_DAILY_SANITY,
          includeBaseOutput: parsed.includeBaseOutput !== false,
        };
      }
    }
    // Migrate legacy v1 state cleanly if present
    const rawV1 = localStorage.getItem(LEGACY_STORAGE_KEY_V1);
    if (rawV1) {
      const old = JSON.parse(rawV1) as {
        goals?: Array<{
          id?: string;
          operatorName?: string;
          curLevel?: number;
          targetLevel?: number;
          includeWeapon?: boolean;
          curWeaponLevel?: number;
          targetWeaponLevel?: number;
        }>;
        inventory?: {
          combatExpWan?: number;
          cognitiveExpWan?: number;
          weaponExpWan?: number;
          tcredsWan?: number;
        };
        dailySanity?: number;
      };
      if (Array.isArray(old.goals) && old.goals.length > 0) {
        const migratedGoals = old.goals
          .filter((g) => g?.operatorName && Boolean(getPlannerOperator(g.operatorName)))
          .map((g) => {
            const base = createGoalForOperator(g.operatorName!, "combat_80");
            return sanitizeGoal({
              ...base,
              id: g.id ?? base.id,
              curLevel: g.curLevel ?? 1,
              curElite: minBreakForLevel(g.curLevel ?? 1),
              targetLevel: g.targetLevel ?? 80,
              targetElite: Math.max(3, minBreakForLevel(g.targetLevel ?? 80)),
              includeWeapon: g.includeWeapon !== false,
              curWeaponLevel: g.curWeaponLevel ?? 1,
              curWeaponBreak: minBreakForLevel(g.curWeaponLevel ?? 1),
              targetWeaponLevel: g.targetWeaponLevel ?? 80,
              targetWeaponBreak: minBreakForLevel(g.targetWeaponLevel ?? 80),
            });
          });
        const inv: Record<string, number> = {};
        if (old.inventory?.combatExpWan)
          inv.item_expcard_stage1_high = Number(old.inventory.combatExpWan) || 0;
        if (old.inventory?.cognitiveExpWan)
          inv.item_expcard_stage2_high = Number(old.inventory.cognitiveExpWan) || 0;
        if (old.inventory?.weaponExpWan)
          inv.item_weapon_expcard_high = Number(old.inventory.weaponExpWan) || 0;
        if (old.inventory?.tcredsWan) inv.item_gold = Number(old.inventory.tcredsWan) || 0;
        if (migratedGoals.length > 0) {
          return {
            version: 2,
            goals: migratedGoals,
            inventory: inv,
            dailySanity: Number(old.dailySanity) || DEFAULT_DAILY_SANITY,
          };
        }
      }
    }
    return createDefaultPlannerState();
  } catch {
    return createDefaultPlannerState();
  }
}

export function savePlannerState(state: PlannerState): void {
  try {
    localStorage.setItem(PLANNER_STORAGE_KEY_V2, JSON.stringify(state));
  } catch {
    // ignore storage quota errors
  }
}
