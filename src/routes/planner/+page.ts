import { ensureCombatPresets } from "#lib/domains/combat";
import { ensureShipCatalog } from "#lib/domains/dijiang";
import { ensureEssenceCatalog } from "#lib/domains/essence";
import { ensurePlannerCatalog } from "#lib/domains/planner";
import type { PageLoad } from "./$types";

export const load: PageLoad = async () => {
  await Promise.all([
    ensurePlannerCatalog(),
    ensureShipCatalog(),
    ensureEssenceCatalog(),
    ensureCombatPresets(),
  ]);
  return {};
};
