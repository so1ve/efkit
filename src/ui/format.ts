export const WEAPON_TYPE_LABEL: Record<number, string> = {
  1: "单手剑",
  2: "施术单元",
  3: "双手剑",
  5: "长柄武器",
  6: "手铳",
};

export const ELITE_LABELS = ["E0", "E1", "E2", "E3", "E4"] as const;
export const BREAK_LABELS = ["突0", "突1", "突2", "突3", "突4"] as const;

export function rarityColorVar(rarity: number): string {
  if (rarity >= 6) return "var(--rarity-6)";
  if (rarity === 5) return "var(--rarity-5)";
  if (rarity === 4) return "var(--rarity-4)";
  return "var(--cat-op)";
}

export function formatWan(val: number): string {
  if (val <= 0) return "0";
  if (val < 10_000) return `${(val / 1000).toFixed(1)}千`;
  return `${(val / 10_000).toFixed(1)}万`;
}

export function cleanWeaponName(name: string): string {
  return name.replace(/\u00b7/g, " ");
}
