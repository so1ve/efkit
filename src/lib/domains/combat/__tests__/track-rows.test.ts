import { describe, expect, it } from "vitest";
import type { CueInstructionReport, CueSectionReport } from "#lib/domains/combat/api.gen";
import { replayCombatSync } from "#lib/domains/combat/client";
import { buildCombatReplayRequest, buildCombatSolveRequest } from "#lib/domains/combat/state";
import { makeCueReport, stateForPreset } from "./test-helpers";
import { buildTrackRows } from "../../../../routes/combat/track/track-rows";

function mkCue(
  programIndex: number,
  pressElapsedMs: number,
  releaseElapsedMs: number,
  section: CueInstructionReport["section"],
  loopRound: number,
  totalDamage = 10_000,
): CueInstructionReport {
  return makeCueReport({
    programIndex, slot: 0, operatorId: "chr_0036_jsspsi", action: "combo", section, loopRound,
    pressElapsedMs, releaseElapsedMs, pressCombatMs: pressElapsedMs, releaseCombatMs: releaseElapsedMs,
    isOffField: true, totalDamage,
  });
}

describe("buildTrackRows", () => {
  it("uses the hit windows even when an off-field cast spans the next round or burst", () => {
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
        rounds: [
          { roundIndex: 0, startElapsedMs: 0, endElapsedMs: 10_470, totalDamage: 32_000, programIndices: [0, 1] },
          { roundIndex: 1, startElapsedMs: 10_470, endElapsedMs: 20_150, totalDamage: 43_000, programIndices: [2, 3] },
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
        rounds: [
          { roundIndex: 0, startElapsedMs: 20_150, endElapsedMs: 29_900, totalDamage: 180_000, programIndices: [4] },
        ],
      },
    ];

    const rows = buildTrackRows(sections, cueMap, {}, "test:standard");
    expect(rows.map((r) => r.totalDamage)).toEqual([32_000, 43_000, 180_000]);
    expect(rows.reduce((sum, r) => sum + r.totalDamage, 0)).toBe(255_000);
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

  it("conserves opener damage and the full tail for collapsed, expanded and multi-lane rounds", () => {
    const opener: CueSectionReport = {
      key: "sec_opener", kind: "opener", repeatCount: 1, hasTailVariation: false,
      startElapsedMs: 0, startCombatMs: 0, endElapsedMs: 170, endCombatMs: 170, totalDamage: 75,
      templateProgramIndices: [], roundProgramIndices: [[]],
      rounds: [{ roundIndex: 0, startElapsedMs: 0, endElapsedMs: 170, totalDamage: 75, programIndices: [] }],
    };
    const rounds = Array.from({ length: 5 }, (_, i) => ({
      roundIndex: i, startElapsedMs: 170 + i * 5000,
      endElapsedMs: i === 4 ? 45000 : 170 + (i + 1) * 5000,
      totalDamage: 1000 + i, programIndices: [i],
    }));
    const loop: CueSectionReport = {
      key: "loop", kind: "charge_loop", repeatCount: 5, hasTailVariation: false,
      startElapsedMs: 170, startCombatMs: 170, endElapsedMs: 45000, endCombatMs: 45000,
      totalDamage: 5010, templateProgramIndices: [0], roundProgramIndices: rounds.map((r) => r.programIndices),
      rounds,
    };
    const cues = new Map(rounds.map((r, i) => [
      i, mkCue(i, r.startElapsedMs, r.startElapsedMs + 500, "charge_loop", i + 1),
    ]));
    const solution = { sections: [opener, loop], totalDamage: 5085 };
    const collapsed = buildTrackRows(solution.sections, cues, {}, "auto");
    const expanded = buildTrackRows(solution.sections, cues, { "auto:loop": true }, "auto");
    const bands = buildTrackRows(solution.sections, cues);
    expect(collapsed).toHaveLength(2);
    expect(expanded).toHaveLength(6);
    expect(bands.map((r) => r.totalDamage)).toEqual([75, 1000, 1001, 1002, 1003, 1004]);
    for (const rows of [collapsed, expanded, bands]) {
      expect(rows[0]).toMatchObject({ key: "sec_opener", endElapsedMs: 170, totalDamage: 75 });
      expect(rows.at(-1)?.endElapsedMs).toBe(45000);
      expect(rows.reduce((sum, row) => sum + row.totalDamage, 0)).toBe(solution.totalDamage);
    }
  });

  it.each([15, 30, 45, 60])("conserves opening and loop damage in a %is replay", (seconds) => {
    const state = stateForPreset("cryst_si_last_rite");
    state.scenario = "timed";
    state.timedSeconds = seconds;
    const squad = buildCombatSolveRequest(state).squad;
    const solution = replayCombatSync(buildCombatReplayRequest(state, {
      squad,
      program: Array.from({ length: 5 }, (_, i) => ({
        slot: 0, operatorId: squad[0].operatorId, action: "battle", section: "charge_loop",
        loopRound: i + 1, cue: "after_final_strike", cueValue: 0,
      })),
    })).report!;
    const cues = new Map(solution.cues.map((c) => [c.programIndex, c]));
    const collapsed = buildTrackRows(solution.sections, cues, {});
    const expanded = buildTrackRows(solution.sections, cues);
    expect(collapsed[0].totalDamage).toBeGreaterThan(0);
    expect(collapsed).toHaveLength(2);
    expect(expanded).toHaveLength(6);
    for (const rows of [collapsed, expanded]) {
      expect(rows.reduce((sum, row) => sum + row.totalDamage, 0)).toBe(solution.totalDamage);
      expect(rows.at(-1)?.endElapsedMs).toBe(solution.elapsedMs);
    }
  });

  it("uses neutral timed round titles for either ultimate stage", () => {
    const state = stateForPreset("cryst_si_last_rite");
    state.scenario = "timed";
    const squad = buildCombatSolveRequest(state).squad;
    const result = replayCombatSync(buildCombatReplayRequest(state, {
      squad,
      program: (["battle", "ultimate", "ultimate_p2"] as const).map((action, i) => ({
        slot: 0, operatorId: squad[0].operatorId, action, section: "charge_loop",
        loopRound: i + 1, cue: "on_ready", cueValue: 0,
      })),
    }));
    const solution = result.report!;
    const rows = buildTrackRows(solution.sections, new Map(solution.cues.map((c) => [c.programIndex, c])));
    expect(rows.map((r) => r.title)).toEqual(["充能第 1 轮", "第 2 轮", "第 3 轮"]);
    expect(rows.reduce((sum, r) => sum + r.totalDamage, 0)).toBe(solution.totalDamage);
    expect(rows.at(-1)?.endElapsedMs).toBe(solution.elapsedMs);
  });

  it.each(["battle", "combo"] as const)("includes initial attacks before a delayed or blocked %s", (action) => {
    const state = stateForPreset("cryst_si_last_rite");
    state.scenario = "hot_burst";
    const squad = buildCombatSolveRequest(state).squad;
    const solution = replayCombatSync(buildCombatReplayRequest(state, {
      squad,
      program: [{
        slot: 0, operatorId: squad[0].operatorId, action, section: "burst_payoff", loopRound: 0,
        cue: action === "battle" ? "after_final_strike" : "on_ready", cueValue: 0,
      }],
    })).report!;
    const rows = buildTrackRows(solution.sections, new Map(solution.cues.map((c) => [c.programIndex, c])));
    expect(rows[0].key).toBe("sec_opener");
    expect(rows[0].totalDamage).toBeGreaterThan(0);
    expect(rows.reduce((sum, r) => sum + r.totalDamage, 0)).toBe(solution.totalDamage);
  });
});
