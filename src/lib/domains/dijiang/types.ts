import {
  OPERATOR_META,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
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
  ManualRoomAssignment,
  MfgKind,
  ObjectiveMode,
  ObjectiveWeights,
  OperatorMoodCurve,
  RoomLock,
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
  room_key: string;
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
  room_key: string;
  hour: number;
  a: OperatorId[];
  b: OperatorId[];
  assist: DijiangAssistResult | null;
}

export interface DijiangMoodCurve extends Omit<OperatorMoodCurve, "operator_name"> {
  operatorId: OperatorId;
}

export interface DijiangClueBooster extends Omit<ClueBoosterInfo, "operator_name"> {
  operatorId: OperatorId;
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

const VALID_CATEGORIES = new Set<Category>(["clue", "op_exp", "wp_exp", "grow"]);
const VALID_ROOM_KEYS = new Set(["center", "guest", "mfg1", "mfg2", "grow"]);

function resolveIdList(rawList: readonly string[]): OperatorId[] {
  const out: OperatorId[] = [];
  for (const raw of rawList) {
    const id = resolveOperatorId(raw);
    if (id) out.push(id);
  }
  return out;
}

function normalizeMoodCurves(
  curves: readonly OperatorMoodCurve[],
): DijiangMoodCurve[] {
  const out: DijiangMoodCurve[] = [];
  for (const { operator_name, ...rest } of curves) {
    const operatorId = resolveOperatorId(operator_name);
    if (operatorId) {
      out.push({ ...rest, operatorId });
    }
  }
  return out;
}

function normalizeAssist(assist: AssistResult | null): DijiangAssistResult | null {
  if (!assist) return null;
  return {
    points: assist.points,
    shift: assist.shift,
    cycle: assist.cycle.map((day) => resolveIdList(day)),
  };
}

/** Rust Dijiang FFI boundary: converts canonical `OperatorId` locks to solver name strings. */
export function toSolverRoomLocks(locks: readonly DijiangRoomLock[]): RoomLock[] {
  return locks.map((lock) => ({
    room_key: lock.room_key,
    hour: lock.hour,
    locked_a: lock.locked_a.map((id) => OPERATOR_META[id].name),
    locked_b: lock.locked_b.map((id) => OPERATOR_META[id].name),
  }));
}

/** Rust Dijiang FFI boundary: converts canonical `OperatorId` assignments to solver name strings. */
export function toSolverManualAssignments(
  assignments: readonly DijiangManualAssignment[],
): ManualRoomAssignment[] {
  return assignments.map((asgn) => ({
    room_key: asgn.room_key,
    hour: asgn.hour,
    a: asgn.a.map((id) => OPERATOR_META[id].name),
    b: asgn.b.map((id) => OPERATOR_META[id].name),
    assist: asgn.assist
      ? {
          points: asgn.assist.points,
          shift: asgn.assist.shift,
          cycle: asgn.assist.cycle.map((day) =>
            day.map((id) => OPERATOR_META[id].name),
          ),
        }
      : null,
  }));
}

/** Rust Dijiang FFI boundary: normalizes solver output operator names ONCE into canonical `OperatorId`. */
export function normalizeDijiangSolveOutput(
  raw: SolveOutput,
  elapsedMs?: number,
): DijiangSolveOutput {
  const center: DijiangCenterResult | null = raw.center
    ? {
        ...raw.center,
        a: resolveIdList(raw.center.a),
        b: resolveIdList(raw.center.b),
        mood_curves: normalizeMoodCurves(raw.center.mood_curves),
      }
    : null;

  const rooms: DijiangRoomResult[] = raw.rooms.map((room) => ({
    ...room,
    a: resolveIdList(room.a),
    b: resolveIdList(room.b),
    assist: normalizeAssist(room.assist),
    mood_curves: normalizeMoodCurves(room.mood_curves),
  }));

  const clue_distribution: DijiangClueDistribution | null = raw.clue_distribution
    ? {
        ...raw.clue_distribution,
        active_boosters: raw.clue_distribution.active_boosters.flatMap(
          ({ operator_name, ...rest }) => {
            const operatorId = resolveOperatorId(operator_name);
            return operatorId ? [{ ...rest, operatorId }] : [];
          },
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

function sanitizeCluePolicy(raw: unknown, fallback: CluePolicy): CluePolicy {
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

function sanitizeLocks(raw: unknown): DijiangRoomLock[] {
  if (!Array.isArray(raw)) return [];
  const out: DijiangRoomLock[] = [];
  for (const item of raw) {
    if (!item || typeof item !== "object" || Array.isArray(item)) continue;
    const rec = item as Record<string, unknown>;
    if (typeof rec.room_key !== "string" || !VALID_ROOM_KEYS.has(rec.room_key)) continue;
    const hour =
      typeof rec.hour === "number" && Number.isFinite(rec.hour)
        ? clampInt(rec.hour, 1, 24, 12)
        : null;
    const lockedA = Array.isArray(rec.locked_a)
      ? resolveIdList(
          rec.locked_a.filter((x): x is string => typeof x === "string" && x.length > 0),
        )
      : [];
    const lockedB = Array.isArray(rec.locked_b)
      ? resolveIdList(
          rec.locked_b.filter((x): x is string => typeof x === "string" && x.length > 0),
        )
      : [];
    out.push({
      room_key: rec.room_key,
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

  return {
    levels: {
      center: clampInt(rawLevels.center, 1, 5, base.levels.center),
      mfg1: clampInt(rawLevels.mfg1, 1, 3, base.levels.mfg1),
      mfg2: clampInt(rawLevels.mfg2, 1, 3, base.levels.mfg2),
      grow: clampInt(rawLevels.grow, 0, 3, base.levels.grow),
      guest: clampInt(rawLevels.guest, 0, 3, base.levels.guest),
    },
    mfg: sanitizeMfg(obj.mfg, base.mfg),
    grow: {
      crystal: clampInt(rawGrow.crystal, 0, 9, base.grow.crystal),
      fungus: clampInt(rawGrow.fungus, 0, 9, base.grow.fungus),
      mineral: clampInt(rawGrow.mineral, 0, 9, base.grow.mineral),
    },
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
    locks: sanitizeLocks(obj.locks),
  };
}
