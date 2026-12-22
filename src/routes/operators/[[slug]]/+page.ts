import { error, redirect } from "@sveltejs/kit";
import { ensureCombatCatalog } from "#lib/domains/combat/catalog";
import { ensureCombatPresets } from "#lib/domains/combat/presets";
import { ensureShipCatalog } from "#lib/domains/dijiang/catalog";
import { ensureEssenceCatalog } from "#lib/domains/essence/catalog";
import { getAllAtlasOperatorIds } from "#lib/domains/operators/atlas";
import { OPERATOR_META, resolveOperatorId } from "#lib/domains/operators/operators.gen";
import { ensurePlannerCatalog } from "#lib/domains/planner/catalog";
import type { EntryGenerator, PageLoad } from "./$types";

export const entries: EntryGenerator = () => [
  { slug: "" },
  ...Object.values(OPERATOR_META).map((m) => ({ slug: m.slug })),
];

export const load: PageLoad = async ({ params }) => {
  await Promise.all([
    ensureCombatCatalog(),
    ensureCombatPresets(),
    ensureShipCatalog(),
    ensurePlannerCatalog(),
    ensureEssenceCatalog(),
  ]);

  const rawSlug = params.slug?.trim();
  if (rawSlug) {
    const resolved = resolveOperatorId(rawSlug);
    if (!resolved) {
      error(404, `未找到干员 "${params.slug}"`);
    }
    const canonicalSlug = OPERATOR_META[resolved].slug;
    if (canonicalSlug !== params.slug) {
      redirect(307, `/operators/${canonicalSlug}`);
    }
    return { operatorId: resolved };
  }

  const defaultId = getAllAtlasOperatorIds()[0];
  if (!defaultId) {
    error(404, "干员图鉴数据为空");
  }
  return { operatorId: defaultId };
};
