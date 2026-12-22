import { describe, expect, it } from "vitest";
import {
  buildCombatReplayRequest,
  buildCombatSolveRequest,
  buildCombatTablesRequest,
  buildMisalignedSampleBlueprint,
  buildPlaybackWindow,
  computeCombatTablesSync,
  decomposeWeaponRanks,
  formatProgramBlueprint,
  interpolatePlaybackFrame,
  parseRotationText,
  replayCombatSync,
  resolveSquadLoadout,
  solveCombatSync,
  toPlainSlotLoadoutInput,
  weaponRanksForEssencePreset,
  weaponRanksForPotential,
} from "#lib/domains/combat";
import { OPERATOR_ID, OPERATOR_META } from "#lib/domains/operators/operators.gen";
import { stateForPreset } from "./test-helpers";

describe("replay, blueprint round-trip, and theorycraft tables", () => {
  it("produces 3 parallel tiers, dual-clock timings, multi-slash coverage, and clean cue track on ice team", () => {
    const st = stateForPreset("cryst_si_last_rite");
    const res = solveCombatSync(buildCombatSolveRequest(st));
    expect(res.ok, res.error).toBe(true);
    expect(res.tiers.length).toBe(3);

    const easy = res.tiers.find((t) => t.tier === "easy")!;
    const standard = res.tiers.find((t) => t.tier === "standard")!;
    const limit = res.tiers.find((t) => t.tier === "limit")!;
    expect(easy.feasible && standard.feasible && limit.feasible).toBe(true);
    expect(limit.elapsedDps + 1).toBeGreaterThanOrEqual(standard.elapsedDps);
    expect(standard.elapsedDps + 1).toBeGreaterThanOrEqual(easy.elapsedDps);

    expect(standard.elapsedMs).toBeGreaterThan(standard.combatMs + 3000);
    expect(standard.combatDps).toBeGreaterThan(standard.elapsedDps);

    const burstSec = standard.sections.find((s) => s.kind === "burst_payoff")!;
    const burstRealDurationSec = (burstSec.endElapsedMs - burstSec.startElapsedMs) / 1000;
    const burstUltCount = standard.byOperator.reduce((sum, op) => sum + op.ultCasts, 0);
    const minBurstSec = Math.max(4.5, burstUltCount * 1.8);
    expect(burstRealDurationSec).toBeGreaterThanOrEqual(minBurstSec);

    for (const cue of standard.cues) {
      expect(cue.blockedReason).toBeUndefined();
    }
    const chargeLoop = standard.sections.find((s) => s.kind === "charge_loop")!;
    expect(chargeLoop.repeatCount).toBeGreaterThanOrEqual(2);
    expect(chargeLoop.templateProgramIndices.length).toBeGreaterThan(0);
    expect(chargeLoop.roundProgramIndices.length).toBe(chargeLoop.repeatCount);

    expect(standard.multiLane.controllerChains.length).toBeGreaterThanOrEqual(6);
    expect(standard.cues.some((c) => c.isOffField)).toBe(true);

    const lastRiteName = OPERATOR_META[OPERATOR_ID.last_rite].name;
    const slashHits = standard.multiLane.hits.filter(
      (h) => h.operatorName === lastRiteName && h.isAnchorHit,
    );
    expect(slashHits.length).toBeGreaterThanOrEqual(3);
    for (const hit of slashHits) {
      expect(hit.missedCoverages).toEqual([]);
    }

    const resolvedSquad = resolveSquadLoadout(st.squad, standard.squadLoadout);
    const plainSquad = resolvedSquad.map((s) => toPlainSlotLoadoutInput(s));

    const win = buildPlaybackWindow(standard);
    const midFrame = interpolatePlaybackFrame(
      standard,
      win,
      resolvedSquad,
      standard.mainControlOperator,
      win.endSec * 0.65,
    );
    expect(midFrame.liveCumulativeDamage).toBeGreaterThan(0);
    expect(midFrame.liveSp).toBeGreaterThanOrEqual(0);
    expect(midFrame.liveSp).toBeLessThanOrEqual(300);

    // Blueprint round-trip (verify zero synthetic instruction id!)
    const bp = formatProgramBlueprint(
      standard.program,
      resolvedSquad,
      standard.mainControlOperator,
      st.scenario,
    );
    const reparsed = parseRotationText(bp, resolvedSquad, standard.mainControlOperator);
    expect(reparsed.unparsedTokens).toEqual([]);
    expect(reparsed.program.length).toBe(standard.program.length);
    for (const inst of reparsed.program) {
      expect("id" in inst).toBe(false);
    }

    const flawed = buildMisalignedSampleBlueprint(resolvedSquad, standard.mainControlOperator);
    const parsedFlawed = parseRotationText(flawed.text, resolvedSquad, standard.mainControlOperator);
    expect(parsedFlawed.program.length).toBeGreaterThanOrEqual(6);

    const replayRes = replayCombatSync(
      buildCombatReplayRequest(st, {
        squad: plainSquad,
        mainControlOperatorId: standard.mainControlOperatorId,
        mainControlOperator: standard.mainControlOperator,
        program: parsedFlawed.program,
        benchmarkProgram: standard.program,
      }),
    );
    expect(replayRes.ok && replayRes.report && replayRes.comparison).toBeTruthy();
    expect(
      replayRes.report!.cues.some((c) => Boolean(c.blockedReason) || Boolean(c.coverageWarning)),
    ).toBe(true);
    expect(replayRes.comparison!.benchmarkElapsedDps).toBeGreaterThan(0);

    const pinnedSolve = solveCombatSync(
      buildCombatSolveRequest({ ...st, customProgram: parsedFlawed.program }, undefined, {
        pinCurrentProgram: true,
      }),
    );
    expect(pinnedSolve.ok && pinnedSolve.pinnedSolution).toBeTruthy();

    const tables = computeCombatTablesSync(
      buildCombatTablesRequest(st, {
        squad: plainSquad,
        mainControlOperatorId: standard.mainControlOperatorId,
        mainControlOperator: standard.mainControlOperator,
        focusSlot: 1,
        program: standard.program,
      }),
    );
    expect(tables.ok, tables.error).toBe(true);
    expect(tables.chargeRows.length).toBeGreaterThanOrEqual(2);
    expect(tables.weaponRows.length).toBeGreaterThanOrEqual(3);
    expect(new Set(tables.weaponRows.map((w) => w.weaponId)).size).toBe(tables.weaponRows.length);
    for (const w of tables.weaponRows) {
      expect(w.tiers.length).toBe(6);
      expect(w.tiers[5]!.teamElapsedDps + 0.01).toBeGreaterThanOrEqual(w.tiers[0]!.teamElapsedDps);
    }
    expect(decomposeWeaponRanks([9, 9, 4])).toEqual({
      potential: 0,
      essencePreset: "flawless",
      ess3: 3,
      ranks: [9, 9, 4],
    });
    expect(decomposeWeaponRanks([9, 9, 9])).toEqual({
      potential: 5,
      essencePreset: "flawless",
      ess3: 3,
      ranks: [9, 9, 9],
    });
    expect(weaponRanksForPotential(3, [6, 6, 2])).toEqual([6, 6, 5]);
    expect(weaponRanksForEssencePreset("none", 2)).toEqual([4, 4, 3]);
    expect(tables.suitRows.length).toBeGreaterThanOrEqual(3);
    expect(tables.potentialRows.length).toBeGreaterThanOrEqual(6);
  });
});
