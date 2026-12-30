import {
  compute_combat_panels_json,
  compute_combat_tables_json,
  get_enemy_hp_curve_json,
  initThreadPool,
  mark_thread_pool_ready,
  replay_combat_json,
  solve_combat_json,
} from "#lib/wasm/combat/endfield_combat_solver.js";
import { exposeWorkerRpc } from "#lib/utils/worker-rpc";
import { combatWasm } from "./wasm";
import type {
  CombatReplayRequest,
  CombatReplayResponse,
  CombatSolveRequest,
  CombatSolveResponse,
  CombatTablesRequest,
  CombatTablesResponse,
  ComputePanelsRequest,
  ComputePanelsResponse,
} from "./types";

export interface CombatWorkerApi {
  warm(): Promise<void>;
  solve(request: CombatSolveRequest): Promise<CombatSolveResponse>;
  replay(request: CombatReplayRequest): Promise<CombatReplayResponse>;
  tables(request: CombatTablesRequest): Promise<CombatTablesResponse>;
  panels(request: ComputePanelsRequest): Promise<ComputePanelsResponse>;
  enemyHpCurve(enemyId: string): Promise<number[]>;
}

let workerReadyPromise: Promise<void> | null = null;

async function ensureWorkerReady(): Promise<void> {
  if (!workerReadyPromise) {
    workerReadyPromise = (async () => {
      await combatWasm.ensureReady();
      if (
        typeof SharedArrayBuffer !== "undefined" &&
        self.crossOriginIsolated &&
        typeof initThreadPool === "function"
      ) {
        const threads = Math.max(1, Math.min(navigator.hardwareConcurrency || 4, 8));
        try {
          await initThreadPool(threads);
          mark_thread_pool_ready();
        } catch (err) {
          console.warn(
            "Failed to initialize WASM Rayon thread pool; continuing sequentially:",
            err,
          );
        }
      }
    })().catch((err: unknown) => {
      workerReadyPromise = null;
      throw err;
    });
  }
  await workerReadyPromise;
}

const api: CombatWorkerApi = {
  async warm() {
    await ensureWorkerReady();
  },

  async solve(request) {
    await ensureWorkerReady();
    return JSON.parse(
      solve_combat_json(JSON.stringify(request)),
    ) as CombatSolveResponse;
  },

  async replay(request) {
    await ensureWorkerReady();
    return JSON.parse(
      replay_combat_json(JSON.stringify(request)),
    ) as CombatReplayResponse;
  },

  async tables(request) {
    await ensureWorkerReady();
    return JSON.parse(
      compute_combat_tables_json(JSON.stringify(request)),
    ) as CombatTablesResponse;
  },

  async panels(request) {
    await ensureWorkerReady();
    return JSON.parse(
      compute_combat_panels_json(JSON.stringify(request)),
    ) as ComputePanelsResponse;
  },

  async enemyHpCurve(enemyId) {
    await ensureWorkerReady();
    return JSON.parse(get_enemy_hp_curve_json(enemyId)) as number[];
  },
};

exposeWorkerRpc<CombatWorkerApi>(api);
