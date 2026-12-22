import { createBirpc } from "birpc";
import {
  combat_exec_solve_shard_json,
  combat_seed_worker_env_json,
  combat_solve_session_resume_json,
  combat_solve_session_start_json,
  compute_combat_panels_json,
  compute_combat_tables_json,
  replay_combat_json,
} from "#lib/wasm/endfield_solver.js";
import { ensureWasmReady } from "#lib/wasm-loader";
import type {
  CombatReplayRequest,
  CombatReplayResponse,
  CombatSolveResponse,
  CombatTablesRequest,
  CombatTablesResponse,
  ComputePanelsRequest,
  ComputePanelsResponse,
} from "./types";

export type SessionStepResult =
  | { done: false; taskJsons: string[]; wasmElapsedMs: number }
  | { done: true; response: CombatSolveResponse; wasmElapsedMs: number };

export interface CombatWorkerApi {
  sessionStart(
    sessionId: number,
    requestJson: string,
    wasmModule?: WebAssembly.Module,
  ): Promise<SessionStepResult>;
  sessionResume(
    sessionId: number,
    resultsJson: string,
  ): Promise<SessionStepResult>;
  seedEnv(
    sessionId: number,
    requestJson: string,
    wasmModule?: WebAssembly.Module,
  ): Promise<{ wasmElapsedMs: number }>;
  execShard(
    sessionId: number,
    taskJson: string,
    requestJson?: string,
    wasmModule?: WebAssembly.Module,
  ): Promise<{ payloadJson: string; wasmElapsedMs: number }>;
  computePanels(
    request: ComputePanelsRequest,
    wasmModule?: WebAssembly.Module,
  ): Promise<ComputePanelsResponse>;
  replay(
    request: CombatReplayRequest,
    wasmModule?: WebAssembly.Module,
  ): Promise<CombatReplayResponse>;
  computeTables(
    request: CombatTablesRequest,
    wasmModule?: WebAssembly.Module,
  ): Promise<CombatTablesResponse>;
}

interface RawCoordinatorStep {
  ok: boolean;
  error?: string;
  done: boolean;
  tasks?: unknown[];
  response?: CombatSolveResponse;
}

let seededSessionId = 0;

function roundMs(t0: number): number {
  return Math.round((performance.now() - t0) * 10) / 10;
}

function parseCoordinatorStep(raw: string, wasmElapsedMs: number): SessionStepResult {
  const step = JSON.parse(raw) as RawCoordinatorStep;
  if (!step.ok) {
    throw new Error(step.error ?? "Rust WASM 分片会话执行异常");
  }
  if (step.done) {
    if (!step.response || !step.response.ok) {
      throw new Error(step.response?.error ?? "Rust WASM 战斗求解返回异常");
    }
    return { done: true, response: step.response, wasmElapsedMs };
  }
  const taskJsons = (step.tasks ?? []).map((t) => JSON.stringify(t));
  return { done: false, taskJsons, wasmElapsedMs };
}

function ensureSessionSeeded(sessionId: number, requestJson?: string): void {
  if (seededSessionId === sessionId) return;
  if (!requestJson) {
    throw new Error(`Worker 缺少会话 ${sessionId} 的初始化上下文`);
  }
  const parsed = JSON.parse(
    combat_seed_worker_env_json(sessionId, requestJson),
  ) as { ok?: boolean; error?: string };
  if (!parsed.ok) {
    throw new Error(parsed.error ?? "Worker 上下文初始化失败");
  }
  seededSessionId = sessionId;
}

const api: CombatWorkerApi = {
  async sessionStart(sessionId, requestJson, wasmModule) {
    await ensureWasmReady(wasmModule);
    const t0 = performance.now();
    const raw = combat_solve_session_start_json(sessionId, requestJson);
    const wasmElapsedMs = roundMs(t0);
    seededSessionId = sessionId;
    return parseCoordinatorStep(raw, wasmElapsedMs);
  },

  async sessionResume(sessionId, resultsJson) {
    await ensureWasmReady();
    const t0 = performance.now();
    const raw = combat_solve_session_resume_json(sessionId, resultsJson);
    return parseCoordinatorStep(raw, roundMs(t0));
  },

  async seedEnv(sessionId, requestJson, wasmModule) {
    await ensureWasmReady(wasmModule);
    const t0 = performance.now();
    ensureSessionSeeded(sessionId, requestJson);
    return { wasmElapsedMs: roundMs(t0) };
  },

  async execShard(sessionId, taskJson, requestJson, wasmModule) {
    await ensureWasmReady(wasmModule);
    const t0 = performance.now();
    ensureSessionSeeded(sessionId, requestJson);
    const raw = combat_exec_solve_shard_json(sessionId, taskJson);
    const parsed = JSON.parse(raw) as { error?: unknown };
    if (typeof parsed.error === "string") {
      throw new Error(parsed.error || "Worker 分片求解异常");
    }
    return { payloadJson: raw, wasmElapsedMs: roundMs(t0) };
  },

  async computePanels(request, wasmModule) {
    await ensureWasmReady(wasmModule);
    return JSON.parse(
      compute_combat_panels_json(JSON.stringify(request)),
    ) as ComputePanelsResponse;
  },

  async replay(request, wasmModule) {
    await ensureWasmReady(wasmModule);
    return JSON.parse(
      replay_combat_json(JSON.stringify(request)),
    ) as CombatReplayResponse;
  },

  async computeTables(request, wasmModule) {
    await ensureWasmReady(wasmModule);
    return JSON.parse(
      compute_combat_tables_json(JSON.stringify(request)),
    ) as CombatTablesResponse;
  },
};

const workerScope = self as unknown as {
  postMessage(message: unknown): void;
  addEventListener(type: "message", listener: (event: MessageEvent) => void): void;
};

createBirpc<Record<string, never>, CombatWorkerApi>(api, {
  post: (data) => workerScope.postMessage(data),
  on: (fn) => {
    workerScope.addEventListener("message", (event) => fn(event.data));
  },
});
