import { createBirpc, type BirpcReturn } from "birpc";
import { registerWasmHotReload } from "#lib/wasm-hmr";
import CombatWorker from "./combat.worker?worker";
import type { CombatWorkerApi } from "./combat.worker";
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

export interface CombatSolveStats {
  wasmElapsedMs: number;
  totalElapsedMs: number;
  simsEvaluated: number;
}

interface WorkerHandle {
  worker: Worker;
  rpc: BirpcReturn<CombatWorkerApi, Record<string, never>>;
}

const RPC_TIMEOUT_MS = 120_000;

let workerHandle: WorkerHandle | null = null;
let wasmVersion = 0;
let solveSeq = 0;
let solveTail: Promise<void> = Promise.resolve();

function closeHandle(handle: WorkerHandle, err: Error): void {
  try {
    handle.rpc.$close(err);
  } catch {
    // ignore close errors
  }
  try {
    handle.worker.terminate();
  } catch {
    // ignore terminate errors
  }
}

export function disposeCombatWorker(reason = "战斗求解线程已释放"): void {
  if (!workerHandle) return;
  const handle = workerHandle;
  workerHandle = null;
  closeHandle(handle, new Error(reason));
}

export function invalidateCombatWorkerForWasm(version: number): void {
  if (version <= wasmVersion) return;
  wasmVersion = version;
  solveSeq += 1;
  disposeCombatWorker("WASM 模块已热更新");
}

if (import.meta.hot) {
  import.meta.hot.dispose(() => {
    disposeCombatWorker();
  });
  registerWasmHotReload(import.meta.hot, ({ version }) => {
    invalidateCombatWorkerForWasm(version);
  });
}

function getCombatWorker(): WorkerHandle {
  if (typeof Worker === "undefined") {
    throw new Error("当前环境不支持 Web Worker");
  }
  if (!workerHandle) {
    const worker = new CombatWorker();
    const listeners = new Map<(data: unknown) => void, (e: MessageEvent) => void>();
    const rpc = createBirpc<CombatWorkerApi, Record<string, never>>(
      {},
      {
        post: (data) => worker.postMessage(data),
        on: (fn) => {
          const handler = (e: MessageEvent) => fn(e.data);
          listeners.set(fn, handler);
          worker.addEventListener("message", handler);
        },
        off: (fn) => {
          const handler = listeners.get(fn);
          if (handler) {
            worker.removeEventListener("message", handler);
            listeners.delete(fn);
          }
        },
        timeout: RPC_TIMEOUT_MS,
      },
    );
    worker.onmessageerror = () => {
      disposeCombatWorker("战斗求解结果反序列化失败，请重试");
    };
    worker.onerror = (event: ErrorEvent) => {
      const detail = event.message?.trim();
      disposeCombatWorker(
        detail ? `战斗求解线程异常：${detail}` : "战斗求解线程异常，请重试",
      );
    };
    workerHandle = { worker, rpc };
  }
  return workerHandle;
}

export function warmCombatWorker(): void {
  if (typeof Worker === "undefined") return;
  const handle = getCombatWorker();
  void handle.rpc.warm().catch(() => {
    // Warmup errors are surfaced on the next explicit computation call.
  });
}

export function solveCombatAsync(
  req: CombatSolveRequest,
  isStale?: () => boolean,
): Promise<{ response: CombatSolveResponse; stats: CombatSolveStats } | null> {
  const seq = ++solveSeq;
  const run = solveTail.then(async () => {
    if (seq !== solveSeq || isStale?.()) return null;
    const tStart = performance.now();
    const handle = getCombatWorker();
    let result: { response: CombatSolveResponse; wasmElapsedMs: number };
    try {
      result = await handle.rpc.solve(req);
    } catch (err) {
      if (seq !== solveSeq || isStale?.()) return null;
      throw err;
    }
    if (seq !== solveSeq || isStale?.()) return null;
    const { response, wasmElapsedMs } = result;
    const totalElapsedMs = Math.round((performance.now() - tStart) * 10) / 10;
    return {
      response,
      stats: {
        wasmElapsedMs,
        totalElapsedMs,
        simsEvaluated: response.simsEvaluated,
      },
    };
  });
  solveTail = run.then(
    () => undefined,
    () => undefined,
  );
  return run;
}

export async function replayCombatAsync(
  req: CombatReplayRequest,
): Promise<CombatReplayResponse> {
  return getCombatWorker().rpc.replay(req);
}

export async function computeCombatTablesAsync(
  req: CombatTablesRequest,
): Promise<CombatTablesResponse> {
  return getCombatWorker().rpc.tables(req);
}

export async function computeCombatPanelsAsync(
  squad: readonly SlotLoadoutInput[],
): Promise<ComputePanelsResponse> {
  return getCombatWorker().rpc.panels({ squad: [...squad] });
}
