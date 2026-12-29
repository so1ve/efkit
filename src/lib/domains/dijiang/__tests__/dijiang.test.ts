import { describe, expect, it } from "vitest";
import { sampleMoodCurveAt } from "#lib/domains/dijiang/mood";
import {
  formatClockHour,
  formatClockTime,
  getRoomShiftTimes,
  normalizeShiftStartHour,
} from "#lib/domains/dijiang/shift-time";
import { parseRiicWebImport } from "#lib/domains/dijiang/riic-import";
import {
  allocateGrowPlot,
  defaultDijiangConfig,
  filterLocksByOwnedOperators,
  hasDuplicateRoomLocks,
  sanitizeDijiangConfig,
} from "#lib/domains/dijiang/config";
import type {
  DijiangSolveOutput,
  OperatorMoodCurve,
  RoomLock,
} from "#lib/domains/dijiang/types";
import { OPERATOR_ID } from "#lib/domains/operators/operators.gen";
import {
  buildManualAssignments,
  pruneLocksForAssignments,
  swapOperatorInAssignments,
  toggleOperatorLockInList,
} from "../../../../routes/dijiang/schedule-actions";

describe("dijiang config sanitization, RIIC import & mood sampling", () => {
  it("caps grow plot sum to levels.grow * 3 and deduplicates room/operator locks", () => {
    const capped = sanitizeDijiangConfig({
      levels: { center: 5, mfg1: 3, mfg2: 3, grow: 1, guest: 3 },
      grow: { crystal: 9, fungus: 2, mineral: 2 },
    });
    expect(capped.grow).toEqual({ crystal: 3, fungus: 0, mineral: 0 });
    expect(capped.grow.crystal + capped.grow.fungus + capped.grow.mineral).toBeLessThanOrEqual(
      capped.levels.grow * 3,
    );

    const disabledGrow = sanitizeDijiangConfig({
      levels: { center: 5, mfg1: 3, mfg2: 3, grow: 0, guest: 3 },
      grow: { crystal: 5, fungus: 2, mineral: 2 },
    });
    expect(disabledGrow.grow).toEqual({ crystal: 0, fungus: 0, mineral: 0 });

    const rawLocks = [
      {
        room_key: "reception",
        hour: 13,
        locked_a: [OPERATOR_ID.arclight, OPERATOR_ID.arclight],
        locked_b: [OPERATOR_ID.perlica],
      },
      {
        room_key: "reception",
        hour: 8,
        locked_a: [OPERATOR_ID.laevatain],
        locked_b: [],
      },
      {
        room_key: "manufacture1",
        hour: 12,
        locked_a: [OPERATOR_ID.arclight, OPERATOR_ID.laevatain],
        locked_b: [],
      },
    ];
    expect(hasDuplicateRoomLocks(rawLocks)).toBe(true);
    const deduped = sanitizeDijiangConfig({ locks: rawLocks });
    expect(deduped.locks).toEqual([
      {
        room_key: "reception",
        hour: 13,
        locked_a: [OPERATOR_ID.arclight],
        locked_b: [OPERATOR_ID.perlica],
      },
      {
        room_key: "manufacture1",
        hour: 12,
        locked_a: [OPERATOR_ID.laevatain],
        locked_b: [],
      },
    ]);
  });

  it("rejects all-invalid RIIC operator payloads and omits absent config fields from patches", () => {
    // Regression A02: non-empty all-invalid operators must return null, never []
    expect(
      parseRiicWebImport({
        version: 2,
        operators: [{ id: "bad_operator_id" }],
      }),
    ).toBeNull();

    // Version 2 with only operators must NOT emit a configPatch that overwrites assist/mfg/levels
    const rosterOnly = parseRiicWebImport({
      version: 2,
      operators: [{ id: OPERATOR_ID.laevatain, elite: 4 }],
    });
    expect(rosterOnly).not.toBeNull();
    expect(rosterOnly!.operators?.map((o) => o.id)).toEqual([OPERATOR_ID.laevatain]);
    expect(rosterOnly!.configPatch).toBeUndefined();

    // Partial top-level config only patches fields actually present and caps grow by levels.grow * 3
    const partial = parseRiicWebImport({
      version: 2,
      operators: [{ id: OPERATOR_ID.perlica, elite: 4 }],
      levels: { center: 5, mfg1: 3, mfg2: 3, grow: 1, guest: 3 },
      grow: { crystal: 9, fungus: 0, mineral: 0 },
    });
    expect(partial).not.toBeNull();
    expect(partial!.configPatch).toEqual({
      levels: { center: 5, mfg1: 3, mfg2: 3, grow: 1, guest: 3 },
      grow: { crystal: 3, fungus: 0, mineral: 0 },
    });
    expect("assist" in (partial!.configPatch ?? {})).toBe(false);

    // Reject duplicate room locks in imported workspace JSON
    expect(
      parseRiicWebImport({
        version: 2,
        operators: [{ id: OPERATOR_ID.perlica, elite: 4 }],
        locks: [
          { room_key: "reception", hour: 13, locked_a: [], locked_b: [] },
          { room_key: "reception", hour: 8, locked_a: [], locked_b: [] },
        ],
      }),
    ).toBeNull();
  });

  it("deep-clones assist payloads in buildManualAssignments so Proxies pass structuredClone", () => {
    const rawAssist = {
      points: 1,
      shift: "A" as const,
      cycle: [[OPERATOR_ID.arclight], [OPERATOR_ID.perlica]],
    };
    // Wrap assist & nested cycle arrays in Proxies simulating Svelte 5 $state proxies
    const proxiedAssist = new Proxy(rawAssist, {
      get(target, prop, receiver) {
        const val = Reflect.get(target, prop, receiver);
        if (prop === "cycle" && Array.isArray(val)) {
          return new Proxy(
            val.map((day) => new Proxy(day, {})),
            {},
          );
        }
        return val;
      },
    });
    const fakeResult: DijiangSolveOutput = {
      ok: true,
      error: null,
      nodes_visited: 1,
      centers_evaluated: 1,
      search_complete: true,
      verified: true,
      verification_notes: [],
      center: {
        hour: 12,
        a: [OPERATOR_ID.laevatain],
        b: [OPERATOR_ID.chen_qianyu],
        recovery_a: 0.16,
        recovery_b: 0.16,
        timeline: [],
        mood_curves: [],
      },
      rooms: [
        {
          room_key: "reception",
          category: "clue",
          level: 1,
          slots: 1,
          hour: 16,
          a: [OPERATOR_ID.arclight],
          b: [OPERATOR_ID.perlica],
          bonus_a: 0.4,
          bonus_b: 0.4,
          drain_a: 0.072,
          drain_b: 0.072,
          stable_a: true,
          stable_b: true,
          daily_eq_hours: 33.6,
          avg_by_kind: [["clue", 33.6]],
          converged: true,
          cycle_len: 1,
          sim_days: 2,
          assist: proxiedAssist,
          mood_curves: [],
        },
      ],
      clue_distribution: null,
      production: {
        op_exp_daily: 0,
        op_exp_sanity: 0,
        wp_exp_daily: 0,
        wp_exp_sanity: 0,
        total_exp_sanity: 0,
        clue_daily: 1.375,
        grow_items: [],
      },
    };

    const assignments = buildManualAssignments(fakeResult);
    expect(() => structuredClone(assignments)).not.toThrow();
    assignments[1].assist!.cycle[0].push(OPERATOR_ID.wulfgard);
    expect(rawAssist.cycle[0]).toEqual([OPERATOR_ID.arclight]);
  });

  it("samples mood curves with half-open [start, end) intervals without early shift swaps", () => {
    const shiftA: OperatorMoodCurve = {
      operator_id: OPERATOR_ID.arclight,
      shift: "A",
      start_mood: 1,
      min_mood: 0.136,
      end_mood: 1,
      leave_hour: null,
      assist_hour: 4.17,
      burned_out: false,
      hourly: [],
      keyframes: [
        { t: 0, mood: 1.0, state: "working" },
        { t: 4, mood: 0.712, state: "working" },
        { t: 4.169, mood: 0.7, state: "working" },
        { t: 4.17, mood: 1.0, state: "assist" },
        { t: 5, mood: 0.94, state: "working" },
        { t: 11, mood: 0.508, state: "working" },
        { t: 12, mood: 0.436, state: "resting" },
        { t: 24, mood: 1.0, state: "resting" },
      ],
    };
    const shiftB: OperatorMoodCurve = {
      operator_id: OPERATOR_ID.perlica,
      shift: "B",
      start_mood: 0.136,
      min_mood: 0.136,
      end_mood: 0.136,
      leave_hour: null,
      assist_hour: null,
      burned_out: false,
      hourly: [],
      keyframes: [
        { t: 0, mood: 0.136, state: "resting" },
        { t: 11, mood: 0.928, state: "resting" },
        { t: 12, mood: 1.0, state: "working" },
        { t: 23, mood: 0.208, state: "working" },
        { t: 24, mood: 0.136, state: "resting" },
      ],
    };

    // At 11:30 (t = 11.5): A is still working, B is still resting (no premature swap!)
    expect(sampleMoodCurveAt(shiftA, 11.5).state).toBe("working");
    expect(sampleMoodCurveAt(shiftB, 11.5).state).toBe("resting");
    expect(sampleMoodCurveAt(shiftB, 11.5).mood).toBeCloseTo(0.964, 3);

    // At 12:00 (t = 12.0): A has switched to resting, B is working (no double working!)
    expect(sampleMoodCurveAt(shiftA, 12.0).state).toBe("resting");
    expect(sampleMoodCurveAt(shiftB, 12.0).state).toBe("working");

    // Near assist_hour 4.17: 4.25 shows assist, 4.50 returns to working
    expect(sampleMoodCurveAt(shiftA, 4.25).state).toBe("assist");
    expect(sampleMoodCurveAt(shiftA, 4.5).state).toBe("working");

    // Default config sanity
    const def = defaultDijiangConfig();
    expect(def.grow.crystal + def.grow.fungus + def.grow.mineral).toBeLessThanOrEqual(
      def.levels.grow * 3,
    );
  });

  it("P0-7 & P1-12: strips locks on 0-plot GrowthChamber and prunes stale locks on manual swap & roster un-own", () => {
    // 0-plot GrowthChamber with levels.grow = 3 must ignore stale growth_chamber locks
    const zeroPlotGrowCfg = sanitizeDijiangConfig({
      levels: { center: 5, mfg1: 3, mfg2: 3, grow: 3, guest: 3 },
      grow: { crystal: 0, fungus: 0, mineral: 0 },
      locks: [
        {
          room_key: "growth_chamber",
          hour: 12,
          locked_a: [OPERATOR_ID.perlica],
          locked_b: [],
        },
        {
          room_key: "reception",
          hour: null,
          locked_a: [OPERATOR_ID.arclight],
          locked_b: [],
        },
      ],
    });
    expect(zeroPlotGrowCfg.locks).toEqual([
      {
        room_key: "reception",
        hour: null,
        locked_a: [OPERATOR_ID.arclight],
        locked_b: [],
      },
    ]);

    // Manual swap on a fully-locked 3-slot room must prune the swapped-out operator so the swapped-in operator can be locked
    const initialLocks: RoomLock[] = [
      {
        room_key: "manufacture1",
        hour: null,
        locked_a: [OPERATOR_ID.perlica, OPERATOR_ID.arclight, OPERATOR_ID.chen_qianyu],
        locked_b: [],
      },
    ];
    const assignments = [
      {
        room_key: "control_center" as const,
        hour: 12,
        a: [],
        b: [],
        assist: null,
      },
      {
        room_key: "manufacture1" as const,
        hour: 12,
        a: [OPERATOR_ID.perlica, OPERATOR_ID.arclight, OPERATOR_ID.chen_qianyu],
        b: [],
        assist: null,
      },
    ];
    const swapped = swapOperatorInAssignments(
      assignments,
      "manufacture1",
      "A",
      OPERATOR_ID.chen_qianyu,
      OPERATOR_ID.wulfgard,
    )!;
    const prunedAfterSwap = pruneLocksForAssignments(initialLocks, swapped);
    expect(prunedAfterSwap[0]?.locked_a).toEqual([OPERATOR_ID.perlica, OPERATOR_ID.arclight]);

    const afterLockNew = sanitizeDijiangConfig({
      locks: toggleOperatorLockInList(
        prunedAfterSwap,
        "manufacture1",
        "A",
        OPERATOR_ID.wulfgard,
        swapped,
      ),
    }).locks;
    expect(afterLockNew[0]?.locked_a).toEqual([
      OPERATOR_ID.perlica,
      OPERATOR_ID.arclight,
      OPERATOR_ID.wulfgard,
    ]);

    // Un-owning an operator filters them out of locks and removes empty lock entries
    const filteredOwned = filterLocksByOwnedOperators(
      afterLockNew,
      new Set([OPERATOR_ID.perlica]),
    );
    expect(filteredOwned).toEqual([
      {
        room_key: "manufacture1",
        hour: null,
        locked_a: [OPERATOR_ID.perlica],
        locked_b: [],
      },
    ]);
    expect(filterLocksByOwnedOperators(afterLockNew, new Set())).toEqual([]);
  });

  it("allocateGrowPlot honors edited plot count first and trims other kinds only when over budget", () => {
    expect(
      allocateGrowPlot({ crystal: 9, fungus: 0, mineral: 0 }, "mineral", 3, 9),
    ).toEqual({ crystal: 6, fungus: 0, mineral: 3 });

    expect(
      allocateGrowPlot({ crystal: 6, fungus: 0, mineral: 3 }, "fungus", 4, 9),
    ).toEqual({ crystal: 2, fungus: 4, mineral: 3 });

    expect(
      allocateGrowPlot({ crystal: 0, fungus: 0, mineral: 3 }, "crystal", 3, 9),
    ).toEqual({ crystal: 3, fungus: 0, mineral: 3 });

    expect(
      allocateGrowPlot({ crystal: 2, fungus: 4, mineral: 3 }, "mineral", 12, 9),
    ).toEqual({ crystal: 0, fungus: 0, mineral: 9 });
  });

  it("maps shift start hour and split hour onto 24h clock time ranges", () => {
    expect(normalizeShiftStartHour(0)).toBe(0);
    expect(normalizeShiftStartHour(24)).toBe(0);
    expect(normalizeShiftStartHour(-1)).toBe(23);
    expect(normalizeShiftStartHour(27.4)).toBe(3);
    expect(normalizeShiftStartHour("bad")).toBe(0);
    expect(normalizeShiftStartHour(Number.NaN)).toBe(0);

    expect(formatClockHour(0)).toBe("00:00");
    expect(formatClockHour(24, false)).toBe("00:00");
    expect(formatClockHour(24, true)).toBe("24:00");

    expect(formatClockTime(0, 0)).toBe("00:00");
    expect(formatClockTime(11.5, 0)).toBe("11:30");
    expect(formatClockTime(24, 0)).toBe("24:00");
    expect(formatClockTime(0, 4)).toBe("04:00");
    expect(formatClockTime(11.25, 4)).toBe("15:15");
    expect(formatClockTime(21.5, 4)).toBe("01:30");
    expect(formatClockTime(24, 4)).toBe("04:00");

    expect(getRoomShiftTimes(0, 14)).toEqual({
      startHour: 0,
      splitHour: 14,
      startClock: "00:00",
      swapClock: "14:00",
      shiftA: { start: "00:00", end: "14:00", range: "00:00 - 14:00", duration: 14 },
      shiftB: { start: "14:00", end: "24:00", range: "14:00 - 24:00", duration: 10 },
    });

    expect(getRoomShiftTimes(4, 14)).toEqual({
      startHour: 4,
      splitHour: 14,
      startClock: "04:00",
      swapClock: "18:00",
      shiftA: { start: "04:00", end: "18:00", range: "04:00 - 18:00", duration: 14 },
      shiftB: { start: "18:00", end: "04:00", range: "18:00 - 04:00", duration: 10 },
    });

    // When shift A lands exactly on midnight, end uses 24:00 while B restarts at 00:00
    expect(getRoomShiftTimes(10, 14)).toEqual({
      startHour: 10,
      splitHour: 14,
      startClock: "10:00",
      swapClock: "00:00",
      shiftA: { start: "10:00", end: "24:00", range: "10:00 - 24:00", duration: 14 },
      shiftB: { start: "00:00", end: "10:00", range: "00:00 - 10:00", duration: 10 },
    });
  });
});
