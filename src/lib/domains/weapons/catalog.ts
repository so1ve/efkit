import {
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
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

export function defaultWeaponForOperator(idOrName: string): string {
  const id = resolveOperatorId(idOrName);
  if (!id) return "";
  const prefs = getOperatorWeaponPrefs(id);
  return prefs?.recommended[0] ?? prefs?.default ?? "";
}
