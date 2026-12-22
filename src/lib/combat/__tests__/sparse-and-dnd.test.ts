import { describe, expect, it } from "vitest";
import {
  applyCueTrackDrop,
  buildCombatSolveV2Request,
  buildOperatorPaletteMoves,
  computeCombatPanelsSync,
  createOperatorLoadout,
  formatProgramBlueprint,
  interpolatePlaybackFrame,
  parseRotationText,
  resolvePlaybackWindow,
  solveCombatV2Sync,
  type CombatPlannerState,
  type ProgramInstruction,
} from "../index";
import { stateForPreset } from "./test-helpers";

describe("sparse squads, derived DnD, resistance curve, and blueprint round-trip", () => {
  it("handles sparse squads, derived move round-trip/DnD, 1-based playback stages, and 6-grade res curve", () => {
    const ice = stateForPreset("cryst_jsspsi_lastrite");
    const emptySlot = { ...ice.squad[1], operatorId: "" as const, operatorName: "", weaponId: "" };
    const sparseState: CombatPlannerState = {
      ...ice,
      gearScope: "weapons_and_equips",
      pinnedMainControl: "别礼",
      squad: [ice.squad[0], emptySlot, ice.squad[1], ice.squad[2]],
    };
    const sparsePanels = computeCombatPanelsSync(sparseState.squad);
    expect(sparsePanels.ok).toBe(true);
    expect(sparsePanels.paletteBySlot?.length).toBe(3);
    const siPal = sparsePanels.paletteBySlot!.find((p) => p.operatorName === "祀")!;
    expect(siPal.hasDamagePool).toBe(true);
    const siMoves = buildOperatorPaletteMoves(
      "祀",
      true,
      sparseState.squad.map((s) => s.operatorName),
      siPal
    );
    expect(siMoves.some((m) => m.formId === "si_ink_open")).toBe(true);
    expect(siMoves.some((m) => m.formId === "si_ink_close")).toBe(true);
    expect(siMoves.some((m) => m.action === "plunge")).toBe(true);

    const sparseSolve = solveCombatV2Sync(buildCombatSolveV2Request(sparseState));
    expect(sparseSolve.ok, sparseSolve.error).toBe(true);
    const spStd = sparseSolve.tiers[1];
    expect(spStd.mainControlSlot).toBe(2);
    expect(spStd.resistanceCurve.map((r) => r.grade)).toEqual([
      "弱点",
      "D级",
      "C级",
      "B级",
      "A级",
      "S级",
    ]);
    expect(spStd.chargeBySlot.find((c) => c.operatorName === "别礼")?.acceptsSpConvert).toBe(false);

    const parsedSparse = parseRotationText(
      "充能第 1 轮: 祀战技 > 别礼战技 > 汤汤战技",
      sparseState.squad,
      "别礼"
    );
    expect(parsedSparse.program[1].operatorName).toBe("别礼");
    expect(parsedSparse.program[1].slot).toBe(2);

    const derivedSquad = [
      createOperatorLoadout("祀"),
      createOperatorLoadout("梨诺"),
      createOperatorLoadout("卡缪"),
      createOperatorLoadout("明河"),
    ] as const;
    const sampleDerived: ProgramInstruction[] = [
      { id: "d1", slot: 0, operatorName: "祀", action: "battle", formId: "si_ink_open", cue: "on_ready", cueValue: 0, section: "burst_payoff", loopRound: 0 },
      { id: "d2", slot: 0, operatorName: "祀", action: "battle", formId: "si_ink_close", cue: "on_ready", cueValue: 0, section: "burst_payoff", loopRound: 0 },
      { id: "d3", slot: 1, operatorName: "梨诺", action: "battle", formId: "liino_cancel", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 0 },
      { id: "d4", slot: 2, operatorName: "卡缪", action: "battle", formId: "camille_hunt", cue: "on_ready", cueValue: 0, section: "burst_payoff", loopRound: 0 },
      { id: "d5", slot: 3, operatorName: "明河", action: "battle", formId: "argent_flow_benting", cue: "on_ready", cueValue: 0, section: "burst_payoff", loopRound: 0 },
    ];
    const bp = formatProgramBlueprint(sampleDerived, derivedSquad, "祀", "sustained");
    expect(bp).toMatchSnapshot("derived-moves-blueprint");
    expect(parseRotationText(bp, derivedSquad, "祀").program.map((p) => p.formId)).toEqual([
      "si_ink_open",
      "si_ink_close",
      "liino_cancel",
      "camille_hunt",
      "argent_flow_benting",
    ]);

    const dropped = applyCueTrackDrop(
      sampleDerived,
      derivedSquad,
      "祀",
      { channel: "combat-step", mode: "new", operatorName: "卡缪", kind: "battle_skill", action: "battle", formId: "camille_hunt" },
      { anchorProgramIndex: 0, position: "after", section: "burst_payoff", loopRound: 0 }
    );
    expect(dropped?.program[1].formId).toBe("camille_hunt");

    const win = resolvePlaybackWindow(spStd);
    const firstChain = spStd.multiLane.controllerChains[0]!;
    expect(firstChain.stageIndex).toBe(1);
    const frameEarly = interpolatePlaybackFrame(
      spStd,
      win,
      sparseState.squad,
      spStd.mainControlOperator,
      (firstChain.startElapsedMs + 400) / 1000
    );
    expect(frameEarly.recentKeys.find((k) => k.id.startsWith("ch-"))?.actionTag).toBe("A1");

    const gapChain = spStd.multiLane.controllerChains.find((c) => {
      const midS = (c.startElapsedMs + c.endElapsedMs) / 2000;
      return !win.steps.some((st) => midS >= st.timeStart && midS <= st.timeEnd);
    });
    if (gapChain) {
      const gapFrame = interpolatePlaybackFrame(
        spStd,
        win,
        sparseState.squad,
        spStd.mainControlOperator,
        (gapChain.startElapsedMs + gapChain.endElapsedMs) / 2000
      );
      expect(gapFrame.activeBeat?.segmentNumber).toBe(gapChain.stageIndex);
    }
    expect(spStd.multiLane.controllerChains.every((c) => c.stageIndex >= 1 && c.stageIndex <= c.totalStages)).toBe(true);
  });
});
