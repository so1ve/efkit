import { ensureShipCatalog } from "#lib/domains/dijiang/catalog";

export async function load() {
  await ensureShipCatalog();
  return {};
}
