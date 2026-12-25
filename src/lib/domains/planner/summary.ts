import type {
  GrowAllocation,
  GrowDailyEqHoursByKind,
  MfgKind,
} from "#lib/domains/dijiang/types";
import type { OperatorId } from "#lib/domains/operators/operators.gen";
import type { OperatorProfileEntry } from "#lib/domains/roster/profile";
import { getPlannerCatalog, type CatalogItem } from "./catalog";
import { DEFAULT_DAILY_SANITY } from "./constants";
import {
  computeGoalCost,
  computeItemEquivalentSanity,
  expToBooks,
} from "./cost";
import type { PlannerState, UpgradeGoal } from "./goal";

const COMBAT_EXP_PER_80 = 170_000;
const COGNITIVE_RAW_EXP_PER_80 = 68_000;
const WEAPON_EXP_PER_80 = 170_000;
const TCREDS_PER_80 = 34_000;
const EXP_EQUIV_PER_SANITY = COMBAT_EXP_PER_80 / 80;
const COGNITIVE_EQUIV_FACTOR = COMBAT_EXP_PER_80 / COGNITIVE_RAW_EXP_PER_80;
const TCREDS_PER_SANITY = TCREDS_PER_80 / 80;
const PROGRESS_PER_HOUR = 360_000;

export type GrowKind = "crystal" | "fungus" | "mineral";

export type GrowKindStatus =
  | "none"
  | "ready"
  | "insufficient_level"
  | "unassigned_plots"
  | "zero_output"
  | "unsolved";

export interface GrowInsufficientLevelInfo {
  kind: GrowKind;
  label: "晶植" | "菌类" | "矿物";
  requiredLevel: number;
}

export interface MaterialRequirementRow {
  item: CatalogItem;
  gross: number;
  owned: number;
  net: number;
  /** Display unit ("本" | "万" | "个") */
  unit: string;
  /** Integer dungeon runs required if farmable */
  runs: number | null;
  /** Actual integer-run stamina required if farmable */
  sanity: number | null;
  /** Proportional equivalent sanity if farmable */
  equivSanity: number | null;
  /** Growth cabin days if growable (null if not growable or Dijiang unsolved, Infinity if blocked) */
  growDays: number | null;
  growBaseHours: number | null;
  growStatus?: GrowKindStatus;
  requiredGrowLevel?: number;
}

export interface DungeonPlanRow {
  name: string;
  /** Exact integer runs */
  runs: number;
  /** Exact integer-run stamina (`runs * staminaPerRun`) */
  sanity: number;
  /** Exact proportional equivalent sanity */
  equivSanity: number;
  detail: string;
  altNote?: string;
  icons?: string[];
  kind: "boss" | "protocol";
}

export interface PlannerBaseOutput {
  baseOpExpDaily: number;
  baseWpExpDaily: number;
  currentMfg: [MfgKind, MfgKind];
  currentGrow: GrowAllocation;
  growLevel: number;
  maxGrowPlots: number;
  /**
   * Verified per-category daily equivalent hours from Dijiang solver,
   * or `null` when Dijiang output is unsolved / stale / unverified.
   */
  growDailyEqHoursByKind: GrowDailyEqHoursByKind | null;
}

export interface AggregatedMaterialDemands {
  activeGoalCount: number;
  grossCombatExp: number;
  grossCognitiveExp: number;
  grossWeaponExp: number;
  grossCombatBooks: number;
  grossCognitiveBooks: number;
  grossWeaponBooks: number;
  grossTcreds: number;
  grossItems: Record<string, number>;
}

export interface DeductedMaterialState {
  netCombatExp: number;
  netCognitiveExp: number;
  netWeaponExp: number;
  netCombatBooks: number;
  netCognitiveBooks: number;
  netWeaponBooks: number;
  netTcreds: number;
  netOpExpEquiv: number;
  dungeonMatSanity: number;
  bossMatSanity: number;
  dungeonMatEquivSanity: number;
  bossMatEquivSanity: number;
  growBaseHoursByKind: { crystal: number; fungus: number; mineral: number };
  growRequiredLevelByKind: { crystal: number; fungus: number; mineral: number };
  materials: {
    currencyExp: MaterialRequirementRow[];
    dungeon: MaterialRequirementRow[];
    growCabin: MaterialRequirementRow[];
    rare: MaterialRequirementRow[];
  };
}

export interface FarmingRoutesResult {
  fixedDungeonSanity: number;
  fixedDungeonEquivSanity: number;
  /** Integer-run route stamina without base EXP output */
  pureFarmSanity: number;
  /** Proportional equivalent sanity without base EXP output */
  pureFarmEquivSanity: number;
  /** Days to complete integer-run farming routes without base EXP output */
  pureFarmDays: number;
  /** Integer-run stamina remaining after base EXP output */
  withBaseSanity: number;
  /** Days to complete integer-run farming routes with base EXP output */
  withBaseDays: number;
  baseSavedSanity: number;
  daysSaved: number;
  dungeonPlan: DungeonPlanRow[];
}

export interface BaseAllocationRecommendation {
  growDaysByKind: { crystal: number | null; fungus: number | null; mineral: number | null };
  growStatusByKind: { crystal: GrowKindStatus; fungus: GrowKindStatus; mineral: GrowKindStatus };
  growRequiredLevelByKind: { crystal: number; fungus: number; mineral: number };
  growTotalDays: number | null;
  growMissingPlotKinds: ("晶植" | "菌类" | "矿物")[];
  growInsufficientLevelKinds: GrowInsufficientLevelInfo[];
  growZeroOutputKinds: ("晶植" | "菌类" | "矿物")[];
  growHasUnsolved: boolean;
  recommendedGrow: GrowAllocation | null;
  recommendedGrowLabel: string | null;
  recommendedMfg: [MfgKind, MfgKind] | null;
  recommendedMfgLabel: string | null;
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
  netOpExpEquiv: number;
  /** Integer-run farming route total stamina (no base) */
  pureFarmSanity: number;
  /** Proportional equivalent sanity (no base) */
  pureFarmEquivSanity: number;
  /** Days for integer-run farming routes (no base) */
  pureFarmDays: number;
  fixedDungeonSanity: number;
  fixedDungeonEquivSanity: number;
  withBaseSanity: number;
  withBaseDays: number;
  baseSavedSanity: number;
  daysSaved: number;
  growBaseHoursByKind: { crystal: number; fungus: number; mineral: number };
  growDaysByKind: { crystal: number | null; fungus: number | null; mineral: number | null };
  growStatusByKind: { crystal: GrowKindStatus; fungus: GrowKindStatus; mineral: GrowKindStatus };
  growRequiredLevelByKind: { crystal: number; fungus: number; mineral: number };
  growTotalDays: number | null;
  growMissingPlotKinds: ("晶植" | "菌类" | "矿物")[];
  growInsufficientLevelKinds: GrowInsufficientLevelInfo[];
  growZeroOutputKinds: ("晶植" | "菌类" | "矿物")[];
  growHasUnsolved: boolean;
  recommendedGrow: GrowAllocation | null;
  recommendedGrowLabel: string | null;
  recommendedMfg: [MfgKind, MfgKind] | null;
  recommendedMfgLabel: string | null;
  materials: {
    currencyExp: MaterialRequirementRow[];
    dungeon: MaterialRequirementRow[];
    growCabin: MaterialRequirementRow[];
    rare: MaterialRequirementRow[];
  };
  dungeonPlan: DungeonPlanRow[];
}

const GROW_KIND_LABELS: Record<GrowKind, "晶植" | "菌类" | "矿物"> = {
  crystal: "晶植",
  fungus: "菌类",
  mineral: "矿物",
};

function evaluateGrowKind(
  baseHours: number,
  requiredLevel: number,
  kind: GrowKind,
  baseOutput: PlannerBaseOutput,
): { status: GrowKindStatus; days: number | null } {
  if (baseHours <= 0) {
    return { status: "none", days: 0 };
  }
  if (baseOutput.growLevel < requiredLevel) {
    return { status: "insufficient_level", days: Number.POSITIVE_INFINITY };
  }
  if (baseOutput.currentGrow[kind] <= 0) {
    return { status: "unassigned_plots", days: Number.POSITIVE_INFINITY };
  }
  if (baseOutput.growDailyEqHoursByKind === null) {
    return { status: "unsolved", days: null };
  }
  const eqHours = baseOutput.growDailyEqHoursByKind[kind];
  if (!Number.isFinite(eqHours) || eqHours <= 0) {
    return { status: "zero_output", days: Number.POSITIVE_INFINITY };
  }
  return { status: "ready", days: baseHours / eqHours };
}

/**
 * Exact minimum integer runs across two EXP pools (`a`, `b`, already scaled to a common
 * `unit` per run) after applying flexible base daily EXP coverage `covered`.
 */
function minSplitExpRuns(
  a: number,
  b: number,
  covered: number,
  unit: number,
): number {
  if (a <= 0 && b <= 0) return 0;
  if (a <= 0) return Math.ceil(Math.max(0, b - covered) / unit);
  if (b <= 0) return Math.ceil(Math.max(0, a - covered) / unit);
  const rem = Math.max(0, a + b - covered);
  if (rem <= 0) return 0;
  const remA = a % unit;
  const remB = b % unit;
  if (remA > 0 && remB > 0 && covered < Math.min(remA, remB)) {
    return Math.ceil(a / unit) + Math.ceil(b / unit);
  }
  return Math.ceil(rem / unit);
}

export function aggregateMaterialDemands(
  goals: readonly UpgradeGoal[],
  roster?: Partial<Record<OperatorId, OperatorProfileEntry>>,
): AggregatedMaterialDemands {
  let activeGoalCount = 0;
  let grossCombatExp = 0;
  let grossCognitiveExp = 0;
  let grossWeaponExp = 0;
  let grossCombatBooks = 0;
  let grossCognitiveBooks = 0;
  let grossWeaponBooks = 0;
  let grossTcreds = 0;
  const grossItems: Record<string, number> = {};

  for (const g of goals) {
    if (g.enabled === false) continue;
    activeGoalCount++;
    const c = computeGoalCost(g, roster?.[g.operatorId]);
    grossCombatExp += c.combatExp;
    grossCognitiveExp += c.cognitiveExp;
    grossWeaponExp += c.weaponExp;
    grossCombatBooks += expToBooks(c.combatExp);
    grossCognitiveBooks += expToBooks(c.cognitiveExp);
    grossWeaponBooks += expToBooks(c.weaponExp);
    grossTcreds += c.tcreds;
    for (const [iid, cnt] of Object.entries(c.items)) {
      grossItems[iid] = (grossItems[iid] ?? 0) + cnt;
    }
  }

  return {
    activeGoalCount,
    grossCombatExp,
    grossCognitiveExp,
    grossWeaponExp,
    grossCombatBooks,
    grossCognitiveBooks,
    grossWeaponBooks,
    grossTcreds,
    grossItems,
  };
}

function sortMatRows(rows: MaterialRequirementRow[]): void {
  rows.sort((a, b) => {
    const aDone = a.net === 0 ? 1 : 0;
    const bDone = b.net === 0 ? 1 : 0;
    if (aDone !== bDone) return aDone - bDone;
    return b.item.rarity - a.item.rarity || a.item.id.localeCompare(b.item.id);
  });
}

export function deductInventory(
  demands: AggregatedMaterialDemands,
  inventory: Readonly<Record<string, number>>,
  baseOutput: PlannerBaseOutput,
): DeductedMaterialState {
  const catalog = getPlannerCatalog();

  const ownedCombatBooks = Math.max(0, Number(inventory.item_expcard_stage1_high) || 0);
  const ownedCognitiveBooks = Math.max(
    0,
    Number(inventory.item_expcard_stage2_high) || 0,
  );
  const ownedWeaponBooks = Math.max(0, Number(inventory.item_weapon_expcard_high) || 0);
  const ownedTcredsWan = Math.max(0, Number(inventory.item_gold) || 0);

  // Per-goal book rounding matches `graduateGoal` and `selectOperatorsByItem` identically.
  const netCombatBooks = Math.max(0, demands.grossCombatBooks - ownedCombatBooks);
  const netCognitiveBooks = Math.max(0, demands.grossCognitiveBooks - ownedCognitiveBooks);
  const netWeaponBooks = Math.max(0, demands.grossWeaponBooks - ownedWeaponBooks);

  const netCombatExp = netCombatBooks * 10_000;
  const netCognitiveExp = netCognitiveBooks * 10_000;
  const netWeaponExp = netWeaponBooks * 10_000;
  const netTcreds = Math.max(0, demands.grossTcreds - ownedTcredsWan * 10_000);
  const netOpExpEquiv = netCombatExp + netCognitiveExp * COGNITIVE_EQUIV_FACTOR;

  const growBaseHoursByKind = { crystal: 0, fungus: 0, mineral: 0 };
  const growRequiredLevelByKind = { crystal: 0, fungus: 0, mineral: 0 };

  const currencyExpRows: MaterialRequirementRow[] = [];
  const pushExpOrGold = (
    itemId: string,
    grossUnits: number,
    ownedUnits: number,
    unit: string,
    unitsPerRun: number,
    staminaPerRun: number,
    exactNetUnits?: number,
  ) => {
    if (grossUnits <= 0.001) return;
    const item = catalog.items[itemId];
    if (!item) return;
    const rawNet =
      exactNetUnits !== undefined ? exactNetUnits : Math.max(0, grossUnits - ownedUnits);
    const exactRuns = rawNet > 0 ? rawNet / unitsPerRun : 0;
    const intRuns = rawNet > 0 ? Math.ceil(exactRuns) : 0;
    currencyExpRows.push({
      item,
      gross: Math.ceil(grossUnits * 10) / 10,
      owned: ownedUnits,
      net: Math.ceil(rawNet * 10) / 10,
      unit,
      runs: intRuns,
      sanity: intRuns * staminaPerRun,
      equivSanity: exactRuns * staminaPerRun,
      growDays: null,
      growBaseHours: null,
    });
  };

  pushExpOrGold(
    "item_expcard_stage1_high",
    demands.grossCombatBooks,
    ownedCombatBooks,
    "本",
    17,
    80,
    netCombatBooks,
  );
  pushExpOrGold(
    "item_expcard_stage2_high",
    demands.grossCognitiveBooks,
    ownedCognitiveBooks,
    "本",
    6.8,
    80,
    netCognitiveBooks,
  );
  pushExpOrGold(
    "item_weapon_expcard_high",
    demands.grossWeaponBooks,
    ownedWeaponBooks,
    "本",
    17,
    80,
    netWeaponBooks,
  );
  pushExpOrGold(
    "item_gold",
    Math.round((demands.grossTcreds / 10_000) * 10) / 10,
    ownedTcredsWan,
    "万",
    3.4,
    80,
    netTcreds / 10_000,
  );

  const dungeonRows: MaterialRequirementRow[] = [];
  const growCabinRows: MaterialRequirementRow[] = [];
  const rareRows: MaterialRequirementRow[] = [];

  let dungeonMatSanity = 0;
  let bossMatSanity = 0;
  let dungeonMatEquivSanity = 0;
  let bossMatEquivSanity = 0;

  const sortedGrossIds = Object.keys(demands.grossItems).sort((a, b) => {
    const ra = catalog.items[a]?.rarity ?? 0;
    const rb = catalog.items[b]?.rarity ?? 0;
    return rb - ra || a.localeCompare(b);
  });

  for (const iid of sortedGrossIds) {
    const gross = demands.grossItems[iid];
    if (gross <= 0) continue;
    const item = catalog.items[iid];
    if (!item) continue;
    const owned = Math.max(0, Math.round(Number(inventory[iid]) || 0));
    const net = Math.max(0, gross - owned);

    if (item.category === "dungeon" && item.dungeon) {
      const runs = net > 0 ? Math.ceil(net / item.dungeon.yield) : 0;
      const routeSanity = runs * item.dungeon.stamina;
      const equivSanity = computeItemEquivalentSanity(item, net);
      dungeonMatSanity += routeSanity;
      dungeonMatEquivSanity += equivSanity;
      dungeonRows.push({
        item,
        gross,
        owned,
        net,
        unit: "个",
        runs,
        sanity: routeSanity,
        equivSanity,
        growDays: null,
        growBaseHours: null,
      });
    } else if (item.category === "grow_cabin" && item.grow) {
      const batches = net > 0 ? Math.ceil(net / item.grow.outputCount) : 0;
      const baseHours = batches * (item.grow.totalProgress / PROGRESS_PER_HOUR);
      if (net > 0) {
        growBaseHoursByKind[item.grow.kind] += baseHours;
        growRequiredLevelByKind[item.grow.kind] = Math.max(
          growRequiredLevelByKind[item.grow.kind],
          item.grow.cabinLevel,
        );
      }
      const { status, days } = evaluateGrowKind(
        baseHours,
        item.grow.cabinLevel,
        item.grow.kind,
        baseOutput,
      );
      growCabinRows.push({
        item,
        gross,
        owned,
        net,
        unit: "个",
        runs: null,
        sanity: null,
        equivSanity: null,
        growDays: days,
        growBaseHours: baseHours,
        growStatus: status,
        requiredGrowLevel: item.grow.cabinLevel,
      });
    } else {
      const bossMeta = item.boss;
      const runs = bossMeta ? (net > 0 ? Math.ceil(net / bossMeta.yield) : 0) : null;
      const routeSanity =
        bossMeta && runs !== null ? runs * bossMeta.stamina : null;
      const equivSanity = bossMeta ? computeItemEquivalentSanity(item, net) : null;
      if (bossMeta && routeSanity !== null && equivSanity !== null && net > 0) {
        bossMatSanity += routeSanity;
        bossMatEquivSanity += equivSanity;
      }
      rareRows.push({
        item,
        gross,
        owned,
        net,
        unit: "个",
        runs,
        sanity: routeSanity,
        equivSanity,
        growDays: null,
        growBaseHours: null,
      });
    }
  }

  sortMatRows(dungeonRows);
  sortMatRows(growCabinRows);
  sortMatRows(rareRows);

  return {
    netCombatExp,
    netCognitiveExp,
    netWeaponExp,
    netCombatBooks,
    netCognitiveBooks,
    netWeaponBooks,
    netTcreds,
    netOpExpEquiv,
    dungeonMatSanity,
    bossMatSanity,
    dungeonMatEquivSanity,
    bossMatEquivSanity,
    growBaseHoursByKind,
    growRequiredLevelByKind,
    materials: {
      currencyExp: currencyExpRows,
      dungeon: dungeonRows,
      growCabin: growCabinRows,
      rare: rareRows,
    },
  };
}

export function computeFarmingRoutes(
  deducted: DeductedMaterialState,
  rawDailySanity: number,
  baseOutput: PlannerBaseOutput,
): FarmingRoutesResult {
  const dungeonPlanMap = new Map<
    string,
    {
      runs: number;
      sanity: number;
      equivSanity: number;
      parts: string[];
      altNote?: string;
      icons: string[];
      kind: "boss" | "protocol";
    }
  >();

  const addDungeonPlan = (
    name: string,
    intRuns: number,
    routeSanity: number,
    equivSanity: number,
    partText: string,
    opts?: { altNote?: string; icon?: string; kind?: "boss" | "protocol" },
  ) => {
    if (intRuns <= 0) return;
    const prev = dungeonPlanMap.get(name) ?? {
      runs: 0,
      sanity: 0,
      equivSanity: 0,
      parts: [],
      altNote: opts?.altNote,
      icons: [],
      kind: opts?.kind ?? "protocol",
    };
    prev.runs += intRuns;
    prev.sanity += routeSanity;
    prev.equivSanity += equivSanity;
    prev.parts.push(partText);
    if (opts?.altNote) prev.altNote = opts.altNote;
    if (opts?.icon && !prev.icons.includes(opts.icon)) {
      prev.icons.push(opts.icon);
    }
    dungeonPlanMap.set(name, prev);
  };

  let cogRuns = 0;
  if (deducted.netCognitiveExp > 0) {
    const exactR = deducted.netCognitiveExp / COGNITIVE_RAW_EXP_PER_80;
    cogRuns = Math.ceil(exactR);
    addDungeonPlan(
      "协议空间 干员经验（噩梦昭显之地）",
      cogRuns,
      cogRuns * 80,
      exactR * 80,
      `认知载体 缺 ${(deducted.netCognitiveExp / 10_000).toFixed(1)}万 (${cogRuns}把)`,
      { icon: "/images/items/item_expcard_stage2_high.png", kind: "protocol" },
    );
  }

  let comRuns = 0;
  if (deducted.netCombatExp > 0) {
    const exactR = deducted.netCombatExp / COMBAT_EXP_PER_80;
    comRuns = Math.ceil(exactR);
    addDungeonPlan(
      "协议空间 干员经验（噩梦昭显之地）",
      comRuns,
      comRuns * 80,
      exactR * 80,
      `作战记录 缺 ${(deducted.netCombatExp / 10_000).toFixed(1)}万 (${comRuns}把)`,
      { icon: "/images/items/item_expcard_stage1_high.png", kind: "protocol" },
    );
  }

  let wpRuns = 0;
  if (deducted.netWeaponExp > 0) {
    const exactR = deducted.netWeaponExp / WEAPON_EXP_PER_80;
    wpRuns = Math.ceil(exactR);
    addDungeonPlan(
      "协议空间 武器经验（铳匠们的埋骨冢）",
      wpRuns,
      wpRuns * 80,
      exactR * 80,
      `武器经验 缺 ${(deducted.netWeaponExp / 10_000).toFixed(1)}万`,
      { icon: "/images/items/item_weapon_expcard_high.png", kind: "protocol" },
    );
  }

  let tcredsRuns = 0;
  if (deducted.netTcreds > 0) {
    const exactR = deducted.netTcreds / TCREDS_PER_80;
    tcredsRuns = Math.ceil(exactR);
    addDungeonPlan(
      "协议空间 钱币收集（金币之祝）",
      tcredsRuns,
      tcredsRuns * 80,
      exactR * 80,
      `折金票 缺 ${(deducted.netTcreds / 10_000).toFixed(1)}万`,
      { icon: "/images/items/item_gold.png", kind: "protocol" },
    );
  }

  for (const row of deducted.materials.dungeon) {
    if (
      row.net <= 0 ||
      !row.item.dungeon ||
      !row.runs ||
      row.sanity === null ||
      row.equivSanity === null
    ) {
      continue;
    }
    addDungeonPlan(
      row.item.dungeon.dungeon,
      row.runs,
      row.sanity,
      row.equivSanity,
      `${row.item.name} ×${row.net} (${row.runs}把)`,
      { icon: row.item.icon, kind: "protocol" },
    );
  }

  for (const row of deducted.materials.rare) {
    const bossMeta = row.item.boss;
    if (
      row.net <= 0 ||
      !bossMeta ||
      !row.runs ||
      row.sanity === null ||
      row.equivSanity === null
    ) {
      continue;
    }
    const altRuns = Math.ceil(row.net / bossMeta.altYield);
    addDungeonPlan(
      `${bossMeta.bossStage}（深潜）`,
      row.runs,
      row.sanity,
      row.equivSanity,
      `${row.item.name} ×${row.net}（${bossMeta.stamina}理智/把，保底 ${bossMeta.yield} 个）`,
      {
        altNote: `或刷 ${bossMeta.altStage}（${bossMeta.altStamina}理智 × ${altRuns} 把，保底 ${bossMeta.altYield} 个）`,
        icon: row.item.icon,
        kind: "boss",
      },
    );
  }

  const fixedDungeonSanity =
    tcredsRuns * 80 + deducted.dungeonMatSanity + deducted.bossMatSanity;
  const fixedDungeonEquivSanity =
    deducted.netTcreds / TCREDS_PER_SANITY +
    deducted.dungeonMatEquivSanity +
    deducted.bossMatEquivSanity;

  const pureFarmSanity = fixedDungeonSanity + (cogRuns + comRuns + wpRuns) * 80;
  const pureFarmEquivSanity =
    fixedDungeonEquivSanity +
    (deducted.netOpExpEquiv + deducted.netWeaponExp) / EXP_EQUIV_PER_SANITY;

  const dailySanity = Math.max(40, rawDailySanity || DEFAULT_DAILY_SANITY);
  const pureFarmDays = pureFarmSanity / dailySanity;

  const neededRouteSanityAtDays = (days: number): number => {
    const remOpRuns = minSplitExpRuns(
      deducted.netCombatExp,
      deducted.netCognitiveExp * COGNITIVE_EQUIV_FACTOR,
      baseOutput.baseOpExpDaily * days,
      COMBAT_EXP_PER_80,
    );
    const remWp = Math.max(0, deducted.netWeaponExp - baseOutput.baseWpExpDaily * days);
    const remWpRuns = remWp > 0 ? Math.ceil(remWp / WEAPON_EXP_PER_80) : 0;
    return fixedDungeonSanity + (remOpRuns + remWpRuns) * 80;
  };

  let withBaseDays = pureFarmDays;
  if (
    pureFarmSanity > 0 &&
    (baseOutput.baseOpExpDaily > 0 || baseOutput.baseWpExpDaily > 0)
  ) {
    let lo = 0;
    let hi = pureFarmDays;
    for (let iter = 0; iter < 50; iter++) {
      const mid = (lo + hi) * 0.5;
      if (neededRouteSanityAtDays(mid) <= mid * dailySanity) {
        hi = mid;
      } else {
        lo = mid;
      }
    }
    withBaseDays = hi;
  }

  const withBaseSanity = neededRouteSanityAtDays(withBaseDays);
  const baseSavedSanity = Math.max(0, pureFarmSanity - withBaseSanity);
  const daysSaved = Math.max(0, pureFarmDays - withBaseDays);

  const dungeonPlan: DungeonPlanRow[] = [...dungeonPlanMap.entries()]
    .map(([name, info]) => ({
      name,
      runs: info.runs,
      sanity: info.sanity,
      equivSanity: info.equivSanity,
      detail: info.parts.join(" / "),
      altNote: info.altNote,
      icons: info.icons,
      kind: info.kind,
    }))
    .sort((a, b) => b.sanity - a.sanity);

  return {
    fixedDungeonSanity,
    fixedDungeonEquivSanity,
    pureFarmSanity,
    pureFarmEquivSanity,
    pureFarmDays,
    withBaseSanity,
    withBaseDays,
    baseSavedSanity,
    daysSaved,
    dungeonPlan,
  };
}

export function recommendBaseAllocation(
  deducted: DeductedMaterialState,
  baseOutput: PlannerBaseOutput,
): BaseAllocationRecommendation {
  const { growBaseHoursByKind, growRequiredLevelByKind } = deducted;
  const { currentGrow, currentMfg, maxGrowPlots, growDailyEqHoursByKind } = baseOutput;

  const crystalEval = evaluateGrowKind(
    growBaseHoursByKind.crystal,
    growRequiredLevelByKind.crystal,
    "crystal",
    baseOutput,
  );
  const fungusEval = evaluateGrowKind(
    growBaseHoursByKind.fungus,
    growRequiredLevelByKind.fungus,
    "fungus",
    baseOutput,
  );
  const mineralEval = evaluateGrowKind(
    growBaseHoursByKind.mineral,
    growRequiredLevelByKind.mineral,
    "mineral",
    baseOutput,
  );

  const growDaysByKind = {
    crystal: crystalEval.days,
    fungus: fungusEval.days,
    mineral: mineralEval.days,
  };
  const growStatusByKind = {
    crystal: crystalEval.status,
    fungus: fungusEval.status,
    mineral: mineralEval.status,
  };

  const growMissingPlotKinds: ("晶植" | "菌类" | "矿物")[] = [];
  const growInsufficientLevelKinds: GrowInsufficientLevelInfo[] = [];
  const growZeroOutputKinds: ("晶植" | "菌类" | "矿物")[] = [];
  let growHasUnsolved = false;

  for (const kind of ["crystal", "fungus", "mineral"] as const) {
    const status = growStatusByKind[kind];
    if (status === "unassigned_plots") {
      growMissingPlotKinds.push(GROW_KIND_LABELS[kind]);
    } else if (status === "insufficient_level") {
      growInsufficientLevelKinds.push({
        kind,
        label: GROW_KIND_LABELS[kind],
        requiredLevel: growRequiredLevelByKind[kind],
      });
    } else if (status === "zero_output") {
      growZeroOutputKinds.push(GROW_KIND_LABELS[kind]);
    } else if (status === "unsolved") {
      growHasUnsolved = true;
    }
  }

  let growTotalDays: number | null;
  if (
    growInsufficientLevelKinds.length > 0 ||
    growMissingPlotKinds.length > 0 ||
    growZeroOutputKinds.length > 0
  ) {
    growTotalDays = Number.POSITIVE_INFINITY;
  } else if (growHasUnsolved) {
    growTotalDays = null;
  } else {
    growTotalDays = Math.max(
      growDaysByKind.crystal ?? 0,
      growDaysByKind.fungus ?? 0,
      growDaysByKind.mineral ?? 0,
    );
  }

  // Estimate per-plot daily eq hours for hypothetical plot rebalance recommendations.
  let activeEqHoursSum = 0;
  let activePlotsSum = 0;
  if (growDailyEqHoursByKind) {
    for (const k of ["crystal", "fungus", "mineral"] as const) {
      if (currentGrow[k] > 0 && growDailyEqHoursByKind[k] > 0) {
        activeEqHoursSum += growDailyEqHoursByKind[k];
        activePlotsSum += currentGrow[k];
      }
    }
  }
  const fallbackEqHoursPerPlot = activePlotsSum > 0 ? activeEqHoursSum / activePlotsSum : 24;
  const estEqHoursPerPlot = (kind: GrowKind): number => {
    if (
      growDailyEqHoursByKind &&
      currentGrow[kind] > 0 &&
      growDailyEqHoursByKind[kind] > 0
    ) {
      return growDailyEqHoursByKind[kind] / currentGrow[kind];
    }
    return fallbackEqHoursPerPlot;
  };

  let recommendedGrow: GrowAllocation | null = null;
  let recommendedGrowLabel: string | null = null;
  const totalGrowHrs =
    growBaseHoursByKind.crystal +
    growBaseHoursByKind.fungus +
    growBaseHoursByKind.mineral;

  if (totalGrowHrs > 0 && maxGrowPlots >= 3) {
    const kinds = (["crystal", "fungus", "mineral"] as const).filter(
      (k) => growBaseHoursByKind[k] > 0,
    );
    const alloc: GrowAllocation = { crystal: 0, fungus: 0, mineral: 0 };
    let remPlots = maxGrowPlots;
    for (const k of kinds) {
      if (remPlots > 0) {
        alloc[k] = 1;
        remPlots--;
      }
    }
    while (remPlots > 0) {
      let bottleneck = kinds[0];
      let worstTime = -1;
      for (const k of kinds) {
        const t = growBaseHoursByKind[k] / (alloc[k] * estEqHoursPerPlot(k));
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
      alloc.crystal > 0
        ? growBaseHoursByKind.crystal / (alloc.crystal * estEqHoursPerPlot("crystal"))
        : 0,
      alloc.fungus > 0
        ? growBaseHoursByKind.fungus / (alloc.fungus * estEqHoursPerPlot("fungus"))
        : 0,
      alloc.mineral > 0
        ? growBaseHoursByKind.mineral / (alloc.mineral * estEqHoursPerPlot("mineral"))
        : 0,
    );
    const allZeroCrew =
      growDailyEqHoursByKind !== null &&
      activePlotsSum === 0 &&
      growMissingPlotKinds.length === 0;
    if (
      !sameAsCurrent &&
      !allZeroCrew &&
      (growMissingPlotKinds.length > 0 ||
        (growTotalDays !== null &&
          Number.isFinite(growTotalDays) &&
          growTotalDays - recMaxDays >= 1.0))
    ) {
      recommendedGrow = alloc;
      recommendedGrowLabel = `晶植 ${alloc.crystal} / 菌类 ${alloc.fungus} / 矿物 ${alloc.mineral}`;
    }
  }

  let recommendedMfg: [MfgKind, MfgKind] | null = null;
  let recommendedMfgLabel: string | null = null;
  const totalExpNeed = deducted.netOpExpEquiv + deducted.netWeaponExp;
  if (totalExpNeed > 100_000) {
    const wpShare = deducted.netWeaponExp / totalExpNeed;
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

  return {
    growDaysByKind,
    growStatusByKind,
    growRequiredLevelByKind,
    growTotalDays,
    growMissingPlotKinds,
    growInsufficientLevelKinds,
    growZeroOutputKinds,
    growHasUnsolved,
    recommendedGrow,
    recommendedGrowLabel,
    recommendedMfg,
    recommendedMfgLabel,
  };
}

export function computePlannerSummary(
  state: PlannerState,
  roster: Partial<Record<OperatorId, OperatorProfileEntry>>,
  inventory: Readonly<Record<string, number>>,
  baseOutput: PlannerBaseOutput,
): PlannerSummary {
  const effectiveBaseOutput: PlannerBaseOutput =
    state.includeBaseOutput !== false
      ? baseOutput
      : {
          ...baseOutput,
          baseOpExpDaily: 0,
          baseWpExpDaily: 0,
        };

  const demands = aggregateMaterialDemands(state.goals, roster);
  const deducted = deductInventory(demands, inventory, effectiveBaseOutput);
  const routes = computeFarmingRoutes(
    deducted,
    state.dailySanity,
    effectiveBaseOutput,
  );
  const baseRec = recommendBaseAllocation(deducted, effectiveBaseOutput);

  return {
    activeGoalCount: demands.activeGoalCount,
    grossCombatExp: demands.grossCombatExp,
    grossCognitiveExp: demands.grossCognitiveExp,
    grossWeaponExp: demands.grossWeaponExp,
    grossTcreds: demands.grossTcreds,
    netCombatExp: deducted.netCombatExp,
    netCognitiveExp: deducted.netCognitiveExp,
    netWeaponExp: deducted.netWeaponExp,
    netTcreds: deducted.netTcreds,
    netOpExpEquiv: deducted.netOpExpEquiv,
    pureFarmSanity: routes.pureFarmSanity,
    pureFarmEquivSanity: routes.pureFarmEquivSanity,
    pureFarmDays: routes.pureFarmDays,
    fixedDungeonSanity: routes.fixedDungeonSanity,
    fixedDungeonEquivSanity: routes.fixedDungeonEquivSanity,
    withBaseSanity: routes.withBaseSanity,
    withBaseDays: routes.withBaseDays,
    baseSavedSanity: routes.baseSavedSanity,
    daysSaved: routes.daysSaved,
    growBaseHoursByKind: deducted.growBaseHoursByKind,
    growDaysByKind: baseRec.growDaysByKind,
    growStatusByKind: baseRec.growStatusByKind,
    growRequiredLevelByKind: baseRec.growRequiredLevelByKind,
    growTotalDays: baseRec.growTotalDays,
    growMissingPlotKinds: baseRec.growMissingPlotKinds,
    growInsufficientLevelKinds: baseRec.growInsufficientLevelKinds,
    growZeroOutputKinds: baseRec.growZeroOutputKinds,
    growHasUnsolved: baseRec.growHasUnsolved,
    recommendedGrow: baseRec.recommendedGrow,
    recommendedGrowLabel: baseRec.recommendedGrowLabel,
    recommendedMfg: baseRec.recommendedMfg,
    recommendedMfgLabel: baseRec.recommendedMfgLabel,
    materials: deducted.materials,
    dungeonPlan: routes.dungeonPlan,
  };
}

export function selectDemandByItem(summary: PlannerSummary): Record<string, number> {
  const map: Record<string, number> = {};
  for (const row of [
    ...summary.materials.currencyExp,
    ...summary.materials.growCabin,
    ...summary.materials.dungeon,
    ...summary.materials.rare,
  ]) {
    if (row.gross > 0) map[row.item.id] = row.gross;
  }
  return map;
}
