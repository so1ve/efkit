import { ensureShipCatalog } from "#lib/domains/dijiang";
import { ensureEssenceCatalog } from "#lib/domains/essence";
import { ensurePlannerCatalog } from "#lib/domains/planner";

export async function load() {
  await Promise.all([
    ensurePlannerCatalog(),
    ensureShipCatalog(),
    ensureEssenceCatalog(),
  ]);
  return {};
}
