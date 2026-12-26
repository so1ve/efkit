import { isOperatorId, type OperatorId } from "#lib/domains/operators/operators.gen";
import { clamp, clampInt } from "#lib/utils/math";
import type {
  AssistResult,
  Category,
  CenterResult,
  ClueBalanceMode,
  ClueBoosterInfo,
  ClueDistribution,
  CluePolicy,
  ClueSnipeMode,
  FacilityLevels,
  GrowAllocation,
  MfgKind,
  MoodState,
  ObjectiveMode,
  ObjectiveWeights,
  OperatorMoodCurve,
  ProductionSummary,
  RoomKey,
  RoomResult,
  SolveOutput,
} from "./api.gen";

export * from "./api.gen";

export interface RosterSolverEntry {
  id: OperatorId;
  name: string;
  elite: number;
  latestSpaceshipSkillNodes?: string[];
}

export interface DijiangRoomLock {
  room_key: RoomKey;
  hour: number | null;
  locked_a: OperatorId[];
  locked_b: OperatorId[];
}

export interface DijiangAssistResult {
  points: number;
  shift: string;
  cycle: OperatorId[][];
}

export interface DijiangManualAssignment {
  room_key: RoomKey;
  hour: number;
  a: OperatorId[];
  b: OperatorId[];
  assist: DijiangAssistResult | null;
}

export interface DijiangMoodCurve extends Omit<OperatorMoodCurve, "operator_id"> {
  operator_id: OperatorId;
}

export interface DijiangClueBooster extends Omit<ClueBoosterInfo, "operator_id"> {
  operator_id: OperatorId;
}

export interface DijiangClueDistribution
  extends Omit<ClueDistribution, "active_boosters"> {
  active_boosters: DijiangClueBooster[];
}

export interface DijiangCenterResult
  extends Omit<CenterResult, "a" | "b" | "mood_curves"> {
  a: OperatorId[];
  b: OperatorId[];
  mood_curves: DijiangMoodCurve[];
}

export interface DijiangRoomResult
  extends Omit<RoomResult, "a" | "b" | "assist" | "mood_curves"> {
  a: OperatorId[];
  b: OperatorId[];
  assist: DijiangAssistResult | null;
  mood_curves: DijiangMoodCurve[];
}

export interface DijiangSolveOutput
  extends Omit<SolveOutput, "center" | "rooms" | "clue_distribution"> {
  center: DijiangCenterResult | null;
  rooms: DijiangRoomResult[];
  clue_distribution: DijiangClueDistribution | null;
  elapsed_ms?: number;
}

export interface DijiangConfig {
  levels: FacilityLevels;
  mfg: [MfgKind, MfgKind];
  grow: GrowAllocation;
  priority: Category[];
  objective: ObjectiveMode;
  weights: ObjectiveWeights;
  assist: boolean;
  cluePolicy: CluePolicy;
  locks: DijiangRoomLock[];
}

export interface GrowDailyEqHoursByKind {
  crystal: number;
  fungus: number;
  mineral: number;
}

export interface VerifiedDijiangOutput {
  opExpDaily: number;
  wpExpDaily: number;
  clueDaily: number;
  growLevel: number;
  growDailyEqHoursByKind: GrowDailyEqHoursByKind;
  growDailyEqHoursTotal: number;
  production: ProductionSummary;
}

export type { MoodState };

const VALID_CATEGORIES = new Set<Category>(["clue", "op_exp", "wp_exp", "grow"]);
const VALID_ROOM_KEYS = new Set<RoomKey>([
  "control_center",
  "reception",
  "manufacture1",
  "manufacture2",
  "growth_chamber",
]);

function filterOperatorIds(rawList: readonly string[]): OperatorId[] {
  const out: OperatorId[] = [];
  for (const id of rawList) {
    if (isOperatorId(id)) out.push(id);
  }
  return out;
}

function narrowMoodCurves(curves: readonly OperatorMoodCurve[]): DijiangMoodCurve[] {
  const out: DijiangMoodCurve[] = [];
  for (const curve of curves) {
    if (isOperatorId(curve.operator_id)) {
      out.push({ ...curve, operator_id: curve.operator_id });
    }
  }
  return out;
}

function narrowAssist(assist: AssistResult | null): DijiangAssistResult | null {
  if (!assist) return null;
  return {
    points: assist.points,
    shift: assist.shift,
    cycle: assist.cycle.map((day) => filterOperatorIds(day)),
  };
}

/** Rust Dijiang WASM boundary: narrows JSON `string` operator IDs to `OperatorId`. */
export function normalizeDijiangSolveOutput(
  raw: SolveOutput,
  elapsedMs?: number,
): DijiangSolveOutput {
  const center: DijiangCenterResult | null = raw.center
    ? {
        ...raw.center,
        a: filterOperatorIds(raw.center.a),
        b: filterOperatorIds(raw.center.b),
        mood_curves: narrowMoodCurves(raw.center.mood_curves),
      }
    : null;

  const rooms: DijiangRoomResult[] = raw.rooms.map((room) => ({
    ...room,
    a: filterOperatorIds(room.a),
    b: filterOperatorIds(room.b),
    assist: narrowAssist(room.assist),
    mood_curves: narrowMoodCurves(room.mood_curves),
  }));

  const clue_distribution: DijiangClueDistribution | null = raw.clue_distribution
    ? {
        ...raw.clue_distribution,
        active_boosters: raw.clue_distribution.active_boosters.flatMap((booster) =>
          isOperatorId(booster.operator_id)
            ? [{ ...booster, operator_id: booster.operator_id }]
            : [],
        ),
      }
    : null;

  return {
    ...raw,
    center,
    rooms,
    clue_distribution,
    ...(elapsedMs !== undefined ? { elapsed_ms: elapsedMs } : {}),
  };
}

export function defaultDijiangConfig(): DijiangConfig {
  return {
    levels: { center: 5, mfg1: 3, mfg2: 3, grow: 3, guest: 3 },
    mfg: ["op_exp", "wp_exp"],
    grow: { crystal: 9, fungus: 0, mineral: 0 },
    priority: ["clue", "op_exp", "wp_exp", "grow"],
    objective: "lexicographic",
    weights: { clue: 1.0, op_exp: 1.0, wp_exp: 1.0, grow: 0.5 },
    assist: false,
    cluePolicy: {
      mode: "balanced16",
      weights: [1, 1, 1, 1, 1, 1, 0],
      speed_tolerance: 0,
      snipe_clues: [],
      snipe_mode: "zero_loss",
    },
    locks: [],
  };
}

function sanitizeFiniteNonNeg(value: unknown, fallback: number): number {
  const n = Number(value);
  return Number.isFinite(n) && n >= 0 ? n : fallback;
}

function sanitizeMfg(raw: unknown, fallback: [MfgKind, MfgKind]): [MfgKind, MfgKind] {
  if (
    Array.isArray(raw) &&
    raw.length === 2 &&
    (raw[0] === "op_exp" || raw[0] === "wp_exp") &&
    (raw[1] === "op_exp" || raw[1] === "wp_exp")
  ) {
    return [raw[0], raw[1]];
  }
  return [...fallback] as [MfgKind, MfgKind];
}

function sanitizePriority(raw: unknown, fallback: Category[]): Category[] {
  if (!Array.isArray(raw)) return [...fallback];
  const out: Category[] = [];
  const seen = new Set<Category>();
  for (const item of raw) {
    if (typeof item === "string" && VALID_CATEGORIES.has(item as Category)) {
      const cat = item as Category;
      if (!seen.has(cat)) {
        seen.add(cat);
        out.push(cat);
      }
    }
  }
  return out.length === 4 ? out : [...fallback];
}

export function sanitizeCluePolicy(raw: unknown, fallback: CluePolicy): CluePolicy {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) {
    return {
      ...fallback,
      weights: [...fallback.weights] as CluePolicy["weights"],
      snipe_clues: [...fallback.snipe_clues],
    };
  }
  const rec = raw as Record<string, unknown>;
  const mode: ClueBalanceMode =
    rec.mode === "balanced16" || rec.mode === "balanced17" || rec.mode === "custom"
      ? rec.mode
      : "balanced16";
  const snipeMode: ClueSnipeMode =
    rec.snipe_mode === "light" || rec.snipe_mode === "strong"
      ? rec.snipe_mode
      : "zero_loss";
  const weights: CluePolicy["weights"] =
    Array.isArray(rec.weights) && rec.weights.length === 7
      ? (rec.weights.map((x, idx) =>
          sanitizeFiniteNonNeg(x, fallback.weights[idx]),
        ) as CluePolicy["weights"])
      : ([...fallback.weights] as CluePolicy["weights"]);
  const speedTolNum = Number(rec.speed_tolerance);
  const speedTolerance = Number.isFinite(speedTolNum) ? clamp(speedTolNum, 0, 1) : 0;
  const snipeSet = new Set<number>();
  if (Array.isArray(rec.snipe_clues)) {
    for (const item of rec.snipe_clues) {
      const n = Math.round(Number(item));
      if (Number.isInteger(n) && n >= 1 && n <= 7) {
        snipeSet.add(n);
      }
    }
  }
  return {
    mode,
    weights,
    speed_tolerance: speedTolerance,
    snipe_clues: [...snipeSet],
    snipe_mode: snipeMode,
  };
}

function roomSlotLimit(
  roomKey: RoomKey,
  levels: FacilityLevels,
  grow?: GrowAllocation,
): number {
  switch (roomKey) {
    case "control_center":
      return Math.min(levels.center, 3);
    case "reception":
      return levels.guest;
    case "manufacture1":
      return levels.mfg1;
    case "manufacture2":
      return levels.mfg2;
    case "growth_chamber":
      if (grow && grow.crystal + grow.fungus + grow.mineral <= 0) {
        return 0;
      }
      return levels.grow;
  }
}

export function hasDuplicateRoomLocks(rawLocks: unknown): boolean {
  if (!Array.isArray(rawLocks)) return false;
  const seen = new Set<RoomKey>();
  for (const item of rawLocks) {
    if (!item || typeof item !== "object" || Array.isArray(item)) continue;
    const roomKey = (item as Record<string, unknown>).room_key;
    if (typeof roomKey !== "string" || !VALID_ROOM_KEYS.has(roomKey as RoomKey)) {
      continue;
    }
    if (seen.has(roomKey as RoomKey)) return true;
    seen.add(roomKey as RoomKey);
  }
  return false;
}

export function clampGrowAllocation(
  raw: GrowAllocation,
  maxPlots: number,
): GrowAllocation {
  const cap = Math.max(0, Math.floor(maxPlots));
  const crystal = clampInt(raw.crystal, 0, cap, 0);
  const fungus = clampInt(raw.fungus, 0, cap - crystal, 0);
  const mineral = clampInt(raw.mineral, 0, cap - crystal - fungus, 0);
  return { crystal, fungus, mineral };
}

export function sanitizeLocks(
  raw: unknown,
  levels: FacilityLevels = defaultDijiangConfig().levels,
  grow?: GrowAllocation,
): DijiangRoomLock[] {
  if (!Array.isArray(raw)) return [];
  const out: DijiangRoomLock[] = [];
  const seenRooms = new Set<RoomKey>();
  const seenOps = new Set<OperatorId>();

  for (const item of raw) {
    if (!item || typeof item !== "object" || Array.isArray(item)) continue;
    const rec = item as Record<string, unknown>;
    if (typeof rec.room_key !== "string" || !VALID_ROOM_KEYS.has(rec.room_key as RoomKey)) {
      continue;
    }
    const roomKey = rec.room_key as RoomKey;
    if (seenRooms.has(roomKey)) continue;
    const maxSlots = roomSlotLimit(roomKey, levels, grow);
    if (maxSlots <= 0) continue;

    const hour =
      typeof rec.hour === "number" && Number.isFinite(rec.hour)
        ? clampInt(rec.hour, 1, 23, 12)
        : null;

    const takeUnique = (list: unknown): OperatorId[] => {
      if (!Array.isArray(list)) return [];
      const res: OperatorId[] = [];
      for (const x of list) {
        if (res.length >= maxSlots) break;
        if (typeof x === "string" && isOperatorId(x) && !seenOps.has(x)) {
          seenOps.add(x);
          res.push(x);
        }
      }
      return res;
    };

    const lockedA = takeUnique(rec.locked_a);
    const lockedB = takeUnique(rec.locked_b);
    if (hour === null && lockedA.length === 0 && lockedB.length === 0) continue;

    seenRooms.add(roomKey);
    out.push({
      room_key: roomKey,
      hour,
      locked_a: lockedA,
      locked_b: lockedB,
    });
  }
  return out;
}

export function sanitizeDijiangConfig(raw: unknown): DijiangConfig {
  const base = defaultDijiangConfig();
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return base;
  const obj = raw as Record<string, unknown>;

  const rawLevels =
    obj.levels && typeof obj.levels === "object" && !Array.isArray(obj.levels)
      ? (obj.levels as Record<string, unknown>)
      : {};
  const rawGrow =
    obj.grow && typeof obj.grow === "object" && !Array.isArray(obj.grow)
      ? (obj.grow as Record<string, unknown>)
      : {};
  const rawWeights =
    obj.weights && typeof obj.weights === "object" && !Array.isArray(obj.weights)
      ? (obj.weights as Record<string, unknown>)
      : {};

  const levels: FacilityLevels = {
    center: clampInt(rawLevels.center, 1, 5, base.levels.center),
    mfg1: clampInt(rawLevels.mfg1, 1, 3, base.levels.mfg1),
    mfg2: clampInt(rawLevels.mfg2, 1, 3, base.levels.mfg2),
    grow: clampInt(rawLevels.grow, 0, 3, base.levels.grow),
    guest: clampInt(rawLevels.guest, 0, 3, base.levels.guest),
  };

  const maxGrowPlots = levels.grow * 3;
  const rawCrystal = clampInt(
    rawGrow.crystal,
    0,
    maxGrowPlots,
    Math.min(base.grow.crystal, maxGrowPlots),
  );
  const rawFungus = clampInt(
    rawGrow.fungus,
    0,
    maxGrowPlots - rawCrystal,
    Math.min(base.grow.fungus, maxGrowPlots - rawCrystal),
  );
  const rawMineral = clampInt(
    rawGrow.mineral,
    0,
    maxGrowPlots - rawCrystal - rawFungus,
    Math.min(base.grow.mineral, maxGrowPlots - rawCrystal - rawFungus),
  );

  const grow: GrowAllocation = {
    crystal: rawCrystal,
    fungus: rawFungus,
    mineral: rawMineral,
  };

  return {
    levels,
    mfg: sanitizeMfg(obj.mfg, base.mfg),
    grow,
    priority: sanitizePriority(obj.priority, base.priority),
    objective: obj.objective === "weighted" ? "weighted" : "lexicographic",
    weights: {
      clue: sanitizeFiniteNonNeg(rawWeights.clue, base.weights.clue),
      op_exp: sanitizeFiniteNonNeg(rawWeights.op_exp, base.weights.op_exp),
      wp_exp: sanitizeFiniteNonNeg(rawWeights.wp_exp, base.weights.wp_exp),
      grow: sanitizeFiniteNonNeg(rawWeights.grow, base.weights.grow),
    },
    assist: Boolean(obj.assist),
    cluePolicy: sanitizeCluePolicy(obj.cluePolicy, base.cluePolicy),
    locks: sanitizeLocks(obj.locks, levels, grow),
  };
}

export function filterLocksByOwnedOperators(
  locks: readonly DijiangRoomLock[],
  ownedIds: ReadonlySet<OperatorId>,
): DijiangRoomLock[] {
  const out: DijiangRoomLock[] = [];
  for (const l of locks) {
    const lockedA = l.locked_a.filter((id) => ownedIds.has(id));
    const lockedB = l.locked_b.filter((id) => ownedIds.has(id));
    if (l.hour != null || lockedA.length > 0 || lockedB.length > 0) {
      out.push({
        room_key: l.room_key,
        hour: l.hour,
        locked_a: lockedA,
        locked_b: lockedB,
      });
    }
  }
  return out;
}

export function areRoomLocksEqual(
  a: readonly DijiangRoomLock[],
  b: readonly DijiangRoomLock[],
): boolean {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    const la = a[i]!;
    const lb = b[i]!;
    if (
      la.room_key !== lb.room_key ||
      la.hour !== lb.hour ||
      la.locked_a.length !== lb.locked_a.length ||
      la.locked_b.length !== lb.locked_b.length
    ) {
      return false;
    }
    for (let j = 0; j < la.locked_a.length; j++) {
      if (la.locked_a[j] !== lb.locked_a[j]) return false;
    }
    for (let j = 0; j < la.locked_b.length; j++) {
      if (la.locked_b[j] !== lb.locked_b[j]) return false;
    }
  }
  return true;
}
