import { describe, expect, it } from "vitest";
import type { ProgramInstruction } from "#lib/domains/combat/api.gen";
import { formatProgramBlueprint, formatProgramJson } from "#lib/domains/combat/rotation-io/formatter";
import { parseRotationText } from "#lib/domains/combat/rotation-io/parser";
import { OPERATOR_ID, OPERATOR_META } from "#lib/domains/operators/operators.gen";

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
  { ...base, loopRound: 2, action: "ultimate_p2", cue: "after_p2_open" },
  { ...base, section: "charge_tail", loopRound: 2, formId: "arcane_detonate", cue: "inside_field" },
  { ...base, section: "burst_payoff", loopRound: 0, action: "hold", cue: "immediate", holdKind: "custom_duration", holdMs: 18345 },
  { ...base, section: "burst_payoff", loopRound: 0, action: "ultimate" },
];

describe("rotation exchange", () => {
  it("retains one-based rounds, explicit ultimate phases and cue conditions in text", () => {
    const text = formatProgramBlueprint(program, squad, main, "timed");
    expect(text).toContain("充能第 1 轮:");
    expect(text).toContain("充能第 2 轮:");
    expect(text).not.toContain("第 3 轮");
    for (const suffix of ["重击后", "附着4层", "破防3层", "领域内", "二段解锁", "立即"]) {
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
});
