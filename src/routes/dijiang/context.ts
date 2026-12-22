import { Context } from "runed";
import type { CatalogOperator } from "#lib/domains/dijiang/catalog";
import type { DijiangSolveOutput, RoomLock } from "#lib/domains/dijiang/types";
import type { PlannerSummary } from "#lib/domains/planner/summary";

export interface DijiangUiContext {
  readonly availableCount: number;
  readonly totalCatalogCount: number;
  readonly activeLockCount: number;
  readonly candidates: readonly CatalogOperator[];
  readonly assignedLocation: ReadonlyMap<string, string>;
  readonly baseline: DijiangSolveOutput | null;
  readonly locks: readonly RoomLock[];
  readonly plannerSummary: PlannerSummary | null;
  openRoster: () => void;
  openMobileConfig: () => void;
  toggleOperatorLock: (
    roomKey: RoomLock["room_key"],
    shift: "A" | "B",
    operatorName: string,
  ) => void;
  toggleHourLock: (roomKey: RoomLock["room_key"], hour: number) => void;
  changeHour: (roomKey: string, nextHour: number) => void;
  swapOperator: (
    roomKey: string,
    shift: "A" | "B",
    oldName: string,
    newName: string,
  ) => void;
  inspectRoomCurve: (roomKey: string) => void;
  maxedAll: () => void;
}

const dijiangUi = new Context<DijiangUiContext>("dijiang-ui");

export function setDijiangUiContext(ctx: DijiangUiContext): DijiangUiContext {
  return dijiangUi.set(ctx);
}

export function useDijiangUi(): DijiangUiContext {
  return dijiangUi.get();
}
