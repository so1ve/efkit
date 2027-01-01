import {
  compute_combat_panels_json,
  compute_combat_tables_json,
  get_enemy_hp_curve_json,
  initThreadPool,
  mark_thread_pool_ready,
  replay_combat_json,
  SolveSession,
} from "#lib/wasm/combat/endfield_combat_solver.js";
import { exposeWorkerRpc } from "#lib/utils/worker-rpc";
import { combatWasm } from "./wasm";
import type {
  CombatReplayRequest,
  CombatReplayResponse,
  CombatTablesRequest,
  CombatTablesResponse,
  ComputePanelsRequest,
  ComputePanelsResponse,
  SearchProgress,
  SolveQuery,
  SolveResponse,
} from "./types";

export interface CombatWorkerClientEvents {
  onSessionReady(
    sessionId: number,
    sharedBuffer: SharedArrayBuffer | null,
    cancelFlagPtr: number,
    cancelGeneration: number,
  ): void;
  onProgress(sessionId: number, progress: SearchProgress): void;
}

export interface CombatWorkerApi {
  warm(): Promise<void>;
  solveSession(sessionId: number, query: SolveQuery): Promise<SolveResponse>;
  cancelSession(sessionId: number): Promise<void>;
  replay(request: CombatReplayRequest): Promise<CombatReplayResponse>;
  tables(request: CombatTablesRequest): Promise<CombatTablesResponse>;
  panels(request: ComputePanelsRequest): Promise<ComputePanelsResponse>;
  enemyHpCurve(enemyId: string): Promise<number[]>;
}

const PROGRESS_COALESCE_MS = 65;
const CHUNK_WORK_UNITS_SINGLE = 1_200;
const CHUNK_WORK_UNITS_DISCOVERY = 500;

let workerReadyPromise: Promise<void> | null = null;
const activeSessions = new Map<number, SolveSession>();
const pendingCancels = new Set<number>();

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

function yieldEventLoop(): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

const api: CombatWorkerApi = {
  async warm() {
    await ensureWorkerReady();
  },

  async cancelSession(sessionId) {
    pendingCancels.add(sessionId);
    const live = activeSessions.get(sessionId);
    if (live) {
      live.cancel();
    }
  },

  async solveSession(sessionId, query) {
    await ensureWorkerReady();
    const session = new SolveSession(JSON.stringify(query));
    activeSessions.set(sessionId, session);
    const isDiscovery =
      query.teams.length > 1 ||
      query.teams.some((t) => t.members.kind === "complete");
    const chunkUnits = isDiscovery
      ? CHUNK_WORK_UNITS_DISCOVERY
      : CHUNK_WORK_UNITS_SINGLE;

    try {
      const mem = combatWasm.getMemory();
      const sab =
        typeof SharedArrayBuffer !== "undefined" &&
        mem &&
        mem.buffer instanceof SharedArrayBuffer
          ? mem.buffer
          : null;
      rpc.onSessionReady(
        sessionId,
        sab,
        session.cancel_flag_ptr(),
        session.cancel_generation(),
      );

      if (pendingCancels.has(sessionId)) {
        session.cancel();
      }

      let lastEmitAt = 0;
      let lastStage: SearchProgress["stage"] | null = null;
      while (!session.is_done()) {
        if (pendingCancels.has(sessionId)) {
          session.cancel();
        }
        const progress = JSON.parse(session.advance(chunkUnits)) as SearchProgress;
        const now = performance.now();
        if (
          progress.done ||
          progress.stage !== lastStage ||
          now - lastEmitAt >= PROGRESS_COALESCE_MS
        ) {
          rpc.onProgress(sessionId, progress);
          lastEmitAt = now;
          lastStage = progress.stage;
        }
        if (!progress.done) {
          await yieldEventLoop();
        }
      }

      return JSON.parse(session.result()) as SolveResponse;
    } finally {
      activeSessions.delete(sessionId);
      pendingCancels.delete(sessionId);
      session.free();
    }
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

const rpc = exposeWorkerRpc<CombatWorkerApi, CombatWorkerClientEvents>(api, {
  eventNames: ["onSessionReady", "onProgress"],
});
