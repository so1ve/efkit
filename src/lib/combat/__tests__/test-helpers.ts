import { expect } from "vitest";
import {
  COMBAT_SQUAD_PRESETS,
  createDefaultCombatState,
  type CombatPlannerState,
} from "../index";

export function stateForPreset(presetId: string): CombatPlannerState {
  const preset = COMBAT_SQUAD_PRESETS.find((p) => p.id === presetId);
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
