import { Context } from "runed";
import type { CatalogOperator } from "#lib/domains/dijiang/catalog";
import type {
  CluePolicy,
  DijiangSolveOutput,
  RoomKey,
  RoomLock,
} from "#lib/domains/dijiang/types";
import type { OperatorId } from "#lib/domains/operators/operators.gen";
import type { PlannerSummary } from "#lib/domains/planner/summary";

export interface DijiangOperatorDragPayload {
  channel: "dijiang-operator";
  operatorId: OperatorId;
  fromRoomKey: RoomKey;
  fromShift: "A" | "B";
}

export interface DijiangUiContext {
  readonly availableCount: number;
  readonly totalCatalogCount: number;
  readonly activeLockCount: number;
  readonly candidates: readonly CatalogOperator[];
  readonly assignedLocation: ReadonlyMap<OperatorId, string>;
  readonly baseline: DijiangSolveOutput | null;
  readonly solvedResult: DijiangSolveOutput | null;
  readonly locks: readonly RoomLock[];
  readonly plannerSummary: PlannerSummary | null;
  openRoster: () => void;
  openMobileConfig: () => void;
  toggleOperatorLock: (
    roomKey: RoomKey,
    shift: "A" | "B",
    operatorId: OperatorId,
  ) => void;
  toggleHourLock: (roomKey: RoomKey, hour: number) => void;
  changeHour: (roomKey: RoomKey, nextHour: number) => Promise<void> | void;
  swapOperator: (
    roomKey: RoomKey,
    shift: "A" | "B",
    oldOperatorId: OperatorId,
    newOperatorId: OperatorId,
  ) => void;
  inspectRoomCurve: (roomKey: RoomKey) => void;
  changeCluePolicy: (next: CluePolicy) => void;
  maxedAll: () => void;
}

const dijiangUi = new Context<DijiangUiContext>("dijiang-ui");

export function setDijiangUiContext(ctx: DijiangUiContext): DijiangUiContext {
  return dijiangUi.set(ctx);
}

export function useDijiangUi(): DijiangUiContext {
  return dijiangUi.get();
}
