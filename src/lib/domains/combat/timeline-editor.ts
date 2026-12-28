import {
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import { formatPaletteMoveLabel } from "#lib/i18n/combat-action-keys";
import type {
  CueConditionKind,
  CueInstructionReport,
  HoldKind,
  InstructionActionKind,
  OperatorPaletteReport,
  ProgramInstruction,
  ScenarioMode,
  SectionKind,
} from "./types";

export type CombatStepDragPayload =
  | {
      channel: "combat-step";
      mode: "move";
      fromIndex: number;
      action?: InstructionActionKind;
      formId?: string;
    }
  | {
      channel: "combat-step";
      mode: "new";
      operatorId: OperatorId;
      action: InstructionActionKind;
      formId?: string;
      waitSeconds?: number;
    };

export interface PaletteMoveOption {
  action: InstructionActionKind;
  formId?: string;
  label: string;
}

export interface CueDropTarget {
  anchorProgramIndex: number;
  position: "before" | "after";
  section: SectionKind;
  loopRound: number;
  collapsedRoundProgramIndices?: readonly (readonly number[])[];
}

export type CustomProgramEdit =
  | {
      type: "insert";
      operatorId: OperatorId;
      action: InstructionActionKind;
      formId?: string;
      cue?: CueConditionKind;
      cueValue?: number;
      holdKind?: HoldKind;
      holdMs?: number;
      afterProgramIndex: number | null;
    }
  | { type: "drop"; payload: CombatStepDragPayload; target: CueDropTarget }
  | { type: "patch"; programIndex: number; patch: Partial<ProgramInstruction> }
  | { type: "move"; programIndex: number; delta: -1 | 1 }
  | { type: "duplicate"; programIndex: number }
  | { type: "delete"; programIndex: number; prevSelected: number | null };

interface SquadSlotRef {
  readonly operatorId: OperatorId;
}

export function resolveActiveControllerAtCursor(opts: {
  squad: readonly SquadSlotRef[];
  fallbackMainControlId: OperatorId;
  selectedStepIndex: number | null;
  cues?: readonly Pick<CueInstructionReport, "programIndex" | "controllerSlotAfter">[] | null;
  mainControlSlot?: number | null;
  draftProgram?: readonly Pick<ProgramInstruction, "action" | "operatorId">[] | null;
}): OperatorId {
  const {
    squad,
    fallbackMainControlId,
    selectedStepIndex,
    cues,
    mainControlSlot,
    draftProgram,
  } = opts;
  if (cues && cues.length > 0) {
    const cursorCue =
      selectedStepIndex != null
        ? cues.find((c) => c.programIndex === selectedStepIndex)
        : cues[cues.length - 1];
    if (cursorCue) {
      const opId = squad[cursorCue.controllerSlotAfter]?.operatorId;
      if (opId) return opId;
    }
  }
  if (draftProgram && draftProgram.length > 0) {
    const endIdx =
      selectedStepIndex != null && selectedStepIndex >= 0 && selectedStepIndex < draftProgram.length
        ? selectedStepIndex
        : draftProgram.length - 1;
    for (let i = endIdx; i >= 0; i -= 1) {
      if (draftProgram[i].action === "switch_controller") {
        const switched = resolveOperatorId(draftProgram[i].operatorId);
        if (switched && squad.some((s) => s.operatorId === switched)) {
          return switched;
        }
      }
    }
  }
  if (mainControlSlot != null && squad[mainControlSlot]) {
    return squad[mainControlSlot].operatorId;
  }
  return fallbackMainControlId;
}

export function buildOperatorPaletteMoves(
  isMainControl: boolean,
  paletteReport?: OperatorPaletteReport,
): PaletteMoveOption[] {
  if (paletteReport && paletteReport.moves.length > 0) {
    return paletteReport.moves
      .filter((m) => !m.needsMainControl || isMainControl)
      .map((m) => ({
        action: m.action,
        ...(m.formId ? { formId: m.formId } : {}),
        label: formatPaletteMoveLabel(m.action, m.variantKey),
      }));
  }

  return [
    { action: "battle", label: "战技" },
    { action: "combo", label: "连携" },
    { action: "ultimate", label: "终结" },
    { action: "switch_controller", label: "切主控" },
  ];
}

function resolveSlotByOperatorId(
  squad: readonly SquadSlotRef[],
  operatorId: OperatorId,
): { slot: number; operatorId: OperatorId } {
  const idx = squad.findIndex((s) => s.operatorId === operatorId);
  return {
    slot: Math.max(0, idx),
    operatorId,
  };
}

function makeProgramInstruction(
  slot: number,
  operatorId: OperatorId,
  fields: Omit<ProgramInstruction, "slot" | "operatorId">,
): ProgramInstruction {
  return {
    slot,
    operatorId,
    ...fields,
  };
}

function resolveValidCollapsedRounds(
  raw: readonly (readonly number[])[] | undefined,
  programLength: number,
): { rounds: readonly (readonly number[])[]; template: readonly number[] } | null {
  if (!raw || raw.length < 2) return null;
  const template = raw[0];
  if (!template || template.length === 0) return null;
  const valid = raw.every(
    (round) =>
      round.length === template.length &&
      round.every((idx) => idx >= 0 && idx < programLength),
  );
  return valid ? { rounds: raw, template } : null;
}

export function insertProgramInstruction(
  program: readonly ProgramInstruction[],
  squad: readonly SquadSlotRef[],
  opts: {
    operatorId: OperatorId;
    action: InstructionActionKind;
    formId?: string;
    cue?: CueConditionKind;
    cueValue?: number;
    holdKind?: HoldKind;
    holdMs?: number;
    afterProgramIndex: number | null;
    scenario: ScenarioMode;
  },
): {
  program: ProgramInstruction[];
  nextSelectedIndex: number;
} {
  const list = program.map((x) => ({ ...x }));
  let insertAt = list.length;
  let section: SectionKind =
    opts.scenario === "hot_burst" || opts.action === "ultimate"
      ? "burst_payoff"
      : "charge_loop";
  let loopRound = section === "charge_loop" ? 1 : 0;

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

  const targetOp = resolveSlotByOperatorId(squad, opts.operatorId);
  const inst = makeProgramInstruction(targetOp.slot, targetOp.operatorId, {
    action: opts.action,
    ...(opts.formId ? { formId: opts.formId } : {}),
    cue: opts.cue ?? (opts.action === "hold" ? "immediate" : "on_ready"),
    cueValue: opts.cueValue ?? 0,
    ...(opts.holdKind ? { holdKind: opts.holdKind } : {}),
    ...(opts.holdMs !== undefined ? { holdMs: opts.holdMs } : {}),
    section,
    loopRound,
  });

  list.splice(insertAt, 0, inst);
  return {
    program: list,
    nextSelectedIndex: insertAt,
  };
}

export function applyCueTrackDrop(
  program: readonly ProgramInstruction[],
  squad: readonly SquadSlotRef[],
  mainControlOperatorId: OperatorId,
  payload: CombatStepDragPayload,
  target: CueDropTarget,
): {
  program: ProgramInstruction[];
  nextSelectedIndex: number;
} | null {
  const list = program.map((x) => ({ ...x }));
  const collapsed = resolveValidCollapsedRounds(
    target.collapsedRoundProgramIndices,
    list.length,
  );

  if (payload.mode === "new") {
    const opId = payload.action === "hold" ? mainControlOperatorId : payload.operatorId;
    const targetOp = resolveSlotByOperatorId(squad, opId);
    const makeInstFor = (section: SectionKind, loopRound: number) =>
      makeProgramInstruction(targetOp.slot, targetOp.operatorId, {
        action: payload.action,
        ...(payload.formId ? { formId: payload.formId } : {}),
        cue: payload.action === "hold" ? "immediate" : "on_ready",
        cueValue: 0,
        ...(payload.action === "hold"
          ? {
              holdKind:
                payload.waitSeconds === 0
                  ? ("pool_settle" as const)
                  : ("custom_duration" as const),
              holdMs: Math.round((payload.waitSeconds || 1.5) * 1000),
            }
          : {}),
        section,
        loopRound,
      });

    if (collapsed) {
      const anchorOffset = collapsed.template.indexOf(target.anchorProgramIndex);
      if (anchorOffset >= 0) {
        for (let rIdx = collapsed.rounds.length - 1; rIdx >= 0; rIdx -= 1) {
          const round = collapsed.rounds[rIdx];
          const roundAnchorIdx = round?.[anchorOffset];
          if (roundAnchorIdx === undefined) continue;
          const refInst = list[roundAnchorIdx];
          if (!refInst) continue;
          const spliceAt =
            target.position === "before" ? roundAnchorIdx : roundAnchorIdx + 1;
          list.splice(spliceAt, 0, makeInstFor(refInst.section, refInst.loopRound));
        }
        const firstAnchor = collapsed.template[anchorOffset];
        if (firstAnchor !== undefined) {
          return {
            program: list,
            nextSelectedIndex:
              target.position === "before" ? firstAnchor : firstAnchor + 1,
          };
        }
      }
    }

    let insertAt = list.length;
    if (target.anchorProgramIndex >= 0 && target.anchorProgramIndex < list.length) {
      insertAt =
        target.position === "before"
          ? target.anchorProgramIndex
          : target.anchorProgramIndex + 1;
    }
    list.splice(insertAt, 0, makeInstFor(target.section, target.loopRound));
    return {
      program: list,
      nextSelectedIndex: insertAt,
    };
  }

  const fromIdx = payload.fromIndex;
  if (fromIdx < 0 || fromIdx >= list.length) return null;
  if (fromIdx === target.anchorProgramIndex) return null;

  if (collapsed) {
    const fromOffset = collapsed.template.indexOf(fromIdx);
    const anchorOffset = collapsed.template.indexOf(target.anchorProgramIndex);
    if (fromOffset >= 0 && anchorOffset >= 0) {
      let adj = anchorOffset;
      if (fromOffset < anchorOffset) adj -= 1;
      const insertOffset =
        target.position === "before"
          ? Math.max(0, adj)
          : Math.min(collapsed.template.length - 1, adj + 1);
      if (insertOffset === fromOffset) return null;
      for (const round of collapsed.rounds) {
        const roundSlice = round.map((idx) => ({ ...list[idx] }));
        const [movedItem] = roundSlice.splice(fromOffset, 1);
        if (!movedItem) continue;
        roundSlice.splice(insertOffset, 0, movedItem);
        for (let j = 0; j < round.length; j += 1) {
          const targetIdx = round[j];
          const item = roundSlice[j];
          if (targetIdx !== undefined && item) {
            list[targetIdx] = item;
          }
        }
      }
      const selectedIdx = collapsed.template[insertOffset];
      return selectedIdx !== undefined
        ? { program: list, nextSelectedIndex: selectedIdx }
        : null;
    }
  }

  const [moved] = list.splice(fromIdx, 1);
  if (!moved) return null;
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
    nextSelectedIndex: insertAt,
  };
}

export function patchProgramInstruction(
  program: readonly ProgramInstruction[],
  squad: readonly SquadSlotRef[],
  programIndex: number,
  patch: Partial<ProgramInstruction>,
): ProgramInstruction[] | null {
  if (programIndex < 0 || programIndex >= program.length) return null;
  const list = program.map((x) => ({ ...x }));
  const cur = list[programIndex];
  const nextOpId =
    resolveOperatorId(patch.operatorId) ??
    resolveOperatorId(cur.operatorId) ??
    squad[patch.slot ?? cur.slot]?.operatorId ??
    squad[0]?.operatorId;
  if (!nextOpId) return null;
  const targetOp = resolveSlotByOperatorId(squad, nextOpId);
  list[programIndex] = {
    ...cur,
    ...patch,
    slot: targetOp.slot,
    operatorId: targetOp.operatorId,
  };
  return list;
}

export function moveProgramInstruction(
  program: readonly ProgramInstruction[],
  programIndex: number,
  delta: -1 | 1,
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
  programIndex: number,
): { program: ProgramInstruction[]; nextSelectedIndex: number } | null {
  if (programIndex < 0 || programIndex >= program.length) return null;
  const list = program.map((x) => ({ ...x }));
  list.splice(programIndex + 1, 0, { ...list[programIndex] });
  return {
    program: list,
    nextSelectedIndex: programIndex + 1,
  };
}

export function deleteProgramInstruction(
  program: readonly ProgramInstruction[],
  programIndex: number,
  prevSelected: number | null,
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

export function applyCustomProgramEdit(
  baseProgram: readonly ProgramInstruction[],
  squad: readonly SquadSlotRef[],
  ctx: {
    mainControlOperatorId: OperatorId;
    scenario: ScenarioMode;
  },
  edit: CustomProgramEdit,
): { program: ProgramInstruction[]; nextSelectedIndex: number | null } | null {
  switch (edit.type) {
    case "insert": {
      const { type: _t, ...opts } = edit;
      return insertProgramInstruction(baseProgram, squad, {
        ...opts,
        scenario: ctx.scenario,
      });
    }
    case "drop":
      return applyCueTrackDrop(
        baseProgram,
        squad,
        ctx.mainControlOperatorId,
        edit.payload,
        edit.target,
      );
    case "patch": {
      const program = patchProgramInstruction(
        baseProgram,
        squad,
        edit.programIndex,
        edit.patch,
      );
      return program ? { program, nextSelectedIndex: edit.programIndex } : null;
    }
    case "move":
      return moveProgramInstruction(baseProgram, edit.programIndex, edit.delta);
    case "duplicate":
      return duplicateProgramInstruction(baseProgram, edit.programIndex);
    case "delete":
      return deleteProgramInstruction(baseProgram, edit.programIndex, edit.prevSelected);
  }
}
