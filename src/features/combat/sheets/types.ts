import type { SlotLoadoutState } from "#lib/combat";

export type MetricBasis = "personal" | "team";

export type ChangeSlotFn = (
  slotIdx: number,
  nextSlot: SlotLoadoutState,
  label: string
) => void;
