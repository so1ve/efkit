import { Context } from "runed";
import type { CatalogOperator } from "#lib/domains/dijiang/catalog";
import type {
  DijiangRoomLock,
  DijiangSolveOutput,
  RoomKey,
} from "#lib/domains/dijiang/types";
import type { OperatorId } from "#lib/domains/operators/operators.gen";
import type { PlannerSummary } from "#lib/domains/planner/summary";

export interface DijiangUiContext {
  readonly availableCount: number;
  readonly totalCatalogCount: number;
  readonly activeLockCount: number;
  readonly candidates: readonly CatalogOperator[];
  readonly assignedLocation: ReadonlyMap<OperatorId, string>;
  readonly baseline: DijiangSolveOutput | null;
  readonly locks: readonly DijiangRoomLock[];
  readonly plannerSummary: PlannerSummary | null;
  openRoster: () => void;
  openMobileConfig: () => void;
  toggleOperatorLock: (
    roomKey: RoomKey,
    shift: "A" | "B",
    operatorId: OperatorId,
  ) => void;
  toggleHourLock: (roomKey: RoomKey, hour: number) => void;
  changeHour: (roomKey: RoomKey, nextHour: number) => void;
  swapOperator: (
    roomKey: RoomKey,
    shift: "A" | "B",
    oldOperatorId: OperatorId,
    newOperatorId: OperatorId,
  ) => void;
  inspectRoomCurve: (roomKey: RoomKey) => void;
  maxedAll: () => void;
}

const dijiangUi = new Context<DijiangUiContext>("dijiang-ui");

export function setDijiangUiContext(ctx: DijiangUiContext): DijiangUiContext {
  return dijiangUi.set(ctx);
}

export function useDijiangUi(): DijiangUiContext {
  return dijiangUi.get();
}
