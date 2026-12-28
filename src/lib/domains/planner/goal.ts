import {
  OPERATOR_ID,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import {
  ELITE_MAX_LEVEL,
  ELITE_MIN_LEVEL,
  maxSkillForElite,
  minBreakForLevel,
} from "#lib/domains/operators/progression";
import type { OperatorProfileEntry } from "#lib/domains/roster/profile";
import { isPlainObject, isSafeRecordKey } from "#lib/utils/json";
import { clamp, clampInt } from "#lib/utils/math";
import {
  defaultWeaponForOperator,
  getPlannerCatalog,
  hasPlannerWeapon,
  isPlannerCatalogLoaded,
} from "./catalog";
import { DEFAULT_DAILY_SANITY, type GoalPresetId } from "./constants";

export interface UpgradeGoal {
  operatorId: OperatorId;
  enabled: boolean;
  targetLevel: number;
  targetElite: number;
  /** [普攻, 战技, 连携, 终结] levels 1..12 */
  targetSkills: [number, number, number, number];
  includeTalents: boolean;
  includeAttributes: boolean;
  includeBaseSkills: boolean;
  includeWeapon: boolean;
  weaponId: string;
  targetWeaponLevel: number;
  targetWeaponBreak: number;
}

export interface ResolvedUpgradeGoal extends UpgradeGoal {
  curLevel: number;
  curElite: number;
  curSkills: [number, number, number, number];
  curWeaponLevel: number;
  curWeaponBreak: number;
}

export interface PlannerState {
  version: 3;
  goals: UpgradeGoal[];
  dailySanity: number;
  includeBaseOutput: boolean;
}

function clampLevelAndBreak(
  rawLevelInput: unknown,
  rawBreakInput: unknown,
  defaultLevel: number,
  defaultBreak?: number,
): { level: number; breakStage: number } {
  const rawLevel = clampInt(rawLevelInput, 1, 90, defaultLevel);
  const rawBreak = clampInt(
    rawBreakInput,
    0,
    4,
    defaultBreak ?? minBreakForLevel(rawLevel),
  );
  const breakStage = Math.max(minBreakForLevel(rawLevel), rawBreak);
  const level = clampInt(
    rawLevel,
    ELITE_MIN_LEVEL[breakStage],
    ELITE_MAX_LEVEL[breakStage],
    ELITE_MIN_LEVEL[breakStage],
  );
  return { level, breakStage };
}

function clampTargetLevelAndBreak(
  curLevel: number,
  curBreak: number,
  goalLevel: number,
  goalBreak: number,
): { level: number; breakStage: number } {
  const rawTarget = Math.max(curLevel, goalLevel);
  const breakStage = Math.max(curBreak, minBreakForLevel(rawTarget), goalBreak);
  const level = Math.max(
    curLevel,
    ELITE_MIN_LEVEL[breakStage],
    Math.min(ELITE_MAX_LEVEL[breakStage], rawTarget),
  );
  return { level, breakStage };
}

function resolveValidWeaponId(operatorId: OperatorId, rawWeaponId: unknown): string {
  const trimmed = typeof rawWeaponId === "string" ? rawWeaponId.trim() : "";
  const safeTrimmed =
    isSafeRecordKey(trimmed) && !Object.hasOwn(Object.prototype, trimmed) ? trimmed : "";
  if (isPlannerCatalogLoaded()) {
    const catalog = getPlannerCatalog();
    if (safeTrimmed && hasPlannerWeapon(catalog, safeTrimmed)) return safeTrimmed;
    return defaultWeaponForOperator(operatorId);
  }
  return safeTrimmed;
}

function isSameWeaponAsRoster(
  operatorId: OperatorId,
  goalWeaponId: string,
  rosterWeaponId: string,
): boolean {
  const defaultWpn = isPlannerCatalogLoaded() ? defaultWeaponForOperator(operatorId) : "";
  const effectiveRoster = rosterWeaponId || defaultWpn;
  const effectiveGoal = goalWeaponId || defaultWpn;
  if (!effectiveRoster || !effectiveGoal) return true;
  return effectiveRoster === effectiveGoal;
}

export function sanitizeGoal(raw: UpgradeGoal): UpgradeGoal;
export function sanitizeGoal(raw: unknown): UpgradeGoal | null;
export function sanitizeGoal(raw: unknown): UpgradeGoal | null {
  if (!isPlainObject(raw)) return null;

  const operatorId = resolveOperatorId(
    typeof raw.operatorId === "string" ? raw.operatorId : undefined,
  );
  if (!operatorId) return null;

  const { level: targetLevel, breakStage: targetElite } = clampLevelAndBreak(
    raw.targetLevel,
    raw.targetElite,
    80,
  );

  const tgtMaxSk = maxSkillForElite(targetElite);
  const defaultSk = Math.min(9, tgtMaxSk);
  const targetSkills = (
    Array.isArray(raw.targetSkills) && raw.targetSkills.length === 4
      ? raw.targetSkills
      : [defaultSk, defaultSk, defaultSk, defaultSk]
  ).map((v) => clampInt(v, 1, tgtMaxSk, 1)) as [number, number, number, number];

  const { level: targetWeaponLevel, breakStage: targetWeaponBreak } = clampLevelAndBreak(
    raw.targetWeaponLevel,
    raw.targetWeaponBreak,
    80,
  );

  const weaponId = resolveValidWeaponId(operatorId, raw.weaponId);

  return {
    operatorId,
    enabled: raw.enabled !== false,
    targetLevel,
    targetElite,
    targetSkills,
    includeTalents: raw.includeTalents !== false,
    includeAttributes: raw.includeAttributes !== false,
    includeBaseSkills: raw.includeBaseSkills !== false,
    includeWeapon: raw.includeWeapon !== false,
    weaponId,
    targetWeaponLevel,
    targetWeaponBreak,
  };
}

export function resolveGoalWithRoster(
  rawGoal: UpgradeGoal,
  rosterEntry?: OperatorProfileEntry,
): ResolvedUpgradeGoal {
  const goal = sanitizeGoal(rawGoal);
  const ownedEntry = rosterEntry?.owned ? rosterEntry : undefined;

  const weaponId = resolveValidWeaponId(
    goal.operatorId,
    goal.weaponId || ownedEntry?.weaponId || "",
  );

  let curLevel = 1;
  let curElite = 0;
  let curSkills: [number, number, number, number] = [1, 1, 1, 1];
  let curWeaponLevel = 1;
  let curWeaponBreak = 0;

  if (ownedEntry) {
    const cur = clampLevelAndBreak(ownedEntry.level, ownedEntry.elite, 1, 0);
    curLevel = cur.level;
    curElite = cur.breakStage;
    const curMaxSk = maxSkillForElite(curElite);
    curSkills = ownedEntry.skills.map((v) => clampInt(v, 1, curMaxSk, 1)) as [
      number,
      number,
      number,
      number,
    ];

    if (isSameWeaponAsRoster(goal.operatorId, weaponId, ownedEntry.weaponId)) {
      const curWpn = clampLevelAndBreak(
        ownedEntry.weaponLevel,
        ownedEntry.weaponBreak,
        1,
        0,
      );
      curWeaponLevel = curWpn.level;
      curWeaponBreak = curWpn.breakStage;
    }
  }

  const target = clampTargetLevelAndBreak(
    curLevel,
    curElite,
    goal.targetLevel,
    goal.targetElite,
  );
  const tgtMaxSk = maxSkillForElite(target.breakStage);
  const targetSkills = goal.targetSkills.map((v, idx) =>
    clamp(v, curSkills[idx], tgtMaxSk),
  ) as [number, number, number, number];

  const targetWeapon = clampTargetLevelAndBreak(
    curWeaponLevel,
    curWeaponBreak,
    goal.targetWeaponLevel,
    goal.targetWeaponBreak,
  );

  return {
    ...goal,
    weaponId,
    curLevel,
    curElite,
    curSkills,
    targetLevel: target.level,
    targetElite: target.breakStage,
    targetSkills,
    curWeaponLevel,
    curWeaponBreak,
    targetWeaponLevel: targetWeapon.level,
    targetWeaponBreak: targetWeapon.breakStage,
  };
}

export function applyGoalPreset(
  goal: UpgradeGoal,
  preset: GoalPresetId,
  rosterEntry?: OperatorProfileEntry,
): UpgradeGoal {
  const resolved = resolveGoalWithRoster(goal, rosterEntry);
  const clampSkills = (
    targets: [number, number, number, number],
  ): [number, number, number, number] => [
    Math.max(resolved.curSkills[0], targets[0]),
    Math.max(resolved.curSkills[1], targets[1]),
    Math.max(resolved.curSkills[2], targets[2]),
    Math.max(resolved.curSkills[3], targets[3]),
  ];

  const weaponId = resolved.weaponId;
  const allowWeapon = isPlannerCatalogLoaded() ? Boolean(weaponId) : true;

  if (preset === "grad_90") {
    return sanitizeGoal({
      ...goal,
      targetLevel: Math.max(resolved.curLevel, 90),
      targetElite: 4,
      targetSkills: clampSkills([12, 12, 12, 12]),
      includeTalents: true,
      includeAttributes: true,
      includeBaseSkills: true,
      includeWeapon: allowWeapon,
      weaponId,
      targetWeaponLevel: Math.max(resolved.curWeaponLevel, 90),
      targetWeaponBreak: 4,
    });
  }

  if (preset === "core_m3") {
    return sanitizeGoal({
      ...goal,
      targetLevel: Math.max(resolved.curLevel, 80),
      targetElite: 4,
      targetSkills: clampSkills([9, 12, 9, 12]),
      includeTalents: true,
      includeAttributes: true,
      includeBaseSkills: true,
      includeWeapon: allowWeapon,
      weaponId,
      targetWeaponLevel: Math.max(resolved.curWeaponLevel, 80),
      targetWeaponBreak: Math.max(resolved.curWeaponBreak, 4),
    });
  }

  if (preset === "combat_80") {
    const te = Math.max(resolved.curElite, 3);
    const maxSk = maxSkillForElite(te);
    const sk = Math.min(9, maxSk);
    return sanitizeGoal({
      ...goal,
      targetLevel: Math.max(resolved.curLevel, 80),
      targetElite: te,
      targetSkills: clampSkills([sk, sk, sk, sk]),
      includeTalents: true,
      includeAttributes: true,
      includeBaseSkills: true,
      includeWeapon: allowWeapon,
      weaponId,
      targetWeaponLevel: Math.max(resolved.curWeaponLevel, 80),
      targetWeaponBreak: Math.max(resolved.curWeaponBreak, 3),
    });
  }

  return sanitizeGoal({
    ...goal,
    targetLevel: Math.max(resolved.curLevel, 80),
    targetElite: 4,
    targetSkills: [...resolved.curSkills] as [number, number, number, number],
    includeTalents: false,
    includeAttributes: false,
    includeBaseSkills: true,
    includeWeapon: false,
    weaponId,
  });
}

export function createGoalForOperator(
  operatorId: OperatorId,
  preset: GoalPresetId = "core_m3",
  rosterEntry?: OperatorProfileEntry,
): UpgradeGoal {
  const initialWeaponId = resolveValidWeaponId(
    operatorId,
    rosterEntry?.owned ? rosterEntry.weaponId : "",
  );
  const base: UpgradeGoal = {
    operatorId,
    enabled: true,
    targetLevel: 80,
    targetElite: 4,
    targetSkills: [9, 12, 9, 12],
    includeTalents: true,
    includeAttributes: true,
    includeBaseSkills: true,
    includeWeapon: true,
    weaponId: initialWeaponId,
    targetWeaponLevel: 80,
    targetWeaponBreak: 4,
  };
  return applyGoalPreset(base, preset, rosterEntry);
}

export function defaultPlannerState(): PlannerState {
  return {
    version: 3,
    goals: [
      createGoalForOperator(OPERATOR_ID.mimino, "base_e4"),
      createGoalForOperator(OPERATOR_ID.kay, "core_m3"),
    ],
    dailySanity: DEFAULT_DAILY_SANITY,
    includeBaseOutput: true,
  };
}

export function sanitizePlannerState(raw: unknown): PlannerState {
  const base = defaultPlannerState();
  if (!isPlainObject(raw)) return base;

  let goals: UpgradeGoal[];
  if (Array.isArray(raw.goals)) {
    const seen = new Set<OperatorId>();
    goals = [];
    for (const item of raw.goals) {
      const sanitized = sanitizeGoal(item);
      if (sanitized && !seen.has(sanitized.operatorId)) {
        seen.add(sanitized.operatorId);
        goals.push(sanitized);
      }
    }
  } else {
    goals = base.goals;
  }

  return {
    version: 3,
    goals,
    dailySanity: clampInt(raw.dailySanity, 40, 2000, DEFAULT_DAILY_SANITY),
    includeBaseOutput: raw.includeBaseOutput !== false,
  };
}
