import type { OperatorId } from "#lib/domains/operators/operators.gen";
import { ensureWeaponsMeta } from "#lib/domains/weapons/catalog";
import {
  createLazyCatalog,
  isPlainObject,
  isSafeRecordKey,
  loadJsonModule,
} from "#lib/utils/json";

export interface EssenceTerm {
  id: string;
  tagId: string;
  name: string;
  /** 0 = 基础属性 (5种), 1 = 附加属性 (12种), 2 = 技能属性 (14种) */
  termType: 0 | 1 | 2;
  sortOrder: number;
}

export interface EssenceWeapon {
  id: string;
  name: string;
  rarity: number;
  weaponType: number;
  icon: string;
  /** [primTermId, secTermId, skillTermId] */
  terms: [string, string, string];
  specialtySkill: string;
  signatureFor: OperatorId[];
  recommendedFor: OperatorId[];
}

export interface EnergySpot {
  id: string;
  shortName: string;
  fullName: string;
  region: "四号谷地" | "武陵";
  stamina: number;
  ticketName: string;
  ticketIcon: string;
  primTerms: string[];
  secTerms: string[];
  skillTerms: string[];
}

export interface EssenceCatalog {
  version: string;
  essenceIcon: string;
  terms: Record<string, EssenceTerm>;
  weapons: Record<string, EssenceWeapon>;
  spots: EnergySpot[];
}

export interface EssenceTermsByType {
  prim: EssenceTerm[];
  sec: EssenceTerm[];
  skill: EssenceTerm[];
}

export interface EssencePlannerState {
  /** Custom selected weaponIds when user manually adds/toggles weapons */
  selectedWeaponIds: string[];
  /** Weapons user already graduated (excluded from active farming recommendations) */
  graduatedWeaponIds: string[];
  mode: "engrave" | "raw";
  initialized: boolean;
}

const DEFAULT_ESSENCE_FALLBACK_WEAPONS = [
  "wpn_lance_0017",
  "wpn_sword_0006",
  "wpn_sword_0021",
] as const;

interface RawEssenceWeapon {
  terms: [string, string, string];
  specialtySkill: string;
}

interface RawEssenceCatalog extends Omit<EssenceCatalog, "weapons"> {
  weapons: Record<string, RawEssenceWeapon>;
}

interface LoadedEssenceCatalog {
  catalog: EssenceCatalog;
  termsByType: EssenceTermsByType;
  weapons: EssenceWeapon[];
}

const essenceCatalog = createLazyCatalog<LoadedEssenceCatalog>(async () => {
  const [raw, weaponsMeta] = await Promise.all([
    loadJsonModule<RawEssenceCatalog>(() => import("#lib/data/essence-catalog.json")),
    ensureWeaponsMeta(),
  ]);
  const weapons: Record<string, EssenceWeapon> = {};
  for (const [wid, rawW] of Object.entries(raw.weapons)) {
    const meta = weaponsMeta.weapons[wid];
    if (!meta) continue;
    weapons[wid] = {
      id: meta.id,
      name: meta.name,
      rarity: meta.rarity,
      weaponType: meta.weaponType,
      icon: meta.icon,
      terms: rawW.terms,
      specialtySkill: rawW.specialtySkill,
      signatureFor: meta.signatureFor,
      recommendedFor: meta.recommendedFor,
    };
  }
  const catalog: EssenceCatalog = { ...raw, weapons };
  const termsList = Object.values(catalog.terms);
  const termsByType: EssenceTermsByType = {
    prim: termsList
      .filter((t) => t.termType === 0)
      .sort((a, b) => a.sortOrder - b.sortOrder),
    sec: termsList
      .filter((t) => t.termType === 1)
      .sort((a, b) => a.sortOrder - b.sortOrder),
    skill: termsList
      .filter((t) => t.termType === 2)
      .sort((a, b) => a.sortOrder - b.sortOrder),
  };
  const sortedWeapons = Object.values(catalog.weapons).sort(
    (a, b) =>
      b.rarity - a.rarity ||
      b.signatureFor.length - a.signatureFor.length ||
      a.weaponType - b.weaponType ||
      a.name.localeCompare(b.name, "zh-CN"),
  );
  return { catalog, termsByType, weapons: sortedWeapons };
}, "Essence catalog not loaded. Call ensureEssenceCatalog() first.");

export async function ensureEssenceCatalog(): Promise<EssenceCatalog> {
  return (await essenceCatalog.ensure()).catalog;
}

export function isEssenceCatalogLoaded(): boolean {
  return essenceCatalog.isLoaded();
}

export function getEssenceCatalog(): EssenceCatalog {
  return essenceCatalog.get().catalog;
}

export function getEssenceTermsByType(): EssenceTermsByType {
  return essenceCatalog.get().termsByType;
}

export function getAllEssenceWeapons(): EssenceWeapon[] {
  return essenceCatalog.get().weapons;
}

export function hasEssenceWeapon(
  catalog: EssenceCatalog,
  weaponId: unknown,
): weaponId is string {
  return typeof weaponId === "string" && Object.hasOwn(catalog.weapons, weaponId);
}

export function getEssenceWeapon(
  catalog: EssenceCatalog,
  weaponId: unknown,
): EssenceWeapon | undefined {
  return hasEssenceWeapon(catalog, weaponId) ? catalog.weapons[weaponId] : undefined;
}

export function termName(termId: string): string {
  const terms = getEssenceCatalog().terms;
  return Object.hasOwn(terms, termId) ? terms[termId].name : termId;
}

export function shortPrimName(termId: string): string {
  return termName(termId).replace(/提升$/, "");
}

function filterValidWeaponIds(list: readonly unknown[]): string[] {
  const catalog = essenceCatalog.peek()?.catalog ?? null;
  const seen = new Set<string>();
  const out: string[] = [];
  for (const item of list) {
    if (typeof item !== "string") continue;
    const id = item.trim();
    if (!isSafeRecordKey(id) || Object.hasOwn(Object.prototype, id) || seen.has(id)) {
      continue;
    }
    if (catalog && !hasEssenceWeapon(catalog, id)) continue;
    seen.add(id);
    out.push(id);
  }
  return out;
}

export function defaultEssenceState(
  fallbackWeaponIds?: readonly string[],
): EssencePlannerState {
  const preferred =
    fallbackWeaponIds && fallbackWeaponIds.length > 0
      ? filterValidWeaponIds(fallbackWeaponIds)
      : [];
  const selected =
    preferred.length > 0
      ? preferred
      : filterValidWeaponIds(DEFAULT_ESSENCE_FALLBACK_WEAPONS);
  return {
    selectedWeaponIds: selected,
    graduatedWeaponIds: [],
    mode: "engrave",
    initialized: false,
  };
}

export function sanitizeEssenceState(raw: unknown): EssencePlannerState {
  if (!isPlainObject(raw) || !Array.isArray(raw.selectedWeaponIds)) {
    return defaultEssenceState();
  }
  return {
    selectedWeaponIds: filterValidWeaponIds(raw.selectedWeaponIds),
    graduatedWeaponIds: Array.isArray(raw.graduatedWeaponIds)
      ? filterValidWeaponIds(raw.graduatedWeaponIds)
      : [],
    mode: raw.mode === "raw" ? "raw" : "engrave",
    initialized: raw.initialized !== false,
  };
}
