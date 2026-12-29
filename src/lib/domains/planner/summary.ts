import type {
  GrowAllocation,
  GrowDailyEqHoursByKind,
  MfgKind,
} from "#lib/domains/dijiang/types";
import type { OperatorId } from "#lib/domains/operators/operators.gen";
import type { OperatorProfileEntry } from "#lib/domains/roster/profile";
import type { WeaponProgressMap } from "#lib/domains/roster/weapons";
import { formatDijiangGoal, formatMfgPairSummary } from "#lib/i18n/dijiang";
import { getPlannerCatalog, type CatalogItem, type PlannerCatalog } from "./catalog";
import {
  COGNITIVE_EQUIV_FACTOR,
  CURRENCY_EXP_STAGES,
  CURRENCY_EXP_UNIT_VALUE,
  DEFAULT_DAILY_SANITY,
  EXP_EQUIV_PER_SANITY,
  TCREDS_PER_SANITY,
  type CurrencyExpStageMeta,
} from "./constants";
import {
  computeForesightGoalCost,
  computeGoalCost,
  computeItemEquivalentSanity,
  expToBooks,
} from "./cost";
import type { ForesightGoal, PlannerState, UpgradeGoal } from "./goal";

const PROGRESS_PER_HOUR = 360_000;
const GROW_KINDS = ["crystal", "fungus", "mineral"] as const;

export type GrowKind = (typeof GROW_KINDS)[number];

export type GrowKindStatus =
  | "none"
  | "ready"
  | "insufficient_level"
  | "unassigned_plots"
  | "zero_output"
  | "unsolved";

export interface GrowInsufficientLevelInfo {
  kind: GrowKind;
  label: string;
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

interface AggregatedMaterialDemands {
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

interface DeductedMaterialState {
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
  growBaseHoursByKind: Record<GrowKind, number>;
  growRequiredLevelByKind: Record<GrowKind, number>;
  materials: {
    currencyExp: MaterialRequirementRow[];
    dungeon: MaterialRequirementRow[];
    growCabin: MaterialRequirementRow[];
    rare: MaterialRequirementRow[];
  };
}

interface FarmingRoutesResult {
  fixedDungeonSanity: number;
  fixedDungeonEquivSanity: number;
  pureFarmSanity: number;
  pureFarmEquivSanity: number;
  pureFarmDays: number;
  withBaseSanity: number;
  withBaseDays: number;
  baseSavedSanity: number;
  daysSaved: number;
  dungeonPlan: DungeonPlanRow[];
}

interface BaseAllocationRecommendation {
  growDaysByKind: Record<GrowKind, number | null>;
  growStatusByKind: Record<GrowKind, GrowKindStatus>;
  growRequiredLevelByKind: Record<GrowKind, number>;
  growTotalDays: number | null;
  growMissingPlotKinds: string[];
  growInsufficientLevelKinds: GrowInsufficientLevelInfo[];
  growZeroOutputKinds: string[];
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
  growBaseHoursByKind: Record<GrowKind, number>;
  growDaysByKind: Record<GrowKind, number | null>;
  growStatusByKind: Record<GrowKind, GrowKindStatus>;
  growRequiredLevelByKind: Record<GrowKind, number>;
  growTotalDays: number | null;
  growMissingPlotKinds: string[];
  growInsufficientLevelKinds: GrowInsufficientLevelInfo[];
  growZeroOutputKinds: string[];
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

function aggregateMaterialDemands(
  goals: readonly UpgradeGoal[],
  foresightGoals: readonly ForesightGoal[],
  roster?: Partial<Record<OperatorId, OperatorProfileEntry>>,
  weapons?: Readonly<WeaponProgressMap>,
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

  const accumulate = (c: ReturnType<typeof computeGoalCost>) => {
    activeGoalCount++;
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
  };

  for (const g of goals) {
    if (g.enabled === false) continue;
    accumulate(computeGoalCost(g, roster?.[g.operatorId], weapons));
  }

  for (const fg of foresightGoals) {
    if (fg.enabled === false) continue;
    accumulate(computeForesightGoalCost(fg));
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

function buildCurrencyExpRow(
  catalog: PlannerCatalog,
  stage: CurrencyExpStageMeta,
  grossUnits: number,
  ownedUnits: number,
  exactNetUnits: number,
): MaterialRequirementRow | null {
  if (grossUnits <= 0.001) return null;
  const item = catalog.items[stage.itemId];
  if (!item) return null;
  const exactRuns = exactNetUnits > 0 ? exactNetUnits / stage.unitsPerRun : 0;
  const intRuns = exactNetUnits > 0 ? Math.ceil(exactRuns) : 0;
  return {
    item,
    gross: Math.ceil(grossUnits * 10) / 10,
    owned: ownedUnits,
    net: Math.ceil(exactNetUnits * 10) / 10,
    unit: stage.unit,
    runs: intRuns,
    sanity: intRuns * stage.staminaPerRun,
    equivSanity: exactRuns * stage.staminaPerRun,
    growDays: null,
    growBaseHours: null,
  };
}

function deductCurrencyAndExp(
  catalog: PlannerCatalog,
  demands: AggregatedMaterialDemands,
  inventory: Readonly<Record<string, number>>,
) {
  const ownedCombatBooks = Math.max(
    0,
    Number(inventory[CURRENCY_EXP_STAGES.combatExp.itemId]) || 0,
  );
  const ownedCognitiveBooks = Math.max(
    0,
    Number(inventory[CURRENCY_EXP_STAGES.cognitiveExp.itemId]) || 0,
  );
  const ownedWeaponBooks = Math.max(
    0,
    Number(inventory[CURRENCY_EXP_STAGES.weaponExp.itemId]) || 0,
  );
  const ownedTcredsWan = Math.max(
    0,
    Number(inventory[CURRENCY_EXP_STAGES.tcreds.itemId]) || 0,
  );

  // Per-goal book rounding matches `graduateGoal` and `selectOperatorsByItem` identically.
  const netCombatBooks = Math.max(0, demands.grossCombatBooks - ownedCombatBooks);
  const netCognitiveBooks = Math.max(0, demands.grossCognitiveBooks - ownedCognitiveBooks);
  const netWeaponBooks = Math.max(0, demands.grossWeaponBooks - ownedWeaponBooks);

  const netCombatExp = netCombatBooks * CURRENCY_EXP_UNIT_VALUE;
  const netCognitiveExp = netCognitiveBooks * CURRENCY_EXP_UNIT_VALUE;
  const netWeaponExp = netWeaponBooks * CURRENCY_EXP_UNIT_VALUE;
  const netTcreds = Math.max(
    0,
    demands.grossTcreds - ownedTcredsWan * CURRENCY_EXP_UNIT_VALUE,
  );
  const netOpExpEquiv = netCombatExp + netCognitiveExp * COGNITIVE_EQUIV_FACTOR;

  const entries: Array<[CurrencyExpStageMeta, number, number, number]> = [
    [CURRENCY_EXP_STAGES.combatExp, demands.grossCombatBooks, ownedCombatBooks, netCombatBooks],
    [CURRENCY_EXP_STAGES.cognitiveExp, demands.grossCognitiveBooks, ownedCognitiveBooks, netCognitiveBooks],
    [CURRENCY_EXP_STAGES.weaponExp, demands.grossWeaponBooks, ownedWeaponBooks, netWeaponBooks],
    [
      CURRENCY_EXP_STAGES.tcreds,
      Math.round((demands.grossTcreds / CURRENCY_EXP_UNIT_VALUE) * 10) / 10,
      ownedTcredsWan,
      netTcreds / CURRENCY_EXP_UNIT_VALUE,
    ],
  ];

  const rows: MaterialRequirementRow[] = [];
  for (const [stage, grossUnits, ownedUnits, exactNetUnits] of entries) {
    const row = buildCurrencyExpRow(catalog, stage, grossUnits, ownedUnits, exactNetUnits);
    if (row) rows.push(row);
  }

  return {
    netCombatExp,
    netCognitiveExp,
    netWeaponExp,
    netCombatBooks,
    netCognitiveBooks,
    netWeaponBooks,
    netTcreds,
    netOpExpEquiv,
    rows,
  };
}

function deductCatalogMaterials(
  catalog: PlannerCatalog,
  grossItems: Readonly<Record<string, number>>,
  inventory: Readonly<Record<string, number>>,
  baseOutput: PlannerBaseOutput,
) {
  const growBaseHoursByKind: Record<GrowKind, number> = { crystal: 0, fungus: 0, mineral: 0 };
  const growRequiredLevelByKind: Record<GrowKind, number> = { crystal: 0, fungus: 0, mineral: 0 };
  const dungeonRows: MaterialRequirementRow[] = [];
  const growCabinRows: MaterialRequirementRow[] = [];
  const rareRows: MaterialRequirementRow[] = [];

  let dungeonMatSanity = 0;
  let bossMatSanity = 0;
  let dungeonMatEquivSanity = 0;
  let bossMatEquivSanity = 0;

  const sortedIds = Object.keys(grossItems).sort((a, b) => {
    const ra = catalog.items[a]?.rarity ?? 0;
    const rb = catalog.items[b]?.rarity ?? 0;
    return rb - ra || a.localeCompare(b);
  });

  for (const iid of sortedIds) {
    const gross = grossItems[iid];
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
      const routeSanity = bossMeta && runs !== null ? runs * bossMeta.stamina : null;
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
    dungeonMatSanity,
    bossMatSanity,
    dungeonMatEquivSanity,
    bossMatEquivSanity,
    growBaseHoursByKind,
    growRequiredLevelByKind,
    dungeonRows,
    growCabinRows,
    rareRows,
  };
}

function deductInventory(
  demands: AggregatedMaterialDemands,
  inventory: Readonly<Record<string, number>>,
  baseOutput: PlannerBaseOutput,
): DeductedMaterialState {
  const catalog = getPlannerCatalog();
  const currencyExp = deductCurrencyAndExp(catalog, demands, inventory);
  const mats = deductCatalogMaterials(catalog, demands.grossItems, inventory, baseOutput);

  return {
    netCombatExp: currencyExp.netCombatExp,
    netCognitiveExp: currencyExp.netCognitiveExp,
    netWeaponExp: currencyExp.netWeaponExp,
    netCombatBooks: currencyExp.netCombatBooks,
    netCognitiveBooks: currencyExp.netCognitiveBooks,
    netWeaponBooks: currencyExp.netWeaponBooks,
    netTcreds: currencyExp.netTcreds,
    netOpExpEquiv: currencyExp.netOpExpEquiv,
    dungeonMatSanity: mats.dungeonMatSanity,
    bossMatSanity: mats.bossMatSanity,
    dungeonMatEquivSanity: mats.dungeonMatEquivSanity,
    bossMatEquivSanity: mats.bossMatEquivSanity,
    growBaseHoursByKind: mats.growBaseHoursByKind,
    growRequiredLevelByKind: mats.growRequiredLevelByKind,
    materials: {
      currencyExp: currencyExp.rows,
      dungeon: mats.dungeonRows,
      growCabin: mats.growCabinRows,
      rare: mats.rareRows,
    },
  };
}

interface DungeonPlanAccumulator {
  runs: number;
  sanity: number;
  equivSanity: number;
  parts: string[];
  altNote?: string;
  icons: string[];
  kind: "boss" | "protocol";
}

function buildDungeonPlan(deducted: DeductedMaterialState): {
  dungeonPlan: DungeonPlanRow[];
  expRouteSanity: number;
  tcredsRouteSanity: number;
} {
  const planMap = new Map<string, DungeonPlanAccumulator>();

  const addEntry = (
    name: string,
    intRuns: number,
    routeSanity: number,
    equivSanity: number,
    partText: string,
    opts?: { altNote?: string; icon?: string; kind?: "boss" | "protocol" },
  ) => {
    if (intRuns <= 0) return;
    const prev = planMap.get(name) ?? {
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
    planMap.set(name, prev);
  };

  const addStageDeficit = (
    stage: CurrencyExpStageMeta,
    netRaw: number,
    showPartRuns: boolean,
  ): number => {
    if (netRaw <= 0) return 0;
    const exactRuns = netRaw / stage.rawPerRun;
    const intRuns = Math.ceil(exactRuns);
    const routeSanity = intRuns * stage.staminaPerRun;
    const amountWan = (netRaw / CURRENCY_EXP_UNIT_VALUE).toFixed(1);
    const partText = showPartRuns
      ? `${stage.partLabel} 缺 ${amountWan}万 (${intRuns}把)`
      : `${stage.partLabel} 缺 ${amountWan}万`;
    addEntry(stage.dungeonName, intRuns, routeSanity, exactRuns * stage.staminaPerRun, partText, {
      icon: stage.icon,
      kind: "protocol",
    });
    return routeSanity;
  };

  const cogSanity = addStageDeficit(CURRENCY_EXP_STAGES.cognitiveExp, deducted.netCognitiveExp, true);
  const comSanity = addStageDeficit(CURRENCY_EXP_STAGES.combatExp, deducted.netCombatExp, true);
  const wpSanity = addStageDeficit(CURRENCY_EXP_STAGES.weaponExp, deducted.netWeaponExp, false);
  const tcredsRouteSanity = addStageDeficit(CURRENCY_EXP_STAGES.tcreds, deducted.netTcreds, false);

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
    addEntry(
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
    addEntry(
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

  const dungeonPlan: DungeonPlanRow[] = [...planMap.entries()]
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
    dungeonPlan,
    expRouteSanity: cogSanity + comSanity + wpSanity,
    tcredsRouteSanity,
  };
}

function solveBaseAssistedSchedule(
  deducted: DeductedMaterialState,
  fixedDungeonSanity: number,
  pureFarmSanity: number,
  pureFarmDays: number,
  dailySanity: number,
  baseOutput: PlannerBaseOutput,
): { withBaseDays: number; withBaseSanity: number } {
  const combatStage = CURRENCY_EXP_STAGES.combatExp;
  const weaponStage = CURRENCY_EXP_STAGES.weaponExp;

  const neededRouteSanityAtDays = (days: number): number => {
    const remOpRuns = minSplitExpRuns(
      deducted.netCombatExp,
      deducted.netCognitiveExp * COGNITIVE_EQUIV_FACTOR,
      baseOutput.baseOpExpDaily * days,
      combatStage.rawPerRun,
    );
    const remWp = Math.max(0, deducted.netWeaponExp - baseOutput.baseWpExpDaily * days);
    const remWpRuns = remWp > 0 ? Math.ceil(remWp / weaponStage.rawPerRun) : 0;
    return (
      fixedDungeonSanity +
      remOpRuns * combatStage.staminaPerRun +
      remWpRuns * weaponStage.staminaPerRun
    );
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

  return {
    withBaseDays,
    withBaseSanity: neededRouteSanityAtDays(withBaseDays),
  };
}

function computeFarmingRoutes(
  deducted: DeductedMaterialState,
  rawDailySanity: number,
  baseOutput: PlannerBaseOutput,
): FarmingRoutesResult {
  const { dungeonPlan, expRouteSanity, tcredsRouteSanity } = buildDungeonPlan(deducted);

  const fixedDungeonSanity =
    tcredsRouteSanity + deducted.dungeonMatSanity + deducted.bossMatSanity;
  const fixedDungeonEquivSanity =
    deducted.netTcreds / TCREDS_PER_SANITY +
    deducted.dungeonMatEquivSanity +
    deducted.bossMatEquivSanity;

  const pureFarmSanity = fixedDungeonSanity + expRouteSanity;
  const pureFarmEquivSanity =
    fixedDungeonEquivSanity +
    (deducted.netOpExpEquiv + deducted.netWeaponExp) / EXP_EQUIV_PER_SANITY;

  const dailySanity = Math.max(40, rawDailySanity || DEFAULT_DAILY_SANITY);
  const pureFarmDays = pureFarmSanity / dailySanity;

  const { withBaseDays, withBaseSanity } = solveBaseAssistedSchedule(
    deducted,
    fixedDungeonSanity,
    pureFarmSanity,
    pureFarmDays,
    dailySanity,
    baseOutput,
  );

  return {
    fixedDungeonSanity,
    fixedDungeonEquivSanity,
    pureFarmSanity,
    pureFarmEquivSanity,
    pureFarmDays,
    withBaseSanity,
    withBaseDays,
    baseSavedSanity: Math.max(0, pureFarmSanity - withBaseSanity),
    daysSaved: Math.max(0, pureFarmDays - withBaseDays),
    dungeonPlan,
  };
}

function evaluateAllGrowKinds(
  growBaseHoursByKind: Record<GrowKind, number>,
  growRequiredLevelByKind: Record<GrowKind, number>,
  baseOutput: PlannerBaseOutput,
) {
  const growDaysByKind: Record<GrowKind, number | null> = {
    crystal: 0,
    fungus: 0,
    mineral: 0,
  };
  const growStatusByKind: Record<GrowKind, GrowKindStatus> = {
    crystal: "none",
    fungus: "none",
    mineral: "none",
  };
  const growMissingPlotKinds: string[] = [];
  const growInsufficientLevelKinds: GrowInsufficientLevelInfo[] = [];
  const growZeroOutputKinds: string[] = [];
  let growHasUnsolved = false;

  for (const kind of GROW_KINDS) {
    const res = evaluateGrowKind(
      growBaseHoursByKind[kind],
      growRequiredLevelByKind[kind],
      kind,
      baseOutput,
    );
    growDaysByKind[kind] = res.days;
    growStatusByKind[kind] = res.status;

    const label = formatDijiangGoal(kind);
    if (res.status === "unassigned_plots") {
      growMissingPlotKinds.push(label);
    } else if (res.status === "insufficient_level") {
      growInsufficientLevelKinds.push({
        kind,
        label,
        requiredLevel: growRequiredLevelByKind[kind],
      });
    } else if (res.status === "zero_output") {
      growZeroOutputKinds.push(label);
    } else if (res.status === "unsolved") {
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

  return {
    growDaysByKind,
    growStatusByKind,
    growTotalDays,
    growMissingPlotKinds,
    growInsufficientLevelKinds,
    growZeroOutputKinds,
    growHasUnsolved,
  };
}

function recommendGrowPlots(
  growBaseHoursByKind: Record<GrowKind, number>,
  baseOutput: PlannerBaseOutput,
  growMissingPlotKinds: readonly string[],
  growTotalDays: number | null,
): { recommendedGrow: GrowAllocation | null; recommendedGrowLabel: string | null } {
  const { currentGrow, maxGrowPlots, growDailyEqHoursByKind } = baseOutput;
  const totalGrowHrs =
    growBaseHoursByKind.crystal +
    growBaseHoursByKind.fungus +
    growBaseHoursByKind.mineral;
  if (totalGrowHrs <= 0 || maxGrowPlots < 3) {
    return { recommendedGrow: null, recommendedGrowLabel: null };
  }

  let activeEqHoursSum = 0;
  let activePlotsSum = 0;
  if (growDailyEqHoursByKind) {
    for (const kind of GROW_KINDS) {
      if (currentGrow[kind] > 0 && growDailyEqHoursByKind[kind] > 0) {
        activeEqHoursSum += growDailyEqHoursByKind[kind];
        activePlotsSum += currentGrow[kind];
      }
    }
  }
  const fallbackEqHoursPerPlot = activePlotsSum > 0 ? activeEqHoursSum / activePlotsSum : 24;
  const estEqHoursPerPlot = (kind: GrowKind): number =>
    growDailyEqHoursByKind && currentGrow[kind] > 0 && growDailyEqHoursByKind[kind] > 0
      ? growDailyEqHoursByKind[kind] / currentGrow[kind]
      : fallbackEqHoursPerPlot;

  const activeKinds = GROW_KINDS.filter((k) => growBaseHoursByKind[k] > 0);
  const alloc: GrowAllocation = { crystal: 0, fungus: 0, mineral: 0 };
  let remPlots = maxGrowPlots;
  for (const kind of activeKinds) {
    if (remPlots > 0) {
      alloc[kind] = 1;
      remPlots--;
    }
  }
  while (remPlots > 0) {
    let bottleneck = activeKinds[0];
    let worstTime = -1;
    for (const kind of activeKinds) {
      const t = growBaseHoursByKind[kind] / (alloc[kind] * estEqHoursPerPlot(kind));
      if (t > worstTime) {
        worstTime = t;
        bottleneck = kind;
      }
    }
    alloc[bottleneck]++;
    remPlots--;
  }

  const sameAsCurrent = GROW_KINDS.every((k) => alloc[k] === currentGrow[k]);
  const recMaxDays = Math.max(
    ...GROW_KINDS.map((k) =>
      alloc[k] > 0 ? growBaseHoursByKind[k] / (alloc[k] * estEqHoursPerPlot(k)) : 0,
    ),
  );
  const allZeroCrew =
    growDailyEqHoursByKind !== null &&
    activePlotsSum === 0 &&
    growMissingPlotKinds.length === 0;

  if (
    sameAsCurrent ||
    allZeroCrew ||
    (growMissingPlotKinds.length === 0 &&
      !(
        growTotalDays !== null &&
        Number.isFinite(growTotalDays) &&
        growTotalDays - recMaxDays >= 1.0
      ))
  ) {
    return { recommendedGrow: null, recommendedGrowLabel: null };
  }

  const recommendedGrowLabel = GROW_KINDS.map(
    (k) => `${formatDijiangGoal(k)} ${alloc[k]}`,
  ).join(" / ");
  return { recommendedGrow: alloc, recommendedGrowLabel };
}

function recommendMfgPair(
  netOpExpEquiv: number,
  netWeaponExp: number,
  currentMfg: readonly [MfgKind, MfgKind],
): { recommendedMfg: [MfgKind, MfgKind] | null; recommendedMfgLabel: string | null } {
  const totalExpNeed = netOpExpEquiv + netWeaponExp;
  if (totalExpNeed <= 100_000) {
    return { recommendedMfg: null, recommendedMfgLabel: null };
  }
  const wpShare = netWeaponExp / totalExpNeed;
  const ideal: [MfgKind, MfgKind] =
    wpShare >= 0.7
      ? ["wp_exp", "wp_exp"]
      : wpShare <= 0.3
        ? ["op_exp", "op_exp"]
        : ["op_exp", "wp_exp"];
  const curOpCount = currentMfg.filter((k) => k === "op_exp").length;
  const idealOpCount = ideal.filter((k) => k === "op_exp").length;
  if (curOpCount === idealOpCount) {
    return { recommendedMfg: null, recommendedMfgLabel: null };
  }
  return {
    recommendedMfg: ideal,
    recommendedMfgLabel: formatMfgPairSummary(ideal),
  };
}

function recommendBaseAllocation(
  deducted: DeductedMaterialState,
  baseOutput: PlannerBaseOutput,
): BaseAllocationRecommendation {
  const growEval = evaluateAllGrowKinds(
    deducted.growBaseHoursByKind,
    deducted.growRequiredLevelByKind,
    baseOutput,
  );
  const growRec = recommendGrowPlots(
    deducted.growBaseHoursByKind,
    baseOutput,
    growEval.growMissingPlotKinds,
    growEval.growTotalDays,
  );
  const mfgRec = recommendMfgPair(
    deducted.netOpExpEquiv,
    deducted.netWeaponExp,
    baseOutput.currentMfg,
  );

  return {
    ...growEval,
    growRequiredLevelByKind: deducted.growRequiredLevelByKind,
    ...growRec,
    ...mfgRec,
  };
}

export function computePlannerSummary(
  state: PlannerState,
  roster: Partial<Record<OperatorId, OperatorProfileEntry>>,
  inventory: Readonly<Record<string, number>>,
  baseOutput: PlannerBaseOutput,
  weapons?: Readonly<WeaponProgressMap>,
): PlannerSummary {
  const effectiveBaseOutput: PlannerBaseOutput =
    state.includeBaseOutput !== false
      ? baseOutput
      : {
          ...baseOutput,
          baseOpExpDaily: 0,
          baseWpExpDaily: 0,
        };

  const demands = aggregateMaterialDemands(
    state.goals,
    state.foresightGoals ?? [],
    roster,
    weapons,
  );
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
