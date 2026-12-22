import { ensureShipCatalog } from "#lib/domains/dijiang";
import { ensurePlannerCatalog } from "#lib/domains/planner";

export async function load() {
  await Promise.all([ensurePlannerCatalog(), ensureShipCatalog()]);
  return {};
}
