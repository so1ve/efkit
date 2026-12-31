import { Context } from "runed";
import type { OperatorId } from "#lib/domains/operators/operators.gen";

export type CombatReferenceTab = "theorycraft" | "synergy" | "analytics" | "audit";

export interface CombatSquadSlotDragPayload {
  channel: "combat-squad-slot";
  fromIndex: number;
  operatorId: OperatorId;
}

export const ZH_ELITE_LABELS = ["精零", "精一", "精二", "精三", "精四"] as const;

export interface CombatUiContext {
  selectedStepIndex: number | null;
  showMultiLane: boolean;
  showPalette: boolean;
  referenceTab: CombatReferenceTab;
  openInspector: (slotIndex: number) => void;
  openFineTune: (slotIndex: number) => void;
  openImportModal: () => void;
  openPresetBrowser: (
    anchorEl: HTMLElement | null,
    initialTab?: "presets" | "saved" | "box",
  ) => void;
  openSubstituteFinder: (slotIndex: number) => void;
}

const combatUi = new Context<CombatUiContext>("combat-ui");

export function setCombatUiContext(ctx: CombatUiContext): CombatUiContext {
  return combatUi.set(ctx);
}

export function useCombatUi(): CombatUiContext {
  return combatUi.get();
}
