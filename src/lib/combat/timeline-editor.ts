import type { CombatStepDragPayload } from "../dnd";
import { OPERATOR_META, resolveOperatorId } from "../operators.gen";
import { normalizeCanonicalFormId } from "./state";
import {
  actionKindToTimelineKind,
  timelineKindToInstructionAction,
  type TimelineActionKind,
} from "./catalog";
import type {
  CueConditionKind,
  HoldKind,
  InstructionActionKind,
  OperatorPaletteReport,
  ProgramInstruction,
  ScenarioMode,
  SectionKind,
  SlotLoadoutState,
} from "./types";

export interface PaletteMoveOption {
  action: InstructionActionKind;
  formId?: string;
  label: string;
  visualKind: TimelineActionKind;
}

export function buildOperatorPaletteMoves(
  operatorName: string,
  isMainControl: boolean,
  _squadNames: readonly string[],
  paletteReport?: OperatorPaletteReport
): PaletteMoveOption[] {
  if (paletteReport && paletteReport.moves.length > 0) {
    return paletteReport.moves
      .filter((m) => !m.needsMainControl || isMainControl)
      .map((m) => ({
        action: m.action,
        formId: m.formId,
        label: m.label,
        visualKind: actionKindToTimelineKind(m.action, m.formId),
      }));
  }

  const list: PaletteMoveOption[] = [
    {
      action: "battle",
      label: "战技",
      visualKind: "battle_skill",
    },
    {
      action: "combo",
      label: "连携",
      visualKind: "combo_skill",
    },
    {
      action: "ultimate",
      label: "终结",
      visualKind: "ultimate_skill",
    },
  ];
  void operatorName;
  return list;
}

export interface CueDropTarget {
  anchorProgramIndex: number;
  position: "before" | "after";
  section: SectionKind;
  loopRound: number;
}

export function insertProgramInstruction(
  program: readonly ProgramInstruction[],
  squad: readonly SlotLoadoutState[],
  opts: {
    operatorName: string;
    action: InstructionActionKind;
    formId?: string;
    cue?: CueConditionKind;
    cueValue?: number;
    holdKind?: HoldKind;
    holdMs?: number;
    afterProgramIndex: number | null;
    scenario: ScenarioMode;
  }
): {
  program: ProgramInstruction[];
  label: string;
  nextSelectedIndex: number;
} {
  const list = program.map((x) => ({ ...x }));
  const slotIdx = Math.max(
    0,
    squad.findIndex((s) => s.operatorName === opts.operatorName)
  );
  const id = `edit-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;

  let insertAt = list.length;
  let section: SectionKind =
    opts.scenario === "hot_burst" ||
    opts.action === "ultimate" ||
    opts.action === "ultimate_p2"
      ? "burst_payoff"
      : "charge_loop";
  let loopRound = 0;

  if (
    opts.afterProgramIndex != null &&
    opts.afterProgramIndex >= 0 &&
    opts.afterProgramIndex < list.length
  ) {
    const anchor = list[opts.afterProgramIndex];
    section = anchor.section;
    loopRound = anchor.loopRound;
    insertAt = opts.afterProgramIndex + 1;
  } else if (list.length > 0) {
    const tail = list[list.length - 1];
    section = tail.section;
    loopRound = tail.loopRound;
  }

  const resolvedId = resolveOperatorId(opts.operatorName);
  const inst: ProgramInstruction = {
    id,
    slot: slotIdx,
    operatorId: resolvedId ?? "",
    operatorName: resolvedId ? OPERATOR_META[resolvedId].name : opts.operatorName,
    action: opts.action,
    formId: normalizeCanonicalFormId(opts.formId),
    cue: opts.cue ?? (opts.action === "hold" ? "immediate" : "on_ready"),
    cueValue: opts.cueValue ?? 0,
    holdKind: opts.holdKind,
    holdMs: opts.holdMs,
    section,
    loopRound,
  };

  list.splice(insertAt, 0, inst);
  return {
    program: list,
    label:
      opts.action === "hold"
        ? "插入战术停手等待"
        : `插入「${opts.operatorName}」动作`,
    nextSelectedIndex: insertAt,
  };
}

export function applyCueTrackDrop(
  program: readonly ProgramInstruction[],
  squad: readonly SlotLoadoutState[],
  mainControlOp: string,
  payload: CombatStepDragPayload,
  target: CueDropTarget
): {
  program: ProgramInstruction[];
  label: string;
  nextSelectedIndex: number;
} | null {
  const list = program.map((x) => ({ ...x }));

  if (payload.mode === "new") {
    const mapped = payload.action
      ? { action: payload.action, formId: payload.formId }
      : timelineKindToInstructionAction(payload.kind);
    const opName =
      mapped.action === "hold" ? mainControlOp : payload.operatorName;
    const slotIdx = Math.max(
      0,
      squad.findIndex((s) => s.operatorName === opName)
    );
    let insertAt = list.length;
    if (
      target.anchorProgramIndex >= 0 &&
      target.anchorProgramIndex < list.length
    ) {
      insertAt =
        target.position === "before"
          ? target.anchorProgramIndex
          : target.anchorProgramIndex + 1;
    }
    const resolvedId = resolveOperatorId(opName);
    const inst: ProgramInstruction = {
      id: `dnd-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
      slot: slotIdx,
      operatorId: resolvedId ?? "",
      operatorName: resolvedId ? OPERATOR_META[resolvedId].name : opName,
      action: mapped.action,
      formId: normalizeCanonicalFormId(mapped.formId),
      cue: mapped.action === "hold" ? "immediate" : "on_ready",
      cueValue: 0,
      ...(mapped.action === "hold"
        ? {
            holdKind:
              payload.waitSeconds === 0
                ? ("pool_settle" as const)
                : ("custom_duration" as const),
            holdMs: Math.round((payload.waitSeconds || 1.5) * 1000),
          }
        : {}),
      section: target.section,
      loopRound: target.loopRound,
    };
    list.splice(insertAt, 0, inst);
    return {
      program: list,
      label: `拖入「${opName}」动作`,
      nextSelectedIndex: insertAt,
    };
  }

  const fromIdx = payload.fromIndex;
  if (fromIdx < 0 || fromIdx >= list.length) return null;
  if (fromIdx === target.anchorProgramIndex) return null;

  const [moved] = list.splice(fromIdx, 1);
  let insertAt = list.length;
  if (target.anchorProgramIndex >= 0) {
    let adj = target.anchorProgramIndex;
    if (fromIdx < target.anchorProgramIndex) {
      adj -= 1;
    }
    insertAt =
      target.position === "before"
        ? Math.max(0, adj)
        : Math.min(list.length, adj + 1);
  }
  const updated: ProgramInstruction = {
    ...moved,
    section: target.section,
    loopRound: target.loopRound,
  };
  list.splice(insertAt, 0, updated);
  return {
    program: list,
    label: `调整「${moved.operatorName}」按键顺序`,
    nextSelectedIndex: insertAt,
  };
}

export function patchProgramInstruction(
  program: readonly ProgramInstruction[],
  squad: readonly SlotLoadoutState[],
  programIndex: number,
  patch: Partial<ProgramInstruction>
): ProgramInstruction[] | null {
  if (programIndex < 0 || programIndex >= program.length) return null;
  const list = program.map((x) => ({ ...x }));
  const cur = list[programIndex];
  const nextOp = patch.operatorName ?? cur.operatorName;
  const nextId = resolveOperatorId(patch.operatorId || nextOp);
  const canonicalName = nextId ? OPERATOR_META[nextId].name : nextOp;
  const slotIdx = Math.max(
    0,
    squad.findIndex(
      (s) => (nextId && s.operatorId === nextId) || s.operatorName === canonicalName
    )
  );
  list[programIndex] = {
    ...cur,
    ...patch,
    operatorId: nextId ?? cur.operatorId ?? "",
    operatorName: canonicalName,
    formId:
      patch.formId !== undefined
        ? normalizeCanonicalFormId(patch.formId)
        : cur.formId,
    slot: slotIdx,
  };
  return list;
}

export function moveProgramInstruction(
  program: readonly ProgramInstruction[],
  programIndex: number,
  delta: -1 | 1
): { program: ProgramInstruction[]; nextSelectedIndex: number } | null {
  const targetIdx = programIndex + delta;
  if (
    programIndex < 0 ||
    programIndex >= program.length ||
    targetIdx < 0 ||
    targetIdx >= program.length
  ) {
    return null;
  }
  const list = program.map((x) => ({ ...x }));
  const neighbor = list[targetIdx];
  const moved: ProgramInstruction = {
    ...list[programIndex],
    section: neighbor.section,
    loopRound: neighbor.loopRound,
  };
  list.splice(programIndex, 1);
  list.splice(targetIdx, 0, moved);
  return {
    program: list,
    nextSelectedIndex: targetIdx,
  };
}

export function duplicateProgramInstruction(
  program: readonly ProgramInstruction[],
  programIndex: number
): { program: ProgramInstruction[]; nextSelectedIndex: number } | null {
  if (programIndex < 0 || programIndex >= program.length) return null;
  const list = program.map((x) => ({ ...x }));
  const src = list[programIndex];
  const copy: ProgramInstruction = {
    ...src,
    id: `dup-${Date.now()}-${programIndex}`,
  };
  list.splice(programIndex + 1, 0, copy);
  return {
    program: list,
    nextSelectedIndex: programIndex + 1,
  };
}

export function deleteProgramInstruction(
  program: readonly ProgramInstruction[],
  programIndex: number,
  prevSelected: number | null
): { program: ProgramInstruction[]; nextSelectedIndex: number | null } | null {
  if (programIndex < 0 || programIndex >= program.length) return null;
  const list = program.map((x) => ({ ...x }));
  list.splice(programIndex, 1);
  let nextSelectedIndex = prevSelected;
  if (prevSelected != null) {
    if (list.length === 0) nextSelectedIndex = null;
    else if (prevSelected === programIndex) {
      nextSelectedIndex = Math.min(programIndex, list.length - 1);
    } else if (prevSelected > programIndex) {
      nextSelectedIndex = prevSelected - 1;
    }
  }
  return {
    program: list,
    nextSelectedIndex,
  };
}

export function instructionVisualKind(
  inst: Pick<ProgramInstruction, "action" | "formId">
): TimelineActionKind {
  return actionKindToTimelineKind(inst.action, inst.formId);
}
