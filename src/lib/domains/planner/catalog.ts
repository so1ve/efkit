import {
  resolveOperatorId,
  type OperatorId,
  type OperatorSlug,
} from "#lib/domains/operators/operators.gen";
import { compareOperatorsFeaturedFirst } from "#lib/domains/operators/sort";
import {
  ensureWeaponsMeta,
  getOperatorWeaponPrefs,
} from "#lib/domains/weapons/catalog";
import { loadJsonModule } from "#lib/utils/json";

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

export interface PlannerCatalog {
  version: string;
  charLevelUp: [number, number][];
  items: Record<string, CatalogItem>;
  weapons: Record<string, CatalogWeapon>;
  weaponLevelCurves: Record<string, [number, number][]>;
  weaponBreakTemplates: Record<string, Record<string, CostStep>>;
  operators: Record<string, PlannerOperatorCatalog>;
}

let cachedCatalog: PlannerCatalog | null = null;
let cachedOperators: PlannerOperatorCatalog[] | null = null;
let loadPromise: Promise<PlannerCatalog> | null = null;

interface RawPlannerWeapon {
  levelTemplate: string;
  breakTemplate: string;
}

interface RawPlannerCatalog extends Omit<PlannerCatalog, "weapons"> {
  weapons: Record<string, RawPlannerWeapon>;
}

export async function ensurePlannerCatalog(): Promise<PlannerCatalog> {
  if (cachedCatalog) return cachedCatalog;
  if (!loadPromise) {
    loadPromise = Promise.all([
      loadJsonModule<RawPlannerCatalog>(() => import("#lib/data/planner-catalog.json")),
      ensureWeaponsMeta(),
    ])
      .then(([raw, weaponsMeta]) => {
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
            levelTemplate: rawW.levelTemplate,
            breakTemplate: rawW.breakTemplate,
          };
        }
        const hydrated: PlannerCatalog = { ...raw, weapons };
        cachedCatalog = hydrated;
        cachedOperators = Object.values(hydrated.operators).sort(compareOperatorsFeaturedFirst);
        return hydrated;
      })
      .catch((err: unknown) => {
        loadPromise = null;
        throw err;
      });
  }
  return loadPromise;
}

export function isPlannerCatalogLoaded(): boolean {
  return cachedCatalog !== null;
}

export function getPlannerCatalog(): PlannerCatalog {
  if (!cachedCatalog) {
    throw new Error("Planner catalog not loaded. Call ensurePlannerCatalog() first.");
  }
  return cachedCatalog;
}

export function getPlannerOperator(
  idOrName: string | null | undefined,
): PlannerOperatorCatalog | undefined {
  const catalog = getPlannerCatalog();
  const id = resolveOperatorId(idOrName);
  return id ? catalog.operators[id] : undefined;
}

export function getPlannerOperators(): PlannerOperatorCatalog[] {
  if (!cachedOperators) {
    throw new Error("Planner catalog not loaded. Call ensurePlannerCatalog() first.");
  }
  return cachedOperators;
}

export function weaponsForOperator(idOrName: string): CatalogWeapon[] {
  const catalog = getPlannerCatalog();
  const op = getPlannerOperator(idOrName);
  if (!op) return [];
  const recSet = new Set(op.recommendedWeapons);
  const matching = Object.values(catalog.weapons).filter(
    (w) => w.weaponType === op.weaponType,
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

export function hasPlannerWeapon(
  catalog: PlannerCatalog,
  weaponId: unknown,
): weaponId is string {
  return typeof weaponId === "string" && Object.hasOwn(catalog.weapons, weaponId);
}

export function defaultWeaponForOperator(idOrName: string): string {
  if (!cachedCatalog) {
    const id = resolveOperatorId(idOrName);
    const prefs = id ? getOperatorWeaponPrefs(id) : undefined;
    return prefs?.recommended[0] ?? prefs?.default ?? "";
  }
  const catalog = cachedCatalog;
  const op = getPlannerOperator(idOrName);
  if (!op) return "";
  for (const wid of op.recommendedWeapons) {
    if (hasPlannerWeapon(catalog, wid)) return wid;
  }
  const all = weaponsForOperator(idOrName);
  return all[0]?.id ?? "";
}
