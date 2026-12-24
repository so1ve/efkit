import { describe, expect, it } from "vitest";
import { replayCombatSync } from "#lib/domains/combat/client";
import { resolveSquadLoadout, toSolverSlotInput } from "#lib/domains/combat/loadout";
import {
  buildCombatReplayRequest,
  buildCombatSolveRequest,
  areTierSolutionsIdentical,
  getTierAvailability,
  sanitizeCombatState,
  solveContextSignature,
} from "#lib/domains/combat/state";
import { deleteProgramInstruction, insertProgramInstruction } from "#lib/domains/combat/timeline-editor";
import type { CombatPlannerState } from "#lib/domains/combat/types";
import { makeSyntheticSolution, stateForPreset } from "./test-helpers";

describe("custom rotation state", () => {
  it("preserves an empty editable draft after deleting the last instruction", () => {
    const state = stateForPreset("cryst_si_last_rite");
    const insert = () => insertProgramInstruction(state.customProgram ?? [], state.squad, {
      action: "battle", operatorId: state.squad[0].operatorId,
      scenario: state.scenario, afterProgramIndex: null,
    });
    const first = insert();
    expect(first.program[0].loopRound).toBe(1);
    const deleted = deleteProgramInstruction(first.program, 0, 0);
    expect(deleted).toEqual({ program: [], nextSelectedIndex: null });
    state.customProgram = deleted!.program;
    expect(sanitizeCombatState(JSON.parse(JSON.stringify(state))).customProgram).toEqual([]);
    expect(insert()).toEqual(first);
    expect(sanitizeCombatState({ ...state, customProgram: null }).customProgram).toBeNull();
  });

  it("keys the benchmark on solver inputs, independent of draft edits and policy insertion order", () => {
    const state = stateForPreset("hybrid_laevatain_rossi_dream");
    state.progressionSource = "custom";
    state.derivedPolicies = { a: "prefer", b: "forbid" };
    const key = (value: CombatPlannerState) => solveContextSignature(value, buildCombatSolveRequest(value));
    const initial = key(state);
    expect(key({ ...state, customProgram: [], derivedPolicies: { b: "forbid", a: "prefer" } })).toBe(initial);
    const changes: Array<(s: CombatPlannerState) => void> = [
      (s) => { s.scenario = "timed"; },
      (s) => { s.timedSeconds += 1; },
      (s) => { s.hotBurstSeconds += 1; },
      (s) => { s.squad[0].level -= 1; },
      (s) => { s.squad[0].extraCritRate += 0.1; },
      (s) => { s.squad.reverse(); },
      (s) => { s.pinnedMainControl = s.squad[1].operatorId; },
      (s) => { s.progressionSource = "benchmark_56"; },
      (s) => { s.gearScope = "weapons_and_equips"; },
      (s) => { s.autoConsumables = true; },
      (s) => { s.squad[0].prebattlePotionId = "item_inn_drink_5"; },
      (s) => { s.target.conditions.enemyAttacks = true; },
      (s) => { s.derivedPolicies.a = "forbid"; },
    ];
    for (const change of changes) {
      const next = structuredClone(state);
      change(next);
      expect(key(next)).not.toBe(initial);
    }
  });

  it("replays the selected tier and solved primary and omits missing or infeasible benchmarks", () => {
    const state = stateForPreset("hybrid_laevatain_rossi_dream");
    state.activeTier = "limit";
    const squad = resolveSquadLoadout(state.squad);
    const autoSolution = makeSyntheticSolution(squad, { tier: "limit" });
    autoSolution.resolvedRoles[0].resolved = "sub_core";
    autoSolution.resolvedRoles[1].resolved = "primary_core";
    const program = insertProgramInstruction([], squad, {
      action: "battle", operatorId: squad[0].operatorId, afterProgramIndex: null, scenario: state.scenario,
    }).program;
    autoSolution.program = program;
    const request = buildCombatReplayRequest(state, { squad, program, autoSolution });
    expect(request.tier).toBe("limit");
    expect(request.resolvedRoles).toEqual(["sub_core", "primary_core", "pure_support", "pure_support"]);
    expect(request.benchmarkProgram).toEqual(program);
    const response = replayCombatSync(request);
    expect(response.report?.tier).toBe("limit");
    expect(response.report?.resolvedRoles.map((r) => r.resolved)).toEqual(request.resolvedRoles);
    expect(response.comparison?.elapsedDpsDeltaPct).toBe(0);
    const blockedBenchmark = replayCombatSync({
      ...request, benchmarkProgram: [{ ...program[0], action: "plunge" }],
    });
    expect(blockedBenchmark.report?.feasible).toBe(true);
    expect(blockedBenchmark.comparison).toBeUndefined();
    autoSolution.feasible = false;
    expect(buildCombatReplayRequest(state, { squad, program, autoSolution }).benchmarkProgram).toBeUndefined();
    const stale = buildCombatReplayRequest(state, { squad, program });
    expect(stale.benchmarkProgram).toBeUndefined();
    expect(stale.resolvedRoles).toBeUndefined();
  });
});

describe("automatic consumable state", () => {
  it("round-trips the toggle and empty locks while enabled, and clears empty locks when disabled", () => {
    const state = stateForPreset("cryst_si_last_rite");
    expect(state.autoConsumables).toBe(false);
    state.autoConsumables = true;
    state.squad[0].tacticalItemLocked = true;
    state.squad[0].prebattlePotionId = "item_inn_drink_5";
    state.squad[0].prebattlePotionLocked = true;
    const restored = sanitizeCombatState(JSON.parse(JSON.stringify(state)));
    expect(restored).toEqual(state);
    expect(buildCombatSolveRequest(restored).autoConsumables).toBe(true);
    const disabled = sanitizeCombatState({ ...restored, autoConsumables: false });
    expect(disabled.squad[0]).toMatchObject({ tacticalItemLocked: false, prebattlePotionLocked: true });
  });

  it.each([
    ["tacticalItemId", "item_dog_1_slimeml_1_1"],
    ["prebattlePotionId", "item_inn_drink_5"],
  ] as const)("keeps tiers distinct when only %s differs", (key, id) => {
    const { squad } = stateForPreset("cryst_si_last_rite");
    const { operatorId, weaponId, equipIds } = toSolverSlotInput(squad[0]);
    const gear = { slot: 0, operatorId, weaponId, equipIds, changedWeapon: false, changedEquips: false };
    const resolved = resolveSquadLoadout(squad);
    const standard = makeSyntheticSolution(resolved, { tier: "standard", squadLoadout: [gear] });
    const easy = makeSyntheticSolution(resolved, { tier: "easy", squadLoadout: [{ ...gear, [key]: id }] });
    expect(areTierSolutionsIdentical(standard, easy)).toBe(false);
    expect(getTierAvailability([standard, easy]).easy.disabled).toBe(false);
  });
});
