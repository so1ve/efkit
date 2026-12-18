import type { CombatStepDragPayload } from "../dnd";
import type {
  RotationStepSpec,
  StartMode,
  TimelineActionKind,
} from "./catalog";
import type {
  RotationAxis,
  RotationPhase,
  SimulatedTimelineStep,
} from "./runtime";

export type AxisFilter = "all" | "charge" | "burst";

export interface TrackDropTarget {
  roundKey: string;
  roundLabel: string;
  axis: RotationAxis;
  anchorIndex: number;
  position: "before" | "after";
}

export interface InsertionCursor {
  roundKey: string;
  roundLabel: string;
  axis: RotationAxis;
  afterIndex: number;
  /** When set, inserts immediately BEFORE this step index (e.g. before #1) */
  beforeIndex?: number;
}

export type StepPatch = Partial<
  Pick<
    RotationStepSpec,
    | "operatorName"
    | "kind"
    | "waitSeconds"
    | "roundKey"
    | "roundLabel"
    | "phase"
  >
>;

export function buildOperatorPaletteActions(
  operatorName: string,
  isMainControl: boolean,
  hasTangInSquad: boolean
): Array<{ kind: TimelineActionKind; label: string }> {
  const list: Array<{ kind: TimelineActionKind; label: string }> = [
    { kind: "attack_chain", label: "重击" },
    { kind: "battle_skill", label: "战技" },
    { kind: "combo_skill", label: "连携" },
    { kind: "ultimate_skill", label: "终结" },
  ];
  if (operatorName === "诀") {
    list.push({ kind: "ultimate_p2", label: "二段" });
  } else if (operatorName === "祀") {
    list.push({ kind: "stance_cancel", label: "收笔" });
  } else if (operatorName === "梨诺") {
    list.push({ kind: "liino_toggle", label: "开关" });
  } else if (operatorName === "小刻") {
    list.push({ kind: "field_pickup", label: "拾取" });
  } else if (operatorName === "米米诺") {
    list.push({ kind: "stance_cancel", label: "肃清" });
  }
  if (isMainControl && hasTangInSquad) {
    list.push({ kind: "plunging_attack", label: "下落" });
  }
  return list;
}

export function normalizeKindForOperator(
  kind: TimelineActionKind,
  nextOperator: string,
  mainControlOp: string,
  hasTangInSquad: boolean
): TimelineActionKind {
  if (kind === "wait_sp") return "wait_sp";
  const allowed = buildOperatorPaletteActions(
    nextOperator,
    nextOperator === mainControlOp,
    hasTangInSquad
  );
  if (allowed.some((a) => a.kind === kind)) return kind;
  if (kind === "ultimate_p2") return "ultimate_skill";
  if (kind === "liino_toggle" || kind === "stance_cancel") {
    return "battle_skill";
  }
  return "attack_chain";
}

export function renumberChargeRounds(
  steps: RotationStepSpec[]
): RotationStepSpec[] {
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

export function insertTimelineSkill(
  editableTimeline: readonly RotationStepSpec[],
  opts: {
    operatorName: string;
    kind: TimelineActionKind;
    waitSeconds?: number;
    selectedStepIndex: number | null;
    insertCursor: InsertionCursor | null;
    startMode: StartMode;
  }
): {
  timeline: RotationStepSpec[];
  label: string;
  nextSelectedIndex?: number;
  nextInsertCursor?: InsertionCursor;
} {
  const list = editableTimeline.map((x) => ({ ...x }));
  const id = `edit-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
  const { operatorName, kind, waitSeconds, selectedStepIndex, insertCursor } =
    opts;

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
    return {
      timeline: list,
      label: `插入「${operatorName}」动作`,
      nextSelectedIndex: insertAt,
    };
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
    return {
      timeline: list,
      label: `插入「${operatorName}」动作`,
      nextInsertCursor: {
        roundKey: insertCursor.roundKey,
        roundLabel: insertCursor.roundLabel,
        axis: insertCursor.axis,
        afterIndex: insertAt,
      },
    };
  }

  const defaultBurst =
    opts.startMode === "hot" ||
    kind === "ultimate_skill" ||
    kind === "ultimate_p2";
  const lastStep = list[list.length - 1];
  const roundKey = lastStep?.roundKey ?? (defaultBurst ? "burst" : "charge-1");
  const roundLabel =
    lastStep?.roundLabel ?? (roundKey === "burst" ? "爆发轴" : "充能第 1 轮");
  const phase: RotationPhase = roundKey === "burst" ? "burst" : "charge";
  const nextStep: RotationStepSpec = {
    id,
    operatorName,
    kind,
    roundKey,
    roundLabel,
    phase,
    ...(kind === "wait_sp" ? { waitSeconds: waitSeconds ?? 1.5 } : {}),
  };
  list.push(nextStep);
  return {
    timeline: list,
    label: `追加「${operatorName}」动作`,
    nextSelectedIndex: list.length - 1,
  };
}

export function resolveInkWaitSeconds(
  simSteps: readonly SimulatedTimelineStep[],
  selectedStepIndex: number | null,
  insertCursor: InsertionCursor | null
): number {
  let anchorSim =
    selectedStepIndex != null
      ? simSteps[selectedStepIndex]
      : insertCursor?.beforeIndex != null
        ? insertCursor.beforeIndex > 0
          ? simSteps[insertCursor.beforeIndex - 1]
          : undefined
        : insertCursor && insertCursor.afterIndex >= 0
          ? simSteps[insertCursor.afterIndex]
          : undefined;
  if (!anchorSim && insertCursor && insertCursor.beforeIndex == null) {
    const roundSteps = simSteps.filter(
      (s) => s.roundKey === insertCursor.roundKey
    );
    anchorSim = roundSteps[roundSteps.length - 1];
  }
  if (!anchorSim && simSteps.length > 0) {
    anchorSim = simSteps[simSteps.length - 1];
  }
  return anchorSim?.inkRemainingSec ?? 3.6;
}

export function applyTrackDrop(
  editableTimeline: readonly RotationStepSpec[],
  simSteps: readonly SimulatedTimelineStep[],
  activeMainControlOp: string,
  payload: CombatStepDragPayload,
  target: TrackDropTarget
): {
  timeline: RotationStepSpec[];
  label: string;
  nextSelectedIndex: number;
} | null {
  const list = editableTimeline.map((x) => ({ ...x }));
  const destPhase: RotationPhase = target.axis === "burst" ? "burst" : "charge";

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
    const prevSim = insertAt > 0 ? simSteps[insertAt - 1] : undefined;
    const resolvedWaitSec =
      payload.waitSeconds === 0
        ? (prevSim?.inkRemainingSec ?? 3.6)
        : (payload.waitSeconds ?? 1.5);
    const nextStep: RotationStepSpec = {
      id: `dnd-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
      operatorName:
        payload.kind === "wait_sp" ? activeMainControlOp : payload.operatorName,
      kind: payload.kind,
      roundKey: target.roundKey,
      roundLabel: target.roundLabel,
      phase: destPhase,
      ...(payload.kind === "wait_sp" ? { waitSeconds: resolvedWaitSec } : {}),
    };
    list.splice(insertAt, 0, nextStep);
    return {
      timeline: renumberChargeRounds(list),
      label: `拖入「${payload.operatorName}」动作`,
      nextSelectedIndex: insertAt,
    };
  }

  const fromIdx = payload.fromIndex;
  if (fromIdx < 0 || fromIdx >= list.length) return null;
  if (
    fromIdx === target.anchorIndex &&
    list[fromIdx].roundKey === target.roundKey
  ) {
    return null;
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
  return {
    timeline: renumberChargeRounds(list),
    label: `调整「${moved.operatorName}」排轴顺序`,
    nextSelectedIndex: insertAt,
  };
}

export function mutateTimelineStep(
  editableTimeline: readonly RotationStepSpec[],
  stepIndex: number,
  patch: StepPatch
): RotationStepSpec[] | null {
  const list = editableTimeline.map((x) => ({ ...x }));
  if (!list[stepIndex]) return null;
  list[stepIndex] = { ...list[stepIndex], ...patch };
  return renumberChargeRounds(list);
}

export function moveTimelineStep(
  editableTimeline: readonly RotationStepSpec[],
  stepIndex: number,
  delta: -1 | 1
): { timeline: RotationStepSpec[]; nextSelectedIndex: number } | null {
  const list = editableTimeline.map((x) => ({ ...x }));
  const targetIdx = stepIndex + delta;
  if (targetIdx < 0 || targetIdx >= list.length) return null;
  const neighborRound = list[targetIdx];
  const moved: RotationStepSpec = {
    ...list[stepIndex],
    roundKey: neighborRound.roundKey,
    roundLabel: neighborRound.roundLabel,
    phase: neighborRound.phase,
  };
  list.splice(stepIndex, 1);
  list.splice(targetIdx, 0, moved);
  return {
    timeline: renumberChargeRounds(list),
    nextSelectedIndex: targetIdx,
  };
}

export function duplicateTimelineStep(
  editableTimeline: readonly RotationStepSpec[],
  stepIndex: number
): { timeline: RotationStepSpec[]; nextSelectedIndex: number } | null {
  const list = editableTimeline.map((x) => ({ ...x }));
  const src = list[stepIndex];
  if (!src) return null;
  const copy: RotationStepSpec = {
    ...src,
    id: `dup-${Date.now()}-${stepIndex}`,
  };
  list.splice(stepIndex + 1, 0, copy);
  return {
    timeline: list,
    nextSelectedIndex: stepIndex + 1,
  };
}

export function deleteTimelineStep(
  editableTimeline: readonly RotationStepSpec[],
  stepIndex: number,
  prevSelected: number | null
): { timeline: RotationStepSpec[]; nextSelectedIndex: number | null } | null {
  const list = editableTimeline.map((x) => ({ ...x }));
  if (!list[stepIndex]) return null;
  list.splice(stepIndex, 1);
  let nextSelectedIndex = prevSelected;
  if (prevSelected != null) {
    if (list.length === 0) nextSelectedIndex = null;
    else if (prevSelected === stepIndex) {
      nextSelectedIndex = Math.min(stepIndex, list.length - 1);
    } else if (prevSelected > stepIndex) {
      nextSelectedIndex = prevSelected - 1;
    }
  }
  return {
    timeline: renumberChargeRounds(list),
    nextSelectedIndex,
  };
}

export function splitTimelineRoundFromStep(
  editableTimeline: readonly RotationStepSpec[],
  stepIndex: number,
  toBurst: boolean
): RotationStepSpec[] | null {
  const list = editableTimeline.map((x) => ({ ...x }));
  const cur = list[stepIndex];
  if (!cur) return null;

  if (toBurst) {
    for (let i = stepIndex; i < list.length; i++) {
      list[i] = {
        ...list[i],
        roundKey: "burst",
        roundLabel: "爆发轴",
        phase: "burst",
      };
    }
    return renumberChargeRounds(list);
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
  return renumberChargeRounds(list);
}

export function addTimelineChargeRound(
  editableTimeline: readonly RotationStepSpec[],
  activeMainControlOp: string
): {
  timeline: RotationStepSpec[];
  newRoundLabel: string;
  nextSelectedIndex: number;
} {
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
  return {
    timeline: list,
    newRoundLabel,
    nextSelectedIndex: insertAt,
  };
}

export function duplicateTimelineRound(
  editableTimeline: readonly RotationStepSpec[],
  roundKey: string
): { timeline: RotationStepSpec[]; srcNum: number } | null {
  const list = editableTimeline.map((x) => ({ ...x }));
  const m = /^charge-(\d+)$/.exec(roundKey);
  if (!m) return null;
  const srcNum = Number(m[1]);
  const srcSteps = list.filter((s) => s.roundKey === roundKey);
  if (srcSteps.length === 0) return null;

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
  return {
    timeline: renumberChargeRounds(shifted),
    srcNum,
  };
}

export function deleteTimelineRound(
  editableTimeline: readonly RotationStepSpec[],
  roundKey: string
): RotationStepSpec[] {
  const list = editableTimeline.filter((s) => s.roundKey !== roundKey);
  return list.length > 0 ? renumberChargeRounds(list) : [];
}
