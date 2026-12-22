import { getCombatPresetById } from "#lib/domains/combat";
import { ensureEssenceCatalog } from "#lib/domains/essence";
import { resolveOperatorId } from "#lib/domains/operators/operators.gen";
import { ensurePlannerCatalog } from "#lib/domains/planner";
import { combatStore } from "#lib/stores";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ url }) => {
  await Promise.all([
    combatStore.ensureLoaded(),
    ensurePlannerCatalog(),
    ensureEssenceCatalog(),
  ]);

  if (typeof window !== "undefined") {
    const presetParam = url.searchParams.get("preset")?.trim();
    const opParam = url.searchParams.get("op")?.trim();

    if (presetParam && getCombatPresetById(presetParam)) {
      combatStore.selectPreset(presetParam);
    } else if (opParam) {
      const opId = resolveOperatorId(opParam);
      if (opId) {
        combatStore.selectPresetForOperator(opId);
      }
    }
  }

  return {};
};
