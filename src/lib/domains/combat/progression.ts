import {
  defaultWeaponForOperator,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import {
  clampEquipForge,
  clampPotential,
  clampSkillsForElite,
  clampStageAndLevel,
  clampWeaponRanks,
  decomposeWeaponRanks,
  MAX_ELITE_STAGE,
  MAX_EQUIP_FORGE,
  MAX_OPERATOR_LEVEL,
  MAX_POTENTIAL,
  MAX_SKILL_LEVEL,
  weaponRanksForEssencePreset,
  weaponRanksFromRefine,
} from "#lib/domains/operators/progression";
import { weaponSkillCountFor } from "#lib/domains/roster/weapons";
import { clampInt, mapTuple4 } from "#lib/utils/math";
import {
  getCombatCatalog,
  getCombatOperator,
  isCombatCatalogLoaded,
} from "./catalog";
import {
  resolveValidRosterEquipIds,
  resolveValidRosterWeaponId,
} from "./loadout";
import type {
  CombatPlannedGoalMap,
  CombatPlannedGoalOverlay,
  CombatPlannerState,
  CombatRosterEntry,
  CombatWeaponMap,
  ProgressionSource,
  RosterStage,
  SlotUserInput,
} from "./types";

/**
 * Unified progression projection input shared across working squad building,
 * solver request construction, weapon pool generation, and resolved loadout display.
 */
export interface ProgressionProfile {
  readonly source: ProgressionSource;
  readonly rosterStage: RosterStage;
  readonly roster?: Readonly<Partial<Record<OperatorId, CombatRosterEntry>>>;
  readonly weapons?: CombatWeaponMap;
  readonly plannedGoals?: CombatPlannedGoalMap;
}

export const PROTOCOL_LV85_LEVEL = 85;
export const PROTOCOL_LV85_SKILLS: readonly [number, number, number, number] = [9, 9, 9, 9];

export function defaultBaselineWeaponRanks(weaponId: string): [number, number, number] {
  if (weaponId && isCombatCatalogLoaded()) {
    const wpn = getCombatCatalog().weapons[weaponId];
    if (wpn && wpn.rarity <= 3) {
      return [9, 9, 1];
    }
  }
  return [9, 9, 4];
}

export function resolveEffectiveRosterWeaponId(
  slot: Pick<SlotUserInput, "operatorId" | "weaponOverride">,
  rosterEntry?: CombatRosterEntry | null,
  plannedGoal?: CombatPlannedGoalOverlay | null,
): string {
  if (slot.weaponOverride) return slot.weaponOverride;
  if (plannedGoal?.includeWeapon && plannedGoal.weaponId) {
    if (!isCombatCatalogLoaded()) return plannedGoal.weaponId;
    const op = getCombatOperator(slot.operatorId);
    const wpn = getCombatCatalog().weapons[plannedGoal.weaponId];
    if (op && wpn && wpn.weaponType === op.weaponType) {
      return wpn.id;
    }
  }
  return (
    resolveValidRosterWeaponId(slot.operatorId, rosterEntry) ??
    defaultWeaponForOperator(slot.operatorId)
  );
}

export function resolveWeaponStatsForPoolEntry(
  weaponId: string,
  armoryEntry: { level: number; ranks: readonly [number, number, number] },
  source: ProgressionSource,
  rosterStage: RosterStage,
  plannedWeaponLevel?: number,
): { weaponLevel: number; weaponRanks: [number, number, number] } {
  const skillCount = weaponSkillCountFor(weaponId);
  const defaultRanks = defaultBaselineWeaponRanks(weaponId);
  if (source === "benchmark_01") {
    return {
      weaponLevel: MAX_OPERATOR_LEVEL,
      weaponRanks: weaponRanksForEssencePreset("flawless", 0, skillCount),
    };
  }
  if (source === "benchmark_56") {
    return {
      weaponLevel: MAX_OPERATOR_LEVEL,
      weaponRanks: weaponRanksForEssencePreset("flawless", MAX_POTENTIAL, skillCount),
    };
  }
  if (source === "protocol_lv85") {
    return {
      weaponLevel: PROTOCOL_LV85_LEVEL,
      weaponRanks: weaponRanksForEssencePreset("flawless", 0, skillCount),
    };
  }
  if (source === "roster" && rosterStage === "maxed") {
    const personalPot = decomposeWeaponRanks(armoryEntry.ranks, skillCount).potential;
    return {
      weaponLevel: MAX_OPERATOR_LEVEL,
      weaponRanks: weaponRanksForEssencePreset("flawless", personalPot, skillCount),
    };
  }
  const actualLevel = clampInt(armoryEntry.level, 1, MAX_OPERATOR_LEVEL, MAX_OPERATOR_LEVEL);
  const weaponLevel =
    source === "roster" && rosterStage === "planned" && plannedWeaponLevel !== undefined
      ? Math.max(actualLevel, clampInt(plannedWeaponLevel, 1, MAX_OPERATOR_LEVEL, actualLevel))
      : actualLevel;
  return {
    weaponLevel,
    weaponRanks: clampWeaponRanks(armoryEntry.ranks, defaultRanks),
  };
}

/**
 * Resolves weapon level and skill ranks for any concrete `weaponId` on a slot
 * under `profile` (used identically for roster weapons, planned weapons, and
 * solver-selected auto weapons).
 */
export function resolveWeaponProgressionForSlot(
  weaponId: string,
  slot: Pick<SlotUserInput, "operatorId" | "weaponOverride" | "weaponLevel" | "weaponRanks">,
  profile: ProgressionProfile,
): { weaponLevel: number; weaponRanks: [number, number, number] } {
  if (profile.source === "custom") {
    return {
      weaponLevel: slot.weaponLevel,
      weaponRanks: [...slot.weaponRanks] as [number, number, number],
    };
  }
  if (profile.source === "benchmark_01") {
    const skillCount = weaponSkillCountFor(weaponId);
    return {
      weaponLevel: MAX_OPERATOR_LEVEL,
      weaponRanks: weaponRanksForEssencePreset("flawless", 0, skillCount),
    };
  }
  if (profile.source === "benchmark_56") {
    const skillCount = weaponSkillCountFor(weaponId);
    return {
      weaponLevel: MAX_OPERATOR_LEVEL,
      weaponRanks: weaponRanksForEssencePreset("flawless", MAX_POTENTIAL, skillCount),
    };
  }
  if (profile.source === "protocol_lv85") {
    const skillCount = weaponSkillCountFor(weaponId);
    return {
      weaponLevel: PROTOCOL_LV85_LEVEL,
      weaponRanks: weaponRanksForEssencePreset("flawless", 0, skillCount),
    };
  }

  const rosterEntry = profile.roster?.[slot.operatorId];
  const plannedGoal =
    profile.rosterStage === "planned" ? profile.plannedGoals?.[slot.operatorId] : undefined;
  const defaultRanks = defaultBaselineWeaponRanks(weaponId);
  const skillCount = weaponSkillCountFor(weaponId);
  const armoryEntry = weaponId ? profile.weapons?.[weaponId] : undefined;
  const plannedLv =
    profile.rosterStage === "planned" &&
    plannedGoal?.includeWeapon &&
    (!plannedGoal.weaponId || plannedGoal.weaponId === weaponId)
      ? plannedGoal.weaponLevel
      : undefined;

  if (armoryEntry?.owned) {
    return resolveWeaponStatsForPoolEntry(
      weaponId,
      armoryEntry,
      "roster",
      profile.rosterStage,
      plannedLv,
    );
  }
  const rosterWeaponId = resolveValidRosterWeaponId(slot.operatorId, rosterEntry);
  if (
    slot.weaponOverride === null &&
    rosterEntry?.owned &&
    rosterWeaponId !== null &&
    rosterWeaponId === weaponId
  ) {
    return resolveWeaponStatsForPoolEntry(
      weaponId,
      {
        level: rosterEntry.weaponLevel,
        ranks: rosterEntry.weaponRanks ?? defaultRanks,
      },
      "roster",
      profile.rosterStage,
      plannedLv,
    );
  }
  if (profile.rosterStage === "maxed") {
    return {
      weaponLevel: MAX_OPERATOR_LEVEL,
      weaponRanks: weaponRanksForEssencePreset("flawless", 0, skillCount),
    };
  }
  return {
    weaponLevel:
      plannedLv !== undefined ? clampInt(plannedLv, 1, MAX_OPERATOR_LEVEL, MAX_OPERATOR_LEVEL) : MAX_OPERATOR_LEVEL,
    weaponRanks: defaultRanks,
  };
}

export function applyProgressionSourceToSquad(
  squad: CombatPlannerState["squad"],
  source: ProgressionSource,
  roster?: Readonly<Partial<Record<OperatorId, CombatRosterEntry>>>,
  opts?: {
    materializeRosterWeapon?: boolean;
    weapons?: CombatWeaponMap;
    rosterStage?: RosterStage;
    plannedGoals?: CombatPlannedGoalMap;
  },
): CombatPlannerState["squad"] {
  if (source === "custom") {
    return mapTuple4(squad, (s) => ({ ...s }));
  }
  const profile: ProgressionProfile = {
    source,
    rosterStage: opts?.rosterStage ?? "actual",
    roster,
    weapons: opts?.weapons,
    plannedGoals: opts?.plannedGoals,
  };
  if (source === "roster") {
    const stage = profile.rosterStage;
    return mapTuple4(squad, (slot) => {
      const r = roster?.[slot.operatorId];
      const plannedGoal = stage === "planned" ? opts?.plannedGoals?.[slot.operatorId] : undefined;
      const effectiveWeaponId = resolveEffectiveRosterWeaponId(slot, r, plannedGoal);
      const { weaponLevel, weaponRanks } = resolveWeaponProgressionForSlot(
        effectiveWeaponId,
        slot,
        profile,
      );
      if (stage === "maxed") {
        const rosterWeapon =
          opts?.materializeRosterWeapon && slot.weaponOverride === null
            ? resolveValidRosterWeaponId(slot.operatorId, r)
            : null;
        return {
          ...slot,
          elite: MAX_ELITE_STAGE,
          level: MAX_OPERATOR_LEVEL,
          potential: r?.owned ? clampPotential(r.potential, 0) : 0,
          skillLevels: [MAX_SKILL_LEVEL, MAX_SKILL_LEVEL, MAX_SKILL_LEVEL, MAX_SKILL_LEVEL],
          weaponLevel,
          weaponRanks,
          equipForge: MAX_EQUIP_FORGE,
          ...(rosterWeapon ? { weaponOverride: rosterWeapon } : {}),
        };
      }
      if (!r?.owned) {
        if (plannedGoal) {
          const { level, stage: elite } = clampStageAndLevel(
            plannedGoal.level,
            plannedGoal.elite,
            MAX_OPERATOR_LEVEL,
            MAX_ELITE_STAGE,
          );
          return {
            ...slot,
            elite,
            level,
            potential: 0,
            skillLevels: clampSkillsForElite(plannedGoal.skills, elite, MAX_SKILL_LEVEL),
            weaponLevel,
            weaponRanks,
            equipForge: MAX_EQUIP_FORGE,
          };
        }
        return {
          ...slot,
          elite: MAX_ELITE_STAGE,
          level: MAX_OPERATOR_LEVEL,
          potential: 0,
          skillLevels: [MAX_SKILL_LEVEL, MAX_SKILL_LEVEL, MAX_SKILL_LEVEL, MAX_SKILL_LEVEL],
          weaponLevel,
          weaponRanks,
          equipForge: MAX_EQUIP_FORGE,
        };
      }
      const actualStage = clampStageAndLevel(r.level, r.elite, slot.level, slot.elite);
      let elite = actualStage.stage;
      let level = actualStage.level;
      let skillLevels = clampSkillsForElite(r.skills, elite, MAX_SKILL_LEVEL);
      if (plannedGoal) {
        const goalStage = clampStageAndLevel(plannedGoal.level, plannedGoal.elite, level, elite);
        elite = Math.max(elite, goalStage.stage);
        level = Math.max(level, goalStage.level);
        const goalSkills = clampSkillsForElite(plannedGoal.skills, elite, MAX_SKILL_LEVEL);
        skillLevels = mapTuple4(skillLevels, (lv, i) => Math.max(lv, goalSkills[i]));
      }
      const validPlannedWeapon =
        plannedGoal?.includeWeapon && plannedGoal.weaponId
          ? resolveValidRosterWeaponId(slot.operatorId, {
              ...r,
              weaponId: plannedGoal.weaponId,
            })
          : null;
      const rosterWeapon =
        opts?.materializeRosterWeapon && slot.weaponOverride === null
          ? (validPlannedWeapon ?? resolveValidRosterWeaponId(slot.operatorId, r))
          : null;
      const rosterEquips =
        opts?.materializeRosterWeapon &&
        slot.suitOverride === null &&
        slot.equipOverrides.every((ov) => ov === null)
          ? resolveValidRosterEquipIds(r)
          : null;
      return {
        ...slot,
        elite,
        level,
        potential: clampPotential(r.potential, 0),
        skillLevels,
        weaponLevel,
        weaponRanks,
        equipForge: clampEquipForge(r.equipForge, MAX_EQUIP_FORGE),
        ...(rosterWeapon ? { weaponOverride: rosterWeapon } : {}),
        ...(rosterEquips ? { equipOverrides: rosterEquips } : {}),
      };
    });
  }
  if (source === "protocol_lv85") {
    return mapTuple4(squad, (slot) => ({
      ...slot,
      elite: MAX_ELITE_STAGE,
      level: PROTOCOL_LV85_LEVEL,
      potential: 0,
      skillLevels: [...PROTOCOL_LV85_SKILLS] as [number, number, number, number],
      weaponLevel: PROTOCOL_LV85_LEVEL,
      weaponRanks: weaponRanksFromRefine(1),
      equipForge: MAX_EQUIP_FORGE,
    }));
  }
  const is56 = source === "benchmark_56";
  return mapTuple4(squad, (slot) => ({
    ...slot,
    elite: MAX_ELITE_STAGE,
    level: MAX_OPERATOR_LEVEL,
    potential: (is56 ? MAX_POTENTIAL : 0) as 0 | 1 | 2 | 3 | 4 | 5,
    skillLevels: [MAX_SKILL_LEVEL, MAX_SKILL_LEVEL, MAX_SKILL_LEVEL, MAX_SKILL_LEVEL],
    weaponLevel: MAX_OPERATOR_LEVEL,
    weaponRanks: weaponRanksFromRefine(is56 ? 6 : 1),
    equipForge: MAX_EQUIP_FORGE,
  }));
}
