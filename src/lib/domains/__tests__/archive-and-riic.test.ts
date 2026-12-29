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
import {
  createDefaultProfileRoster,
  projectProfileToCombatRoster,
} from "#lib/domains/roster/profile";
import { createDefaultWeaponProgressMap } from "#lib/domains/roster/weapons";

describe("archive export/import & RIIC-Web import adapter", () => {
  it("round-trips full efkit-archive v2 losslessly", () => {
    const roster = createDefaultProfileRoster("maxed");
    const weapons = createDefaultWeaponProgressMap("maxed");
    weapons["wpn_sword_0006"] = {
      weaponId: "wpn_sword_0006",
      owned: true,
      breakStage: 4,
      level: 85,
      ranks: [9, 9, 6],
    };
    roster[OPERATOR_ID.laevatain] = {
      ...roster[OPERATOR_ID.laevatain],
      level: 85,
      potential: 3,
      skills: [10, 12, 11, 12],
    };
    const goal = createGoalForOperator(
      OPERATOR_ID.laevatain,
      "grad_90",
      roster[OPERATOR_ID.laevatain],
      weapons,
    );
    const snapshot = {
      roster,
      weapons,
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
      combat: createDefaultCombatState(projectProfileToCombatRoster(roster, weapons)),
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
    expect(parsed.snapshot.roster[OPERATOR_ID.laevatain].potential).toBe(3);
    expect(parsed.snapshot.weapons["wpn_sword_0006"]).toEqual({
      weaponId: "wpn_sword_0006",
      owned: true,
      breakStage: 4,
      level: 85,
      ranks: [9, 9, 6],
    });
  });

  it("sanitizes imported weapons, prunes unowned & non-ship locks, and rounds non-gold inventory to integers", () => {
    const baseRoster = createDefaultProfileRoster("fresh");
    const baseWeapons = createDefaultWeaponProgressMap("fresh");
    const current = {
      roster: baseRoster,
      weapons: baseWeapons,
      inventory: {},
      dijiang: defaultDijiangConfig(),
      planner: defaultPlannerState(),
      essence: defaultEssenceState(),
      combat: createDefaultCombatState(),
    };
    const incoming = {
      kind: "efkit-archive",
      version: 2,
      roster: {
        [OPERATOR_ID.laevatain]: {
          id: OPERATOR_ID.laevatain,
          owned: true,
          elite: 4,
          level: 88,
          potential: 2,
          skills: [9, 12, 9, 12],
          weaponId: "wpn_sword_0006",
        },
        [OPERATOR_ID.yvonne]: {
          id: OPERATOR_ID.yvonne,
          owned: false,
        },
      },
      weapons: {
        wpn_sword_0006: {
          weaponId: "wpn_sword_0006",
          breakStage: 0,
          level: 72, // forces breakStage >= 3
          ranks: [9, 9, 5],
        },
      },
      inventory: {
        item_gold: 12.34,
        item_expcard_stage1_high: 9.7,
      },
      dijiang: {
        ...defaultDijiangConfig(),
        locks: [
          {
            room_key: "reception",
            hour: 12,
            locked_a: [OPERATOR_ID.laevatain, OPERATOR_ID.yvonne, OPERATOR_ID.endministrator],
            locked_b: [],
          },
        ],
      },
    };
    const parsed = parseImportedArchive(JSON.stringify(incoming), current);
    expect(parsed.snapshot.weapons["wpn_sword_0006"]).toEqual({
      weaponId: "wpn_sword_0006",
      owned: true,
      breakStage: 3,
      level: 72,
      ranks: [9, 9, 5],
    });
    expect(parsed.snapshot.inventory).toEqual({
      item_gold: 12.3,
      item_expcard_stage1_high: 10,
    });
    expect(parsed.snapshot.dijiang.locks).toEqual([
      {
        room_key: "reception",
        hour: 12,
        locked_a: [OPERATOR_ID.laevatain],
        locked_b: [],
      },
    ]);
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
      weapons: createDefaultWeaponProgressMap("maxed"),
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
    const weapons = createDefaultWeaponProgressMap("maxed");
    const current = {
      roster,
      weapons,
      inventory: { item_gold: 42.5 },
      dijiang: { ...defaultDijiangConfig(), assist: true },
      planner: defaultPlannerState(),
      essence: defaultEssenceState(["wpn_sword_0006"]),
      combat: createDefaultCombatState(projectProfileToCombatRoster(roster, weapons)),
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
    ).toThrow(/基质刷取/);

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

  it("rejects unsupported archive version and non-v10 combat section", () => {
    const roster = createDefaultProfileRoster("maxed");
    const weapons = createDefaultWeaponProgressMap("maxed");
    const current = {
      roster,
      weapons,
      inventory: {},
      dijiang: defaultDijiangConfig(),
      planner: defaultPlannerState(),
      essence: defaultEssenceState(["wpn_sword_0006"]),
      combat: createDefaultCombatState(projectProfileToCombatRoster(roster, weapons)),
    };

    expect(() =>
      parseImportedArchive(
        JSON.stringify({ kind: "efkit-archive", version: 1, inventory: {} }),
        current,
      ),
    ).toThrow(/版本/);

    expect(() =>
      parseImportedArchive(
        JSON.stringify({
          kind: "efkit-archive",
          version: 2,
          combat: { version: 9 },
        }),
        current,
      ),
    ).toThrow(/版本/);
  });
});
