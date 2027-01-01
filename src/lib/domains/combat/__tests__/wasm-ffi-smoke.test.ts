import { describe, expect, it } from "vitest";
import { computeAtlasBaseStatsAsync, ensureAtlasCatalog } from "#lib/domains/atlas";
import { computeCombatPanelsSync } from "#lib/domains/combat/client";
import { createSlotUserInput, resolveSquadLoadout, toPlainSlotLoadoutInput, toSolverSlotInput } from "#lib/domains/combat/loadout";
import { isStanceCapsuleOp } from "#lib/domains/combat/report-metrics";
import { buildCombatReplayRequest, buildCombatSolveQuery, buildCombatTablesRequest } from "#lib/domains/combat/state";
import { getShipCatalog } from "#lib/domains/dijiang/catalog";
import { defaultDijiangConfig } from "#lib/domains/dijiang/config";
import type { SolveOutput } from "#lib/domains/dijiang/types";
import { OPERATOR_ID } from "#lib/domains/operators/operators.gen";
import { createDefaultProfileRoster, profileRosterToSolverEntries } from "#lib/domains/roster/profile";
import { formatCueActionLabel, formatCueHint } from "#lib/i18n/combat-action-keys";
import { formatMoveBlockReason } from "#lib/i18n/combat-audit";
import { COMBO_TRIGGER_LABELS, formatCombatError } from "#lib/i18n/combat-core";
import {
  formatOrbEffectiveNote,
  formatOrbTopTag,
  formatStanceCapsuleWing,
} from "#lib/i18n/combat-timeline";
import { solve_json } from "#lib/wasm/dijiang/endfield_dijiang_solver.js";
import {
  computeCombatTablesSync,
  replayCombatSync,
  solveQuerySync,
  stateForPreset,
} from "./test-helpers";

describe("WASM FFI contract smoke", () => {
  it("attributes a non-damaging parry and reports secondary targets and incoming damage", () => {
    const state = stateForPreset("cryst_si_last_rite");
    state.scenario = "timed";
    state.timedSeconds = 7;
    state.target.conditions.enemyAttacks = true;
    state.target.targetCount = 3;
    const operatorId = OPERATOR_ID.purrchena;
    const step = { slot: 0, operatorId, cue: "on_ready", cueValue: 0, section: "burst_payoff", loopRound: 0 } as const;
    const squad = [toSolverSlotInput(createSlotUserInput(operatorId))];
    const result = replayCombatSync(buildCombatReplayRequest(state, {
      squad,
      mainControlOperatorId: operatorId,
      program: [
        { ...step, action: "hold", holdKind: "custom_duration", holdMs: 2500 },
        { ...step, action: "battle" },
        { ...step, action: "hold", holdKind: "custom_duration", holdMs: 4400 },
      ],
    }));
    expect(result.ok, formatCombatError(result.error)).toBe(true);
    const [before, guard] = result.report!.cues;
    expect(before.squadHealthShields).toBeUndefined();
    expect(guard.secondarySummary?.count).toBe(2);
    expect(guard.directDamage).toBe(0);
    expect(guard.playerOps?.[0]).toMatchObject({ kind: "guard_counter_window", triggeredCounter: true });
    expect(guard.defenseEvents).toContainEqual(expect.objectContaining({ kind: "counter_triggered", combatMs: 3000 }));
    const unguarded = replayCombatSync(buildCombatReplayRequest(state, {
      squad,
      mainControlOperatorId: operatorId,
      program: [{ ...step, action: "hold", holdKind: "custom_duration", holdMs: 6500 }],
    }));
    expect(unguarded.ok, formatCombatError(unguarded.error)).toBe(true);
    const [hold] = unguarded.report!.cues;
    expect(hold.defenseEvents).toContainEqual(expect.objectContaining({
      kind: "slot_hp_lost",
      targetSlot: 0,
      source: "enemy_attack",
      combatMs: 3000,
    }));
    expect(hold.squadHealthShields?.[0].missingHp).toBeGreaterThan(0);
    expect(hold.squadHealthShields?.[0].maxHp).toBeGreaterThan(0);
  });

  it("applies prebattle potions and reports tactical energy from a real replay", () => {
    const state = stateForPreset("cryst_si_last_rite");
    state.scenario = "timed";
    state.timedSeconds = 7;
    const perlica = createSlotUserInput(OPERATOR_ID.perlica);
    const endministrator = createSlotUserInput(OPERATOR_ID.endministrator);
    const squad = [perlica, endministrator];
    const options = {
      mainControlOperatorId: perlica.operatorId,
      program: [{
        slot: 0, operatorId: perlica.operatorId, action: "hold", holdKind: "custom_duration",
        holdMs: 7000, cue: "immediate", cueValue: 0, section: "charge_loop", loopRound: 0,
      }] as const,
    };
    const replay = () => replayCombatSync(buildCombatReplayRequest(state, {
      ...options,
      program: [...options.program],
      squad: squad.map((slot) => toSolverSlotInput(slot)),
    }));
    const baseline = replay();
    expect(baseline.ok, formatCombatError(baseline.error)).toBe(true);
    expect(baseline.report!.tacticalItemEvents).toEqual([]);

    perlica.prebattlePotionId = "item_agrange_1_erhound_1_sp_1_1";
    perlica.tacticalItemId = "item_dog_1_slimeml_1_1";
    endministrator.prebattlePotionId = "item_ethillu_1_wgslime_1_wgthorns_1_1";
    const equipped = replay();
    expect(equipped.ok, formatCombatError(equipped.error)).toBe(true);
    const [baseAtk, baseCdr] = baseline.report!.panels;
    const [atk, cdr] = equipped.report!.panels;
    expect(atk.permanentAtkPct - baseAtk.permanentAtkPct).toBeCloseTo(0.27);
    expect(atk.panelAtk).toBeCloseTo(baseAtk.panelAtk + baseAtk.baseAtkTotal * (1 + baseAtk.abilityAtkScalar) * 0.27, 6);
    expect(1 - cdr.comboCdReduction).toBeCloseTo((1 - baseCdr.comboCdReduction) * 0.742094, 6);
    const tacticalEvents = equipped.report!.tacticalItemEvents;
    expect(tacticalEvents[0]).toMatchObject({
      slot: 0, itemId: perlica.tacticalItemId, triggerElapsedMs: 0, landElapsedMs: 2000,
      energyRatio: 0.2, isTeam: false, chargeIndex: 1,
    });
    const [charge, allyCharge] = equipped.report!.chargeBySlot;
    expect(charge.tacticalItemUses).toBe(tacticalEvents.length);
    expect(charge.tacticalItemEnergy).toBeCloseTo(charge.ultCost * 0.2 * charge.tacticalItemUses);
    expect(allyCharge.tacticalItemEnergy).toBe(0);
  });

  it("returns automatic consumable choices only for auto slots and leaves non-auto slots untouched over WASM", () => {
    const state = stateForPreset("cryst_si_last_rite");
    state.scenario = "hot_burst";
    state.gearScope = "locked_only";
    state.pinnedMainControl = OPERATOR_ID.perlica;
    state.squad[0] = createSlotUserInput(OPERATOR_ID.perlica);
    state.customProgram = [{
      slot: 0, operatorId: OPERATOR_ID.perlica, action: "ultimate", cue: "on_ready",
      cueValue: 0, section: "burst_payoff", loopRound: 0,
    }];
    const solve = () => {
      const query = buildCombatSolveQuery(state, undefined, { pinCurrentProgram: true });
      const team0 = query.teams[0]!;
      const slots = team0.members.kind === "fixed" ? team0.members.slots.slice(0, 2) : [];
      const resp = solveQuerySync({
        ...query,
        teams: [{ ...team0, members: { kind: "fixed", slots } }],
      });
      return resp.rawTop[0]!.pinnedSolution!;
    };
    const baseline = solve();
    // Enable auto ONLY for slot 0's potion and slot 1's tactical item
    state.squad[0].prebattlePotionAuto = true;
    state.squad[1].tacticalItemAuto = true;
    const result = solve();
    expect(result.feasible).toBe(true);
    expect(result.totalDamage).toBeGreaterThan(baseline.totalDamage);
    expect(result.squadLoadout[0]!.prebattlePotionId).toBeDefined();
    expect(result.squadLoadout[0]!.tacticalItemId).toBeUndefined();
    expect(result.squadLoadout[1]!.prebattlePotionId).toBeUndefined();
  });

  it("recommends a tactical item that enables the requested ultimate", () => {
    const state = stateForPreset("cryst_si_last_rite");
    state.gearScope = "locked_only";
    state.target.poise = 10000;
    const operatorId = OPERATOR_ID.perlica;
    state.pinnedMainControl = operatorId;
    state.squad[0] = { ...createSlotUserInput(operatorId), equipForge: 0, tacticalItemAuto: true };
    state.customProgram = (["hold", "battle", "battle", "battle", "ultimate"] as const).map((action) => ({
      slot: 0, operatorId, action, cue: "on_ready", cueValue: 0,
      section: "burst_payoff", loopRound: 0,
      ...(action === "hold" ? { holdMs: 7000 } : {}),
    }));
    const query = buildCombatSolveQuery(state, undefined, { pinCurrentProgram: true });
    const team0 = query.teams[0]!;
    const firstSlot = team0.members.kind === "fixed" ? team0.members.slots[0]! : toSolverSlotInput(state.squad[0]);
    const gear = { ...firstSlot, weaponId: "", equipIds: ["", "", "", ""] as [string, string, string, string] };
    const result = solveQuerySync({
      ...query,
      teams: [{ ...team0, members: { kind: "fixed", slots: [gear] } }],
    }).rawTop[0]!.pinnedSolution!;
    expect(result.feasible).toBe(true);
    expect(result.squadLoadout[0].tacticalItemId).toBe("item_inkbiter_1_wgshoal_1_1");
    expect(result.chargeBySlot[0].tacticalItemEnergy).toBeGreaterThan(0);
  });

  it("localizes both blocked and successful plunges from the replay", () => {
    const state = stateForPreset("cryst_si_last_rite");
    state.scenario = "hot_burst";
    const operatorId = OPERATOR_ID.tangtang;
    const replay = replayCombatSync(buildCombatReplayRequest(state, {
      squad: [toSolverSlotInput(createSlotUserInput(operatorId))],
      program: (["plunge", "ultimate", "plunge"] as const).map((action) => ({
        slot: 0, operatorId, action, cue: "on_ready", cueValue: 0, section: "burst_payoff", loopRound: 0,
      })),
    }));
    expect(replay.ok, formatCombatError(replay.error)).toBe(true);
    const cues = replay.report!.cues;
    expect(formatMoveBlockReason(cues[0]!.blockedReason!)).toContain("水阵");
    expect(cues[2]!.blockedReason).toBeUndefined();
    expect(formatCueHint(cues[2]!.cueHintKey)).toBe("水阵下落浪");
  });

  it("passes the same scene to solve, replay and tables and enables an actual finisher", () => {
    const st = stateForPreset("phys_endministrator_mimino_pogranichnik");
    st.scenario = "timed";
    st.timedSeconds = 6;
    st.gearScope = "locked_only";
    st.pinnedMainControl = OPERATOR_ID.endministrator;
    st.target.poise = 10;
    st.target.conditions.enemyAttacks = true;
    st.target.conditions.enableFinisher = true;
    const query = buildCombatSolveQuery(st);
    const team0 = query.teams[0]!;
    const firstSlot = team0.members.kind === "fixed" ? team0.members.slots.slice(0, 1) : [];
    const singleQuery = {
      ...query,
      teams: [{ ...team0, members: { kind: "fixed" as const, slots: firstSlot } }],
    };
    expect(team0.target.conditions).toEqual(st.target.conditions);
    const result = solveQuerySync(singleQuery);
    expect(result.ok, formatCombatError(result.error)).toBe(true);
    const standard = result.rawTop[0]!.tiers.find((t) => t.tier === "standard") ?? result.rawTop[0]!.tiers[0]!;
    expect(standard.feasible).toBe(true);
    expect(standard.multiLane.hits.some((h) => h.hitKey === "attack_finisher")).toBe(true);
    const opts = { squad: firstSlot, program: standard.program, mainControlOperatorId: st.pinnedMainControl };
    const replay = buildCombatReplayRequest(st, opts);
    const tables = buildCombatTablesRequest(st, { ...opts, focusSlot: 0 });
    expect(replay.target.conditions).toEqual(team0.target.conditions);
    expect(tables.target.conditions).toEqual(team0.target.conditions);
    expect(replayCombatSync(replay).report?.totalDamage).toBeCloseTo(standard.totalDamage);
    expect(computeCombatTablesSync(tables).ok).toBe(true);
    st.target.conditions.enableFinisher = false;
    const off = replayCombatSync(buildCombatReplayRequest(st, opts));
    expect(off.report?.multiLane.hits.some((h) => h.hitKey === "attack_finisher")).toBe(false);
  });

  it("verifies combat panels, combat replay, atlas stats, and dijiang solve_json bindings", async () => {
    const st = stateForPreset("cryst_si_last_rite");
    const panels = computeCombatPanelsSync(st.squad.map((s) => toSolverSlotInput(s)));
    expect(panels.ok, formatCombatError(panels.error)).toBe(true);
    expect(panels.panels).toHaveLength(4);
    expect(panels.paletteBySlot).toHaveLength(4);
    expect(panels.slotCapabilities).toHaveLength(4);
    for (const r of panels.slotCapabilities) {
      expect(COMBO_TRIGGER_LABELS[r.comboTriggerKey]).toBeTruthy();
    }

    const resolved = resolveSquadLoadout(st.squad, null);
    const replay = replayCombatSync(
      buildCombatReplayRequest(st, {
        squad: resolved.map((s) => toPlainSlotLoadoutInput(s)),
        mainControlOperatorId: resolved[0].operatorId,
        program: [
          { slot: 0, operatorId: resolved[0].operatorId, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 0 },
          { slot: 1, operatorId: resolved[1].operatorId, action: "battle", cue: "on_ready", cueValue: 0, section: "burst_payoff", loopRound: 0 },
        ],
      }),
    );
    expect(replay.ok, formatCombatError(replay.error)).toBe(true);
    expect(replay.report?.cues.length).toBeGreaterThan(0);
    expect(replay.report?.elapsedDps).toBeGreaterThan(0);
    expect(replay.report?.enemyHp).toBeGreaterThan(0);
    const firstCue = replay.report!.cues[0]!;
    expect(
      formatCueActionLabel(firstCue.operatorId, firstCue.action, firstCue.actionKey, firstCue.variantKey).actionLabel.length,
    ).toBeGreaterThan(0);
    expect(formatCueHint(firstCue.cueHintKey, firstCue.cueHintSec).length).toBeGreaterThan(0);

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
    const dj = JSON.parse(
      solve_json(JSON.stringify({ operators: ops, levels: cfg.levels, mfg: cfg.mfg, grow: cfg.grow, priority: cfg.priority, objective: cfg.objective, weights: cfg.weights, assist: cfg.assist, clue_policy: cfg.cluePolicy, locks: [], max_nodes: 5_000 })),
    ) as SolveOutput;
    expect(dj.ok, dj.error ? JSON.stringify(dj.error) : undefined).toBe(true);
    expect(dj.center?.a.length).toBeGreaterThan(0);
    expect(dj.rooms[0]?.room_key).toBeTruthy();
    expect(dj.center?.mood_curves[0]?.operator_id).toBeTruthy();
  });

  it("replays SwitchController, enhanced stance, and custom pickupFootworkMs end-to-end over WASM FFI", () => {
    const st = stateForPreset("cryst_si_last_rite");
    st.scenario = "hot_burst";
    st.hotBurstSeconds = 12;
    st.target.conditions.pickupFootworkMs = 650;

    const squad = [
      createSlotUserInput(OPERATOR_ID.perlica),
      createSlotUserInput(OPERATOR_ID.zhuang_fangyi),
      createSlotUserInput(OPERATOR_ID.kay),
      createSlotUserInput(OPERATOR_ID.arclight),
    ].map((s) => toSolverSlotInput(s));

    const panels = computeCombatPanelsSync(squad);
    expect(panels.ok).toBe(true);
    expect(panels.paletteBySlot[1]?.moves.some((m) => m.action === "switch_controller")).toBe(true);

    const replay = replayCombatSync(
      buildCombatReplayRequest(st, {
        squad,
        mainControlOperatorId: OPERATOR_ID.perlica,
        program: [
          { slot: 2, operatorId: OPERATOR_ID.kay, action: "ultimate", cue: "on_ready", cueValue: 0, section: "burst_payoff", loopRound: 0 },
          { slot: 2, operatorId: OPERATOR_ID.kay, action: "pickup", cue: "on_ready", cueValue: 0, section: "burst_payoff", loopRound: 0 },
          { slot: 1, operatorId: OPERATOR_ID.zhuang_fangyi, action: "ultimate", cue: "on_ready", cueValue: 0, section: "burst_payoff", loopRound: 0 },
          { slot: 1, operatorId: OPERATOR_ID.zhuang_fangyi, action: "switch_controller", cue: "immediate", cueValue: 0, section: "burst_payoff", loopRound: 0 },
        ],
      }),
    );
    expect(replay.ok, formatCombatError(replay.error)).toBe(true);
    const rep = replay.report!;
    const pickupCue = rep.cues[1]!;
    expect(pickupCue.blockedReason).toBeUndefined();
    expect(pickupCue.isOffField).toBe(false);
    expect(pickupCue.playerOps?.[0]).toMatchObject({ kind: "controller_ground_pickup", footworkMs: 650 });
    expect(formatOrbTopTag(pickupCue)?.text).toBe("主控走位");
    expect(formatOrbEffectiveNote(pickupCue)).toBe("拾取 +0.7s");

    const ultCue = rep.cues[2]!;
    expect(ultCue.hudBadges).toEqual(expect.arrayContaining([
      expect.objectContaining({ slot: 1, badgeKey: "zhuang_fangyi_ult" }),
    ]));
    const ultOp = ultCue.playerOps?.[0];
    expect(isStanceCapsuleOp(ultOp)).toBe(true);
    if (isStanceCapsuleOp(ultOp)) {
      expect(formatStanceCapsuleWing(ultOp).badge).toContain("驻场");
    }

    const switchCue = rep.cues[3]!;
    expect(switchCue.blockedReason).toBeUndefined();
    expect(switchCue.controllerSlotAfter).toBe(1);
    expect(formatOrbTopTag(switchCue)?.text).toBe("切主控");
    expect(rep.multiLane.controllerSpans.some((cs) => cs.slot === 1 && cs.kind === "manual_switch")).toBe(true);
    expect(rep.multiLane.stanceSpans.some((ss) => ss.slot === 1 && ss.stanceKey === "zhuang_fangyi_ult")).toBe(true);
  });
});
