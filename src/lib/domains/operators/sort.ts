import { OPERATOR_ID, type OperatorId } from "./operators.gen";

/** Featured new/banner operators pinned at the top of operator selectors */
export const FEATURED_OPERATOR_ORDER: readonly OperatorId[] = [
  OPERATOR_ID.mimino,
  OPERATOR_ID.kay,
];

export interface SortableOperatorLike {
  readonly id: OperatorId;
  readonly rarity: number;
  readonly name: string;
}

export function compareOperatorsDefault(
  a: SortableOperatorLike,
  b: SortableOperatorLike,
): number {
  return b.rarity - a.rarity || a.name.localeCompare(b.name, "zh-CN");
}

export function compareOperatorsFeaturedFirst(
  a: SortableOperatorLike,
  b: SortableOperatorLike,
): number {
  const ai = FEATURED_OPERATOR_ORDER.indexOf(a.id);
  const bi = FEATURED_OPERATOR_ORDER.indexOf(b.id);
  if (ai !== -1 || bi !== -1) {
    if (ai === -1) return 1;
    if (bi === -1) return -1;
    return ai - bi;
  }
  return compareOperatorsDefault(a, b);
}
