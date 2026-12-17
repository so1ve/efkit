import { useCallback, useEffect, useRef, useState } from "react";
import { resolveOperatorForSolver } from "./game-data";
import type {
  EvaluateInput,
  ManualRoomAssignment,
  OperatorInput,
  RoomLock,
  SolveInput,
  SolveOutput,
  WorkspaceConfig,
} from "./types";

function buildKeepOtherLocks(base: SolveOutput | null): RoomLock[] {
  if (!base?.center) return [];
  const locks: RoomLock[] = [
    {
      room_key: "center",
      hour: base.center.hour,
      locked_a: [...base.center.a],
      locked_b: [...base.center.b],
    },
  ];
  for (const r of base.rooms) {
    if (r.room_key === "guest") continue;
    locks.push({
      room_key: r.room_key,
      hour: r.hour,
      locked_a: [...r.a],
      locked_b: [...r.b],
    });
  }
  return locks;
}

export function useSolverWorker(
  initialConfig: WorkspaceConfig,
  onError: (msg: string | null) => void
) {
  const [result, setResult] = useState<SolveOutput | null>(null);
  const [baseline, setBaseline] = useState<SolveOutput | null>(null);
  const [keepOtherRooms, setKeepOtherRooms] = useState(false);
  const [solving, setSolving] = useState(false);

  const workerRef = useRef<Worker | null>(null);
  const workerBusyRef = useRef(false);
  const debounceTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const reqIdRef = useRef(0);
  const onErrorRef = useRef(onError);
  onErrorRef.current = onError;

  const ensureWorker = useCallback((cancelBusy = false) => {
    if (cancelBusy && workerBusyRef.current && workerRef.current) {
      workerRef.current.terminate();
      workerRef.current = null;
      workerBusyRef.current = false;
    }
    if (!workerRef.current) {
      workerRef.current = new Worker(
        new URL("../worker/solver.worker.ts", import.meta.url),
        { type: "module" }
      );
    }
    return workerRef.current;
  }, []);

  const runSolve = useCallback(
    (cfg: WorkspaceConfig, overrideLocks?: RoomLock[]) => {
      const ops = cfg.operators
        .map(resolveOperatorForSolver)
        .filter((x): x is OperatorInput => x !== null);
      if (!ops.length) {
        onErrorRef.current(
          "当前干员名单为空，请先选择干员或点击「全员精四」"
        );
        return;
      }
      const worker = ensureWorker(true);
      const id = ++reqIdRef.current;
      workerBusyRef.current = true;
      setSolving(true);
      onErrorRef.current(null);

      const payload: SolveInput = {
        operators: ops,
        levels: cfg.levels,
        mfg: cfg.mfg,
        grow: cfg.grow,
        priority: cfg.priority,
        objective: cfg.objective,
        weights: cfg.weights,
        assist: cfg.assist,
        clue_policy: cfg.cluePolicy,
        locks: overrideLocks ?? cfg.locks,
        max_nodes: 2_000_000,
      };

      const isDailyBaseline =
        cfg.cluePolicy.snipe_clues.length === 0 && !overrideLocks;

      worker.onmessage = (
        event: MessageEvent<{
          id: number;
          ok: boolean;
          result?: SolveOutput;
          error?: string;
        }>
      ) => {
        if (event.data.id !== reqIdRef.current) return;
        workerBusyRef.current = false;
        setSolving(false);
        if (!event.data.ok || !event.data.result) {
          onErrorRef.current(event.data.error ?? "排班计算失败，请稍后重试");
          return;
        }
        if (!event.data.result.ok) {
          onErrorRef.current(event.data.result.error ?? "未找到可行方案");
          return;
        }
        setResult(event.data.result);
        if (isDailyBaseline) {
          setBaseline(event.data.result);
        }
      };
      worker.onerror = () => {
        workerBusyRef.current = false;
        setSolving(false);
        onErrorRef.current("排班计算遇到异常，请刷新页面重试");
      };
      worker.postMessage({ id, type: "solve", payload });
    },
    [ensureWorker]
  );

  const runManualEvaluate = useCallback(
    (cfg: WorkspaceConfig, assignments: ManualRoomAssignment[]) => {
      const ops = cfg.operators
        .map(resolveOperatorForSolver)
        .filter((x): x is OperatorInput => x !== null);
      const worker = ensureWorker();
      const id = ++reqIdRef.current;
      onErrorRef.current(null);

      const payload: EvaluateInput = {
        operators: ops,
        levels: cfg.levels,
        mfg: cfg.mfg,
        grow: cfg.grow,
        priority: cfg.priority,
        assist: cfg.assist,
        clue_policy: cfg.cluePolicy,
        assignments,
      };

      worker.onmessage = (
        event: MessageEvent<{
          id: number;
          ok: boolean;
          result?: SolveOutput;
          error?: string;
        }>
      ) => {
        if (event.data.id !== reqIdRef.current) return;
        if (!event.data.ok || !event.data.result) {
          onErrorRef.current(event.data.error ?? "实时评估失败");
          return;
        }
        if (!event.data.result.ok) {
          onErrorRef.current(event.data.result.error ?? "方案不合法");
          return;
        }
        setResult(event.data.result);
      };
      worker.postMessage({ id, type: "evaluate", payload });
    },
    [ensureWorker]
  );

  const runQuickSnipe = useCallback(
    (nextCfg: WorkspaceConfig, nextKeep: boolean) => {
      setKeepOtherRooms(nextKeep);
      if (debounceTimerRef.current) {
        clearTimeout(debounceTimerRef.current);
        debounceTimerRef.current = null;
      }
      if (nextCfg.cluePolicy.snipe_clues.length === 0) {
        if (workerBusyRef.current && workerRef.current) {
          reqIdRef.current += 1;
          workerRef.current.terminate();
          workerRef.current = null;
          workerBusyRef.current = false;
          setSolving(false);
        }
        if (baseline) {
          setResult(baseline);
        } else {
          runSolve(nextCfg);
        }
        return;
      }
      const baseForLock = baseline ?? result;
      if (!baseline && result) {
        setBaseline(result);
      }
      const locksToUse = nextKeep ? buildKeepOtherLocks(baseForLock) : undefined;
      debounceTimerRef.current = setTimeout(() => {
        debounceTimerRef.current = null;
        runSolve(nextCfg, locksToUse);
      }, 120);
    },
    [baseline, result, runSolve]
  );

  const initialConfigRef = useRef(initialConfig);
  useEffect(() => {
    runSolve(initialConfigRef.current);
    return () => {
      if (debounceTimerRef.current) clearTimeout(debounceTimerRef.current);
      reqIdRef.current += 1;
      workerBusyRef.current = false;
      workerRef.current?.terminate();
      workerRef.current = null;
      setSolving(false);
    };
  }, [runSolve]);

  return {
    result,
    baseline,
    solving,
    keepOtherRooms,
    runSolve,
    runManualEvaluate,
    runQuickSnipe,
  };
}
