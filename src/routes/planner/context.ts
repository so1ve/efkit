import { Context } from "runed";
import type { EssenceRouteStop } from "#lib/domains/essence/route";
import type { OperatorId } from "#lib/domains/operators/operators.gen";
import type { PlannerSummary } from "#lib/domains/planner/summary";

export interface PlannerGoalDragPayload {
  channel: "planner-goal";
  operatorId: OperatorId;
  fromIndex: number;
}

export interface PlannerUiContext {
  readonly summary: PlannerSummary;
  readonly activeQueueWeaponIds: readonly string[];
  readonly queueOwnersByWeapon: ReadonlyMap<string, string[]>;
  readonly queueEssenceStops: readonly EssenceRouteStop[];
  readonly essenceGradSet: ReadonlySet<string>;
  readonly essenceSelectedSet: ReadonlySet<string>;
  readonly missingInEssenceWeaponIds: readonly string[];
  getEssenceStop: (weaponId: string) => EssenceRouteStop | null;
  isExpanded: (operatorId: OperatorId) => boolean;
  setExpanded: (operatorId: OperatorId, open: boolean) => void;
  dropGoalAt: (
    anchorIndex: number,
    payload: PlannerGoalDragPayload,
    position: "before" | "after",
  ) => void;
}

const plannerUi = new Context<PlannerUiContext>("planner-ui");

export function setPlannerUiContext(ctx: PlannerUiContext): PlannerUiContext {
  return plannerUi.set(ctx);
}

export function usePlannerUi(): PlannerUiContext {
  return plannerUi.get();
}
