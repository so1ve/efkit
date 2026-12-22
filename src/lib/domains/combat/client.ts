import {
  compute_combat_panels_json,
  compute_combat_tables_json,
  replay_combat_json,
  solve_combat_json,
} from "#lib/wasm/endfield_solver.js";
import {
  ensureWasmReady,
  getCompiledWasmModule,
  initWasmSync,
  isWasmReady,
} from "#lib/wasm-loader";
import type {
  CombatReplayRequest,
  CombatReplayResponse,
  CombatSolveRequest,
  CombatSolveResponse,
  CombatTablesRequest,
  CombatTablesResponse,
  ComputePanelsResponse,
  SlotLoadoutInput,
} from "./types";

export {
  ensureWasmReady,
  getCompiledWasmModule,
  initWasmSync,
  isWasmReady,
};

function assertWasmReady(): void {
  if (!isWasmReady()) {
    throw new Error("Combat WASM 尚未初始化");
  }
}

export function computeCombatPanelsSync(
  squad: readonly SlotLoadoutInput[],
): ComputePanelsResponse {
  assertWasmReady();
  return JSON.parse(
    compute_combat_panels_json(JSON.stringify({ squad })),
  ) as ComputePanelsResponse;
}

export function solveCombatSync(req: CombatSolveRequest): CombatSolveResponse {
  assertWasmReady();
  return JSON.parse(solve_combat_json(JSON.stringify(req))) as CombatSolveResponse;
}

export function replayCombatSync(req: CombatReplayRequest): CombatReplayResponse {
  assertWasmReady();
  return JSON.parse(replay_combat_json(JSON.stringify(req))) as CombatReplayResponse;
}

export function computeCombatTablesSync(
  req: CombatTablesRequest,
): CombatTablesResponse {
  assertWasmReady();
  return JSON.parse(
    compute_combat_tables_json(JSON.stringify(req)),
  ) as CombatTablesResponse;
}
