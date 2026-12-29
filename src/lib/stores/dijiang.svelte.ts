import { browser } from "$app/env";
import { toast } from "svelte-sonner";
import { ensureShipCatalog } from "#lib/domains/dijiang/catalog";
import { OPERATOR_ID } from "#lib/domains/operators/operators.gen";
import {
  areRoomLocksEqual,
  defaultDijiangConfig,
  filterLocksByOwnedOperators,
  sanitizeDijiangConfig,
} from "#lib/domains/dijiang/config";
import { normalizeShiftStartHour } from "#lib/domains/dijiang/shift-time";
import {
  disposeDijiangWorker,
  evaluateDijiangAsync,
  isDijiangWorkerBusy,
  setDijiangWorkerErrorHandler,
  solveDijiangAsync,
} from "#lib/domains/dijiang/dijiang-worker-client";
import type {
  DijiangConfig,
  DijiangSolveOutput,
  EvaluateInput,
  GrowAllocation,
  ManualRoomAssignment,
  MfgKind,
  OperatorRosterInput,
  RoomLock,
  SolveInput,
  VerifiedDijiangOutput,
} from "#lib/domains/dijiang/types";
import {
  profileRosterToSolverEntries,
  type ProfileRosterMap,
} from "#lib/domains/roster/profile";
import {
  formatDijiangError,
  formatDijiangGoal,
  formatMfgPairSummary,
} from "#lib/i18n/dijiang";
import { clamp } from "#lib/utils/math";
import { snapshotClone } from "#lib/utils/snapshot.svelte";
import { createPersistedSlice } from "#lib/utils/storage";
import { registerWasmHotReload } from "#lib/wasm-hmr";
import { rosterStore } from "./roster.svelte";

const SNIPE_DEBOUNCE_MS = 120;
const AUTO_SOLVE_DEBOUNCE_MS = 220;

function buildKeepOtherLocks(base: DijiangSolveOutput | null): RoomLock[] {
  if (!base?.center) return [];
  const locks: RoomLock[] = [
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
    .filter((e) => e.owned && e.id !== OPERATOR_ID.endministrator)
    .map(
      (e) =>
        `${e.id}:${e.elite}:${
          e.latestSpaceshipSkillNodes === undefined
            ? "*"
            : [...e.latestSpaceshipSkillNodes].sort().join(",")
        }`,
    )
    .join("|");
  return `${JSON.stringify(config)}::${opsKey}`;
}

class DijiangStore {
  private readonly slice = createPersistedSlice<DijiangConfig>({
    key: "efkit:dijiang",
    label: "帝江号排班配置",
    fallback: defaultDijiangConfig,
    sanitize: sanitizeDijiangConfig,
  });

  private readonly shiftStartHourSlice = createPersistedSlice<number>({
    key: "efkit:dijiang_start_hour",
    label: "帝江号排班起始时刻",
    fallback: () => 0,
    sanitize: normalizeShiftStartHour,
    warnOnUnavailable: false,
  });

  result = $state<DijiangSolveOutput | null>(null);
  solvedResult = $state<DijiangSolveOutput | null>(null);
  baseline = $state<DijiangSolveOutput | null>(null);
  keepOtherRooms = $state(false);
  solving = $state(false);
  evaluating = $state(false);
  lastError = $state<string | null>(null);
  private resultFingerprint = $state<string | null>(null);
  private baselineFingerprint = $state<string | null>(null);
  private scheduledFingerprint = $state<string | null>(null);
  private failedFingerprint = $state<string | null>(null);

  private reqSeq = 0;
  private inFlightFingerprint: string | null = null;
  private pendingTimer: ReturnType<typeof setTimeout> | null = null;

  constructor() {
    setDijiangWorkerErrorHandler((msg) => {
      this.reqSeq += 1;
      this.solving = false;
      this.evaluating = false;
      this.inFlightFingerprint = null;
      this.lastError = msg;
      toast.error(msg);
    });
  }

  get busy(): boolean {
    return this.solving || this.evaluating;
  }

  get pendingAutoSolve(): boolean {
    return this.scheduledFingerprint !== null;
  }

  get isMemoryFallback(): boolean {
    return this.slice.isMemoryFallback;
  }

  get lastPersistError(): unknown {
    return this.slice.lastPersistError;
  }

  clearLastPersistError(): void {
    this.slice.clearLastPersistError();
  }

  get config(): DijiangConfig {
    return this.slice.current;
  }

  get shiftStartHour(): number {
    return this.shiftStartHourSlice.current;
  }

  setShiftStartHour(hour: number): void {
    this.shiftStartHourSlice.current = normalizeShiftStartHour(hour);
  }

  readonly currentFingerprint = $derived(
    computeDijiangFingerprint(this.slice.current, rosterStore.roster),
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
      growLevel: this.slice.current.levels.grow,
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
    const prev = snapshotClone(this.slice.current);
    const raw = typeof nextOrUpdater === "function" ? nextOrUpdater(prev) : nextOrUpdater;
    const next = sanitizeDijiangConfig(raw);
    this.slice.current = next;
    return next;
  }

  private cancelPendingSolves(): void {
    if (this.pendingTimer !== null) {
      clearTimeout(this.pendingTimer);
      this.pendingTimer = null;
    }
    this.scheduledFingerprint = null;
  }

  private scheduleSolveAfter(
    delayMs: number,
    fp: string,
    task: () => Promise<void>,
  ): void {
    this.cancelPendingSolves();
    this.scheduledFingerprint = fp;
    this.pendingTimer = setTimeout(() => {
      this.pendingTimer = null;
      this.scheduledFingerprint = null;
      void task();
    }, delayMs);
  }

  /**
   * Schedules a debounced automatic re-solve when config or roster changes on the
   * Dijiang page. Immediately cancels obsolete in-flight workers when the user
   * edits away or reverts back to the already-solved fingerprint, and safely
   * deduplicates against in-flight evaluations, quick-snipe runs, and errors.
   */
  scheduleAutoSolve(): void {
    if (!browser || typeof Worker === "undefined") return;
    const fp = this.currentFingerprint;
    if (this.inFlightFingerprint === fp) return;
    if (this.scheduledFingerprint === fp) return;
    if (this.inFlightFingerprint !== null) {
      this.reqSeq += 1;
      this.terminateWorker("排班配置已变更，已取消过期计算");
    }
    if (this.result !== null && this.resultFingerprint === fp) {
      this.cancelPendingSolves();
      this.lastError = null;
      this.failedFingerprint = null;
      return;
    }
    if (this.failedFingerprint === fp) return;
    this.scheduleSolveAfter(AUTO_SOLVE_DEBOUNCE_MS, fp, () => this.runSolve());
  }

  private terminateWorker(reason = "排班计算线程已释放"): void {
    disposeDijiangWorker(reason);
    this.solving = false;
    this.evaluating = false;
    this.inFlightFingerprint = null;
  }

  async ensureInitialSolve(): Promise<void> {
    if (!browser) return;
    if (this.verifiedDailyOutput !== null) return;
    if (this.solving && this.inFlightFingerprint === this.currentFingerprint) return;
    await this.runSolve();
  }

  async refreshIfStale(): Promise<void> {
    if (!browser || typeof Worker === "undefined") return;
    if (this.result === null || !this.isResultStale) return;
    if (this.solving && this.inFlightFingerprint === this.currentFingerprint) return;
    await this.runSolve();
  }

  async runSolve(
    explicitCfg?: DijiangConfig,
    overrideLocks?: RoomLock[],
  ): Promise<void> {
    this.cancelPendingSolves();
    const seq = ++this.reqSeq;
    const cfg = explicitCfg
      ? snapshotClone(explicitCfg)
      : snapshotClone(this.slice.current);
    const roster = snapshotClone(rosterStore.roster);
    const initialFp = computeDijiangFingerprint(cfg, roster);
    this.inFlightFingerprint = initialFp;
    this.failedFingerprint = null;

    const shipCatalog = await ensureShipCatalog();
    if (seq !== this.reqSeq) return;
    const solverEntries = profileRosterToSolverEntries(roster, shipCatalog);
    const ownedSet = new Set(solverEntries.map((entry) => entry.id));
    cfg.locks = filterLocksByOwnedOperators(cfg.locks, ownedSet);
    if (!explicitCfg && !areRoomLocksEqual(this.slice.current.locks, cfg.locks)) {
      this.slice.current = sanitizeDijiangConfig({
        ...snapshotClone(this.slice.current),
        locks: cfg.locks,
      });
    }
    const fp = computeDijiangFingerprint(cfg, roster);
    this.inFlightFingerprint = fp;
    const ops: OperatorRosterInput[] = solverEntries.map((entry) => ({
      id: entry.id,
      owned: true,
      elite: entry.elite,
      ...(entry.latestSpaceshipSkillNodes
        ? { active_skill_ids: [...entry.latestSpaceshipSkillNodes] }
        : {}),
    }));

    if (!ops.length) {
      if (isDijiangWorkerBusy()) {
        this.reqSeq += 1;
        this.terminateWorker();
      }
      this.inFlightFingerprint = null;
      this.failedFingerprint = fp;
      this.result = null;
      this.solvedResult = null;
      this.resultFingerprint = null;
      this.lastError = "当前可用干员为空，请先在干员名册勾选已持有干员";
      toast.warning(this.lastError);
      return;
    }

    if (!browser || typeof Worker === "undefined") {
      this.inFlightFingerprint = null;
      return;
    }

    const dailyCfg: DijiangConfig = {
      ...cfg,
      cluePolicy: { ...cfg.cluePolicy, snipe_clues: [] },
    };
    const dailyFp = computeDijiangFingerprint(dailyCfg, roster);
    this.solving = true;
    this.evaluating = false;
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
        const dailyOut = await solveDijiangAsync(dailyPayload);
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

      const output = await solveDijiangAsync(payload);
      if (seq !== this.reqSeq) return;
      if (!output.ok) {
        this.failedFingerprint = fp;
        this.lastError = output.error
          ? formatDijiangError(output.error)
          : "未找到可行排班方案";
        toast.error(this.lastError);
        return;
      }
      this.result = output;
      this.solvedResult = output;
      this.resultFingerprint = fp;
      this.failedFingerprint = null;
      if (isDailyBaseline && output.verified) {
        this.baseline = output;
        this.baselineFingerprint = fp;
      }
    } catch (err) {
      if (seq !== this.reqSeq) return;
      this.failedFingerprint = fp;
      this.lastError = err instanceof Error ? err.message : "排班计算失败";
      toast.error(this.lastError);
    } finally {
      if (seq === this.reqSeq) {
        this.solving = false;
        this.inFlightFingerprint = null;
      }
    }
  }

  async runManualEvaluate(assignments: ManualRoomAssignment[]): Promise<void> {
    this.cancelPendingSolves();
    const seq = ++this.reqSeq;
    const plainAssignments = snapshotClone(assignments);
    const cfg = snapshotClone(this.slice.current);
    const roster = snapshotClone(rosterStore.roster);
    this.inFlightFingerprint = computeDijiangFingerprint(cfg, roster);
    this.failedFingerprint = null;

    const shipCatalog = await ensureShipCatalog();
    if (seq !== this.reqSeq) return;
    const solverEntries = profileRosterToSolverEntries(roster, shipCatalog);
    const ownedSet = new Set(solverEntries.map((entry) => entry.id));
    cfg.locks = filterLocksByOwnedOperators(cfg.locks, ownedSet);
    if (!areRoomLocksEqual(this.slice.current.locks, cfg.locks)) {
      this.slice.current = sanitizeDijiangConfig({
        ...snapshotClone(this.slice.current),
        locks: cfg.locks,
      });
    }
    const fp = computeDijiangFingerprint(cfg, roster);
    this.inFlightFingerprint = fp;
    const ops: OperatorRosterInput[] = solverEntries.map((entry) => ({
      id: entry.id,
      owned: true,
      elite: entry.elite,
      ...(entry.latestSpaceshipSkillNodes
        ? { active_skill_ids: [...entry.latestSpaceshipSkillNodes] }
        : {}),
    }));

    if (!browser || typeof Worker === "undefined") {
      this.inFlightFingerprint = null;
      return;
    }

    this.solving = false;
    this.evaluating = true;
    this.inFlightFingerprint = fp;
    this.lastError = null;

    const payload: EvaluateInput = snapshotClone({
      operators: ops,
      levels: cfg.levels,
      mfg: cfg.mfg,
      grow: cfg.grow,
      assist: cfg.assist,
      clue_policy: cfg.cluePolicy,
      assignments: plainAssignments,
    });

    try {
      const output = await evaluateDijiangAsync(payload);
      if (seq !== this.reqSeq) return;
      if (!output.ok) {
        this.failedFingerprint = fp;
        this.lastError = output.error
          ? formatDijiangError(output.error)
          : "手动排班方案不合法";
        toast.error(this.lastError);
        return;
      }
      this.result = output;
      this.resultFingerprint = fp;
      this.failedFingerprint = null;
    } catch (err) {
      if (seq !== this.reqSeq) return;
      this.failedFingerprint = fp;
      this.lastError = err instanceof Error ? err.message : "实时评估失败";
      toast.error(this.lastError);
    } finally {
      if (seq === this.reqSeq) {
        this.evaluating = false;
        this.inFlightFingerprint = null;
      }
    }
  }

  runQuickSnipe(nextCfg: DijiangConfig, nextKeep: boolean): void {
    const prevWasDaily = this.slice.current.cluePolicy.snipe_clues.length === 0;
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
    this.cancelPendingSolves();
    this.failedFingerprint = null;

    const targetFp = computeDijiangFingerprint(snapshotCfg, rosterStore.roster);
    if (snapshotCfg.cluePolicy.snipe_clues.length === 0) {
      if (isDijiangWorkerBusy()) {
        this.reqSeq += 1;
        this.terminateWorker();
      }
      if (
        this.baseline &&
        this.baseline.ok &&
        this.baseline.verified &&
        this.baselineFingerprint === targetFp
      ) {
        this.result = this.baseline;
        this.solvedResult = this.baseline;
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
    this.scheduleSolveAfter(SNIPE_DEBOUNCE_MS, targetFp, () =>
      this.runSolve(snapshotCfg, locksToUse),
    );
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
    const shouldRecompute = this.result !== null || this.busy;
    this.cancelPendingSolves();
    this.reqSeq += 1;
    this.terminateWorker("WASM 模块已热更新");
    this.solvedResult = null;
    this.baseline = null;
    this.baselineFingerprint = null;
    this.resultFingerprint = null;
    this.failedFingerprint = null;

    if (!shouldRecompute) return;
    toast.info("WASM 已热更新，正在重算", { id: "wasm-hmr", duration: 1800 });
    void this.runSolve();
  }

  dispose(): void {
    this.cancelPendingSolves();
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
