import { OPERATOR_META } from "#lib/operators.gen";

export function entries() {
  return Object.values(OPERATOR_META).map((m) => ({ slug: m.slug }));
}
