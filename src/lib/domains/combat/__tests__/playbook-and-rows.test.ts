import { describe, expect, it } from "vitest";
import type { CueSectionReport, ProgramInstruction } from "#lib/domains/combat/api.gen";
import { resolveSquadLoadout } from "#lib/domains/combat/loadout";
import { formatProgramBlueprint } from "#lib/domains/combat/rotation-io/formatter";
import { parseRotationText } from "#lib/domains/combat/rotation-io/parser";
import { applyCueTrackDrop } from "#lib/domains/combat/timeline-editor";
import { COMBAT_TRACK_LABELS } from "#lib/i18n/combat-core";
import { deriveCombatPlaybook } from "#lib/i18n/combat-playbook";
import { OPERATOR_ID, OPERATOR_META } from "#lib/domains/operators/operators.gen";
import {
  buildCausalBeats,
  buildCueDisplayRows,
} from "../../../../routes/combat/track/track-rows";
import { buildTheorycraftMarkdown } from "../../../../routes/combat/sheets/markdown-export";
import { makeCueReport, makeSyntheticSolution, stateForPreset } from "./test-helpers";

describe("deriveCombatPlaybook", () => {
  it("returns empty rules when all cues are blocked or empty", () => {
    const squad = resolveSquadLoadout(stateForPreset("cryst_si_last_rite").squad);
    const sol = makeSyntheticSolution(squad);
    sol.cues = [];
    expect(deriveCombatPlaybook(sol, "sustained")).toEqual([]);

    sol.cues = [
      makeCueReport({
        programIndex: 0,
        slot: 0,
        operatorId: OPERATOR_ID.si,
        action: "battle",
        blockedReason: { kind: "insufficient_sp", required: 100 },
      }),
    ];
    expect(deriveCombatPlaybook(sol, "sustained")).toEqual([]);
  });

  it("summarizes controller heavy triggers, SP allocation/holders, simultaneous combo order, and burst sequence", () => {
    const squad = resolveSquadLoadout(stateForPreset("cryst_si_last_rite").squad);
    const sol = makeSyntheticSolution(squad);
    sol.mainControlSlot = 1;
    sol.mainControlOperatorId = OPERATOR_ID.last_rite;
    sol.slotCapabilities = [
      { slot: 0, operatorId: OPERATOR_ID.si, comboTriggerKey: "cryst_inflict_or_spell_burst", isReactiveCombo: false, isFinalStrikeCombo: false },
      { slot: 1, operatorId: OPERATOR_ID.last_rite, comboTriggerKey: "target_cryst_three_stacks", isReactiveCombo: false, isFinalStrikeCombo: false },
      { slot: 2, operatorId: OPERATOR_ID.tangtang, comboTriggerKey: "cryst_inflict_or_spell_burst", isReactiveCombo: false, isFinalStrikeCombo: false },
      { slot: 3, operatorId: OPERATOR_ID.arcane, buildRegionBadge: "arcane_will", comboTriggerKey: "final_strike", isReactiveCombo: false, isFinalStrikeCombo: true },
    ];
    sol.chargeRepeatCount = 2;
    sol.hasTailVariation = false;
    sol.sections = [
      {
        key: "sec_charge_0",
        kind: "charge_loop",
        repeatCount: 2,
        hasTailVariation: false,
        startElapsedMs: 0,
        endElapsedMs: 24_000,
        startCombatMs: 0,
        endCombatMs: 24_000,
        totalDamage: 120_000,
        templateProgramIndices: [0, 1, 2, 3, 4],
        roundProgramIndices: [
          [0, 1, 2, 3, 4],
          [5, 6, 7, 8, 9],
        ],
        rounds: [
          { roundIndex: 0, startElapsedMs: 0, endElapsedMs: 12_000, totalDamage: 60_000, programIndices: [0, 1, 2, 3, 4] },
          { roundIndex: 1, startElapsedMs: 12_000, endElapsedMs: 24_000, totalDamage: 60_000, programIndices: [5, 6, 7, 8, 9] },
        ],
      },
      {
        key: "sec_burst_1",
        kind: "burst_payoff",
        repeatCount: 1,
        hasTailVariation: false,
        startElapsedMs: 24_000,
        endElapsedMs: 35_000,
        startCombatMs: 24_000,
        endCombatMs: 30_000,
        totalDamage: 900_000,
        templateProgramIndices: [10, 11, 12, 13],
        roundProgramIndices: [[10, 11, 12, 13]],
        rounds: [
          { roundIndex: 0, startElapsedMs: 24_000, endElapsedMs: 35_000, totalDamage: 900_000, programIndices: [10, 11, 12, 13] },
        ],
      },
    ];
    sol.cues = [
      // Round 1
      makeCueReport({ programIndex: 0, slot: 0, operatorId: OPERATOR_ID.si, action: "battle", spCost: 100, section: "charge_loop", loopRound: 1 }),
      makeCueReport({ programIndex: 1, slot: 2, operatorId: OPERATOR_ID.tangtang, action: "battle", spCost: 100, section: "charge_loop", loopRound: 1 }),
      makeCueReport({
        programIndex: 2,
        slot: 3,
        operatorId: OPERATOR_ID.arcane,
        action: "combo",
        spCost: 0,
        section: "charge_loop",
        loopRound: 1,
        linkage: { kind: "combo_from_trigger", triggerKey: "final_strike", sourceSlot: 1, sourceProgramIndex: 1, triggerEventSeq: 4 },
      }),
      makeCueReport({
        programIndex: 3,
        slot: 2,
        operatorId: OPERATOR_ID.tangtang,
        action: "combo",
        spCost: 0,
        section: "charge_loop",
        loopRound: 1,
        linkage: { kind: "combo_from_trigger", triggerKey: "cryst_inflict_or_spell_burst", sourceSlot: 2, sourceProgramIndex: 1, triggerEventSeq: 4 },
      }),
      makeCueReport({ programIndex: 4, slot: 2, operatorId: OPERATOR_ID.tangtang, action: "battle", spCost: 100, section: "charge_loop", loopRound: 1 }),
      // Round 2
      makeCueReport({ programIndex: 5, slot: 0, operatorId: OPERATOR_ID.si, action: "battle", spCost: 100, section: "charge_loop", loopRound: 2 }),
      makeCueReport({ programIndex: 6, slot: 2, operatorId: OPERATOR_ID.tangtang, action: "battle", spCost: 100, section: "charge_loop", loopRound: 2 }),
      makeCueReport({
        programIndex: 7,
        slot: 3,
        operatorId: OPERATOR_ID.arcane,
        action: "combo",
        spCost: 0,
        section: "charge_loop",
        loopRound: 2,
        linkage: { kind: "combo_from_trigger", triggerKey: "final_strike", sourceSlot: 1, sourceProgramIndex: 6, triggerEventSeq: 9 },
      }),
      makeCueReport({
        programIndex: 8,
        slot: 2,
        operatorId: OPERATOR_ID.tangtang,
        action: "combo",
        spCost: 0,
        section: "charge_loop",
        loopRound: 2,
        linkage: { kind: "combo_from_trigger", triggerKey: "cryst_inflict_or_spell_burst", sourceSlot: 2, sourceProgramIndex: 6, triggerEventSeq: 9 },
      }),
      makeCueReport({ programIndex: 9, slot: 2, operatorId: OPERATOR_ID.tangtang, action: "battle", spCost: 100, section: "charge_loop", loopRound: 2 }),
      // Burst
      makeCueReport({ programIndex: 10, slot: 3, operatorId: OPERATOR_ID.arcane, action: "ultimate", spCost: 0, section: "burst_payoff", loopRound: 0 }),
      makeCueReport({ programIndex: 11, slot: 2, operatorId: OPERATOR_ID.tangtang, action: "ultimate", spCost: 0, section: "burst_payoff", loopRound: 0 }),
      makeCueReport({ programIndex: 12, slot: 1, operatorId: OPERATOR_ID.last_rite, action: "ultimate", spCost: 0, section: "burst_payoff", loopRound: 0 }),
      makeCueReport({ programIndex: 13, slot: 1, operatorId: OPERATOR_ID.last_rite, action: "plunge", spCost: 0, section: "burst_payoff", loopRound: 0 }),
    ];

    sol.comboPrioritySlots = [0, 1, 3, 2];
    sol.comboPriorityConstrained = true;
    const rules = deriveCombatPlaybook(sol, "sustained");
    const byKey = new Map(rules.map((r) => [r.key, r.summary]));

    const siName = OPERATOR_META[OPERATOR_ID.si].name;
    const lrName = OPERATOR_META[OPERATOR_ID.last_rite].name;
    const ttName = OPERATOR_META[OPERATOR_ID.tangtang].name;
    const arName = OPERATOR_META[OPERATOR_ID.arcane].name;

    expect(byKey.get("controller")).toContain(`${lrName} 驻场普攻打重击`);
    expect(byKey.get("sp")).toContain(`充能每轮耗技 ${ttName}(2次)、${siName}(1次)`);
    expect(byKey.get("sp")).toContain(`${arName}`);
    expect(byKey.get("sp")).toContain("不按战技");
    expect(rules.find((r) => r.key === "combo")?.label).toBe("游戏内连携顺序");
    expect(byKey.get("combo")).toBe(
      `${siName} > ${lrName} > ${arName} > ${ttName}；亮E即点`,
    );
    expect(byKey.get("burst")).toBe(
      `${arName}终结 → ${ttName}终结 → ${lrName}终结 → ${lrName}下落`,
    );

    // Blueprint export compacts isomorphic ChargeLoop into `充能小循环 ×2:` and round-trips losslessly
    sol.program = sol.cues.map((c) => ({
      slot: c.slot,
      operatorId: c.operatorId,
      action: c.action,
      cue: "on_ready",
      cueValue: 0,
      section: c.section,
      loopRound: c.loopRound,
    }));
    const blueprint = formatProgramBlueprint(
      sol.program,
      squad,
      sol.mainControlOperatorId as typeof OPERATOR_ID.last_rite,
      "sustained",
    );
    expect(blueprint).toContain("充能小循环 ×2:");
    expect(blueprint).not.toContain("充能第 1 轮:");
    expect(blueprint).not.toContain("充能第 2 轮:");
    expect(blueprint).toContain(`主控: ${lrName}`);
    const markdown = () => buildTheorycraftMarkdown({ focusSlot: squad[0]!, squad, solution: sol, tables: null });
    expect(markdown()).toContain("**充能小循环 ×2**");
    sol.sections[0]!.hasTailVariation = true;
    const varied = markdown();
    expect(varied).toContain("**充能**");
    expect(varied).not.toContain("充能第");
    expect(varied.match(new RegExp(`${ttName}战技`, "g"))).toHaveLength(4);
    sol.sections[0]!.hasTailVariation = false;
    const parsed = parseRotationText(blueprint, squad);
    expect(parsed.unparsedTokens).toEqual([]);
    expect(parsed.program).toEqual(sol.program);

    // Also verify Opener + 充能小循环 ×3 (with cue conditions & multi-line continuation) round-trips into 3 rounds
    const threeRoundProg: ProgramInstruction[] = [
      { slot: 0, operatorId: OPERATOR_ID.si, action: "battle", cue: "on_ready", cueValue: 0, section: "opener", loopRound: 0 },
      ...[1, 2, 3].flatMap((r): ProgramInstruction[] => [
        { slot: 2, operatorId: OPERATOR_ID.tangtang, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: r },
        { slot: 3, operatorId: OPERATOR_ID.arcane, action: "combo", cue: "after_final_strike", cueValue: 2, section: "charge_loop", loopRound: r },
      ]),
      { slot: 1, operatorId: OPERATOR_ID.last_rite, action: "ultimate", cue: "on_ready", cueValue: 0, section: "burst_payoff", loopRound: 0 },
    ];
    const bp3 = formatProgramBlueprint(threeRoundProg, squad, OPERATOR_ID.last_rite, "sustained");
    expect(bp3).toContain("起手铺垫:");
    expect(bp3).toContain("充能小循环 ×3:");
    expect(bp3).not.toContain("充能第 1 轮:");
    const parsed3 = parseRotationText(bp3, squad);
    expect(parsed3.unparsedTokens).toEqual([]);
    expect(parsed3.program).toEqual(threeRoundProg);

    // Editing one token inside `充能小循环 ×3:` and re-importing updates all 3 rounds symmetrically
    const editedBp3 = bp3.replace(
      `${OPERATOR_META[OPERATOR_ID.tangtang].name}战技`,
      `${OPERATOR_META[OPERATOR_ID.si].name}战技`,
    );
    const parsedEdited3 = parseRotationText(editedBp3, squad);
    expect(parsedEdited3.unparsedTokens).toEqual([]);
    expect(
      parsedEdited3.program
        .filter((p) => p.section === "charge_loop")
        .map((p) => [p.operatorId, p.loopRound]),
    ).toEqual([
      [OPERATOR_ID.si, 1],
      [OPERATOR_ID.arcane, 1],
      [OPERATOR_ID.si, 2],
      [OPERATOR_ID.arcane, 2],
      [OPERATOR_ID.si, 3],
      [OPERATOR_ID.arcane, 3],
    ]);

    // Never emit `充能小循环 ×2:` when Round 3 is a varied `charge_loop` round (parity with buildCueDisplayRows)
    const varied3Prog: ProgramInstruction[] = [
      ...threeRoundProg.filter((p) => p.section !== "burst_payoff" && p.loopRound !== 3),
      { slot: 2, operatorId: OPERATOR_ID.tangtang, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 3 },
      { slot: 1, operatorId: OPERATOR_ID.last_rite, action: "ultimate", cue: "on_ready", cueValue: 0, section: "burst_payoff", loopRound: 0 },
    ];
    const bpVaried3 = formatProgramBlueprint(varied3Prog, squad, OPERATOR_ID.last_rite, "sustained");
    expect(bpVaried3).not.toContain("充能小循环 ×");
    expect(bpVaried3).toContain("充能第 1 轮:");
    expect(bpVaried3).toContain("充能第 2 轮:");
    expect(bpVaried3).toContain("充能第 3 轮:");
    expect(parseRotationText(bpVaried3, squad).program).toEqual(varied3Prog);
  });

  it("distinguishes prompt waits from postponed, manually gated and precise combos", () => {
    const squad = resolveSquadLoadout(stateForPreset("hybrid_si_rossi_arcane_gilberta").squad);
    const sol = makeSyntheticSolution(squad);
    const operatorId = OPERATOR_ID.rossi;
    const combo = makeCueReport({
      programIndex: 1, slot: 0, operatorId, action: "combo", pressElapsedMs: 2000, pressCombatMs: 2000,
      linkage: { kind: "combo_from_trigger", triggerKey: "target_armor_break", triggerEventSeq: 1 },
    });
    sol.cues = [makeCueReport({ programIndex: 0, slot: 1, operatorId: squad[1]!.operatorId, action: "battle" }), combo];
    const orderPrefix = `${squad.map((s) => OPERATOR_META[s.operatorId].name).join(" > ")}（默认即可）`;
    const rule = () => deriveCombatPlaybook(sol, "sustained").find((r) => r.key === "combo")!.summary;
    expect(rule()).toBe(`${orderPrefix}；亮E即点`);
    sol.multiLane.comboPromptSpans = [
      {
        slot: 0,
        triggerKey: "target_armor_break",
        controllerSlot: 0,
        openedElapsedMs: 500,
        openedCombatMs: 500,
        readyCombatMs: 500,
        expiresCombatMs: 3500,
      },
    ];
    expect(rule()).toBe(`${orderPrefix}；#2 按轴顺序接连携`);
    sol.program[1] = { slot: 0, operatorId, action: "combo", cue: "after_final_strike", cueValue: 2, section: "charge_loop", loopRound: 1 };
    expect(rule()).toBe(`${orderPrefix}；#2 等2次重击后按`);
    sol.program[1].cue = "on_ready";
    combo.linkage = { kind: "derived_follow_up", windowKey: "rossi_combo_p2", isPreciseTiming: true };
    expect(rule()).toContain("等精准窗口再按");
    expect(rule()).not.toContain("即点");
    sol.cues[0]!.action = "hold";
    combo.linkage = undefined;
    expect(rule()).toBe(`${orderPrefix}；#2 等待结束后按`);
    sol.issues = [{ code: "combo_priority_conflict", severity: "warn", valueA: 1 }];
    expect(rule()).toContain("存在冲突");
  });

  it("preserves interleaved actions and only groups consecutive enhanced Battles", () => {
    const squad = resolveSquadLoadout(stateForPreset("pulse_zhuang_fangyi_conduct").squad);
    const sol = makeSyntheticSolution(squad);
    sol.mainControlSlot = 0;
    sol.mainControlOperatorId = OPERATOR_ID.zhuang_fangyi;
    sol.burstDamage = 1_000_000;
    sol.slotCapabilities = [
      { slot: 0, operatorId: OPERATOR_ID.zhuang_fangyi, comboTriggerKey: "conduct_applied_or_consumed", isReactiveCombo: false, isFinalStrikeCombo: false },
      { slot: 1, operatorId: OPERATOR_ID.perlica, comboTriggerKey: "final_strike", isReactiveCombo: false, isFinalStrikeCombo: true },
      { slot: 2, operatorId: OPERATOR_ID.arcane, buildRegionBadge: "arcane_will", comboTriggerKey: "arts_inflict_applied", isReactiveCombo: false, isFinalStrikeCombo: false },
      { slot: 3, operatorId: OPERATOR_ID.liino, comboTriggerKey: "arts_anomaly_applied", isReactiveCombo: false, isFinalStrikeCombo: false },
    ];
    sol.cues = [
      // Pre-stance base charging Battle on slot 0 inside burst_payoff must not clutter the burst summary
      makeCueReport({ programIndex: 0, slot: 0, operatorId: OPERATOR_ID.zhuang_fangyi, action: "battle", actionKey: "battle", spCost: 100, totalDamage: 40_000, section: "burst_payoff" }),
      makeCueReport({
        programIndex: 1,
        slot: 0,
        operatorId: OPERATOR_ID.zhuang_fangyi,
        action: "ultimate",
        section: "burst_payoff",
        playerOps: [
          { kind: "channeled_cast", durationCombatMs: 900, grantsTransientLink: false },
          {
            kind: "enhanced_basic_stance",
            stanceKey: "zhuang_fangyi_ult_stance",
            durationCombatMs: 18_000,
            actualDurationCombatMs: 18_000,
            takesForcedControl: true,
            chainsCompleted: 4,
            enhancedStages: 16,
            hasAutoFinisher: true,
          },
        ],
      }),
      makeCueReport({ programIndex: 2, slot: 2, operatorId: OPERATOR_ID.arcane, action: "ultimate", section: "burst_payoff", activeStanceOwnerSlot: 0 }),
      makeCueReport({ programIndex: 3, slot: 1, operatorId: OPERATOR_ID.perlica, action: "ultimate", section: "burst_payoff", activeStanceOwnerSlot: 0 }),
      makeCueReport({ programIndex: 4, slot: 0, operatorId: OPERATOR_ID.zhuang_fangyi, action: "battle", actionKey: "zhuang_fangyi_battle_free", spCost: 0, totalDamage: 120_000, section: "burst_payoff", activeStanceOwnerSlot: 0 }),
      makeCueReport({ programIndex: 5, slot: 0, operatorId: OPERATOR_ID.zhuang_fangyi, action: "battle", actionKey: "zhuang_fangyi_battle_ult", spCost: 100, totalDamage: 150_000, section: "burst_payoff", activeStanceOwnerSlot: 0 }),
      makeCueReport({ programIndex: 6, slot: 0, operatorId: OPERATOR_ID.zhuang_fangyi, action: "combo", spCost: 0, totalDamage: 280_000, section: "burst_payoff", activeStanceOwnerSlot: 0 }),
      makeCueReport({ programIndex: 7, slot: 0, operatorId: OPERATOR_ID.zhuang_fangyi, action: "battle", actionKey: "zhuang_fangyi_battle_ult", spCost: 100, totalDamage: 150_000, section: "burst_payoff", activeStanceOwnerSlot: 0 }),
      makeCueReport({ programIndex: 8, slot: 3, operatorId: OPERATOR_ID.liino, action: "ultimate", section: "burst_payoff", activeStanceOwnerSlot: 0 }),
      makeCueReport({ programIndex: 9, slot: 2, operatorId: OPERATOR_ID.arcane, action: "combo", spCost: 0, section: "burst_payoff", activeStanceOwnerSlot: 0 }),
      makeCueReport({ programIndex: 10, slot: 0, operatorId: OPERATOR_ID.zhuang_fangyi, action: "battle", actionKey: "zhuang_fangyi_battle_ult", spCost: 100, totalDamage: 180_000, section: "burst_payoff", activeStanceOwnerSlot: 0 }),
      makeCueReport({ programIndex: 11, slot: 0, operatorId: OPERATOR_ID.zhuang_fangyi, action: "combo", spCost: 0, totalDamage: 260_000, section: "burst_payoff", activeStanceOwnerSlot: 0 }),
      makeCueReport({ programIndex: 12, slot: 0, operatorId: OPERATOR_ID.zhuang_fangyi, action: "battle", actionKey: "zhuang_fangyi_battle_ult", spCost: 100, totalDamage: 180_000, section: "burst_payoff", activeStanceOwnerSlot: 0 }),
      makeCueReport({ programIndex: 13, slot: 2, operatorId: OPERATOR_ID.arcane, action: "ultimate", formId: "ult_p2", actionKey: "arcane_ult_p2", section: "burst_payoff" }),
    ];

    const rules = deriveCombatPlaybook(sol, "sustained");
    expect(rules.find((r) => r.key === "controller")?.summary).toContain("打满强化攻击");
    const burstSummary = rules.find((r) => r.key === "burst")?.summary;
    const zfy = OPERATOR_META[OPERATOR_ID.zhuang_fangyi].name;
    const ar = OPERATOR_META[OPERATOR_ID.arcane].name;
    const per = OPERATOR_META[OPERATOR_ID.perlica].name;
    const li = OPERATOR_META[OPERATOR_ID.liino].name;
    expect(burstSummary).toBe(
      `${zfy}战技 → ${zfy}终结 → ${ar}终结 → ${per}终结 → ${zfy}强化战技×2 → ${zfy}连携 → ${zfy}强化战技 → ${li}终结 → ${ar}连携 → ${zfy}强化战技 → ${zfy}连携 → ${zfy}强化战技 → ${ar}二段`,
    );

    expect(COMBAT_TRACK_LABELS.perRoundSteps(6, 18)).toBe("每轮6步 / 共18步");
    expect(COMBAT_TRACK_LABELS.perRoundSteps(6)).toBe("每轮6步");
    expect(COMBAT_TRACK_LABELS.collapsedPressRange(2, 19)).toBe("#2-#19");
  });

  it("handles one-time 25-SP stance toggles, 0-Ult timed squads, 1-op solo squads, and parent-verified combo chains", () => {
    const squad = resolveSquadLoadout(stateForPreset("fire_laevatain_si").squad);
    const sol = makeSyntheticSolution(squad);
    sol.mainControlSlot = 0;
    sol.mainControlOperatorId = OPERATOR_ID.laevatain;
    sol.slotCapabilities = [
      { slot: 0, operatorId: OPERATOR_ID.laevatain, comboTriggerKey: "target_burning_or_corrupt", isReactiveCombo: false, isFinalStrikeCombo: false },
      { slot: 1, operatorId: OPERATOR_ID.liino, comboTriggerKey: "arts_anomaly_applied", isReactiveCombo: false, isFinalStrikeCombo: false },
      { slot: 2, operatorId: OPERATOR_ID.si, comboTriggerKey: "cryst_inflict_or_spell_burst", isReactiveCombo: false, isFinalStrikeCombo: false },
      { slot: 3, operatorId: OPERATOR_ID.camille, comboTriggerKey: "arts_inflict_applied", isReactiveCombo: false, isFinalStrikeCombo: false },
    ];
    sol.cues = [
      // Si opens ink pool at #0, Liino toggles 25-SP permanent stance once at #1 inside charge_loop
      makeCueReport({ programIndex: 0, slot: 2, operatorId: OPERATOR_ID.si, action: "battle", formId: "si_ink_open", actionKey: "battle", variantKey: "ink_open", spCost: 25, section: "charge_loop", loopRound: 1 }),
      makeCueReport({ programIndex: 1, slot: 1, operatorId: OPERATOR_ID.liino, action: "battle", spCost: 25, section: "charge_loop", loopRound: 1 }),
      makeCueReport({ programIndex: 2, slot: 0, operatorId: OPERATOR_ID.laevatain, action: "battle", spCost: 100, section: "charge_loop", loopRound: 1 }),
      // Si combo at #3 followed immediately by Si ink_close at #4 whose parentProgramIndex is #0 (NOT #3!)
      makeCueReport({ programIndex: 3, slot: 2, operatorId: OPERATOR_ID.si, action: "combo", spCost: 0, section: "charge_loop", loopRound: 1 }),
      makeCueReport({
        programIndex: 4,
        slot: 2,
        operatorId: OPERATOR_ID.si,
        action: "battle",
        formId: "si_ink_close",
        actionKey: "battle",
        variantKey: "ink_close",
        spCost: 0,
        section: "charge_loop",
        loopRound: 1,
        linkage: {
          kind: "derived_follow_up",
          parentProgramIndex: 0,
          windowKey: "si_ink",
          isPreciseTiming: false,
        },
      }),
      makeCueReport({ programIndex: 5, slot: 2, operatorId: OPERATOR_ID.si, action: "battle", spCost: 100, section: "charge_loop", loopRound: 2 }),
      // Camille Ult -> Camille free hunt Battle (non-combo derived pair must NOT appear in combo rule)
      makeCueReport({ programIndex: 6, slot: 3, operatorId: OPERATOR_ID.camille, action: "ultimate", spCost: 0, section: "burst_payoff", loopRound: 0 }),
      makeCueReport({
        programIndex: 7,
        slot: 3,
        operatorId: OPERATOR_ID.camille,
        action: "battle",
        formId: "camille_hunt",
        actionKey: "battle",
        variantKey: "hunt",
        spCost: 0,
        section: "burst_payoff",
        loopRound: 0,
        linkage: {
          kind: "derived_follow_up",
          parentProgramIndex: 6,
          windowKey: "camille_hunt",
          isPreciseTiming: false,
        },
      }),
    ];

    const rules = deriveCombatPlaybook(sol, "sustained");
    const byKey = new Map(rules.map((r) => [r.key, r.summary]));
    const liinoName = OPERATOR_META[OPERATOR_ID.liino].name;
    const siName = OPERATOR_META[OPERATOR_ID.si].name;
    const camilleName = OPERATOR_META[OPERATOR_ID.camille].name;

    expect(byKey.get("sp")).toContain(`${liinoName}(1次)`);
    expect(byKey.get("sp")).toContain(`${siName}(2次)`);
    // Rejects both false parent `祀连携接收笔` and non-combo `卡缪终结接追猎`
    const laevName = OPERATOR_META[OPERATOR_ID.laevatain].name;
    expect(byKey.get("combo")).toBe(
      `${laevName} > ${liinoName} > ${siName} > ${camilleName}（默认即可）；亮E即点`,
    );
    expect(byKey.get("combo")).not.toContain("接收笔");
    expect(byKey.get("combo")).not.toContain("接追猎");

    sol.cues = sol.cues.slice(0, 6);
    const timedRules = deriveCombatPlaybook(sol, "timed");
    const timedSp = timedRules.find((r) => r.key === "sp")?.summary ?? "";
    expect(timedSp).toContain(`限时耗技 ${siName}(2次)`);
    expect(timedSp).not.toContain("主耗技回能");

    // 1-operator solo squad omits redundant SP allocation and empty combo rule
    sol.slotCapabilities = [sol.slotCapabilities[0]!];
    sol.cues = [
      makeCueReport({ programIndex: 0, slot: 0, operatorId: OPERATOR_ID.laevatain, action: "battle", spCost: 100, section: "burst_payoff" }),
    ];
    const soloRules = deriveCombatPlaybook(sol, "hot_burst");
    expect(soloRules.map((r) => r.key)).toEqual(["controller", "burst"]);
  });
});

describe("buildCueDisplayRows & buildCausalBeats", () => {
  it("folds isomorphic repeating ChargeLoop into 充能小循环 ×N and auto-expands when inspecting later rounds", () => {
    const idleOpener: CueSectionReport = {
      key: "sec_opener",
      kind: "opener",
      repeatCount: 1,
      hasTailVariation: false,
      startElapsedMs: 0,
      endElapsedMs: 200,
      startCombatMs: 0,
      endCombatMs: 200,
      totalDamage: 150,
      templateProgramIndices: [],
      roundProgramIndices: [[]],
      rounds: [{ roundIndex: 0, startElapsedMs: 0, endElapsedMs: 200, totalDamage: 150, programIndices: [] }],
    };
    const stanceOpener: CueSectionReport = {
      key: "sec_Opener_1",
      kind: "opener",
      repeatCount: 1,
      hasTailVariation: false,
      startElapsedMs: 200,
      endElapsedMs: 950,
      startCombatMs: 200,
      endCombatMs: 950,
      totalDamage: 4_000,
      templateProgramIndices: [0],
      roundProgramIndices: [[0]],
      rounds: [{ roundIndex: 0, startElapsedMs: 200, endElapsedMs: 950, totalDamage: 4_000, programIndices: [0] }],
    };
    const isoLoop: CueSectionReport = {
      key: "sec_charge_2",
      kind: "charge_loop",
      repeatCount: 3,
      hasTailVariation: false,
      startElapsedMs: 950,
      endElapsedMs: 30_950,
      startCombatMs: 950,
      endCombatMs: 30_950,
      totalDamage: 90_000,
      templateProgramIndices: [1, 2],
      roundProgramIndices: [
        [1, 2],
        [3, 4],
        [5, 6],
      ],
      rounds: [
        { roundIndex: 0, startElapsedMs: 950, endElapsedMs: 10_950, totalDamage: 30_000, programIndices: [1, 2] },
        { roundIndex: 1, startElapsedMs: 10_950, endElapsedMs: 20_950, totalDamage: 30_000, programIndices: [3, 4] },
        { roundIndex: 2, startElapsedMs: 20_950, endElapsedMs: 30_950, totalDamage: 30_000, programIndices: [5, 6] },
      ],
    };

    const collapsed = buildCueDisplayRows([idleOpener, stanceOpener, isoLoop], "multi_charge_burst");
    expect(collapsed).toHaveLength(2);
    expect(collapsed[0]).toMatchObject({ title: "起手", indices: [0] });
    expect(collapsed[1]).toMatchObject({
      title: "充能小循环",
      repeatCount: 3,
      isCollapsedLoop: true,
      canToggleLoop: true,
      roundDurationMs: 10_000,
      indices: [1, 2],
      totalDamage: 90_000,
    });

    // Selecting step 4 (in Round 2) auto-expands all 3 rounds so the inspected orb is mounted
    const autoExpanded = buildCueDisplayRows([stanceOpener, isoLoop], "multi_charge_burst", {
      selectedStepIndex: 4,
    });
    expect(autoExpanded.map((r) => r.title)).toEqual([
      "起手",
      "充能第 1 轮",
      "充能第 2 轮",
      "充能第 3 轮",
    ]);

    // Variations flow across round boundaries without a template toggle.
    const variedLoop: CueSectionReport = {
      ...isoLoop,
      hasTailVariation: true,
      roundProgramIndices: [[1, 2], [3, 4, 5], [6]],
      rounds: [
        { roundIndex: 0, startElapsedMs: 950, endElapsedMs: 10_950, totalDamage: 30_000, programIndices: [1, 2] },
        { roundIndex: 1, startElapsedMs: 10_950, endElapsedMs: 22_950, totalDamage: 40_000, programIndices: [3, 4, 5] },
        { roundIndex: 2, startElapsedMs: 22_950, endElapsedMs: 30_950, totalDamage: 20_000, programIndices: [6] },
      ],
    };
    const variedRows = buildCueDisplayRows([variedLoop], "multi_charge_burst");
    expect(variedRows.map((r) => [r.title, r.indices])).toEqual([
      ["充能", [1, 2, 3, 4, 5, 6]],
    ]);
  });

  it("groups proactive actions with zero-wait reactive combos and 0-SP derived follow-ups while splitting on wait gaps", () => {
    const cues = [
      makeCueReport({ programIndex: 0, slot: 0, operatorId: OPERATOR_ID.si, action: "battle", spCost: 100 }),
      makeCueReport({ programIndex: 1, slot: 1, operatorId: OPERATOR_ID.last_rite, action: "battle", spCost: 100 }),
      makeCueReport({
        programIndex: 2,
        slot: 3,
        operatorId: OPERATOR_ID.arcane,
        action: "combo",
        spCost: 0,
        linkage: { kind: "combo_from_trigger", triggerKey: "final_strike", sourceSlot: 1, sourceProgramIndex: 1, triggerEventSeq: 2 },
      }),
      makeCueReport({
        programIndex: 3,
        slot: 2,
        operatorId: OPERATOR_ID.tangtang,
        action: "combo",
        spCost: 0,
        linkage: { kind: "combo_from_trigger", triggerKey: "cryst_inflict_or_spell_burst", sourceSlot: 1, sourceProgramIndex: 1, triggerEventSeq: 2 },
      }),
      makeCueReport({
        programIndex: 4,
        slot: 0,
        operatorId: OPERATOR_ID.si,
        action: "combo",
        spCost: 0,
        waitBefore: {
          reason: { kind: "combo_trigger", triggerKey: "cryst_inflict_or_spell_burst" },
          waitCombatMs: 1_900,
          waitElapsedMs: 1_900,
          controllerSlot: 1,
          basicStages: 4,
          finalStrikes: 1,
          enhancedAttacks: 0,
          aerialAttacks: 0,
          hadFinisher: false,
        },
      }),
    ];
    const map = new Map(cues.map((c) => [c.programIndex, c]));
    const beats = buildCausalBeats([0, 1, 2, 3, 4], map);

    expect(beats).toHaveLength(3);
    expect(beats[0]!.lead.pIdx).toBe(0);
    expect(beats[0]!.followups).toEqual([]);

    expect(beats[1]!.lead.pIdx).toBe(1);
    expect(beats[1]!.hasComboFollowup).toBe(true);
    expect(beats[1]!.followups.map((f) => f.pIdx)).toEqual([2, 3]);
    expect(beats[1]!.followups[0]!.simulRole).toBe("start");
    expect(beats[1]!.followups[1]!.simulRole).toBe("end");

    // Step 4 has a visible 1.9s wait gap pill, so it starts its own beat
    expect(beats[2]!.lead.pIdx).toBe(4);
    expect(beats[2]!.lead.showGap).toBe(true);
  });

  it("rejects stale/non-causal combos, groups simultaneous basic-triggered combos as simul_only, and labels field plunges", () => {
    const cues = [
      // Round 2 step 5 (Battle) followed within 300ms by Combo #6 whose sourceProgramIndex=4 was from Round 1!
      makeCueReport({ programIndex: 5, slot: 0, operatorId: OPERATOR_ID.si, action: "battle", spCost: 100 }),
      makeCueReport({
        programIndex: 6,
        slot: 1,
        operatorId: OPERATOR_ID.last_rite,
        action: "combo",
        spCost: 0,
        linkage: { kind: "combo_from_trigger", triggerKey: "target_cryst_three_stacks", sourceSlot: 0, sourceProgramIndex: 4, triggerEventSeq: 3 },
      }),
      // Two simultaneous basic-attack-triggered combos (sourceProgramIndex undefined, shared triggerEventSeq)
      makeCueReport({
        programIndex: 7,
        slot: 3,
        operatorId: OPERATOR_ID.arcane,
        action: "combo",
        spCost: 0,
        waitBefore: {
          reason: { kind: "combo_trigger", triggerKey: "final_strike" },
          waitCombatMs: 1_200,
          waitElapsedMs: 1_200,
          controllerSlot: 1,
          basicStages: 4,
          finalStrikes: 1,
          enhancedAttacks: 0,
          aerialAttacks: 0,
          hadFinisher: false,
        },
        linkage: { kind: "combo_from_trigger", triggerKey: "final_strike", sourceSlot: 1, triggerEventSeq: 8 },
      }),
      makeCueReport({
        programIndex: 8,
        slot: 2,
        operatorId: OPERATOR_ID.tangtang,
        action: "combo",
        spCost: 0,
        linkage: { kind: "combo_from_trigger", triggerKey: "cryst_inflict_or_spell_burst", sourceSlot: 1, triggerEventSeq: 8 },
      }),
      // Tangtang Battle opening water field (#9) -> immediate Last Rite Plunge (#10)
      makeCueReport({ programIndex: 9, slot: 2, operatorId: OPERATOR_ID.tangtang, action: "battle", spCost: 100 }),
      makeCueReport({
        programIndex: 10,
        slot: 1,
        operatorId: OPERATOR_ID.last_rite,
        action: "plunge",
        spCost: 0,
        linkage: {
          kind: "field_interaction",
          fieldKey: "tangtang_water_field",
          fieldOwnerSlot: 2,
          fieldProgramIndex: 9,
          remainCombatMs: 3_000,
        },
      }),
    ];
    const map = new Map(cues.map((c) => [c.programIndex, c]));
    const beats = buildCausalBeats([5, 6, 7, 8, 9, 10], map);

    expect(beats).toHaveLength(4);
    // #6 must NOT attach to #5 because sourceProgramIndex=4 is not in #5's beat
    expect(beats[0]!.lead.pIdx).toBe(5);
    expect(beats[0]!.followups).toEqual([]);
    expect(beats[1]!.lead.pIdx).toBe(6);
    expect(beats[1]!.followups).toEqual([]);
    // #7 + #8 form a simultaneous combo pair without a false proactive trigger divider
    expect(beats[2]!.lead.pIdx).toBe(7);
    expect(beats[2]!.followups.map((f) => f.pIdx)).toEqual([8]);
    expect(beats[2]!.causeKind).toBe("simul_only");
    // #9 + #10 form a field -> plunge beat
    expect(beats[3]!.lead.pIdx).toBe(9);
    expect(beats[3]!.followups.map((f) => f.pIdx)).toEqual([10]);
    expect(beats[3]!.causeKind).toBe("plunge");
  });

  it("symmetrically reorders and inserts across all N rounds when dropping onto a collapsed 充能小循环 ×N row", () => {
    const squad = resolveSquadLoadout(stateForPreset("cryst_si_last_rite").squad);
    const baseProgram: ProgramInstruction[] = [
      // Round 1 (indices 0, 1)
      { slot: 0, operatorId: OPERATOR_ID.si, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 1 },
      { slot: 2, operatorId: OPERATOR_ID.tangtang, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 1 },
      // Round 2 (indices 2, 3)
      { slot: 0, operatorId: OPERATOR_ID.si, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 2 },
      { slot: 2, operatorId: OPERATOR_ID.tangtang, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 2 },
      // Round 3 (indices 4, 5)
      { slot: 0, operatorId: OPERATOR_ID.si, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 3 },
      { slot: 2, operatorId: OPERATOR_ID.tangtang, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 3 },
      // Burst (index 6)
      { slot: 1, operatorId: OPERATOR_ID.last_rite, action: "ultimate", cue: "on_ready", cueValue: 0, section: "burst_payoff", loopRound: 0 },
    ];
    const collapsedRounds = [
      [0, 1],
      [2, 3],
      [4, 5],
    ];

    // 1. Reorder step 0 after step 1 on the collapsed row -> swaps inside all 3 rounds!
    const reordered = applyCueTrackDrop(
      baseProgram,
      squad,
      OPERATOR_ID.last_rite,
      { channel: "combat-step", mode: "move", fromIndex: 0 },
      {
        anchorProgramIndex: 1,
        position: "after",
        section: "charge_loop",
        loopRound: 1,
        collapsedRoundProgramIndices: collapsedRounds,
      },
    );
    expect(reordered).not.toBeNull();
    expect(reordered!.program.map((p) => [p.operatorId, p.loopRound])).toEqual([
      [OPERATOR_ID.tangtang, 1],
      [OPERATOR_ID.si, 1],
      [OPERATOR_ID.tangtang, 2],
      [OPERATOR_ID.si, 2],
      [OPERATOR_ID.tangtang, 3],
      [OPERATOR_ID.si, 3],
      [OPERATOR_ID.last_rite, 0],
    ]);

    // 2. Drop a new skill after step 1 on the collapsed row -> inserts into all 3 rounds with matching loopRound!
    const inserted = applyCueTrackDrop(
      baseProgram,
      squad,
      OPERATOR_ID.last_rite,
      { channel: "combat-step", mode: "new", operatorId: OPERATOR_ID.last_rite, action: "battle" },
      {
        anchorProgramIndex: 1,
        position: "after",
        section: "charge_loop",
        loopRound: 1,
        collapsedRoundProgramIndices: collapsedRounds,
      },
    );
    expect(inserted).not.toBeNull();
    expect(inserted!.program).toHaveLength(10);
    expect(inserted!.program.map((p) => [p.operatorId, p.loopRound])).toEqual([
      [OPERATOR_ID.si, 1],
      [OPERATOR_ID.tangtang, 1],
      [OPERATOR_ID.last_rite, 1],
      [OPERATOR_ID.si, 2],
      [OPERATOR_ID.tangtang, 2],
      [OPERATOR_ID.last_rite, 2],
      [OPERATOR_ID.si, 3],
      [OPERATOR_ID.tangtang, 3],
      [OPERATOR_ID.last_rite, 3],
      [OPERATOR_ID.last_rite, 0],
    ]);
  });

  it("never misattributes micro pool closers as Combo follow-ups and renders the ultimate follow-up in burst playbook", () => {
    const squad = resolveSquadLoadout(stateForPreset("cryst_si_tangtang_arcane_xaihi").squad);
    const sol = makeSyntheticSolution(squad);
    sol.mainControlSlot = 1;
    sol.mainControlOperatorId = OPERATOR_ID.tangtang;
    sol.slotCapabilities = [
      { slot: 0, operatorId: OPERATOR_ID.si, comboTriggerKey: "cryst_or_fire_inflict_consumed", isReactiveCombo: false, isFinalStrikeCombo: false },
      { slot: 1, operatorId: OPERATOR_ID.tangtang, comboTriggerKey: "cryst_inflict_or_spell_burst", isReactiveCombo: false, isFinalStrikeCombo: false },
      { slot: 2, operatorId: OPERATOR_ID.arcane, buildRegionBadge: "arcane_wisd", comboTriggerKey: "natural_or_two_arts_inflict", isReactiveCombo: false, isFinalStrikeCombo: false },
      { slot: 3, operatorId: OPERATOR_ID.liino, comboTriggerKey: "arts_anomaly_or_consume_while_singing", isReactiveCombo: false, isFinalStrikeCombo: false },
    ];
    sol.cues = [
      makeCueReport({ programIndex: 0, slot: 0, operatorId: OPERATOR_ID.si, action: "battle", formId: "battle", spCost: 100, section: "charge_loop", loopRound: 1 }),
      makeCueReport({ programIndex: 1, slot: 0, operatorId: OPERATOR_ID.si, action: "battle", actionKey: "si_ink_open", formId: "si_ink_open", spCost: 15, section: "charge_loop", loopRound: 1 }),
      makeCueReport({ programIndex: 2, slot: 0, operatorId: OPERATOR_ID.si, action: "combo", formId: "combo", spCost: 0, section: "charge_loop", loopRound: 1 }),
      makeCueReport({
        programIndex: 3,
        slot: 0,
        operatorId: OPERATOR_ID.si,
        action: "battle",
        actionKey: "si_ink_close",
        formId: "si_ink_close",
        spCost: 0,
        section: "charge_loop",
        loopRound: 1,
        linkage: { kind: "derived_follow_up", parentProgramIndex: 1, windowKey: "si_ink_close", isPreciseTiming: false },
      }),
      makeCueReport({ programIndex: 4, slot: 2, operatorId: OPERATOR_ID.arcane, action: "ultimate", formId: "ult", spCost: 0, section: "burst_payoff", loopRound: 0 }),
      makeCueReport({ programIndex: 5, slot: 2, operatorId: OPERATOR_ID.arcane, action: "combo", formId: "combo", spCost: 0, section: "burst_payoff", loopRound: 0 }),
      makeCueReport({
        programIndex: 6,
        slot: 2,
        operatorId: OPERATOR_ID.arcane,
        action: "battle",
        actionKey: "arcane_detonate",
        formId: "arcane_detonate",
        spCost: 100,
        section: "burst_payoff",
        loopRound: 0,
        linkage: { kind: "derived_follow_up", parentProgramIndex: 5, windowKey: "arcane_detonate", isPreciseTiming: false },
      }),
      makeCueReport({
        programIndex: 7,
        slot: 2,
        operatorId: OPERATOR_ID.arcane,
        action: "ultimate",
        actionKey: "arcane_ult_p2",
        formId: "ult_p2",
        spCost: 0,
        section: "burst_payoff",
        loopRound: 0,
        linkage: { kind: "derived_follow_up", parentProgramIndex: 4, windowKey: "arcane_ult_p2", isPreciseTiming: false },
      }),
    ];

    const rules = deriveCombatPlaybook(sol, "sustained");
    const byKey = new Map(rules.map((r) => [r.key, r.summary]));
    const siName = OPERATOR_META[OPERATOR_ID.si].name;
    const arName = OPERATOR_META[OPERATOR_ID.arcane].name;
    expect(byKey.get("combo") ?? "").not.toContain(`${siName}连携接收笔`);
    expect(byKey.get("burst")).toContain(`${arName}终结`);
    expect(byKey.get("burst")).toContain(`${arName}二段`);
  });

  it("keeps simultaneous combos inside one causal beat even with an incidental input-lock final strike and never dangles simul connectors across beat borders", () => {
    const c5 = makeCueReport({
      programIndex: 5,
      pressNumber: 5,
      slot: 2,
      operatorId: OPERATOR_ID.arcane,
      action: "battle",
      formId: "battle",
    });
    const c6 = makeCueReport({
      programIndex: 6,
      pressNumber: 6,
      slot: 3,
      operatorId: OPERATOR_ID.liino,
      action: "combo",
      formId: "combo",
      linkage: {
        kind: "combo_from_trigger",
        sourceSlot: 2,
        sourceProgramIndex: 5,
        triggerKey: "arts_anomaly_or_consume_while_singing",
        triggerEventSeq: 42,
      },
    });
    const c7 = makeCueReport({
      programIndex: 7,
      pressNumber: 7,
      slot: 0,
      operatorId: OPERATOR_ID.si,
      action: "combo",
      formId: "combo",
      linkage: {
        kind: "combo_from_trigger",
        sourceSlot: 2,
        sourceProgramIndex: 5,
        triggerKey: "cryst_or_fire_inflict_consumed",
        triggerEventSeq: 42,
      },
      waitBefore: {
        waitCombatMs: 170,
        waitElapsedMs: 170,
        controllerSlot: 1,
        basicStages: 1,
        finalStrikes: 1,
        enhancedAttacks: 0,
        aerialAttacks: 0,
        hadFinisher: false,
        reason: { kind: "global_input_lock" },
      },
    });
    const byIdx = new Map([c5, c6, c7].map((c) => [c.programIndex, c]));
    const beats = buildCausalBeats([5, 6, 7], byIdx);

    expect(beats).toHaveLength(1);
    expect(beats[0]!.lead.pIdx).toBe(5);
    expect(beats[0]!.followups.map((f) => f.pIdx)).toEqual([6, 7]);
    expect(beats[0]!.followups[0]!.simulRole).toBe("start");
    expect(beats[0]!.followups[0]!.simulNext).toBe(true);
    expect(beats[0]!.followups[1]!.simulRole).toBe("end");
    expect(beats[0]!.followups[1]!.simulNext).toBe(false);

    // Every finalized beat must never emit simulNext on its last element.
    for (const beat of beats) {
      const last = beat.followups.at(-1) ?? beat.lead;
      expect(last.simulNext).toBe(false);
    }
  });
});
