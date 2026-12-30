import type { OperatorId } from "#lib/domains/operators/operators.gen";
import { ensureWeaponsMeta, type WeaponObtainSource } from "#lib/domains/weapons/catalog";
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
  /** 0 = 基础属性, 1 = 附加属性, 2 = 技能属性 */
  termType: 0 | 1 | 2;
  sortOrder: number;
  /** True when synthesized from foresight data before GemTable registers this term */
  unreleased?: boolean;
}

export interface ForesightOwnerRef {
  id: string;
  name: string;
  portrait: string;
}

export interface EssenceWeapon {
  id: string;
  name: string;
  rarity: number;
  weaponType: number;
  icon: string;
  obtainSource?: WeaponObtainSource;
  /** [primTermId, secTermId, skillTermId] */
  terms: [string, string, string];
  specialtySkill: string;
  signatureFor: OperatorId[];
  recommendedFor: OperatorId[];
  foresight?: boolean;
  foresightOwners?: ForesightOwnerRef[];
}

export interface UnfarmableForesightWeapon {
  id: string;
  name: string;
  rarity: number;
  weaponType: number;
  icon: string;
  obtainSource?: WeaponObtainSource;
  terms: string[];
  specialtySkill: string;
  owners: ForesightOwnerRef[];
}

export interface EnergySpot {
  id: string;
  shortName: string;
  fullName: string;
  region: string;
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
  unfarmableForesightWeapons: Record<string, UnfarmableForesightWeapon>;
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

interface RawForesightEssenceWeapon {
  id: string;
  name: string;
  enName?: string;
  rarity: number;
  weaponType: number;
  icon: string;
  obtainSource?: WeaponObtainSource;
  terms: string[];
  specialtySkill: string;
  farmable: boolean;
  owners: ForesightOwnerRef[];
}

interface RawEssenceCatalog extends Omit<EssenceCatalog, "weapons" | "unfarmableForesightWeapons"> {
  weapons: Record<string, RawEssenceWeapon>;
  foresightWeapons?: Record<string, RawForesightEssenceWeapon>;
}

interface LoadedEssenceCatalog {
  catalog: EssenceCatalog;
  termsByType: EssenceTermsByType;
  weapons: EssenceWeapon[];
  unfarmableForesightWeapons: UnfarmableForesightWeapon[];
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
      obtainSource: meta.obtainSource,
      terms: rawW.terms,
      specialtySkill: rawW.specialtySkill,
      signatureFor: meta.signatureFor,
      recommendedFor: meta.recommendedFor,
    };
  }
  const unfarmableForesightWeapons: Record<string, UnfarmableForesightWeapon> = {};
  for (const [wid, fw] of Object.entries(raw.foresightWeapons ?? {})) {
    if (Object.hasOwn(weapons, wid)) continue;
    if (fw.farmable && fw.terms.length === 3) {
      weapons[wid] = {
        id: fw.id,
        name: fw.name,
        rarity: fw.rarity,
        weaponType: fw.weaponType,
        icon: fw.icon,
        obtainSource: fw.obtainSource,
        terms: [fw.terms[0]!, fw.terms[1]!, fw.terms[2]!],
        specialtySkill: fw.specialtySkill,
        signatureFor: [],
        recommendedFor: [],
        foresight: true,
        foresightOwners: fw.owners,
      };
    } else {
      unfarmableForesightWeapons[wid] = {
        id: fw.id,
        name: fw.name,
        rarity: fw.rarity,
        weaponType: fw.weaponType,
        icon: fw.icon,
        obtainSource: fw.obtainSource,
        terms: fw.terms,
        specialtySkill: fw.specialtySkill,
        owners: fw.owners,
      };
    }
  }
  const catalog: EssenceCatalog = {
    version: raw.version,
    essenceIcon: raw.essenceIcon,
    terms: raw.terms,
    weapons,
    unfarmableForesightWeapons,
    spots: raw.spots,
  };
  const liveTermsList = Object.values(catalog.terms).filter((t) => !t.unreleased);
  const termsByType: EssenceTermsByType = {
    prim: liveTermsList
      .filter((t) => t.termType === 0)
      .sort((a, b) => a.sortOrder - b.sortOrder),
    sec: liveTermsList
      .filter((t) => t.termType === 1)
      .sort((a, b) => a.sortOrder - b.sortOrder),
    skill: liveTermsList
      .filter((t) => t.termType === 2)
      .sort((a, b) => a.sortOrder - b.sortOrder),
  };
  const sortedWeapons = Object.values(catalog.weapons).sort(
    (a, b) =>
      b.rarity - a.rarity ||
      (b.foresight ? 1 : 0) - (a.foresight ? 1 : 0) ||
      b.signatureFor.length - a.signatureFor.length ||
      a.weaponType - b.weaponType ||
      a.name.localeCompare(b.name, "zh-CN"),
  );
  const sortedUnfarmable = Object.values(unfarmableForesightWeapons).sort(
    (a, b) =>
      b.rarity - a.rarity ||
      a.weaponType - b.weaponType ||
      a.name.localeCompare(b.name, "zh-CN"),
  );
  return {
    catalog,
    termsByType,
    weapons: sortedWeapons,
    unfarmableForesightWeapons: sortedUnfarmable,
  };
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

export function getUnfarmableForesightWeapons(): UnfarmableForesightWeapon[] {
  return essenceCatalog.get().unfarmableForesightWeapons;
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

export function hasUnreleasedTerm(termIds: readonly string[]): boolean {
  const terms = getEssenceCatalog().terms;
  return termIds.some((tid) => Object.hasOwn(terms, tid) && terms[tid].unreleased === true);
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
