import { getContext, setContext } from "svelte";
import type { combatStore } from "#lib/stores";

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

const COMBAT_UI_CTX_KEY = Symbol("efkit:combat-ui");

export function setCombatUiContext(ctx: CombatUiContext): CombatUiContext {
  return setContext(COMBAT_UI_CTX_KEY, ctx);
}

export function useCombatUi(): CombatUiContext {
  return getContext<CombatUiContext>(COMBAT_UI_CTX_KEY);
}
