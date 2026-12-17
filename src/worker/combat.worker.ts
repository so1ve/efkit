import init, { solve_combat_json } from "../wasm/endfield_solver.js";
import {
  applyRustCombatResponseToSquad,
  buildCombatSolveRequest,
  optimizeSquadLoadoutsDirect,
  type CombatPlannerState,
  type CombatWasmMode,
  type RotationStepSpec,
  type RustCombatSolveResponse,
} from "../lib/combat";

let initialized: Promise<unknown> | null = null;

function ensureWasmReady(): Promise<unknown> {
  if (!initialized) {
    initialized = init();
  }
  return initialized;
}

// Pre-warm WASM module immediately when worker boots off the main thread
void ensureWasmReady().catch(() => {
  initialized = null;
});

export interface CombatWorkerRequest {
  id: number;
  state: CombatPlannerState;
  mode: CombatWasmMode;
  presetTier?: "0+1" | "5+6";
  beamWidth?: number;
}

export interface CombatWorkerSuccess {
  id: number;
  ok: true;
  mode: CombatWasmMode;
  squad: CombatPlannerState["squad"];
  timeline: RotationStepSpec[] | null;
  wasmElapsedMs: number;
  totalElapsedMs: number;
  simsEvaluated: number;
  nodesVisited: number;
}

export interface CombatWorkerFailure {
  id: number;
  ok: false;
  error: string;
}

export type CombatWorkerMessage = CombatWorkerSuccess | CombatWorkerFailure;

self.onmessage = async (event: MessageEvent<CombatWorkerRequest>) => {
  const { id, state, mode, presetTier, beamWidth } = event.data;
  const tStart = performance.now();
  try {
    await ensureWasmReady();
    const { workingSquad, request } = buildCombatSolveRequest(state, {
      mode,
      presetTier,
      beamWidth,
    });
    const tWasm0 = performance.now();
    const raw = solve_combat_json(JSON.stringify(request));
    const wasmElapsedMs = Math.round((performance.now() - tWasm0) * 10) / 10;
    const parsed = JSON.parse(raw) as RustCombatSolveResponse;
    if (!parsed.ok) {
      throw new Error(parsed.error ?? "Rust WASM 战斗求解返回异常");
    }
    const { squad: wasmSquad, timeline } = applyRustCombatResponseToSquad(
      workingSquad,
      parsed
    );
    const squad =
      mode === "optimize_gear" &&
      state.startMode === "cold" &&
      (state.tolerancePct ?? 0) > 0
        ? optimizeSquadLoadoutsDirect(
            { ...state, squad: wasmSquad },
            {
              presetTier,
              ceilingSeedSquad: wasmSquad,
            }
          )
        : wasmSquad;
    const totalElapsedMs = Math.round((performance.now() - tStart) * 10) / 10;
    const msg: CombatWorkerSuccess = {
      id,
      ok: true,
      mode,
      squad,
      timeline,
      wasmElapsedMs,
      totalElapsedMs,
      simsEvaluated: parsed.sims_evaluated,
      nodesVisited: parsed.nodes_visited,
    };
    self.postMessage(msg);
  } catch (err) {
    const fail: CombatWorkerFailure = {
      id,
      ok: false,
      error: err instanceof Error ? err.message : String(err),
    };
    self.postMessage(fail);
  }
};
