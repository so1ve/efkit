import type { SegmentedOption } from "#lib/components/ui/SegmentedControl.svelte";
import type { GoalPresetId } from "#lib/domains/planner/constants";
import { applyGoalPreset, sanitizeGoal, type UpgradeGoal } from "#lib/domains/planner/goal";
import type { OperatorProfileEntry } from "#lib/domains/roster/profile";
import type { WeaponProgressMap } from "#lib/domains/roster/weapons";

export interface GoalPresetMeta {
  readonly id: GoalPresetId;
  readonly label: string;
  readonly hint: string;
}

export const GOAL_PRESETS: readonly GoalPresetMeta[] = [
  { id: "combat_80", label: "主力 80", hint: "精三 Lv.80 / 四技能 Lv.9 / 武器 Lv.80" },
  { id: "core_m3", label: "80 精四专三", hint: "精四 Lv.80 / 战技+终结专三 / 武器突四 Lv.80" },
  { id: "grad_90", label: "90 满配", hint: "精四 Lv.90 / 四技能全专三 / 武器 Lv.90" },
  { id: "base_e4", label: "基建精四", hint: "精四 Lv.80 + 基建技能节点（不升战技与武器）" },
];

export const GOAL_PRESET_OPTIONS: readonly SegmentedOption<GoalPresetId>[] = GOAL_PRESETS.map(
  (p) => ({
    value: p.id,
    label: p.label,
    title: p.hint,
  }),
);

export function detectMatchingPreset(
  goal: UpgradeGoal,
  rosterEntry?: OperatorProfileEntry,
  weapons?: Readonly<WeaponProgressMap>,
): GoalPresetId | null {
  for (const p of GOAL_PRESETS) {
    const cand = sanitizeGoal(applyGoalPreset(goal, p.id, rosterEntry, weapons));
    const sameSkills = cand.targetSkills.every((v, i) => v === goal.targetSkills[i]);
    const sameWeapon =
      cand.includeWeapon === goal.includeWeapon &&
      (!cand.includeWeapon ||
        (cand.targetWeaponLevel === goal.targetWeaponLevel &&
          cand.targetWeaponBreak === goal.targetWeaponBreak));
    if (
      cand.targetLevel === goal.targetLevel &&
      cand.targetElite === goal.targetElite &&
      sameSkills &&
      cand.includeTalents === goal.includeTalents &&
      cand.includeAttributes === goal.includeAttributes &&
      cand.includeBaseSkills === goal.includeBaseSkills &&
      sameWeapon
    ) {
      return p.id;
    }
  }
  return null;
}
