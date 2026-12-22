import { describe, expect, it } from "vitest";
import { buildEfkitArchive, parseImportedArchive } from "#lib/domains/archive";
import { createDefaultCombatState } from "#lib/domains/combat/state";
import { parseRiicWebImport } from "#lib/domains/dijiang/riic-import";
import { defaultDijiangConfig } from "#lib/domains/dijiang/types";
import { defaultEssenceState } from "#lib/domains/essence/catalog";
import { OPERATOR_ID, OPERATOR_META } from "#lib/domains/operators/operators.gen";
import { createGoalForOperator, defaultPlannerState } from "#lib/domains/planner/goal";
import { createDefaultProfileRoster } from "#lib/domains/roster/profile";

describe("archive export/import & RIIC-Web import adapter", () => {
  it("round-trips full efkit-archive v2 losslessly", () => {
    const roster = createDefaultProfileRoster("maxed");
    roster[OPERATOR_ID.laevatain] = {
      ...roster[OPERATOR_ID.laevatain],
      level: 85,
      skills: [10, 12, 11, 12],
    };
    const goal = createGoalForOperator(OPERATOR_ID.laevatain, "grad_90", roster[OPERATOR_ID.laevatain]);
    const snapshot = {
      roster,
      inventory: { item_gold: 42.5, item_expcard_stage1_high: 120 },
      dijiang: {
        ...defaultDijiangConfig(),
        assist: true,
        mfg: ["op_exp", "op_exp"] as ["op_exp", "op_exp"],
      },
      planner: { ...defaultPlannerState(), goals: [goal], dailySanity: 240 },
      essence: {
        ...defaultEssenceState(["wpn_sword_0006"]),
        graduatedWeaponIds: ["wpn_sword_0006"],
        mode: "raw" as const,
        initialized: true,
      },
      combat: createDefaultCombatState(roster),
    };

    const exported = buildEfkitArchive(snapshot);
    expect(exported.kind).toBe("efkit-archive");
    expect(exported.version).toBe(2);

    const parsed = parseImportedArchive(JSON.stringify(exported), {
      ...snapshot,
      inventory: {},
      dijiang: defaultDijiangConfig(),
      planner: defaultPlannerState(),
    });
    expect(parsed.snapshot.inventory).toEqual(snapshot.inventory);
    expect(parsed.snapshot.dijiang.assist).toBe(true);
    expect(parsed.snapshot.dijiang.mfg).toEqual(["op_exp", "op_exp"]);
    expect(parsed.snapshot.planner.goals.length).toBe(1);
    expect(parsed.snapshot.planner.goals[0].operatorId).toBe(OPERATOR_ID.laevatain);
    expect(parsed.snapshot.essence.mode).toBe("raw");
    expect(parsed.snapshot.roster[OPERATOR_ID.laevatain].level).toBe(85);
  });

  it("imports RIIC-Web v1 workspace JSON via dedicated adapter", () => {
    const riicPayload = {
      version: 1,
      operators: [
        { name: OPERATOR_META[OPERATOR_ID.laevatain].name, elite: 4 },
        { name: OPERATOR_META[OPERATOR_ID.perlica].name, elite: 3 },
      ],
      options: {
        mfg: "2干员",
        levels: { center: 5, mfg1: 3, mfg2: 2, grow: 3, guest: 3 },
        grow: { 晶植: 4, 菌类: 3, 矿物: 2 },
        assist: true,
      },
    };
    const res = parseRiicWebImport(riicPayload);
    expect(res).toBeTruthy();
    expect(res!.operators?.length).toBe(2);
    expect(res!.configPatch?.mfg).toEqual(["op_exp", "op_exp"]);
    expect(res!.configPatch?.grow).toEqual({ crystal: 4, fungus: 3, mineral: 2 });
    expect(res!.configPatch?.assist).toBe(true);

    expect(() => parseImportedArchive("{not-json", {
      roster: createDefaultProfileRoster("maxed"),
      inventory: {},
      dijiang: defaultDijiangConfig(),
      planner: defaultPlannerState(),
      essence: defaultEssenceState(),
      combat: createDefaultCombatState(),
    })).toThrow();
  });
});
