/**
 * MaaEnd (`maaend.essence_inventory`) EssenceInventory.json parser and graduation projector.
 * Matches flawless gold 3-term essences against EFKit's weapon essence catalog.
 */

import {
  hasEssenceWeapon,
  sanitizeEssenceState,
  type EssenceCatalog,
  type EssencePlannerState,
  type EssenceTerm,
  type EssenceWeapon,
} from "#lib/domains/essence/catalog";
import {
  applyWeaponEssenceGraduation,
  createDefaultWeaponProgress,
  sanitizeWeaponId,
  type WeaponProgressMap,
} from "#lib/domains/roster/weapons";
import { isPlainObject } from "#lib/utils/json";
import { clampInt } from "#lib/utils/math";

const ATTR_LEVEL_SCORE = [0, 0, 1, 3, 7, 15, 30] as const;
const SKILL_LEVEL_SCORE = [0, 0, 4, 14] as const;

export interface MaaEndMatchedWeapon {
  weaponId: string;
  name: string;
  rarity: number;
  weaponType: number;
  icon: string;
  terms: [string, string, string];
  termNames: [string, string, string];
  specialtySkill: string;
  matchCount: number;
  bestScore: number;
  bestLevels: [number, number, number];
  owned: boolean;
  alreadyGraduated: boolean;
}

export interface MaaEndEssencePreview {
  version: number;
  updatedAt: string | null;
  accountId: string | null;
  coverageComplete: boolean | null;
  totalItemCount: number;
  flawlessGoldCount: number;
  skippedNonGoldCount: number;
  skippedInvalidCount: number;
  unmatchedGoldCount: number;
  matchedWeapons: MaaEndMatchedWeapon[];
  newlyGraduableWeaponIds: string[];
  ownedNewlyGraduableWeaponIds: string[];
}

export function isMaaEndEssenceInventory(raw: unknown): boolean {
  return (
    isPlainObject(raw) &&
    raw.format === "maaend.essence_inventory" &&
    Array.isArray(raw.items)
  );
}

function readOptionalString(value: unknown): string | null {
  return typeof value === "string" && value.trim() ? value.trim() : null;
}

function scoreEssenceLevels(levels: readonly [number, number, number]): number {
  const p = clampInt(levels[0], 1, 6, 1);
  const s = clampInt(levels[1], 1, 6, 1);
  const k = clampInt(levels[2], 1, 3, 1);
  return ATTR_LEVEL_SCORE[p]! + ATTR_LEVEL_SCORE[s]! + SKILL_LEVEL_SCORE[k]!;
}

function buildTermLookup(catalog: EssenceCatalog): Map<string, EssenceTerm> {
  const map = new Map<string, EssenceTerm>();
  for (const term of Object.values(catalog.terms)) {
    map.set(term.id, term);
    map.set(term.tagId, term);
    map.set(term.name, term);
  }
  return map;
}

function buildWeaponComboIndex(catalog: EssenceCatalog): Map<string, EssenceWeapon[]> {
  const index = new Map<string, EssenceWeapon[]>();
  for (const weapon of Object.values(catalog.weapons)) {
    const key = `${weapon.terms[0]}|${weapon.terms[1]}|${weapon.terms[2]}`;
    const list = index.get(key);
    if (list) list.push(weapon);
    else index.set(key, [weapon]);
  }
  return index;
}

export function parseMaaEndEssenceInventory(
  raw: unknown,
  catalog: EssenceCatalog,
  currentGraduatedIds: readonly string[],
  ownedWeaponIds: ReadonlySet<string>,
): MaaEndEssencePreview {
  if (!isMaaEndEssenceInventory(raw)) {
    throw new Error("未识别为 MaaEnd 基质库存文件（缺少 maaend.essence_inventory 标识）");
  }
  const doc = raw as Record<string, unknown>;
  const items = doc.items as unknown[];
  const version = typeof doc.version === "number" && Number.isFinite(doc.version) ? doc.version : 1;
  const updatedAt = readOptionalString(doc.updated_at ?? doc.updatedAt);
  const accountId = readOptionalString(doc.account_id ?? doc.accountId);
  const rawCoverage = doc.coverage_complete ?? doc.coverageComplete;
  const coverageComplete = typeof rawCoverage === "boolean" ? rawCoverage : null;

  const termLookup = buildTermLookup(catalog);
  const comboIndex = buildWeaponComboIndex(catalog);
  const graduatedSet = new Set(currentGraduatedIds);

  let flawlessGoldCount = 0;
  let skippedNonGoldCount = 0;
  let skippedInvalidCount = 0;
  let unmatchedGoldCount = 0;

  const matchedMap = new Map<
    string,
    {
      weapon: EssenceWeapon;
      matchCount: number;
      bestScore: number;
      bestLevels: [number, number, number];
    }
  >();

  for (const rawItem of items) {
    if (!isPlainObject(rawItem)) {
      skippedInvalidCount++;
      continue;
    }
    const quality = typeof rawItem.quality === "string" ? rawItem.quality.trim().toLowerCase() : "";
    if (quality !== "flawless_gold") {
      skippedNonGoldCount++;
      continue;
    }
    const rawSkills = Array.isArray(rawItem.skills) ? rawItem.skills : null;
    if (!rawSkills || rawSkills.length !== 3) {
      skippedInvalidCount++;
      continue;
    }

    let primId = "";
    let secId = "";
    let skillId = "";
    let primLv = 1;
    let secLv = 1;
    let skillLv = 1;
    let valid = true;

    for (const sk of rawSkills) {
      if (!isPlainObject(sk) || typeof sk.id !== "string") {
        valid = false;
        break;
      }
      const term = termLookup.get(sk.id.trim());
      if (!term) {
        valid = false;
        break;
      }
      if (term.termType === 0) {
        if (primId) {
          valid = false;
          break;
        }
        primId = term.id;
        primLv = clampInt(sk.level, 1, 6, 1);
      } else if (term.termType === 1) {
        if (secId) {
          valid = false;
          break;
        }
        secId = term.id;
        secLv = clampInt(sk.level, 1, 6, 1);
      } else {
        if (skillId) {
          valid = false;
          break;
        }
        skillId = term.id;
        skillLv = clampInt(sk.level, 1, 3, 1);
      }
    }

    if (!valid || !primId || !secId || !skillId) {
      skippedInvalidCount++;
      continue;
    }

    flawlessGoldCount++;
    const levels: [number, number, number] = [primLv, secLv, skillLv];
    const score = scoreEssenceLevels(levels);
    const matchingWeapons = comboIndex.get(`${primId}|${secId}|${skillId}`);
    if (!matchingWeapons || matchingWeapons.length === 0) {
      unmatchedGoldCount++;
      continue;
    }

    for (const weapon of matchingWeapons) {
      const prev = matchedMap.get(weapon.id);
      if (!prev) {
        matchedMap.set(weapon.id, {
          weapon,
          matchCount: 1,
          bestScore: score,
          bestLevels: levels,
        });
      } else {
        prev.matchCount++;
        if (score > prev.bestScore) {
          prev.bestScore = score;
          prev.bestLevels = levels;
        }
      }
    }
  }

  const matchedWeapons: MaaEndMatchedWeapon[] = [...matchedMap.values()]
    .map(({ weapon, matchCount, bestScore, bestLevels }) => ({
      weaponId: weapon.id,
      name: weapon.name,
      rarity: weapon.rarity,
      weaponType: weapon.weaponType,
      icon: weapon.icon,
      terms: weapon.terms,
      termNames: [
        catalog.terms[weapon.terms[0]]?.name ?? weapon.terms[0],
        catalog.terms[weapon.terms[1]]?.name ?? weapon.terms[1],
        catalog.terms[weapon.terms[2]]?.name ?? weapon.terms[2],
      ] as [string, string, string],
      specialtySkill: weapon.specialtySkill,
      matchCount,
      bestScore,
      bestLevels,
      owned: ownedWeaponIds.has(weapon.id),
      alreadyGraduated: graduatedSet.has(weapon.id),
    }))
    .sort((a, b) => {
      const aNew = a.alreadyGraduated ? 1 : 0;
      const bNew = b.alreadyGraduated ? 1 : 0;
      if (aNew !== bNew) return aNew - bNew;
      if (a.owned !== b.owned) return a.owned ? -1 : 1;
      if (a.rarity !== b.rarity) return b.rarity - a.rarity;
      if (a.bestScore !== b.bestScore) return b.bestScore - a.bestScore;
      return a.name.localeCompare(b.name, "zh-CN");
    });

  const newlyGraduableWeaponIds = matchedWeapons
    .filter((w) => !w.alreadyGraduated)
    .map((w) => w.weaponId);
  const ownedNewlyGraduableWeaponIds = matchedWeapons
    .filter((w) => !w.alreadyGraduated && w.owned)
    .map((w) => w.weaponId);

  return {
    version,
    updatedAt,
    accountId,
    coverageComplete,
    totalItemCount: items.length,
    flawlessGoldCount,
    skippedNonGoldCount,
    skippedInvalidCount,
    unmatchedGoldCount,
    matchedWeapons,
    newlyGraduableWeaponIds,
    ownedNewlyGraduableWeaponIds,
  };
}

export interface MaaEndGraduationTarget {
  essence: EssencePlannerState;
  weapons: WeaponProgressMap;
}

export function applyMaaEndGraduationToSnapshot<T extends MaaEndGraduationTarget>(
  current: T,
  weaponIds: readonly string[],
  catalog: EssenceCatalog,
  syncWeaponRanks = true,
): {
  snapshot: Omit<T, keyof MaaEndGraduationTarget> & MaaEndGraduationTarget;
  addedCount: number;
  summary: string;
} {
  const validIds = [...new Set(weaponIds)].filter((id) => hasEssenceWeapon(catalog, id));
  const prevGrad = new Set(current.essence.graduatedWeaponIds);
  let addedCount = 0;
  for (const id of validIds) {
    if (!prevGrad.has(id)) {
      prevGrad.add(id);
      addedCount++;
    }
  }

  const nextEssence = sanitizeEssenceState({
    ...current.essence,
    graduatedWeaponIds: [...prevGrad],
  });

  const nextWeapons: WeaponProgressMap = { ...current.weapons };
  if (syncWeaponRanks) {
    for (const id of validIds) {
      const wid = sanitizeWeaponId(id);
      if (!wid) continue;
      const base = nextWeapons[wid] ?? createDefaultWeaponProgress(wid, "fresh", true);
      nextWeapons[wid] = applyWeaponEssenceGraduation(base, true);
    }
  }

  const summary =
    addedCount > 0
      ? `已将 ${addedCount} 把武器标为基质已毕业`
      : validIds.length > 0
        ? `选中的 ${validIds.length} 把武器均已处于毕业状态`
        : "未选择需要标记毕业的武器";

  return {
    snapshot: {
      ...current,
      essence: nextEssence,
      weapons: nextWeapons,
    },
    addedCount,
    summary,
  };
}
