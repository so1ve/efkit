import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  BarChart3,
  ChevronDown,
  ListOrdered,
  Loader2,
  RefreshCw,
  Sliders,
  Sparkles,
  Table2,
  Zap,
} from "lucide-react";
import {
  analyzeSquadSynergy,
  auditRotation,
  COMBAT_CATALOG,
  COMBAT_SQUAD_PRESETS,
  computeRotationErgonomics,
  computeTolerantChargeThreshold,
  createOperatorLoadout,
  evaluateCombatSquad,
  isFixedUtilityOperator,
  MICRO_TECH_ITEMS,
  normalizeCustomTimelineMeta,
  optimizeSquadLoadoutsDirect,
  pickEquipSetForSuit,
  prepareWorkingSquadForTier,
  recommendGearForRole,
  recommendRoleForOperator,
  resolveMainControlOp,
  resolvePrimaryCarryLoadout,
  resolveTolerantRotation,
  TOLERANCE_PRESET_OPTIONS,
  weaponRefineFromRanks,
  type CombatPlannerState,
  type CombatRole,
  type FullCombatEvaluation,
  type OperatorCombatLoadout,
  type RotationAuditReport,
  type RotationStepSpec,
  type SingleModeSimulationResult,
  type StartMode,
  type SynergySimulationSnapshot,
  type TimelineActionKind,
  type TolerantRotationResolution,
} from "../lib/combat";
import type { MutationMeta } from "../lib/history";
import type { OperatorProfileEntry } from "../lib/profile";
import type {
  CombatEquipPieceDragPayload,
  CombatStepDragPayload,
  CombatSuitDragPayload,
  CombatWeaponDragPayload,
} from "../lib/dnd";
import { useCombatWorker } from "../lib/use-combat-worker";
import { CombatAnalyticsPanel } from "./CombatAnalyticsPanel";
import {
  CombatHorizontalTrack,
  type AxisFilter,
  type InsertionCursor,
  type TrackDropTarget,
} from "./CombatHorizontalTrack";
import {
  CombatImportModal,
  CombatRotationAuditPanel,
} from "./CombatRotationAuditPanel";
import { CombatFineTuneDrawer, CombatSquadCard } from "./CombatSquadCard";
import { CombatTheorycraftPanel } from "./CombatTheorycraftPanel";
import { CombatTimelinePanel } from "./CombatTimelinePanel";
import { resolveEnemyAvatar } from "./EnemyAvatar";
import { OperatorAvatar } from "./OperatorAvatar";
import {
  formatWan,
  SegmentedControl,
  SelectMenu,
  SlashDivider,
  SwitchToggle,
  usePopoverDismiss,
} from "./OperatorControls";

type ReferenceTab = "theorycraft" | "analytics" | "steps";

const START_MODE_OPTIONS: readonly { value: StartMode; label: string }[] = [
  { value: "cold", label: "冷启动" },
  { value: "hot", label: "热启动" },
];

const CHARGE_ROUNDS_OPTIONS: readonly {
  value: 0 | 1 | 2 | 3;
  label: string;
}[] = [
  { value: 0, label: "自动轮数" },
  { value: 1, label: "1轮" },
  { value: 2, label: "2轮" },
  { value: 3, label: "3轮" },
];

const HORIZON_OPTIONS: readonly { value: number; label: string }[] = [
  { value: 0, label: "单轮完整轴" },
  { value: 24, label: "24s" },
  { value: 45, label: "45s" },
];

function renumberChargeRounds(steps: RotationStepSpec[]): RotationStepSpec[] {
  const seenChargeKeys: string[] = [];
  for (const st of steps) {
    if (st.roundKey && st.roundKey.startsWith("charge-")) {
      if (!seenChargeKeys.includes(st.roundKey)) {
        seenChargeKeys.push(st.roundKey);
      }
    }
  }
  const remap = new Map<string, { key: string; label: string }>();
  seenChargeKeys.forEach((oldKey, i) => {
    remap.set(oldKey, {
      key: `charge-${i + 1}`,
      label: `充能第 ${i + 1} 轮`,
    });
  });

  return steps.map((st) => {
    if (st.roundKey && remap.has(st.roundKey)) {
      const m = remap.get(st.roundKey)!;
      return {
        ...st,
        roundKey: m.key,
        roundLabel: m.label,
        phase: st.phase === "ready" ? "ready" : "charge",
      };
    }
    return st;
  });
}

export function CombatPlannerPage({
  state,
  roster,
  onChangeState,
}: {
  state: CombatPlannerState;
  roster: Record<string, OperatorProfileEntry>;
  onChangeState: (
    updater: (prev: CombatPlannerState) => CombatPlannerState,
    meta?: MutationMeta
  ) => void;
}) {
  const [axisFilter, setAxisFilter] = useState<AxisFilter>("all");
  const [selectedStepIndex, setSelectedStepIndex] = useState<number | null>(
    null
  );
  const [insertCursor, setInsertCursor] = useState<InsertionCursor | null>(
    null
  );
  const [showMicroPopover, setShowMicroPopover] = useState(false);
  const [showImportModal, setShowImportModal] = useState(false);
  const [referenceTab, setReferenceTab] = useState<ReferenceTab>("theorycraft");
  const [theorycraftSlot, setTheorycraftSlot] = useState<number>(() => {
    const carry = resolvePrimaryCarryLoadout(state.squad).operatorName;
    const idx = state.squad.findIndex((s) => s.operatorName === carry);
    return idx >= 0 ? idx : 0;
  });
  const [fineTuneSlot, setFineTuneSlot] = useState<number | null>(null);
  const [pendingPresetId, setPendingPresetId] = useState<string | null>(null);
  const [pendingTier, setPendingTier] = useState<"0+1" | "5+6" | null>(null);
  const microWrapRef = useRef<HTMLDivElement>(null);
  const referenceSectionRef = useRef<HTMLDivElement>(null);

  usePopoverDismiss(showMicroPopover, () => setShowMicroPopover(false), [
    microWrapRef,
  ]);

  const { solvingMode, workerError, dispatchCombatSolve } = useCombatWorker();
  const benchmarkWorker = useCombatWorker();

  const baseEvaluation = useMemo(() => evaluateCombatSquad(state), [state]);

  const activeMainControlOp = useMemo(
    () => resolveMainControlOp(state.squad, state.mainControlOp),
    [state.squad, state.mainControlOp]
  );

  // Background solver runs Beam Search automatically and merges with Standard Planner into ONE single Recommended Axis
  const benchmarkSignature = useMemo(
    () =>
      JSON.stringify({
        squad: state.squad,
        startMode: state.startMode,
        chargeRounds: state.chargeRounds,
        horizonSeconds: state.horizonSeconds,
        mainControlOp: activeMainControlOp,
        target: state.target,
        microTechs: state.microTechs,
      }),
    [
      state.squad,
      state.startMode,
      state.chargeRounds,
      state.horizonSeconds,
      activeMainControlOp,
      state.target,
      state.microTechs,
    ]
  );

  const [beamCache, setBeamCache] = useState<{
    sig: string;
    timeline: RotationStepSpec[];
  } | null>(null);

  const runBackgroundBeamSolve = useCallback(() => {
    const cleanState: CombatPlannerState = {
      ...state,
      customTimeline: null,
    };
    benchmarkWorker.dispatchCombatSolve(
      cleanState,
      { mode: "beam_search_rotation", beamWidth: 64 },
      ({ timeline }) => {
        if (timeline && timeline.length > 0) {
          setBeamCache({
            sig: benchmarkSignature,
            timeline,
          });
        }
      }
    );
  }, [state, benchmarkSignature, benchmarkWorker]);

  useEffect(() => {
    if (
      beamCache?.sig !== benchmarkSignature &&
      benchmarkWorker.solvingMode === null
    ) {
      runBackgroundBeamSolve();
    }
  }, [
    beamCache?.sig,
    benchmarkSignature,
    benchmarkWorker.solvingMode,
    runBackgroundBeamSolve,
  ]);

  // Resolve Recommended Rotation under user's Fault-Tolerance Concession Budget (`state.tolerancePct`)
  const recommended = useMemo<TolerantRotationResolution>(
    () =>
      resolveTolerantRotation({
        state,
        panels: baseEvaluation.panelByOp,
        standardTimeline: baseEvaluation.autoTimeline,
        standardResult: baseEvaluation.standardResult,
        beamTimeline:
          beamCache && beamCache.sig === benchmarkSignature
            ? beamCache.timeline
            : null,
      }),
    [baseEvaluation, beamCache, benchmarkSignature, state]
  );

  const isCustom = state.customTimeline !== null;

  const activeSimResult: SingleModeSimulationResult = isCustom
    ? baseEvaluation.primary
    : recommended.result;
  const activeAudit: RotationAuditReport = useMemo(
    () =>
      isCustom
        ? auditRotation(
            baseEvaluation.primary,
            state.squad,
            baseEvaluation.panelByOp,
            state.startMode
          )
        : recommended.audit,
    [isCustom, baseEvaluation, state.squad, state.startMode, recommended.audit]
  );

  const activeErgonomics = useMemo(
    () =>
      isCustom
        ? computeRotationErgonomics(
            baseEvaluation.primary,
            state.squad,
            baseEvaluation.panelByOp,
            state.startMode,
            state.tolerancePct ?? 0,
            recommended.ceilingResult.dps,
            "自定义"
          )
        : recommended.ergonomics,
    [
      isCustom,
      baseEvaluation,
      state.squad,
      state.startMode,
      state.tolerancePct,
      recommended.ceilingResult.dps,
      recommended.ergonomics,
    ]
  );

  const evaluationForAnalytics = useMemo<FullCombatEvaluation>(() => {
    if (isCustom || activeSimResult === baseEvaluation.primary) {
      return baseEvaluation;
    }
    return {
      ...baseEvaluation,
      primary: activeSimResult,
      ...(state.startMode === "hot"
        ? { hotResult: activeSimResult }
        : { coldResult: activeSimResult }),
    };
  }, [isCustom, activeSimResult, baseEvaluation, state.startMode]);

  const editableTimeline = useMemo(
    () =>
      state.customTimeline !== null
        ? normalizeCustomTimelineMeta(
            state.customTimeline,
            state.startMode
          ).map((x) => x.spec)
        : recommended.timeline.map((x) => ({ ...x })),
    [state.customTimeline, state.startMode, recommended.timeline]
  );

  const synergy = useMemo(() => {
    const comboCastsByOp: Record<string, number> = {};
    let attackCastsTotal = 0;
    let skillCastsTotal = 0;
    for (const c of activeSimResult.byOperator) {
      comboCastsByOp[c.operatorName] = c.casts.combo;
      attackCastsTotal += c.casts.attack;
      skillCastsTotal += c.casts.battle + c.casts.combo + c.casts.ult;
    }
    const snap: SynergySimulationSnapshot = {
      durationSeconds: activeSimResult.durationSeconds,
      spConsumedTotal: activeSimResult.spConsumedTotal,
      spRecoveredTotal: activeSimResult.spRecoveredTotal,
      attackCastsTotal,
      skillCastsTotal,
      comboCastsByOp,
      ultReadyTimeByOp: activeSimResult.ultReadyTimeByOp,
    };
    return analyzeSquadSynergy(state.squad, activeMainControlOp, snap);
  }, [state.squad, activeMainControlOp, activeSimResult]);

  const squadNames = useMemo(
    () => state.squad.map((s) => s.operatorName),
    [state.squad]
  );

  const commitTimeline = (
    nextList: RotationStepSpec[] | null,
    label: string,
    undoNotice?: string
  ) => {
    onChangeState(
      (prev) => ({
        ...prev,
        customTimeline: nextList,
      }),
      {
        label,
        ...(undoNotice ? { undoNotice } : {}),
      }
    );
  };

  // --- Timeline Editing Handlers ---
  const handleQuickInsertSkill = (
    operatorName: string,
    kind: TimelineActionKind,
    waitSeconds?: number
  ) => {
    const list = editableTimeline.map((x) => ({ ...x }));
    const id = `edit-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;

    if (selectedStepIndex != null && list[selectedStepIndex]) {
      const anchor = list[selectedStepIndex];
      const isBurst =
        anchor.roundKey === "burst" ||
        anchor.phase === "burst" ||
        anchor.phase === "setup";
      const nextStep: RotationStepSpec = {
        id,
        operatorName,
        kind,
        roundKey: anchor.roundKey ?? (isBurst ? "burst" : "charge-1"),
        roundLabel: anchor.roundLabel ?? (isBurst ? "爆发轴" : "充能第 1 轮"),
        phase: isBurst ? "burst" : "charge",
        ...(kind === "wait_sp" ? { waitSeconds: waitSeconds ?? 1.5 } : {}),
      };
      const insertAt = selectedStepIndex + 1;
      list.splice(insertAt, 0, nextStep);
      commitTimeline(list, `插入「${operatorName}」动作`);
      setSelectedStepIndex(insertAt);
      return;
    }

    if (insertCursor) {
      const isBurst = insertCursor.axis === "burst";
      const nextStep: RotationStepSpec = {
        id,
        operatorName,
        kind,
        roundKey: insertCursor.roundKey,
        roundLabel: insertCursor.roundLabel,
        phase: isBurst ? "burst" : "charge",
        ...(kind === "wait_sp" ? { waitSeconds: waitSeconds ?? 1.5 } : {}),
      };
      let insertAt = list.length;
      if (
        insertCursor.beforeIndex != null &&
        insertCursor.beforeIndex >= 0 &&
        insertCursor.beforeIndex <= list.length
      ) {
        insertAt = insertCursor.beforeIndex;
      } else if (
        insertCursor.afterIndex >= 0 &&
        insertCursor.afterIndex < list.length
      ) {
        insertAt = insertCursor.afterIndex + 1;
      } else if (!isBurst) {
        const firstBurstIdx = list.findIndex((s) => s.roundKey === "burst");
        insertAt = firstBurstIdx >= 0 ? firstBurstIdx : list.length;
      }
      list.splice(insertAt, 0, nextStep);
      commitTimeline(list, `插入「${operatorName}」动作`);
      setInsertCursor({
        roundKey: insertCursor.roundKey,
        roundLabel: insertCursor.roundLabel,
        axis: insertCursor.axis,
        afterIndex: insertAt,
      });
      return;
    }

    const defaultBurst =
      state.startMode === "hot" ||
      kind === "ultimate_skill" ||
      kind === "ultimate_p2";
    const lastStep = list[list.length - 1];
    const roundKey =
      lastStep?.roundKey ?? (defaultBurst ? "burst" : "charge-1");
    const roundLabel =
      lastStep?.roundLabel ?? (roundKey === "burst" ? "爆发轴" : "充能第 1 轮");
    const nextStep: RotationStepSpec = {
      id,
      operatorName,
      kind,
      roundKey,
      roundLabel,
      phase: roundKey === "burst" ? "burst" : "charge",
      ...(kind === "wait_sp" ? { waitSeconds: waitSeconds ?? 1.5 } : {}),
    };
    list.push(nextStep);
    commitTimeline(list, `追加「${operatorName}」动作`);
    setSelectedStepIndex(list.length - 1);
  };

  const handleQuickInsertInkWait = () => {
    let anchorSim =
      selectedStepIndex != null
        ? activeSimResult.steps[selectedStepIndex]
        : insertCursor?.beforeIndex != null
          ? insertCursor.beforeIndex > 0
            ? activeSimResult.steps[insertCursor.beforeIndex - 1]
            : undefined
          : insertCursor && insertCursor.afterIndex >= 0
            ? activeSimResult.steps[insertCursor.afterIndex]
            : undefined;
    if (!anchorSim && insertCursor && insertCursor.beforeIndex == null) {
      const roundSteps = activeSimResult.steps.filter(
        (s) => s.roundKey === insertCursor.roundKey
      );
      anchorSim = roundSteps[roundSteps.length - 1];
    }
    if (!anchorSim && activeSimResult.steps.length > 0) {
      anchorSim = activeSimResult.steps[activeSimResult.steps.length - 1];
    }
    const autoSec = anchorSim?.inkRemainingSec ?? 3.6;
    handleQuickInsertSkill(activeMainControlOp, "wait_sp", autoSec);
  };

  const handleDropOnTrack = (
    payload: CombatStepDragPayload,
    target: TrackDropTarget
  ) => {
    const list = editableTimeline.map((x) => ({ ...x }));
    const destPhase = target.axis === "burst" ? "burst" : "charge";

    if (payload.mode === "new") {
      let insertAt = list.length;
      if (target.anchorIndex >= 0 && target.anchorIndex < list.length) {
        insertAt =
          target.position === "before"
            ? target.anchorIndex
            : target.anchorIndex + 1;
      } else if (target.axis === "charge") {
        const firstBurstIdx = list.findIndex((s) => s.roundKey === "burst");
        insertAt = firstBurstIdx >= 0 ? firstBurstIdx : list.length;
      }
      const prevSim =
        insertAt > 0 ? activeSimResult.steps[insertAt - 1] : undefined;
      const resolvedWaitSec =
        payload.waitSeconds === 0
          ? (prevSim?.inkRemainingSec ?? 3.6)
          : (payload.waitSeconds ?? 1.5);
      const nextStep: RotationStepSpec = {
        id: `dnd-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
        operatorName:
          payload.kind === "wait_sp"
            ? activeMainControlOp
            : payload.operatorName,
        kind: payload.kind,
        roundKey: target.roundKey,
        roundLabel: target.roundLabel,
        phase: destPhase,
        ...(payload.kind === "wait_sp" ? { waitSeconds: resolvedWaitSec } : {}),
      };
      list.splice(insertAt, 0, nextStep);
      commitTimeline(
        renumberChargeRounds(list),
        `拖入「${payload.operatorName}」动作`
      );
      setSelectedStepIndex(insertAt);
      return;
    }

    const fromIdx = payload.fromIndex;
    if (fromIdx < 0 || fromIdx >= list.length) return;
    if (
      fromIdx === target.anchorIndex &&
      list[fromIdx].roundKey === target.roundKey
    ) {
      return;
    }

    const [moved] = list.splice(fromIdx, 1);
    const updatedMoved: RotationStepSpec = {
      ...moved,
      roundKey: target.roundKey,
      roundLabel: target.roundLabel,
      phase: destPhase,
    };

    let insertAt = list.length;
    if (target.anchorIndex >= 0) {
      let adjAnchor = target.anchorIndex;
      if (fromIdx < target.anchorIndex) {
        adjAnchor -= 1;
      }
      insertAt =
        target.position === "before"
          ? Math.max(0, adjAnchor)
          : Math.min(list.length, adjAnchor + 1);
    } else if (target.axis === "charge") {
      const firstBurstIdx = list.findIndex((s) => s.roundKey === "burst");
      insertAt = firstBurstIdx >= 0 ? firstBurstIdx : list.length;
    }

    list.splice(insertAt, 0, updatedMoved);
    commitTimeline(
      renumberChargeRounds(list),
      `调整「${moved.operatorName}」排轴顺序`
    );
    setSelectedStepIndex(insertAt);
  };

  const handleMutateStep = (
    stepIndex: number,
    patch: Partial<
      Pick<
        RotationStepSpec,
        | "operatorName"
        | "kind"
        | "waitSeconds"
        | "roundKey"
        | "roundLabel"
        | "phase"
      >
    >
  ) => {
    const list = editableTimeline.map((x) => ({ ...x }));
    if (!list[stepIndex]) return;
    list[stepIndex] = { ...list[stepIndex], ...patch };
    commitTimeline(renumberChargeRounds(list), `修改第 #${stepIndex + 1} 步`);
  };

  const handleMoveStep = (stepIndex: number, delta: -1 | 1) => {
    const list = editableTimeline.map((x) => ({ ...x }));
    const targetIdx = stepIndex + delta;
    if (targetIdx < 0 || targetIdx >= list.length) return;
    const neighborRound = list[targetIdx];
    const moved: RotationStepSpec = {
      ...list[stepIndex],
      roundKey: neighborRound.roundKey,
      roundLabel: neighborRound.roundLabel,
      phase: neighborRound.phase,
    };
    list.splice(stepIndex, 1);
    list.splice(targetIdx, 0, moved);
    commitTimeline(renumberChargeRounds(list), `移动第 #${stepIndex + 1} 步`);
    setSelectedStepIndex(targetIdx);
  };

  const handleDuplicateStep = (stepIndex: number) => {
    const list = editableTimeline.map((x) => ({ ...x }));
    const src = list[stepIndex];
    if (!src) return;
    const copy: RotationStepSpec = {
      ...src,
      id: `dup-${Date.now()}-${stepIndex}`,
    };
    list.splice(stepIndex + 1, 0, copy);
    commitTimeline(list, `复制第 #${stepIndex + 1} 步`);
    setSelectedStepIndex(stepIndex + 1);
  };

  const handleDeleteStep = (stepIndex: number) => {
    const list = editableTimeline.map((x) => ({ ...x }));
    if (!list[stepIndex]) return;
    list.splice(stepIndex, 1);
    commitTimeline(renumberChargeRounds(list), `删除第 #${stepIndex + 1} 步`);
    setSelectedStepIndex((prev) => {
      if (prev == null) return null;
      if (list.length === 0) return null;
      if (prev === stepIndex) return Math.min(stepIndex, list.length - 1);
      if (prev > stepIndex) return prev - 1;
      return prev;
    });
  };

  const handleSplitNewRoundFromStep = (stepIndex: number, toBurst: boolean) => {
    const list = editableTimeline.map((x) => ({ ...x }));
    const cur = list[stepIndex];
    if (!cur) return;

    if (toBurst) {
      for (let i = stepIndex; i < list.length; i++) {
        list[i] = {
          ...list[i],
          roundKey: "burst",
          roundLabel: "爆发轴",
          phase: "burst",
        };
      }
      commitTimeline(
        renumberChargeRounds(list),
        `从第 #${stepIndex + 1} 步划入爆发轴`
      );
      return;
    }

    const curMatch = /^charge-(\d+)$/.exec(cur.roundKey ?? "charge-1");
    const curNum = curMatch ? Number(curMatch[1]) : 1;
    for (let i = stepIndex; i < list.length; i++) {
      const rk = list[i].roundKey ?? "charge-1";
      const m = /^charge-(\d+)$/.exec(rk);
      if (m) {
        const nextNum = Number(m[1]) >= curNum ? Number(m[1]) + 1 : Number(m[1]);
        list[i] = {
          ...list[i],
          roundKey: `charge-${nextNum}`,
          roundLabel: `充能第 ${nextNum} 轮`,
          phase: "charge",
        };
      }
    }
    commitTimeline(
      renumberChargeRounds(list),
      `从第 #${stepIndex + 1} 步拆出新充能轮`
    );
  };

  const handleAddChargeRound = () => {
    const list = editableTimeline.map((x) => ({ ...x }));
    const maxNum = list.reduce((acc, st) => {
      const m = /^charge-(\d+)$/.exec(st.roundKey ?? "");
      return m ? Math.max(acc, Number(m[1])) : acc;
    }, 0);
    const nextNum = maxNum + 1;
    const newRoundKey = `charge-${nextNum}`;
    const newRoundLabel = `充能第 ${nextNum} 轮`;
    const starter: RotationStepSpec = {
      id: `round-${Date.now()}-${nextNum}`,
      operatorName: activeMainControlOp,
      kind: "attack_chain",
      roundKey: newRoundKey,
      roundLabel: newRoundLabel,
      phase: "charge",
    };
    const firstBurstIdx = list.findIndex((s) => s.roundKey === "burst");
    const insertAt = firstBurstIdx >= 0 ? firstBurstIdx : list.length;
    list.splice(insertAt, 0, starter);
    commitTimeline(list, `新增${newRoundLabel}`);
    setSelectedStepIndex(insertAt);
  };

  const handleDuplicateRound = (roundKey: string) => {
    const list = editableTimeline.map((x) => ({ ...x }));
    const m = /^charge-(\d+)$/.exec(roundKey);
    if (!m) return;
    const srcNum = Number(m[1]);
    const srcSteps = list.filter((s) => s.roundKey === roundKey);
    if (srcSteps.length === 0) return;

    let lastIdxOfSrc = -1;
    list.forEach((s, i) => {
      if (s.roundKey === roundKey) lastIdxOfSrc = i;
    });

    const shifted = list.map((s) => {
      const sm = /^charge-(\d+)$/.exec(s.roundKey ?? "");
      if (sm && Number(sm[1]) > srcNum) {
        const n = Number(sm[1]) + 1;
        return {
          ...s,
          roundKey: `charge-${n}`,
          roundLabel: `充能第 ${n} 轮`,
        };
      }
      return s;
    });

    const cloned = srcSteps.map((s, idx) => ({
      ...s,
      id: `rdup-${Date.now()}-${idx}`,
      roundKey: `charge-${srcNum + 1}`,
      roundLabel: `充能第 ${srcNum + 1} 轮`,
      phase: "charge" as const,
    }));

    shifted.splice(lastIdxOfSrc + 1, 0, ...cloned);
    commitTimeline(
      renumberChargeRounds(shifted),
      `复制充能第 ${srcNum} 轮`
    );
  };

  const handleDeleteRound = (roundKey: string) => {
    const list = editableTimeline.filter((s) => s.roundKey !== roundKey);
    setSelectedStepIndex(null);
    commitTimeline(
      list.length > 0 ? renumberChargeRounds(list) : [],
      `删除轮次`
    );
  };

  const handleClearScratch = () => {
    setSelectedStepIndex(null);
    setInsertCursor({
      roundKey: state.startMode === "hot" ? "burst" : "charge-1",
      roundLabel: state.startMode === "hot" ? "爆发轴" : "充能第 1 轮",
      axis: state.startMode === "hot" ? "burst" : "charge",
      afterIndex: -1,
    });
    commitTimeline([], "清空排轴");
  };

  const handleImportExternalRotation = (opts: {
    steps: RotationStepSpec[];
    syncSquadOperators: boolean;
    mentionedOperators: string[];
    detectedMainControl?: string;
    detectedStartMode?: StartMode;
  }) => {
    setSelectedStepIndex(null);
    setInsertCursor(null);
    setAxisFilter("all");

    onChangeState(
      (prev) => {
        let nextSquad = [...prev.squad] as CombatPlannerState["squad"];
        if (opts.syncSquadOperators && opts.mentionedOperators.length > 0) {
          const kept = prev.squad.filter((s) =>
            opts.mentionedOperators.includes(s.operatorName)
          );
          const added = opts.mentionedOperators
            .filter((nm) => !kept.some((k) => k.operatorName === nm))
            .map((nm, idx) => {
              let role = recommendRoleForOperator(nm);
              if (nm === "诀" && idx === 0 && kept.length === 0) {
                role = "main_dps";
              }
              return createOperatorLoadout(nm, roster[nm], role);
            });
          const fillers = prev.squad.filter(
            (s) =>
              !kept.some((k) => k.operatorName === s.operatorName) &&
              !added.some((a) => a.operatorName === s.operatorName)
          );
          nextSquad = [...kept, ...added, ...fillers].slice(
            0,
            4
          ) as CombatPlannerState["squad"];
        }

        const nextStartMode = opts.detectedStartMode ?? prev.startMode;
        const normalizedSteps = normalizeCustomTimelineMeta(
          opts.steps,
          nextStartMode
        ).map((m) => m.spec);

        return {
          ...prev,
          presetId: opts.syncSquadOperators ? "custom" : prev.presetId,
          startMode: nextStartMode,
          mainControlOp: resolveMainControlOp(
            nextSquad,
            opts.detectedMainControl ?? prev.mainControlOp
          ),
          squad: nextSquad,
          customTimeline: normalizedSteps,
        };
      },
      {
        label: `导入排轴（${opts.steps.length} 步）`,
      }
    );
  };

  // --- Squad & Gear Handlers ---
  const handleSelectPreset = (presetId: string) => {
    const preset = COMBAT_SQUAD_PRESETS.find((p) => p.id === presetId);
    if (!preset) return;
    setSelectedStepIndex(null);
    setInsertCursor(null);
    setAxisFilter("all");
    setPendingPresetId(preset.id);
    setPendingTier(null);

    const keep56 = state.squad.every(
      (s) =>
        (s.potential ?? 0) === 5 && weaponRefineFromRanks(s.weaponRanks) === 6
    );
    const keep01Maxed =
      !keep56 &&
      state.squad.every(
        (s) =>
          s.level === 90 &&
          s.weaponLevel === 90 &&
          s.skillLevels.every((lv) => lv === 12) &&
          (s.potential ?? 0) === 0 &&
          weaponRefineFromRanks(s.weaponRanks) === 1
      );
    const tier = keep56
      ? ("5+6" as const)
      : keep01Maxed
        ? ("0+1" as const)
        : undefined;
    const initialSquad = prepareWorkingSquadForTier(
      preset.buildSquad(roster),
      tier
    );
    const carryName = resolvePrimaryCarryLoadout(initialSquad).operatorName;
    const carryIdx = initialSquad.findIndex(
      (s) => s.operatorName === carryName
    );
    if (carryIdx >= 0) setTheorycraftSlot(carryIdx);
    const draft: CombatPlannerState = {
      ...state,
      presetId: preset.id,
      mainControlOp: preset.mainControlOp,
      squad: initialSquad,
      customTimeline: null,
    };

    dispatchCombatSolve(
      draft,
      { mode: "optimize_gear", presetTier: tier },
      ({ squad: tunedSquad }) => {
        setPendingPresetId(null);
        onChangeState(
          (prev) => ({
            ...prev,
            presetId: preset.id,
            mainControlOp: preset.mainControlOp,
            squad: tunedSquad,
            customTimeline: null,
          }),
          {
            label: `切换预设「${preset.name}」`,
          }
        );
      },
      () => {
        setPendingPresetId(null);
        onChangeState(() => draft, {
          label: `切换预设「${preset.name}」`,
        });
      }
    );
  };

  const handleSyncFromRoster = () => {
    onChangeState(
      (prev) => ({
        ...prev,
        squad: prev.squad.map((slot) => {
          const entry = roster[slot.operatorName];
          if (!entry?.owned) return slot;
          const rec = recommendGearForRole(slot.operatorName, slot.role);
          const opMeta = COMBAT_CATALOG.operators[slot.operatorName];
          const keepUtilityOrSpecialWpn =
            (slot.operatorName === "小刻" && slot.role === "sub_dps") ||
            (slot.operatorName === "诀" && slot.role === "support") ||
            (isFixedUtilityOperator(slot.operatorName) &&
              rec.weaponId !==
                (opMeta?.recommendedWeapons[0] ?? opMeta?.defaultWeaponId));
          const entryWpn = COMBAT_CATALOG.weapons[entry.weaponId];
          return {
            ...slot,
            elite: entry.elite,
            level: entry.level,
            skillLevels: [...entry.skills],
            weaponId:
              !keepUtilityOrSpecialWpn && entryWpn && entryWpn.rarity >= 5
                ? entry.weaponId
                : slot.weaponId,
            weaponLevel: Math.max(80, entry.weaponLevel),
          };
        }) as CombatPlannerState["squad"],
      }),
      {
        label: "同步干员名册练度",
      }
    );
  };

  const activeTierTag = useMemo(() => {
    const all01 = state.squad.every(
      (s) =>
        (s.potential ?? 0) === 0 && weaponRefineFromRanks(s.weaponRanks) === 1
    );
    if (all01) return "0+1";
    const all56 = state.squad.every(
      (s) =>
        (s.potential ?? 0) === 5 && weaponRefineFromRanks(s.weaponRanks) === 6
    );
    if (all56) return "5+6";
    return "custom";
  }, [state.squad]);

  const handleApplyTierAndOptimizeGear = (
    presetTier?: "0+1" | "5+6",
    keepCustomTimeline = false,
    includeWeapons = false
  ) => {
    if (!keepCustomTimeline) {
      setSelectedStepIndex(null);
      setInsertCursor(null);
    }
    setPendingPresetId(null);
    setPendingTier(presetTier ?? null);
    const label = presetTier
      ? `应用 ${presetTier} 配装`
      : includeWeapons
        ? "自动寻优武器与配装"
        : keepCustomTimeline && state.customTimeline !== null
          ? "按当前轴自动配装"
          : "自动调配装备";

    // When matching a custom/imported timeline or co-optimizing weapons, run direct multi-candidate solver
    if (
      includeWeapons ||
      (keepCustomTimeline &&
        state.customTimeline !== null &&
        state.customTimeline.length > 0)
    ) {
      const tunedSquad = optimizeSquadLoadoutsDirect(state, {
        presetTier,
        includeWeapons,
        respectCustomTimeline: keepCustomTimeline,
      });
      setPendingTier(null);
      onChangeState(
        (prev) => ({
          ...prev,
          presetId: includeWeapons ? "custom" : prev.presetId,
          squad: tunedSquad,
          customTimeline: keepCustomTimeline ? prev.customTimeline : null,
        }),
        { label }
      );
      return;
    }

    const preparedSquad = prepareWorkingSquadForTier(state.squad, presetTier);
    const draft: CombatPlannerState = {
      ...state,
      squad: preparedSquad,
      customTimeline: keepCustomTimeline ? state.customTimeline : null,
    };

    dispatchCombatSolve(
      draft,
      { mode: "optimize_gear", presetTier },
      ({ squad: tunedSquad }) => {
        setPendingTier(null);
        onChangeState(
          (prev) => ({
            ...prev,
            squad: tunedSquad,
            customTimeline: keepCustomTimeline ? prev.customTimeline : null,
          }),
          { label }
        );
      },
      () => {
        setPendingTier(null);
        if (presetTier) {
          onChangeState(() => draft, { label });
        }
      }
    );
  };

  const handleResetRecommendedRotation = () => {
    setSelectedStepIndex(null);
    setInsertCursor(null);
    commitTimeline(null, "采用推荐轴");
  };

  const handleChangeSlot = (
    idx: number,
    nextSlot: OperatorCombatLoadout,
    customLabel?: string
  ) => {
    onChangeState(
      (prev) => {
        const nextSquad = [...prev.squad] as CombatPlannerState["squad"];
        nextSquad[idx] = nextSlot;
        return { ...prev, presetId: "custom", squad: nextSquad };
      },
      {
        label: customLabel ?? `调整「${nextSlot.operatorName}」配装`,
        coalesceKey: customLabel ? undefined : `combat-slot-${idx}`,
      }
    );
  };

  const handleSelectOperatorInSlot = (idx: number, nextOpName: string) => {
    setSelectedStepIndex(null);
    setInsertCursor(null);
    onChangeState(
      (prev) => {
        const prevOpName = prev.squad[idx]?.operatorName;
        const nextSquad = [...prev.squad] as CombatPlannerState["squad"];
        const otherSlotsHaveMainDps = prev.squad.some(
          (s, i) => i !== idx && s.role === "main_dps"
        );
        let nextRole: CombatRole = recommendRoleForOperator(nextOpName);
        if (nextOpName === "诀" && idx === 0 && !otherSlotsHaveMainDps) {
          nextRole = "main_dps";
        }
        nextSquad[idx] = createOperatorLoadout(
          nextOpName,
          roster[nextOpName],
          nextRole
        );
        const preferredCtrl =
          prev.mainControlOp === prevOpName
            ? nextRole === "main_dps"
              ? nextOpName
              : undefined
            : prev.mainControlOp;
        return {
          ...prev,
          presetId: "custom",
          mainControlOp: resolveMainControlOp(nextSquad, preferredCtrl),
          squad: nextSquad,
          customTimeline: null,
        };
      },
      {
        label: `0${idx + 1} 号位切换为「${nextOpName}」`,
      }
    );
  };

  const handleSetMainControl = (operatorName: string) => {
    setSelectedStepIndex(null);
    onChangeState(
      (prev) => ({
        ...prev,
        mainControlOp: operatorName,
      }),
      {
        label: `主控切换为「${operatorName}」`,
      }
    );
  };

  const handleSwapSquadSlots = (fromIdx: number, toIdx: number) => {
    if (
      fromIdx === toIdx ||
      fromIdx < 0 ||
      fromIdx > 3 ||
      toIdx < 0 ||
      toIdx > 3
    ) {
      return;
    }
    setSelectedStepIndex(null);
    setFineTuneSlot((prev) =>
      prev === fromIdx ? toIdx : prev === toIdx ? fromIdx : prev
    );
    setTheorycraftSlot((prev) =>
      prev === fromIdx ? toIdx : prev === toIdx ? fromIdx : prev
    );
    const fromName = state.squad[fromIdx]?.operatorName ?? "";
    const toName = state.squad[toIdx]?.operatorName ?? "";
    onChangeState(
      (prev) => {
        const nextSquad = [...prev.squad] as CombatPlannerState["squad"];
        const tmp = nextSquad[fromIdx];
        nextSquad[fromIdx] = nextSquad[toIdx];
        nextSquad[toIdx] = tmp;
        return {
          ...prev,
          presetId: "custom",
          squad: nextSquad,
        };
      },
      {
        label: `互换站位「0${fromIdx + 1} ${fromName}」↔「0${toIdx + 1} ${toName}」`,
      }
    );
  };

  const handleMoveSlot = (idx: number, delta: -1 | 1) => {
    handleSwapSquadSlots(idx, idx + delta);
  };

  const handleDropOperatorOnSlot = (targetIdx: number, operatorName: string) => {
    const existingIdx = state.squad.findIndex(
      (s) => s.operatorName === operatorName
    );
    if (existingIdx === targetIdx) return;
    if (existingIdx >= 0) {
      handleSwapSquadSlots(existingIdx, targetIdx);
      return;
    }
    handleSelectOperatorInSlot(targetIdx, operatorName);
  };

  const handleDropWeaponOnSlot = (
    targetIdx: number,
    payload: CombatWeaponDragPayload
  ) => {
    const targetSlot = state.squad[targetIdx];
    if (!targetSlot) return;
    const targetOp = COMBAT_CATALOG.operators[targetSlot.operatorName];
    if (!targetOp || targetOp.weaponType !== payload.weaponType) return;

    if (
      payload.fromSlotIndex != null &&
      payload.fromSlotIndex !== targetIdx &&
      state.squad[payload.fromSlotIndex]
    ) {
      const fromIdx = payload.fromSlotIndex;
      const srcSlot = state.squad[fromIdx];
      onChangeState(
        (prev) => {
          const nextSquad = [...prev.squad] as CombatPlannerState["squad"];
          const a = nextSquad[fromIdx];
          const b = nextSquad[targetIdx];
          nextSquad[fromIdx] = {
            ...a,
            weaponId: b.weaponId,
            weaponRanks: [...b.weaponRanks],
          };
          nextSquad[targetIdx] = {
            ...b,
            weaponId: a.weaponId,
            weaponRanks: [...a.weaponRanks],
          };
          return { ...prev, presetId: "custom", squad: nextSquad };
        },
        {
          label: `互换「${srcSlot.operatorName}」与「${targetSlot.operatorName}」武器`,
        }
      );
      return;
    }

    handleChangeSlot(
      targetIdx,
      {
        ...targetSlot,
        weaponId: payload.weaponId,
        ...(payload.weaponRanks
          ? { weaponRanks: [...payload.weaponRanks] }
          : {}),
      },
      `为「${targetSlot.operatorName}」换上武器「${payload.weaponName}」`
    );
  };

  const handleDropSuitOnSlot = (
    targetIdx: number,
    payload: CombatSuitDragPayload
  ) => {
    const targetSlot = state.squad[targetIdx];
    if (!targetSlot) return;

    if (
      payload.fromSlotIndex != null &&
      payload.fromSlotIndex !== targetIdx &&
      state.squad[payload.fromSlotIndex]
    ) {
      const fromIdx = payload.fromSlotIndex;
      const srcSlot = state.squad[fromIdx];
      onChangeState(
        (prev) => {
          const nextSquad = [...prev.squad] as CombatPlannerState["squad"];
          const a = nextSquad[fromIdx];
          const b = nextSquad[targetIdx];
          nextSquad[fromIdx] = {
            ...a,
            equipIds: [...b.equipIds],
            equipForge: b.equipForge,
          };
          nextSquad[targetIdx] = {
            ...b,
            equipIds: [...a.equipIds],
            equipForge: a.equipForge,
          };
          return { ...prev, presetId: "custom", squad: nextSquad };
        },
        {
          label: `互换「${srcSlot.operatorName}」与「${targetSlot.operatorName}」全套金装`,
        }
      );
      return;
    }

    if (payload.equipIds) {
      handleChangeSlot(
        targetIdx,
        { ...targetSlot, equipIds: [...payload.equipIds] },
        `为「${targetSlot.operatorName}」套用配装「${payload.suitName}」`
      );
      return;
    }

    const op = COMBAT_CATALOG.operators[targetSlot.operatorName];
    if (!op || payload.suitId === "__custom__") return;
    if (
      targetSlot.operatorName === "诀" &&
      (targetSlot.role === "support" || targetSlot.role === "battery") &&
      payload.suitId === "suit_usp02"
    ) {
      const rec = recommendGearForRole("诀", "support");
      handleChangeSlot(
        targetIdx,
        { ...targetSlot, equipIds: rec.equipIds },
        `为「诀」套用「${payload.suitName}」`
      );
      return;
    }
    const preferMod =
      targetSlot.role === "support" || targetSlot.role === "battery"
        ? "charge"
        : op.element === "Physical"
          ? "phys_dmg"
          : "skill_dmg";
    const preferAttr =
      targetSlot.operatorName === "诀" && targetSlot.role === "support"
        ? "will"
        : op.mainAttr;
    const nextEquips = pickEquipSetForSuit(
      payload.suitId,
      preferAttr,
      preferMod
    );
    handleChangeSlot(
      targetIdx,
      { ...targetSlot, equipIds: nextEquips },
      `为「${targetSlot.operatorName}」套用「${payload.suitName}」`
    );
  };

  const handleDropEquipPieceOnSlot = (
    targetIdx: number,
    payload: CombatEquipPieceDragPayload,
    explicitEquipSlot?: 0 | 1 | 2 | 3
  ) => {
    const targetSlot = state.squad[targetIdx];
    if (!targetSlot) return;
    const resolvedEquipSlot: 0 | 1 | 2 | 3 =
      explicitEquipSlot ??
      (payload.part === 0 ? 0 : payload.part === 1 ? 1 : 2);

    // Ensure part compatibility (0=护甲, 1=护手, 2=配件1/配件2)
    const expectedPart =
      resolvedEquipSlot === 0 ? 0 : resolvedEquipSlot === 1 ? 1 : 2;
    if (payload.part !== expectedPart) return;

    // Swapping Accessory 1 <-> Accessory 2 on the same operator
    if (
      payload.fromSlotIndex === targetIdx &&
      payload.fromEquipSlot != null &&
      payload.fromEquipSlot !== resolvedEquipSlot &&
      payload.part === 2
    ) {
      const nextEquips: [string, string, string, string] = [
        ...targetSlot.equipIds,
      ];
      const tmp = nextEquips[payload.fromEquipSlot];
      nextEquips[payload.fromEquipSlot] = nextEquips[resolvedEquipSlot];
      nextEquips[resolvedEquipSlot] = tmp;
      handleChangeSlot(
        targetIdx,
        { ...targetSlot, equipIds: nextEquips },
        `互换「${targetSlot.operatorName}」配件 1 与配件 2`
      );
      return;
    }

    const nextEquips: [string, string, string, string] = [
      ...targetSlot.equipIds,
    ];
    nextEquips[resolvedEquipSlot] = payload.equipId;
    handleChangeSlot(
      targetIdx,
      { ...targetSlot, equipIds: nextEquips },
      `为「${targetSlot.operatorName}」装备「${payload.equipName}」`
    );
  };

  const displayedPresetId =
    solvingMode !== null && pendingPresetId ? pendingPresetId : state.presetId;
  const displayedTierTag =
    solvingMode !== null && pendingTier ? pendingTier : activeTierTag;

  const quickEnemyOptions = useMemo(
    () =>
      COMBAT_CATALOG.enemies.map((e) => ({
        value: e.id,
        label: `${
          e.tier === "boss"
            ? "[首领] "
            : e.tier === "dummy"
              ? "[木桩] "
              : "[精英] "
        }${e.name}`,
        triggerLabel: e.name,
        icon: resolveEnemyAvatar(e.id),
      })),
    []
  );

  const activeEnemyName = useMemo(
    () =>
      COMBAT_CATALOG.enemies.find((e) => e.id === state.target.enemyId)?.name ??
      "靶场首领",
    [state.target.enemyId]
  );

  const handleOptimizeGearForActiveTolerance = () => {
    const tol = state.tolerancePct ?? 0;
    let tunedSquad = optimizeSquadLoadoutsDirect(
      {
        ...state,
        customTimeline: editableTimeline,
      },
      {
        respectCustomTimeline: true,
        ceilingSeedSquad: state.squad,
      }
    );
    // If auto-rotation shortens its charge rounds under the new charge stats, converge in 1 click
    if (!isCustom && tol > 0) {
      const nextEval = evaluateCombatSquad({ ...state, squad: tunedSquad });
      const nextRec = resolveTolerantRotation({
        state: { ...state, squad: tunedSquad },
        panels: nextEval.panelByOp,
        standardTimeline: nextEval.autoTimeline,
        standardResult: nextEval.standardResult,
      });
      if (!nextRec.ergonomics.meetsTolerantCharge) {
        tunedSquad = optimizeSquadLoadoutsDirect(
          {
            ...state,
            squad: tunedSquad,
            customTimeline: nextRec.timeline,
          },
          {
            respectCustomTimeline: true,
            ceilingSeedSquad: tunedSquad,
          }
        );
      }
    }
    onChangeState(
      (prev) => ({
        ...prev,
        squad: tunedSquad,
      }),
      {
        label:
          tol > 0
            ? `按 ${tol}% 容错阈值补齐防乱轴充能配装`
            : "按当前轴补齐充能配装",
      }
    );
  };

  const handleSetTolerancePct = (nextPct: number, coalesce = false) => {
    const clamped = Math.max(0, Math.min(25, Math.round(nextPct * 10) / 10));
    if (clamped === (state.tolerancePct ?? 0)) return;
    if (!isCustom) {
      setSelectedStepIndex(null);
    }
    onChangeState(
      (prev) => ({
        ...prev,
        tolerancePct: clamped,
      }),
      {
        label:
          clamped <= 0
            ? "切换排轴容错为 0% (极限上限)"
            : `设置排轴容错阈值为 ${clamped}%`,
        ...(coalesce ? { coalesceKey: "combat-tolerance-pct" } : {}),
      }
    );
  };

  const activeTolerancePct = state.tolerancePct ?? 0;
  const matchedTolerancePreset = TOLERANCE_PRESET_OPTIONS.some(
    (p) => p.value === activeTolerancePct
  )
    ? (activeTolerancePct as 0 | 5 | 10 | 15)
    : (-1 as unknown as 0);

  const handleQuickSelectEnemy = (enemyId: string) => {
    const found =
      COMBAT_CATALOG.enemies.find((e) => e.id === enemyId) ??
      COMBAT_CATALOG.enemies[0];
    onChangeState(
      (prev) => ({
        ...prev,
        target: {
          ...prev.target,
          enemyId: found.id,
          def: found.def,
          res: { ...found.res },
        },
      }),
      {
        label: `切换靶场「${found.name}」`,
      }
    );
  };

  return (
    <div className="space-y-3">
      {/* Zone 1: Squad Presets, Gear Solver & Combat Conditions */}
      <section
        data-tour="combat-presets"
        className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3"
      >
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-1.5">
            {COMBAT_SQUAD_PRESETS.map((preset) => {
              const active = displayedPresetId === preset.id;
              const previewOps = preset.buildSquad();
              return (
                <button
                  key={preset.id}
                  type="button"
                  title={preset.description}
                  onClick={() => handleSelectPreset(preset.id)}
                  className={`inline-flex h-7 items-center gap-1.5 rounded border px-2 text-xs transition-colors ${
                    active
                      ? "border-[var(--accent)] bg-[var(--accent-bg)] font-bold text-[var(--ink)]"
                      : "border-[var(--border)] bg-[var(--surface-subtle)] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                  }`}
                >
                  <span className="flex -space-x-1">
                    {previewOps.slice(0, 2).map((s) => (
                      <OperatorAvatar
                        key={s.operatorName}
                        name={s.operatorName}
                        size="xs"
                        className="ring-1 ring-[var(--surface)]"
                      />
                    ))}
                  </span>
                  <span>{preset.name}</span>
                </button>
              );
            })}
          </div>

          <div className="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              onClick={() => handleApplyTierAndOptimizeGear("0+1")}
              className={`inline-flex h-7 items-center gap-1 rounded border px-2 text-xs transition-colors ${
                displayedTierTag === "0+1"
                  ? "border-[var(--accent)] bg-[var(--accent-bg)] font-bold text-[var(--ink)]"
                  : "border-[var(--border)] bg-[var(--surface-subtle)] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
              }`}
            >
              <span>0+1 满练</span>
            </button>
            <button
              type="button"
              onClick={() => handleApplyTierAndOptimizeGear("5+6")}
              className={`inline-flex h-7 items-center gap-1 rounded border px-2 text-xs transition-colors ${
                displayedTierTag === "5+6"
                  ? "border-[var(--accent)] bg-[var(--accent-bg)] font-bold text-[var(--ink)]"
                  : "border-[var(--border)] bg-[var(--surface-subtle)] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
              }`}
            >
              <Sparkles className="h-3 w-3 text-[var(--accent)]" />
              <span>5+6 满配</span>
            </button>
            <button
              type="button"
              onClick={handleSyncFromRoster}
              className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
            >
              <RefreshCw className="h-3 w-3" />
              <span>同步名册</span>
            </button>
            <button
              type="button"
              onClick={() =>
                handleApplyTierAndOptimizeGear(undefined, isCustom, false)
              }
              disabled={solvingMode !== null}
              title={
                isCustom
                  ? "按当前手动/导入轴的充能需求自动调配四人装备（含散件混搭）"
                  : "按队伍最优循环自动调配四人装备（含散件混搭）"
              }
              className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)] disabled:opacity-60"
            >
              {solvingMode === "optimize_gear" ? (
                <Loader2 className="h-3 w-3 animate-spin text-[var(--accent)]" />
              ) : (
                <Sliders className="h-3 w-3" />
              )}
              <span>{isCustom ? "按轴配装" : "自动配装"}</span>
            </button>
            <button
              type="button"
              onClick={() =>
                handleApplyTierAndOptimizeGear(undefined, isCustom, true)
              }
              disabled={solvingMode !== null}
              title="连同四名干员的武器与装备散件一起寻优最高全队秒伤"
              className="inline-flex h-7 items-center gap-1 rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-2 text-xs font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)] disabled:opacity-60"
            >
              <Sparkles className="h-3 w-3 text-[var(--cat-op)]" />
              <span>配武+配装</span>
            </button>
          </div>
        </div>

        {/* Row 2: Labeled Combat Conditions + Target Boss + Pure KPI Numbers */}
        <div className="mt-2.5 flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-2">
          <div className="flex flex-wrap items-center gap-2">
            <SegmentedControl
              value={state.startMode}
              options={START_MODE_OPTIONS}
              ariaLabel="进战启动模式"
              onChange={(startMode) => {
                setSelectedStepIndex(null);
                if (startMode === "hot" && axisFilter === "charge") {
                  setAxisFilter("all");
                }
                onChangeState((prev) => ({ ...prev, startMode }), {
                  label:
                    startMode === "hot" ? "切换热启动" : "切换冷启动",
                });
              }}
            />

            {state.startMode === "cold" && state.horizonSeconds === 0 && (
              <div className="inline-flex items-center gap-1">
                <span className="text-[11px] font-medium text-[var(--ink-muted)]">
                  充能
                </span>
                <SegmentedControl
                  value={state.chargeRounds ?? 0}
                  options={CHARGE_ROUNDS_OPTIONS}
                  ariaLabel="充能轮数"
                  onChange={(chargeRounds) => {
                    setSelectedStepIndex(null);
                    onChangeState(
                      (prev) => ({
                        ...prev,
                        chargeRounds,
                        customTimeline: null,
                      }),
                      {
                        label:
                          chargeRounds === 0
                            ? "自动充能轮数"
                            : `${chargeRounds} 轮充能`,
                      }
                    );
                  }}
                />
              </div>
            )}

            <div className="inline-flex items-center gap-1">
              <span className="text-[11px] font-medium text-[var(--ink-muted)]">
                窗口
              </span>
              <SegmentedControl
                value={state.horizonSeconds}
                options={HORIZON_OPTIONS}
                ariaLabel="模拟时长"
                onChange={(horizonSeconds) => {
                  setSelectedStepIndex(null);
                  onChangeState(
                    (prev) => ({
                      ...prev,
                      horizonSeconds,
                      customTimeline: null,
                    }),
                    {
                      label:
                        horizonSeconds === 0
                          ? "单轮完整轴"
                          : `${horizonSeconds}s 窗口`,
                    }
                  );
                }}
              />
            </div>

            <div
              data-testid="combat-tolerance-control"
              className="inline-flex items-center gap-1"
            >
              <span className="text-[11px] font-medium text-[var(--ink-muted)]">
                容错
              </span>
              <SegmentedControl
                value={matchedTolerancePreset}
                options={TOLERANCE_PRESET_OPTIONS}
                ariaLabel="排轴容错阈值档位"
                onChange={(pct) => handleSetTolerancePct(pct, false)}
              />
              <label
                title="允许最多让渡的理论上限秒伤百分比 (0%–25%)，自动换取更少站桩重击、更高轮次重复度与防乱轴充能余量"
                className={`inline-flex h-7 w-[52px] items-center justify-between rounded border px-1.5 focus-within:border-[var(--border-strong)] ${
                  activeTolerancePct > 0
                    ? "border-[var(--accent)] bg-[var(--accent-bg)]/65"
                    : "border-[var(--border)] bg-[var(--surface-subtle)]"
                }`}
              >
                <input
                  type="number"
                  min={0}
                  max={25}
                  step={1}
                  aria-label="自定义容错阈值百分比"
                  value={activeTolerancePct}
                  onChange={(e) =>
                    handleSetTolerancePct(Number(e.target.value) || 0, true)
                  }
                  className="w-7 bg-transparent text-right font-display-num text-xs font-bold tabular-nums text-[var(--ink)] focus:outline-none"
                />
                <span className="select-none text-[11px] text-[var(--ink-muted)]">
                  %
                </span>
              </label>
            </div>

            <div className="inline-flex items-center gap-1">
              <span className="text-[11px] font-medium text-[var(--ink-muted)]">
                靶场
              </span>
              <SelectMenu
                value={state.target.enemyId}
                options={quickEnemyOptions}
                ariaLabel="切换靶场首领"
                surface="subtle"
                className="max-w-[168px]"
                onChange={handleQuickSelectEnemy}
              />
            </div>

            <div ref={microWrapRef} className="relative">
              <button
                type="button"
                onClick={() => setShowMicroPopover((v) => !v)}
                className={`inline-flex h-7 items-center gap-1 rounded border px-2 text-xs font-medium transition-colors ${
                  showMicroPopover
                    ? "border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
                    : "border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
                }`}
              >
                <Zap className="h-3 w-3 text-[var(--accent)]" />
                <span>手法开关</span>
                <ChevronDown className="h-3 w-3 opacity-60" />
              </button>

              {showMicroPopover && (
                <div
                  data-tour="combat-microtech"
                  className="absolute left-0 z-40 mt-1 w-80 max-w-[calc(100vw-2rem)] space-y-1.5 rounded-md border border-[var(--border-strong)] bg-[var(--surface)] p-2.5 shadow-xl sm:w-96"
                >
                  {MICRO_TECH_ITEMS.map((item) => {
                    const checked = state.microTechs[item.key];
                    const inSquad = item.operatorHint
                      .split("/")
                      .some((h) => squadNames.includes(h.trim()));
                    return (
                      <div
                        key={item.key}
                        className={`flex items-start justify-between gap-2 rounded border p-2 text-xs ${
                          inSquad
                            ? "border-[var(--border)] bg-[var(--surface-subtle)]/55"
                            : "border-[var(--border-subtle)] opacity-70"
                        }`}
                      >
                        <div className="min-w-0">
                          <div className="font-semibold text-[var(--ink)]">
                            {item.title}
                          </div>
                          <p className="mt-0.5 text-[11px] leading-snug text-[var(--ink-muted)]">
                            {item.detail}
                          </p>
                        </div>
                        <SwitchToggle
                          checked={checked}
                          ariaLabel={item.title}
                          onChange={(next) =>
                            onChangeState(
                              (prev) => ({
                                ...prev,
                                microTechs: {
                                  ...prev.microTechs,
                                  [item.key]: next,
                                },
                              }),
                              { label: `切换「${item.title}」` }
                            )
                          }
                        />
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          </div>

          {/* Pure Numerical Telemetry Strip */}
          <div className="flex flex-wrap items-center gap-1.5 text-xs tabular-nums">
            {workerError && (
              <span className="text-[11px] text-[var(--danger)]">
                {workerError}
              </span>
            )}
            <div className="inline-flex items-baseline gap-1.5 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-2.5 py-1">
              <span className="text-[11px] text-[var(--ink-muted)]">秒伤</span>
              <span className="font-display-num text-sm font-bold text-[var(--ink)]">
                {formatWan(activeSimResult.dps)}/s
              </span>
              <SlashDivider />
              <span className="text-[11px] text-[var(--ink-secondary)]">
                {formatWan(activeSimResult.totalDamage)} (
                {activeSimResult.durationSeconds.toFixed(1)}s)
              </span>
            </div>

            <div className="inline-flex items-baseline gap-1.5 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-2.5 py-1">
              <span className="text-[11px] text-[var(--ink-muted)]">爆发</span>
              <span className="font-display-num text-sm font-bold text-[var(--ok)]">
                {formatWan(activeSimResult.burstAxis.dps)}/s
              </span>
              {state.startMode === "cold" &&
                activeSimResult.burstTransitionTime != null && (
                  <>
                    <SlashDivider />
                    <span className="text-[11px] text-[var(--ink-secondary)]">
                      {activeSimResult.burstTransitionTime.toFixed(1)}s进
                    </span>
                  </>
                )}
            </div>

            <div className="inline-flex items-baseline gap-1.5 rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-2 py-1">
              <span className="text-[11px] text-[var(--ink-muted)]">
                Lv.{state.target.level}削血
              </span>
              <span className="font-display-num text-sm font-bold text-[var(--ink)]">
                {activeSimResult.hpCutPct.toFixed(1)}%
              </span>
            </div>
          </div>
        </div>
      </section>

      {/* Directly Interactive 4-Operator Loadout Cards */}
      <section
        data-tour="combat-squad"
        className="grid grid-cols-1 gap-2.5 md:grid-cols-2 xl:grid-cols-4"
      >
        {state.squad.map((slot, idx) => {
          const exactReq =
            state.startMode === "cold"
              ? activeSimResult.requiredChargeEffByOp[slot.operatorName]
              : undefined;
          const tolerantReq =
            state.startMode === "cold" && exactReq != null
              ? computeTolerantChargeThreshold(
                  activeSimResult.chargeBreakdownByOp[slot.operatorName],
                  exactReq,
                  activeTolerancePct,
                  "cold"
                )
              : undefined;
          return (
            <CombatSquadCard
              key={`slot-${idx}`}
              slotIndex={idx}
              loadout={slot}
              panel={baseEvaluation.panelByOp[slot.operatorName]}
              startMode={state.startMode}
              requiredChargeEff={exactReq}
              tolerantChargeEff={tolerantReq}
              squadNames={squadNames}
              isMainControl={slot.operatorName === activeMainControlOp}
              isFineTuning={fineTuneSlot === idx}
              onChangeSlot={(nextSlot) => handleChangeSlot(idx, nextSlot)}
              onSelectOperator={(nextOp) => handleSelectOperatorInSlot(idx, nextOp)}
              onSetMainControl={() => handleSetMainControl(slot.operatorName)}
              onMoveSlot={(delta) => handleMoveSlot(idx, delta)}
              onSwapSquadSlot={(fromIdx) => handleSwapSquadSlots(fromIdx, idx)}
              onDropOperator={(opName) => handleDropOperatorOnSlot(idx, opName)}
              onDropWeapon={(wpn) => handleDropWeaponOnSlot(idx, wpn)}
              onDropSuit={(suit) => handleDropSuitOnSlot(idx, suit)}
              onDropEquipPiece={(piece) => handleDropEquipPieceOnSlot(idx, piece)}
              onToggleFineTune={() =>
                setFineTuneSlot((prev) => (prev === idx ? null : idx))
              }
              onInspectTheorycraft={() => {
                setTheorycraftSlot(idx);
                setReferenceTab("theorycraft");
                referenceSectionRef.current?.scrollIntoView({
                  behavior: "smooth",
                  block: "start",
                });
              }}
            />
          );
        })}
      </section>

      {fineTuneSlot !== null && (
        <CombatFineTuneDrawer
          squad={state.squad}
          activeSlotIndex={fineTuneSlot}
          panel={
            baseEvaluation.panelByOp[
              state.squad[fineTuneSlot]?.operatorName ?? ""
            ]
          }
          roster={roster}
          onSelectSlot={setFineTuneSlot}
          onSwapSquadSlots={handleSwapSquadSlots}
          onDropWeaponOnSlot={handleDropWeaponOnSlot}
          onDropSuitOnSlot={handleDropSuitOnSlot}
          onDropEquipPieceOnSlot={handleDropEquipPieceOnSlot}
          onChangeSlot={handleChangeSlot}
          onClose={() => setFineTuneSlot(null)}
        />
      )}

      <CombatImportModal
        open={showImportModal}
        squad={state.squad}
        mainControlOp={activeMainControlOp}
        startMode={state.startMode}
        currentTimeline={editableTimeline}
        onClose={() => setShowImportModal(false)}
        onImportRotation={handleImportExternalRotation}
      />

      {/* Zone 2: Self-Contained Timeline Editor */}
      <CombatHorizontalTrack
        squad={state.squad}
        mainControlOp={activeMainControlOp}
        startMode={state.startMode}
        tolerancePct={activeTolerancePct}
        ergonomics={activeErgonomics}
        ceilingErgonomics={recommended.ceilingErgonomics}
        enemyId={state.target.enemyId}
        enemyName={activeEnemyName}
        enemyLevel={state.target.level}
        simResult={activeSimResult}
        audit={activeAudit}
        editableTimeline={editableTimeline}
        axisFilter={axisFilter}
        selectedStepIndex={selectedStepIndex}
        insertCursor={insertCursor}
        isCustom={isCustom}
        onChangeAxisFilter={setAxisFilter}
        onSelectStep={setSelectedStepIndex}
        onChangeInsertCursor={setInsertCursor}
        onOpenImportModal={() => setShowImportModal(true)}
        onResetRecommended={handleResetRecommendedRotation}
        onOptimizeGearForTolerance={handleOptimizeGearForActiveTolerance}
        onClearScratch={handleClearScratch}
        onDropOnTrack={handleDropOnTrack}
        onQuickInsertSkill={handleQuickInsertSkill}
        onQuickInsertInkWait={handleQuickInsertInkWait}
        onMutateStep={handleMutateStep}
        onMoveStep={handleMoveStep}
        onDuplicateStep={handleDuplicateStep}
        onDeleteStep={handleDeleteStep}
        onSplitNewRoundFromStep={handleSplitNewRoundFromStep}
        onAddChargeRound={handleAddChargeRound}
        onDuplicateRound={handleDuplicateRound}
        onDeleteRound={handleDeleteRound}
      />

      {/* Diagnostic & Recommended Comparison — ONLY shown when editing/importing a custom axis */}
      {isCustom && (
        <CombatRotationAuditPanel
          currentResult={activeSimResult}
          currentAudit={activeAudit}
          recommendedResult={recommended.result}
          recommendedAudit={recommended.audit}
          selectedStepIndex={selectedStepIndex}
          onSelectStep={setSelectedStepIndex}
          onApplyRecommended={handleResetRecommendedRotation}
          onTuneGearForThreshold={() =>
            handleApplyTierAndOptimizeGear(undefined, true)
          }
        />
      )}

      {/* Zone 3: 3-Tab Data Reference (Theorycraft & Charge Thresholds | Analytics | Multipliers) */}
      <div
        ref={referenceSectionRef}
        id="combat-theorycraft"
        className="space-y-3"
        data-tour="combat-timeline"
      >
        <div
          role="tablist"
          aria-label="战斗数据明细"
          className="flex flex-wrap items-center gap-1.5 border-b border-[var(--border)] pb-2"
        >
          <button
            type="button"
            role="tab"
            aria-selected={referenceTab === "theorycraft"}
            onClick={() => setReferenceTab("theorycraft")}
            className={`inline-flex h-8 items-center gap-1.5 rounded border px-3 text-xs font-bold transition-colors ${
              referenceTab === "theorycraft"
                ? "border-[var(--ink)] bg-[var(--ink)] text-[var(--surface)]"
                : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
            }`}
          >
            <Table2 className="h-3.5 w-3.5" />
            <span>拉表与充能阈值</span>
          </button>

          <button
            type="button"
            role="tab"
            aria-selected={referenceTab === "analytics"}
            onClick={() => setReferenceTab("analytics")}
            className={`inline-flex h-8 items-center gap-1.5 rounded border px-3 text-xs font-bold transition-colors ${
              referenceTab === "analytics"
                ? "border-[var(--ink)] bg-[var(--ink)] text-[var(--surface)]"
                : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
            }`}
          >
            <BarChart3 className="h-3.5 w-3.5" />
            <span>伤害与抗性</span>
          </button>

          <button
            type="button"
            role="tab"
            aria-selected={referenceTab === "steps"}
            onClick={() => setReferenceTab("steps")}
            className={`inline-flex h-8 items-center gap-1.5 rounded border px-3 text-xs font-bold transition-colors ${
              referenceTab === "steps"
                ? "border-[var(--ink)] bg-[var(--ink)] text-[var(--surface)]"
                : "border-[var(--border)] bg-[var(--surface)] text-[var(--ink-secondary)] hover:text-[var(--ink)]"
            }`}
          >
            <ListOrdered className="h-3.5 w-3.5" />
            <span>乘区明细</span>
          </button>
        </div>

        {referenceTab === "theorycraft" ? (
          <CombatTheorycraftPanel
            state={state}
            panels={baseEvaluation.panelByOp}
            simResult={activeSimResult}
            timelineSteps={editableTimeline}
            focusSlotIndex={theorycraftSlot}
            onSelectFocusSlot={setTheorycraftSlot}
            onSwapSquadSlots={handleSwapSquadSlots}
            onDropWeaponOnSlot={handleDropWeaponOnSlot}
            onDropSuitOnSlot={handleDropSuitOnSlot}
            onChangeSlot={(slotIdx, nextSlot, label) =>
              handleChangeSlot(slotIdx, nextSlot, label)
            }
            onAutoOptimizeTeamGear={() =>
              handleApplyTierAndOptimizeGear(undefined, isCustom)
            }
          />
        ) : referenceTab === "analytics" ? (
          <CombatAnalyticsPanel
            twoColumn
            state={state}
            evaluation={evaluationForAnalytics}
            synergy={synergy}
            onChangeTarget={(target) =>
              onChangeState((prev) => ({ ...prev, target }), {
                label: "修改首领与抗性",
                coalesceKey: "combat-target",
              })
            }
            onChangeStartMode={(startMode) => {
              setSelectedStepIndex(null);
              onChangeState((prev) => ({ ...prev, startMode }), {
                label: startMode === "hot" ? "切换热启动" : "切换冷启动",
              });
            }}
            onApplySquadPatch={(nextSquad, label) =>
              onChangeState(
                (prev) => ({
                  ...prev,
                  presetId: "custom",
                  mainControlOp: resolveMainControlOp(
                    nextSquad,
                    prev.mainControlOp
                  ),
                  squad: nextSquad,
                  customTimeline: null,
                }),
                {
                  label: `应用构筑「${label}」`,
                }
              )
            }
          />
        ) : (
          <CombatTimelinePanel
            squad={state.squad}
            simResult={activeSimResult}
            audit={activeAudit}
            axisFilter={axisFilter}
            selectedStepIndex={selectedStepIndex}
            onSelectStep={setSelectedStepIndex}
          />
        )}
      </div>
    </div>
  );
}
