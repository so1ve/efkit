import { maxSkillNodesFor, type CatalogOperator } from "#lib/domains/dijiang/catalog";
import type { RosterSolverEntry } from "#lib/domains/dijiang/types";
import {
  ALL_OPERATOR_IDS,
  OPERATOR_ID,
  OPERATOR_META,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import { defaultWeaponForOperator } from "#lib/domains/planner/catalog";
import {
  ELITE_MAX_LEVEL,
  ELITE_MIN_LEVEL,
  maxSkillForElite,
  minBreakForLevel,
} from "#lib/domains/planner/constants";
import { clampInt } from "#lib/utils/math";

export interface OperatorProfileEntry {
  id: OperatorId;
  name: string;
  owned: boolean;
  elite: number;
  level: number;
  skills: [number, number, number, number];
  weaponId: string;
  weaponBreak: number;
  weaponLevel: number;
  latestSpaceshipSkillNodes?: string[];
}

export type ProfileRosterMap = Record<OperatorId, OperatorProfileEntry>;

export interface SanitizeProfileEntryOptions {
  shipOperator?: CatalogOperator;
}

export function sanitizeProfileEntry(
  raw: Partial<OperatorProfileEntry> & { id: OperatorId },
  options?: SanitizeProfileEntryOptions,
): OperatorProfileEntry {
  const id = raw.id;
  const name = OPERATOR_META[id].name;

  const rawElite = clampInt(raw.elite, 0, 4, 0);
  const rawLevel =
    typeof raw.level === "number" && Number.isFinite(raw.level)
      ? Math.round(raw.level)
      : ELITE_MAX_LEVEL[rawElite];
  const level = clampInt(rawLevel, 1, 90, 1);
  const elite = Math.max(minBreakForLevel(level), rawElite);
  const clampedLevel = clampInt(
    level,
    ELITE_MIN_LEVEL[elite],
    ELITE_MAX_LEVEL[elite],
    ELITE_MIN_LEVEL[elite],
  );

  const maxSk = maxSkillForElite(elite);
  const skills = (
    Array.isArray(raw.skills) && raw.skills.length === 4
      ? raw.skills
      : [maxSk, maxSk, maxSk, maxSk]
  ).map((v) => clampInt(v, 1, maxSk, 1)) as [number, number, number, number];

  const weaponId = typeof raw.weaponId === "string" ? raw.weaponId.trim() : "";

  const rawWpnBreak =
    typeof raw.weaponBreak === "number" && Number.isFinite(raw.weaponBreak)
      ? clampInt(raw.weaponBreak, 0, 4, elite)
      : elite;
  const rawWpnLv =
    typeof raw.weaponLevel === "number" && Number.isFinite(raw.weaponLevel)
      ? Math.round(raw.weaponLevel)
      : clampedLevel;
  const wpnLv = clampInt(rawWpnLv, 1, 90, 1);
  const weaponBreak = Math.max(minBreakForLevel(wpnLv), rawWpnBreak);
  const weaponLevel = clampInt(
    wpnLv,
    ELITE_MIN_LEVEL[weaponBreak],
    ELITE_MAX_LEVEL[weaponBreak],
    ELITE_MIN_LEVEL[weaponBreak],
  );

  const shipOp = options?.shipOperator;
  let latestSpaceshipSkillNodes: string[] | undefined;
  if (shipOp) {
    latestSpaceshipSkillNodes = Array.isArray(raw.latestSpaceshipSkillNodes)
      ? raw.latestSpaceshipSkillNodes.filter(
          (sid): sid is string =>
            typeof sid === "string" &&
            shipOp.skills.some((s) => s.skillId === sid && s.unlock <= elite),
        )
      : maxSkillNodesFor(shipOp, elite);
  } else if (Array.isArray(raw.latestSpaceshipSkillNodes)) {
    latestSpaceshipSkillNodes = raw.latestSpaceshipSkillNodes.filter(
      (sid): sid is string => typeof sid === "string" && sid.length > 0,
    );
  }

  return {
    id,
    name,
    owned: raw.owned !== false,
    elite,
    level: clampedLevel,
    skills,
    weaponId,
    weaponBreak,
    weaponLevel,
    ...(latestSpaceshipSkillNodes ? { latestSpaceshipSkillNodes } : {}),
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
        skills: [1, 1, 1, 1],
        weaponId: "",
        weaponBreak: 0,
        weaponLevel: 1,
      });
    } else {
      out[id] = sanitizeProfileEntry({
        id,
        owned: true,
        elite: 4,
        level: 90,
        skills: [12, 12, 12, 12],
        weaponId: defaultWeaponForOperator(id),
        weaponBreak: 4,
        weaponLevel: 90,
      });
    }
  }
  return out;
}

export function sanitizeProfileRoster(raw: unknown): ProfileRosterMap {
  const base = createDefaultProfileRoster("maxed");
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) {
    return base;
  }

  const normalizedById = new Map<OperatorId, Partial<OperatorProfileEntry>>();
  for (const [key, val] of Object.entries(raw as Record<string, unknown>)) {
    if (!val || typeof val !== "object" || Array.isArray(val)) continue;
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
