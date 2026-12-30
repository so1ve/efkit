import {
  resolveOperatorId,
  type OperatorId,
  type OperatorSlug,
} from "#lib/domains/operators/operators.gen";
import { compareOperatorsFeaturedFirst } from "#lib/domains/operators/sort";
import { ensureWeaponsMeta, type WeaponObtainSource } from "#lib/domains/weapons/catalog";
import { createLazyCatalog, loadJsonModule } from "#lib/utils/json";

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
  unreleased?: boolean;
}

export interface CatalogWeapon {
  id: string;
  name: string;
  rarity: number;
  weaponType: number;
  icon: string;
  obtainSource: WeaponObtainSource;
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
  type: string;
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

export interface ForesightOperatorStage {
  combatExp: number;
  cognitiveExp: number;
  upGold: number;
  skillGold: number;
  gold: number;
  items: [string, number][];
}

export interface ForesightWeaponStage {
  weaponExp: number;
  gold: number;
  items: [string, number][];
}

export interface ForesightOperatorCatalog {
  id: string;
  name: string;
  enName: string;
  portrait: string;
  rarity: number;
  element: string;
  profession: number;
  weaponIds: string[];
  stages: Record<string, ForesightOperatorStage>;
}

export interface ForesightWeaponCatalog {
  id: string;
  name: string;
  enName: string;
  rarity: number;
  weaponType: number;
  icon: string;
  obtainSource?: WeaponObtainSource;
  stages: Record<string, ForesightWeaponStage>;
}

export interface PlannerForesightCatalog {
  operators: Record<string, ForesightOperatorCatalog>;
  weapons: Record<string, ForesightWeaponCatalog>;
}

export interface PlannerCatalog {
  version: string;
  charLevelUp: [number, number][];
  items: Record<string, CatalogItem>;
  weapons: Record<string, CatalogWeapon>;
  weaponLevelCurves: Record<string, [number, number][]>;
  weaponBreakTemplates: Record<string, Record<string, CostStep>>;
  operators: Record<string, PlannerOperatorCatalog>;
  foresight: PlannerForesightCatalog;
}

interface RawPlannerWeapon {
  levelTemplate: string;
  breakTemplate: string;
}

interface RawPlannerCatalog extends Omit<PlannerCatalog, "weapons" | "foresight"> {
  weapons: Record<string, RawPlannerWeapon>;
  foresight?: PlannerForesightCatalog;
}

let cachedOperators: PlannerOperatorCatalog[] | null = null;
let cachedForesightOperators: ForesightOperatorCatalog[] | null = null;

const plannerCatalog = createLazyCatalog<PlannerCatalog>(async () => {
  const [raw, weaponsMeta] = await Promise.all([
    loadJsonModule<RawPlannerCatalog>(() => import("#lib/data/planner-catalog.json")),
    ensureWeaponsMeta(),
  ]);
  const weapons: Record<string, CatalogWeapon> = {};
  for (const [wid, rawW] of Object.entries(raw.weapons)) {
    const meta = weaponsMeta.weapons[wid];
    if (!meta) continue;
    weapons[wid] = {
      id: meta.id,
      name: meta.name,
      rarity: meta.rarity,
      weaponType: meta.weaponType,
      icon: meta.icon,
      obtainSource: meta.obtainSource,
      levelTemplate: rawW.levelTemplate,
      breakTemplate: rawW.breakTemplate,
    };
  }
  const foresight: PlannerForesightCatalog = {
    operators: raw.foresight?.operators ?? {},
    weapons: raw.foresight?.weapons ?? {},
  };
  const hydrated: PlannerCatalog = { ...raw, weapons, foresight };
  cachedOperators = Object.values(hydrated.operators).sort(compareOperatorsFeaturedFirst);
  cachedForesightOperators = Object.values(foresight.operators).sort(
    (a, b) => b.rarity - a.rarity || a.id.localeCompare(b.id),
  );
  return hydrated;
}, "Planner catalog not loaded. Call ensurePlannerCatalog() first.");

export function ensurePlannerCatalog(): Promise<PlannerCatalog> {
  return plannerCatalog.ensure();
}

export function isPlannerCatalogLoaded(): boolean {
  return plannerCatalog.isLoaded();
}

export function getPlannerCatalog(): PlannerCatalog {
  return plannerCatalog.get();
}

export function getPlannerOperator(
  idOrName: string | null | undefined,
): PlannerOperatorCatalog | undefined {
  const catalog = getPlannerCatalog();
  const id = resolveOperatorId(idOrName);
  return id ? catalog.operators[id] : undefined;
}

export function getPlannerOperators(): PlannerOperatorCatalog[] {
  const catalog = plannerCatalog.get();
  if (!cachedOperators) {
    cachedOperators = Object.values(catalog.operators).sort(compareOperatorsFeaturedFirst);
  }
  return cachedOperators;
}

export function weaponsForOperator(idOrName: string): CatalogWeapon[] {
  const catalog = getPlannerCatalog();
  const op = getPlannerOperator(idOrName);
  if (!op) return [];
  const matching = Object.values(catalog.weapons).filter(
    (w) => w.weaponType === op.weaponType,
  );
  return matching.sort((a, b) => {
    const aRec = op.recommendedWeapons.indexOf(a.id);
    const bRec = op.recommendedWeapons.indexOf(b.id);
    if (aRec !== -1 && bRec !== -1) return aRec - bRec;
    if (aRec !== -1) return -1;
    if (bRec !== -1) return 1;
    return b.rarity - a.rarity || a.name.localeCompare(b.name, "zh-CN");
  });
}

export function hasPlannerWeapon(
  catalog: PlannerCatalog,
  weaponId: unknown,
): weaponId is string {
  return typeof weaponId === "string" && Object.hasOwn(catalog.weapons, weaponId);
}

export function hasForesightOperator(
  catalog: PlannerCatalog,
  charId: unknown,
): charId is string {
  return (
    typeof charId === "string" && Object.hasOwn(catalog.foresight.operators, charId)
  );
}

export function hasForesightWeapon(
  catalog: PlannerCatalog,
  weaponId: unknown,
): weaponId is string {
  return (
    typeof weaponId === "string" && Object.hasOwn(catalog.foresight.weapons, weaponId)
  );
}

export function getForesightOperators(): ForesightOperatorCatalog[] {
  const catalog = plannerCatalog.get();
  if (!cachedForesightOperators) {
    cachedForesightOperators = Object.values(catalog.foresight.operators).sort(
      (a, b) => b.rarity - a.rarity || a.id.localeCompare(b.id),
    );
  }
  return cachedForesightOperators;
}

export function getForesightOperator(
  charId: unknown,
): ForesightOperatorCatalog | undefined {
  const catalog = getPlannerCatalog();
  return hasForesightOperator(catalog, charId)
    ? catalog.foresight.operators[charId]
    : undefined;
}

export function getForesightWeapon(
  weaponId: unknown,
): ForesightWeaponCatalog | undefined {
  const catalog = getPlannerCatalog();
  return hasForesightWeapon(catalog, weaponId)
    ? catalog.foresight.weapons[weaponId]
    : undefined;
}

