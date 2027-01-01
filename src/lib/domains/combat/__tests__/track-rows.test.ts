import { describe, expect, it } from "vitest";
import type { CueSectionReport } from "#lib/domains/combat/api.gen";
import { buildCombatReplayRequest, buildCombatSolveQuery } from "#lib/domains/combat/state";
import { replayCombatSync, stateForPreset } from "./test-helpers";
import { buildCueDisplayRows, buildTrackRows } from "../../../../routes/combat/track/track-rows";

describe("buildTrackRows", () => {
  it("flattens a varied charge loop and keeps each section's exact damage and time", () => {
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

    const rows = buildTrackRows(sections, "timed");
    expect(buildCueDisplayRows([sections[0]!], "timed")).toMatchObject([
      { title: "充能", indices: [0, 1, 2, 3] },
    ]);
    for (const opts of [{}, { forceExpandAll: true }, { selectedStepIndex: 3 }]) {
      expect(buildCueDisplayRows(sections, "timed", opts)).toEqual(
        rows.map((row) => ({ ...row, sectionKey: row.key })),
      );
    }
    expect(rows).toEqual([
      {
        key: "charge_0", title: "充能", rowKind: "charge", indices: [0, 1, 2, 3],
        startElapsedMs: 0, endElapsedMs: 20_150, startCombatMs: 0, endCombatMs: 19_520, totalDamage: 75_000,
      },
      {
        key: "burst_1", title: "爆发", rowKind: "burst", indices: [4],
        startElapsedMs: 20_150, endElapsedMs: 29_900, startCombatMs: 19_520, endCombatMs: 24_500, totalDamage: 180_000,
      },
    ]);
  });

  it("numbers burst phases across consecutive cycles", () => {
    const sections = (["charge_loop", "burst_payoff", "charge_loop", "burst_payoff"] as const)
      .map((kind, i): CueSectionReport => {
        const startElapsedMs = 3_000 * i;
        const endElapsedMs = startElapsedMs + 3_000;
        const programIndices = [i];
        return {
          key: `phase_${i}`, kind, repeatCount: 1, hasTailVariation: false,
          startElapsedMs, endElapsedMs, startCombatMs: startElapsedMs, endCombatMs: endElapsedMs,
          totalDamage: 10_000, templateProgramIndices: programIndices, roundProgramIndices: [programIndices],
          rounds: [{ roundIndex: 0, startElapsedMs, endElapsedMs, totalDamage: 10_000, programIndices }],
        };
      });
    expect(buildTrackRows(sections).map((r) => r.title)).toEqual(["充能", "爆发 1", "充能", "爆发 2"]);
  });

  it("conserves opener damage and the full tail of a repeated charge loop", () => {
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
    const rows = buildTrackRows([opener, loop], "sustained_loop");
    expect(rows).toHaveLength(2);
    expect(rows[0]).toMatchObject({ title: "起手", endElapsedMs: 170, totalDamage: 75 });
    expect(rows[1]).toMatchObject({
      title: "充能", startElapsedMs: 170, endElapsedMs: 45000, indices: [0, 1, 2, 3, 4],
    });
    expect(rows.reduce((sum, row) => sum + row.totalDamage, 0)).toBe(5085);
  });

  it.each([15, 30, 45, 60])("conserves opening and loop damage in a %is replay", (seconds) => {
    const state = stateForPreset("cryst_si_last_rite");
    state.scenario = "timed";
    state.timedSeconds = seconds;
    const members = buildCombatSolveQuery(state).teams[0]!.members;
    const squad = members.kind === "fixed" ? members.slots : [];
    const solution = replayCombatSync(buildCombatReplayRequest(state, {
      squad,
      program: Array.from({ length: 5 }, (_, i) => ({
        slot: 0, operatorId: squad[0].operatorId, action: "battle", section: "charge_loop",
        loopRound: i + 1, cue: "after_final_strike", cueValue: 0,
      })),
    })).report!;
    const rows = buildTrackRows(solution.sections, solution.cycleKind);
    expect(rows).toHaveLength(2);
    expect(rows[0].totalDamage).toBeGreaterThan(0);
    expect(rows[1]).toMatchObject({ title: "限时输出", indices: [0, 1, 2, 3, 4] });
    expect(rows.reduce((sum, row) => sum + row.totalDamage, 0)).toBe(solution.totalDamage);
    expect(rows[1].endElapsedMs).toBe(solution.elapsedMs);
  });

  it("keeps both Ultimate stages in the same timed output row", () => {
    const state = stateForPreset("cryst_si_last_rite");
    state.scenario = "timed";
    const members = buildCombatSolveQuery(state).teams[0]!.members;
    const squad = members.kind === "fixed" ? members.slots : [];
    const result = replayCombatSync(buildCombatReplayRequest(state, {
      squad,
      program: (["battle", "ultimate", "ultimate"] as const).map((action, i) => ({
        slot: 0, operatorId: squad[0].operatorId, action, formId: i === 2 ? "ult_p2" : undefined, section: "charge_loop",
        loopRound: i + 1, cue: "on_ready", cueValue: 0,
      })),
    }));
    const solution = result.report!;
    const rows = buildTrackRows(solution.sections, solution.cycleKind);
    expect(rows).toHaveLength(1);
    expect(rows[0]).toMatchObject({ title: "限时输出", indices: [0, 1, 2] });
    expect(rows.reduce((sum, r) => sum + r.totalDamage, 0)).toBe(solution.totalDamage);
    expect(rows.at(-1)?.endElapsedMs).toBe(solution.elapsedMs);
  });

  it.each([
    ["timed", "charge_loop", "限时输出"],
    ["timed", "burst_payoff", "限时输出"],
    ["sustained_loop", "charge_loop", "充能"],
  ] as const)("labels a %s rotation with one %s phase", (cycleKind, kind, title) => {
    const round = {
      roundIndex: 0, startElapsedMs: 0, endElapsedMs: 3000, totalDamage: 20_000,
      programIndices: [0, 1],
    };
    const section: CueSectionReport = {
      key: "phase", kind, repeatCount: 1, hasTailVariation: false,
      startElapsedMs: 0, startCombatMs: 0, endElapsedMs: 3000, endCombatMs: 3000,
      totalDamage: round.totalDamage, templateProgramIndices: round.programIndices,
      roundProgramIndices: [round.programIndices], rounds: [round],
    };
    const rows = buildTrackRows([section], cycleKind);
    expect(rows).toHaveLength(1);
    expect(rows[0]).toMatchObject({ title, rowKind: "charge", indices: [0, 1] });
  });

  it.each(["battle", "combo"] as const)("includes initial attacks before a delayed or blocked %s", (action) => {
    const state = stateForPreset("cryst_si_last_rite");
    state.scenario = "hot_burst";
    const members = buildCombatSolveQuery(state).teams[0]!.members;
    const squad = members.kind === "fixed" ? members.slots : [];
    const solution = replayCombatSync(buildCombatReplayRequest(state, {
      squad,
      program: [{
        slot: 0, operatorId: squad[0].operatorId, action, section: "burst_payoff", loopRound: 0,
        cue: action === "battle" ? "after_final_strike" : "on_ready", cueValue: 0,
      }],
    })).report!;
    const rows = buildTrackRows(solution.sections, solution.cycleKind);
    expect(rows[0].key).toBe("sec_opener");
    expect(rows[0].totalDamage).toBeGreaterThan(0);
    expect(rows.reduce((sum, r) => sum + r.totalDamage, 0)).toBe(solution.totalDamage);
  });
});
