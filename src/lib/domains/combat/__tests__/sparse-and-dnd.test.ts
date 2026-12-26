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
  resolveActiveControllerAtCursor,
} from "#lib/domains/combat/timeline-editor";
import type { CombatPlannerState } from "#lib/domains/combat/types";
import { OPERATOR_ID } from "#lib/domains/operators/operators.gen";
import { resolveOrbGhostColors } from "#lib/utils/dnd.svelte";
import {
  makeCueReport,
  makeEmptyEnemySnap,
  makeHudKeyframe,
  makeSyntheticSolution,
  stateForPreset,
} from "./test-helpers";

describe("rotation-io, timeline-editor DnD, and playback interpolation (pure TS)", () => {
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

    // Drag ghost orb colors distinguish switch_controller (gold) and special derived forms (orange)
    expect(resolveOrbGhostColors("switch_controller")).toEqual({
      bg: "#242119",
      border: "#e5b800",
    });
    expect(resolveOrbGhostColors("battle", "purrchena_headbutt")).toEqual({
      bg: "#271f1b",
      border: "#c7672c",
    });
    expect(resolveOrbGhostColors("battle", "argent_flow_benting")).toEqual({
      bg: "#271f1b",
      border: "#c7672c",
    });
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
    expect(_stateCheck.version).toBe(10);
  });

  it("builds playback windows and interpolates active steps, gap chains, SP, and enemy snapshots", () => {
    const ice = stateForPreset("cryst_si_last_rite");
    const resolved = resolveSquadLoadout(ice.squad, null);
    const [op0, op1] = resolved;

    const synthetic = makeSyntheticSolution(resolved, {
      elapsedMs: 12_000,
      combatMs: 10_000,
      cues: [
        makeCueReport({
          programIndex: 0,
          slot: 0,
          operatorId: op0.operatorId,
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
            operatorId: op0.operatorId,
            stageIndex: 1,
            totalStages: 4,
            isFinalStrike: false,
            isEnhancedForm: false,
            isFinisher: false,
            isAerial: false,
            startElapsedMs: 0,
            endElapsedMs: 1200,
            hitElapsedMs: 600,
            hitCombatMs: 600,
            damage: 8_000,
          },
          {
            slot: 0,
            operatorId: op0.operatorId,
            stageIndex: 2,
            totalStages: 4,
            isFinalStrike: false,
            isEnhancedForm: false,
            isFinisher: false,
            isAerial: false,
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
            operatorId: op0.operatorId,
            programIndex: 0,
            hitKey: "battle",
            element: "Cryst",
            damage: 45_000,
            isAnchorHit: true,
            isFinalStrike: false,
            isReaction: false,
            isFixedTrueDmg: false,
            activeCoverages: ["last_rite_cryst_vuln"],
            missedCoverages: [],
          },
        ],
        buffSpans: [
          {
            key: "vuln",
            buffKey: "last_rite_cryst_vuln",
            elemFilter: { exact: "Cryst" },
            target: "enemy",
            damageWindowEnd: "expiry",
            category: "vuln",
            scope: "enemy",
            stat: "vuln",
            ownerSlot: 1,
            element: "Cryst",
            value: 0.2,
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
        controllerSpans: [],
        stanceSpans: [],
      },
    });

    const win = buildPlaybackWindow(synthetic, resolved);
    expect(win.endSec).toBe(12);
    expect(win.steps).toHaveLength(2);
    expect(win.rounds).toHaveLength(2);
    expect(win.rounds[0].label).toBe("充能");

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
    expect(stepFrame.enemyVisual.vulnLabels).toEqual(["噬冬寒冷脆弱 +20%"]);

    // During gap chain 2 (between step 0 and step 1)
    const gapFrame = interpolatePlaybackFrame(synthetic, win, resolved, op0.operatorId, 4.6);
    expect(gapFrame.activeStep).toBeNull();
    expect(gapFrame.activeBeat?.segmentNumber).toBe(2);
    expect(gapFrame.enemyVisual.isFrozen).toBe(true);
    expect(gapFrame.enemyVisual.inflictStacks).toBe(3);
  });
});
