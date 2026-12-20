import { OPERATOR_ID } from "./operators.gen";
import {
  CATALOG,
  CATALOG_BY_NAME,
  maxSkillNodesFor,
} from "./game-data";
import {
  applyGoalPreset,
  computeGoalCost,
  createGoalForOperator,
  defaultWeaponForOperator,
  ELITE_MAX_LEVEL,
  ELITE_MIN_LEVEL,
  maxSkillForElite,
  minBreakForLevel,
  PLANNER_CATALOG,
  PLANNER_OPERATORS,
  sanitizeGoal,
  type GoalPresetId,
  type UpgradeGoal,
} from "./planner-data";
import type { RosterEntry } from "./types";

export interface OperatorProfileEntry {
  name: string;
  owned: boolean;
  elite: number; // 0..4
  level: number; // 1..90
  skills: [number, number, number, number]; // 1..12
  weaponId: string;
  weaponBreak: number; // 0..4
  weaponLevel: number; // 1..90
  latestSpaceshipSkillNodes?: string[];
}

const PROFILE_ROSTER_KEY = "efkit:roster:v1";
const PROFILE_INVENTORY_KEY = "efkit:inventory:v1";
const LEGACY_WORKSPACE_KEY = "dijiang:solver:workspace:v2";
const LEGACY_PLANNER_V2_KEY = "efkit:planner:v2";

export function sanitizeProfileEntry(raw: Partial<OperatorProfileEntry> & { name: string }): OperatorProfileEntry {
  const name = raw.name;
  const rawElite = typeof raw.elite === "number" ? Math.round(raw.elite) : 0;
  const rawLevel =
    typeof raw.level === "number"
      ? Math.round(raw.level)
      : ELITE_MAX_LEVEL[Math.max(0, Math.min(4, rawElite))];
  const level = Math.max(1, Math.min(90, rawLevel || 1));
  const elite = Math.max(
    minBreakForLevel(level),
    Math.min(4, Math.max(0, rawElite))
  );
  const clampedLevel = Math.max(
    ELITE_MIN_LEVEL[elite],
    Math.min(ELITE_MAX_LEVEL[elite], level)
  );

  const maxSk = maxSkillForElite(elite);
  const defaultSk = maxSk;
  const skills = (
    Array.isArray(raw.skills) && raw.skills.length === 4
      ? raw.skills
      : [defaultSk, defaultSk, defaultSk, defaultSk]
  ).map((v) => Math.max(1, Math.min(maxSk, Math.round(Number(v) || 1)))) as [
    number,
    number,
    number,
    number,
  ];

  const weaponId =
    raw.weaponId && PLANNER_CATALOG.weapons[raw.weaponId]
      ? raw.weaponId
      : defaultWeaponForOperator(name);
  const rawWpnBreak =
    typeof raw.weaponBreak === "number" ? Math.round(raw.weaponBreak) : elite;
  const rawWpnLv =
    typeof raw.weaponLevel === "number"
      ? Math.round(raw.weaponLevel)
      : clampedLevel;
  const wpnLv = Math.max(1, Math.min(90, rawWpnLv || 1));
  const weaponBreak = Math.max(
    minBreakForLevel(wpnLv),
    Math.min(4, Math.max(0, rawWpnBreak))
  );
  const weaponLevel = Math.max(
    ELITE_MIN_LEVEL[weaponBreak],
    Math.min(ELITE_MAX_LEVEL[weaponBreak], wpnLv)
  );

  const catOp = CATALOG_BY_NAME.get(name);
  const latestSpaceshipSkillNodes = catOp
    ? Array.isArray(raw.latestSpaceshipSkillNodes)
      ? raw.latestSpaceshipSkillNodes.filter((id) =>
          catOp.skills.some((s) => s.skillId === id && s.unlock <= elite)
        )
      : maxSkillNodesFor(catOp, elite)
    : undefined;

  return {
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

export function createDefaultProfileRoster(mode: "maxed" | "fresh" = "maxed"): Record<string, OperatorProfileEntry> {
  const out: Record<string, OperatorProfileEntry> = {};
  for (const op of PLANNER_OPERATORS) {
    if (mode === "fresh") {
      out[op.name] = sanitizeProfileEntry({
        name: op.name,
        owned: op.id === OPERATOR_ID.endministrator,
        elite: 0,
        level: 1,
        skills: [1, 1, 1, 1],
        weaponId: defaultWeaponForOperator(op.name),
        weaponBreak: 0,
        weaponLevel: 1,
      });
    } else {
      out[op.name] = sanitizeProfileEntry({
        name: op.name,
        owned: true,
        elite: 4,
        level: 90,
        skills: [12, 12, 12, 12],
        weaponId: defaultWeaponForOperator(op.name),
        weaponBreak: 4,
        weaponLevel: 90,
      });
    }
  }
  return out;
}

export function loadProfileRoster(): Record<string, OperatorProfileEntry> {
  const base = createDefaultProfileRoster("maxed");
  try {
    const raw = localStorage.getItem(PROFILE_ROSTER_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as Record<string, Partial<OperatorProfileEntry>>;
      if (parsed && typeof parsed === "object") {
        const out: Record<string, OperatorProfileEntry> = {};
        let isUntouchedLegacy80Default = true;
        for (const op of PLANNER_OPERATORS) {
          const saved = parsed[op.id] ?? parsed[op.name];
          const entry = saved
            ? sanitizeProfileEntry({ ...saved, name: op.name })
            : base[op.name];
          out[op.name] = entry;
          if (
            !saved ||
            entry.owned !== true ||
            entry.elite !== 4 ||
            entry.level !== 80 ||
            entry.weaponBreak !== 4 ||
            entry.weaponLevel !== 80 ||
            entry.weaponId !== defaultWeaponForOperator(op.name) ||
            entry.skills.some((lv) => lv !== 9)
          ) {
            isUntouchedLegacy80Default = false;
          }
        }
        return isUntouchedLegacy80Default ? base : out;
      }
    }

    // Migrate from existing workspace operators if present
    const legacyWs = localStorage.getItem(LEGACY_WORKSPACE_KEY);
    if (legacyWs) {
      const ws = JSON.parse(legacyWs) as { operators?: RosterEntry[] };
      if (Array.isArray(ws.operators)) {
        const byName = new Map(ws.operators.map((o) => [o.name, o]));
        const out: Record<string, OperatorProfileEntry> = {};
        for (const op of PLANNER_OPERATORS) {
          if (op.id === OPERATOR_ID.endministrator) {
            out[op.name] = base[op.name];
            continue;
          }
          const found = byName.get(op.name);
          if (found) {
            out[op.name] = sanitizeProfileEntry({
              name: op.name,
              owned: true,
              elite: found.elite,
              level: ELITE_MAX_LEVEL[found.elite] ?? 1,
              latestSpaceshipSkillNodes: found.latestSpaceshipSkillNodes,
            });
          } else {
            out[op.name] = sanitizeProfileEntry({
              name: op.name,
              owned: false,
              elite: 0,
              level: 1,
              skills: [1, 1, 1, 1],
              weaponBreak: 0,
              weaponLevel: 1,
            });
          }
        }
        return out;
      }
    }
  } catch {
    // ignore storage errors
  }
  return base;
}

export function saveProfileRoster(roster: Record<string, OperatorProfileEntry>): void {
  try {
    localStorage.setItem(PROFILE_ROSTER_KEY, JSON.stringify(roster));
  } catch {
    // ignore quota errors
  }
}

export function profileRosterToSolverEntries(
  roster: Record<string, OperatorProfileEntry>
): RosterEntry[] {
  const out: RosterEntry[] = [];
  for (const catOp of CATALOG) {
    const entry = roster[catOp.name];
    if (!entry || !entry.owned) continue;
    out.push({
      name: catOp.name,
      elite: entry.elite,
      latestSpaceshipSkillNodes:
        entry.latestSpaceshipSkillNodes ?? maxSkillNodesFor(catOp, entry.elite),
    });
  }
  return out;
}

export function mergeSolverEntriesIntoProfile(
  prev: Record<string, OperatorProfileEntry>,
  entries: RosterEntry[]
): Record<string, OperatorProfileEntry> {
  const byName = new Map(entries.map((e) => [e.name, e]));
  const next: Record<string, OperatorProfileEntry> = { ...prev };
  for (const catOp of CATALOG) {
    const cur = prev[catOp.name];
    const incoming = byName.get(catOp.name);
    if (incoming) {
      const nextLv =
        cur && cur.elite === incoming.elite
          ? cur.level
          : ELITE_MAX_LEVEL[incoming.elite];
      next[catOp.name] = sanitizeProfileEntry({
        ...cur,
        name: catOp.name,
        owned: true,
        elite: incoming.elite,
        level: nextLv,
        latestSpaceshipSkillNodes: incoming.latestSpaceshipSkillNodes,
      });
    } else if (cur) {
      next[catOp.name] = { ...cur, owned: false };
    }
  }
  return next;
}

export function loadSharedInventory(): Record<string, number> {
  try {
    const raw = localStorage.getItem(PROFILE_INVENTORY_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as Record<string, number>;
      if (parsed && typeof parsed === "object") return parsed;
    }
    const legacyPlanner = localStorage.getItem(LEGACY_PLANNER_V2_KEY);
    if (legacyPlanner) {
      const parsed = JSON.parse(legacyPlanner) as { inventory?: Record<string, number> };
      if (parsed?.inventory && typeof parsed.inventory === "object") {
        return parsed.inventory;
      }
    }
  } catch {
    // ignore
  }
  return {};
}

export function saveSharedInventory(inv: Record<string, number>): void {
  try {
    localStorage.setItem(PROFILE_INVENTORY_KEY, JSON.stringify(inv));
  } catch {
    // ignore
  }
}

export function createGoalFromRosterEntry(
  operatorName: string,
  preset: GoalPresetId,
  entry?: OperatorProfileEntry
): UpgradeGoal {
  const fresh = createGoalForOperator(operatorName, preset);
  if (!entry || !entry.owned) return fresh;

  const fromRoster = sanitizeGoal(
    applyGoalPreset(
      {
        ...fresh,
        curLevel: entry.level,
        curElite: entry.elite,
        curSkills: [...entry.skills] as [number, number, number, number],
        weaponId: entry.weaponId || fresh.weaponId,
        curWeaponBreak: entry.weaponBreak,
        curWeaponLevel: entry.weaponLevel,
      },
      preset
    )
  );
  const cost = computeGoalCost(fromRoster);
  if (cost.sanityEquiv > 1 || Object.keys(cost.items).length > 0) {
    return fromRoster;
  }
  return fresh;
}

