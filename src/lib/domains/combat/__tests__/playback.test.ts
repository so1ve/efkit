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

  it.each(["combo", "ultimate", "ultimate_p2", "battle"] as const)("keeps a blocked %s inspectable without a cast", (action) => {
    const { squad, solution, frameAt } = setup();
    solution.cues = [makeCueReport({
      programIndex: 0, slot: 1, operatorId: squad[1].operatorId, action,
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
});
