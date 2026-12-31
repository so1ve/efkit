import { clamp, clampInt, mapTuple4 } from "#lib/utils/math";

export const MAX_ELITE_STAGE = 4;
export const MAX_OPERATOR_LEVEL = 90;
export const MAX_SKILL_LEVEL = 12;
export const MAX_POTENTIAL = 5;
export const MAX_EQUIP_FORGE = 3;

export const LEVEL_MILESTONES = [1, 20, 40, 60, 80, MAX_OPERATOR_LEVEL] as const;
export const ELITE_MAX_LEVEL = [20, 40, 60, 80, MAX_OPERATOR_LEVEL] as const;
export const ELITE_MIN_LEVEL = [1, 20, 40, 60, 80] as const;
export const ELITE_MAX_SKILL = [1, 3, 6, 9, MAX_SKILL_LEVEL] as const;

export type OperatorPotential = 0 | 1 | 2 | 3 | 4 | 5;
export type EquipForgeLevel = 0 | 1 | 2 | 3;
export type WeaponEssencePreset = "flawless" | "transitional" | "none" | "custom";

export function minBreakForLevel(lv: number): number {
  if (lv > 80) return 4;
  if (lv > 60) return 3;
  if (lv > 40) return 2;
  if (lv > 20) return 1;
  return 0;
}

export function maxSkillForElite(elite: number): number {
  return ELITE_MAX_SKILL[clampInt(elite, 0, MAX_ELITE_STAGE, 0)];
}

export function clampStageAndLevel(
  rawLevel: unknown,
  rawStage: unknown,
  defaultLevel: number,
  defaultStage?: number,
): { level: number; stage: number } {
  const stageFallback = defaultStage ?? minBreakForLevel(defaultLevel);
  const stageIn = clampInt(rawStage, 0, MAX_ELITE_STAGE, stageFallback);
  const levelIn =
    typeof rawLevel === "number" && Number.isFinite(rawLevel)
      ? Math.round(rawLevel)
      : defaultLevel;
  const clampedLv = clampInt(levelIn, 1, MAX_OPERATOR_LEVEL, defaultLevel);
  const stage = Math.max(minBreakForLevel(clampedLv), stageIn);
  const level = clampInt(
    clampedLv,
    ELITE_MIN_LEVEL[stage],
    ELITE_MAX_LEVEL[stage],
    ELITE_MIN_LEVEL[stage],
  );
  return { level, stage };
}

export function clampSkillsForElite(
  rawSkills: unknown,
  elite: number,
  fallbackSkill?: number,
): [number, number, number, number] {
  const cap = maxSkillForElite(elite);
  const fb = clampInt(fallbackSkill ?? cap, 1, cap, cap);
  if (!Array.isArray(rawSkills) || rawSkills.length !== 4) {
    return [fb, fb, fb, fb];
  }
  return mapTuple4(
    rawSkills as [unknown, unknown, unknown, unknown],
    (v) => clampInt(v, 1, cap, fb),
  );
}

export function clampPotential(
  raw: unknown,
  fallback: OperatorPotential = 0,
): OperatorPotential {
  return clampInt(raw, 0, MAX_POTENTIAL, fallback) as OperatorPotential;
}

export function clampEquipForge(
  raw: unknown,
  fallback: EquipForgeLevel = MAX_EQUIP_FORGE,
): EquipForgeLevel {
  return clampInt(raw, 0, MAX_EQUIP_FORGE, fallback) as EquipForgeLevel;
}

export function clampWeaponRanks(
  raw: unknown,
  fallback: readonly [number, number, number] = [9, 9, 4],
): [number, number, number] {
  if (!Array.isArray(raw)) {
    return [fallback[0], fallback[1], fallback[2]];
  }
  return [
    clampInt(raw[0], 1, 9, fallback[0]),
    clampInt(raw[1], 1, 9, fallback[1]),
    clampInt(raw[2], 1, 9, fallback[2]),
  ];
}

const ESSENCE_BASE_3: Record<
  Exclude<WeaponEssencePreset, "custom">,
  readonly [number, number, number]
> = {
  flawless: [9, 9, 4],
  transitional: [6, 6, 2],
  none: [4, 4, 1],
};

const ESSENCE_BASE_2: Record<
  Exclude<WeaponEssencePreset, "custom">,
  readonly [number, number, number]
> = {
  flawless: [9, 4, 1],
  transitional: [6, 2, 1],
  none: [4, 1, 1],
};

export function weaponRanksFromRefine(
  refine: number,
  skillCount = 3,
): [number, number, number] {
  const pot = clampInt(refine - 1, 0, 5, 0);
  return skillCount === 2 ? [9, 4 + pot, 1] : [9, 9, 4 + pot];
}

export function decomposeWeaponRanks(
  ranks: readonly number[],
  skillCount = 3,
): {
  potential: OperatorPotential;
  essencePreset: WeaponEssencePreset;
  ess3: number;
  ranks: [number, number, number];
} {
  const r0 = clampInt(ranks[0], 1, 9, 9);
  const r1 = clampInt(ranks[1], 1, 9, skillCount === 2 ? 4 : 9);
  const r2 = clampInt(ranks[2], 1, 9, skillCount === 2 ? 1 : 4);

  if (skillCount === 2) {
    const essLast = r0 >= 8 ? clamp(r1 - 1, 0, 3) : r0 <= 4 ? 0 : clamp(r1 - 1, 0, 1);
    const potential = clamp(r1 - 1 - essLast, 0, 5) as OperatorPotential;
    let essencePreset: WeaponEssencePreset = "custom";
    for (const [k, [b0, b1]] of Object.entries(ESSENCE_BASE_2) as [
      Exclude<WeaponEssencePreset, "custom">,
      readonly [number, number, number],
    ][]) {
      if (r0 === b0 && r1 === b1 + potential) {
        essencePreset = k;
        break;
      }
    }
    return { potential, essencePreset, ess3: essLast, ranks: [r0, r1, r2] };
  }

  const ess3 =
    r0 >= 8 && r1 >= 8
      ? clamp(r2 - 1, 0, 3)
      : r0 <= 4 && r1 <= 4
        ? 0
        : clamp(r2 - 1, 0, 1);
  const potential = clamp(r2 - 1 - ess3, 0, 5) as OperatorPotential;
  let essencePreset: WeaponEssencePreset = "custom";
  for (const [k, [b0, b1, b2]] of Object.entries(ESSENCE_BASE_3) as [
    Exclude<WeaponEssencePreset, "custom">,
    readonly [number, number, number],
  ][]) {
    if (r0 === b0 && r1 === b1 && r2 === b2 + potential) {
      essencePreset = k;
      break;
    }
  }
  return { potential, essencePreset, ess3, ranks: [r0, r1, r2] };
}

export function weaponRanksForEssencePreset(
  preset: Exclude<WeaponEssencePreset, "custom">,
  potential: number,
  skillCount = 3,
): [number, number, number] {
  const pot = clampInt(potential, 0, 5, 0);
  if (skillCount === 2) {
    const [b0, b1, b2] = ESSENCE_BASE_2[preset];
    return [b0, b1 + pot, b2];
  }
  const [b0, b1, b2] = ESSENCE_BASE_3[preset];
  return [b0, b1, b2 + pot];
}

export function weaponRanksForPotential(
  potential: number,
  prevRanks?: readonly number[],
  skillCount = 3,
): [number, number, number] {
  const pot = clampInt(potential, 0, 5, 0);
  if (!prevRanks) {
    return weaponRanksForEssencePreset("flawless", pot, skillCount);
  }
  const { essencePreset, ess3, ranks } = decomposeWeaponRanks(prevRanks, skillCount);
  if (essencePreset !== "custom") {
    return weaponRanksForEssencePreset(essencePreset, pot, skillCount);
  }
  return skillCount === 2
    ? [ranks[0], clamp(1 + ess3 + pot, 1, 9), ranks[2]]
    : [ranks[0], ranks[1], clamp(1 + ess3 + pot, 1, 9)];
}

export function isWeaponEssenceFlawless(
  ranks: readonly number[],
  skillCount = 3,
): boolean {
  const info = decomposeWeaponRanks(ranks, skillCount);
  return info.essencePreset === "flawless" || (info.ranks[0] === 9 && (skillCount === 2 || info.ranks[1] === 9) && info.ess3 >= 3);
}

export function formatPotentialLabel(pot: number): string {
  return pot >= 5 ? "满潜" : `${pot}潜`;
}
