import init, {
  combat_exec_solve_shard_json,
  combat_seed_worker_env_json,
  combat_solve_session_resume_json,
  combat_solve_session_start_json,
  init_combat_catalog_json,
  initSync,
  solve_combat_v2_json,
} from "../wasm/endfield_solver.js";
import wasmUrl from "../wasm/endfield_solver_bg.wasm?url";
import {
  RAW_COMBAT_CATALOG_JSON,
  type CombatSolveV2Request,
  type CombatSolveV2Response,
} from "../lib/combat";

let wasmReady = false;
let initialized: Promise<void> | null = null;
let seededSessionId = 0;

function seedCatalog(): void {
  const res = JSON.parse(init_combat_catalog_json(RAW_COMBAT_CATALOG_JSON)) as {
    ok?: boolean;
    error?: string;
  };
  if (!res.ok) {
    throw new Error(res.error ?? "Rust 战斗数据目录初始化失败");
  }
  wasmReady = true;
}

function ensureWasmReady(precompiled?: WebAssembly.Module): Promise<void> {
  if (wasmReady) return Promise.resolve();
  if (precompiled) {
    initSync({ module: precompiled });
    seedCatalog();
    return Promise.resolve();
  }
  if (!initialized) {
    initialized = init({ module_or_path: wasmUrl })
      .then(() => {
        seedCatalog();
      })
      .catch((err: unknown) => {
        initialized = null;
        throw err;
      });
  }
  return initialized;
}

export interface CombatWorkerRequest {
  id: number;
  request: CombatSolveV2Request;
  wasmModule?: WebAssembly.Module;
}

export interface CombatWorkerSuccess {
  id: number;
  ok: true;
  response: CombatSolveV2Response;
  wasmElapsedMs: number;
  totalElapsedMs: number;
}

export interface CombatWorkerFailure {
  id: number;
  ok: false;
  error: string;
}

export type CombatWorkerMessage = CombatWorkerSuccess | CombatWorkerFailure;

export type CombatWorkerRpcRequest =
  | {
      cmd: "session_start";
      rpcId: number;
      sessionId: number;
      requestJson: string;
      wasmModule?: WebAssembly.Module;
    }
  | {
      cmd: "session_resume";
      rpcId: number;
      sessionId: number;
      resultsJson: string;
      wasmModule?: WebAssembly.Module;
    }
  | {
      cmd: "seed_env";
      rpcId: number;
      sessionId: number;
      requestJson: string;
      wasmModule?: WebAssembly.Module;
    }
  | {
      cmd: "exec_shard";
      rpcId: number;
      sessionId: number;
      taskJson: string;
      requestJson?: string;
      wasmModule?: WebAssembly.Module;
    };

export type CombatWorkerRpcResponse =
  | {
      cmd: "step_ok";
      rpcId: number;
      done: false;
      taskJsons: string[];
      wasmElapsedMs: number;
    }
  | {
      cmd: "step_ok";
      rpcId: number;
      done: true;
      response: CombatSolveV2Response;
      wasmElapsedMs: number;
    }
  | {
      cmd: "seed_ok";
      rpcId: number;
      wasmElapsedMs: number;
    }
  | {
      cmd: "shard_ok";
      rpcId: number;
      payloadJson: string;
      wasmElapsedMs: number;
    }
  | {
      cmd: "rpc_err";
      rpcId: number;
      error: string;
    };

type InboundWorkerPayload = CombatWorkerRequest | CombatWorkerRpcRequest;

interface RawCoordinatorStep {
  ok: boolean;
  error?: string;
  done: boolean;
  tasks?: unknown[];
  response?: CombatSolveV2Response;
}

function parseCoordinatorStep(
  rpcId: number,
  raw: string,
  wasmElapsedMs: number
): CombatWorkerRpcResponse {
  const step = JSON.parse(raw) as RawCoordinatorStep;
  if (!step.ok) {
    throw new Error(step.error ?? "Rust WASM 分片会话执行异常");
  }
  if (step.done) {
    if (!step.response || !step.response.ok) {
      throw new Error(step.response?.error ?? "Rust WASM 战斗求解返回异常");
    }
    return {
      cmd: "step_ok",
      rpcId,
      done: true,
      response: step.response,
      wasmElapsedMs,
    };
  }
  const taskJsons = (step.tasks ?? []).map((t) => JSON.stringify(t));
  return {
    cmd: "step_ok",
    rpcId,
    done: false,
    taskJsons,
    wasmElapsedMs,
  };
}

self.onmessageerror = () => {
  const fail: CombatWorkerFailure = {
    id: -1,
    ok: false,
    error: "战斗求解请求反序列化失败，请重试",
  };
  self.postMessage(fail);
};

self.onmessage = async (event: MessageEvent<InboundWorkerPayload>) => {
  const data = event.data;
  if ("cmd" in data) {
    const { rpcId, wasmModule } = data;
    try {
      await ensureWasmReady(wasmModule);
      if (data.cmd === "session_start") {
        const t0 = performance.now();
        const raw = combat_solve_session_start_json(
          data.sessionId,
          data.requestJson
        );
        const wasmElapsedMs = Math.round((performance.now() - t0) * 10) / 10;
        seededSessionId = data.sessionId;
        self.postMessage(parseCoordinatorStep(rpcId, raw, wasmElapsedMs));
        return;
      }
      if (data.cmd === "session_resume") {
        const t0 = performance.now();
        const raw = combat_solve_session_resume_json(
          data.sessionId,
          data.resultsJson
        );
        const wasmElapsedMs = Math.round((performance.now() - t0) * 10) / 10;
        self.postMessage(parseCoordinatorStep(rpcId, raw, wasmElapsedMs));
        return;
      }
      if (data.cmd === "seed_env") {
        const t0 = performance.now();
        if (seededSessionId !== data.sessionId) {
          const seedRaw = combat_seed_worker_env_json(
            data.sessionId,
            data.requestJson
          );
          if (!seedRaw.startsWith('{"ok":true')) {
            const parsed = JSON.parse(seedRaw) as { error?: string };
            throw new Error(parsed.error ?? "Worker 上下文初始化失败");
          }
          seededSessionId = data.sessionId;
        }
        const wasmElapsedMs = Math.round((performance.now() - t0) * 10) / 10;
        const okMsg: CombatWorkerRpcResponse = {
          cmd: "seed_ok",
          rpcId,
          wasmElapsedMs,
        };
        self.postMessage(okMsg);
        return;
      }
      if (data.cmd === "exec_shard") {
        const t0 = performance.now();
        if (seededSessionId !== data.sessionId) {
          if (!data.requestJson) {
            throw new Error(
              `Worker 缺少会话 ${data.sessionId} 的初始化上下文`
            );
          }
          const seedRaw = combat_seed_worker_env_json(
            data.sessionId,
            data.requestJson
          );
          if (!seedRaw.startsWith('{"ok":true')) {
            const parsed = JSON.parse(seedRaw) as { error?: string };
            throw new Error(parsed.error ?? "Worker 上下文初始化失败");
          }
          seededSessionId = data.sessionId;
        }
        const raw = combat_exec_solve_shard_json(data.sessionId, data.taskJson);
        if (raw.startsWith('{"error":')) {
          const parsed = JSON.parse(raw) as { error?: string };
          throw new Error(parsed.error ?? "Worker 分片求解异常");
        }
        const wasmElapsedMs = Math.round((performance.now() - t0) * 10) / 10;
        const okMsg: CombatWorkerRpcResponse = {
          cmd: "shard_ok",
          rpcId,
          payloadJson: raw,
          wasmElapsedMs,
        };
        self.postMessage(okMsg);
        return;
      }
    } catch (err) {
      const errMsg: CombatWorkerRpcResponse = {
        cmd: "rpc_err",
        rpcId,
        error: err instanceof Error ? err.message : String(err),
      };
      self.postMessage(errMsg);
    }
    return;
  }

  const { id, request, wasmModule } = data;
  const tStart = performance.now();
  try {
    await ensureWasmReady(wasmModule);
    const tWasm0 = performance.now();
    const raw = solve_combat_v2_json(JSON.stringify(request));
    const wasmElapsedMs = Math.round((performance.now() - tWasm0) * 10) / 10;
    const response = JSON.parse(raw) as CombatSolveV2Response;
    if (!response.ok) {
      throw new Error(response.error ?? "Rust WASM 战斗求解返回异常");
    }
    const totalElapsedMs = Math.round((performance.now() - tStart) * 10) / 10;
    const msg: CombatWorkerSuccess = {
      id,
      ok: true,
      response,
      wasmElapsedMs,
      totalElapsedMs,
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
