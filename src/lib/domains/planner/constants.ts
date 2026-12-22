import { clampInt } from "#lib/utils/math";

export const LEVEL_MILESTONES = [1, 20, 40, 60, 80, 90] as const;
export const ELITE_MAX_LEVEL = [20, 40, 60, 80, 90] as const;
export const ELITE_MIN_LEVEL = [1, 20, 40, 60, 80] as const;
export const ELITE_MAX_SKILL = [1, 3, 6, 9, 12] as const;
export const DEFAULT_DAILY_SANITY = 200;

export type GoalPresetId = "combat_80" | "core_m3" | "grad_90" | "base_e4";

export function minBreakForLevel(lv: number): number {
  if (lv > 80) return 4;
  if (lv > 60) return 3;
  if (lv > 40) return 2;
  if (lv > 20) return 1;
  return 0;
}

export function maxSkillForElite(elite: number): number {
  return ELITE_MAX_SKILL[clampInt(elite, 0, 4, 0)];
}

export function formatSkillLevel(lv: number): string {
  if (lv === 10) return "专一";
  if (lv === 11) return "专二";
  if (lv === 12) return "专三";
  return `Lv.${lv}`;
}
