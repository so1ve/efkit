import { Context } from "runed";

export type CombatReferenceTab = "theorycraft" | "synergy" | "analytics" | "audit";

export interface CombatUiContext {
  selectedStepIndex: number | null;
  showMultiLane: boolean;
  showPalette: boolean;
  referenceTab: CombatReferenceTab;
  openInspector: (slotIndex: number) => void;
  openFineTune: (slotIndex: number) => void;
  openImportModal: () => void;
  openPresetBrowser: (anchorEl: HTMLElement | null) => void;
}

const combatUi = new Context<CombatUiContext>("combat-ui");

export function setCombatUiContext(ctx: CombatUiContext): CombatUiContext {
  return combatUi.set(ctx);
}

export function useCombatUi(): CombatUiContext {
  return combatUi.get();
}
