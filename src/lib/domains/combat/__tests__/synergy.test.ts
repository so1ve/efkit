import { describe, expect, it } from "vitest";
import {
  analyzeSquadSynergy,
  buildCombatSolveRequest,
  resolveSquadLoadout,
  scoreSquadSynergy,
  solveCombatSync,
  SYNERGY_SCORE_MODEL,
  type SquadSynergyFacts,
} from "#lib/domains/combat";
import { stateForPreset } from "./test-helpers";

function makeBaseFacts(overrides: Partial<SquadSynergyFacts> = {}): SquadSynergyFacts {
  return {
    edges: [],
    unmetTriggers: [],
    buffCoverage: [],
    operatorLoops: [],
    activeNonIdleSlots: 4,
    totalSlots: 4,
    eligibleComboSlots: 4,
    triggeredEligibleSlots: 4,
    activeUnmetCount: 0,
    distinctCrossPairs: 4,
    crossTeamComboCasts: 10,
    totalComboCasts: 12,
    uptimeWeightedBuffs: 5.5,
    contributingSlotCount: 4,
    reactionAndTrueShare: 0.18,
    errorIssueCount: 0,
    battleInflictElems: ["Cryst"],
    battleInflictElemCount: 1,
    activeSpRecovery: 220,
    spConsumed: 700,
    spOverflow: 0,
    castsPer10s: 5.2,
    slotsWithUlt: 4,
    totalUlts: 4,
    chargeDeficits: 0,
    chargeTights: 0,
    deficitChargeRows: [],
    slot0OperatorName: null,
    nonInfoIssues: [],
    ...overrides,
  };
}

describe("declarative squad synergy scoring model", () => {
  it("scores mature full-participation squads high with zero penalties", () => {
    const mature = scoreSquadSynergy(makeBaseFacts(), SYNERGY_SCORE_MODEL);
    expect(mature.baseScore).toBeGreaterThanOrEqual(85);
    expect(mature.compatibilityScore).toBe(mature.baseScore);
    expect(mature.penalties).toEqual([]);
    expect(mature.verdictTone).toBe("ok");
  });

  it("applies continuous monotonic integrity scaling across degraded archetypes", () => {
    const mature = scoreSquadSynergy(makeBaseFacts());
    const tightCharge = scoreSquadSynergy(makeBaseFacts({ chargeTights: 1 }));
    const oneUnmet = scoreSquadSynergy(
      makeBaseFacts({ activeUnmetCount: 1, triggeredEligibleSlots: 3 }),
    );
    const twoUnmet = scoreSquadSynergy(
      makeBaseFacts({ activeUnmetCount: 2, triggeredEligibleSlots: 2 }),
    );
    const chargeDeficit = scoreSquadSynergy(makeBaseFacts({ chargeDeficits: 1 }));
    const oneIdle = scoreSquadSynergy(
      makeBaseFacts({
        activeNonIdleSlots: 3,
        contributingSlotCount: 3,
        slotsWithUlt: 3,
      }),
    );
    const twoIdle = scoreSquadSynergy(
      makeBaseFacts({
        activeNonIdleSlots: 2,
        contributingSlotCount: 2,
        slotsWithUlt: 2,
      }),
    );
    const brokenErrors = scoreSquadSynergy(
      makeBaseFacts({
        activeNonIdleSlots: 3,
        errorIssueCount: 2,
        activeUnmetCount: 1,
      }),
    );

    expect(mature.compatibilityScore).toBeGreaterThanOrEqual(tightCharge.compatibilityScore);
    expect(mature.compatibilityScore).toBeGreaterThan(oneUnmet.compatibilityScore);
    expect(oneUnmet.compatibilityScore).toBeGreaterThan(twoUnmet.compatibilityScore);
    expect(mature.compatibilityScore).toBeGreaterThan(chargeDeficit.compatibilityScore);
    expect(mature.compatibilityScore).toBeGreaterThan(oneIdle.compatibilityScore);
    expect(oneIdle.compatibilityScore).toBeGreaterThan(twoIdle.compatibilityScore);
    expect(oneIdle.compatibilityScore).toBeGreaterThan(brokenErrors.compatibilityScore);

    expect(oneIdle.penalties.some((p) => Math.abs(p.factor - 0.75) < 1e-6)).toBe(true);
    expect(twoIdle.penalties.some((p) => Math.abs(p.factor - 0.5) < 1e-6)).toBe(true);
    expect(oneUnmet.penalties.length).toBeGreaterThan(0);
    expect(chargeDeficit.penalties.length).toBeGreaterThan(0);
  });

  it("extracts team/enemy scoped buffs cleanly on real engine solve", () => {
    const st = stateForPreset("cryst_si_last_rite");
    const res = solveCombatSync(buildCombatSolveRequest(st));
    const std = res.tiers.find((t) => t.tier === "standard")!;
    const resolved = resolveSquadLoadout(st.squad, std.squadLoadout);
    const report = analyzeSquadSynergy(resolved, std);

    expect(report.compatibilityScore).toBeGreaterThanOrEqual(72);
    expect(report.edges.length).toBeGreaterThan(0);
    expect(report.buffCoverage.length).toBeGreaterThan(0);
    expect(report.dimensionScores.length).toBe(4);
  });
});
