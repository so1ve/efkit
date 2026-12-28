import { describe, expect, it } from "vitest";
import type { ProgramInstruction } from "#lib/domains/combat/api.gen";
import {
  buildCombatSolveRequest,
  sanitizeProgram,
  solveContextSignature,
} from "#lib/domains/combat/state";
import {
  formatInstructionToken,
  formatProgramBlueprint,
  formatProgramJson,
} from "#lib/domains/combat/rotation-io/formatter";
import {
  parseRotationText,
  resolveImportedPinnedMainControl,
  resolveRotationImportSquad,
} from "#lib/domains/combat/rotation-io/parser";
import { OPERATOR_ID, OPERATOR_META } from "#lib/domains/operators/operators.gen";
import { stateForPreset } from "./test-helpers";

const squad = [OPERATOR_ID.si, OPERATOR_ID.arcane, OPERATOR_ID.last_rite, OPERATOR_ID.tangtang]
  .map((operatorId) => ({ operatorId }));
const main = OPERATOR_ID.arcane;
const base: ProgramInstruction = {
  slot: 1, operatorId: main, action: "battle", section: "charge_loop", loopRound: 1,
  cue: "on_ready", cueValue: 0,
};
const program: ProgramInstruction[] = [
  { ...base, section: "opener", loopRound: 0, action: "ultimate", cue: "immediate" },
  { ...base, cue: "after_final_strike" },
  { ...base, action: "ultimate", cue: "at_inflict_stacks", cueValue: 4 },
  { ...base, loopRound: 2, cue: "at_break_stacks", cueValue: 3 },
  { ...base, loopRound: 2, action: "ultimate", formId: "ult_p2" },
  { ...base, section: "charge_tail", loopRound: 2, formId: "arcane_detonate", cue: "inside_field" },
  { ...base, section: "burst_payoff", loopRound: 0, action: "hold", cue: "immediate", holdKind: "custom_duration", holdMs: 18345 },
  { ...base, section: "burst_payoff", loopRound: 0, action: "ultimate" },
];

describe("rotation exchange", () => {
  it("normalizes legacy storage and JSON imports, preserving explicit forms", () => {
    const legacy = { ...base, action: "ultimate_p2", cue: "after_p2_open" };
    const inputs = [legacy, { ...legacy, formId: null }, { ...legacy, formId: "ult_p2" }, { ...legacy, formId: "custom" }];
    const expected = ["ult_p2", "ult_p2", "ult_p2", "custom"].map((formId) => ({ ...base, action: "ultimate", formId }));
    expect(sanitizeProgram(inputs, squad)).toEqual(expected);
    expect(parseRotationText(JSON.stringify({ program: inputs }), squad).program).toEqual(expected);
  });

  it("imports legacy blueprint aliases and exports a single canonical follow-up", () => {
    const name = OPERATOR_META[main].name;
    for (const token of ["二段", "诀明", "二段终结", "ultimate_p2", "二段@二段解锁", "ultimate_p2@after_p2_open"]) {
      for (const prefix of ["", name]) {
        const parsed = parseRotationText(prefix + token, squad);
        expect(parsed.unparsedTokens).toEqual([]);
        expect(parsed.program).toMatchObject([{ operatorId: main, action: "ultimate", formId: "ult_p2", cue: "on_ready" }]);
        expect(formatInstructionToken(parsed.program[0])).toBe(`${name}二段`);
      }
    }
  });

  it("retains one-based rounds, explicit ultimate phases and cue conditions in text", () => {
    const text = formatProgramBlueprint(program, squad, main, "timed");
    expect(text).toContain("充能第 1 轮:");
    expect(text).toContain("充能第 2 轮:");
    expect(text).not.toContain("第 3 轮");
    for (const suffix of ["重击后", "附着4层", "破防3层", "领域内", "立即"]) {
      expect(text).toContain(`@${suffix}`);
    }
    const parsed = parseRotationText(text, squad);
    expect(parsed.unparsedTokens).toEqual([]);
    expect(parsed.detectedMainControl).toBe(main);
    expect(parsed.detectedScenario).toBe("timed");
    expect(parsed.program).toEqual(program);
    expect(parseRotationText(text.replace("充能第 1 轮:", "充能:"), squad).program).toEqual(program);
  });

  it("keeps headerless ultimate inference and refuses unknown conditions", () => {
    const name = OPERATOR_META[main].name;
    const parsed = parseRotationText(`${name}终结 > ${name}战技@未知`, squad);
    expect(parsed.program.map((i) => i.section)).toEqual(["burst_payoff"]);
    expect(parsed.unparsedTokens).toEqual([`${name}战技@未知`]);
    const numbered = parseRotationText(`第二轮：${name}二段`, squad);
    expect(numbered.program[0]).toMatchObject({ section: "charge_loop", loopRound: 2 });
  });

  it("carries the full ordered squad, main, scenario and exact program through JSON", () => {
    const json = formatProgramJson(program, squad, main, "hot_burst");
    const ids = squad.map((s) => s.operatorId);
    expect(JSON.parse(json)).toEqual({ version: 1, scenario: "hot_burst", mainControlOperatorId: main, squad: ids, program });
    const parsed = parseRotationText(json, [squad[3], squad[0]]);
    expect(parsed.program).toStrictEqual(program);
    expect(parsed.mentionedOperators).toEqual(ids);
    expect(parsed.missingFromSquad).toEqual([main, OPERATOR_ID.last_rite]);
    expect(parsed.detectedScenario).toBe("hot_burst");
    expect(parsed.detectedMainControl).toBe(main);
    expect(parseRotationText(JSON.stringify(program), squad).program).toEqual(program);
  });

  it("uses the full 100 to 20000 ms hold range", () => {
    const parsed = parseRotationText("停手0s > 等0.1s > 等17s > 等22s", squad);
    expect(parsed.program.map((i) => i.holdMs)).toEqual([100, 100, 17000, 20000]);
  });

  it("round-trips after_final_strike cueValue >= 2, ordered text squad, u8 loopRound, and purrchena_headbutt", () => {
    const purSquad = [OPERATOR_ID.purrchena, OPERATOR_ID.si, OPERATOR_ID.last_rite, OPERATOR_ID.tangtang]
      .map((operatorId) => ({ operatorId }));
    const specialProg: ProgramInstruction[] = [
      {
        slot: 0,
        operatorId: OPERATOR_ID.purrchena,
        action: "battle",
        section: "charge_loop",
        loopRound: 1,
        cue: "after_final_strike",
        cueValue: 2,
      },
      {
        slot: 0,
        operatorId: OPERATOR_ID.purrchena,
        action: "battle",
        formId: "purrchena_headbutt",
        section: "charge_loop",
        loopRound: 1,
        cue: "on_ready",
        cueValue: 0,
      },
    ];
    const text = formatProgramBlueprint(specialProg, purSquad, OPERATOR_ID.purrchena, "sustained");
    expect(text).toContain("@重击2次后");
    expect(text).toContain(`${OPERATOR_META[OPERATOR_ID.purrchena].name}头槌`);

    // Import into reversed squad: text header restores ordered detectedSquad
    const reversed = [...purSquad].reverse();
    const parsed = parseRotationText(text, reversed);
    expect(parsed.unparsedTokens).toEqual([]);
    expect(parsed.detectedSquad).toEqual(purSquad.map((s) => s.operatorId));
    expect(parsed.program).toEqual(specialProg);

    const syncedPlan = resolveRotationImportSquad(
      parsed,
      reversed.map((s) => s.operatorId),
      true,
    );
    expect(syncedPlan.canSyncSquad).toBe(true);
    expect(syncedPlan.targetSquad).toEqual(purSquad.map((s) => s.operatorId));
    expect(syncedPlan.reindexedProgram.map((i) => i.slot)).toEqual([0, 0]);

    const hugeRound = parseRotationText(`充能第 999999 轮: ${OPERATOR_META[OPERATOR_ID.si].name}战技`, squad);
    expect(hugeRound.program[0]?.loopRound).toBe(255);
  });

  it("blocks importing actions for operators missing from the final squad", () => {
    const currentSquadIds = squad.map((s) => s.operatorId);
    const externalText = `${OPERATOR_META[OPERATOR_ID.perlica].name}战技`;
    const parsed = parseRotationText(externalText, squad);
    expect(parsed.missingFromSquad).toEqual([OPERATOR_ID.perlica]);

    const blockedPlan = resolveRotationImportSquad(parsed, currentSquadIds, false);
    expect(blockedPlan.missingInstructionOperators).toEqual([OPERATOR_ID.perlica]);
    expect(blockedPlan.reindexedProgram).toEqual([]);

    const syncedPlan = resolveRotationImportSquad(parsed, currentSquadIds, true);
    expect(syncedPlan.missingInstructionOperators).toEqual([]);
    expect(syncedPlan.targetSquad).toContain(OPERATOR_ID.perlica);
    expect(syncedPlan.reindexedProgram[0]).toMatchObject({
      operatorId: OPERATOR_ID.perlica,
      slot: syncedPlan.targetSquad.indexOf(OPERATOR_ID.perlica),
    });
  });

  it("normalizes legacy end_takeover hold JSON to 1500ms custom_duration with an explicit warning", () => {
    const legacyJson = JSON.stringify({
      version: 1,
      scenario: "sustained",
      mainControlOperatorId: OPERATOR_ID.si,
      squad: squad.map((s) => s.operatorId),
      program: [
        {
          slot: 0,
          operatorId: OPERATOR_ID.si,
          action: "hold",
          holdKind: "end_takeover",
          cue: "immediate",
          cueValue: 0,
          section: "charge_loop",
          loopRound: 1,
        },
      ],
    });
    const parsed = parseRotationText(legacyJson, squad);
    expect(parsed.warnings).toHaveLength(1);
    expect(parsed.warnings[0]).toContain("end_takeover");
    expect(parsed.program[0]).toMatchObject({
      action: "hold",
      holdKind: "custom_duration",
      holdMs: 1500,
    });
    const reExported = formatProgramBlueprint(parsed.program, squad, OPERATOR_ID.si, "sustained");
    expect(reExported).toContain("等待1.5s");
    const roundTripped = parseRotationText(reExported, squad);
    expect(roundTripped.program[0]).toMatchObject({
      action: "hold",
      holdKind: "custom_duration",
      holdMs: 1500,
    });
  });

  it("preserves (Xs) duration on hold keywords while stripping explanatory parentheses on all other actions", () => {
    const annotatedSquad = [
      OPERATOR_ID.yvonne,
      OPERATOR_ID.tangtang,
      OPERATOR_ID.kay,
      OPERATOR_ID.arcane,
    ].map((operatorId) => ({ operatorId }));
    const yv = OPERATOR_META[OPERATOR_ID.yvonne].name;
    const tt = OPERATOR_META[OPERATOR_ID.tangtang].name;
    const kay = OPERATOR_META[OPERATOR_ID.kay].name;
    const ar = OPERATOR_META[OPERATOR_ID.arcane].name;

    const annotatedText = [
      `充能第 1 轮: ${kay}战技(收武挂自然) > ${kay}拾取(+1.1s, 主控走位) > 停手(2.4s) > 等待 (1.8秒) > hold(0.9s)`,
      `爆发轴: ${ar}终结(破晦阵 15s, 需2重击) > ${yv}终结(切主控 7.0s → 自动重击) > ${tt}终结 (铺4s水阵/待下落) > ${yv}下落(水阵内)@领域内 > (驻场收尾 +3.0s)`,
    ].join("\n");

    const parsed = parseRotationText(annotatedText, annotatedSquad, OPERATOR_ID.yvonne);
    expect(parsed.unparsedTokens).toEqual([]);
    expect(parsed.program).toEqual([
      { slot: 2, operatorId: OPERATOR_ID.kay, action: "battle", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 1, formId: undefined, holdKind: undefined, holdMs: undefined },
      { slot: 2, operatorId: OPERATOR_ID.kay, action: "pickup", cue: "on_ready", cueValue: 0, section: "charge_loop", loopRound: 1, formId: undefined, holdKind: undefined, holdMs: undefined },
      { slot: 0, operatorId: OPERATOR_ID.yvonne, action: "hold", cue: "immediate", cueValue: 0, section: "charge_loop", loopRound: 1, formId: undefined, holdKind: "custom_duration", holdMs: 2400 },
      { slot: 0, operatorId: OPERATOR_ID.yvonne, action: "hold", cue: "immediate", cueValue: 0, section: "charge_loop", loopRound: 1, formId: undefined, holdKind: "custom_duration", holdMs: 1800 },
      { slot: 0, operatorId: OPERATOR_ID.yvonne, action: "hold", cue: "immediate", cueValue: 0, section: "charge_loop", loopRound: 1, formId: undefined, holdKind: "custom_duration", holdMs: 900 },
      { slot: 3, operatorId: OPERATOR_ID.arcane, action: "ultimate", cue: "on_ready", cueValue: 0, section: "burst_payoff", loopRound: 0, formId: undefined, holdKind: undefined, holdMs: undefined },
      { slot: 0, operatorId: OPERATOR_ID.yvonne, action: "ultimate", cue: "on_ready", cueValue: 0, section: "burst_payoff", loopRound: 0, formId: undefined, holdKind: undefined, holdMs: undefined },
      { slot: 1, operatorId: OPERATOR_ID.tangtang, action: "ultimate", cue: "on_ready", cueValue: 0, section: "burst_payoff", loopRound: 0, formId: undefined, holdKind: undefined, holdMs: undefined },
      { slot: 0, operatorId: OPERATOR_ID.yvonne, action: "plunge", cue: "inside_field", cueValue: 0, section: "burst_payoff", loopRound: 0, formId: undefined, holdKind: undefined, holdMs: undefined },
    ]);
  });

  it("round-trips SwitchController in text and JSON and parses 切<干员> / 切换主控 aliases", () => {
    const zfySquad = [
      OPERATOR_ID.perlica,
      OPERATOR_ID.zhuang_fangyi,
      OPERATOR_ID.arclight,
      OPERATOR_ID.laevatain,
    ].map((operatorId) => ({ operatorId }));
    const per = OPERATOR_META[OPERATOR_ID.perlica].name;
    const zfy = OPERATOR_META[OPERATOR_ID.zhuang_fangyi].name;

    const prog: ProgramInstruction[] = [
      { slot: 0, operatorId: OPERATOR_ID.perlica, action: "battle", section: "charge_loop", loopRound: 1, cue: "on_ready", cueValue: 0 },
      { slot: 1, operatorId: OPERATOR_ID.zhuang_fangyi, action: "ultimate", section: "burst_payoff", loopRound: 0, cue: "on_ready", cueValue: 0 },
      { slot: 1, operatorId: OPERATOR_ID.zhuang_fangyi, action: "switch_controller", section: "burst_payoff", loopRound: 0, cue: "immediate", cueValue: 0 },
      { slot: 1, operatorId: OPERATOR_ID.zhuang_fangyi, action: "battle", section: "burst_payoff", loopRound: 0, cue: "on_ready", cueValue: 0 },
      { slot: 0, operatorId: OPERATOR_ID.perlica, action: "switch_controller", section: "burst_payoff", loopRound: 0, cue: "on_ready", cueValue: 0 },
    ];

    const blueprint = formatProgramBlueprint(prog, zfySquad, OPERATOR_ID.perlica, "sustained");
    expect(blueprint).toContain(`${zfy}切主控@立即`);
    expect(blueprint).toContain(`${per}切主控`);

    const roundTripped = parseRotationText(blueprint, zfySquad, OPERATOR_ID.perlica);
    expect(roundTripped.unparsedTokens).toEqual([]);
    expect(roundTripped.program).toEqual(prog);

    const aliasText = `爆发轴: 切${zfy} > ${per}切换主控 > 切主控 ${zfy}@重击后 > 切42`;
    const aliasParsed = parseRotationText(aliasText, zfySquad, OPERATOR_ID.perlica);
    expect(aliasParsed.unparsedTokens).toEqual([]);
    expect(aliasParsed.program.map((p) => [p.operatorId, p.action, p.cue])).toEqual([
      [OPERATOR_ID.zhuang_fangyi, "switch_controller", "on_ready"],
      [OPERATOR_ID.perlica, "switch_controller", "on_ready"],
      [OPERATOR_ID.zhuang_fangyi, "switch_controller", "after_final_strike"],
      [OPERATOR_ID.laevatain, "switch_controller", "on_ready"],
    ]);
  });

  it("preserves pinnedMainControl === null and solveContextSignature on export -> import round-trip", () => {
    const prev = stateForPreset("cryst_si_last_rite");
    expect(prev.pinnedMainControl).toBeNull();
    const prevSig = solveContextSignature(prev, buildCombatSolveRequest(prev));
    const solvedMain = prev.squad[0].operatorId;
    const squadIds = prev.squad.map((s) => s.operatorId);

    const exported = formatProgramBlueprint(program.slice(0, 2), prev.squad, solvedMain, prev.scenario);
    const parsed = parseRotationText(`${exported} > ${OPERATOR_META[prev.squad[1].operatorId].name}切主控(驻场强普)`, prev.squad, solvedMain);
    expect(parsed.unparsedTokens).toEqual([]);
    expect(parsed.detectedMainControl).toBe(solvedMain);

    const nextPinned = resolveImportedPinnedMainControl({
      prevPinnedMainControl: prev.pinnedMainControl,
      prevSquad: squadIds,
      nextSquad: squadIds,
      prevScenario: prev.scenario,
      nextScenario: parsed.detectedScenario ?? prev.scenario,
      activeMainControlId: solvedMain,
      detectedMainControl: parsed.detectedMainControl,
    });
    expect(nextPinned).toBeNull();

    const importedState = { ...prev, pinnedMainControl: nextPinned, customProgram: parsed.program };
    expect(solveContextSignature(importedState, buildCombatSolveRequest(importedState))).toBe(prevSig);

    // Explicit header change to a different main controller still pins the new controller
    const otherMain = prev.squad[2].operatorId;
    expect(
      resolveImportedPinnedMainControl({
        prevPinnedMainControl: null,
        prevSquad: squadIds,
        nextSquad: squadIds,
        prevScenario: prev.scenario,
        nextScenario: prev.scenario,
        activeMainControlId: solvedMain,
        detectedMainControl: otherMain,
      }),
    ).toBe(otherMain);
  });

  it("parses ardelia_pickup official label & aliases alongside kay_pickup and bare 拾取 when unambiguous", () => {
    const dualPickupSquad = [
      OPERATOR_ID.typhoeus,
      OPERATOR_ID.kay,
      OPERATOR_ID.gilberta,
      OPERATOR_ID.ardelia,
    ].map((operatorId) => ({ operatorId }));
    const ardName = OPERATOR_META[OPERATOR_ID.ardelia].name;

    const dualParsed = parseRotationText(
      `充能第 1 轮: 顺路拾武捡点心 > 触碰多利影子 > ${ardName}触碰多利影子 > 多利影子 > 捡影子 > 碰影子 > 捡蜜饼`,
      dualPickupSquad,
      OPERATOR_ID.typhoeus,
    );
    expect(dualParsed.unparsedTokens).toEqual([]);
    expect(dualParsed.program.map((p) => [p.operatorId, p.action])).toEqual([
      [OPERATOR_ID.kay, "pickup"],
      [OPERATOR_ID.ardelia, "pickup"],
      [OPERATOR_ID.ardelia, "pickup"],
      [OPERATOR_ID.ardelia, "pickup"],
      [OPERATOR_ID.ardelia, "pickup"],
      [OPERATOR_ID.ardelia, "pickup"],
      [OPERATOR_ID.kay, "pickup"],
    ]);

    // Bare "拾取" is rejected when both Kay and Ardelia are in the squad (ambiguous)
    const ambigBare = parseRotationText("拾取", dualPickupSquad, OPERATOR_ID.typhoeus);
    expect(ambigBare.program).toEqual([]);
    expect(ambigBare.unparsedTokens).toEqual(["拾取"]);

    // Bare "拾取" resolves cleanly when Ardelia is the sole pickup operator in squad
    const ardeliaOnlySquad = [
      OPERATOR_ID.laevatain,
      OPERATOR_ID.wulfgard,
      OPERATOR_ID.antal,
      OPERATOR_ID.ardelia,
    ].map((operatorId) => ({ operatorId }));
    const ardBare = parseRotationText("触碰多利影子 > 拾取", ardeliaOnlySquad, OPERATOR_ID.laevatain);
    expect(ardBare.unparsedTokens).toEqual([]);
    expect(ardBare.program.map((p) => [p.operatorId, p.action])).toEqual([
      [OPERATOR_ID.ardelia, "pickup"],
      [OPERATOR_ID.ardelia, "pickup"],
    ]);

    // Bare "拾取" resolves cleanly when Kay is the sole pickup operator in squad
    const kayOnlySquad = [
      OPERATOR_ID.typhoeus,
      OPERATOR_ID.kay,
      OPERATOR_ID.arcane,
      OPERATOR_ID.liino,
    ].map((operatorId) => ({ operatorId }));
    const kayBare = parseRotationText("拾取", kayOnlySquad, OPERATOR_ID.typhoeus);
    expect(kayBare.unparsedTokens).toEqual([]);
    expect(kayBare.program.map((p) => [p.operatorId, p.action])).toEqual([
      [OPERATOR_ID.kay, "pickup"],
    ]);
  });
});
