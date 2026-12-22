import { clamp } from "#lib/utils/math";
import { createBirpc, type BirpcReturn } from "birpc";
import { getCompiledWasmModule } from "#lib/wasm-loader";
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

interface WorkerSlot {
  worker: Worker;
  rpc: BirpcReturn<CombatWorkerApi, Record<string, never>>;
  wasmModuleSent: boolean;
  seededSessionId: number;
}

const MAX_POOL_SIZE =
  typeof navigator !== "undefined" &&
  typeof navigator.hardwareConcurrency === "number" &&
  navigator.hardwareConcurrency > 0
    ? clamp(navigator.hardwareConcurrency, 2, 6)
    : 4;

const RPC_TIMEOUT_MS = 120_000;

const solvePool: WorkerSlot[] = [];
let auxWorker: WorkerSlot | null = null;
let solveSeq = 0;
let solveTail: Promise<void> = Promise.resolve();

function closeSlot(slot: WorkerSlot, err: Error): void {
  try {
    slot.rpc.$close(err);
  } catch {
    // ignore close errors
  }
  try {
    slot.worker.terminate();
  } catch {
    // ignore terminate errors
  }
}

function destroySolvePool(reason?: string): void {
  const err = new Error(reason ?? "战斗求解线程池已重置");
  for (const slot of solvePool) {
    closeSlot(slot, err);
  }
  solvePool.length = 0;
}

function destroyAuxWorker(reason?: string): void {
  if (!auxWorker) return;
  const slot = auxWorker;
  auxWorker = null;
  closeSlot(slot, new Error(reason ?? "战斗辅助线程已重置"));
}

export function disposeCombatPool(): void {
  destroySolvePool("战斗求解线程池已释放");
  destroyAuxWorker("战斗辅助线程已释放");
}

if (import.meta.hot) {
  import.meta.hot.dispose(() => {
    disposeCombatPool();
  });
}

function createWorkerSlot(onFatal: (reason: string) => void): WorkerSlot {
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
    onFatal("战斗求解结果反序列化失败，请重试");
  };
  worker.onerror = (event: ErrorEvent) => {
    const detail = event.message?.trim();
    onFatal(detail ? `战斗求解线程异常：${detail}` : "战斗求解线程异常，请重试");
  };
  return { worker, rpc, wasmModuleSent: false, seededSessionId: 0 };
}

function takeWasmModule(slot: WorkerSlot): WebAssembly.Module | undefined {
  if (slot.wasmModuleSent) return undefined;
  const mod = getCompiledWasmModule() ?? undefined;
  if (mod) slot.wasmModuleSent = true;
  return mod;
}

function getSolvePool(targetCount: number): WorkerSlot[] {
  if (typeof Worker === "undefined") {
    throw new Error("当前环境不支持 Web Worker");
  }
  const clamped = clamp(targetCount, 1, MAX_POOL_SIZE);
  while (solvePool.length < clamped) {
    solvePool.push(createWorkerSlot((reason) => destroySolvePool(reason)));
  }
  return solvePool;
}

function getAuxWorker(): WorkerSlot {
  if (typeof Worker === "undefined") {
    throw new Error("当前环境不支持 Web Worker");
  }
  if (!auxWorker) {
    auxWorker = createWorkerSlot((reason) => destroyAuxWorker(reason));
  }
  return auxWorker;
}

export function warmCombatPool(): void {
  if (typeof Worker === "undefined") return;
  getSolvePool(2);
  getAuxWorker();
}

async function runShardedSolve(
  sessionId: number,
  req: CombatSolveRequest,
  isStale?: () => boolean,
): Promise<{ response: CombatSolveResponse; stats: CombatSolveStats } | null> {
  if (isStale?.()) return null;

  const tStart = performance.now();
  const requestJson = JSON.stringify(req);
  const fullPool = getSolvePool(MAX_POOL_SIZE);

  const [stepRes0] = await Promise.all([
    fullPool[0].rpc.sessionStart(sessionId, requestJson, takeWasmModule(fullPool[0])),
    ...fullPool.slice(1).map(async (slot) => {
      await slot.rpc.seedEnv(sessionId, requestJson, takeWasmModule(slot));
      slot.wasmModuleSent = true;
      slot.seededSessionId = sessionId;
    }),
  ]);
  fullPool[0].wasmModuleSent = true;
  fullPool[0].seededSessionId = sessionId;

  let criticalWasmMs = stepRes0.wasmElapsedMs;
  let stepRes = stepRes0;

  while (!stepRes.done) {
    if (isStale?.()) return null;
    const { taskJsons } = stepRes;
    const resultsJsonArr = new Array<string>(taskJsons.length);
    const workerCount = clamp(taskJsons.length, 1, MAX_POOL_SIZE);
    const pool = getSolvePool(workerCount);

    let nextIdx = 0;
    let batchMaxWasmMs = 0;
    let aborted = false;

    await Promise.all(
      Array.from({ length: workerCount }, async (_, wIdx) => {
        const slot = pool[wIdx];
        while (true) {
          if (isStale?.()) {
            aborted = true;
            break;
          }
          const taskIdx = nextIdx++;
          if (taskIdx >= taskJsons.length) break;
          const needSeed = slot.seededSessionId !== sessionId;
          const shardRes = await slot.rpc.execShard(
            sessionId,
            taskJsons[taskIdx],
            needSeed ? requestJson : undefined,
            takeWasmModule(slot),
          );
          slot.wasmModuleSent = true;
          slot.seededSessionId = sessionId;
          resultsJsonArr[taskIdx] = shardRes.payloadJson;
          if (shardRes.wasmElapsedMs > batchMaxWasmMs) {
            batchMaxWasmMs = shardRes.wasmElapsedMs;
          }
        }
      }),
    );

    criticalWasmMs += batchMaxWasmMs;
    if (aborted || isStale?.()) return null;

    const coordSlot = getSolvePool(1)[0];
    const nextStep = await coordSlot.rpc.sessionResume(
      sessionId,
      `[${resultsJsonArr.join(",")}]`,
    );
    criticalWasmMs += nextStep.wasmElapsedMs;
    stepRes = nextStep;
  }

  if (isStale?.()) return null;
  const totalElapsedMs = Math.round((performance.now() - tStart) * 10) / 10;
  return {
    response: stepRes.response,
    stats: {
      wasmElapsedMs: Math.round(criticalWasmMs * 10) / 10,
      totalElapsedMs,
      simsEvaluated: stepRes.response.simsEvaluated,
    },
  };
}

export function solveCombatAsync(
  req: CombatSolveRequest,
  isStale?: () => boolean,
): Promise<{ response: CombatSolveResponse; stats: CombatSolveStats } | null> {
  const sessionId = ++solveSeq;
  const run = solveTail.then(() => runShardedSolve(sessionId, req, isStale));
  solveTail = run.then(
    () => undefined,
    () => undefined,
  );
  return run;
}

export async function replayCombatAsync(
  req: CombatReplayRequest,
): Promise<CombatReplayResponse> {
  const slot = getAuxWorker();
  const res = await slot.rpc.replay(req, takeWasmModule(slot));
  slot.wasmModuleSent = true;
  return res;
}

export async function computeCombatTablesAsync(
  req: CombatTablesRequest,
): Promise<CombatTablesResponse> {
  const slot = getAuxWorker();
  const res = await slot.rpc.computeTables(req, takeWasmModule(slot));
  slot.wasmModuleSent = true;
  return res;
}

export async function computeCombatPanelsAsync(
  squad: readonly SlotLoadoutInput[],
): Promise<ComputePanelsResponse> {
  const slot = getAuxWorker();
  const res = await slot.rpc.computePanels({ squad: [...squad] }, takeWasmModule(slot));
  slot.wasmModuleSent = true;
  return res;
}
