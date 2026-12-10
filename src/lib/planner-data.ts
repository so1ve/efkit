import type { MfgKind } from "./types";

export const LEVEL_MILESTONES = [1, 20, 40, 60, 80, 90] as const;

export const EXP_PER_SANITY = 170_000 / 80; // 2125 EXP / sanity (matches physics.rs)
export const TCREDS_PER_SANITY = 34_000 / 80; // 425 T-Creds / sanity (Stage V 80 sanity = 34,000)
export const DEFAULT_DAILY_SANITY = 200; // 1 sanity / 7.2 min = 200 / day

interface LevelMilestoneRow {
  level: number;
  /** Cumulative Combat Record EXP (Lv 1–60) */
  combatExp: number;
  /** Cumulative Cognitive Carrier EXP (Lv 61–90) */
  cognitiveExp: number;
  /** Cumulative T-Creds including leveling + promotion gates */
  tcreds: number;
}

/**
 * Arknights: Endfield operator leveling & promotion milestone curve (Lv 1 -> 90).
 * Lv 1-60 uses 作战记录 (Combat Records), Lv 61-90 uses 认知载体 (Cognitive Carriers).
 */
const OPERATOR_MILESTONES: readonly LevelMilestoneRow[] = [
  { level: 1, combatExp: 0, cognitiveExp: 0, tcreds: 0 },
  { level: 20, combatExp: 22_860, cognitiveExp: 0, tcreds: 820 },
  { level: 40, combatExp: 271_400, cognitiveExp: 0, tcreds: 14_960 },
  { level: 60, combatExp: 747_110, cognitiveExp: 0, tcreds: 45_360 },
  { level: 80, combatExp: 747_110, cognitiveExp: 566_500, tcreds: 196_250 },
  { level: 90, combatExp: 747_110, cognitiveExp: 1_865_000, tcreds: 546_250 },
];

interface WeaponMilestoneRow {
  level: number;
  weaponExp: number;
  tcreds: number;
}

/**
 * Arknights: Endfield weapon leveling & tuning milestone curve (Lv 1 -> 90).
 */
const WEAPON_MILESTONES: readonly WeaponMilestoneRow[] = [
  { level: 1, weaponExp: 0, tcreds: 0 },
  { level: 20, weaponExp: 8_890, tcreds: 640 },
  { level: 40, weaponExp: 105_540, tcreds: 10_400 },
  { level: 60, weaponExp: 290_540, tcreds: 29_010 },
  { level: 80, weaponExp: 1_203_710, tcreds: 123_850 },
  { level: 90, weaponExp: 2_524_080, tcreds: 341_390 },
];

function clampLevel(lv: number): number {
  return Math.max(1, Math.min(90, Math.round(lv)));
}

function interpolateOperatorAt(level: number): LevelMilestoneRow {
  const lv = clampLevel(level);
  for (let i = 1; i < OPERATOR_MILESTONES.length; i++) {
    const prev = OPERATOR_MILESTONES[i - 1];
    const next = OPERATOR_MILESTONES[i];
    if (lv <= next.level) {
      const ratio = (lv - prev.level) / (next.level - prev.level);
      // Slight convex curve within a 20-level bracket matches RPG XP growth cleanly
      const eased = Math.pow(ratio, 1.15);
      return {
        level: lv,
        combatExp: Math.round(prev.combatExp + (next.combatExp - prev.combatExp) * eased),
        cognitiveExp: Math.round(
          prev.cognitiveExp + (next.cognitiveExp - prev.cognitiveExp) * eased
        ),
        tcreds: Math.round(prev.tcreds + (next.tcreds - prev.tcreds) * eased),
      };
    }
  }
  return OPERATOR_MILESTONES[OPERATOR_MILESTONES.length - 1];
}

function interpolateWeaponAt(level: number): WeaponMilestoneRow {
  const lv = clampLevel(level);
  for (let i = 1; i < WEAPON_MILESTONES.length; i++) {
    const prev = WEAPON_MILESTONES[i - 1];
    const next = WEAPON_MILESTONES[i];
    if (lv <= next.level) {
      const ratio = (lv - prev.level) / (next.level - prev.level);
      const eased = Math.pow(ratio, 1.15);
      return {
        level: lv,
        weaponExp: Math.round(prev.weaponExp + (next.weaponExp - prev.weaponExp) * eased),
        tcreds: Math.round(prev.tcreds + (next.tcreds - prev.tcreds) * eased),
      };
    }
  }
  return WEAPON_MILESTONES[WEAPON_MILESTONES.length - 1];
}

export interface UpgradeGoal {
  id: string;
  operatorName: string;
  curLevel: number;
  targetLevel: number;
  includeWeapon: boolean;
  curWeaponLevel: number;
  targetWeaponLevel: number;
}

export interface PlannerInventory {
  /** In units of 10,000 EXP (高级作战记录数量) */
  combatExpWan: number;
  /** In units of 10,000 EXP (高级认知载体数量) */
  cognitiveExpWan: number;
  /** In units of 10,000 EXP (高级武器检查套组数量) */
  weaponExpWan: number;
  /** In units of 10,000 T-Creds (折金票 万) */
  tcredsWan: number;
}

export interface PlannerState {
  goals: UpgradeGoal[];
  inventory: PlannerInventory;
  dailySanity: number;
}

export interface GoalCostBreakdown {
  combatExp: number;
  cognitiveExp: number;
  weaponExp: number;
  tcreds: number;
  totalOpExp: number;
  sanityEquiv: number;
}

export function computeGoalCost(goal: UpgradeGoal): GoalCostBreakdown {
  const opFrom = interpolateOperatorAt(goal.curLevel);
  const opTo = interpolateOperatorAt(Math.max(goal.curLevel, goal.targetLevel));
  const combatExp = Math.max(0, opTo.combatExp - opFrom.combatExp);
  const cognitiveExp = Math.max(0, opTo.cognitiveExp - opFrom.cognitiveExp);
  let tcreds = Math.max(0, opTo.tcreds - opFrom.tcreds);

  let weaponExp = 0;
  if (goal.includeWeapon && goal.targetWeaponLevel > goal.curWeaponLevel) {
    const wpFrom = interpolateWeaponAt(goal.curWeaponLevel);
    const wpTo = interpolateWeaponAt(goal.targetWeaponLevel);
    weaponExp = Math.max(0, wpTo.weaponExp - wpFrom.weaponExp);
    tcreds += Math.max(0, wpTo.tcreds - wpFrom.tcreds);
  }

  const totalOpExp = combatExp + cognitiveExp;
  const sanityEquiv =
    (totalOpExp + weaponExp) / EXP_PER_SANITY + tcreds / TCREDS_PER_SANITY;

  return { combatExp, cognitiveExp, weaponExp, tcreds, totalOpExp, sanityEquiv };
}

export interface PlannerSummary {
  grossCombatExp: number;
  grossCognitiveExp: number;
  grossWeaponExp: number;
  grossTcreds: number;
  netCombatExp: number;
  netCognitiveExp: number;
  netWeaponExp: number;
  netTcreds: number;
  netTotalOpExp: number;
  pureFarmSanity: number;
  pureFarmDays: number;
  /** Estimated days combining daily sanity + current Dijiang manufacturing output */
  withBaseDays: number;
  /** Total equivalent sanity saved by Dijiang manufacturing over `withBaseDays` */
  baseSavedSanity: number;
  /** Days saved compared to pure dungeon farming */
  daysSaved: number;
  /** Suggested manufacturing split based on net operator vs weapon EXP shortfall */
  recommendedMfg: [MfgKind, MfgKind] | null;
  recommendedLabel: string | null;
}

export function computePlannerSummary(
  state: PlannerState,
  baseOpExpDaily: number,
  baseWpExpDaily: number,
  currentMfg: [MfgKind, MfgKind]
): PlannerSummary {
  let grossCombatExp = 0;
  let grossCognitiveExp = 0;
  let grossWeaponExp = 0;
  let grossTcreds = 0;

  for (const g of state.goals) {
    const c = computeGoalCost(g);
    grossCombatExp += c.combatExp;
    grossCognitiveExp += c.cognitiveExp;
    grossWeaponExp += c.weaponExp;
    grossTcreds += c.tcreds;
  }

  const netCombatExp = Math.max(0, grossCombatExp - state.inventory.combatExpWan * 10_000);
  const netCognitiveExp = Math.max(
    0,
    grossCognitiveExp - state.inventory.cognitiveExpWan * 10_000
  );
  const netWeaponExp = Math.max(0, grossWeaponExp - state.inventory.weaponExpWan * 10_000);
  const netTcreds = Math.max(0, grossTcreds - state.inventory.tcredsWan * 10_000);
  const netTotalOpExp = netCombatExp + netCognitiveExp;

  const dailySanity = Math.max(40, state.dailySanity || DEFAULT_DAILY_SANITY);
  const pureFarmSanity =
    (netTotalOpExp + netWeaponExp) / EXP_PER_SANITY + netTcreds / TCREDS_PER_SANITY;
  const pureFarmDays = pureFarmSanity / dailySanity;

  // Solve days `d` where:
  //   remOp(d) / EXP_PER_SANITY + remWp(d) / EXP_PER_SANITY + netTcreds / TCREDS_PER_SANITY <= d * dailySanity
  // Exact binary search on d in [0, pureFarmDays], accounting for Dijiang manufacturing capping at each shortfall.
  let lo = 0;
  let hi = pureFarmDays;
  for (let iter = 0; iter < 40; iter++) {
    const mid = (lo + hi) * 0.5;
    const remOp = Math.max(0, netTotalOpExp - baseOpExpDaily * mid);
    const remWp = Math.max(0, netWeaponExp - baseWpExpDaily * mid);
    const neededSanity =
      (remOp + remWp) / EXP_PER_SANITY + netTcreds / TCREDS_PER_SANITY;
    if (neededSanity <= mid * dailySanity) {
      hi = mid;
    } else {
      lo = mid;
    }
  }
  const withBaseDays = hi;
  const baseCoveredOp = Math.min(netTotalOpExp, baseOpExpDaily * withBaseDays);
  const baseCoveredWp = Math.min(netWeaponExp, baseWpExpDaily * withBaseDays);
  const baseSavedSanity = (baseCoveredOp + baseCoveredWp) / EXP_PER_SANITY;
  const daysSaved = Math.max(0, pureFarmDays - withBaseDays);

  // Recommend manufacturing cabin split when shortfall strongly favors one type
  let recommendedMfg: [MfgKind, MfgKind] | null = null;
  let recommendedLabel: string | null = null;
  const totalExpNeed = netTotalOpExp + netWeaponExp;
  if (totalExpNeed > 100_000) {
    const wpShare = netWeaponExp / totalExpNeed;
    let ideal: [MfgKind, MfgKind];
    if (wpShare >= 0.72) {
      ideal = ["wp_exp", "wp_exp"];
      recommendedLabel = "双武器经验";
    } else if (wpShare <= 0.28) {
      ideal = ["op_exp", "op_exp"];
      recommendedLabel = "双干员经验";
    } else {
      ideal = ["op_exp", "wp_exp"];
      recommendedLabel = "干员经验 + 武器经验";
    }

    const curOpCount = currentMfg.filter((k) => k === "op_exp").length;
    const idealOpCount = ideal.filter((k) => k === "op_exp").length;
    if (curOpCount !== idealOpCount) {
      recommendedMfg = ideal;
    } else {
      recommendedLabel = null;
    }
  }

  return {
    grossCombatExp,
    grossCognitiveExp,
    grossWeaponExp,
    grossTcreds,
    netCombatExp,
    netCognitiveExp,
    netWeaponExp,
    netTcreds,
    netTotalOpExp,
    pureFarmSanity,
    pureFarmDays,
    withBaseDays,
    baseSavedSanity,
    daysSaved,
    recommendedMfg,
    recommendedLabel,
  };
}

const PLANNER_STORAGE_KEY = "efkit:planner:v1";

export function createDefaultPlannerState(): PlannerState {
  return {
    goals: [
      {
        id: "goal-default-1",
        operatorName: "小刻",
        curLevel: 1,
        targetLevel: 80,
        includeWeapon: true,
        curWeaponLevel: 1,
        targetWeaponLevel: 80,
      },
      {
        id: "goal-default-2",
        operatorName: "莱万汀",
        curLevel: 60,
        targetLevel: 90,
        includeWeapon: true,
        curWeaponLevel: 60,
        targetWeaponLevel: 90,
      },
    ],
    inventory: {
      combatExpWan: 0,
      cognitiveExpWan: 0,
      weaponExpWan: 0,
      tcredsWan: 0,
    },
    dailySanity: DEFAULT_DAILY_SANITY,
  };
}

export function loadPlannerState(): PlannerState {
  try {
    const raw = localStorage.getItem(PLANNER_STORAGE_KEY);
    if (!raw) return createDefaultPlannerState();
    const parsed = JSON.parse(raw) as Partial<PlannerState>;
    if (!Array.isArray(parsed.goals)) return createDefaultPlannerState();
    return {
      goals: parsed.goals,
      inventory: {
        combatExpWan: Number(parsed.inventory?.combatExpWan) || 0,
        cognitiveExpWan: Number(parsed.inventory?.cognitiveExpWan) || 0,
        weaponExpWan: Number(parsed.inventory?.weaponExpWan) || 0,
        tcredsWan: Number(parsed.inventory?.tcredsWan) || 0,
      },
      dailySanity: Number(parsed.dailySanity) || DEFAULT_DAILY_SANITY,
    };
  } catch {
    return createDefaultPlannerState();
  }
}

export function savePlannerState(state: PlannerState): void {
  try {
    localStorage.setItem(PLANNER_STORAGE_KEY, JSON.stringify(state));
  } catch {
    // ignore
  }
}
