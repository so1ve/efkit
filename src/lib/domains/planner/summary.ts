import type { GrowAllocation, MfgKind } from "#lib/domains/dijiang/types";
import type { OperatorId } from "#lib/domains/operators/operators.gen";
import type { OperatorProfileEntry } from "#lib/domains/roster/profile";
import { getPlannerCatalog, type CatalogItem } from "./catalog";
import { DEFAULT_DAILY_SANITY } from "./constants";
import { computeGoalCost } from "./cost";
import type { PlannerState, UpgradeGoal } from "./goal";

const COMBAT_EXP_PER_80 = 170_000;
const COGNITIVE_RAW_EXP_PER_80 = 68_000;
const WEAPON_EXP_PER_80 = 170_000;
const TCREDS_PER_80 = 34_000;
const EXP_EQUIV_PER_SANITY = COMBAT_EXP_PER_80 / 80;
const COGNITIVE_EQUIV_FACTOR = COMBAT_EXP_PER_80 / COGNITIVE_RAW_EXP_PER_80;
const TCREDS_PER_SANITY = TCREDS_PER_80 / 80;
const PROGRESS_PER_HOUR = 360_000;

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
  /** Growth cabin days if growable (null if not growable, Infinity if 0 plots assigned) */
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

export interface PlannerBaseOutput {
  baseOpExpDaily: number;
  baseWpExpDaily: number;
  currentMfg: [MfgKind, MfgKind];
  currentGrow: GrowAllocation;
  maxGrowPlots: number;
  growDailyEqHoursTotal: number;
}

export interface AggregatedMaterialDemands {
  activeGoalCount: number;
  grossCombatExp: number;
  grossCognitiveExp: number;
  grossWeaponExp: number;
  grossTcreds: number;
  grossItems: Record<string, number>;
}

export interface DeductedMaterialState {
  netCombatExp: number;
  netCognitiveExp: number;
  netWeaponExp: number;
  netTcreds: number;
  netOpExpEquiv: number;
  dungeonMatSanity: number;
  bossMatSanity: number;
  growBaseHoursByKind: { crystal: number; fungus: number; mineral: number };
  eqHoursPerPlotPerDay: number;
  materials: {
    currencyExp: MaterialRequirementRow[];
    dungeon: MaterialRequirementRow[];
    growCabin: MaterialRequirementRow[];
    rare: MaterialRequirementRow[];
  };
}

export interface FarmingRoutesResult {
  fixedDungeonSanity: number;
  pureFarmSanity: number;
  pureFarmDays: number;
  withBaseDays: number;
  baseSavedSanity: number;
  daysSaved: number;
  dungeonPlan: DungeonPlanRow[];
}

export interface BaseAllocationRecommendation {
  growDaysByKind: { crystal: number; fungus: number; mineral: number };
  growTotalDays: number;
  growMissingPlotKinds: ("晶植" | "菌类" | "矿物")[];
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
  pureFarmSanity: number;
  pureFarmDays: number;
  fixedDungeonSanity: number;
  withBaseDays: number;
  baseSavedSanity: number;
  daysSaved: number;
  growBaseHoursByKind: { crystal: number; fungus: number; mineral: number };
  growDaysByKind: { crystal: number; fungus: number; mineral: number };
  growTotalDays: number;
  growMissingPlotKinds: ("晶植" | "菌类" | "矿物")[];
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

export function aggregateMaterialDemands(
  goals: readonly UpgradeGoal[],
  roster?: Partial<Record<OperatorId, OperatorProfileEntry>>,
): AggregatedMaterialDemands {
  let activeGoalCount = 0;
  let grossCombatExp = 0;
  let grossCognitiveExp = 0;
  let grossWeaponExp = 0;
  let grossTcreds = 0;
  const grossItems: Record<string, number> = {};

  for (const g of goals) {
    if (g.enabled === false) continue;
    activeGoalCount++;
    const c = computeGoalCost(g, roster?.[g.operatorId]);
    grossCombatExp += c.combatExp;
    grossCognitiveExp += c.cognitiveExp;
    grossWeaponExp += c.weaponExp;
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

  const netCombatExp = Math.max(0, demands.grossCombatExp - ownedCombatBooks * 10_000);
  const netCognitiveExp = Math.max(
    0,
    demands.grossCognitiveExp - ownedCognitiveBooks * 10_000,
  );
  const netWeaponExp = Math.max(0, demands.grossWeaponExp - ownedWeaponBooks * 10_000);
  const netTcreds = Math.max(0, demands.grossTcreds - ownedTcredsWan * 10_000);
  const netOpExpEquiv = netCombatExp + netCognitiveExp * COGNITIVE_EQUIV_FACTOR;

  const curUsedPlots =
    baseOutput.currentGrow.crystal +
    baseOutput.currentGrow.fungus +
    baseOutput.currentGrow.mineral;
  const eqHoursPerPlotPerDay =
    curUsedPlots > 0 && baseOutput.growDailyEqHoursTotal > 0
      ? baseOutput.growDailyEqHoursTotal / curUsedPlots
      : 24;

  const growBaseHoursByKind = { crystal: 0, fungus: 0, mineral: 0 };

  const currencyExpRows: MaterialRequirementRow[] = [];
  const pushExpOrGold = (
    itemId: string,
    grossUnits: number,
    ownedUnits: number,
    unit: string,
    unitsPerRun: number,
    staminaPerRun: number,
  ) => {
    if (grossUnits <= 0.001) return;
    const item = catalog.items[itemId];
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
    Math.ceil(demands.grossCombatExp / 10_000),
    ownedCombatBooks,
    "本",
    17,
    80,
  );
  pushExpOrGold(
    "item_expcard_stage2_high",
    Math.ceil(demands.grossCognitiveExp / 10_000),
    ownedCognitiveBooks,
    "本",
    6.8,
    80,
  );
  pushExpOrGold(
    "item_weapon_expcard_high",
    Math.ceil(demands.grossWeaponExp / 10_000),
    ownedWeaponBooks,
    "本",
    17,
    80,
  );
  pushExpOrGold(
    "item_gold",
    Math.round((demands.grossTcreds / 10_000) * 10) / 10,
    ownedTcredsWan,
    "万",
    3.4,
    80,
  );

  const dungeonRows: MaterialRequirementRow[] = [];
  const growCabinRows: MaterialRequirementRow[] = [];
  const rareRows: MaterialRequirementRow[] = [];

  let dungeonMatSanity = 0;
  let bossMatSanity = 0;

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
      const exactSanity = (net / item.dungeon.yield) * item.dungeon.stamina;
      dungeonMatSanity += exactSanity;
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
      const assignedPlots = baseOutput.currentGrow[item.grow.kind];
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
      const runs = bossMeta && net > 0 ? Math.ceil(net / bossMeta.yield) : null;
      const sanity =
        bossMeta && net > 0 ? (net / bossMeta.yield) * bossMeta.stamina : null;
      if (bossMeta && runs && sanity && net > 0) {
        bossMatSanity += sanity;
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

  sortMatRows(dungeonRows);
  sortMatRows(growCabinRows);
  sortMatRows(rareRows);

  return {
    netCombatExp,
    netCognitiveExp,
    netWeaponExp,
    netTcreds,
    netOpExpEquiv,
    dungeonMatSanity,
    bossMatSanity,
    growBaseHoursByKind,
    eqHoursPerPlotPerDay,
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
    opts?: { altNote?: string; icon?: string; kind?: "boss" | "protocol" },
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

  if (deducted.netCognitiveExp > 0) {
    const exactR = deducted.netCognitiveExp / COGNITIVE_RAW_EXP_PER_80;
    const intR = Math.ceil(exactR);
    addDungeonPlan(
      "协议空间 干员经验（噩梦昭显之地）",
      intR,
      exactR * 80,
      `认知载体 缺 ${(deducted.netCognitiveExp / 10_000).toFixed(1)}万 (${intR}把)`,
      { icon: "/images/items/item_expcard_stage2_high.png", kind: "protocol" },
    );
  }
  if (deducted.netCombatExp > 0) {
    const exactR = deducted.netCombatExp / COMBAT_EXP_PER_80;
    const intR = Math.ceil(exactR);
    addDungeonPlan(
      "协议空间 干员经验（噩梦昭显之地）",
      intR,
      exactR * 80,
      `作战记录 缺 ${(deducted.netCombatExp / 10_000).toFixed(1)}万 (${intR}把)`,
      { icon: "/images/items/item_expcard_stage1_high.png", kind: "protocol" },
    );
  }
  if (deducted.netWeaponExp > 0) {
    const exactR = deducted.netWeaponExp / WEAPON_EXP_PER_80;
    const intR = Math.ceil(exactR);
    addDungeonPlan(
      "协议空间 武器经验（铳匠们的埋骨冢）",
      intR,
      exactR * 80,
      `武器经验 缺 ${(deducted.netWeaponExp / 10_000).toFixed(1)}万`,
      { icon: "/images/items/item_weapon_expcard_high.png", kind: "protocol" },
    );
  }
  if (deducted.netTcreds > 0) {
    const exactR = deducted.netTcreds / TCREDS_PER_80;
    const intR = Math.ceil(exactR);
    addDungeonPlan(
      "协议空间 钱币收集（金币之祝）",
      intR,
      exactR * 80,
      `折金票 缺 ${(deducted.netTcreds / 10_000).toFixed(1)}万`,
      { icon: "/images/items/item_gold.png", kind: "protocol" },
    );
  }

  for (const row of deducted.materials.dungeon) {
    if (row.net <= 0 || !row.item.dungeon || !row.runs || row.sanity === null) continue;
    addDungeonPlan(
      row.item.dungeon.dungeon,
      row.runs,
      row.sanity,
      `${row.item.name} ×${row.net} (${row.runs}把)`,
      { icon: row.item.icon, kind: "protocol" },
    );
  }

  for (const row of deducted.materials.rare) {
    const bossMeta = row.item.boss;
    if (row.net <= 0 || !bossMeta || !row.runs || row.sanity === null) continue;
    const altRuns = Math.ceil(row.net / bossMeta.altYield);
    addDungeonPlan(
      `${bossMeta.bossStage}（深潜）`,
      row.runs,
      row.sanity,
      `${row.item.name} ×${row.net}（120理智/把，保底 ${bossMeta.yield} 个）`,
      {
        altNote: `或刷 ${bossMeta.altStage}（80理智 × ${altRuns} 把，保底 ${bossMeta.altYield} 个）`,
        icon: row.item.icon,
        kind: "boss",
      },
    );
  }

  const fixedDungeonSanity =
    deducted.netTcreds / TCREDS_PER_SANITY +
    deducted.dungeonMatSanity +
    deducted.bossMatSanity;
  const pureFarmSanity =
    fixedDungeonSanity +
    (deducted.netOpExpEquiv + deducted.netWeaponExp) / EXP_EQUIV_PER_SANITY;
  const dailySanity = Math.max(40, rawDailySanity || DEFAULT_DAILY_SANITY);
  const pureFarmDays = pureFarmSanity / dailySanity;

  let lo = 0;
  let hi = pureFarmDays;
  for (let iter = 0; iter < 45; iter++) {
    const mid = (lo + hi) * 0.5;
    const remOpEquiv = Math.max(
      0,
      deducted.netOpExpEquiv - baseOutput.baseOpExpDaily * mid,
    );
    const remWp = Math.max(0, deducted.netWeaponExp - baseOutput.baseWpExpDaily * mid);
    const neededSanity =
      fixedDungeonSanity + (remOpEquiv + remWp) / EXP_EQUIV_PER_SANITY;
    if (neededSanity <= mid * dailySanity) {
      hi = mid;
    } else {
      lo = mid;
    }
  }
  const withBaseDays = hi;
  const baseCoveredOp = Math.min(
    deducted.netOpExpEquiv,
    baseOutput.baseOpExpDaily * withBaseDays,
  );
  const baseCoveredWp = Math.min(
    deducted.netWeaponExp,
    baseOutput.baseWpExpDaily * withBaseDays,
  );
  const baseSavedSanity = (baseCoveredOp + baseCoveredWp) / EXP_EQUIV_PER_SANITY;
  const daysSaved = Math.max(0, pureFarmDays - withBaseDays);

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
    .sort((a, b) => b.sanity - a.sanity);

  return {
    fixedDungeonSanity,
    pureFarmSanity,
    pureFarmDays,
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
  const { growBaseHoursByKind, eqHoursPerPlotPerDay } = deducted;
  const { currentGrow, currentMfg, maxGrowPlots } = baseOutput;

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
    growDaysByKind.mineral,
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
      alloc.crystal > 0
        ? growBaseHoursByKind.crystal / (alloc.crystal * eqHoursPerPlotPerDay)
        : 0,
      alloc.fungus > 0
        ? growBaseHoursByKind.fungus / (alloc.fungus * eqHoursPerPlotPerDay)
        : 0,
      alloc.mineral > 0
        ? growBaseHoursByKind.mineral / (alloc.mineral * eqHoursPerPlotPerDay)
        : 0,
    );
    if (
      !sameAsCurrent &&
      (!Number.isFinite(growTotalDays) || growTotalDays - recMaxDays >= 1.0)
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
    growTotalDays,
    growMissingPlotKinds,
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
    pureFarmDays: routes.pureFarmDays,
    fixedDungeonSanity: routes.fixedDungeonSanity,
    withBaseDays: routes.withBaseDays,
    baseSavedSanity: routes.baseSavedSanity,
    daysSaved: routes.daysSaved,
    growBaseHoursByKind: deducted.growBaseHoursByKind,
    growDaysByKind: baseRec.growDaysByKind,
    growTotalDays: baseRec.growTotalDays,
    growMissingPlotKinds: baseRec.growMissingPlotKinds,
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
