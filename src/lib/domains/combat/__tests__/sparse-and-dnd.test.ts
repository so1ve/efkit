import { describe, expect, it } from "vitest";
import type { OperatorPaletteReport, ProgramInstruction } from "#lib/domains/combat/api.gen";
import {
  createSlotUserInput,
  resolveSquadLoadout,
  toPlainSlotLoadoutInput,
} from "#lib/domains/combat/loadout";
import { interpolatePlaybackFrame } from "#lib/domains/combat/playback/interpolator";
import { buildPlaybackWindow } from "#lib/domains/combat/playback/window";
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
} from "#lib/domains/combat/timeline-editor";
import type { CombatPlannerState } from "#lib/domains/combat/types";
import { OPERATOR_ID, OPERATOR_META } from "#lib/domains/operators/operators.gen";
import {
  makeCueReport,
  makeEmptyEnemySnap,
  makeHudKeyframe,
  makeSyntheticSolution,
  stateForPreset,
} from "./test-helpers";

describe("rotation-io, timeline-editor DnD, and playback interpolation (pure TS)", () => {
  it("filters palette moves by main-control gating and supports derived move round-trip", () => {
    const siName = OPERATOR_META[OPERATOR_ID.si].name;
    const liinoName = OPERATOR_META[OPERATOR_ID.liino].name;
    const camilleName = OPERATOR_META[OPERATOR_ID.camille].name;
    const argentName = OPERATOR_META[OPERATOR_ID.argent_flow].name;

    const siPalette: OperatorPaletteReport = {
      slot: 0,
      operatorId: OPERATOR_ID.si,
      operatorName: siName,
      hasDamagePool: true,
      hasPlungeField: false,
      moves: [
        { action: "battle", formId: "si_ink_open", label: "开墨战技", needsMainControl: false },
        { action: "battle", formId: "si_ink_close", label: "收墨战技", needsMainControl: false },
        { action: "plunge", label: "下落攻击", needsMainControl: true },
      ],
    };
    const mainMoves = buildOperatorPaletteMoves(true, siPalette);
    const offFieldMoves = buildOperatorPaletteMoves(false, siPalette);
    expect(mainMoves.some((m) => m.action === "plunge")).toBe(true);
    expect(offFieldMoves.some((m) => m.action === "plunge")).toBe(false);
    expect(mainMoves.some((m) => m.formId === "si_ink_open")).toBe(true);
    expect(mainMoves.some((m) => m.formId === "si_ink_close")).toBe(true);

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
  });

  it("applies timeline-editor drag/drop, insert, move, duplicate, patch, and delete cleanly", () => {
    const ice = stateForPreset("cryst_si_last_rite");
    const resolved = resolveSquadLoadout(ice.squad, null);
    const [op0, op1] = resolved;
    const op0Name = OPERATOR_META[op0.operatorId].name;
    const op1Name = OPERATOR_META[op1.operatorId].name;
    const baseProgram: ProgramInstruction[] = [
      { slot: 0, operatorId: op0.operatorId, operatorName: op0Name, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 0 },
      { slot: 1, operatorId: op1.operatorId, operatorName: op1Name, action: "combo", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 0 },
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
    expect(_stateCheck.version).toBe(10);
  });

  it("builds playback windows and interpolates active steps, gap chains, SP, and enemy snapshots", () => {
    const ice = stateForPreset("cryst_si_last_rite");
    const resolved = resolveSquadLoadout(ice.squad, null);
    const [op0, op1] = resolved;
    const op0Name = OPERATOR_META[op0.operatorId].name;
    const op1Name = OPERATOR_META[op1.operatorId].name;

    const synthetic = makeSyntheticSolution(resolved, {
      elapsedMs: 12_000,
      combatMs: 10_000,
      cues: [
        makeCueReport({
          programIndex: 0,
          slot: 0,
          operatorId: op0.operatorId,
          operatorName: op0Name,
          action: "battle",
          pressElapsedMs: 2500,
          releaseElapsedMs: 3500,
          pressCombatMs: 2500,
          releaseCombatMs: 3500,
          spBefore: 220,
          spAfter: 120,
          totalDamage: 45_000,
          cumulativeDamage: 45_000,
        }),
        makeCueReport({
          programIndex: 1,
          slot: 1,
          operatorId: op1.operatorId,
          operatorName: op1Name,
          action: "ultimate",
          section: "burst_payoff",
          pressElapsedMs: 6500,
          releaseElapsedMs: 8500,
          pressCombatMs: 6500,
          releaseCombatMs: 7000,
          cinematicMs: 1500,
          spBefore: 160,
          spAfter: 160,
          spCost: 0,
          totalDamage: 120_000,
          cumulativeDamage: 165_000,
        }),
      ],
      multiLane: {
        totalElapsedMs: 12_000,
        totalCombatMs: 10_000,
        controllerChains: [
          {
            slot: 0,
            operatorName: op0Name,
            stageIndex: 1,
            totalStages: 4,
            isFinalStrike: false,
            isEnhancedForm: false,
            startElapsedMs: 0,
            endElapsedMs: 1200,
            hitElapsedMs: 600,
            hitCombatMs: 600,
            damage: 8_000,
          },
          {
            slot: 0,
            operatorName: op0Name,
            stageIndex: 2,
            totalStages: 4,
            isFinalStrike: false,
            isEnhancedForm: false,
            startElapsedMs: 4000,
            endElapsedMs: 5200,
            hitElapsedMs: 4600,
            hitCombatMs: 4600,
            damage: 10_000,
          },
        ],
        actorSpans: [],
        cinematicSpans: [],
        hits: [
          {
            elapsedMs: 3100,
            combatMs: 3100,
            slot: 0,
            operatorName: op0Name,
            programIndex: 0,
            label: "战技命中",
            element: "Cryst",
            damage: 45_000,
            isAnchorHit: true,
            isReaction: false,
            isFixedTrueDmg: false,
            activeCoverages: ["寒冷脆弱"],
            missedCoverages: [],
          },
        ],
        buffSpans: [
          {
            key: "vuln",
            label: "寒冷脆弱",
            category: "vuln",
            scope: "enemy",
            ownerSlot: 1,
            element: "Cryst",
            valueLabel: "+20%",
            startElapsedMs: 2500,
            endElapsedMs: 10_000,
            startCombatMs: 2500,
            endCombatMs: 9000,
          },
        ],
        hudKeyframes: [
          makeHudKeyframe(0, {
            sp: 200,
            ultEnergy: [20, 40, 30, 50],
            enemy: makeEmptyEnemySnap({ inflictElem: "Cryst", inflictStacks: 1 }),
          }),
          makeHudKeyframe(3500, {
            sp: 120,
            ultEnergy: [40, 80, 60, 70],
            enemy: makeEmptyEnemySnap({ inflictElem: "Cryst", inflictStacks: 3, frozenRemainSec: 4 }),
          }),
        ],
      },
    });

    const win = buildPlaybackWindow(synthetic, resolved);
    expect(win.endSec).toBe(12);
    expect(win.steps).toHaveLength(2);
    expect(win.rounds).toHaveLength(2);

    // During chain 1 (gap before step 0)
    const earlyFrame = interpolatePlaybackFrame(synthetic, win, resolved, op0.operatorId, 0.5);
    expect(earlyFrame.activeStep).toBeNull();
    expect(earlyFrame.activeBeat?.segmentNumber).toBe(1);
    expect(earlyFrame.recentKeys.some((k) => k.category === "attack" && k.actionTag === "A1")).toBe(true);

    // During active step 0
    const stepFrame = interpolatePlaybackFrame(synthetic, win, resolved, op0.operatorId, 3.0);
    expect(stepFrame.activeStep?.programIndex).toBe(0);
    expect(stepFrame.liveSp).toBeGreaterThanOrEqual(0);
    expect(stepFrame.liveSp).toBeLessThanOrEqual(300);

    // During gap chain 2 (between step 0 and step 1)
    const gapFrame = interpolatePlaybackFrame(synthetic, win, resolved, op0.operatorId, 4.6);
    expect(gapFrame.activeStep).toBeNull();
    expect(gapFrame.activeBeat?.segmentNumber).toBe(2);
    expect(gapFrame.enemyVisual.isFrozen).toBe(true);
    expect(gapFrame.enemyVisual.inflictStacks).toBe(3);
    expect(gapFrame.liveCumulativeDamage).toBeGreaterThan(0);
  });
});
