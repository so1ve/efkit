import { expect } from "vitest";
import {
  createDefaultCombatState,
  getCombatPresetById,
  type CombatPlannerState,
} from "#lib/domains/combat";

export function stateForPreset(presetId: string): CombatPlannerState {
  const preset = getCombatPresetById(presetId);
  expect(preset, `preset ${presetId} not found`).toBeTruthy();
  const base = createDefaultCombatState();
  return {
    ...base,
    presetId: preset!.id,
    pinnedMainControl: preset!.pinnedMainControl,
    squad: preset!.buildSquad(),
    customProgram: null,
  };
}
