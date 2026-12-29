import type { AppRouteId } from "#lib/routes";
import { combatStore } from "./combat.svelte";
import { inventoryStore } from "./inventory.svelte";
import { plannerStore } from "./planner.svelte";
import { rosterStore } from "./roster.svelte";

export interface UndoableDomain {
  readonly canUndo: boolean;
  readonly canRedo: boolean;
  undo(): void;
  redo(): void;
}

/**
 * Resolves the active page's undo/redo history domain. Returns `null` on routes
 * without an undoable domain so keyboard shortcuts and header buttons never
 * leak mutations across pages.
 */
export function getActiveUndoDomain(route: AppRouteId): UndoableDomain | null {
  switch (route) {
    case "combat":
      return combatStore;
    case "planner":
      return plannerStore;
    case "operators":
    case "weapons":
      return rosterStore;
    case "inventory":
      return inventoryStore;
    default:
      return null;
  }
}
