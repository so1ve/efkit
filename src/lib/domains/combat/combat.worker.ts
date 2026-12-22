import { createBirpc } from "birpc";
import {
  compute_combat_panels_json,
  compute_combat_tables_json,
  initThreadPool,
  mark_thread_pool_ready,
  replay_combat_json,
  solve_combat_json,
} from "#lib/wasm/endfield_solver.js";
import { ensureWasmReady } from "#lib/wasm-loader";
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
  solve(
    request: CombatSolveRequest,
  ): Promise<{ response: CombatSolveResponse; wasmElapsedMs: number }>;
  replay(request: CombatReplayRequest): Promise<CombatReplayResponse>;
  tables(request: CombatTablesRequest): Promise<CombatTablesResponse>;
  panels(request: ComputePanelsRequest): Promise<ComputePanelsResponse>;
}

let workerReadyPromise: Promise<void> | null = null;

async function ensureWorkerReady(): Promise<void> {
  if (!workerReadyPromise) {
    workerReadyPromise = (async () => {
      await ensureWasmReady();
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

function roundMs(t0: number): number {
  return Math.round((performance.now() - t0) * 10) / 10;
}

const api: CombatWorkerApi = {
  async warm() {
    await ensureWorkerReady();
  },

  async solve(request) {
    await ensureWorkerReady();
    const t0 = performance.now();
    const response = JSON.parse(
      solve_combat_json(JSON.stringify(request)),
    ) as CombatSolveResponse;
    return { response, wasmElapsedMs: roundMs(t0) };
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
};

interface WorkerMessagePort {
  postMessage(data: unknown): void;
  addEventListener(type: "message", listener: (event: MessageEvent) => void): void;
  removeEventListener(type: "message", listener: (event: MessageEvent) => void): void;
}

const workerScope = self as unknown as WorkerMessagePort;
const listenerMap = new WeakMap<(data: unknown) => void, (event: MessageEvent) => void>();

createBirpc<Record<string, never>, CombatWorkerApi>(api, {
  post: (data) => workerScope.postMessage(data),
  on: (fn) => {
    const handler = (event: MessageEvent) => fn(event.data);
    listenerMap.set(fn, handler);
    workerScope.addEventListener("message", handler);
  },
  off: (fn) => {
    const handler = listenerMap.get(fn);
    if (handler) {
      workerScope.removeEventListener("message", handler);
      listenerMap.delete(fn);
    }
  },
});
