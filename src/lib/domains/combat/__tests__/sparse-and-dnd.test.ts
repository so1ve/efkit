import { describe, expect, it } from "vitest";
import {
  applyCueTrackDrop,
  buildCombatSolveRequest,
  buildOperatorPaletteMoves,
  buildPlaybackWindow,
  computeCombatPanelsSync,
  createSlotUserInput,
  formatProgramBlueprint,
  interpolatePlaybackFrame,
  parseRotationText,
  resolveSquadLoadout,
  solveCombatSync,
  toPlainSlotLoadoutInput,
  toSolverSlotInput,
  type CombatPlannerState,
  type ProgramInstruction,
} from "#lib/domains/combat";
import { OPERATOR_ID, OPERATOR_META } from "#lib/domains/operators/operators.gen";
import { stateForPreset } from "./test-helpers";

describe("derived DnD, resistance curve, playback stages, and blueprint round-trip", () => {
  it("supports derived move round-trip/DnD, 1-based playback stages, and 6-grade res curve", () => {
    const ice = stateForPreset("cryst_si_last_rite");
    const panels = computeCombatPanelsSync(ice.squad.map((s) => toSolverSlotInput(s)));
    expect(panels.ok).toBe(true);
    expect(panels.paletteBySlot.length).toBe(4);

    const siPal = panels.paletteBySlot.find((p) => p.operatorId === OPERATOR_ID.si)!;
    expect(siPal.hasDamagePool).toBe(true);
    const siMoves = buildOperatorPaletteMoves(true, siPal);
    expect(siMoves.some((m) => m.formId === "si_ink_open")).toBe(true);
    expect(siMoves.some((m) => m.formId === "si_ink_close")).toBe(true);
    expect(siMoves.some((m) => m.action === "plunge")).toBe(true);

    const solve = solveCombatSync(buildCombatSolveRequest(ice));
    expect(solve.ok, solve.error).toBe(true);
    const std = solve.tiers.find((t) => t.tier === "standard")!;
    expect(std.resistanceCurve.map((r) => r.grade)).toEqual([
      "弱点",
      "D级",
      "C级",
      "B级",
      "A级",
      "S级",
    ]);
    expect(
      std.chargeBySlot.find((c) => c.operatorId === OPERATOR_ID.last_rite)?.acceptsSpConvert,
    ).toBe(false);

    const siName = OPERATOR_META[OPERATOR_ID.si].name;
    const liinoName = OPERATOR_META[OPERATOR_ID.liino].name;
    const camilleName = OPERATOR_META[OPERATOR_ID.camille].name;
    const argentName = OPERATOR_META[OPERATOR_ID.argent_flow].name;

    const derivedInputs = [
      createSlotUserInput(OPERATOR_ID.si),
      createSlotUserInput(OPERATOR_ID.liino),
      createSlotUserInput(OPERATOR_ID.camille),
      createSlotUserInput(OPERATOR_ID.argent_flow),
    ] as const;
    const derivedResolved = resolveSquadLoadout(derivedInputs, null);
    const sampleDerived: ProgramInstruction[] = [
      { slot: 0, operatorId: OPERATOR_ID.si, operatorName: siName, action: "battle", formId: "si_ink_open", cue: "on_ready", cueValue: 0, section: "burst_payoff", loopRound: 0 },
      { slot: 0, operatorId: OPERATOR_ID.si, operatorName: siName, action: "battle", formId: "si_ink_close", cue: "on_ready", cueValue: 0, section: "burst_payoff", loopRound: 0 },
      { slot: 1, operatorId: OPERATOR_ID.liino, operatorName: liinoName, action: "battle", formId: "liino_cancel", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 0 },
      { slot: 2, operatorId: OPERATOR_ID.camille, operatorName: camilleName, action: "battle", formId: "camille_hunt", cue: "on_ready", cueValue: 0, section: "burst_payoff", loopRound: 0 },
      { slot: 3, operatorId: OPERATOR_ID.argent_flow, operatorName: argentName, action: "battle", formId: "argent_flow_benting", cue: "on_ready", cueValue: 0, section: "burst_payoff", loopRound: 0 },
    ];
    const bp = formatProgramBlueprint(sampleDerived, derivedResolved, siName, "sustained");
    expect(parseRotationText(bp, derivedResolved, siName).program.map((p) => p.formId)).toEqual([
      "si_ink_open",
      "si_ink_close",
      "liino_cancel",
      "camille_hunt",
      "argent_flow_benting",
    ]);

    const dropped = applyCueTrackDrop(
      sampleDerived,
      derivedResolved,
      siName,
      {
        channel: "combat-step",
        mode: "new",
        operatorName: camilleName,
        action: "battle",
        formId: "camille_hunt",
      },
      { anchorProgramIndex: 0, position: "after", section: "burst_payoff", loopRound: 0 },
    );
    expect(dropped?.program[1].formId).toBe("camille_hunt");
    expect("id" in (dropped?.program[1] ?? {})).toBe(false);

    // Reject bogus "jet" alias on typhoeus
    const typhoeusSquad = resolveSquadLoadout(stateForPreset("natural_kay_jet_offmeta").squad, null);
    const parsedJet = parseRotationText("jet战技", typhoeusSquad, typhoeusSquad[0].operatorName);
    expect(parsedJet.program.length).toBe(0);

    const resolvedIce = resolveSquadLoadout(ice.squad, std.squadLoadout);
    const win = buildPlaybackWindow(std);
    const firstChain = std.multiLane.controllerChains[0]!;
    expect(firstChain.stageIndex).toBe(1);
    const frameEarly = interpolatePlaybackFrame(
      std,
      win,
      resolvedIce,
      std.mainControlOperator,
      (firstChain.startElapsedMs + 400) / 1000,
    );
    expect(
      frameEarly.recentKeys.some((k) => k.category === "attack" && k.actionTag === "A1"),
    ).toBe(true);

    const gapChain = std.multiLane.controllerChains.find((c) => {
      const midS = (c.startElapsedMs + c.endElapsedMs) / 2000;
      return !win.steps.some((st) => midS >= st.timeStart && midS <= st.timeEnd);
    });
    if (gapChain) {
      const gapFrame = interpolatePlaybackFrame(
        std,
        win,
        resolvedIce,
        std.mainControlOperator,
        (gapChain.startElapsedMs + gapChain.endElapsedMs) / 2000,
      );
      expect(gapFrame.activeBeat?.segmentNumber).toBe(gapChain.stageIndex);
    }
    expect(
      std.multiLane.controllerChains.every(
        (c) => c.stageIndex >= 1 && c.stageIndex <= c.totalStages,
      ),
    ).toBe(true);

    // Ensure plain slot serialization strips frontend metadata
    const plain = toPlainSlotLoadoutInput(resolvedIce[0]);
    expect("userInput" in plain).toBe(false);
    expect(plain.operatorId).toBe(resolvedIce[0].operatorId);
    const _stateCheck: CombatPlannerState = ice;
    expect(_stateCheck.version).toBe(10);
  });
});
