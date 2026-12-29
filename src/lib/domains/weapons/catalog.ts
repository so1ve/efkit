import type { OperatorId } from "#lib/domains/operators/operators.gen";
import { createLazyCatalog, loadJsonModule } from "#lib/utils/json";

export interface WeaponMeta {
  id: string;
  name: string;
  enName: string;
  rarity: number;
  weaponType: number;
  icon: string;
  signatureFor: OperatorId[];
  recommendedFor: OperatorId[];
}

export interface OperatorWeaponPrefs {
  recommended: string[];
  default: string;
}

export interface WeaponsMetaCatalog {
  version: string;
  weapons: Record<string, WeaponMeta>;
  operatorWeapons: Record<OperatorId, OperatorWeaponPrefs>;
}

const weaponsMetaCatalog = createLazyCatalog<WeaponsMetaCatalog>(
  () => loadJsonModule<WeaponsMetaCatalog>(() => import("#lib/data/weapons-meta.json")),
  "Weapons metadata not loaded. Call ensureWeaponsMeta() first.",
);

export function ensureWeaponsMeta(): Promise<WeaponsMetaCatalog> {
  return weaponsMetaCatalog.ensure();
}

export function isWeaponsMetaLoaded(): boolean {
  return weaponsMetaCatalog.isLoaded();
}

export function getWeaponsMeta(): WeaponsMetaCatalog {
  return weaponsMetaCatalog.get();
}

export function getWeaponMeta(id: string | null | undefined): WeaponMeta | undefined {
  const cached = weaponsMetaCatalog.peek();
  if (!cached || !id) return undefined;
  return cached.weapons[id];
}

export function getOperatorWeaponPrefs(
  id: OperatorId,
): OperatorWeaponPrefs | undefined {
  return weaponsMetaCatalog.peek()?.operatorWeapons[id];
}

let cachedSortedWeapons: WeaponMeta[] | null = null;

export function getAllWeaponsMeta(): readonly WeaponMeta[] {
  const catalog = getWeaponsMeta();
  if (cachedSortedWeapons) return cachedSortedWeapons;
  cachedSortedWeapons = Object.values(catalog.weapons).sort((a, b) => {
    if (a.rarity !== b.rarity) return b.rarity - a.rarity;
    const aSig = a.signatureFor.length > 0 ? 1 : 0;
    const bSig = b.signatureFor.length > 0 ? 1 : 0;
    if (aSig !== bSig) return bSig - aSig;
    if (a.weaponType !== b.weaponType) return a.weaponType - b.weaponType;
    return a.name.localeCompare(b.name, "zh-CN");
  });
  return cachedSortedWeapons;
}

