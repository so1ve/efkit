import type { OperatorId } from "#lib/domains/operators/operators.gen";
import { createLazyCatalog, loadJsonModule } from "#lib/utils/json";

export type WeaponObtainSource =
  | "limited_signature"
  | "standard_signature"
  | "battle_pass"
  | "standard"
  | "activity"
  | "explore";

export interface WeaponObtainSourceMeta {
  readonly label: string;
  readonly title: string;
  readonly keywords: string;
}

export const WEAPON_OBTAIN_SOURCE_META: Readonly<
  Record<WeaponObtainSource, WeaponObtainSourceMeta>
> = {
  limited_signature: {
    label: "专武",
    title: "限时武库申领 UP 专武",
    keywords: "专武 限定专武 限定",
  },
  standard_signature: {
    label: "常驻专武",
    title: "常驻武库申领 UP 专武 / 终点配额交易",
    keywords: "专武 常驻专武 常驻",
  },
  battle_pass: {
    label: "月卡",
    title: "协议通行证「武器补给」自选获取",
    keywords: "月卡 大月卡 通行证 协议通行证",
  },
  standard: {
    label: "常驻",
    title: "武库交易所 / 常驻卡池获取",
    keywords: "常驻 武库",
  },
  activity: {
    label: "活动",
    title: "活动奖励获取",
    keywords: "活动 赠送",
  },
  explore: {
    label: "探索",
    title: "冒险探索 / 初始获取",
    keywords: "探索 初始",
  },
};

export function isSignatureWeapon(
  source: WeaponObtainSource | null | undefined,
): boolean {
  return source === "limited_signature" || source === "standard_signature";
}

export function weaponObtainSourceSearchText(
  source: WeaponObtainSource | null | undefined,
): string {
  return source ? WEAPON_OBTAIN_SOURCE_META[source].keywords : "";
}

export interface WeaponMeta {
  id: string;
  name: string;
  enName: string;
  rarity: number;
  weaponType: number;
  icon: string;
  obtainSource: WeaponObtainSource;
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
    const aSig = isSignatureWeapon(a.obtainSource) ? 1 : 0;
    const bSig = isSignatureWeapon(b.obtainSource) ? 1 : 0;
    if (aSig !== bSig) return bSig - aSig;
    if (a.weaponType !== b.weaponType) return a.weaponType - b.weaponType;
    return a.name.localeCompare(b.name, "zh-CN");
  });
  return cachedSortedWeapons;
}
