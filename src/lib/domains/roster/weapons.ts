import {
  ALL_OPERATOR_IDS,
  defaultWeaponForOperator,
  OPERATOR_META,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import {
  clampStageAndLevel,
  clampWeaponRanks,
  decomposeWeaponRanks,
  weaponRanksForEssencePreset,
  type WeaponEssencePreset,
} from "#lib/domains/operators/progression";
import { getWeaponMeta, isWeaponsMetaLoaded } from "#lib/domains/weapons/catalog";
import { isPlainObject, isSafeRecordKey } from "#lib/utils/json";
import { clampInt } from "#lib/utils/math";

export interface WeaponProgressEntry {
  weaponId: string;
  owned: boolean;
  count: number;
  breakStage: number;
  level: number;
  ranks: [number, number, number];
}

export type WeaponProgressMap = Record<string, WeaponProgressEntry>;

export function isWeaponOwned(
  weaponId: string,
  weapons?: Readonly<WeaponProgressMap>,
): boolean {
  const entry = weaponId ? weapons?.[weaponId] : undefined;
  return Boolean(entry && entry.owned !== false);
}

export function isSafeWeaponKey(value: unknown): value is string {
  if (typeof value !== "string") return false;
  const trimmed = value.trim();
  return trimmed.length > 0 && isSafeRecordKey(trimmed) && !Object.hasOwn(Object.prototype, trimmed);
}

export function weaponSkillCountFor(weaponId: string): number {
  const meta = getWeaponMeta(weaponId);
  return meta && meta.rarity <= 3 ? 2 : 3;
}

export function sanitizeWeaponId(raw: unknown, operatorId?: OperatorId): string {
  if (!isSafeWeaponKey(raw)) return "";
  const id = raw.trim();
  if (!isWeaponsMetaLoaded()) return id;
  const meta = getWeaponMeta(id);
  if (!meta) return "";
  if (operatorId && meta.weaponType !== OPERATOR_META[operatorId].weaponType) {
    return "";
  }
  return meta.id;
}

export function defaultWeaponRanksFor(
  weaponId: string,
  preset: Exclude<WeaponEssencePreset, "custom"> = "flawless",
): [number, number, number] {
  return weaponRanksForEssencePreset(preset, 0, weaponSkillCountFor(weaponId));
}

export function createDefaultWeaponProgress(
  weaponId: string,
  mode: "maxed" | "fresh",
  graduated?: boolean,
): WeaponProgressEntry {
  const skillCount = weaponSkillCountFor(weaponId);
  if (mode === "fresh") {
    return {
      weaponId,
      owned: false,
      count: 0,
      breakStage: 0,
      level: 1,
      ranks: weaponRanksForEssencePreset(graduated ? "flawless" : "none", 0, skillCount),
    };
  }
  return {
    weaponId,
    owned: true,
    count: 1,
    breakStage: 4,
    level: 90,
    ranks: weaponRanksForEssencePreset("flawless", 0, skillCount),
  };
}

export function createDefaultWeaponProgressMap(
  mode: "maxed" | "fresh",
): WeaponProgressMap {
  if (mode === "fresh") return {};
  const out: WeaponProgressMap = {};
  for (const opId of ALL_OPERATOR_IDS) {
    const wid = defaultWeaponForOperator(opId);
    if (wid && !out[wid]) {
      out[wid] = createDefaultWeaponProgress(wid, "maxed");
    }
  }
  return out;
}

export function sanitizeWeaponProgressEntry(
  weaponId: string,
  raw?: Partial<WeaponProgressEntry> | null,
  fallback?: {
    owned?: boolean;
    count?: number;
    breakStage?: number;
    level?: number;
    ranks?: readonly [number, number, number];
  },
): WeaponProgressEntry {
  const owned =
    raw?.owned !== undefined
      ? raw.owned !== false
      : typeof raw?.count === "number"
        ? raw.count > 0
        : (fallback?.owned ?? true);
  const fallbackCount = fallback?.count && fallback.count > 0 ? fallback.count : 1;
  const count = owned ? clampInt(raw?.count, 1, 99, fallbackCount) : 0;
  const defaultBreak = fallback?.breakStage ?? 4;
  const defaultLevel = fallback?.level ?? (defaultBreak === 0 ? 1 : 90);
  const { level, stage: breakStage } = clampStageAndLevel(
    raw?.level,
    raw?.breakStage,
    defaultLevel,
    defaultBreak,
  );
  const skillCount = weaponSkillCountFor(weaponId);
  const defaultRanks = fallback?.ranks ?? defaultWeaponRanksFor(weaponId, "flawless");
  const ranks = clampWeaponRanks(raw?.ranks, defaultRanks);
  if (skillCount === 2) {
    ranks[2] = 1;
  }
  return {
    weaponId,
    owned,
    count,
    breakStage,
    level,
    ranks,
  };
}

export function sanitizeWeaponProgressMap(raw: unknown): WeaponProgressMap {
  if (!isPlainObject(raw)) return {};
  const out: WeaponProgressMap = {};
  for (const [key, val] of Object.entries(raw)) {
    const wid = sanitizeWeaponId(key);
    if (!wid || !isPlainObject(val)) continue;
    out[wid] = sanitizeWeaponProgressEntry(wid, val as Partial<WeaponProgressEntry>);
  }
  return out;
}

export function resolveWeaponProgress(
  weaponId: string,
  weapons?: Readonly<WeaponProgressMap>,
  fallback?: { owned?: boolean; breakStage?: number; level?: number; graduated?: boolean },
): WeaponProgressEntry {
  const existing = weaponId && weapons ? weapons[weaponId] : undefined;
  if (existing) return existing;
  const skillCount = weaponSkillCountFor(weaponId);
  const breakStage = fallback?.breakStage ?? 0;
  const level = fallback?.level ?? (breakStage === 0 ? 1 : 90);
  const preset: Exclude<WeaponEssencePreset, "custom"> = fallback?.graduated
    ? "flawless"
    : breakStage === 0 && level === 1
      ? "none"
      : "flawless";
  return sanitizeWeaponProgressEntry(weaponId, {
    weaponId,
    owned: fallback?.owned ?? false,
    breakStage,
    level,
    ranks: weaponRanksForEssencePreset(preset, 0, skillCount),
  });
}

export function applyWeaponEssenceGraduation(
  entry: WeaponProgressEntry,
  graduated: boolean,
): WeaponProgressEntry {
  const skillCount = weaponSkillCountFor(entry.weaponId);
  const info = decomposeWeaponRanks(entry.ranks, skillCount);
  if (graduated) {
    return {
      ...entry,
      ranks: weaponRanksForEssencePreset("flawless", info.potential, skillCount),
    };
  }
  if (info.essencePreset === "flawless") {
    return {
      ...entry,
      ranks: weaponRanksForEssencePreset("transitional", info.potential, skillCount),
    };
  }
  return entry;
}
