import type { CombatT4Equip } from "#lib/domains/combat/catalog";
import { formatAttrMod } from "#lib/utils/format";
import { clampInt } from "#lib/utils/math";

export interface EquipStatChip {
  label: string;
  fullLabel: string;
  value: string;
  tone: "attr" | "special" | "charge";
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
