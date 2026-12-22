import { ensureEssenceCatalog } from "#lib/domains/essence";
import { ensurePlannerCatalog } from "#lib/domains/planner";
import type { PageLoad } from "./$types";

export const load: PageLoad = async () => {
  await Promise.all([ensureEssenceCatalog(), ensurePlannerCatalog()]);
  return {};
};
