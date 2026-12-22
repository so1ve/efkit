import type { CombatT4Equip } from "#lib/combat";

export interface EquipStatChip {
  label: string;
  value: string;
  tone: "attr" | "special" | "charge";
}

export function getEquipStatChips(
  eq: CombatT4Equip | undefined,
  forge: number,
  mainLabel: string,
  subLabel: string
): EquipStatChip[] {
  if (!eq) return [];
  const fIdx = Math.max(0, Math.min(3, forge));
  const chips: EquipStatChip[] = [];

  for (const m of eq.mods) {
    const val = m.values[fIdx] ?? m.values[0] ?? 0;
    if (!val) continue;
    const pct = `+${(val * 100).toFixed(1).replace(/\.0$/, "")}%`;
    const flat = `+${Math.round(val)}`;

    switch (m.attr) {
      case "Str":
        chips.push({ label: "力量", value: flat, tone: "attr" });
        break;
      case "Agi":
        chips.push({ label: "敏捷", value: flat, tone: "attr" });
        break;
      case "Wisd":
        chips.push({ label: "智识", value: flat, tone: "attr" });
        break;
      case "Will":
        chips.push({ label: "意志", value: flat, tone: "attr" });
        break;
      case "Main":
        chips.push({
          label: mainLabel,
          value: val < 2 ? pct : flat,
          tone: val < 2 ? "special" : "attr",
        });
        break;
      case "Sub":
        chips.push({
          label: subLabel,
          value: val < 2 ? pct : flat,
          tone: val < 2 ? "special" : "attr",
        });
        break;
      case "Atk":
        chips.push({
          label: "攻击",
          value: val < 2 ? pct : flat,
          tone: val < 2 ? "special" : "attr",
        });
        break;
      case "MaxHp":
        chips.push({
          label: "生命",
          value: val < 5 ? pct : flat,
          tone: "attr",
        });
        break;
      case "CriticalRate":
        chips.push({ label: "暴击", value: pct, tone: "special" });
        break;
      case "UltimateSpGainScalar":
        chips.push({ label: "充能", value: pct, tone: "charge" });
        break;
      case "PhysicalAndSpellInflictionEnhance":
        chips.push({ label: "技艺", value: flat, tone: "special" });
        break;
      case "NormalAttackDamageIncrease":
        chips.push({ label: "普攻", value: pct, tone: "special" });
        break;
      case "NormalSkillDamageIncrease":
        chips.push({ label: "战技", value: pct, tone: "special" });
        break;
      case "ComboSkillDamageIncrease":
        chips.push({ label: "连携", value: pct, tone: "special" });
        break;
      case "UltimateSkillDamageIncrease":
        chips.push({ label: "终结", value: pct, tone: "special" });
        break;
      case "AllSkillDamageIncrease":
        chips.push({ label: "全技", value: pct, tone: "special" });
        break;
      case "SpellDamageIncrease":
        chips.push({ label: "法术", value: pct, tone: "special" });
        break;
      case "PhysicalDamageIncrease":
        chips.push({ label: "物理", value: pct, tone: "special" });
        break;
      case "FireAndNaturalDamageIncrease":
        chips.push({ label: "灼热/自然", value: pct, tone: "special" });
        break;
      case "CrystAndPulseDamageIncrease":
        chips.push({ label: "寒冷/电磁", value: pct, tone: "special" });
        break;
      case "DamageToBrokenUnitIncrease":
        chips.push({ label: "破防伤", value: pct, tone: "special" });
        break;
      case "HealOutputIncrease":
        chips.push({ label: "治疗", value: pct, tone: "special" });
        break;
      case "AllDamageTakenScalar": {
        const red = Math.max(0, 1 - val);
        if (red > 0) {
          chips.push({
            label: "减伤",
            value: `+${(red * 100).toFixed(1).replace(/\.0$/, "")}%`,
            tone: "special",
          });
        }
        break;
      }
    }
  }

  return chips;
}

export function equipChipClass(tone: EquipStatChip["tone"]): string {
  if (tone === "charge") return "eq-chip eq-chip--charge";
  if (tone === "special") return "eq-chip eq-chip--special";
  return "eq-chip";
}
