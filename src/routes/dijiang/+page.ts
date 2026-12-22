import { ensureShipCatalog } from "#lib/domains/dijiang";

export async function load() {
  await ensureShipCatalog();
  return {};
}
