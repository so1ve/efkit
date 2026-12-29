import { ensureAtlasCatalog } from "#lib/domains/atlas";
import { ensureEssenceCatalog } from "#lib/domains/essence/catalog";
import { ensurePlannerCatalog } from "#lib/domains/planner/catalog";
import { ensureWeaponsMeta } from "#lib/domains/weapons/catalog";

export async function load() {
  await Promise.all([
    ensureWeaponsMeta(),
    ensureAtlasCatalog(),
    ensureEssenceCatalog(),
    ensurePlannerCatalog(),
  ]);
  return {};
}
