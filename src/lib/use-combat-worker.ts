import { useCallback, useEffect, useRef, useState } from "react";
import {
  getCompiledCombatWasmModule,
  type CombatSolveV2Request,
  type CombatSolveV2Response,
} from "./combat";
import type {
  CombatWorkerMessage,
  CombatWorkerRpcRequest,
  CombatWorkerRpcResponse,
} from "../worker/combat.worker";

export interface CombatSolveStats {
  wasmElapsedMs: number;
  totalElapsedMs: number;
  simsEvaluated: number;
}

interface PendingRpc {
  rpcId: number;
  resolve: (res: Exclude<CombatWorkerRpcResponse, { cmd: "rpc_err" }>) => void;
  reject: (err: Error) => void;
}

interface WorkerSlot {
  worker: Worker;
  wasmModuleSent: boolean;
  seededSessionId: number;
  pendingRpc: PendingRpc | null;
}

interface SolveJob {
  id: number;
  channelId: number;
  request: CombatSolveV2Request;
  onSuccess: (response: CombatSolveV2Response, stats: CombatSolveStats) => void;
  onFailure: (errorMessage: string) => void;
}

const MAX_POOL_SIZE =
  typeof navigator !== "undefined" &&
  typeof navigator.hardwareConcurrency === "number" &&
  navigator.hardwareConcurrency > 0
    ? Math.max(2, Math.min(6, navigator.hardwareConcurrency))
    : 4;

const workerPool: WorkerSlot[] = [];
let globalJobId = 0;
let globalRpcId = 0;
let nextChannelId = 1;
let isDriverRunning = false;

// Latest job id submitted per hook channel; at most 1 queued job per channel (coalesced FIFO)
const latestJobIdByChannel = new Map<number, number>();
const queuedJobsByChannel = new Map<number, SolveJob>();

function destroyPool(rejectError?: string): void {
  const err = new Error(rejectError ?? "战斗求解线程池已重置");
  for (const slot of workerPool) {
    const pending = slot.pendingRpc;
    slot.pendingRpc = null;
    try {
      slot.worker.terminate();
    } catch {
      // ignore terminate errors
    }
    if (pending) {
      pending.reject(err);
    }
  }
  workerPool.length = 0;
}

if (import.meta.hot) {
  import.meta.hot.dispose(() => {
    queuedJobsByChannel.clear();
    latestJobIdByChannel.clear();
    destroyPool("HMR reload");
  });
}

function createWorkerSlot(): WorkerSlot {
  const w = new Worker(
    new URL("../worker/combat.worker.ts", import.meta.url),
    { type: "module" }
  );
  const slot: WorkerSlot = {
    worker: w,
    wasmModuleSent: false,
    seededSessionId: 0,
    pendingRpc: null,
  };
  w.onmessage = (
    event: MessageEvent<CombatWorkerRpcResponse | CombatWorkerMessage>
  ) => {
    const data = event.data;
    const pending = slot.pendingRpc;
    if (!("cmd" in data)) {
      if (!data.ok && pending) {
        slot.pendingRpc = null;
        pending.reject(new Error(data.error));
      }
      return;
    }
    if (!pending || pending.rpcId !== data.rpcId) {
      return;
    }
    slot.pendingRpc = null;
    if (data.cmd === "rpc_err") {
      pending.reject(new Error(data.error));
    } else {
      pending.resolve(data);
    }
  };
  w.onmessageerror = () => {
    const pending = slot.pendingRpc;
    slot.pendingRpc = null;
    pending?.reject(new Error("战斗求解结果反序列化失败，请重试"));
  };
  w.onerror = (event: ErrorEvent) => {
    const detail = event.message?.trim();
    const msg = detail
      ? `战斗求解线程异常：${detail}`
      : "战斗求解线程异常，请重试";
    destroyPool(msg);
  };
  return slot;
}

function ensurePoolSize(targetCount: number): WorkerSlot[] {
  const clamped = Math.max(1, Math.min(MAX_POOL_SIZE, targetCount));
  while (workerPool.length < clamped) {
    workerPool.push(createWorkerSlot());
  }
  return workerPool;
}

function sendWorkerRpc(
  slot: WorkerSlot,
  req: CombatWorkerRpcRequest
): Promise<Exclude<CombatWorkerRpcResponse, { cmd: "rpc_err" }>> {
  return new Promise((resolve, reject) => {
    const mod = !slot.wasmModuleSent ? getCompiledCombatWasmModule() : null;
    const payload: CombatWorkerRpcRequest = mod
      ? { ...req, wasmModule: mod }
      : req;
    slot.pendingRpc = {
      rpcId: payload.rpcId,
      resolve,
      reject,
    };
    try {
      slot.worker.postMessage(payload);
      if (mod) {
        slot.wasmModuleSent = true;
      }
    } catch (err) {
      slot.pendingRpc = null;
      reject(
        new Error(
          `战斗求解请求发送失败：${err instanceof Error ? err.message : String(err)}`
        )
      );
    }
  });
}

function isJobSuperseded(job: SolveJob): boolean {
  return (
    latestJobIdByChannel.get(job.channelId) !== job.id ||
    queuedJobsByChannel.has(job.channelId)
  );
}

async function runShardedSolveJob(job: SolveJob): Promise<void> {
  const tStart = performance.now();
  const sessionId = job.id;
  const requestJson = JSON.stringify(job.request);
  const fullPool = ensurePoolSize(MAX_POOL_SIZE);

  // Broadcast `seed_env` to Workers 1..N-1 concurrently with `session_start` on Worker 0
  // so every worker finishes building its Pareto universe in parallel at t = 0ms!
  const [stepRes0] = await Promise.all([
    sendWorkerRpc(fullPool[0], {
      cmd: "session_start",
      rpcId: ++globalRpcId,
      sessionId,
      requestJson,
    }),
    ...fullPool.slice(1).map(async (slot) => {
      await sendWorkerRpc(slot, {
        cmd: "seed_env",
        rpcId: ++globalRpcId,
        sessionId,
        requestJson,
      });
      slot.seededSessionId = sessionId;
    }),
  ]);
  if (stepRes0.cmd !== "step_ok") {
    throw new Error("协调线程返回了非预期的消息类型");
  }
  fullPool[0].seededSessionId = sessionId;
  let criticalWasmMs = stepRes0.wasmElapsedMs;
  let stepRes = stepRes0;

  while (!stepRes.done) {
    if (isJobSuperseded(job)) {
      return;
    }
    const taskJsons = stepRes.taskJsons;
    const resultsJsonArr = new Array<string>(taskJsons.length);
    const workerCount = Math.min(MAX_POOL_SIZE, Math.max(1, taskJsons.length));
    const pool = ensurePoolSize(workerCount);

    let nextIdx = 0;
    let batchMaxWasmMs = 0;
    let abortedMidBatch = false;

    await Promise.all(
      Array.from({ length: workerCount }, async (_, wIdx) => {
        const slot = pool[wIdx];
        while (true) {
          if (isJobSuperseded(job)) {
            abortedMidBatch = true;
            break;
          }
          const taskIdx = nextIdx++;
          if (taskIdx >= taskJsons.length) {
            break;
          }
          const needSeed = slot.seededSessionId !== sessionId;
          const shardRes = await sendWorkerRpc(slot, {
            cmd: "exec_shard",
            rpcId: ++globalRpcId,
            sessionId,
            taskJson: taskJsons[taskIdx],
            ...(needSeed ? { requestJson } : {}),
          });
          if (shardRes.cmd !== "shard_ok") {
            throw new Error("分片线程返回了非预期的消息类型");
          }
          slot.seededSessionId = sessionId;
          resultsJsonArr[taskIdx] = shardRes.payloadJson;
          if (shardRes.wasmElapsedMs > batchMaxWasmMs) {
            batchMaxWasmMs = shardRes.wasmElapsedMs;
          }
        }
      })
    );

    criticalWasmMs += batchMaxWasmMs;
    if (abortedMidBatch || isJobSuperseded(job)) {
      return;
    }

    const coordSlot = ensurePoolSize(1)[0];
    const nextStep = await sendWorkerRpc(coordSlot, {
      cmd: "session_resume",
      rpcId: ++globalRpcId,
      sessionId,
      resultsJson: `[${resultsJsonArr.join(",")}]`,
    });
    if (nextStep.cmd !== "step_ok") {
      throw new Error("协调线程恢复失败");
    }
    criticalWasmMs += nextStep.wasmElapsedMs;
    stepRes = nextStep;
  }

  if (isJobSuperseded(job)) {
    return;
  }
  const totalElapsedMs = Math.round((performance.now() - tStart) * 10) / 10;
  const stats: CombatSolveStats = {
    wasmElapsedMs: Math.round(criticalWasmMs * 10) / 10,
    totalElapsedMs,
    simsEvaluated: stepRes.response.simsEvaluated,
  };
  job.onSuccess(stepRes.response, stats);
}

async function driveSolveQueue(): Promise<void> {
  if (isDriverRunning) return;
  isDriverRunning = true;
  try {
    while (queuedJobsByChannel.size > 0) {
      const firstEntry = queuedJobsByChannel.entries().next().value as
        | [number, SolveJob]
        | undefined;
      if (!firstEntry) break;
      const [chId, job] = firstEntry;
      queuedJobsByChannel.delete(chId);
      if (latestJobIdByChannel.get(chId) !== job.id) {
        continue;
      }
      try {
        await runShardedSolveJob(job);
      } catch (err) {
        if (!isJobSuperseded(job)) {
          job.onFailure(err instanceof Error ? err.message : String(err));
        }
      }
    }
  } finally {
    isDriverRunning = false;
    if (queuedJobsByChannel.size > 0) {
      void driveSolveQueue();
    }
  }
}

export function useCombatWorker() {
  const [isSolving, setIsSolving] = useState(false);
  const [workerError, setWorkerError] = useState<string | null>(null);
  const [solveStats, setSolveStats] = useState<CombatSolveStats | null>(null);

  const channelIdRef = useRef<number>(0);
  if (channelIdRef.current === 0) {
    channelIdRef.current = nextChannelId++;
  }
  const latestReqIdRef = useRef<number>(0);

  useEffect(() => {
    ensurePoolSize(2);
    const myChannel = channelIdRef.current;
    return () => {
      latestReqIdRef.current = -1;
      latestJobIdByChannel.set(myChannel, -1);
      queuedJobsByChannel.delete(myChannel);
    };
  }, []);

  const dispatchSolve = useCallback(
    (
      request: CombatSolveV2Request,
      onResolved: (
        response: CombatSolveV2Response,
        stats: CombatSolveStats
      ) => void,
      onError?: (err: string) => void
    ) => {
      const myChannel = channelIdRef.current;
      const id = ++globalJobId;
      latestReqIdRef.current = id;
      latestJobIdByChannel.set(myChannel, id);
      setIsSolving(true);
      setWorkerError(null);

      // Coalesce pending requests per channel while active workers finish current ~30-300ms shard
      queuedJobsByChannel.set(myChannel, {
        id,
        channelId: myChannel,
        request,
        onSuccess: (response, stats) => {
          if (latestReqIdRef.current !== id) return;
          setIsSolving(false);
          setWorkerError(null);
          setSolveStats(stats);
          onResolved(response, stats);
        },
        onFailure: (errorMessage) => {
          if (latestReqIdRef.current !== id) return;
          setIsSolving(false);
          setWorkerError(errorMessage);
          onError?.(errorMessage);
        },
      });

      void driveSolveQueue();
    },
    []
  );

  return {
    isSolving,
    workerError,
    solveStats,
    dispatchSolve,
  };
}
