import type { SegmentedOption } from "#lib/components/ui/SegmentedControl.svelte";
import type {
  ClueBalanceMode,
  CluePolicy,
  ManualRoomAssignment,
  RoomLock,
  DijiangSolveOutput,
  RoomKey,
} from "#lib/domains/dijiang/types";
import type { OperatorId } from "#lib/domains/operators/operators.gen";

export const CLUE_MODE_OPTIONS: readonly SegmentedOption<ClueBalanceMode>[] = [
  { value: "balanced16", label: "1-6 均衡", title: "优先均衡 1-6 号线索，避开 7 号加成" },
  { value: "balanced17", label: "1-7 均衡", title: "全 1-7 号线索均衡分配" },
  { value: "custom", label: "自定义", title: "手动设置各线索权重" },
];

export const CLUE_TOLERANCE_OPTIONS: readonly SegmentedOption<number>[] = [
  { value: 0, label: "满速 0%" },
  { value: 0.02, label: "≤ 2%" },
  { value: 0.05, label: "≤ 5%" },
];

export function withCluePolicyMode(
  policy: CluePolicy,
  mode: ClueBalanceMode,
): CluePolicy {
  return {
    ...policy,
    mode,
    weights:
      mode === "balanced16"
        ? [1, 1, 1, 1, 1, 1, 0]
        : mode === "balanced17"
          ? [1, 1, 1, 1, 1, 1, 1]
          : policy.weights,
  };
}

export function pruneLocksForAssignments(
  locks: readonly RoomLock[],
  assignments: readonly ManualRoomAssignment[],
): RoomLock[] {
  if (assignments.length === 0) return [...locks];
  const byRoom = new Map(assignments.map((a) => [a.room_key, a]));
  const out: RoomLock[] = [];
  for (const l of locks) {
    const asgn = byRoom.get(l.room_key);
    if (!asgn) continue;
    const lockedA = l.locked_a.filter((id) => asgn.a.includes(id));
    const lockedB = l.locked_b.filter((id) => asgn.b.includes(id));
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

export function toggleOperatorLockInList(
  locks: readonly RoomLock[],
  roomKey: RoomKey,
  shift: "A" | "B",
  operatorId: OperatorId,
  assignments?: readonly ManualRoomAssignment[],
): RoomLock[] {
  const baseLocks =
    assignments && assignments.length > 0
      ? pruneLocksForAssignments(locks, assignments)
      : locks;
  const cleaned = baseLocks.map((l) => ({
    ...l,
    locked_a: l.locked_a.filter((id) => id !== operatorId),
    locked_b: l.locked_b.filter((id) => id !== operatorId),
  }));
  const wasHere = baseLocks.some(
    (l) =>
      l.room_key === roomKey &&
      (shift === "A"
        ? l.locked_a.includes(operatorId)
        : l.locked_b.includes(operatorId)),
  );
  if (wasHere) {
    return cleaned.filter(
      (l) => l.hour != null || l.locked_a.length > 0 || l.locked_b.length > 0,
    );
  }
  const existing = cleaned.find((l) => l.room_key === roomKey);
  if (existing) {
    if (shift === "A") existing.locked_a.push(operatorId);
    else existing.locked_b.push(operatorId);
    return cleaned;
  }
  return [
    ...cleaned,
    {
      room_key: roomKey,
      hour: null,
      locked_a: shift === "A" ? [operatorId] : [],
      locked_b: shift === "B" ? [operatorId] : [],
    },
  ];
}

export function toggleHourLockInList(
  locks: readonly RoomLock[],
  roomKey: RoomKey,
  hour: number,
): RoomLock[] {
  const existing = locks.find((l) => l.room_key === roomKey);
  if (existing) {
    return locks
      .map((l) => (l.room_key === roomKey ? { ...l, hour: l.hour != null ? null : hour } : l))
      .filter((l) => l.hour != null || l.locked_a.length > 0 || l.locked_b.length > 0);
  }
  return [...locks, { room_key: roomKey, hour, locked_a: [], locked_b: [] }];
}

export function buildManualAssignments(
  result: DijiangSolveOutput | null,
): ManualRoomAssignment[] {
  if (!result?.center) return [];
  return [
    {
      room_key: "control_center",
      hour: result.center.hour,
      a: [...result.center.a],
      b: [...result.center.b],
      assist: null,
    },
    ...result.rooms.map((r) => ({
      room_key: r.room_key,
      hour: r.hour,
      a: [...r.a],
      b: [...r.b],
      assist: r.assist
        ? {
            points: r.assist.points,
            shift: r.assist.shift,
            cycle: r.assist.cycle.map((day) => [...day]),
          }
        : null,
    })),
  ];
}

export function swapOperatorInAssignments(
  assignments: ManualRoomAssignment[],
  roomKey: RoomKey,
  shift: "A" | "B",
  oldOperatorId: OperatorId,
  newOperatorId: OperatorId,
): ManualRoomAssignment[] | null {
  const tgt = assignments.find((a) => a.room_key === roomKey);
  if (!tgt) return null;
  const tgtList = shift === "A" ? tgt.a : tgt.b;
  const oldIdx = tgtList.indexOf(oldOperatorId);
  if (oldIdx < 0) return null;
  for (const a of assignments) {
    const ia = a.a.indexOf(newOperatorId);
    if (ia >= 0) {
      a.a[ia] = oldOperatorId;
      break;
    }
    const ib = a.b.indexOf(newOperatorId);
    if (ib >= 0) {
      a.b[ib] = oldOperatorId;
      break;
    }
  }
  tgtList[oldIdx] = newOperatorId;
  return assignments;
}
