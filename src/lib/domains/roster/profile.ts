import { getCombatCatalog, isCombatCatalogLoaded } from "#lib/domains/combat/catalog";
import type { CombatRosterEntry, CombatWeaponEntry } from "#lib/domains/combat/types";
import {
  getShipCatalogOperator,
  isShipCatalogLoaded,
  maxSkillNodesFor,
  type CatalogOperator,
} from "#lib/domains/dijiang/catalog";
import type { RosterSolverEntry } from "#lib/domains/dijiang/types";
import {
  ALL_OPERATOR_IDS,
  defaultWeaponForOperator,
  OPERATOR_ID,
  OPERATOR_META,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import {
  clampEquipForge,
  clampPotential,
  clampSkillsForElite,
  clampStageAndLevel,
  ELITE_MAX_LEVEL,
  type EquipForgeLevel,
  type OperatorPotential,
} from "#lib/domains/operators/progression";
import { isPlainObject, isSafeRecordKey } from "#lib/utils/json";
import { clampInt } from "#lib/utils/math";
import {
  defaultWeaponRanksFor,
  resolveWeaponProgress,
  sanitizeWeaponId,
  type WeaponProgressEntry,
  type WeaponProgressMap,
} from "./weapons";

export interface OperatorProfileEntry {
  id: OperatorId;
  name: string;
  owned: boolean;
  elite: number;
  level: number;
  potential: OperatorPotential;
  skills: [number, number, number, number];
  weaponId: string;
  equipIds?: [string, string, string, string];
  equipForge: EquipForgeLevel;
  latestSpaceshipSkillNodes?: string[];
}

export type ProfileRosterMap = Record<OperatorId, OperatorProfileEntry>;

export interface ResolvedOperatorBuild {
  entry: OperatorProfileEntry;
  weaponId: string;
  hasExplicitWeapon: boolean;
  weaponOwned: boolean;
  weapon: WeaponProgressEntry;
  equipIds: [string, string, string, string] | null;
  equipForge: EquipForgeLevel;
}

export interface SanitizeProfileEntryOptions {
  shipOperator?: CatalogOperator;
}

const EQUIP_SLOT_PARTS = [0, 1, 2, 2] as const;

export function sanitizeEquipIds(
  raw: unknown,
): [string, string, string, string] | undefined {
  if (!Array.isArray(raw) || raw.length !== 4) return undefined;
  const catalog = isCombatCatalogLoaded() ? getCombatCatalog() : null;
  const out: [string, string, string, string] = ["", "", "", ""];
  let any = false;
  for (let i = 0; i < 4; i++) {
    const val = raw[i];
    if (typeof val !== "string") continue;
    const trimmed = val.trim();
    if (!trimmed || !isSafeRecordKey(trimmed) || Object.hasOwn(Object.prototype, trimmed)) {
      continue;
    }
    if (catalog) {
      const eq = catalog.t4Equips.find((e) => e.id === trimmed);
      if (!eq || eq.part !== EQUIP_SLOT_PARTS[i]) continue;
    }
    out[i] = trimmed;
    any = true;
  }
  return any ? out : undefined;
}

export function sanitizeProfileEntry(
  raw: Partial<OperatorProfileEntry> & { id: OperatorId },
  options?: SanitizeProfileEntryOptions,
): OperatorProfileEntry {
  const id = raw.id;
  const name = OPERATOR_META[id].name;

  const rawEliteFallback = clampInt(raw.elite, 0, 4, 0);
  const defaultLevel = ELITE_MAX_LEVEL[rawEliteFallback];
  const { level, stage: elite } = clampStageAndLevel(
    raw.level,
    raw.elite,
    defaultLevel,
    rawEliteFallback,
  );

  const potential = clampPotential(raw.potential, 0);
  const skills = clampSkillsForElite(raw.skills, elite);
  const weaponId = sanitizeWeaponId(raw.weaponId, id);
  const equipIds = sanitizeEquipIds(raw.equipIds);
  const equipForge = clampEquipForge(raw.equipForge, 3);

  const shipOp =
    options?.shipOperator ?? (isShipCatalogLoaded() ? getShipCatalogOperator(id) : undefined);

  let latestSpaceshipSkillNodes: string[] | undefined;
  if (Array.isArray(raw.latestSpaceshipSkillNodes)) {
    const seen = new Set<string>();
    const filtered: string[] = [];
    for (const sid of raw.latestSpaceshipSkillNodes) {
      if (typeof sid !== "string" || !sid || seen.has(sid)) continue;
      if (shipOp && !shipOp.skills.some((s) => s.skillId === sid && s.unlock <= elite)) {
        continue;
      }
      seen.add(sid);
      filtered.push(sid);
    }
    latestSpaceshipSkillNodes = filtered;
  } else if (options?.shipOperator) {
    latestSpaceshipSkillNodes = maxSkillNodesFor(options.shipOperator, elite);
  }

  return {
    id,
    name,
    owned: raw.owned !== false,
    elite,
    level,
    potential,
    skills,
    weaponId,
    ...(equipIds ? { equipIds } : {}),
    equipForge,
    ...(latestSpaceshipSkillNodes !== undefined ? { latestSpaceshipSkillNodes } : {}),
  };
}

export function createDefaultProfileRoster(
  mode: "maxed" | "fresh" = "maxed",
): ProfileRosterMap {
  const out = {} as ProfileRosterMap;
  for (const id of ALL_OPERATOR_IDS) {
    if (mode === "fresh") {
      out[id] = sanitizeProfileEntry({
        id,
        owned: id === OPERATOR_ID.endministrator,
        elite: 0,
        level: 1,
        potential: 0,
        skills: [1, 1, 1, 1],
        weaponId: "",
        equipForge: 0,
      });
    } else {
      out[id] = sanitizeProfileEntry({
        id,
        owned: true,
        elite: 4,
        level: 90,
        potential: 0,
        skills: [12, 12, 12, 12],
        weaponId: defaultWeaponForOperator(id),
        equipForge: 3,
      });
    }
  }
  return out;
}

export function sanitizeProfileRoster(raw: unknown): ProfileRosterMap {
  const base = createDefaultProfileRoster("maxed");
  if (!isPlainObject(raw)) {
    return base;
  }

  const normalizedById = new Map<OperatorId, Partial<OperatorProfileEntry>>();
  for (const [key, val] of Object.entries(raw)) {
    if (!isPlainObject(val)) continue;
    const rec = val as Partial<OperatorProfileEntry>;
    const id =
      resolveOperatorId(typeof rec.id === "string" ? rec.id : undefined) ??
      resolveOperatorId(key) ??
      resolveOperatorId(typeof rec.name === "string" ? rec.name : undefined);
    if (!id) continue;
    if (key === id || !normalizedById.has(id)) {
      normalizedById.set(id, rec);
    }
  }

  const out = {} as ProfileRosterMap;
  for (const id of ALL_OPERATOR_IDS) {
    const saved = normalizedById.get(id);
    out[id] = saved ? sanitizeProfileEntry({ ...saved, id }) : base[id];
  }
  return out;
}

export function resolveOperatorBuild(
  entry: OperatorProfileEntry,
  weapons?: Readonly<WeaponProgressMap>,
  graduatedWeaponIds?: readonly string[],
): ResolvedOperatorBuild {
  const hasExplicitWeapon = Boolean(entry.weaponId);
  const weaponId = entry.weaponId || defaultWeaponForOperator(entry.id);
  const isGraduated = graduatedWeaponIds?.includes(weaponId) ?? false;
  const savedWeapon = weaponId && weapons ? weapons[weaponId] : undefined;
  const weapon = savedWeapon
    ? savedWeapon
    : resolveWeaponProgress(weaponId, weapons, {
        owned: false,
        breakStage: hasExplicitWeapon && entry.owned ? entry.elite : 0,
        level: hasExplicitWeapon && entry.owned ? entry.level : 1,
        graduated: isGraduated,
      });
  return {
    entry,
    weaponId,
    hasExplicitWeapon,
    weaponOwned: weapon.owned,
    weapon,
    equipIds: entry.equipIds ?? null,
    equipForge: entry.equipForge,
  };
}

export function projectProfileToCombatRoster(
  roster: Readonly<ProfileRosterMap>,
  weapons?: Readonly<WeaponProgressMap>,
  graduatedWeaponIds?: readonly string[],
): Record<OperatorId, CombatRosterEntry> {
  const out = {} as Record<OperatorId, CombatRosterEntry>;
  for (const id of ALL_OPERATOR_IDS) {
    const entry = roster[id];
    const built = resolveOperatorBuild(entry, weapons, graduatedWeaponIds);
    out[id] = {
      owned: entry.owned,
      elite: entry.elite,
      level: entry.level,
      potential: entry.potential,
      skills: entry.skills,
      weaponId: entry.weaponId,
      weaponLevel: built.weapon.level,
      weaponRanks: built.weapon.ranks,
      ...(built.equipIds ? { equipIds: built.equipIds } : {}),
      equipForge: built.equipForge,
    };
  }
  return out;
}

export function projectWeaponsToCombatMap(
  weapons: Readonly<WeaponProgressMap>,
): Record<string, CombatWeaponEntry> {
  const out: Record<string, CombatWeaponEntry> = {};
  for (const [weaponId, entry] of Object.entries(weapons)) {
    if (!entry) continue;
    out[weaponId] = {
      owned: entry.owned,
      count: entry.owned ? Math.max(1, entry.count || 1) : 0,
      level: entry.level,
      ranks: entry.ranks,
    };
  }
  return out;
}

/**
 * Detects a legacy pre-armory factory-default roster (all operators maxed at E4 Lv.90 M3
 * with empty `weaponId` and zero saved weapons) so it is not misclassified as personal data.
 */
export function isLegacyUntouchedMaxedRoster(
  roster: Readonly<ProfileRosterMap>,
  weapons: Readonly<WeaponProgressMap>,
): boolean {
  if (Object.keys(weapons).length > 0) return false;
  for (const id of ALL_OPERATOR_IDS) {
    const entry = roster[id];
    if (!entry) return false;
    if (
      !entry.owned ||
      entry.elite !== 4 ||
      entry.level !== 90 ||
      entry.potential !== 0 ||
      entry.equipForge !== 3 ||
      entry.weaponId !== "" ||
      Boolean(entry.equipIds) ||
      entry.skills.some((lv) => lv !== 12)
    ) {
      return false;
    }
  }
  return true;
}

/**
 * Returns true when the user's roster or weapon armory diverges from the
 * untouched factory "maxed" baseline (e.g. after Skland sync or manual edits).
 */
export function hasPersonalRosterData(
  roster: Readonly<ProfileRosterMap>,
  weapons: Readonly<WeaponProgressMap>,
): boolean {
  if (isLegacyUntouchedMaxedRoster(roster, weapons)) {
    return false;
  }

  const defaultWeaponIds = new Set<string>();
  for (const id of ALL_OPERATOR_IDS) {
    const defaultWpn = defaultWeaponForOperator(id);
    if (defaultWpn) defaultWeaponIds.add(defaultWpn);
    const entry = roster[id];
    if (!entry) continue;
    if (
      !entry.owned ||
      entry.elite !== 4 ||
      entry.level !== 90 ||
      entry.potential !== 0 ||
      entry.equipForge !== 3 ||
      entry.weaponId !== defaultWpn ||
      Boolean(entry.equipIds) ||
      entry.skills.some((lv) => lv !== 12)
    ) {
      return true;
    }
  }

  for (const [weaponId, w] of Object.entries(weapons)) {
    if (!w) continue;
    const isDefault = defaultWeaponIds.has(weaponId);
    if (!isDefault) {
      if (w.owned) return true;
      continue;
    }
    const baseRanks = defaultWeaponRanksFor(weaponId, "flawless");
    if (
      !w.owned ||
      w.count > 1 ||
      w.breakStage !== 4 ||
      w.level !== 90 ||
      w.ranks[0] !== baseRanks[0] ||
      w.ranks[1] !== baseRanks[1] ||
      w.ranks[2] !== baseRanks[2]
    ) {
      return true;
    }
  }

  return false;
}

export function profileRosterToSolverEntries(
  roster: ProfileRosterMap,
  shipCatalog: readonly CatalogOperator[],
): RosterSolverEntry[] {
  const out: RosterSolverEntry[] = [];
  for (const catOp of shipCatalog) {
    const entry = roster[catOp.id];
    if (!entry || !entry.owned) continue;
    const nodes = Array.isArray(entry.latestSpaceshipSkillNodes)
      ? entry.latestSpaceshipSkillNodes.filter((sid) =>
          catOp.skills.some((s) => s.skillId === sid && s.unlock <= entry.elite),
        )
      : maxSkillNodesFor(catOp, entry.elite);
    out.push({
      id: catOp.id,
      name: catOp.name,
      elite: entry.elite,
      latestSpaceshipSkillNodes: nodes,
    });
  }
  return out;
}

export function mergeSolverEntriesIntoProfile(
  prev: ProfileRosterMap,
  entries: readonly RosterSolverEntry[],
  shipCatalog?: readonly CatalogOperator[],
): ProfileRosterMap {
  const byId = new Map<OperatorId, RosterSolverEntry>();
  for (const entry of entries) {
    const id = resolveOperatorId(entry.id) ?? resolveOperatorId(entry.name);
    if (id) byId.set(id, entry);
  }

  const shipById = shipCatalog
    ? new Map<OperatorId, CatalogOperator>(shipCatalog.map((op) => [op.id, op]))
    : null;

  const targetIds: readonly OperatorId[] = shipCatalog
    ? shipCatalog.map((op) => op.id)
    : ALL_OPERATOR_IDS.filter((id) => id !== OPERATOR_ID.endministrator);

  const next: ProfileRosterMap = { ...prev };
  for (const id of targetIds) {
    const cur = prev[id];
    const incoming = byId.get(id);
    if (incoming) {
      const clampedElite = clampInt(incoming.elite, 0, 4, 4);
      const nextLv =
        cur && cur.elite === clampedElite ? cur.level : ELITE_MAX_LEVEL[clampedElite];
      next[id] = sanitizeProfileEntry(
        {
          ...cur,
          id,
          owned: true,
          elite: clampedElite,
          level: nextLv,
          latestSpaceshipSkillNodes: incoming.latestSpaceshipSkillNodes,
        },
        { shipOperator: shipById?.get(id) },
      );
    } else if (cur) {
      next[id] = { ...cur, owned: false };
    }
  }

  if (!shipCatalog) {
    const endminIncoming = byId.get(OPERATOR_ID.endministrator);
    if (endminIncoming) {
      const cur = prev[OPERATOR_ID.endministrator];
      const clampedElite = clampInt(endminIncoming.elite, 0, 4, 4);
      const nextLv =
        cur && cur.elite === clampedElite ? cur.level : ELITE_MAX_LEVEL[clampedElite];
      next[OPERATOR_ID.endministrator] = sanitizeProfileEntry({
        ...cur,
        id: OPERATOR_ID.endministrator,
        owned: true,
        elite: clampedElite,
        level: nextLv,
      });
    }
  }

  return next;
}
