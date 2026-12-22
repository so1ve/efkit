import { ensureCombatPresets } from "#lib/domains/combat/presets";
import { ensureShipCatalog } from "#lib/domains/dijiang/catalog";
import { ensureEssenceCatalog } from "#lib/domains/essence/catalog";
import { ensurePlannerCatalog } from "#lib/domains/planner/catalog";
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
