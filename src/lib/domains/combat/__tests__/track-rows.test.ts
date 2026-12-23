import { describe, expect, it } from "vitest";
import type { CueInstructionReport, CueSectionReport } from "#lib/domains/combat/api.gen";
import { buildTrackRows } from "../../../../routes/combat/track/track-rows";

function mkCue(
  programIndex: number,
  pressElapsedMs: number,
  releaseElapsedMs: number,
  section: CueInstructionReport["section"],
  loopRound: number,
  totalDamage = 10_000,
): CueInstructionReport {
  return {
    programIndex,
    pressNumber: programIndex + 1,
    slot: 0,
    operatorId: "chr_0036_jsspsi",
    action: "combo",
    formId: "combo",
    actionKey: "combo",
    iconKind: "combo",
    cueHintKey: "high_mult_followup",
    visualTag: "",
    section,
    loopRound,
    isOffField: true,
    isTailAdjustment: false,
    pressElapsedMs,
    releaseElapsedMs,
    pressCombatMs: pressElapsedMs,
    releaseCombatMs: releaseElapsedMs,
    cinematicMs: 0,
    spBefore: 100,
    spAfter: 100,
    spCost: 0,
    spDelta: 0,
    ultPctAfter: [0, 0, 0, 0],
    directDamage: totalDamage,
    reactionDamage: 0,
    followUpDamage: 0,
    totalDamage,
    cumulativeDamage: totalDamage,
    slackMs: 5000,
    enemyBadges: [],
    coveredBuffs: [],
  };
}

describe("buildTrackRows", () => {
  it("clamps charge round end times so long animation tails never overlap the next round or burst", () => {
    const cues = [
      mkCue(0, 0, 920, "charge_loop", 1, 20_000),
      mkCue(1, 7_270, 11_200, "charge_loop", 1, 15_000),
      mkCue(2, 10_470, 10_850, "charge_loop", 2, 10_000),
      // Animation spans across burst Ult cutscenes (release 22.86s > burst start 20.15s)
      mkCue(3, 19_520, 22_860, "charge_loop", 2, 30_000),
      mkCue(4, 20_150, 29_900, "burst_payoff", 0, 180_000),
    ];
    const cueMap = new Map(cues.map((c) => [c.programIndex, c]));
    const sections: CueSectionReport[] = [
      {
        key: "charge_0",
        kind: "charge_loop",
        repeatCount: 2,
        hasTailVariation: true,
        startElapsedMs: 0,
        endElapsedMs: 20_150,
        startCombatMs: 0,
        endCombatMs: 19_520,
        totalDamage: 75_000,
        templateProgramIndices: [0, 1],
        roundProgramIndices: [
          [0, 1],
          [2, 3],
        ],
      },
      {
        key: "burst_1",
        kind: "burst_payoff",
        repeatCount: 1,
        hasTailVariation: false,
        startElapsedMs: 20_150,
        endElapsedMs: 29_900,
        startCombatMs: 19_520,
        endCombatMs: 24_500,
        totalDamage: 180_000,
        templateProgramIndices: [4],
        roundProgramIndices: [[4]],
      },
    ];

    const rows = buildTrackRows(sections, cueMap, {}, "test:standard");
    expect(rows).toHaveLength(3);
    expect(rows[0]!.startElapsedMs).toBe(0);
    expect(rows[0]!.endElapsedMs).toBe(10_470);
    expect(rows[1]!.startElapsedMs).toBe(10_470);
    expect(rows[1]!.endElapsedMs).toBe(20_150);
    expect(rows[2]!.startElapsedMs).toBe(20_150);
    expect(rows[2]!.endElapsedMs).toBe(29_900);

    for (let i = 0; i + 1 < rows.length; i += 1) {
      expect(rows[i]!.endElapsedMs).toBeLessThanOrEqual(rows[i + 1]!.startElapsedMs);
    }
  });
});
