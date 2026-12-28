import { describe, expect, it } from "vitest";
import type { CombatSolveResponse, OperatorPanelReport } from "#lib/domains/combat/api.gen";
import { ensureCombatCatalog } from "#lib/domains/combat/catalog";
import { resolveSquadLoadout } from "#lib/domains/combat/loadout";
import { ensureCombatPresets } from "#lib/domains/combat/presets";
import {
  buildSwappedSlot0State,
  evaluateSlot0Recommendation,
  findSlot0Provider,
  type Slot0CandidateEvaluation,
} from "#lib/domains/combat/slot0-advice";
import { analyzeSquadSynergy } from "#lib/domains/combat/synergy/analyze";
import { OPERATOR_ID, type OperatorId } from "#lib/domains/operators/operators.gen";
import { makeCueReport, makeSyntheticSolution, stateForPreset } from "./test-helpers";

await Promise.all([ensureCombatCatalog(), ensureCombatPresets()]);

function wrapTierResponse(
  tierReport: ReturnType<typeof makeSyntheticSolution>,
): CombatSolveResponse {
  return {
    ok: true,
    simsEvaluated: 10,
    tiers: [tierReport],
    derivedPolicies: [],
    searchComplete: true,
  };
}

describe("Slot-0 placement recommendation", () => {
  it("detects Slot-0 linkage provider generically from panel.slot0CdReduceSec", () => {
    const squad = [
      { operatorId: OPERATOR_ID.last_rite },
      { operatorId: OPERATOR_ID.si },
      { operatorId: OPERATOR_ID.tangtang },
      { operatorId: OPERATOR_ID.arcane },
    ];
    const noProvider = findSlot0Provider(
      squad.map((s) => ({ operatorId: s.operatorId, slot0CdReduceSec: 0 }) as OperatorPanelReport),
      squad,
    );
    expect(noProvider).toBeNull();

    const withSi = findSlot0Provider(
      squad.map(
        (s) =>
          ({
            operatorId: s.operatorId,
            slot0CdReduceSec: s.operatorId === OPERATOR_ID.si ? 20 : 0,
          }) as OperatorPanelReport,
      ),
      squad,
    );
    expect(withSi).toEqual({ operatorId: OPERATOR_ID.si, cdReduceSec: 20 });
  });

  it("recommends the highest-DPS Slot-0 candidate with concrete reasons and ignores tiny noise", () => {
    const st = stateForPreset("cryst_si_last_rite");
    const squad = resolveSquadLoadout(st.squad, null);
    const provider = { operatorId: OPERATOR_ID.si, cdReduceSec: 20 };

    const curSol = makeSyntheticSolution(squad, {
      tier: "standard",
      elapsedDps: 100_000,
      cues: [
        makeCueReport({
          programIndex: 0,
          slot: 0,
          operatorId: OPERATOR_ID.si,
          action: "battle",
          elemHint: "Cryst",
        }),
      ],
      byOperator: squad.map((s, idx) => ({
        slot: idx,
        operatorId: s.operatorId,
        element: "Cryst",
        directDamage: 200_000,
        reactionDamage: 0,
        trueDamage: 0,
        totalDamage: 200_000,
        sharePct: 25,
        attackChains: 2,
        battleCasts: 2,
        comboCasts: idx === 1 ? 1 : 2,
        ultCasts: 1,
      })),
    });

    // Candidate with +0.8% noise must NOT trigger a recommendation
    const noisySol = makeSyntheticSolution(squad, {
      tier: "standard",
      elapsedDps: 100_800,
    });
    const noisyRec = evaluateSlot0Recommendation({
      provider,
      activeTier: "standard",
      currentSlot0OperatorId: squad[0].operatorId,
      evaluations: [
        { slotIndex: 0, operatorId: squad[0].operatorId, signature: "s0", response: wrapTierResponse(curSol) },
        { slotIndex: 1, operatorId: squad[1].operatorId, signature: "s1", response: wrapTierResponse(noisySol) },
      ],
    });
    expect(noisyRec).toBeNull();

    // Candidate with +14% DPS, Fire infliction flip, extra combo cast, and fewer charge deficits
    const betterSol = makeSyntheticSolution(squad, {
      tier: "standard",
      elapsedDps: 114_000,
      cues: [
        makeCueReport({
          programIndex: 0,
          slot: 1,
          operatorId: OPERATOR_ID.si,
          action: "battle",
          elemHint: "Fire",
        }),
      ],
      byOperator: squad.map((s, idx) => ({
        slot: idx,
        operatorId: s.operatorId,
        element: "Cryst",
        directDamage: 240_000,
        reactionDamage: 0,
        trueDamage: 0,
        totalDamage: 240_000,
        sharePct: 25,
        attackChains: 2,
        battleCasts: 2,
        comboCasts: idx === 1 ? 3 : 2,
        ultCasts: 1,
      })),
    });
    const evals: Slot0CandidateEvaluation[] = [
      { slotIndex: 0, operatorId: squad[0].operatorId, signature: "s0", response: wrapTierResponse(curSol) },
      { slotIndex: 1, operatorId: squad[1].operatorId, signature: "s1", response: wrapTierResponse(betterSol) },
    ];
    const rec = evaluateSlot0Recommendation({
      provider,
      activeTier: "standard",
      currentSlot0OperatorId: squad[0].operatorId,
      evaluations: evals,
    });
    expect(rec).not.toBeNull();
    expect(rec!.recommendedSlotIndex).toBe(1);
    expect(rec!.recommendedOperatorId).toBe(squad[1].operatorId);
    expect(rec!.dpsGain).toBeCloseTo(14_000, 1);
    expect(rec!.dpsGainPct).toBeCloseTo(0.14, 4);
    expect(rec!.reasonTags).toContain("改挂灼热附着");
    expect(rec!.reasonTags.some((t) => t.includes("连携 +2次"))).toBe(true);

    // Synergy diagnostics must upgrade Slot-0 linkage note from ok to actionable warn
    const solWithPanel = makeSyntheticSolution(squad, {
      panels: squad.map(
        (s) =>
          ({
            operatorId: s.operatorId,
            slot0CdReduceSec: s.operatorId === OPERATOR_ID.si ? 20 : 0,
          }) as OperatorPanelReport,
      ),
    });
    const synWithoutRec = analyzeSquadSynergy(squad, solWithPanel);
    expect(synWithoutRec.diagnostics.some((d) => d.severity === "ok" && d.title.includes("01 号位联动生效"))).toBe(true);

    const synWithRec = analyzeSquadSynergy(squad, solWithPanel, undefined, rec);
    const warnDiag = synWithRec.diagnostics.find((d) => d.title.includes("01 号位建议放"));
    expect(warnDiag?.severity).toBe("warn");
    expect(warnDiag?.detail).toContain("改挂灼热附着");
  });

  it("recommends a feasible Slot-0 candidate when current Slot-0 is infeasible", () => {
    const st = stateForPreset("cryst_si_last_rite");
    const squad = resolveSquadLoadout(st.squad, null);
    const infeasibleSol = makeSyntheticSolution(squad, {
      tier: "standard",
      feasible: false,
      elapsedDps: 80_000,
    });
    const feasibleSol = makeSyntheticSolution(squad, {
      tier: "standard",
      feasible: true,
      elapsedDps: 85_000,
    });
    const rec = evaluateSlot0Recommendation({
      provider: { operatorId: OPERATOR_ID.si, cdReduceSec: 20 },
      activeTier: "standard",
      currentSlot0OperatorId: squad[0].operatorId,
      evaluations: [
        { slotIndex: 0, operatorId: squad[0].operatorId, signature: "s0", response: wrapTierResponse(infeasibleSol) },
        { slotIndex: 2, operatorId: squad[2].operatorId, signature: "s2", response: wrapTierResponse(feasibleSol) },
      ],
    });
    expect(rec?.fixesInfeasible).toBe(true);
    expect(rec?.recommendedSlotIndex).toBe(2);
    expect(rec?.reasonTags).toContain("当前循环可闭环");

    const synFix = analyzeSquadSynergy(
      squad,
      makeSyntheticSolution(squad, {
        feasible: false,
        panels: squad.map(
          (s) =>
            ({
              operatorId: s.operatorId,
              slot0CdReduceSec: s.operatorId === OPERATOR_ID.si ? 20 : 0,
            }) as OperatorPanelReport,
        ),
      }),
      undefined,
      rec,
    );
    expect(
      synFix.diagnostics.some(
        (d) => d.severity === "warn" && d.title.includes("当前循环可闭环"),
      ),
    ).toBe(true);
  });

  it("swaps slot 0 and target slot cleanly without mutating original state", () => {
    const st = stateForPreset("cryst_si_last_rite");
    const orig0: OperatorId = st.squad[0].operatorId;
    const orig2: OperatorId = st.squad[2].operatorId;
    const swapped = buildSwappedSlot0State(st, 2);
    expect(swapped.squad[0].operatorId).toBe(orig2);
    expect(swapped.squad[2].operatorId).toBe(orig0);
    expect(st.squad[0].operatorId).toBe(orig0);
  });
});
