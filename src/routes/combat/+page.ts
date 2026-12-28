import { browser } from "$app/env";
import { ensureAtlasCatalog } from "#lib/domains/atlas";
import { getCombatPresetById } from "#lib/domains/combat/presets";
import { ensureEssenceCatalog } from "#lib/domains/essence/catalog";
import { resolveOperatorId } from "#lib/domains/operators/operators.gen";
import { ensurePlannerCatalog } from "#lib/domains/planner/catalog";
import { combatStore } from "#lib/stores/combat.svelte";
import type { PageLoad } from "./$types";

export const load: PageLoad = async ({ url }) => {
  await Promise.all([
    combatStore.ensureLoaded(),
    ensureAtlasCatalog(),
    ensurePlannerCatalog(),
    ensureEssenceCatalog(),
  ]);

  if (browser) {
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
