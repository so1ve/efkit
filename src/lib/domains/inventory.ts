import { getPlannerCatalog, isPlannerCatalogLoaded } from "#lib/domains/planner/catalog";
import { isPlainObject, isSafeRecordKey } from "#lib/utils/json";

function isSafeInventoryKey(key: string): boolean {
  return isSafeRecordKey(key) && !Object.hasOwn(Object.prototype, key);
}

function isNonNegativeNumericValue(val: unknown): boolean {
  if (typeof val === "number") return Number.isFinite(val) && val >= 0;
  if (typeof val === "string" && val.trim() !== "") {
    const n = Number(val);
    return Number.isFinite(n) && n >= 0;
  }
  return false;
}

export function isValidInventoryEntry(key: string, val: unknown): boolean {
  return isSafeInventoryKey(key) && isNonNegativeNumericValue(val);
}

export function sanitizeInventoryMap(raw: unknown): Record<string, number> {
  if (!isPlainObject(raw)) return {};
  const catalog = isPlannerCatalogLoaded() ? getPlannerCatalog() : null;
  const out: Record<string, number> = {};
  for (const [key, val] of Object.entries(raw)) {
    if (!isValidInventoryEntry(key, val)) continue;
    if (catalog && !Object.hasOwn(catalog.items, key)) continue;
    const rawNum = Number(val);
    const num = key === "item_gold" ? Math.round(rawNum * 10) / 10 : Math.round(rawNum);
    if (Number.isFinite(num) && num > 0) out[key] = num;
  }
  return out;
}
