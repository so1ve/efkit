import { browser } from "$app/env";
import { toast } from "svelte-sonner";
import { ensureShipCatalog } from "#lib/domains/dijiang/catalog";
import {
  areRoomLocksEqual,
  defaultDijiangConfig,
  filterLocksByOwnedOperators,
  sanitizeDijiangConfig,
} from "#lib/domains/dijiang/config";
import {
  disposeDijiangWorker,
  evaluateDijiangAsync,
  isDijiangWorkerBusy,
  setDijiangWorkerErrorHandler,
  solveDijiangAsync,
} from "#lib/domains/dijiang/dijiang-worker-client";
import { normalizeShiftStartHour } from "#lib/domains/dijiang/shift-time";
import type {
  DijiangConfig,
  DijiangSolveOutput,
  EvaluateInput,
  GrowAllocation,
  ManualRoomAssignment,
  MfgKind,
  OperatorRosterInput,
  RoomKey,
  RoomLock,
  SolveInput,
  VerifiedDijiangOutput,
} from "#lib/domains/dijiang/types";
import {
  OPERATOR_ID,
  OPERATOR_META,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import {
  profileRosterToSolverEntries,
  type ProfileRosterMap,
} from "#lib/domains/roster/profile";
import {
  formatDijiangCategory,
  formatDijiangError,
  formatDijiangGoal,
  formatDijiangRoom,
  formatMfgPairSummary,
} from "#lib/i18n/dijiang";
import {
  appHistory,
  toastWithUndo,
  type TransactionMeta,
  type TxId,
  type WriteReason,
} from "#lib/stores/history.svelte";
import {
  createReversibleAtom,
  createReversibleSlice,
} from "#lib/utils/history.svelte";
import { jsonValuesEqual } from "#lib/utils/json-equal";
import { clamp, clampInt } from "#lib/utils/math";
import { snapshotClone } from "#lib/utils/snapshot.svelte";
import { registerWasmHotReload } from "#lib/wasm-hmr";
import { onRosterAfterWrite, rosterStore } from "./roster.svelte";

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

function computeConfigRosterFingerprint(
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

function computeEffectiveFingerprint(
  config: DijiangConfig,
  roster: ProfileRosterMap,
  manualAssignments: readonly ManualRoomAssignment[] | null,
  keepOtherRooms: boolean,
): string {
  const base = computeConfigRosterFingerprint(config, roster);
  if (manualAssignments !== null) {
    return `${base}::manual:${JSON.stringify(manualAssignments)}`;
  }
  if (config.cluePolicy.snipe_clues.length > 0 && keepOtherRooms) {
    return `${base}::keep`;
  }
  return base;
}

function sanitizeManualAssignments(
  raw: ManualRoomAssignment[] | null,
): ManualRoomAssignment[] | null {
  if (raw === null || !Array.isArray(raw) || raw.length === 0) return null;
  return raw.map((item) => ({
    room_key: item.room_key,
    hour: clampInt(item.hour, 1, 23, 12),
    a: [...item.a],
    b: [...item.b],
    assist: item.assist
      ? {
          points: item.assist.points,
          shift: item.assist.shift,
          cycle: item.assist.cycle.map((day) => [...day]),
        }
      : null,
  }));
}

function buildManualAssignmentsFromResult(
  result: DijiangSolveOutput | null,
): ManualRoomAssignment[] {
  if (!result?.center) return [];
  return [
    {
      room_key: "control_center",
      hour: result.center.hour,
      a: [...result.center.a],
      b: [...result.center.b],
      assist: null,
    },
    ...result.rooms.map((r) => ({
      room_key: r.room_key,
      hour: r.hour,
      a: [...r.a],
      b: [...r.b],
      assist: r.assist
        ? {
            points: r.assist.points,
            shift: r.assist.shift,
            cycle: r.assist.cycle.map((day) => [...day]),
          }
        : null,
    })),
  ];
}

function swapOperatorInManualAssignments(
  assignments: ManualRoomAssignment[],
  roomKey: RoomKey,
  shift: "A" | "B",
  oldOperatorId: OperatorId,
  newOperatorId: OperatorId,
): ManualRoomAssignment[] | null {
  const tgt = assignments.find((a) => a.room_key === roomKey);
  if (!tgt) return null;
  const tgtList = shift === "A" ? tgt.a : tgt.b;
  const oldIdx = tgtList.indexOf(oldOperatorId);
  if (oldIdx < 0) return null;
  for (const a of assignments) {
    const ia = a.a.indexOf(newOperatorId);
    if (ia >= 0) {
      a.a[ia] = oldOperatorId;
      break;
    }
    const ib = a.b.indexOf(newOperatorId);
    if (ib >= 0) {
      a.b[ib] = oldOperatorId;
      break;
    }
  }
  tgtList[oldIdx] = newOperatorId;
  return assignments;
}

function pruneLocksForManualAssignments(
  locks: readonly RoomLock[],
  assignments: readonly ManualRoomAssignment[],
): RoomLock[] {
  if (assignments.length === 0) return [...locks];
  const byRoom = new Map(assignments.map((a) => [a.room_key, a]));
  const out: RoomLock[] = [];
  for (const l of locks) {
    const asgn = byRoom.get(l.room_key);
    if (!asgn) continue;
    const lockedA = l.locked_a.filter((id) => asgn.a.includes(id));
    const lockedB = l.locked_b.filter((id) => asgn.b.includes(id));
    if (l.hour != null || lockedA.length > 0 || lockedB.length > 0) {
      out.push({
        room_key: l.room_key,
        hour: l.hour,
        locked_a: lockedA,
        locked_b: lockedB,
      });
    }
  }
  return out;
}

function toggleOperatorLockInLocks(
  locks: readonly RoomLock[],
  roomKey: RoomKey,
  shift: "A" | "B",
  operatorId: OperatorId,
  assignments?: readonly ManualRoomAssignment[],
): RoomLock[] {
  const baseLocks =
    assignments && assignments.length > 0
      ? pruneLocksForManualAssignments(locks, assignments)
      : locks;
  const cleaned = baseLocks.map((l) => ({
    ...l,
    locked_a: l.locked_a.filter((id) => id !== operatorId),
    locked_b: l.locked_b.filter((id) => id !== operatorId),
  }));
  const wasHere = baseLocks.some(
    (l) =>
      l.room_key === roomKey &&
      (shift === "A"
        ? l.locked_a.includes(operatorId)
        : l.locked_b.includes(operatorId)),
  );
  if (wasHere) {
    return cleaned.filter(
      (l) => l.hour != null || l.locked_a.length > 0 || l.locked_b.length > 0,
    );
  }
  const existing = cleaned.find((l) => l.room_key === roomKey);
  if (existing) {
    if (shift === "A") existing.locked_a.push(operatorId);
    else existing.locked_b.push(operatorId);
    return cleaned;
  }
  return [
    ...cleaned,
    {
      room_key: roomKey,
      hour: null,
      locked_a: shift === "A" ? [operatorId] : [],
      locked_b: shift === "B" ? [operatorId] : [],
    },
  ];
}

function toggleHourLockInLocks(
  locks: readonly RoomLock[],
  roomKey: RoomKey,
  hour: number,
): RoomLock[] {
  const existing = locks.find((l) => l.room_key === roomKey);
  if (existing) {
    return locks
      .map((l) =>
        l.room_key === roomKey ? { ...l, hour: l.hour != null ? null : hour } : l,
      )
      .filter((l) => l.hour != null || l.locked_a.length > 0 || l.locked_b.length > 0);
  }
  return [...locks, { room_key: roomKey, hour, locked_a: [], locked_b: [] }];
}

function inferConfigTransactionMeta(
  before: DijiangConfig,
  after: DijiangConfig,
): TransactionMeta {
  const levelsChanged = !jsonValuesEqual(before.levels, after.levels);
  const mfgChanged = !jsonValuesEqual(before.mfg, after.mfg);
  const growChanged = !jsonValuesEqual(before.grow, after.grow);
  const priorityChanged = !jsonValuesEqual(before.priority, after.priority);
  const objectiveChanged = before.objective !== after.objective;
  const weightsChanged = !jsonValuesEqual(before.weights, after.weights);
  const assistChanged = before.assist !== after.assist;
  const cluePolicyChanged = !jsonValuesEqual(before.cluePolicy, after.cluePolicy);
  const locksChanged = !jsonValuesEqual(before.locks, after.locks);

  const changedCount =
    Number(levelsChanged) +
    Number(mfgChanged) +
    Number(growChanged) +
    Number(priorityChanged) +
    Number(objectiveChanged) +
    Number(weightsChanged) +
    Number(assistChanged) +
    Number(cluePolicyChanged) +
    Number(locksChanged);

  if (changedCount === 1) {
    if (levelsChanged) return { label: "调整舱室等级" };
    if (mfgChanged) return { label: "调整制造舱配方" };
    if (growChanged) {
      return { label: "调整培养位分配", mergeKey: "dijiang:grow" };
    }
    if (priorityChanged) return { label: "调整排班优先级" };
    if (objectiveChanged) return { label: "切换优化目标" };
    if (weightsChanged) {
      const diffCats = (["clue", "op_exp", "wp_exp", "grow"] as const).filter(
        (k) => before.weights[k] !== after.weights[k],
      );
      if (diffCats.length === 1) {
        const cat = diffCats[0]!;
        return {
          label: `调整${formatDijiangCategory(cat)}权重`,
          mergeKey: `dijiang:weight:${cat}`,
        };
      }
      return { label: "调整目标权重", mergeKey: "dijiang:weights" };
    }
    if (assistChanged) {
      return { label: after.assist ? "开启好友助力" : "关闭好友助力" };
    }
    if (cluePolicyChanged) {
      const snipeChanged =
        !jsonValuesEqual(
          before.cluePolicy.snipe_clues,
          after.cluePolicy.snipe_clues,
        ) || before.cluePolicy.snipe_mode !== after.cluePolicy.snipe_mode;
      const nonSnipeChanged =
        before.cluePolicy.mode !== after.cluePolicy.mode ||
        !jsonValuesEqual(before.cluePolicy.weights, after.cluePolicy.weights) ||
        before.cluePolicy.speed_tolerance !== after.cluePolicy.speed_tolerance;
      if (snipeChanged && !nonSnipeChanged) {
        if (
          after.cluePolicy.snipe_clues.length === 0 &&
          before.cluePolicy.snipe_clues.length > 0
        ) {
          return { label: "恢复日常线索排班" };
        }
        return { label: "调整临时捞线索", mergeKey: "dijiang:clueSnipe" };
      }
      if (!jsonValuesEqual(before.cluePolicy.weights, after.cluePolicy.weights)) {
        return { label: "调整线索权重", mergeKey: "dijiang:clueWeights" };
      }
      return { label: "调整线索策略" };
    }
    if (locksChanged) {
      return {
        label: after.locks.length === 0 ? "清空排班锁定" : "调整排班锁定",
      };
    }
  }

  if (changedCount === 2 && levelsChanged && growChanged) {
    return { label: "调整舱室等级" };
  }

  return { label: "更新帝江号配置" };
}

function resolveConfigTransactionMeta(
  before: DijiangConfig,
  after: DijiangConfig,
  override?: Partial<TransactionMeta>,
): TransactionMeta {
  const inferred = inferConfigTransactionMeta(before, after);
  if (!override) return inferred;
  return {
    ...inferred,
    ...override,
    label: override.label ?? inferred.label,
  };
}

function inferQuickSnipeMeta(
  prevCfg: DijiangConfig,
  nextCfg: DijiangConfig,
  prevKeep: boolean,
  nextKeep: boolean,
): TransactionMeta {
  const cfgChanged = !jsonValuesEqual(prevCfg, nextCfg);
  if (!cfgChanged && prevKeep !== nextKeep) {
    return { label: nextKeep ? "开启只动会客室" : "关闭只动会客室" };
  }
  const prevSnipe = prevCfg.cluePolicy.snipe_clues;
  const nextSnipe = nextCfg.cluePolicy.snipe_clues;
  if (nextSnipe.length === 0 && prevSnipe.length > 0) {
    return { label: "恢复日常线索排班" };
  }
  if (
    jsonValuesEqual(prevSnipe, nextSnipe) &&
    prevCfg.cluePolicy.snipe_mode !== nextCfg.cluePolicy.snipe_mode
  ) {
    return { label: "调整捞线索力度", mergeKey: "dijiang:clueSnipeMode" };
  }
  return {
    label:
      nextSnipe.length > 0
        ? `临时捞线索 ${nextSnipe.join(" / ")}`
        : "调整临时捞线索",
    mergeKey: "dijiang:clueSnipe",
  };
}

class DijiangStore {
  private readonly configSlice = createReversibleSlice<DijiangConfig>(appHistory, {
    key: "efkit:dijiang",
    label: "帝江号排班配置",
    defaultLabel: "更新帝江号配置",
    fallback: defaultDijiangConfig,
    sanitize: sanitizeDijiangConfig,
    onAfterWrite: (_next, _prev, reason) => {
      if (reason === "external" && this.manualAssignmentsAtom.current !== null) {
        this.manualAssignmentsAtom.setSilent(null);
      }
      this.handleStateAfterWrite(reason);
    },
  });

  private readonly shiftStartSlice = createReversibleSlice<number>(appHistory, {
    key: "efkit:dijiang_start_hour",
    label: "帝江号排班起始时刻",
    defaultLabel: "调整排班起始时刻",
    fallback: () => 0,
    sanitize: normalizeShiftStartHour,
    warnOnUnavailable: false,
  });

  private readonly manualAssignmentsAtom = createReversibleAtom<
    ManualRoomAssignment[] | null
  >(appHistory, null, {
    sanitize: sanitizeManualAssignments,
    defaultLabel: "调整手动排班",
    onAfterWrite: (_next, _prev, reason) => {
      this.handleStateAfterWrite(reason);
    },
  });

  private readonly keepOtherRoomsAtom = createReversibleAtom<boolean>(
    appHistory,
    false,
    {
      sanitize: Boolean,
      defaultLabel: "切换只动会客室",
      onAfterWrite: (_next, _prev, reason) => {
        this.handleStateAfterWrite(reason);
      },
    },
  );

  result = $state<DijiangSolveOutput | null>(null);
  solvedResult = $state<DijiangSolveOutput | null>(null);
  baseline = $state<DijiangSolveOutput | null>(null);
  solving = $state(false);
  evaluating = $state(false);
  lastError = $state<string | null>(null);

  private resultFingerprint = $state<string | null>(null);
  private solvedResultFingerprint = $state<string | null>(null);
  private baselineFingerprint = $state<string | null>(null);
  private scheduledFingerprint = $state<string | null>(null);
  private failedFingerprint = $state<string | null>(null);

  private reqSeq = 0;
  private inFlightFingerprint: string | null = null;
  private pendingTimer: ReturnType<typeof setTimeout> | null = null;
  private recomputeQueued = false;
  private recomputeToken = 0;
  private pendingRecomputeKind: "state" | "roster" | null = null;
  private activeWorkPromise: Promise<void> | null = null;
  private unsubscribeRoster: (() => void) | null = null;

  constructor() {
    setDijiangWorkerErrorHandler((msg) => {
      this.reqSeq += 1;
      this.solving = false;
      this.evaluating = false;
      this.inFlightFingerprint = null;
      this.lastError = msg;
      toast.error(msg);
    });

    this.unsubscribeRoster = onRosterAfterWrite((reason) => {
      if (reason === "silent") return;
      this.queueRecompute("roster");
    });
  }

  get busy(): boolean {
    return this.solving || this.evaluating;
  }

  get pendingAutoSolve(): boolean {
    return this.scheduledFingerprint !== null;
  }

  get isMemoryFallback(): boolean {
    return this.configSlice.isMemoryFallback;
  }

  get lastPersistError(): unknown {
    return this.configSlice.lastPersistError;
  }

  clearLastPersistError(): void {
    this.configSlice.clearLastPersistError();
    this.shiftStartSlice.clearLastPersistError();
  }

  get config(): DijiangConfig {
    return this.configSlice.current;
  }

  get shiftStartHour(): number {
    return this.shiftStartSlice.current;
  }

  get keepOtherRooms(): boolean {
    return this.keepOtherRoomsAtom.current;
  }

  get manualAssignments(): readonly ManualRoomAssignment[] | null {
    return this.manualAssignmentsAtom.current;
  }

  get hasManualEdits(): boolean {
    return this.manualAssignmentsAtom.current !== null;
  }

  readonly currentFingerprint = $derived(
    computeEffectiveFingerprint(
      this.configSlice.current,
      rosterStore.roster,
      this.manualAssignmentsAtom.current,
      this.keepOtherRoomsAtom.current,
    ),
  );

  /** True when user edited Dijiang config, manual schedule, or Roster after the latest schedule solve */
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
      growLevel: this.configSlice.current.levels.grow,
      growDailyEqHoursByKind,
      growDailyEqHoursTotal:
        growDailyEqHoursByKind.crystal +
        growDailyEqHoursByKind.fungus +
        growDailyEqHoursByKind.mineral,
      production: res.production,
    };
  });

  waitForIdle(): Promise<void> {
    return this.activeWorkPromise ?? Promise.resolve();
  }

  setShiftStartHour(hour: number): TxId | null {
    return this.shiftStartSlice.update(hour, {
      label: "调整排班起始时刻",
      mergeKey: "dijiang:shiftStartHour",
    });
  }

  setKeepOtherRooms(keep: boolean): TxId | null {
    const next = Boolean(keep);
    if (this.keepOtherRoomsAtom.current === next) return null;
    const label = next ? "开启只动会客室" : "关闭只动会客室";
    return this.keepOtherRoomsAtom.update(next, { label });
  }

  /**
   * Silently removes stale locks referencing unowned operators without creating
   * an undo history entry or clearing the redo stack.
   */
  pruneLocksForOwnedOperators(ownedIds: ReadonlySet<OperatorId>): boolean {
    const pruned = filterLocksByOwnedOperators(
      this.configSlice.current.locks,
      ownedIds,
    );
    if (areRoomLocksEqual(this.configSlice.current.locks, pruned)) {
      return false;
    }
    return this.configSlice.setSilent((prev) => ({
      ...prev,
      locks: filterLocksByOwnedOperators(prev.locks, ownedIds),
    }));
  }

  updateConfig(
    nextOrUpdater: DijiangConfig | ((prev: DijiangConfig) => DijiangConfig),
    meta?: Partial<TransactionMeta>,
  ): TxId | null {
    const before = snapshotClone(this.configSlice.current);
    const isReplace = typeof nextOrUpdater !== "function";
    const raw = isReplace
      ? nextOrUpdater
      : nextOrUpdater(snapshotClone(before));
    const after = sanitizeDijiangConfig(raw);
    const configChanged = !jsonValuesEqual(before, after);
    const hadManual = this.manualAssignmentsAtom.current !== null;

    if (!configChanged) {
      if (isReplace && hadManual) {
        const clearMeta: TransactionMeta = {
          label: meta?.label ?? "更新帝江号配置",
          ...(meta?.route !== undefined ? { route: meta.route } : {}),
        };
        return appHistory.transaction(clearMeta, () => {
          this.manualAssignmentsAtom.update(null, clearMeta);
        });
      }
      return null;
    }

    const resolvedMeta = resolveConfigTransactionMeta(before, after, meta);
    return appHistory.transaction(resolvedMeta, () => {
      this.configSlice.update(after, resolvedMeta);
      if (hadManual) {
        this.manualAssignmentsAtom.update(null, resolvedMeta);
      }
    });
  }

  toggleOperatorLock(
    roomKey: RoomKey,
    shift: "A" | "B",
    operatorId: OperatorId,
  ): TxId | null {
    const currentAssignments =
      this.manualAssignmentsAtom.current !== null
        ? snapshotClone(this.manualAssignmentsAtom.current)
        : buildManualAssignmentsFromResult(this.result);
    const baseLocks =
      currentAssignments.length > 0
        ? pruneLocksForManualAssignments(
            this.configSlice.current.locks,
            currentAssignments,
          )
        : this.configSlice.current.locks;
    const wasLocked = baseLocks.some(
      (l) =>
        l.room_key === roomKey &&
        (shift === "A"
          ? l.locked_a.includes(operatorId)
          : l.locked_b.includes(operatorId)),
    );
    const opName = OPERATOR_META[operatorId]?.name ?? operatorId;
    const roomLabel = formatDijiangRoom(roomKey);
    const label = wasLocked
      ? `取消锁定${opName}`
      : `锁定${roomLabel}${shift}班${opName}`;

    return this.updateConfig(
      (prev) => ({
        ...prev,
        locks: toggleOperatorLockInLocks(
          prev.locks,
          roomKey,
          shift,
          operatorId,
          currentAssignments,
        ),
      }),
      { label },
    );
  }

  toggleHourLock(roomKey: RoomKey, hour: number): TxId | null {
    const clampedHour = clampInt(hour, 1, 23, 12);
    const existing = this.configSlice.current.locks.find(
      (l) => l.room_key === roomKey,
    );
    const wasLocked = existing?.hour != null;
    const roomLabel = formatDijiangRoom(roomKey);
    const label = wasLocked
      ? `取消锁定${roomLabel}换班时长`
      : `锁定${roomLabel}换班时长`;

    return this.updateConfig(
      (prev) => ({
        ...prev,
        locks: toggleHourLockInLocks(prev.locks, roomKey, clampedHour),
      }),
      { label },
    );
  }

  private matchesCurrentSolvedResult(
    assignments: readonly ManualRoomAssignment[],
  ): boolean {
    if (!this.solvedResult?.ok) return false;
    const autoFp = computeEffectiveFingerprint(
      this.configSlice.current,
      rosterStore.roster,
      null,
      this.keepOtherRoomsAtom.current,
    );
    if (this.solvedResultFingerprint !== autoFp) return false;
    const solvedAsgn = buildManualAssignmentsFromResult(this.solvedResult);
    return (
      solvedAsgn.length > 0 && jsonValuesEqual(assignments, solvedAsgn)
    );
  }

  swapManualOperator(
    roomKey: RoomKey,
    shift: "A" | "B",
    oldOperatorId: OperatorId,
    newOperatorId: OperatorId,
  ): TxId | null {
    if (oldOperatorId === newOperatorId) return null;
    const base =
      this.manualAssignmentsAtom.current !== null
        ? snapshotClone(this.manualAssignmentsAtom.current)
        : buildManualAssignmentsFromResult(this.result);
    if (base.length === 0) return null;

    const swapped = swapOperatorInManualAssignments(
      base,
      roomKey,
      shift,
      oldOperatorId,
      newOperatorId,
    );
    if (!swapped) return null;

    const prunedLocks = pruneLocksForManualAssignments(
      this.configSlice.current.locks,
      swapped,
    );
    const locksChanged = !areRoomLocksEqual(
      this.configSlice.current.locks,
      prunedLocks,
    );
    const backToSolved =
      !locksChanged && this.matchesCurrentSolvedResult(swapped);
    const nextManual = backToSolved ? null : swapped;

    const roomLabel = formatDijiangRoom(roomKey);
    const newName = OPERATOR_META[newOperatorId]?.name ?? newOperatorId;
    const meta: TransactionMeta = {
      label: `调整${roomLabel}${shift}班干员为${newName}`,
    };

    const txId = appHistory.transaction(meta, () => {
      if (locksChanged) {
        this.configSlice.update(
          (prev) => ({
            ...prev,
            locks: pruneLocksForManualAssignments(prev.locks, swapped),
          }),
          meta,
        );
      }
      this.manualAssignmentsAtom.update(nextManual, meta);
    });

    if (txId !== null) {
      this.cancelQueuedRecompute();
      if (nextManual !== null) {
        this.trackWork(this.runManualEvaluate(nextManual));
      } else {
        this.recomputeAfterManualCleared();
      }
    }
    return txId;
  }

  setManualRoomHour(roomKey: RoomKey, nextHour: number): TxId | null {
    const clampedHour = clampInt(nextHour, 1, 23, 12);
    const base =
      this.manualAssignmentsAtom.current !== null
        ? snapshotClone(this.manualAssignmentsAtom.current)
        : buildManualAssignmentsFromResult(this.result);
    if (base.length === 0) return null;

    const targetRoom = base.find((a) => a.room_key === roomKey);
    if (!targetRoom) return null;

    const existingLock = this.configSlice.current.locks.find(
      (l) => l.room_key === roomKey,
    );
    const lockHourChanged =
      existingLock?.hour != null && existingLock.hour !== clampedHour;
    const roomHourChanged = targetRoom.hour !== clampedHour;
    if (!roomHourChanged && !lockHourChanged) return null;

    const nextAssignments = base.map((a) =>
      a.room_key === roomKey ? { ...a, hour: clampedHour } : a,
    );
    const backToSolved =
      !lockHourChanged && this.matchesCurrentSolvedResult(nextAssignments);
    const nextManual = backToSolved ? null : nextAssignments;
    const roomLabel = formatDijiangRoom(roomKey);
    const meta: TransactionMeta = backToSolved
      ? { label: `恢复${roomLabel}最优换班时长` }
      : {
          label: `调整${roomLabel}换班时长`,
          mergeKey: `dijiang:manualHour:${roomKey}`,
        };

    const txId = appHistory.transaction(meta, () => {
      if (lockHourChanged) {
        this.configSlice.update(
          (prev) => ({
            ...prev,
            locks: prev.locks.map((l) =>
              l.room_key === roomKey ? { ...l, hour: clampedHour } : l,
            ),
          }),
          meta,
        );
      }
      this.manualAssignmentsAtom.update(nextManual, meta);
    });

    if (txId !== null) {
      this.cancelQueuedRecompute();
      if (nextManual !== null) {
        this.trackWork(this.runManualEvaluate(nextManual));
      } else {
        this.recomputeAfterManualCleared();
      }
    }
    return txId;
  }

  clearManualAssignments(): TxId | null {
    if (this.manualAssignmentsAtom.current === null) {
      return null;
    }
    const meta: TransactionMeta = { label: "恢复自动排班" };
    const txId = appHistory.transaction(meta, () => {
      this.manualAssignmentsAtom.update(null, meta);
    });
    if (txId !== null) {
      this.cancelQueuedRecompute();
      this.recomputeAfterManualCleared();
    }
    return txId;
  }

  private trackWork(promise: Promise<void>): Promise<void> {
    const tracked = promise.finally(() => {
      if (this.activeWorkPromise === tracked) {
        this.activeWorkPromise = null;
      }
    });
    this.activeWorkPromise = tracked;
    return tracked;
  }

  private handleStateAfterWrite(reason: WriteReason): void {
    if (reason === "silent") return;
    this.queueRecompute("state");
  }

  private queueRecompute(kind: "state" | "roster"): void {
    if (!browser || typeof Worker === "undefined") return;
    if (this.pendingRecomputeKind !== "state") {
      this.pendingRecomputeKind = kind;
    }
    if (this.recomputeQueued) return;
    this.recomputeQueued = true;
    const token = ++this.recomputeToken;
    queueMicrotask(() => {
      if (token !== this.recomputeToken || !this.recomputeQueued) return;
      const activeKind = this.pendingRecomputeKind;
      this.recomputeQueued = false;
      this.pendingRecomputeKind = null;
      this.flushQueuedRecompute(activeKind ?? "state");
    });
  }

  private cancelQueuedRecompute(): void {
    this.recomputeQueued = false;
    this.pendingRecomputeKind = null;
    this.recomputeToken += 1;
  }

  private tryRestoreCachedResult(fp: string): boolean {
    if (
      this.solvedResult &&
      this.solvedResult.ok &&
      this.solvedResultFingerprint === fp
    ) {
      this.cancelPendingSolves();
      this.result = this.solvedResult;
      this.resultFingerprint = fp;
      this.lastError = null;
      this.failedFingerprint = null;
      return true;
    }
    if (
      this.configSlice.current.cluePolicy.snipe_clues.length === 0 &&
      this.baseline &&
      this.baseline.ok &&
      this.baseline.verified &&
      this.baselineFingerprint === fp
    ) {
      this.cancelPendingSolves();
      this.result = this.baseline;
      this.solvedResult = this.baseline;
      this.solvedResultFingerprint = fp;
      this.resultFingerprint = fp;
      this.lastError = null;
      this.failedFingerprint = null;
      return true;
    }
    return false;
  }

  private recomputeAfterManualCleared(): void {
    if (!browser || typeof Worker === "undefined") return;
    const fp = this.currentFingerprint;
    if (this.inFlightFingerprint !== null && this.inFlightFingerprint !== fp) {
      this.reqSeq += 1;
      this.terminateWorker("排班配置已变更，已取消过期计算");
    }
    if (this.tryRestoreCachedResult(fp)) {
      return;
    }
    this.trackWork(this.runSolve());
  }

  private flushQueuedRecompute(kind: "state" | "roster"): void {
    if (!browser || typeof Worker === "undefined") return;
    const fp = this.currentFingerprint;
    if (this.inFlightFingerprint === fp || this.scheduledFingerprint === fp) {
      return;
    }

    if (kind === "roster") {
      if (this.result === null || !this.isResultStale) return;
      void this.refreshIfStale();
      return;
    }

    const manual = this.manualAssignmentsAtom.current;
    const hasActiveOrPriorSchedule =
      this.result !== null ||
      this.solvedResult !== null ||
      this.baseline !== null ||
      this.busy ||
      this.pendingAutoSolve ||
      this.failedFingerprint !== null ||
      manual !== null;

    if (!hasActiveOrPriorSchedule) {
      return;
    }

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

    if (manual !== null) {
      this.trackWork(this.runManualEvaluateOrFallback());
      return;
    }

    if (this.tryRestoreCachedResult(fp)) {
      return;
    }

    if (this.failedFingerprint === fp) {
      return;
    }

    this.scheduleSolveAfter(AUTO_SOLVE_DEBOUNCE_MS, fp, () => this.runSolve());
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
      this.trackWork(task());
    }, delayMs);
  }

  /**
   * Schedules a debounced automatic re-solve (or manual re-evaluate) when config,
   * manual schedule, or roster changes on the Dijiang page. Immediately cancels
   * obsolete in-flight workers when the user edits away or reverts back to the
   * already-solved fingerprint, and safely deduplicates against in-flight runs.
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

    const manual = this.manualAssignmentsAtom.current;
    if (manual !== null) {
      this.scheduleSolveAfter(AUTO_SOLVE_DEBOUNCE_MS, fp, () =>
        this.runManualEvaluateOrFallback(),
      );
      return;
    }

    if (this.tryRestoreCachedResult(fp)) {
      return;
    }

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
    if (this.busy && this.inFlightFingerprint === this.currentFingerprint) return;
    if (this.manualAssignmentsAtom.current !== null) {
      await this.runManualEvaluateOrFallback();
      return;
    }
    await this.runSolve();
  }

  async refreshIfStale(): Promise<void> {
    if (!browser || typeof Worker === "undefined") return;
    if (this.result === null || !this.isResultStale) return;
    if (this.busy && this.inFlightFingerprint === this.currentFingerprint) return;
    if (this.manualAssignmentsAtom.current !== null) {
      await this.runManualEvaluateOrFallback();
      return;
    }
    await this.runSolve();
  }

  private async runManualEvaluateOrFallback(): Promise<void> {
    const seq = this.reqSeq;
    const shipCatalog = await ensureShipCatalog();
    if (seq !== this.reqSeq || this.manualAssignmentsAtom.current === null) return;
    const currentManual = snapshotClone(this.manualAssignmentsAtom.current);
    const solverEntries = profileRosterToSolverEntries(
      snapshotClone(rosterStore.roster),
      shipCatalog,
    );
    const ownedSet = new Set(solverEntries.map((entry) => entry.id));
    const stillValid = currentManual.every(
      (room) =>
        room.a.every((id) => ownedSet.has(id)) &&
        room.b.every((id) => ownedSet.has(id)),
    );
    if (!stillValid) {
      this.manualAssignmentsAtom.setSilent(null);
      await this.runSolve();
      return;
    }
    await this.runManualEvaluate(currentManual);
  }

  async runSolve(
    explicitCfg?: DijiangConfig,
    overrideLocks?: RoomLock[],
  ): Promise<void> {
    this.cancelQueuedRecompute();
    this.cancelPendingSolves();
    if (!explicitCfg && this.manualAssignmentsAtom.current !== null) {
      this.manualAssignmentsAtom.update(null, { label: "恢复自动排班" });
      this.cancelQueuedRecompute();
    }

    const seq = ++this.reqSeq;
    const cfg = explicitCfg
      ? snapshotClone(explicitCfg)
      : snapshotClone(this.configSlice.current);
    const keepOther = this.keepOtherRoomsAtom.current;
    const roster = snapshotClone(rosterStore.roster);
    const initialFp = computeEffectiveFingerprint(cfg, roster, null, keepOther);
    this.inFlightFingerprint = initialFp;
    this.failedFingerprint = null;

    const shipCatalog = await ensureShipCatalog();
    if (seq !== this.reqSeq) return;
    const solverEntries = profileRosterToSolverEntries(roster, shipCatalog);
    const ownedSet = new Set(solverEntries.map((entry) => entry.id));
    cfg.locks = filterLocksByOwnedOperators(cfg.locks, ownedSet);
    if (!explicitCfg) {
      this.pruneLocksForOwnedOperators(ownedSet);
    }
    const fp = computeEffectiveFingerprint(cfg, roster, null, keepOther);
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
      this.solvedResultFingerprint = null;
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
    const dailyFp = computeConfigRosterFingerprint(dailyCfg, roster);
    this.solving = true;
    this.evaluating = false;
    this.inFlightFingerprint = fp;
    this.lastError = null;

    const isDailyBaseline =
      cfg.cluePolicy.snipe_clues.length === 0 && !overrideLocks;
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
        (cfg.cluePolicy.snipe_clues.length > 0 && keepOther && this.baseline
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
      this.solvedResultFingerprint = fp;
      this.resultFingerprint = fp;
      this.failedFingerprint = null;
      if (isDailyBaseline && output.verified) {
        this.baseline = output;
        this.baselineFingerprint = dailyFp;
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
    this.cancelQueuedRecompute();
    this.cancelPendingSolves();
    const seq = ++this.reqSeq;
    const plainAssignments = snapshotClone(assignments);
    const cfg = snapshotClone(this.configSlice.current);
    const manualSnapshot = this.manualAssignmentsAtom.current
      ? snapshotClone(this.manualAssignmentsAtom.current)
      : null;
    const keepOther = this.keepOtherRoomsAtom.current;
    const roster = snapshotClone(rosterStore.roster);
    this.inFlightFingerprint = computeEffectiveFingerprint(
      cfg,
      roster,
      manualSnapshot,
      keepOther,
    );
    this.failedFingerprint = null;

    const shipCatalog = await ensureShipCatalog();
    if (seq !== this.reqSeq) return;
    const solverEntries = profileRosterToSolverEntries(roster, shipCatalog);
    const ownedSet = new Set(solverEntries.map((entry) => entry.id));
    cfg.locks = filterLocksByOwnedOperators(cfg.locks, ownedSet);
    this.pruneLocksForOwnedOperators(ownedSet);

    const fp = computeEffectiveFingerprint(
      cfg,
      roster,
      manualSnapshot,
      keepOther,
    );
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

  runQuickSnipe(nextCfg: DijiangConfig, nextKeep: boolean): TxId | null {
    const prevCfg = snapshotClone(this.configSlice.current);
    const prevKeep = this.keepOtherRoomsAtom.current;
    const sanitizedNext = sanitizeDijiangConfig(nextCfg);
    const prevWasDaily = prevCfg.cluePolicy.snipe_clues.length === 0;
    const prevFingerprint = this.currentFingerprint;
    if (
      prevWasDaily &&
      this.manualAssignmentsAtom.current === null &&
      this.result &&
      this.result.ok &&
      this.result.verified &&
      this.resultFingerprint === prevFingerprint
    ) {
      this.baseline = this.result;
      this.baselineFingerprint = prevFingerprint;
    }

    const cfgChanged = !jsonValuesEqual(prevCfg, sanitizedNext);
    const keepChanged = prevKeep !== nextKeep;
    const hadManual = this.manualAssignmentsAtom.current !== null;
    if (!cfgChanged && !keepChanged && !hadManual) {
      return null;
    }

    const meta = inferQuickSnipeMeta(prevCfg, sanitizedNext, prevKeep, nextKeep);
    const txId = appHistory.transaction(meta, () => {
      if (cfgChanged) {
        this.configSlice.update(sanitizedNext, meta);
      }
      if (keepChanged) {
        this.keepOtherRoomsAtom.update(nextKeep, meta);
      }
      if (hadManual) {
        this.manualAssignmentsAtom.update(null, meta);
      }
    });

    this.cancelQueuedRecompute();
    this.cancelPendingSolves();
    this.failedFingerprint = null;

    const snapshotCfg = snapshotClone(this.configSlice.current);
    const targetFp = computeEffectiveFingerprint(
      snapshotCfg,
      rosterStore.roster,
      null,
      this.keepOtherRoomsAtom.current,
    );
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
        this.solvedResultFingerprint = targetFp;
        this.resultFingerprint = targetFp;
        this.lastError = null;
      } else {
        this.trackWork(this.runSolve(snapshotCfg));
      }
      return txId;
    }

    const dailyCfg: DijiangConfig = {
      ...snapshotCfg,
      cluePolicy: { ...snapshotCfg.cluePolicy, snipe_clues: [] },
    };
    const dailyFp = computeConfigRosterFingerprint(dailyCfg, rosterStore.roster);
    const hasValidDailyBaseline = Boolean(
      this.baseline &&
        this.baseline.ok &&
        this.baseline.verified &&
        this.baselineFingerprint === dailyFp,
    );
    const locksToUse =
      nextKeep && hasValidDailyBaseline
        ? buildKeepOtherLocks(this.baseline)
        : undefined;
    this.scheduleSolveAfter(SNIPE_DEBOUNCE_MS, targetFp, () =>
      this.runSolve(snapshotCfg, locksToUse),
    );
    return txId;
  }

  applyRecommendedMfg(nextMfg: [MfgKind, MfgKind]): TxId | null {
    const label = `按缺口调整制造舱为${formatMfgPairSummary(nextMfg)}`;
    const txId = this.updateConfig(
      (cur) => ({
        ...cur,
        mfg: [...nextMfg] as [MfgKind, MfgKind],
      }),
      { label },
    );
    if (txId === null) return null;
    this.cancelQueuedRecompute();
    toastWithUndo(
      `已将制造舱切换为「${formatMfgPairSummary(nextMfg)}」并重算排班`,
      txId,
      "success",
    );
    this.trackWork(this.runSolve(snapshotClone(this.configSlice.current)));
    return txId;
  }

  applyRecommendedGrow(nextGrow: GrowAllocation): TxId | null {
    const label = "按缺口调整培养舱分配";
    const txId = this.updateConfig(
      (cur) => {
        const neededPlots =
          nextGrow.crystal + nextGrow.fungus + nextGrow.mineral;
        const minLevel = clamp(Math.ceil(neededPlots / 3), cur.levels.grow, 3);
        const nextLevels =
          minLevel !== cur.levels.grow
            ? {
                ...cur.levels,
                grow: minLevel,
                center: Math.max(cur.levels.center, 5),
              }
            : cur.levels;
        return { ...cur, levels: nextLevels, grow: { ...nextGrow } };
      },
      { label },
    );
    if (txId === null) return null;
    this.cancelQueuedRecompute();
    toastWithUndo(
      `已按缺口调整培养舱为「${formatDijiangGoal("crystal")} ${nextGrow.crystal} / ${formatDijiangGoal("fungus")} ${nextGrow.fungus} / ${formatDijiangGoal("mineral")} ${nextGrow.mineral}」`,
      txId,
      "success",
    );
    this.trackWork(this.runSolve(snapshotClone(this.configSlice.current)));
    return txId;
  }

  handleWasmHotReload(): void {
    if (!browser) return;
    const shouldRecompute = this.result !== null || this.busy;
    this.cancelQueuedRecompute();
    this.cancelPendingSolves();
    this.reqSeq += 1;
    this.terminateWorker("WASM 模块已热更新");
    this.solvedResult = null;
    this.solvedResultFingerprint = null;
    this.baseline = null;
    this.baselineFingerprint = null;
    this.resultFingerprint = null;
    this.failedFingerprint = null;

    if (!shouldRecompute) return;
    toast.info("WASM 已热更新，正在重算", { id: "wasm-hmr", duration: 1800 });
    if (this.manualAssignmentsAtom.current !== null) {
      this.trackWork(this.runManualEvaluateOrFallback());
    } else {
      this.trackWork(this.runSolve());
    }
  }

  dispose(): void {
    this.cancelQueuedRecompute();
    this.cancelPendingSolves();
    this.reqSeq += 1;
    this.terminateWorker();
  }

  unsubscribeExternalListeners(): void {
    this.unsubscribeRoster?.();
    this.unsubscribeRoster = null;
  }
}

export const dijiangStore = new DijiangStore();

if (import.meta.hot) {
  import.meta.hot.dispose(() => {
    dijiangStore.dispose();
    dijiangStore.unsubscribeExternalListeners();
  });
  registerWasmHotReload(import.meta.hot, () => {
    dijiangStore.handleWasmHotReload();
  });
}
