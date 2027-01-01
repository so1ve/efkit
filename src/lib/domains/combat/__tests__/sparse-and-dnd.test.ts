import { describe, expect, it } from "vitest";
import type { OperatorPaletteReport, ProgramInstruction } from "#lib/domains/combat/api.gen";
import {
  createSlotUserInput,
  resolveSquadLoadout,
  toPlainSlotLoadoutInput,
} from "#lib/domains/combat/loadout";
import {
  buildMisalignedSampleBlueprint,
  formatProgramBlueprint,
} from "#lib/domains/combat/rotation-io/formatter";
import { parseRotationText } from "#lib/domains/combat/rotation-io/parser";
import {
  applyCueTrackDrop,
  buildOperatorPaletteMoves,
  deleteProgramInstruction,
  duplicateProgramInstruction,
  insertProgramInstruction,
  moveProgramInstruction,
  patchProgramInstruction,
  resolveActiveControllerAtCursor,
} from "#lib/domains/combat/timeline-editor";
import type { CombatPlannerState } from "#lib/domains/combat/types";
import { isSpecialAccentForm } from "#lib/domains/combat/forms.gen";
import { OPERATOR_ID } from "#lib/domains/operators/operators.gen";
import { isDragPayloadChannel, unwrapDragData, wrapDragData } from "#lib/utils/dnd.svelte";
import {
  stateForPreset,
} from "./test-helpers";

describe("rotation-io and timeline-editor DnD (pure TS)", () => {
  it("filters palette moves by main-control gating and supports derived move round-trip", () => {
    const siPalette: OperatorPaletteReport = {
      slot: 0,
      operatorId: OPERATOR_ID.si,
      hasDamagePool: true,
      hasPlungeField: false,
      moves: [
        { action: "battle", formId: "si_ink_open", variantKey: "si_ink_open", cueHintKey: "open_ink_soul", needsMainControl: false },
        { action: "battle", formId: "si_ink_close", variantKey: "si_ink_close", cueHintKey: "early_settle_pool", needsMainControl: false },
        { action: "plunge", variantKey: "plunge", cueHintKey: "plunge_in_field", needsMainControl: true },
      ],
    };
    const mainMoves = buildOperatorPaletteMoves(true, siPalette);
    const offFieldMoves = buildOperatorPaletteMoves(false, siPalette);
    expect(mainMoves.some((m) => m.action === "plunge")).toBe(true);
    expect(offFieldMoves.some((m) => m.action === "plunge")).toBe(false);
    expect(mainMoves.some((m) => m.formId === "si_ink_open" && m.label === "起墨")).toBe(true);
    expect(mainMoves.some((m) => m.formId === "si_ink_close" && m.label === "收笔")).toBe(true);

    const derivedInputs = [
      createSlotUserInput(OPERATOR_ID.si),
      createSlotUserInput(OPERATOR_ID.liino),
      createSlotUserInput(OPERATOR_ID.camille),
      createSlotUserInput(OPERATOR_ID.argent_flow),
    ] as const;
    const derivedResolved = resolveSquadLoadout(derivedInputs, null);
    const sampleDerived: ProgramInstruction[] = [
      { slot: 0, operatorId: OPERATOR_ID.si, action: "battle", formId: "si_ink_open", cue: "on_ready", cueValue: 0, section: "burst_payoff", loopRound: 0 },
      { slot: 0, operatorId: OPERATOR_ID.si, action: "battle", formId: "si_ink_close", cue: "on_ready", cueValue: 0, section: "burst_payoff", loopRound: 0 },
      { slot: 1, operatorId: OPERATOR_ID.liino, action: "battle", formId: "liino_cancel", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 0 },
      { slot: 2, operatorId: OPERATOR_ID.camille, action: "battle", formId: "camille_hunt", cue: "on_ready", cueValue: 0, section: "burst_payoff", loopRound: 0 },
      { slot: 3, operatorId: OPERATOR_ID.argent_flow, action: "battle", formId: "argent_flow_benting", cue: "on_ready", cueValue: 0, section: "burst_payoff", loopRound: 0 },
    ];
    const bp = formatProgramBlueprint(sampleDerived, derivedResolved, OPERATOR_ID.si, "sustained");
    const reparsed = parseRotationText(bp, derivedResolved, OPERATOR_ID.si);
    expect(reparsed.unparsedTokens).toEqual([]);
    expect(reparsed.program.map((p) => p.formId)).toEqual([
      "si_ink_open",
      "si_ink_close",
      "liino_cancel",
      "camille_hunt",
      "argent_flow_benting",
    ]);
    for (const inst of reparsed.program) {
      expect("id" in inst).toBe(false);
    }

    // Reject bogus "jet" alias on typhoeus
    const typhoeusSquad = resolveSquadLoadout(stateForPreset("natural_kay_jet_offmeta").squad, null);
    const parsedJet = parseRotationText("jet战技", typhoeusSquad, typhoeusSquad[0].operatorId);
    expect(parsedJet.program.length).toBe(0);

    // Sample misaligned blueprint parses cleanly
    const flawed = buildMisalignedSampleBlueprint(derivedResolved, OPERATOR_ID.si);
    const parsedFlawed = parseRotationText(flawed.text, derivedResolved, OPERATOR_ID.si);
    expect(parsedFlawed.program.length).toBeGreaterThanOrEqual(4);

    // Dynamic active controller at cursor after SwitchController / forced takeover
    const cursorSquad = [
      { operatorId: OPERATOR_ID.last_rite },
      { operatorId: OPERATOR_ID.si },
      { operatorId: OPERATOR_ID.tangtang },
      { operatorId: OPERATOR_ID.arcane },
    ];
    const cues = [
      { programIndex: 0, controllerSlotAfter: 0 },
      { programIndex: 1, controllerSlotAfter: 2 },
      { programIndex: 2, controllerSlotAfter: 1 },
    ];
    expect(
      resolveActiveControllerAtCursor({
        squad: cursorSquad,
        fallbackMainControlId: OPERATOR_ID.last_rite,
        selectedStepIndex: 0,
        cues,
        mainControlSlot: 0,
      }),
    ).toBe(OPERATOR_ID.last_rite);
    expect(
      resolveActiveControllerAtCursor({
        squad: cursorSquad,
        fallbackMainControlId: OPERATOR_ID.last_rite,
        selectedStepIndex: 1,
        cues,
        mainControlSlot: 0,
      }),
    ).toBe(OPERATOR_ID.tangtang);
    expect(
      resolveActiveControllerAtCursor({
        squad: cursorSquad,
        fallbackMainControlId: OPERATOR_ID.last_rite,
        selectedStepIndex: null,
        cues,
        mainControlSlot: 0,
      }),
    ).toBe(OPERATOR_ID.si);

    // Special derived forms are flagged centrally via OPERATOR_FORM_SPECS and generic DnD preserves typed payloads
    expect(isSpecialAccentForm("purrchena_headbutt")).toBe(true);
    expect(isSpecialAccentForm("argent_flow_benting")).toBe(true);
    expect(isSpecialAccentForm("mifu_s2")).toBe(false);
    const wrapped = wrapDragData({ channel: "combat-step", mode: "move", fromIndex: 2 });
    const unwrapped = unwrapDragData(wrapped);
    expect(isDragPayloadChannel<{ channel: "combat-step"; fromIndex: number }>(unwrapped, "combat-step")).toBe(true);
  });

  it("applies timeline-editor drag/drop, insert, move, duplicate, patch, and delete cleanly", () => {
    const ice = stateForPreset("cryst_si_last_rite");
    const resolved = resolveSquadLoadout(ice.squad, null);
    const [op0, op1] = resolved;
    const baseProgram: ProgramInstruction[] = [
      { slot: 0, operatorId: op0.operatorId, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 0 },
      { slot: 1, operatorId: op1.operatorId, action: "combo", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 0 },
    ];

    const dropped = applyCueTrackDrop(
      baseProgram,
      resolved,
      op0.operatorId,
      {
        channel: "combat-step",
        mode: "new",
        operatorId: op1.operatorId,
        action: "ultimate",
      },
      { anchorProgramIndex: 0, position: "after", section: "charge_loop", loopRound: 0 },
    );
    expect(dropped?.program).toHaveLength(3);
    expect(dropped?.program[1].action).toBe("ultimate");
    expect("id" in (dropped?.program[1] ?? {})).toBe(false);

    const moved = moveProgramInstruction(dropped!.program, 2, -1);
    expect(moved?.program[1].action).toBe("combo");

    const inserted = insertProgramInstruction(moved!.program, resolved, {
      operatorId: op0.operatorId,
      action: "battle",
      afterProgramIndex: 0,
      scenario: "sustained",
    });
    expect(inserted.program).toHaveLength(4);

    const patched = patchProgramInstruction(inserted.program, resolved, 1, { cue: "at_inflict_stacks", cueValue: 3 });
    expect(patched).toBeTruthy();
    expect(patched![1].cue).toBe("at_inflict_stacks");
    expect(patched![1].cueValue).toBe(3);

    const duped = duplicateProgramInstruction(patched!, 1);
    expect(duped?.program).toHaveLength(5);

    const deleted = deleteProgramInstruction(duped!.program, 1, 1);
    expect(deleted?.program).toHaveLength(4);

    // Plain slot serialization strips frontend metadata
    const plain = toPlainSlotLoadoutInput(resolved[0]);
    expect("userInput" in plain).toBe(false);
    expect(plain.operatorId).toBe(resolved[0].operatorId);
    const _stateCheck: CombatPlannerState = ice;
    expect(_stateCheck.version).toBe(11);
  });
});
