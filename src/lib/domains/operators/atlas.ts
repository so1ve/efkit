import {
  PROFESSION_LABELS,
  type AttrKey,
  type CombatElement,
} from "#lib/domains/combat/catalog";
import { getCombatPresets, type CombatSquadPreset } from "#lib/domains/combat/presets";
import { getShipCatalogOperator, type CatalogOperator } from "#lib/domains/dijiang/catalog";
import { getEssenceCatalog, type EssenceWeapon } from "#lib/domains/essence/catalog";
import {
  getBestSpotForSingleWeapon,
  type EssenceRouteStop,
} from "#lib/domains/essence/route";
import { getPlannerOperator, type PlannerOperatorCatalog } from "#lib/domains/planner/catalog";
import {
  ensureWeaponsMeta,
  getOperatorWeaponPrefs,
  getWeaponMeta,
  type WeaponMeta,
} from "#lib/domains/weapons/catalog";
import { loadJsonModule } from "#lib/utils/json";
import { clampInt } from "#lib/utils/math";
import { registerWasmHotReload } from "#lib/wasm-hmr";
import {
  ALL_OPERATOR_IDS,
  OPERATOR_META,
  type OperatorId,
  type OperatorSlug,
} from "./operators.gen";
import { compareOperatorsFeaturedFirst } from "./sort";

export interface AtlasBaseStats {
  hp: number;
  atk: number;
  str: number;
  agi: number;
  wisd: number;
  will: number;
}

export interface AtlasSubSkillDescRow {
  label: string;
  values: string[];
}

export interface AtlasSubSkill {
  id: string;
  subDescs?: AtlasSubSkillDescRow[];
}

export interface AtlasDualForm {
  name: string;
  desc: string;
}

export interface AtlasSkillEntry {
  name: string;
  icon: string;
  desc: string;
  triggerHint?: string;
  spCost: number;
  ultCost: number;
  cd: number;
  subSkills: AtlasSubSkill[];
  dualForms?: AtlasDualForm[];
}

export interface AtlasTalentTier {
  name: string;
  level: number;
  breakStage: number;
  desc: string;
}

export interface AtlasPotentialTier {
  level: number;
  name: string;
  desc: string;
  ultCostMult?: number;
  comboCdDelta?: number;
}

export interface AtlasOperatorMilestones {
  lv1E0: AtlasBaseStats;
  lv80E3: AtlasBaseStats;
  lv90E4: AtlasBaseStats;
}

interface RawAtlasOperatorDetails {
  mainAttr: AttrKey;
  subAttr: AttrKey;
  milestones: AtlasOperatorMilestones;
  skills: {
    attack: AtlasSkillEntry;
    battle: AtlasSkillEntry;
    combo: AtlasSkillEntry;
    ultimate: AtlasSkillEntry;
  };
  talents: AtlasTalentTier[][];
  potentials: AtlasPotentialTier[];
}

interface RawAtlasWeaponDetails {
  atkAt90: number;
  skillsAtBase: Array<{ name: string; desc: string }>;
}

interface RawAtlasDetailsJson {
  version: string;
  operators: Record<string, RawAtlasOperatorDetails>;
  weapons: Record<string, RawAtlasWeaponDetails>;
}

export interface AtlasOperator extends RawAtlasOperatorDetails {
  id: OperatorId;
  slug: OperatorSlug;
  name: string;
  enName: string;
  portrait: string;
  rarity: number;
  element: CombatElement;
  profession: number;
  weaponType: number;
}

export interface AtlasCatalog {
  version: string;
  operators: Record<string, AtlasOperator>;
  weapons: Record<string, RawAtlasWeaponDetails>;
}

export interface AtlasWeaponEntry {
  weaponId: string;
  weapon: WeaponMeta;
  essenceWeapon?: EssenceWeapon;
  bestStop: EssenceRouteStop | null;
  isPrimaryRecommended: boolean;
  isSignature: boolean;
  atkAt90: number;
  skillDescsAtBase: Array<{ name: string; desc: string }>;
}

export interface OperatorAtlasEntry {
  id: OperatorId;
  op: AtlasOperator;
  shipOp?: CatalogOperator;
  plannerOp?: PlannerOperatorCatalog;
  professionLabel: string;
  comboTriggerRule: string;
  recommendedWeapons: AtlasWeaponEntry[];
  matchingPresets: CombatSquadPreset[];
}

let atlasCache: AtlasCatalog | null = null;
let atlasPromise: Promise<AtlasCatalog> | null = null;
const customStatsCache = new Map<string, AtlasBaseStats>();

export async function ensureAtlasCatalog(): Promise<AtlasCatalog> {
  if (atlasCache) return atlasCache;
  if (!atlasPromise) {
    atlasPromise = Promise.all([
      loadJsonModule<RawAtlasDetailsJson>(() => import("#lib/data/atlas-details.json")),
      ensureWeaponsMeta(),
    ])
      .then(([raw]) => {
        const operators: Record<string, AtlasOperator> = {};
        for (const id of ALL_OPERATOR_IDS) {
          const detail = raw.operators[id];
          if (!detail) continue;
          const meta = OPERATOR_META[id];
          operators[id] = {
            id,
            slug: meta.slug,
            name: meta.name,
            enName: meta.enName,
            portrait: meta.portrait,
            rarity: meta.rarity,
            element: meta.element as CombatElement,
            profession: meta.profession,
            weaponType: meta.weaponType,
            ...detail,
          };
        }
        atlasCache = {
          version: raw.version,
          operators,
          weapons: raw.weapons,
        };
        return atlasCache;
      })
      .catch((err: unknown) => {
        atlasPromise = null;
        throw err;
      });
  }
  return atlasPromise;
}

export function isAtlasCatalogLoaded(): boolean {
  return atlasCache !== null;
}

export function getAtlasCatalog(): AtlasCatalog {
  if (!atlasCache) {
    throw new Error("Atlas catalog not loaded; call ensureAtlasCatalog() first");
  }
  return atlasCache;
}

export function getAllAtlasOperatorIds(): OperatorId[] {
  return [...ALL_OPERATOR_IDS].sort((a, b) =>
    compareOperatorsFeaturedFirst(OPERATOR_META[a], OPERATOR_META[b]),
  );
}

/**
 * Returns zero-WASM precomputed milestone stats for (Lv.1 E0), (Lv.80 E3), or (Lv.90 E4).
 */
export function getAtlasMilestoneStats(
  op: AtlasOperator,
  level: number,
  elite: number,
): AtlasBaseStats | null {
  const lv = clampInt(level, 1, 90, 90);
  const el = clampInt(elite, 0, 4, 4);
  if (lv === 90 && el === 4) return op.milestones.lv90E4;
  if (lv === 80 && el === 3) return op.milestones.lv80E3;
  if (lv === 1 && el === 0) return op.milestones.lv1E0;
  return null;
}

/**
 * Queries Rust's canonical panel solver lazily in the browser for custom non-milestone (level, elite) pairs,
 * avoiding any duplicated stat calculation formula in TypeScript.
 */
export async function computeAtlasBaseStatsAsync(
  op: AtlasOperator,
  level: number,
  elite: number,
): Promise<AtlasBaseStats> {
  const milestone = getAtlasMilestoneStats(op, level, elite);
  if (milestone) return milestone;

  const lv = clampInt(level, 1, 90, 90);
  const el = clampInt(elite, 0, 4, 4);
  const key = `${op.id}:${lv}:${el}`;
  const cached = customStatsCache.get(key);
  if (cached) return cached;

  const slotInput = {
    operatorId: op.id,
    level: lv,
    elite: el,
    potential: 0,
    skillLevels: [1, 1, 1, 1] as [number, number, number, number],
    weaponId: "",
    weaponLevel: 1,
    weaponRanks: [1, 1, 1] as [number, number, number],
    equipIds: ["", "", "", ""] as [string, string, string, string],
    equipForge: 0,
    roleIntent: "auto" as const,
    weaponLocked: false,
    tacticalItemLocked: false,
    prebattlePotionLocked: false,
    equipLocked: [false, false, false, false] as [boolean, boolean, boolean, boolean],
    lockedSuitId: undefined,
    extraAtkPct: 0,
    extraElemDmg: 0,
    extraCritRate: 0,
    extraCritDmg: 0,
    extraUltCharge: 0,
    extraArtsIntensity: 0,
  };

  let resp;
  if (typeof Worker !== "undefined") {
    const { computeCombatPanelsAsync } = await import(
      "#lib/domains/combat/combat-worker-client"
    );
    resp = await computeCombatPanelsAsync([slotInput]);
  } else {
    const client = await import("#lib/domains/combat/client");
    await client.ensureWasmReady();
    resp = client.computeCombatPanelsSync([slotInput]);
  }

  const panel = resp.panels[0];
  if (!resp.ok || !panel) {
    return op.milestones.lv90E4;
  }

  const stats: AtlasBaseStats = {
    hp: panel.baseHp,
    atk: panel.baseOpAtk,
    str: panel.baseAttrs[0],
    agi: panel.baseAttrs[1],
    wisd: panel.baseAttrs[2],
    will: panel.baseAttrs[3],
  };
  customStatsCache.set(key, stats);
  return stats;
}

export function getOperatorAtlasEntry(id: OperatorId): OperatorAtlasEntry | null {
  const atlas = getAtlasCatalog();
  const op = atlas.operators[id];
  if (!op) return null;

  const shipOp = getShipCatalogOperator(id);
  const plannerOp = getPlannerOperator(id);
  const essenceCatalog = getEssenceCatalog();
  const professionLabel =
    shipOp?.profession || PROFESSION_LABELS[op.profession] || "";
  const comboTriggerRule =
    op.skills.combo.triggerHint || "满足队伍附着、异常或破防前置条件后触发。";

  const prefs = getOperatorWeaponPrefs(id);
  const seenWeapons = new Set<string>();
  const orderedWeaponIds: string[] = [];
  for (const wid of prefs?.recommended ?? []) {
    if (wid && getWeaponMeta(wid) && !seenWeapons.has(wid)) {
      seenWeapons.add(wid);
      orderedWeaponIds.push(wid);
    }
  }
  if (prefs?.default && getWeaponMeta(prefs.default) && !seenWeapons.has(prefs.default)) {
    seenWeapons.add(prefs.default);
    orderedWeaponIds.push(prefs.default);
  }

  const recommendedWeapons: AtlasWeaponEntry[] = orderedWeaponIds.map(
    (wid, index) => {
      const weapon = getWeaponMeta(wid)!;
      const atlasWpn = atlas.weapons[wid];
      const essenceWeapon = essenceCatalog.weapons[wid];
      const bestStop = essenceWeapon ? getBestSpotForSingleWeapon(wid) : null;
      const isSignature = Boolean(weapon.signatureFor.includes(id));
      return {
        weaponId: wid,
        weapon,
        essenceWeapon,
        bestStop,
        isPrimaryRecommended: index === 0,
        isSignature,
        atkAt90: atlasWpn?.atkAt90 ?? 0,
        skillDescsAtBase: atlasWpn?.skillsAtBase ?? [],
      };
    },
  );

  const matchingPresets = getCombatPresets()
    .filter((p) => p.members.some((m) => m.operatorId === id))
    .sort((a, b) => {
      const aMain = a.members[0].operatorId === id ? 1 : 0;
      const bMain = b.members[0].operatorId === id ? 1 : 0;
      if (aMain !== bMain) return bMain - aMain;
      if (a.featured !== b.featured) return a.featured ? -1 : 1;
      return 0;
    });

  return {
    id,
    op,
    shipOp,
    plannerOp,
    professionLabel,
    comboTriggerRule,
    recommendedWeapons,
    matchingPresets,
  };
}

if (import.meta.hot) {
  registerWasmHotReload(import.meta.hot, () => {
    customStatsCache.clear();
  });
}
