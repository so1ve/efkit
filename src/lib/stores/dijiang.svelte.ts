import { browser } from "$app/env";
import { clamp } from "#lib/utils/math";
import { snapshotClone } from "#lib/utils/snapshot.svelte";
import { createBirpc, type BirpcReturn } from "birpc";
import { PersistedState } from "runed";
import { toast } from "svelte-sonner";
import { createSafeLocalStorageWindow } from "#lib/domains/archive";
import { ensureShipCatalog } from "#lib/domains/dijiang/catalog";
import {
  areRoomLocksEqual,
  defaultDijiangConfig,
  filterLocksByOwnedOperators,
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
  type VerifiedDijiangOutput,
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

const SNIPE_DEBOUNCE_MS = 120;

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
  private readonly storage = createSafeLocalStorageWindow({
    onStorageUnavailable: () => {
      if (typeof window !== "undefined") {
        toast.warning("本地存储不可用，帝江号排班配置已切换为仅内存模式（刷新后不保留）", {
          id: "efkit-storage-unavailable",
        });
      }
    },
  });

  private readonly persisted = new PersistedState<DijiangConfig>(
    "efkit:dijiang",
    defaultDijiangConfig(),
    {
      window: this.storage.window,
      serializer: createMemoizedJsonSerializer<DijiangConfig>({
        label: "帝江号排班配置",
        fallback: defaultDijiangConfig,
        sanitize: sanitizeDijiangConfig,
      }),
    },
  );

  get isMemoryFallback(): boolean {
    return this.storage.state.memoryFallback;
  }

  get lastPersistError(): unknown {
    return this.storage.state.lastWriteError;
  }

  clearLastPersistError(): void {
    this.storage.state.clearLastWriteError();
  }

  result = $state<DijiangSolveOutput | null>(null);
  baseline = $state<DijiangSolveOutput | null>(null);
  keepOtherRooms = $state(false);
  solving = $state(false);
  lastError = $state<string | null>(null);
  private resultFingerprint = $state<string | null>(null);
  private baselineFingerprint = $state<string | null>(null);

  private worker: Worker | null = null;
  private rpc: BirpcReturn<DijiangWorkerApi, Record<string, never>> | null = null;
  private workerBusy = false;
  private reqSeq = 0;
  private inFlightFingerprint: string | null = null;
  private snipeTimer: ReturnType<typeof setTimeout> | null = null;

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

  /**
   * Verified, up-to-date daily output for downstream consumers (e.g. Planner).
   * Returns `null` when unsolved, stale, failed, or unverified.
   */
  readonly verifiedDailyOutput = $derived.by<VerifiedDijiangOutput | null>(() => {
    const res = this.result;
    if (!res || !res.ok || !res.verified) return null;
    if (this.resultFingerprint !== this.currentFingerprint) return null;
    const growDailyEqHoursByKind = { crystal: 0, fungus: 0, mineral: 0 };
    for (const item of res.production.grow_items) {
      if (
        item.kind === "crystal" ||
        item.kind === "fungus" ||
        item.kind === "mineral"
      ) {
        growDailyEqHoursByKind[item.kind] += item.eq_hours;
      }
    }
    return {
      opExpDaily: res.production.op_exp_daily,
      wpExpDaily: res.production.wp_exp_daily,
      clueDaily: res.production.clue_daily,
      growLevel: this.persisted.current.levels.grow,
      growDailyEqHoursByKind,
      growDailyEqHoursTotal:
        growDailyEqHoursByKind.crystal +
        growDailyEqHoursByKind.fungus +
        growDailyEqHoursByKind.mineral,
      production: res.production,
    };
  });

  updateConfig(
    nextOrUpdater: DijiangConfig | ((prev: DijiangConfig) => DijiangConfig),
  ): DijiangConfig {
    const prev = snapshotClone(this.persisted.current);
    const raw = typeof nextOrUpdater === "function" ? nextOrUpdater(prev) : nextOrUpdater;
    const next = sanitizeDijiangConfig(raw);
    this.persisted.current = next;
    return next;
  }

  private cancelSnipeTimer(): void {
    if (this.snipeTimer !== null) {
      clearTimeout(this.snipeTimer);
      this.snipeTimer = null;
    }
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
        if (this.worker !== w) return;
        this.workerBusy = false;
        this.solving = false;
        this.inFlightFingerprint = null;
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
    this.solving = false;
    this.inFlightFingerprint = null;
  }

  async ensureInitialSolve(): Promise<void> {
    if (!browser) return;
    if (this.verifiedDailyOutput !== null) return;
    if (this.solving && this.inFlightFingerprint === this.currentFingerprint) return;
    await this.runSolve();
  }

  async runSolve(
    explicitCfg?: DijiangConfig,
    overrideLocks?: DijiangRoomLock[],
  ): Promise<void> {
    this.cancelSnipeTimer();
    const shipCatalog = await ensureShipCatalog();
    const cfg = explicitCfg
      ? snapshotClone(explicitCfg)
      : snapshotClone(this.persisted.current);
    const roster = snapshotClone(rosterStore.roster);
    const solverEntries = profileRosterToSolverEntries(roster, shipCatalog);
    const ownedSet = new Set(solverEntries.map((entry) => entry.id));
    cfg.locks = filterLocksByOwnedOperators(cfg.locks, ownedSet);
    if (!explicitCfg && !areRoomLocksEqual(this.persisted.current.locks, cfg.locks)) {
      this.persisted.current = sanitizeDijiangConfig({
        ...snapshotClone(this.persisted.current),
        locks: cfg.locks,
      });
    }
    const ops: OperatorRosterInput[] = solverEntries.map((entry) => ({
      id: entry.id,
      owned: true,
      elite: entry.elite,
      ...(entry.latestSpaceshipSkillNodes
        ? { active_skill_ids: [...entry.latestSpaceshipSkillNodes] }
        : {}),
    }));

    if (!ops.length) {
      if (this.workerBusy) {
        this.reqSeq += 1;
        this.terminateWorker();
      }
      this.lastError = "当前可用干员为空，请先在干员名册勾选已持有干员";
      toast.warning(this.lastError);
      return;
    }

    const rpc = this.ensureClient(true);
    if (!rpc) return;

    const seq = ++this.reqSeq;
    const fp = computeDijiangFingerprint(cfg, roster);
    const dailyCfg: DijiangConfig = {
      ...cfg,
      cluePolicy: { ...cfg.cluePolicy, snipe_clues: [] },
    };
    const dailyFp = computeDijiangFingerprint(dailyCfg, roster);
    this.workerBusy = true;
    this.solving = true;
    this.inFlightFingerprint = fp;
    this.lastError = null;

    const isDailyBaseline = cfg.cluePolicy.snipe_clues.length === 0 && !overrideLocks;
    try {
      if (
        cfg.cluePolicy.snipe_clues.length > 0 &&
        (!this.baseline ||
          !this.baseline.ok ||
          !this.baseline.verified ||
          this.baselineFingerprint !== dailyFp)
      ) {
        const dailyPayload: SolveInput = snapshotClone({
          operators: ops,
          levels: dailyCfg.levels,
          mfg: dailyCfg.mfg,
          grow: dailyCfg.grow,
          priority: dailyCfg.priority,
          objective: dailyCfg.objective,
          weights: dailyCfg.weights,
          assist: dailyCfg.assist,
          clue_policy: dailyCfg.cluePolicy,
          locks: dailyCfg.locks,
          max_nodes: 2_000_000,
        });
        const dailyOut = await rpc.solve(dailyPayload);
        if (seq !== this.reqSeq) return;
        if (dailyOut.ok && dailyOut.verified) {
          this.baseline = dailyOut;
          this.baselineFingerprint = dailyFp;
        }
      }

      const rawLocks =
        overrideLocks ??
        (cfg.cluePolicy.snipe_clues.length > 0 && this.keepOtherRooms && this.baseline
          ? buildKeepOtherLocks(this.baseline)
          : cfg.locks);
      const effectiveLocks = filterLocksByOwnedOperators(rawLocks, ownedSet);

      const payload: SolveInput = snapshotClone({
        operators: ops,
        levels: cfg.levels,
        mfg: cfg.mfg,
        grow: cfg.grow,
        priority: cfg.priority,
        objective: cfg.objective,
        weights: cfg.weights,
        assist: cfg.assist,
        clue_policy: cfg.cluePolicy,
        locks: effectiveLocks,
        max_nodes: 2_000_000,
      });

      const output = await rpc.solve(payload);
      if (seq !== this.reqSeq) return;
      if (!output.ok) {
        this.lastError = output.error
          ? formatDijiangError(output.error)
          : "未找到可行排班方案";
        toast.error(this.lastError);
        return;
      }
      this.result = output;
      this.resultFingerprint = fp;
      if (isDailyBaseline && output.verified) {
        this.baseline = output;
        this.baselineFingerprint = fp;
      }
    } catch (err) {
      if (seq !== this.reqSeq) return;
      this.lastError = err instanceof Error ? err.message : "排班计算失败";
      toast.error(this.lastError);
    } finally {
      if (seq === this.reqSeq) {
        this.workerBusy = false;
        this.solving = false;
        this.inFlightFingerprint = null;
      }
    }
  }

  async runManualEvaluate(assignments: DijiangManualAssignment[]): Promise<void> {
    this.cancelSnipeTimer();
    const plainAssignments = snapshotClone(assignments);
    const shipCatalog = await ensureShipCatalog();
    const cfg = snapshotClone(this.persisted.current);
    const roster = snapshotClone(rosterStore.roster);
    const ops: OperatorRosterInput[] = profileRosterToSolverEntries(roster, shipCatalog).map(
      (entry) => ({
        id: entry.id,
        owned: true,
        elite: entry.elite,
        ...(entry.latestSpaceshipSkillNodes
          ? { active_skill_ids: [...entry.latestSpaceshipSkillNodes] }
          : {}),
      }),
    );

    const rpc = this.ensureClient(true);
    if (!rpc) return;

    const seq = ++this.reqSeq;
    const fp = computeDijiangFingerprint(cfg, roster);
    this.workerBusy = true;
    this.solving = false;
    this.inFlightFingerprint = fp;
    this.lastError = null;

    const payload: EvaluateInput = snapshotClone({
      operators: ops,
      levels: cfg.levels,
      mfg: cfg.mfg,
      grow: cfg.grow,
      priority: cfg.priority,
      assist: cfg.assist,
      clue_policy: cfg.cluePolicy,
      assignments: plainAssignments,
    });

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
    } finally {
      if (seq === this.reqSeq) {
        this.workerBusy = false;
        this.solving = false;
        this.inFlightFingerprint = null;
      }
    }
  }

  runQuickSnipe(nextCfg: DijiangConfig, nextKeep: boolean): void {
    const prevWasDaily = this.persisted.current.cluePolicy.snipe_clues.length === 0;
    const prevFingerprint = this.currentFingerprint;
    if (
      prevWasDaily &&
      this.result &&
      this.result.ok &&
      this.result.verified &&
      this.resultFingerprint === prevFingerprint
    ) {
      this.baseline = this.result;
      this.baselineFingerprint = prevFingerprint;
    }

    const snapshotCfg = this.updateConfig(nextCfg);
    this.keepOtherRooms = nextKeep;
    this.cancelSnipeTimer();

    if (snapshotCfg.cluePolicy.snipe_clues.length === 0) {
      if (this.workerBusy) {
        this.reqSeq += 1;
        this.terminateWorker();
      }
      const targetFp = computeDijiangFingerprint(snapshotCfg, rosterStore.roster);
      if (
        this.baseline &&
        this.baseline.ok &&
        this.baseline.verified &&
        this.baselineFingerprint === targetFp
      ) {
        this.result = this.baseline;
        this.resultFingerprint = targetFp;
        this.lastError = null;
      } else {
        void this.runSolve(snapshotCfg);
      }
      return;
    }

    const dailyCfg: DijiangConfig = {
      ...snapshotCfg,
      cluePolicy: { ...snapshotCfg.cluePolicy, snipe_clues: [] },
    };
    const dailyFp = computeDijiangFingerprint(dailyCfg, rosterStore.roster);
    const hasValidDailyBaseline = Boolean(
      this.baseline &&
        this.baseline.ok &&
        this.baseline.verified &&
        this.baselineFingerprint === dailyFp,
    );
    const locksToUse =
      nextKeep && hasValidDailyBaseline ? buildKeepOtherLocks(this.baseline) : undefined;
    this.snipeTimer = setTimeout(() => {
      this.snipeTimer = null;
      void this.runSolve(snapshotCfg, locksToUse);
    }, SNIPE_DEBOUNCE_MS);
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
    this.cancelSnipeTimer();
    this.reqSeq += 1;
    this.terminateWorker("WASM 模块已热更新");
    this.baseline = null;
    this.baselineFingerprint = null;
    this.resultFingerprint = null;

    if (!shouldRecompute) return;
    toast.info("WASM 已热更新，正在重算", { id: "wasm-hmr", duration: 1800 });
    void this.runSolve();
  }

  dispose(): void {
    this.cancelSnipeTimer();
    this.reqSeq += 1;
    this.terminateWorker();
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
