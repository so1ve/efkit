import {
  OPERATOR_ID,
  OPERATOR_META,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import type { OperatorProfileEntry } from "#lib/domains/roster/profile";
import { clampInt } from "#lib/utils/math";
import {
  defaultWeaponForOperator,
  getPlannerCatalog,
  isPlannerCatalogLoaded,
} from "./catalog";
import {
  DEFAULT_DAILY_SANITY,
  ELITE_MAX_LEVEL,
  ELITE_MIN_LEVEL,
  maxSkillForElite,
  minBreakForLevel,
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
  operatorName: string;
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

function resolveValidWeaponId(operatorId: OperatorId, rawWeaponId: unknown): string {
  const trimmed = typeof rawWeaponId === "string" ? rawWeaponId.trim() : "";
  if (isPlannerCatalogLoaded()) {
    const catalog = getPlannerCatalog();
    if (trimmed && catalog.weapons[trimmed]) return trimmed;
    return defaultWeaponForOperator(operatorId);
  }
  return trimmed;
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
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return null;
  const rec = raw as Record<string, unknown>;

  const operatorId =
    resolveOperatorId(typeof rec.operatorId === "string" ? rec.operatorId : undefined) ??
    resolveOperatorId(typeof rec.operatorName === "string" ? rec.operatorName : undefined);
  if (!operatorId) return null;

  const rawTargetLevel = clampInt(rec.targetLevel, 1, 90, 80);
  const rawTargetElite = clampInt(
    rec.targetElite,
    0,
    4,
    minBreakForLevel(rawTargetLevel),
  );
  const targetElite = Math.max(minBreakForLevel(rawTargetLevel), rawTargetElite);
  const targetLevel = clampInt(
    rawTargetLevel,
    ELITE_MIN_LEVEL[targetElite],
    ELITE_MAX_LEVEL[targetElite],
    ELITE_MIN_LEVEL[targetElite],
  );

  const tgtMaxSk = maxSkillForElite(targetElite);
  const defaultSk = Math.min(9, tgtMaxSk);
  const targetSkills = (
    Array.isArray(rec.targetSkills) && rec.targetSkills.length === 4
      ? rec.targetSkills
      : [defaultSk, defaultSk, defaultSk, defaultSk]
  ).map((v) => clampInt(v, 1, tgtMaxSk, 1)) as [number, number, number, number];

  const rawTgtWpnLevel = clampInt(rec.targetWeaponLevel, 1, 90, 80);
  const rawTgtWpnBreak = clampInt(
    rec.targetWeaponBreak,
    0,
    4,
    minBreakForLevel(rawTgtWpnLevel),
  );
  const targetWeaponBreak = Math.max(minBreakForLevel(rawTgtWpnLevel), rawTgtWpnBreak);
  const targetWeaponLevel = clampInt(
    rawTgtWpnLevel,
    ELITE_MIN_LEVEL[targetWeaponBreak],
    ELITE_MAX_LEVEL[targetWeaponBreak],
    ELITE_MIN_LEVEL[targetWeaponBreak],
  );

  const weaponId = resolveValidWeaponId(operatorId, rec.weaponId);

  return {
    operatorId,
    enabled: rec.enabled !== false,
    targetLevel,
    targetElite,
    targetSkills,
    includeTalents: rec.includeTalents !== false,
    includeAttributes: rec.includeAttributes !== false,
    includeBaseSkills: rec.includeBaseSkills !== false,
    includeWeapon: rec.includeWeapon !== false,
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

  let curLevel = 1;
  let curElite = 0;
  let curSkills: [number, number, number, number] = [1, 1, 1, 1];
  let curWeaponLevel = 1;
  let curWeaponBreak = 0;

  if (ownedEntry) {
    const rawCurLevel = clampInt(ownedEntry.level, 1, 90, 1);
    curElite = Math.max(
      minBreakForLevel(rawCurLevel),
      clampInt(ownedEntry.elite, 0, 4, 0),
    );
    curLevel = clampInt(
      rawCurLevel,
      ELITE_MIN_LEVEL[curElite],
      ELITE_MAX_LEVEL[curElite],
      ELITE_MIN_LEVEL[curElite],
    );
    const curMaxSk = maxSkillForElite(curElite);
    curSkills = ownedEntry.skills.map((v) => clampInt(v, 1, curMaxSk, 1)) as [
      number,
      number,
      number,
      number,
    ];

    if (isSameWeaponAsRoster(goal.operatorId, goal.weaponId, ownedEntry.weaponId)) {
      const rawCurWpnLv = clampInt(ownedEntry.weaponLevel, 1, 90, 1);
      curWeaponBreak = Math.max(
        minBreakForLevel(rawCurWpnLv),
        clampInt(ownedEntry.weaponBreak, 0, 4, 0),
      );
      curWeaponLevel = clampInt(
        rawCurWpnLv,
        ELITE_MIN_LEVEL[curWeaponBreak],
        ELITE_MAX_LEVEL[curWeaponBreak],
        ELITE_MIN_LEVEL[curWeaponBreak],
      );
    }
  }

  const rawTargetLevel = Math.max(curLevel, goal.targetLevel);
  const targetElite = Math.max(
    curElite,
    minBreakForLevel(rawTargetLevel),
    goal.targetElite,
  );
  const targetLevel = Math.max(
    curLevel,
    ELITE_MIN_LEVEL[targetElite],
    Math.min(ELITE_MAX_LEVEL[targetElite], rawTargetLevel),
  );

  const tgtMaxSk = maxSkillForElite(targetElite);
  const targetSkills = goal.targetSkills.map((v, idx) =>
    Math.max(curSkills[idx], Math.min(tgtMaxSk, v)),
  ) as [number, number, number, number];

  const rawTgtWpnLevel = Math.max(curWeaponLevel, goal.targetWeaponLevel);
  const targetWeaponBreak = Math.max(
    curWeaponBreak,
    minBreakForLevel(rawTgtWpnLevel),
    goal.targetWeaponBreak,
  );
  const targetWeaponLevel = Math.max(
    curWeaponLevel,
    ELITE_MIN_LEVEL[targetWeaponBreak],
    Math.min(ELITE_MAX_LEVEL[targetWeaponBreak], rawTgtWpnLevel),
  );

  const weaponId = resolveValidWeaponId(
    goal.operatorId,
    goal.weaponId || ownedEntry?.weaponId || "",
  );

  return {
    ...goal,
    operatorName: OPERATOR_META[goal.operatorId].name,
    weaponId,
    curLevel,
    curElite,
    curSkills,
    targetLevel,
    targetElite,
    targetSkills,
    curWeaponLevel,
    curWeaponBreak,
    targetWeaponLevel,
    targetWeaponBreak,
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
    return sanitizeGoal({
      ...goal,
      targetLevel: Math.max(resolved.curLevel, 80),
      targetElite: te,
      targetSkills: clampSkills([
        Math.min(9, maxSk),
        Math.min(9, maxSk),
        Math.min(9, maxSk),
        Math.min(9, maxSk),
      ]),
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
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return base;
  const obj = raw as Record<string, unknown>;

  let goals: UpgradeGoal[];
  if (Array.isArray(obj.goals)) {
    const seen = new Set<OperatorId>();
    goals = [];
    for (const item of obj.goals) {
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
    dailySanity: clampInt(obj.dailySanity, 40, 2000, DEFAULT_DAILY_SANITY),
    includeBaseOutput: obj.includeBaseOutput !== false,
  };
}
