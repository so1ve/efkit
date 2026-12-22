import type { OperatorId } from "#lib/domains/operators/operators.gen";
import { loadJsonModule } from "#lib/utils/json";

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

let cachedMeta: WeaponsMetaCatalog | null = null;
let loadPromise: Promise<WeaponsMetaCatalog> | null = null;

export async function ensureWeaponsMeta(): Promise<WeaponsMetaCatalog> {
  if (cachedMeta) return cachedMeta;
  if (!loadPromise) {
    loadPromise = loadJsonModule<WeaponsMetaCatalog>(
      () => import("#lib/data/weapons-meta.json"),
    )
      .then((raw) => {
        cachedMeta = raw;
        return raw;
      })
      .catch((err: unknown) => {
        loadPromise = null;
        throw err;
      });
  }
  return loadPromise;
}

export function isWeaponsMetaLoaded(): boolean {
  return cachedMeta !== null;
}

export function getWeaponsMeta(): WeaponsMetaCatalog {
  if (!cachedMeta) {
    throw new Error("Weapons metadata not loaded. Call ensureWeaponsMeta() first.");
  }
  return cachedMeta;
}

export function getWeaponMeta(id: string | null | undefined): WeaponMeta | undefined {
  if (!cachedMeta || !id) return undefined;
  return cachedMeta.weapons[id];
}

export function getOperatorWeaponPrefs(
  id: OperatorId,
): OperatorWeaponPrefs | undefined {
  return cachedMeta?.operatorWeapons[id];
}
