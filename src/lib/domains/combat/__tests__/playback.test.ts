import { describe, expect, it } from "vitest";
import { resolveSquadLoadout } from "#lib/domains/combat/loadout";
import { computeLiveCombatMetrics, interpolatePlaybackFrame } from "#lib/domains/combat/playback/interpolator";
import { buildPlaybackWindow } from "#lib/domains/combat/playback/window";
import { makeCueReport, makeHudKeyframe, makeSyntheticSolution, stateForPreset } from "./test-helpers";

function setup() {
  const squad = resolveSquadLoadout(stateForPreset("cryst_si_last_rite").squad);
  const solution = makeSyntheticSolution(squad);
  const frameAt = (time: number) => interpolatePlaybackFrame(
    solution, buildPlaybackWindow(solution, squad), squad, squad[0].operatorId, time,
  );
  return { squad, solution, frameAt };
}

describe("combat playback", () => {
  it("uses one tap and no hold for an ultimate follow-up", () => {
    const { squad, solution, frameAt } = setup();
    solution.cues = [makeCueReport({
      programIndex: 0, slot: 1, operatorId: squad[1].operatorId,
      action: "ultimate", formId: "ult_p2", actionKey: "arcane_ult_p2",
      pressElapsedMs: 0, releaseElapsedMs: 1000,
    })];
    const frame = frameAt(0.1);
    expect(frame.operation?.beats.map((beat) => beat.motion)).toEqual(["ult_burst"]);
    expect(frame.recentKeys).toMatchObject([{ key: "2", actionTag: "二段" }]);
    expect(frame.ultHoldProgress).toBe(0);
  });

  it("tracks a takeover and the return to the original controller", () => {
    const { squad, solution, frameAt } = setup();
    solution.multiLane.hudKeyframes = [
      makeHudKeyframe(0), makeHudKeyframe(1000, { controllerSlot: 2 }), makeHudKeyframe(1500),
    ];
    solution.cues = [makeCueReport({ programIndex: 0, slot: 2, operatorId: squad[2].operatorId, action: "battle" })];
    expect(frameAt(0).liveMainControlOperatorId).toBe(squad[0].operatorId);
    expect(frameAt(1.1).liveMainControlOperatorId).toBe(squad[2].operatorId);
    expect(frameAt(1.1).operation?.isOnFieldMain).toBe(true);
    expect(frameAt(1.6).operation?.isOnFieldMain).toBe(false);
  });

  it.each([["combo", "combo"], ["ultimate", "ult"], ["ultimate", "ult_p2"], ["battle", "battle"]] as const)("keeps a blocked %s (%s) inspectable without a cast", (action, formId) => {
    const { squad, solution, frameAt } = setup();
    solution.cues = [makeCueReport({
      programIndex: 0, slot: 1, operatorId: squad[1].operatorId, action, formId,
      blockedReason: { kind: "horizon_exceeded" }, isOffField: true,
      pressElapsedMs: 0, releaseElapsedMs: 0,
    })];
    const frame = frameAt(0.35);
    expect(frame.activeStep?.blockedReason).toBeTruthy();
    expect(frame.activeStep?.isOffField).toBe(false);
    expect(frame.operation).toBeNull();
    expect(frame.activeBeat).toBeNull();
    expect(frame.ultHoldProgress).toBe(0);
    expect(frame.recentKeys).toEqual([]);
    expect(frame.litComboPrompts.some((p) => p.state === "firing")).toBe(false);
    expect(frameAt(1).recentKeys).toEqual([]);
  });

  it("keeps successful combo prompts and button numbers across a hold", () => {
    const { squad, solution, frameAt } = setup();
    const actor = { slot: 0, operatorId: squad[0].operatorId };
    solution.cues = [
      makeCueReport({ ...actor, action: "hold", pressNumber: null, programIndex: 0 }),
      makeCueReport({ ...actor, action: "combo", pressNumber: 1, programIndex: 1, pressElapsedMs: 2100, releaseElapsedMs: 2500 }),
    ];
    expect(frameAt(1.1).activeStep?.pressNumber).toBeNull();
    const combo = frameAt(2.2);
    expect(combo.activeStep?.pressNumber).toBe(1);
    expect(combo.litComboPrompts[0]?.state).toBe("firing");
    expect(combo.recentKeys.at(-1)?.category).toBe("combo");
  });

  it("uses only landed damage for the first 150 ms", () => {
    const { squad, solution } = setup();
    solution.multiLane.hits = [{
      slot: 0, operatorId: squad[0].operatorId, programIndex: null, elapsedMs: 100, combatMs: 100,
      hitKey: "attack_chain", damage: 150, element: "Physical", isAnchorHit: false,
      isFinalStrike: false, isReaction: false, isFixedTrueDmg: false, activeCoverages: [], missedCoverages: [],
    }];
    const dps = (ms: number) => computeLiveCombatMetrics(solution, ms / 1000, ms, solution.enemyHp).liveDps;
    expect([0, 50, 99, 100, 150].map(dps)).toEqual([0, 0, 0, 1500, 1000]);
  });

  it("respects pinnedStepIndex across same-timestamp steps and exposes prev/next steps in gaps", () => {
    const { squad, solution } = setup();
    solution.elapsedMs = 8000;
    solution.cues = [
      makeCueReport({ programIndex: 0, slot: 0, operatorId: squad[0].operatorId, action: "battle", pressElapsedMs: 500, releaseElapsedMs: 900 }),
      makeCueReport({ programIndex: 1, slot: 1, operatorId: squad[1].operatorId, action: "combo", pressElapsedMs: 1757, releaseElapsedMs: 1757, blockedReason: { kind: "missing_combo_prompt", trigger: "arts_inflict_applied" } }),
      makeCueReport({ programIndex: 2, slot: 2, operatorId: squad[2].operatorId, action: "battle", pressElapsedMs: 1757, releaseElapsedMs: 2200 }),
      makeCueReport({ programIndex: 3, slot: 3, operatorId: squad[3].operatorId, action: "battle", pressElapsedMs: 5000, releaseElapsedMs: 5600 }),
    ];
    const win = buildPlaybackWindow(solution, squad);

    // Without pinnedStepIndex at 1.757s, the later overlapping step 2 wins
    const unpinned = interpolatePlaybackFrame(solution, win, squad, squad[0].operatorId, 1.757);
    expect(unpinned.activeStep?.programIndex).toBe(2);

    // With pinnedStepIndex=1 at 1.757s, step 1 remains active with prev=0 and next=2
    const pinned = interpolatePlaybackFrame(solution, win, squad, squad[0].operatorId, 1.757, undefined, 1);
    expect(pinned.activeStep?.programIndex).toBe(1);
    expect(pinned.prevStep?.programIndex).toBe(0);
    expect(pinned.nextStep?.programIndex).toBe(2);

    // In the gap at 3.5s, activeStep is null while prev=2 and next=3 remain navigable
    const gap = interpolatePlaybackFrame(solution, win, squad, squad[0].operatorId, 3.5);
    expect(gap.activeStep).toBeNull();
    expect(gap.prevStep?.programIndex).toBe(2);
    expect(gap.nextStep?.programIndex).toBe(3);
  });

  it("expires a combo prompt between recorded keyframes", () => {
    const { squad, solution, frameAt } = setup();
    solution.multiLane.hudKeyframes = [
      makeHudKeyframe(500, {
        prompts: [{ slot: 1, operatorId: squad[1].operatorId, remainSec: 0.5, trigger: "arts_inflict_applied" }],
      }),
      makeHudKeyframe(1500),
    ];
    expect(frameAt(0.99).litComboPrompts).toHaveLength(1);
    expect(frameAt(1).litComboPrompts).toHaveLength(0);
  });

  it("uses null stepIndex for unscheduled lit combo prompts instead of falling back backwards", () => {
    const { squad, solution, frameAt } = setup();
    solution.cues = [
      makeCueReport({ programIndex: 0, slot: 0, operatorId: squad[0].operatorId, action: "battle", pressElapsedMs: 0, releaseElapsedMs: 600 }),
      makeCueReport({ programIndex: 1, slot: 1, operatorId: squad[1].operatorId, action: "combo", pressElapsedMs: 2500, releaseElapsedMs: 3100 }),
    ];
    solution.multiLane.hudKeyframes = [
      makeHudKeyframe(500, {
        prompts: [
          { slot: 2, operatorId: squad[2].operatorId, remainSec: 3.5, trigger: "arts_inflict_applied" },
          { slot: 1, operatorId: squad[1].operatorId, remainSec: 3.0, trigger: "arts_inflict_applied" },
        ],
      }),
    ];
    const frame = frameAt(1.0);
    const unscheduled = frame.litComboPrompts.find((p) => p.slot === 2);
    const scheduled = frame.litComboPrompts.find((p) => p.slot === 1);
    expect(unscheduled?.stepIndex).toBeNull();
    expect(scheduled?.stepIndex).toBe(1);
  });

  it("emits move tokens for switch_controller and aerial/finisher chain stage tokens", () => {
    const { squad, solution, frameAt } = setup();
    solution.cues = [
      makeCueReport({
        programIndex: 0,
        slot: 1,
        operatorId: squad[1].operatorId,
        action: "switch_controller",
        isOffField: false,
        pressElapsedMs: 400,
        releaseElapsedMs: 640,
      }),
    ];
    solution.multiLane.controllerChains = [
      {
        slot: 1,
        operatorId: squad[1].operatorId,
        stageIndex: 1,
        totalStages: 5,
        isFinalStrike: false,
        isEnhancedForm: false,
        isFinisher: false,
        isAerial: true,
        startElapsedMs: 800,
        endElapsedMs: 1100,
        hitElapsedMs: 950,
        hitCombatMs: 950,
        damage: 12_000,
      },
      {
        slot: 1,
        operatorId: squad[1].operatorId,
        stageIndex: 1,
        totalStages: 1,
        isFinalStrike: false,
        isEnhancedForm: false,
        isFinisher: true,
        isAerial: false,
        startElapsedMs: 1300,
        endElapsedMs: 2250,
        hitElapsedMs: 1800,
        hitCombatMs: 1800,
        damage: 35_000,
      },
    ];
    const switchFrame = frameAt(0.5);
    expect(switchFrame.operation?.isOnFieldMain).toBe(true);
    expect(switchFrame.activeBeat?.label).toBe("切主控");
    expect(switchFrame.activeBeat?.motion).toBe("controller_swap");
    expect(switchFrame.activeBeat?.subHitCount).toBe(0);
    expect(switchFrame.activeBeat?.damageWeight).toBe(0);

    const finisherFrame = frameAt(1.6);
    expect(finisherFrame.activeBeat?.label).toBe("失衡处决");
    expect(finisherFrame.recentKeys.map((k) => k.key)).toEqual(["切2", "空", "处"]);
  });

  it("routes off-field-owned pickup stage operation to the current active controller", () => {
    const squad = resolveSquadLoadout(stateForPreset("natural_kay_jet_offmeta").squad);
    const solution = makeSyntheticSolution(squad);
    // Slot 0 is active on-field controller while slot 1/2 owns the ground pickup item
    const pickupOwnerIdx = Math.min(2, squad.length - 1);
    solution.cues = [
      makeCueReport({
        programIndex: 0,
        slot: pickupOwnerIdx,
        operatorId: squad[pickupOwnerIdx].operatorId,
        action: "pickup",
        isOffField: false,
        controllerSlotAtPress: 0,
        controllerSlotAfter: 0,
        pressElapsedMs: 300,
        releaseElapsedMs: 1400,
      }),
    ];
    const win = buildPlaybackWindow(solution, squad);
    const frame = interpolatePlaybackFrame(solution, win, squad, squad[0].operatorId, 0.8);
    expect(frame.activeStep?.operatorId).toBe(squad[pickupOwnerIdx].operatorId);
    expect(frame.activeStep?.controllerOperatorId).toBe(squad[0].operatorId);
    expect(frame.operation?.operatorId).toBe(squad[0].operatorId);
    expect(frame.operation?.slotNumber).toBe(1);
    expect(frame.activeBeat?.motion).toBe("footwork_wait");
    expect(frame.activeBeat?.subHitCount).toBe(0);
  });
});
