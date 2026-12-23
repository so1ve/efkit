import { browser } from "$app/env";
import { clamp } from "#lib/utils/math";
import { snapshotClone } from "#lib/utils/snapshot.svelte";
import { createBirpc, type BirpcReturn } from "birpc";
import { PersistedState, useDebounce } from "runed";
import { toast } from "svelte-sonner";
import { ensureShipCatalog } from "#lib/domains/dijiang/catalog";
import {
  defaultDijiangConfig,
  sanitizeDijiangConfig,
  type DijiangConfig,
  type DijiangManualAssignment,
  type DijiangRoomLock,
  type DijiangSolveOutput,
  type EvaluateInput,
  type GrowAllocation,
  type MfgKind,
  type OperatorRosterInput,
  type SolveInput,
} from "#lib/domains/dijiang/types";
import type { DijiangWorkerApi } from "#lib/domains/dijiang/dijiang.worker";
import DijiangWorker from "#lib/domains/dijiang/dijiang.worker?worker";
import {
  formatDijiangError,
  formatDijiangGoal,
  formatMfgPairSummary,
} from "#lib/i18n/dijiang";
import { profileRosterToSolverEntries, type ProfileRosterMap } from "#lib/domains/roster/profile";
import { createMemoizedJsonSerializer } from "#lib/utils/storage";
import { registerWasmHotReload } from "#lib/wasm-hmr";
import { rosterStore } from "./roster.svelte";

function buildKeepOtherLocks(base: DijiangSolveOutput | null): DijiangRoomLock[] {
  if (!base?.center) return [];
  const locks: DijiangRoomLock[] = [
    {
      room_key: "control_center",
      hour: base.center.hour,
      locked_a: [...base.center.a],
      locked_b: [...base.center.b],
    },
  ];
  for (const r of base.rooms) {
    if (r.room_key === "reception") continue;
    locks.push({
      room_key: r.room_key,
      hour: r.hour,
      locked_a: [...r.a],
      locked_b: [...r.b],
    });
  }
  return locks;
}

function computeDijiangFingerprint(
  config: DijiangConfig,
  roster: ProfileRosterMap,
): string {
  const opsKey = Object.values(roster)
    .filter((e) => e.owned)
    .map((e) => `${e.id}:${e.elite}:${(e.latestSpaceshipSkillNodes ?? []).join(",")}`)
    .join("|");
  return `${JSON.stringify(config)}::${opsKey}`;
}

class DijiangStore {
  private readonly persisted = new PersistedState<DijiangConfig>(
    "efkit:dijiang",
    defaultDijiangConfig(),
    {
      serializer: createMemoizedJsonSerializer<DijiangConfig>({
        label: "帝江号排班配置",
        fallback: defaultDijiangConfig,
        sanitize: sanitizeDijiangConfig,
      }),
    },
  );

  result = $state<DijiangSolveOutput | null>(null);
  baseline = $state<DijiangSolveOutput | null>(null);
  keepOtherRooms = $state(false);
  solving = $state(false);
  lastError = $state<string | null>(null);
  private resultFingerprint = $state<string | null>(null);

  private worker: Worker | null = null;
  private rpc: BirpcReturn<DijiangWorkerApi, Record<string, never>> | null = null;
  private workerBusy = false;
  private reqSeq = 0;
  private initialized = false;

  private readonly scheduleSnipeSolve = useDebounce(
    (cfg: DijiangConfig, locks?: DijiangRoomLock[]) => {
      void this.runSolve(cfg, locks);
    },
    120,
  );

  get config(): DijiangConfig {
    return this.persisted.current;
  }

  readonly currentFingerprint = $derived(
    computeDijiangFingerprint(this.persisted.current, rosterStore.roster),
  );

  /** True when user edited Dijiang config or Roster after the latest schedule solve */
  readonly isResultStale = $derived(
    this.result !== null && this.resultFingerprint !== this.currentFingerprint,
  );

  updateConfig(
    nextOrUpdater: DijiangConfig | ((prev: DijiangConfig) => DijiangConfig),
  ): DijiangConfig {
    const prev = snapshotClone(this.persisted.current);
    const raw = typeof nextOrUpdater === "function" ? nextOrUpdater(prev) : nextOrUpdater;
    const next = sanitizeDijiangConfig(raw);
    this.persisted.current = next;
    return next;
  }

  private ensureClient(
    cancelBusy = false,
  ): BirpcReturn<DijiangWorkerApi, Record<string, never>> | null {
    if (!browser || typeof Worker === "undefined") return null;
    if (cancelBusy && this.workerBusy && this.worker) {
      this.terminateWorker();
    }
    if (!this.worker || !this.rpc) {
      const w = new DijiangWorker();
      w.onerror = () => {
        this.workerBusy = false;
        this.solving = false;
        this.lastError = "排班计算线程异常，请重试";
        toast.error(this.lastError);
        this.terminateWorker();
      };
      this.worker = w;
      this.rpc = createBirpc<DijiangWorkerApi, Record<string, never>>(
        {},
        {
          post: (data) => w.postMessage(data),
          on: (fn) => {
            w.addEventListener("message", (event) => fn(event.data));
          },
          timeout: 120_000,
        },
      );
    }
    return this.rpc;
  }

  private terminateWorker(reason = "排班计算线程已释放"): void {
    try {
      this.rpc?.$close(new Error(reason));
    } catch {
      // ignore close errors
    }
    this.worker?.terminate();
    this.worker = null;
    this.rpc = null;
    this.workerBusy = false;
  }

  async ensureInitialSolve(): Promise<void> {
    if (!browser) return;
    if (this.initialized && !this.isResultStale) return;
    this.initialized = true;
    await this.runSolve();
  }

  async runSolve(
    explicitCfg?: DijiangConfig,
    overrideLocks?: DijiangRoomLock[],
  ): Promise<void> {
    const shipCatalog = await ensureShipCatalog();
    const cfg = explicitCfg
      ? snapshotClone(explicitCfg)
      : snapshotClone(this.persisted.current);
    const roster = snapshotClone(rosterStore.roster);
    const solverEntries = profileRosterToSolverEntries(roster, shipCatalog);
    const ops: OperatorRosterInput[] = solverEntries.map((entry) => ({
      id: entry.id,
      owned: true,
      elite: entry.elite,
      ...(entry.latestSpaceshipSkillNodes
        ? { active_skill_ids: entry.latestSpaceshipSkillNodes }
        : {}),
    }));

    if (!ops.length) {
      this.lastError = "当前可用干员为空，请先在干员名册勾选已持有干员";
      toast.warning(this.lastError);
      return;
    }

    const rpc = this.ensureClient(true);
    if (!rpc) return;

    const seq = ++this.reqSeq;
    const fp = computeDijiangFingerprint(cfg, roster);
    this.workerBusy = true;
    this.solving = true;
    this.lastError = null;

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

    const isDailyBaseline = cfg.cluePolicy.snipe_clues.length === 0 && !overrideLocks;
    try {
      const output = await rpc.solve(payload);
      if (seq !== this.reqSeq) return;
      this.workerBusy = false;
      this.solving = false;
      if (!output.ok) {
        this.lastError = output.error
          ? formatDijiangError(output.error)
          : "未找到可行排班方案";
        toast.error(this.lastError);
        return;
      }
      this.result = output;
      this.resultFingerprint = fp;
      if (isDailyBaseline) {
        this.baseline = output;
      }
    } catch (err) {
      if (seq !== this.reqSeq) return;
      this.workerBusy = false;
      this.solving = false;
      this.lastError = err instanceof Error ? err.message : "排班计算失败";
      toast.error(this.lastError);
    }
  }

  async runManualEvaluate(assignments: DijiangManualAssignment[]): Promise<void> {
    const shipCatalog = await ensureShipCatalog();
    const cfg = snapshotClone(this.persisted.current);
    const roster = snapshotClone(rosterStore.roster);
    const ops: OperatorRosterInput[] = profileRosterToSolverEntries(roster, shipCatalog).map(
      (entry) => ({
        id: entry.id,
        owned: true,
        elite: entry.elite,
        ...(entry.latestSpaceshipSkillNodes
          ? { active_skill_ids: entry.latestSpaceshipSkillNodes }
          : {}),
      }),
    );

    const rpc = this.ensureClient(false);
    if (!rpc) return;

    const seq = ++this.reqSeq;
    const fp = computeDijiangFingerprint(cfg, roster);
    this.lastError = null;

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

    try {
      const output = await rpc.evaluate(payload);
      if (seq !== this.reqSeq) return;
      if (!output.ok) {
        this.lastError = output.error
          ? formatDijiangError(output.error)
          : "手动排班方案不合法";
        toast.error(this.lastError);
        return;
      }
      this.result = output;
      this.resultFingerprint = fp;
    } catch (err) {
      if (seq !== this.reqSeq) return;
      this.lastError = err instanceof Error ? err.message : "实时评估失败";
      toast.error(this.lastError);
    }
  }

  runQuickSnipe(nextCfg: DijiangConfig, nextKeep: boolean): void {
    const snapshotCfg = this.updateConfig(nextCfg);
    this.keepOtherRooms = nextKeep;
    this.scheduleSnipeSolve.cancel();

    if (snapshotCfg.cluePolicy.snipe_clues.length === 0) {
      if (this.workerBusy) {
        this.reqSeq += 1;
        this.terminateWorker();
        this.solving = false;
      }
      if (this.baseline && this.resultFingerprint === this.currentFingerprint) {
        this.result = this.baseline;
      } else {
        void this.runSolve(snapshotCfg);
      }
      return;
    }

    const baseForLock = this.baseline ?? this.result;
    if (!this.baseline && this.result) {
      this.baseline = this.result;
    }
    const locksToUse = nextKeep ? buildKeepOtherLocks(baseForLock) : undefined;
    void this.scheduleSnipeSolve(snapshotCfg, locksToUse);
  }

  applyRecommendedMfg(nextMfg: [MfgKind, MfgKind]): void {
    const nextCfg = this.updateConfig((cur) => ({
      ...cur,
      mfg: [...nextMfg] as [MfgKind, MfgKind],
    }));
    toast.success(`已将制造舱切换为「${formatMfgPairSummary(nextMfg)}」并重算排班`);
    void this.runSolve(nextCfg);
  }

  applyRecommendedGrow(nextGrow: GrowAllocation): void {
    const nextCfg = this.updateConfig((cur) => {
      const neededPlots = nextGrow.crystal + nextGrow.fungus + nextGrow.mineral;
      const minLevel = clamp(Math.ceil(neededPlots / 3), cur.levels.grow, 3);
      const nextLevels =
        minLevel !== cur.levels.grow
          ? { ...cur.levels, grow: minLevel, center: Math.max(cur.levels.center, 5) }
          : cur.levels;
      return { ...cur, levels: nextLevels, grow: { ...nextGrow } };
    });
    toast.success(
      `已按缺口调整培养舱为「${formatDijiangGoal("crystal")} ${nextGrow.crystal} / ${formatDijiangGoal("fungus")} ${nextGrow.fungus} / ${formatDijiangGoal("mineral")} ${nextGrow.mineral}」`,
    );
    void this.runSolve(nextCfg);
  }

  handleWasmHotReload(): void {
    if (!browser) return;
    const shouldRecompute = this.result !== null || this.solving;
    this.scheduleSnipeSolve.cancel();
    this.reqSeq += 1;
    this.terminateWorker("WASM 模块已热更新");
    this.solving = false;
    this.baseline = null;
    this.resultFingerprint = null;

    if (!shouldRecompute) return;
    toast.info("WASM 已热更新，正在重算", { id: "wasm-hmr", duration: 1800 });
    void this.runSolve();
  }

  dispose(): void {
    this.scheduleSnipeSolve.cancel();
    this.reqSeq += 1;
    this.terminateWorker();
    this.solving = false;
  }
}

export const dijiangStore = new DijiangStore();

if (import.meta.hot) {
  import.meta.hot.dispose(() => {
    dijiangStore.dispose();
  });
  registerWasmHotReload(import.meta.hot, () => {
    dijiangStore.handleWasmHotReload();
  });
}
