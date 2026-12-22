import { Context } from "runed";
import type { combatStore } from "#lib/stores/combat.svelte";

export type CombatReferenceTab = "theorycraft" | "synergy" | "analytics" | "audit";

export interface CombatUiContext {
  readonly store: typeof combatStore;
  selectedStepIndex: number | null;
  showMultiLane: boolean;
  showPalette: boolean;
  showStageModal: boolean;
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
