import { useCallback, useEffect, useRef, useState } from "react";
import {
  getCompiledCombatWasmModule,
  type CombatSolveV2Request,
  type CombatSolveV2Response,
} from "./combat";
import type {
  CombatWorkerMessage,
  CombatWorkerRequest,
  CombatWorkerSuccess,
} from "../worker/combat.worker";

export interface CombatSolveStats {
  wasmElapsedMs: number;
  totalElapsedMs: number;
  simsEvaluated: number;
}

interface PendingCallback {
  channelId: number;
  onSuccess: (data: CombatWorkerSuccess) => void;
  onFailure: (errorMessage: string) => void;
}

let sharedWorker: Worker | null = null;
let globalReqId = 0;
let nextChannelId = 1;
let inFlightReqId: number | null = null;
let queuedRequest: CombatWorkerRequest | null = null;
let wasmModuleSent = false;
const pendingByReqId = new Map<number, PendingCallback>();

if (import.meta.hot) {
  import.meta.hot.dispose(() => {
    sharedWorker?.terminate();
    sharedWorker = null;
    inFlightReqId = null;
    queuedRequest = null;
    wasmModuleSent = false;
    pendingByReqId.clear();
  });
}

function postToWorker(w: Worker, req: CombatWorkerRequest): void {
  const mod = !wasmModuleSent ? getCompiledCombatWasmModule() : null;
  const payload: CombatWorkerRequest = mod
    ? { ...req, wasmModule: mod }
    : req;
  if (mod) {
    wasmModuleSent = true;
  }
  inFlightReqId = payload.id;
  w.postMessage(payload);
}

function flushQueuedIfIdle(w: Worker): void {
  if (inFlightReqId !== null || !queuedRequest) return;
  const next = queuedRequest;
  queuedRequest = null;
  try {
    postToWorker(w, next);
  } catch (err) {
    inFlightReqId = null;
    const entry = pendingByReqId.get(next.id);
    pendingByReqId.delete(next.id);
    const text = err instanceof Error ? err.message : String(err);
    entry?.onFailure(`战斗求解请求发送失败：${text}`);
  }
}

function failAllPending(errorMessage: string, resetWorker: boolean): void {
  const entries = [...pendingByReqId.values()];
  pendingByReqId.clear();
  inFlightReqId = null;
  queuedRequest = null;
  if (resetWorker) {
    sharedWorker?.terminate();
    sharedWorker = null;
    wasmModuleSent = false;
  }
  for (const entry of entries) {
    entry.onFailure(errorMessage);
  }
}

function getSharedCombatWorker(): Worker {
  if (!sharedWorker) {
    wasmModuleSent = false;
    inFlightReqId = null;
    const w = new Worker(
      new URL("../worker/combat.worker.ts", import.meta.url),
      { type: "module" }
    );
    w.onmessage = (event: MessageEvent<CombatWorkerMessage>) => {
      const data = event.data;
      inFlightReqId = null;
      if (!data.ok && data.id < 0) {
        failAllPending(data.error, false);
        return;
      }
      flushQueuedIfIdle(w);
      const entry = pendingByReqId.get(data.id);
      if (!entry) return;
      pendingByReqId.delete(data.id);
      if (!data.ok) {
        entry.onFailure(data.error);
      } else {
        entry.onSuccess(data);
      }
    };
    w.onmessageerror = () => {
      failAllPending("战斗求解结果反序列化失败，请重试", false);
    };
    w.onerror = (event: ErrorEvent) => {
      const detail = event.message?.trim();
      failAllPending(
        detail ? `战斗求解线程异常：${detail}` : "战斗求解线程异常，请重试",
        true
      );
    };
    sharedWorker = w;
  }
  return sharedWorker;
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
    getSharedCombatWorker();
    const myChannel = channelIdRef.current;
    return () => {
      latestReqIdRef.current = -1;
      for (const [id, entry] of pendingByReqId) {
        if (entry.channelId === myChannel) {
          pendingByReqId.delete(id);
          if (queuedRequest?.id === id) {
            queuedRequest = null;
          }
        }
      }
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
      const worker = getSharedCombatWorker();
      const myChannel = channelIdRef.current;
      for (const [oldId, entry] of pendingByReqId) {
        if (entry.channelId === myChannel) {
          pendingByReqId.delete(oldId);
          if (queuedRequest?.id === oldId) {
            queuedRequest = null;
          }
        }
      }

      const id = ++globalReqId;
      latestReqIdRef.current = id;
      setIsSolving(true);
      setWorkerError(null);

      pendingByReqId.set(id, {
        channelId: myChannel,
        onSuccess: (okData) => {
          if (latestReqIdRef.current !== id) return;
          const stats: CombatSolveStats = {
            wasmElapsedMs: okData.wasmElapsedMs,
            totalElapsedMs: okData.totalElapsedMs,
            simsEvaluated: okData.response.simsEvaluated,
          };
          setIsSolving(false);
          setWorkerError(null);
          setSolveStats(stats);
          onResolved(okData.response, stats);
        },
        onFailure: (errorMessage) => {
          if (latestReqIdRef.current !== id) return;
          setIsSolving(false);
          setWorkerError(errorMessage);
          onError?.(errorMessage);
        },
      });

      const msg: CombatWorkerRequest = { id, request };
      if (inFlightReqId !== null) {
        // Coalesce while Worker is busy so rapid edits never build a multi-second FIFO backlog!
        queuedRequest = msg;
        return;
      }

      try {
        postToWorker(worker, msg);
      } catch (err) {
        inFlightReqId = null;
        pendingByReqId.delete(id);
        const text = err instanceof Error ? err.message : String(err);
        setIsSolving(false);
        setWorkerError(`战斗求解请求发送失败：${text}`);
        onError?.(text);
      }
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
