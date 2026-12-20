import init, {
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

self.onmessageerror = () => {
  const fail: CombatWorkerFailure = {
    id: -1,
    ok: false,
    error: "战斗求解请求反序列化失败，请重试",
  };
  self.postMessage(fail);
};

self.onmessage = async (event: MessageEvent<CombatWorkerRequest>) => {
  const { id, request, wasmModule } = event.data;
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
