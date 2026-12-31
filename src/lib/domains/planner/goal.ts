import {
  defaultWeaponForOperator,
  OPERATOR_ID,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import {
  clampSkillsForElite,
  clampStageAndLevel,
  ELITE_MAX_LEVEL,
  ELITE_MIN_LEVEL,
  maxSkillForElite,
  minBreakForLevel,
} from "#lib/domains/operators/progression";
import type { OperatorProfileEntry } from "#lib/domains/roster/profile";
import type { WeaponProgressMap } from "#lib/domains/roster/weapons";
import { isPlainObject, isSafeRecordKey } from "#lib/utils/json";
import { clamp, clampInt } from "#lib/utils/math";
import {
  getPlannerCatalog,
  hasForesightOperator,
  hasForesightWeapon,
  hasPlannerWeapon,
  isPlannerCatalogLoaded,
} from "./catalog";
import {
  DEFAULT_DAILY_SANITY,
  type ForesightStageId,
  type GoalPresetId,
} from "./constants";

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

export interface ForesightGoal {
  charId: string;
  enabled: boolean;
  stage: ForesightStageId;
  includeWeapon: boolean;
  weaponId: string;
}

export interface PlannerState {
  version: 3;
  goals: UpgradeGoal[];
  foresightGoals: ForesightGoal[];
  dailySanity: number;
  includeBaseOutput: boolean;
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
  return safeTrimmed || defaultWeaponForOperator(operatorId);
}

export function sanitizeGoal(raw: UpgradeGoal): UpgradeGoal;
export function sanitizeGoal(raw: unknown): UpgradeGoal | null;
export function sanitizeGoal(raw: unknown): UpgradeGoal | null {
  if (!isPlainObject(raw)) return null;

  const operatorId = resolveOperatorId(
    typeof raw.operatorId === "string" ? raw.operatorId : undefined,
  );
  if (!operatorId) return null;

  const { level: targetLevel, stage: targetElite } = clampStageAndLevel(
    raw.targetLevel,
    raw.targetElite,
    80,
  );

  const tgtMaxSk = maxSkillForElite(targetElite);
  const targetSkills = clampSkillsForElite(raw.targetSkills, targetElite, Math.min(9, tgtMaxSk));

  const { level: targetWeaponLevel, stage: targetWeaponBreak } = clampStageAndLevel(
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
  weapons?: Readonly<WeaponProgressMap>,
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
    const cur = clampStageAndLevel(ownedEntry.level, ownedEntry.elite, 1, 0);
    curLevel = cur.level;
    curElite = cur.stage;
    curSkills = clampSkillsForElite(ownedEntry.skills, curElite, 1);
  }

  const savedWeapon = weaponId && weapons ? weapons[weaponId] : undefined;
  if (savedWeapon?.owned) {
    const curWpn = clampStageAndLevel(savedWeapon.level, savedWeapon.breakStage, 1, 0);
    curWeaponLevel = curWpn.level;
    curWeaponBreak = curWpn.stage;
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
  weapons?: Readonly<WeaponProgressMap>,
): UpgradeGoal {
  const resolved = resolveGoalWithRoster(goal, rosterEntry, weapons);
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
  weapons?: Readonly<WeaponProgressMap>,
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
  return applyGoalPreset(base, preset, rosterEntry, weapons);
}

function sanitizeForesightStage(raw: unknown): ForesightStageId {
  const n = clampInt(raw, 1, 4, 4);
  return n as ForesightStageId;
}

export function sanitizeForesightGoal(raw: ForesightGoal): ForesightGoal;
export function sanitizeForesightGoal(raw: unknown): ForesightGoal | null;
export function sanitizeForesightGoal(raw: unknown): ForesightGoal | null {
  if (!isPlainObject(raw)) return null;
  const rawId = typeof raw.charId === "string" ? raw.charId.trim() : "";
  if (!rawId || !isSafeRecordKey(rawId) || Object.hasOwn(Object.prototype, rawId)) {
    return null;
  }

  const rawWpn = typeof raw.weaponId === "string" ? raw.weaponId.trim() : "";
  let weaponId =
    rawWpn && isSafeRecordKey(rawWpn) && !Object.hasOwn(Object.prototype, rawWpn)
      ? rawWpn
      : "";

  if (isPlannerCatalogLoaded()) {
    const catalog = getPlannerCatalog();
    if (!hasForesightOperator(catalog, rawId)) return null;
    const op = catalog.foresight.operators[rawId];
    if (!weaponId || !op.weaponIds.includes(weaponId) || !hasForesightWeapon(catalog, weaponId)) {
      weaponId = op.weaponIds.find((wid) => hasForesightWeapon(catalog, wid)) ?? "";
    }
  }

  return {
    charId: rawId,
    enabled: raw.enabled !== false,
    stage: sanitizeForesightStage(raw.stage),
    includeWeapon: raw.includeWeapon !== false && Boolean(weaponId || !isPlannerCatalogLoaded()),
    weaponId,
  };
}

const FORESIGHT_STAGE_TARGETS: Record<
  ForesightStageId,
  {
    targetElite: number;
    targetLevel: number;
    targetSkill: number;
    targetWeaponBreak: number;
    targetWeaponLevel: number;
  }
> = {
  1: { targetElite: 2, targetLevel: 60, targetSkill: 6, targetWeaponBreak: 2, targetWeaponLevel: 60 },
  2: { targetElite: 3, targetLevel: 80, targetSkill: 9, targetWeaponBreak: 3, targetWeaponLevel: 80 },
  3: { targetElite: 4, targetLevel: 90, targetSkill: 9, targetWeaponBreak: 4, targetWeaponLevel: 90 },
  4: { targetElite: 4, targetLevel: 90, targetSkill: 12, targetWeaponBreak: 4, targetWeaponLevel: 90 },
};

/**
 * Converts a legacy foresight goal whose operator has graduated into the live
 * operator registry (`resolveOperatorId`) into a canonical `UpgradeGoal`.
 * Returns `null` when the entry is still foresight or unresolvable.
 */
export function migrateForesightGoalToLive(raw: unknown): UpgradeGoal | null {
  if (!isPlainObject(raw)) return null;
  const rawId = typeof raw.charId === "string" ? raw.charId.trim() : "";
  if (!rawId) return null;
  if (isPlannerCatalogLoaded() && hasForesightOperator(getPlannerCatalog(), rawId)) {
    return null;
  }
  const opId = resolveOperatorId(rawId);
  if (!opId) return null;
  const stage = sanitizeForesightStage(raw.stage);
  const spec = FORESIGHT_STAGE_TARGETS[stage];
  const rawWpn = typeof raw.weaponId === "string" ? raw.weaponId.trim() : "";
  const weaponId = resolveValidWeaponId(opId, rawWpn);
  return sanitizeGoal({
    operatorId: opId,
    enabled: raw.enabled !== false,
    targetLevel: spec.targetLevel,
    targetElite: spec.targetElite,
    targetSkills: [spec.targetSkill, spec.targetSkill, spec.targetSkill, spec.targetSkill],
    includeTalents: true,
    includeAttributes: true,
    includeBaseSkills: true,
    includeWeapon: raw.includeWeapon !== false && Boolean(weaponId),
    weaponId,
    targetWeaponLevel: spec.targetWeaponLevel,
    targetWeaponBreak: spec.targetWeaponBreak,
  });
}

export function createForesightGoal(
  charId: string,
  preferredWeaponId?: string,
  stage: ForesightStageId = 4,
): ForesightGoal | null {
  return sanitizeForesightGoal({
    charId,
    enabled: true,
    stage,
    includeWeapon: true,
    weaponId: preferredWeaponId ?? "",
  });
}

export function defaultPlannerState(): PlannerState {
  return {
    version: 3,
    goals: [
      createGoalForOperator(OPERATOR_ID.mimino, "base_e4"),
      createGoalForOperator(OPERATOR_ID.kay, "core_m3"),
    ],
    foresightGoals: [],
    dailySanity: DEFAULT_DAILY_SANITY,
    includeBaseOutput: true,
  };
}

export function sanitizePlannerState(raw: unknown): PlannerState {
  const base = defaultPlannerState();
  if (!isPlainObject(raw)) return base;

  const seen = new Set<OperatorId>();
  let goals: UpgradeGoal[];
  if (Array.isArray(raw.goals)) {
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
    for (const g of goals) seen.add(g.operatorId);
  }

  const foresightGoals: ForesightGoal[] = [];
  if (Array.isArray(raw.foresightGoals)) {
    const seenFs = new Set<string>();
    for (const item of raw.foresightGoals) {
      const sanitized = sanitizeForesightGoal(item);
      if (sanitized && !seenFs.has(sanitized.charId)) {
        seenFs.add(sanitized.charId);
        foresightGoals.push(sanitized);
        continue;
      }
      const migrated = migrateForesightGoalToLive(item);
      if (migrated && !seen.has(migrated.operatorId)) {
        seen.add(migrated.operatorId);
        goals.push(migrated);
      }
    }
  }

  return {
    version: 3,
    goals,
    foresightGoals,
    dailySanity: clampInt(raw.dailySanity, 40, 2000, DEFAULT_DAILY_SANITY),
    includeBaseOutput: raw.includeBaseOutput !== false,
  };
}
