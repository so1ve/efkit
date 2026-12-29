import { error, redirect } from "@sveltejs/kit";
import { OPERATOR_META, resolveOperatorId } from "#lib/domains/operators/operators.gen";
import type { EntryGenerator, PageLoad } from "./$types";

export const entries: EntryGenerator = () =>
  Object.values(OPERATOR_META).map((m) => ({ slug: m.slug }));

export const load: PageLoad = ({ params }) => {
  const rawSlug = params.slug.trim();
  const resolved = resolveOperatorId(rawSlug);
  if (!resolved) {
    error(404, `未找到干员 "${params.slug}"`);
  }
  const canonicalSlug = OPERATOR_META[resolved].slug;
  if (canonicalSlug !== params.slug) {
    redirect(307, `/operators/${canonicalSlug}`);
  }
  return { operatorId: resolved };
};
