import { useCallback, useEffect, useRef, useState } from "react";
import type { CombatPlannerState, RotationStepSpec } from "./combat-data";
import type { CombatWasmMode } from "./combat-wasm-bridge";
import type {
  CombatWorkerMessage,
  CombatWorkerRequest,
  CombatWorkerSuccess,
} from "../worker/combat.worker";

export interface CombatSolveStats {
  mode: CombatWasmMode;
  wasmElapsedMs: number;
  totalElapsedMs: number;
  simsEvaluated: number;
  nodesVisited: number;
  backend: "rust-wasm" | "ts-fallback";
}

export function useCombatWorker() {
  const [solvingMode, setSolvingMode] = useState<CombatWasmMode | null>(null);
  const [lastStats, setLastStats] = useState<CombatSolveStats | null>(null);
  const [workerError, setWorkerError] = useState<string | null>(null);

  const workerRef = useRef<Worker | null>(null);
  const reqIdRef = useRef(0);
  const callbacksRef = useRef<
    Map<
      number,
      {
        onResolved: (res: {
          squad: CombatPlannerState["squad"];
          timeline: RotationStepSpec[] | null;
          stats: CombatSolveStats;
        }) => void;
        onError?: () => void;
      }
    >
  >(new Map());

  const ensureWorker = useCallback(() => {
    if (!workerRef.current) {
      const w = new Worker(
        new URL("../worker/combat.worker.ts", import.meta.url),
        { type: "module" }
      );
      w.onmessage = (event: MessageEvent<CombatWorkerMessage>) => {
        const data = event.data;
        const cb = callbacksRef.current.get(data.id);
        callbacksRef.current.delete(data.id);
        if (data.id !== reqIdRef.current) {
          return;
        }
        setSolvingMode(null);
        if (!data.ok) {
          setWorkerError(data.error);
          cb?.onError?.();
          return;
        }
        const okData: CombatWorkerSuccess = data;
        const stats: CombatSolveStats = {
          mode: okData.mode,
          wasmElapsedMs: okData.wasmElapsedMs,
          totalElapsedMs: okData.totalElapsedMs,
          simsEvaluated: okData.simsEvaluated,
          nodesVisited: okData.nodesVisited,
          backend: okData.backend,
        };
        setWorkerError(null);
        setLastStats(stats);
        cb?.onResolved({
          squad: okData.squad,
          timeline: okData.timeline,
          stats,
        });
      };
      w.onerror = () => {
        const latestCb = callbacksRef.current.get(reqIdRef.current);
        callbacksRef.current.clear();
        setSolvingMode(null);
        setWorkerError("战斗求解线程异常，请重试");
        latestCb?.onError?.();
      };
      workerRef.current = w;
    }
    return workerRef.current;
  }, []);

  useEffect(() => {
    // Boot & pre-warm WASM worker on mount
    ensureWorker();
    return () => {
      reqIdRef.current += 1;
      callbacksRef.current.clear();
      workerRef.current?.terminate();
      workerRef.current = null;
    };
  }, [ensureWorker]);

  const dispatchCombatSolve = useCallback(
    (
      state: CombatPlannerState,
      opts: {
        mode: CombatWasmMode;
        presetTier?: "0+1" | "5+6";
        beamWidth?: number;
      },
      onResolved: (res: {
        squad: CombatPlannerState["squad"];
        timeline: RotationStepSpec[] | null;
        stats: CombatSolveStats;
      }) => void,
      onError?: () => void
    ) => {
      const worker = ensureWorker();
      const id = ++reqIdRef.current;
      callbacksRef.current.clear();
      callbacksRef.current.set(id, { onResolved, onError });
      setSolvingMode(opts.mode);
      setWorkerError(null);
      const req: CombatWorkerRequest = {
        id,
        state,
        mode: opts.mode,
        presetTier: opts.presetTier,
        beamWidth: opts.beamWidth,
      };
      worker.postMessage(req);
    },
    [ensureWorker]
  );

  return {
    solvingMode,
    lastStats,
    workerError,
    dispatchCombatSolve,
  };
}
