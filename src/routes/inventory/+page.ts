import { ensureShipCatalog } from "#lib/domains/dijiang/catalog";
import { ensurePlannerCatalog } from "#lib/domains/planner/catalog";

export async function load() {
  await Promise.all([ensurePlannerCatalog(), ensureShipCatalog()]);
  return {};
}
