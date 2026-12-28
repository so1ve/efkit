import { compute_combat_panels_json } from "#lib/wasm/combat/endfield_combat_solver.js";
import type { ComputePanelsResponse, SlotLoadoutInput } from "./types";
import { combatWasm } from "./wasm";

export const ensureWasmReady = () => combatWasm.ensureReady();

export function computeCombatPanelsSync(
  squad: readonly SlotLoadoutInput[],
): ComputePanelsResponse {
  if (!combatWasm.isReady()) {
    throw new Error("Combat WASM 尚未初始化");
  }
  return JSON.parse(
    compute_combat_panels_json(JSON.stringify({ squad })),
  ) as ComputePanelsResponse;
}
