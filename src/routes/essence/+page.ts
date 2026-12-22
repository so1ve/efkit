import { ensureEssenceCatalog } from "#lib/domains/essence/catalog";
import { ensurePlannerCatalog } from "#lib/domains/planner/catalog";
import type { PageLoad } from "./$types";

export const load: PageLoad = async () => {
  await Promise.all([ensureEssenceCatalog(), ensurePlannerCatalog()]);
  return {};
};
