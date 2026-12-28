import { describe, expect, it } from "vitest";
import { buildEfkitArchive, parseImportedArchive } from "#lib/domains/archive";
import { createDefaultCombatState } from "#lib/domains/combat/state";
import { parseRiicWebImport } from "#lib/domains/dijiang/riic-import";
import { defaultDijiangConfig, sanitizeDijiangConfig } from "#lib/domains/dijiang/config";
import {
  formatDijiangError,
  formatDijiangGoal,
  formatDijiangNote,
  formatDijiangRoom,
  formatGrowOutputName,
  formatMoodState,
} from "#lib/i18n/dijiang";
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
        locks: [
          {
            room_key: "reception" as const,
            hour: 12,
            locked_a: [OPERATOR_ID.laevatain],
            locked_b: [],
          },
        ],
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
    expect(parsed.snapshot.dijiang.locks).toEqual([
      {
        room_key: "reception",
        hour: 12,
        locked_a: [OPERATOR_ID.laevatain],
        locked_b: [],
      },
    ]);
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

  it("validates structured RoomKey locks and formats Dijiang i18n labels/diagnostics", () => {
    const cfg = sanitizeDijiangConfig({
      locks: [
        { room_key: "control_center", hour: 10, locked_a: [OPERATOR_ID.laevatain], locked_b: ["invalid_id"] },
        { room_key: "center", hour: 12, locked_a: [OPERATOR_ID.perlica], locked_b: [] },
      ],
    });
    expect(cfg.locks).toEqual([
      { room_key: "control_center", hour: 10, locked_a: [OPERATOR_ID.laevatain], locked_b: [] },
    ]);

    expect(formatDijiangRoom("control_center")).toBe("总控中枢");
    expect(formatDijiangRoom("reception")).toBe("会客室");
    expect(formatDijiangRoom("manufacture1")).toBe("制造舱 Ⅰ");
    expect(formatDijiangGoal("crystal")).toBe("晶植");
    expect(formatGrowOutputName("crystal", "gold")).toBe("金色晶植");
    expect(formatMoodState("burnout")).toBe("心情耗尽");
    expect(
      formatDijiangError({
        code: "duplicate_locked_operator",
        room: "reception",
        operator_id: OPERATOR_ID.laevatain,
      }),
    ).toContain(OPERATOR_META[OPERATOR_ID.laevatain].name);
    expect(
      formatDijiangNote({
        code: "room_exceeds_slots",
        room: "manufacture1",
        limit: 3,
      }),
    ).toContain("制造舱 Ⅰ");
  });

  it("A-P0-1: rejects unsupported archive versions, malformed non-empty sections, and all-invalid RIIC payloads", () => {
    const roster = createDefaultProfileRoster("maxed");
    const current = {
      roster,
      inventory: { item_gold: 42.5 },
      dijiang: { ...defaultDijiangConfig(), assist: true },
      planner: defaultPlannerState(),
      essence: defaultEssenceState(["wpn_sword_0006"]),
      combat: createDefaultCombatState(roster),
    };

    // Unsupported version 99
    expect(() =>
      parseImportedArchive(
        JSON.stringify({
          kind: "efkit-archive",
          version: 99,
          inventory: { item_gold: "bad" },
          planner: { goals: [null] },
        }),
        current,
      ),
    ).toThrow(/版本/);

    // Version 2 with all-malformed non-empty inventory
    expect(() =>
      parseImportedArchive(
        JSON.stringify({
          kind: "efkit-archive",
          version: 2,
          inventory: { item_gold: "bad" },
        }),
        current,
      ),
    ).toThrow(/材料仓库/);

    // Version 2 with all-malformed non-empty planner goals
    expect(() =>
      parseImportedArchive(
        JSON.stringify({
          kind: "efkit-archive",
          version: 2,
          planner: { goals: [null] },
        }),
        current,
      ),
    ).toThrow(/养成规划/);

    // Version 2 with malformed non-empty essence weapon IDs
    expect(() =>
      parseImportedArchive(
        JSON.stringify({
          kind: "efkit-archive",
          version: 2,
          essence: { selectedWeaponIds: ["constructor"] },
        }),
        current,
      ),
    ).toThrow(/基质联刷/);

    // Version 2 with empty/malformed roster object
    expect(() =>
      parseImportedArchive(
        JSON.stringify({
          kind: "efkit-archive",
          version: 2,
          roster: {},
        }),
        current,
      ),
    ).toThrow(/干员名册/);

    // Malformed RIIC payload with non-empty all-invalid operators
    expect(() =>
      parseImportedArchive(
        JSON.stringify({ version: 2, operators: [{ id: "bad" }] }),
        current,
      ),
    ).toThrow();

    // Explicitly empty inventory `{}` and explicitly empty goals `[]` ARE allowed
    const explicitEmpty = parseImportedArchive(
      JSON.stringify({
        kind: "efkit-archive",
        version: 2,
        inventory: {},
        planner: { goals: [], dailySanity: 200, includeBaseOutput: true },
      }),
      current,
    );
    expect(explicitEmpty.snapshot.inventory).toEqual({});
    expect(explicitEmpty.snapshot.planner.goals).toEqual([]);
    expect(explicitEmpty.snapshot.dijiang.assist).toBe(true);
  });

  it("P2-8: migrates basic < v10 combat squad/preset fields with clear warning and omits 连携排轴 when unmigratable", () => {
    const roster = createDefaultProfileRoster("maxed");
    const baseCombat = createDefaultCombatState(roster);
    const current = {
      roster,
      inventory: {},
      dijiang: defaultDijiangConfig(),
      planner: defaultPlannerState(),
      essence: defaultEssenceState(["wpn_sword_0006"]),
      combat: baseCombat,
    };

    const customSquad = [
      { ...baseCombat.squad[0], operatorId: OPERATOR_ID.yvonne },
      { ...baseCombat.squad[1], operatorId: OPERATOR_ID.tangtang },
      { ...baseCombat.squad[2], operatorId: OPERATOR_ID.xaihi },
      { ...baseCombat.squad[3], operatorId: OPERATOR_ID.arcane },
    ];
    const migrated = parseImportedArchive(
      JSON.stringify({
        kind: "efkit-archive",
        version: 2,
        combat: {
          version: 9,
          presetId: "cryst_yvonne_freeze",
          scenario: "timed",
          timedSeconds: 60,
          squad: customSquad,
          customProgram: [{ slot: 0, operatorId: OPERATOR_ID.yvonne, action: "battle" }],
        },
      }),
      current,
    );
    expect(migrated.snapshot.combat.version).toBe(10);
    expect(migrated.snapshot.combat.presetId).toBe("cryst_yvonne_freeze");
    expect(migrated.snapshot.combat.scenario).toBe("timed");
    expect(migrated.snapshot.combat.timedSeconds).toBe(60);
    expect(migrated.snapshot.combat.squad.map((s) => s.operatorId)).toEqual([
      OPERATOR_ID.yvonne,
      OPERATOR_ID.tangtang,
      OPERATOR_ID.xaihi,
      OPERATOR_ID.arcane,
    ]);
    expect(migrated.snapshot.combat.customProgram).toBeNull();
    expect(migrated.importedSections).toContain("连携排轴");
    expect(migrated.warnings?.length).toBeGreaterThan(0);
    expect(migrated.summary).toContain("旧版");

    // Empty/unsupported legacy combat payload omits 连携排轴 from importedSections and warns about reset
    const unmigratable = parseImportedArchive(
      JSON.stringify({
        kind: "efkit-archive",
        version: 2,
        inventory: { item_gold: 12.5 },
        combat: { version: 8 },
      }),
      current,
    );
    expect(unmigratable.importedSections).toEqual(["材料仓库"]);
    expect(unmigratable.importedSections).not.toContain("连携排轴");
    expect(unmigratable.warnings?.length).toBeGreaterThan(0);
    expect(unmigratable.summary).toContain("重置");
  });
});
