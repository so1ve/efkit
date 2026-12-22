import { resolveOperatorForSolver } from "#lib/game-data";
import type {
  EvaluateInput,
  ManualRoomAssignment,
  OperatorInput,
  RoomLock,
  SolveInput,
  SolveOutput,
  WorkspaceConfig,
} from "#lib/types";

export type DijiangTab = "schedule" | "mood" | "clues";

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

class DijiangSolverStore {
  result = $state<SolveOutput | null>(null);
  baseline = $state<SolveOutput | null>(null);
  keepOtherRooms = $state(false);
  solving = $state(false);
  activeTab = $state<DijiangTab>("schedule");
  mobileConfigOpen = $state(false);

  private worker: Worker | null = null;
  private workerBusy = false;
  private debounceTimer: ReturnType<typeof setTimeout> | null = null;
  private reqId = 0;
  private onError: ((msg: string | null) => void) | null = null;
  private initialized = false;

  setErrorHandler(fn: (msg: string | null) => void) {
    this.onError = fn;
  }

  private ensureWorker(cancelBusy = false): Worker | null {
    if (typeof Worker === "undefined") return null;
    if (cancelBusy && this.workerBusy && this.worker) {
      this.worker.terminate();
      this.worker = null;
      this.workerBusy = false;
    }
    if (!this.worker) {
      this.worker = new Worker(
        new URL("../worker/solver.worker.ts", import.meta.url),
        { type: "module" }
      );
    }
    return this.worker;
  }

  ensureInitialSolve(cfg: WorkspaceConfig) {
    if (this.initialized) return;
    this.initialized = true;
    this.runSolve(cfg);
  }

  runSolve(rawCfg: WorkspaceConfig, overrideLocks?: RoomLock[]) {
    const cfg = $state.snapshot(rawCfg) as WorkspaceConfig;
    const ops = cfg.operators
      .map(resolveOperatorForSolver)
      .filter((x): x is OperatorInput => x !== null);
    if (!ops.length) {
      this.onError?.("当前干员名单为空，请先选择干员或点击「全员精四」");
      return;
    }
    const worker = this.ensureWorker(true);
    if (!worker) return;

    const id = ++this.reqId;
    this.workerBusy = true;
    this.solving = true;
    this.onError?.(null);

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
      locks: overrideLocks
        ? ($state.snapshot(overrideLocks) as RoomLock[])
        : cfg.locks,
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
      if (event.data.id !== this.reqId) return;
      this.workerBusy = false;
      this.solving = false;
      if (!event.data.ok || !event.data.result) {
        this.onError?.(event.data.error ?? "排班计算失败，请稍后重试");
        return;
      }
      if (!event.data.result.ok) {
        this.onError?.(event.data.result.error ?? "未找到可行方案");
        return;
      }
      this.result = event.data.result;
      if (isDailyBaseline) {
        this.baseline = event.data.result;
      }
    };
    worker.onerror = () => {
      this.workerBusy = false;
      this.solving = false;
      this.onError?.("排班计算遇到异常，请刷新页面重试");
    };
    worker.postMessage({ id, type: "solve", payload });
  }

  runManualEvaluate(rawCfg: WorkspaceConfig, rawAssignments: ManualRoomAssignment[]) {
    const cfg = $state.snapshot(rawCfg) as WorkspaceConfig;
    const assignments = $state.snapshot(rawAssignments) as ManualRoomAssignment[];
    const ops = cfg.operators
      .map(resolveOperatorForSolver)
      .filter((x): x is OperatorInput => x !== null);
    const worker = this.ensureWorker();
    if (!worker) return;

    const id = ++this.reqId;
    this.onError?.(null);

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
      if (event.data.id !== this.reqId) return;
      if (!event.data.ok || !event.data.result) {
        this.onError?.(event.data.error ?? "实时评估失败");
        return;
      }
      if (!event.data.result.ok) {
        this.onError?.(event.data.result.error ?? "方案不合法");
        return;
      }
      this.result = event.data.result;
    };
    worker.postMessage({ id, type: "evaluate", payload });
  }

  runQuickSnipe(rawCfg: WorkspaceConfig, nextKeep: boolean) {
    const nextCfg = $state.snapshot(rawCfg) as WorkspaceConfig;
    this.keepOtherRooms = nextKeep;
    if (this.debounceTimer) {
      clearTimeout(this.debounceTimer);
      this.debounceTimer = null;
    }
    if (nextCfg.cluePolicy.snipe_clues.length === 0) {
      if (this.workerBusy && this.worker) {
        this.reqId += 1;
        this.worker.terminate();
        this.worker = null;
        this.workerBusy = false;
        this.solving = false;
      }
      if (this.baseline) {
        this.result = this.baseline;
      } else {
        this.runSolve(nextCfg);
      }
      return;
    }
    const baseForLock = this.baseline ?? this.result;
    if (!this.baseline && this.result) {
      this.baseline = this.result;
    }
    const locksToUse = nextKeep ? buildKeepOtherLocks(baseForLock) : undefined;
    this.debounceTimer = setTimeout(() => {
      this.debounceTimer = null;
      this.runSolve(nextCfg, locksToUse);
    }, 120);
  }

  dispose() {
    if (this.debounceTimer) {
      clearTimeout(this.debounceTimer);
      this.debounceTimer = null;
    }
    this.reqId += 1;
    this.workerBusy = false;
    this.worker?.terminate();
    this.worker = null;
    this.solving = false;
  }
}

export const dijiangSolver = new DijiangSolverStore();
