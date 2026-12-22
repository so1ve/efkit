import { describe, expect, it } from "vitest";
import {
  computeCombatPanelsSync,
  replayCombatSync,
} from "#lib/domains/combat/client";
import { resolveSquadLoadout, toPlainSlotLoadoutInput, toSolverSlotInput } from "#lib/domains/combat/loadout";
import { buildCombatReplayRequest } from "#lib/domains/combat/state";
import { getShipCatalog } from "#lib/domains/dijiang/catalog";
import { defaultDijiangConfig, normalizeDijiangSolveOutput, type SolveOutput } from "#lib/domains/dijiang/types";
import { computeAtlasBaseStatsAsync, ensureAtlasCatalog } from "#lib/domains/operators/atlas";
import { OPERATOR_ID, OPERATOR_META } from "#lib/domains/operators/operators.gen";
import { createDefaultProfileRoster, profileRosterToSolverEntries } from "#lib/domains/roster/profile";
import { solve_json } from "#lib/wasm/endfield_solver.js";
import { stateForPreset } from "./test-helpers";

describe("WASM FFI contract smoke", () => {
  it("verifies combat panels, combat replay, atlas stats, and dijiang solve_json bindings", async () => {
    const st = stateForPreset("cryst_si_last_rite");
    const panels = computeCombatPanelsSync(st.squad.map((s) => toSolverSlotInput(s)));
    expect(panels.ok, panels.error).toBe(true);
    expect(panels.panels).toHaveLength(4);
    expect(panels.paletteBySlot).toHaveLength(4);
    expect(panels.resolvedRoles).toHaveLength(4);

    const resolved = resolveSquadLoadout(st.squad, null);
    const replay = replayCombatSync(
      buildCombatReplayRequest(st, {
        squad: resolved.map((s) => toPlainSlotLoadoutInput(s)),
        mainControlOperatorId: resolved[0].operatorId,
        program: [
          { slot: 0, operatorId: resolved[0].operatorId, operatorName: OPERATOR_META[resolved[0].operatorId].name, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 0 },
          { slot: 1, operatorId: resolved[1].operatorId, operatorName: OPERATOR_META[resolved[1].operatorId].name, action: "battle", cue: "on_ready", cueValue: 0, section: "burst_payoff", loopRound: 0 },
        ],
      }),
    );
    expect(replay.ok, replay.error).toBe(true);
    expect(replay.report?.cues.length).toBeGreaterThan(0);
    expect(replay.report?.elapsedDps).toBeGreaterThan(0);
    expect(replay.report?.enemyHp).toBeGreaterThan(0);

    const atlas = await ensureAtlasCatalog();
    const laev = atlas.operators[OPERATOR_ID.laevatain];
    const customLv85 = await computeAtlasBaseStatsAsync(laev, 85, 4);
    expect(customLv85.atk).toBeGreaterThan(laev.milestones.lv80E3.atk);
    expect(customLv85.atk).toBeLessThan(laev.milestones.lv90E4.atk);

    const shipCatalog = getShipCatalog();
    const cfg = defaultDijiangConfig();
    const ops = profileRosterToSolverEntries(createDefaultProfileRoster("maxed"), shipCatalog).map(
      (e) => ({
        id: e.id,
        owned: true,
        elite: e.elite,
        ...(e.latestSpaceshipSkillNodes
          ? { active_skill_ids: e.latestSpaceshipSkillNodes }
          : {}),
      }),
    );
    const dj = normalizeDijiangSolveOutput(
      JSON.parse(
        solve_json(JSON.stringify({ operators: ops, levels: cfg.levels, mfg: cfg.mfg, grow: cfg.grow, priority: cfg.priority, objective: cfg.objective, weights: cfg.weights, assist: cfg.assist, clue_policy: cfg.cluePolicy, locks: [], max_nodes: 5_000 })),
      ) as SolveOutput,
    );
    expect(dj.ok, dj.error ?? undefined).toBe(true);
    expect(dj.center?.a.length).toBeGreaterThan(0);
  });
});
