import { isOperatorId, OPERATOR_ID, type OperatorId } from "#lib/domains/operators/operators.gen";
import { isPlainObject } from "#lib/utils/json";
import { clamp, clampInt } from "#lib/utils/math";
import type {
  Category,
  ClueBalanceMode,
  CluePolicy,
  ClueSnipeMode,
  DijiangConfig,
  FacilityLevels,
  GrowAllocation,
  MfgKind,
  RoomKey,
  RoomLock,
} from "./types";

const VALID_CATEGORIES = new Set<Category>(["clue", "op_exp", "wp_exp", "grow"]);
const VALID_ROOM_KEYS = new Set<RoomKey>([
  "control_center",
  "reception",
  "manufacture1",
  "manufacture2",
  "growth_chamber",
]);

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
  if (!isPlainObject(raw)) {
    return {
      ...fallback,
      weights: [...fallback.weights] as CluePolicy["weights"],
      snipe_clues: [...fallback.snipe_clues],
    };
  }
  const mode: ClueBalanceMode =
    raw.mode === "balanced16" || raw.mode === "balanced17" || raw.mode === "custom"
      ? raw.mode
      : "balanced16";
  const snipeMode: ClueSnipeMode =
    raw.snipe_mode === "light" || raw.snipe_mode === "strong"
      ? raw.snipe_mode
      : "zero_loss";
  const weights: CluePolicy["weights"] =
    Array.isArray(raw.weights) && raw.weights.length === 7
      ? (raw.weights.map((x, idx) =>
          sanitizeFiniteNonNeg(x, fallback.weights[idx]),
        ) as CluePolicy["weights"])
      : ([...fallback.weights] as CluePolicy["weights"]);
  const speedTolNum = Number(raw.speed_tolerance);
  const speedTolerance = Number.isFinite(speedTolNum) ? clamp(speedTolNum, 0, 1) : 0;
  const snipeSet = new Set<number>();
  if (Array.isArray(raw.snipe_clues)) {
    for (const item of raw.snipe_clues) {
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
    if (!isPlainObject(item)) continue;
    const roomKey = item.room_key;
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

const GROW_ALLOCATION_KEYS: readonly (keyof GrowAllocation)[] = [
  "crystal",
  "fungus",
  "mineral",
];

/**
 * Updates one growth plot kind while honoring the edited value first and
 * trimming the remaining kinds only when the total exceeds `maxPlots`.
 */
export function allocateGrowPlot(
  prev: GrowAllocation,
  key: keyof GrowAllocation,
  nextValue: number,
  maxPlots: number,
): GrowAllocation {
  const cap = Math.max(0, Math.floor(maxPlots));
  const next: GrowAllocation = {
    crystal: clampInt(prev.crystal, 0, cap, 0),
    fungus: clampInt(prev.fungus, 0, cap, 0),
    mineral: clampInt(prev.mineral, 0, cap, 0),
  };
  next[key] = clampInt(nextValue, 0, cap, 0);
  let excess = next.crystal + next.fungus + next.mineral - cap;
  for (const other of GROW_ALLOCATION_KEYS) {
    if (excess <= 0) break;
    if (other === key) continue;
    const cut = Math.min(next[other], excess);
    next[other] -= cut;
    excess -= cut;
  }
  return next;
}

export function sanitizeLocks(
  raw: unknown,
  levels: FacilityLevels = defaultDijiangConfig().levels,
  grow?: GrowAllocation,
): RoomLock[] {
  if (!Array.isArray(raw)) return [];
  const out: RoomLock[] = [];
  const seenRooms = new Set<RoomKey>();
  const seenOps = new Set<OperatorId>();

  for (const item of raw) {
    if (!isPlainObject(item)) continue;
    if (typeof item.room_key !== "string" || !VALID_ROOM_KEYS.has(item.room_key as RoomKey)) {
      continue;
    }
    const roomKey = item.room_key as RoomKey;
    if (seenRooms.has(roomKey)) continue;
    const maxSlots = roomSlotLimit(roomKey, levels, grow);
    if (maxSlots <= 0) continue;

    const hour =
      typeof item.hour === "number" && Number.isFinite(item.hour)
        ? clampInt(item.hour, 1, 23, 12)
        : null;

    const takeUnique = (list: unknown): OperatorId[] => {
      if (!Array.isArray(list)) return [];
      const res: OperatorId[] = [];
      for (const x of list) {
        if (res.length >= maxSlots) break;
        if (typeof x === "string" && isOperatorId(x) && x !== OPERATOR_ID.endministrator && !seenOps.has(x)) {
          seenOps.add(x);
          res.push(x);
        }
      }
      return res;
    };

    const lockedA = takeUnique(item.locked_a);
    const lockedB = takeUnique(item.locked_b);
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

export function maxFacilityLevelsForCenter(center: number): {
  mfg: number;
  grow: number;
  guest: number;
} {
  const c = clampInt(center, 1, 5, 5);
  return {
    mfg: c >= 4 ? 3 : c >= 2 ? 2 : 1,
    grow: c >= 5 ? 3 : c >= 3 ? 2 : c >= 2 ? 1 : 0,
    guest: c >= 5 ? 3 : c >= 4 ? 2 : c >= 3 ? 1 : 0,
  };
}

export function minCenterForFacilityLevel(
  kind: "mfg" | "grow" | "guest",
  level: number,
): number {
  for (let c = 1; c <= 5; c += 1) {
    if (maxFacilityLevelsForCenter(c)[kind] >= level) return c;
  }
  return 5;
}

export function sanitizeDijiangConfig(raw: unknown): DijiangConfig {
  const base = defaultDijiangConfig();
  if (!isPlainObject(raw)) return base;

  const rawLevels = isPlainObject(raw.levels) ? raw.levels : {};
  const rawGrow = isPlainObject(raw.grow) ? raw.grow : {};
  const rawWeights = isPlainObject(raw.weights) ? raw.weights : {};

  const center = clampInt(rawLevels.center, 1, 5, base.levels.center);
  const caps = maxFacilityLevelsForCenter(center);
  const levels: FacilityLevels = {
    center,
    mfg1: clampInt(rawLevels.mfg1, 1, caps.mfg, Math.min(base.levels.mfg1, caps.mfg)),
    mfg2: clampInt(rawLevels.mfg2, 1, caps.mfg, Math.min(base.levels.mfg2, caps.mfg)),
    grow: clampInt(rawLevels.grow, 0, caps.grow, Math.min(base.levels.grow, caps.grow)),
    guest: clampInt(rawLevels.guest, 0, caps.guest, Math.min(base.levels.guest, caps.guest)),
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
    mfg: sanitizeMfg(raw.mfg, base.mfg),
    grow,
    priority: sanitizePriority(raw.priority, base.priority),
    objective: raw.objective === "weighted" ? "weighted" : "lexicographic",
    weights: {
      clue: sanitizeFiniteNonNeg(rawWeights.clue, base.weights.clue),
      op_exp: sanitizeFiniteNonNeg(rawWeights.op_exp, base.weights.op_exp),
      wp_exp: sanitizeFiniteNonNeg(rawWeights.wp_exp, base.weights.wp_exp),
      grow: sanitizeFiniteNonNeg(rawWeights.grow, base.weights.grow),
    },
    assist: Boolean(raw.assist),
    cluePolicy: sanitizeCluePolicy(raw.cluePolicy, base.cluePolicy),
    locks: sanitizeLocks(raw.locks, levels, grow),
  };
}

export function filterLocksByOwnedOperators(
  locks: readonly RoomLock[],
  ownedIds: ReadonlySet<OperatorId>,
): RoomLock[] {
  const out: RoomLock[] = [];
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
  a: readonly RoomLock[],
  b: readonly RoomLock[],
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
