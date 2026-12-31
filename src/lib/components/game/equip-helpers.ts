import {
  getCombatCatalog,
  getEquipById,
  isCombatCatalogLoaded,
  type CombatT4Equip,
} from "#lib/domains/combat/catalog";
import { formatAttrMod } from "#lib/utils/format";
import { clampInt } from "#lib/utils/math";

export interface EquipStatChip {
  label: string;
  fullLabel: string;
  value: string;
  tone: "attr" | "special" | "charge";
}

export function detectActiveSuitId(equipIds?: readonly string[]): string | null {
  if (!equipIds || !isCombatCatalogLoaded()) return null;
  const suits = getCombatCatalog().suits;
  const counts = new Map<string, number>();
  for (const id of equipIds) {
    if (!id) continue;
    const eq = getEquipById(id);
    if (!eq?.suitId) continue;
    const next = (counts.get(eq.suitId) ?? 0) + 1;
    const threshold = suits[eq.suitId]?.equipCount ?? 3;
    if (next >= threshold) return eq.suitId;
    counts.set(eq.suitId, next);
  }
  return null;
}

export function getEquipStatChips(
  eq: CombatT4Equip | undefined,
  forge: number,
  mainLabel: string,
  subLabel: string,
): EquipStatChip[] {
  if (!eq) return [];
  const fIdx = clampInt(forge, 0, 3, 3);
  const chips: EquipStatChip[] = [];
  for (const m of eq.mods) {
    const val = m.values[fIdx] ?? m.values[0] ?? 0;
    const formatted = formatAttrMod(m.attr, val, mainLabel, subLabel);
    if (!formatted) continue;
    chips.push({
      label: formatted.shortLabel,
      fullLabel: formatted.label,
      value: formatted.valueText,
      tone: formatted.tone,
    });
  }
  return chips;
}

export function equipStatChipClass(tone: EquipStatChip["tone"]): string {
  if (tone === "charge") return "ef-badge ef-badge--auto font-display-num tabular-nums";
  if (tone === "special") return "ef-badge ef-badge--accent font-display-num tabular-nums";
  return "ef-badge font-display-num tabular-nums";
}
