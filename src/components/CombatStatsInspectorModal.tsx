import { useEffect, useMemo, useState } from "react";
import { Lock, Shield, Sparkles, X } from "lucide-react";
import {
  ATTR_LABELS,
  COMBAT_CATALOG,
  decomposeWeaponRanks,
  ELEMENT_COLORS,
  ELEMENT_LABELS,
  EQUIP_BY_ID,
  formatWeaponPotentialLabel,
  getCombatOperator,
  interpolateGameDesc,
  resolveSuitIcon,
  type AttrKey,
  type CombatElement,
  type CombatT4Equip,
  type GearScope,
  type OperatorPanelReport,
  type SlotLoadoutState,
} from "../lib/combat";
import { getShipCatalogOperator } from "../lib/game-data";
import { EquipThumb } from "./CombatEquipControls";
import { OperatorAvatar } from "./OperatorAvatar";
import {
  ELITE_LABELS,
  rarityColorVar,
  WEAPON_TYPE_LABEL,
} from "./OperatorControls";

export type StatsInspectorTab = "attributes" | "equipment";

const ZH_ELITE_STAGE_NAMES = ["精零", "精一", "精二", "精三", "精四"] as const;
const EQUIP_SLOT_TITLES = ["护甲", "护手", "配件 1", "配件 2"] as const;
const EQUIP_SLOT_PARTS = [0, 1, 2, 2] as const;
const WEAPON_SKILL_TAGS = ["基础词条", "附加词条", "特性技能"] as const;

interface FormattedEquipModRow {
  key: string;
  label: string;
  currentText: string;
  rangeNote: string | null;
  isPercent: boolean;
  numericDelta: number;
}

function resolveEquipModMeta(
  attr: string,
  val: number,
  mainAttr: AttrKey,
  subAttr: AttrKey
): {
  statKey: string;
  label: string;
  isPercent: boolean;
  effectiveDelta: number;
} {
  const mainLabel = ATTR_LABELS[mainAttr];
  const subLabel = ATTR_LABELS[subAttr];

  switch (attr) {
    case "Str":
      return { statKey: "attr_str", label: "力量", isPercent: false, effectiveDelta: val };
    case "Agi":
      return { statKey: "attr_agi", label: "敏捷", isPercent: false, effectiveDelta: val };
    case "Wisd":
      return { statKey: "attr_wisd", label: "智识", isPercent: false, effectiveDelta: val };
    case "Will":
      return { statKey: "attr_will", label: "意志", isPercent: false, effectiveDelta: val };
    case "Main":
      return val < 2
        ? {
            statKey: `pct_${mainAttr}`,
            label: `${mainLabel}加成 (主能力%)`,
            isPercent: true,
            effectiveDelta: val,
          }
        : {
            statKey: `attr_${mainAttr}`,
            label: `${mainLabel} (主能力)`,
            isPercent: false,
            effectiveDelta: val,
          };
    case "Sub":
      return val < 2
        ? {
            statKey: `pct_${subAttr}`,
            label: `${subLabel}加成 (副能力%)`,
            isPercent: true,
            effectiveDelta: val,
          }
        : {
            statKey: `attr_${subAttr}`,
            label: `${subLabel} (副能力)`,
            isPercent: false,
            effectiveDelta: val,
          };
    case "Atk":
      return val < 2
        ? { statKey: "atk_pct", label: "攻击力加成", isPercent: true, effectiveDelta: val }
        : { statKey: "atk_flat", label: "固定攻击力", isPercent: false, effectiveDelta: val };
    case "MaxHp":
      return val < 5
        ? { statKey: "hp_pct", label: "最大生命值加成", isPercent: true, effectiveDelta: val }
        : { statKey: "hp_flat", label: "最大生命值", isPercent: false, effectiveDelta: val };
    case "CriticalRate":
      return { statKey: "crit_rate", label: "暴击率", isPercent: true, effectiveDelta: val };
    case "UltimateSpGainScalar":
      return {
        statKey: "ult_charge",
        label: "终结技充能效率",
        isPercent: true,
        effectiveDelta: val,
      };
    case "PhysicalAndSpellInflictionEnhance":
      return {
        statKey: "arts_intensity",
        label: "源石技艺强度",
        isPercent: false,
        effectiveDelta: val,
      };
    case "NormalAttackDamageIncrease":
      return {
        statKey: "normal_atk_dmg",
        label: "普通攻击伤害加成",
        isPercent: true,
        effectiveDelta: val,
      };
    case "NormalSkillDamageIncrease":
      return {
        statKey: "battle_skill_dmg",
        label: "战技伤害加成",
        isPercent: true,
        effectiveDelta: val,
      };
    case "ComboSkillDamageIncrease":
      return {
        statKey: "combo_skill_dmg",
        label: "连携技伤害加成",
        isPercent: true,
        effectiveDelta: val,
      };
    case "UltimateSkillDamageIncrease":
      return {
        statKey: "ult_skill_dmg",
        label: "终结技伤害加成",
        isPercent: true,
        effectiveDelta: val,
      };
    case "AllSkillDamageIncrease":
      return {
        statKey: "all_skill_dmg",
        label: "全技能伤害加成",
        isPercent: true,
        effectiveDelta: val,
      };
    case "SpellDamageIncrease":
      return {
        statKey: "spell_dmg",
        label: "法术伤害加成",
        isPercent: true,
        effectiveDelta: val,
      };
    case "PhysicalDamageIncrease":
      return {
        statKey: "phys_dmg",
        label: "物理伤害加成",
        isPercent: true,
        effectiveDelta: val,
      };
    case "FireAndNaturalDamageIncrease":
      return {
        statKey: "fire_nat_dmg",
        label: "灼热与自然伤害加成",
        isPercent: true,
        effectiveDelta: val,
      };
    case "CrystAndPulseDamageIncrease":
      return {
        statKey: "cryst_pulse_dmg",
        label: "寒冷与电磁伤害加成",
        isPercent: true,
        effectiveDelta: val,
      };
    case "DamageToBrokenUnitIncrease":
      return {
        statKey: "broken_dmg",
        label: "对失衡目标伤害加成",
        isPercent: true,
        effectiveDelta: val,
      };
    case "HealOutputIncrease":
      return {
        statKey: "heal_out",
        label: "治疗效率加成",
        isPercent: true,
        effectiveDelta: val,
      };
    case "AllDamageTakenScalar": {
      const red = Math.max(0, 1 - val);
      return {
        statKey: "dmg_red",
        label: "全类型伤害减免",
        isPercent: true,
        effectiveDelta: red,
      };
    }
    default:
      return {
        statKey: attr,
        label: attr,
        isPercent: Math.abs(val) < 2,
        effectiveDelta: val,
      };
  }
}

function formatBonusVal(val: number, isPercent: boolean): string {
  if (isPercent) {
    return `+${(val * 100).toFixed(1)}%`;
  }
  const rounded = Math.abs(val - Math.round(val)) < 0.05 ? Math.round(val) : Number(val.toFixed(1));
  return `+${rounded.toLocaleString()}`;
}

function formatEquipModsDetailed(
  eq: CombatT4Equip | undefined,
  forge: number,
  mainAttr: AttrKey,
  subAttr: AttrKey
): FormattedEquipModRow[] {
  if (!eq) return [];
  const fIdx = Math.max(0, Math.min(3, forge));
  return eq.mods.map((m, idx) => {
    const curRaw = m.values[fIdx] ?? m.values[0] ?? 0;
    const baseRaw = m.values[0] ?? curRaw;
    const maxRaw = m.values[3] ?? curRaw;
    const curMeta = resolveEquipModMeta(m.attr, curRaw, mainAttr, subAttr);
    const baseMeta = resolveEquipModMeta(m.attr, baseRaw, mainAttr, subAttr);
    const maxMeta = resolveEquipModMeta(m.attr, maxRaw, mainAttr, subAttr);

    const curText = formatBonusVal(curMeta.effectiveDelta, curMeta.isPercent);
    const baseText = formatBonusVal(baseMeta.effectiveDelta, baseMeta.isPercent);
    const maxText = formatBonusVal(maxMeta.effectiveDelta, maxMeta.isPercent);

    let rangeNote: string | null = null;
    if (baseText !== maxText) {
      rangeNote =
        fIdx === 3
          ? `初值 ${baseText}`
          : fIdx === 0
            ? `满锻 ${maxText}`
            : `初值 ${baseText} / 满锻 ${maxText}`;
    }

    return {
      key: `${m.attr}-${idx}`,
      label: curMeta.label,
      currentText: curText,
      rangeNote,
      isPercent: curMeta.isPercent,
      numericDelta: curMeta.effectiveDelta,
    };
  });
}

interface AggregatedGearStatRow {
  key: string;
  order: number;
  label: string;
  isPercent: boolean;
  equipVal: number;
  suitVal: number;
  weaponVal: number;
}

const STAT_ORDER: Record<string, { order: number; label: string; isPercent: boolean }> = {
  wpn_base_atk: { order: 1, label: "武器基础攻击力", isPercent: false },
  equip_base_def: { order: 2, label: "装备基础防御力", isPercent: false },
  attr_str: { order: 10, label: "力量", isPercent: false },
  attr_agi: { order: 11, label: "敏捷", isPercent: false },
  attr_wisd: { order: 12, label: "智识", isPercent: false },
  attr_will: { order: 13, label: "意志", isPercent: false },
  pct_str: { order: 14, label: "力量百分比加成", isPercent: true },
  pct_agi: { order: 15, label: "敏捷百分比加成", isPercent: true },
  pct_wisd: { order: 16, label: "智识百分比加成", isPercent: true },
  pct_will: { order: 17, label: "意志百分比加成", isPercent: true },
  atk_pct: { order: 20, label: "常驻攻击力加成", isPercent: true },
  atk_flat: { order: 21, label: "固定攻击力", isPercent: false },
  hp_flat: { order: 22, label: "最大生命值", isPercent: false },
  hp_pct: { order: 23, label: "最大生命值加成", isPercent: true },
  crit_rate: { order: 30, label: "暴击率", isPercent: true },
  ult_charge: { order: 31, label: "终结技充能效率", isPercent: true },
  arts_intensity: { order: 32, label: "源石技艺强度", isPercent: false },
  combo_cd: { order: 33, label: "连携技冷却缩减", isPercent: true },
  poise_up: { order: 34, label: "失衡效率加成", isPercent: true },
  heal_out: { order: 35, label: "治疗效率加成", isPercent: true },
  dmg_red: { order: 36, label: "全类型伤害减免", isPercent: true },
  phys_dmg: { order: 40, label: "物理伤害加成", isPercent: true },
  fire_dmg: { order: 41, label: "灼热伤害加成", isPercent: true },
  pulse_dmg: { order: 42, label: "电磁伤害加成", isPercent: true },
  cryst_dmg: { order: 43, label: "寒冷伤害加成", isPercent: true },
  nat_dmg: { order: 44, label: "自然伤害加成", isPercent: true },
  spell_dmg: { order: 45, label: "法术伤害加成", isPercent: true },
  all_dmg: { order: 46, label: "全类型伤害加成", isPercent: true },
  normal_atk_dmg: { order: 50, label: "普通攻击伤害加成", isPercent: true },
  battle_skill_dmg: { order: 51, label: "战技伤害加成", isPercent: true },
  combo_skill_dmg: { order: 52, label: "连携技伤害加成", isPercent: true },
  ult_skill_dmg: { order: 53, label: "终结技伤害加成", isPercent: true },
  all_skill_dmg: { order: 54, label: "全技能伤害加成", isPercent: true },
  broken_dmg: { order: 55, label: "对失衡目标伤害加成", isPercent: true },
};

function computeAggregatedGearStats(
  loadout: SlotLoadoutState,
  effectiveWeaponId: string,
  effectiveEquipIds: readonly string[],
  mainAttr: AttrKey,
  subAttr: AttrKey
): AggregatedGearStatRow[] {
  const map = new Map<string, AggregatedGearStatRow>();

  const add = (
    key: string,
    source: "equip" | "suit" | "weapon",
    delta: number,
    fallbackLabel?: string,
    fallbackPct?: boolean
  ) => {
    if (!delta || Math.abs(delta) < 1e-6) return;
    const spec = STAT_ORDER[key] ?? {
      order: 99,
      label: fallbackLabel ?? key,
      isPercent: fallbackPct ?? Math.abs(delta) < 2,
    };
    let label = spec.label;
    if (key === `attr_${mainAttr}`) label = `${ATTR_LABELS[mainAttr]} (主能力)`;
    else if (key === `attr_${subAttr}`) label = `${ATTR_LABELS[subAttr]} (副能力)`;

    const cur = map.get(key) ?? {
      key,
      order: spec.order,
      label,
      isPercent: spec.isPercent,
      equipVal: 0,
      suitVal: 0,
      weaponVal: 0,
    };
    if (source === "equip") cur.equipVal += delta;
    else if (source === "suit") cur.suitVal += delta;
    else cur.weaponVal += delta;
    map.set(key, cur);
  };

  // 1. 4 Equipped T4 Gold Pieces
  const forgeIdx = Math.max(0, Math.min(3, loadout.equipForge ?? 3));
  const suitCounts = new Map<string, number>();

  for (const eid of effectiveEquipIds.slice(0, 4)) {
    const eq = EQUIP_BY_ID.get(eid);
    if (!eq) continue;
    if (eq.baseDef) {
      add("equip_base_def", "equip", eq.baseDef);
    }
    if (eq.suitId) {
      suitCounts.set(eq.suitId, (suitCounts.get(eq.suitId) ?? 0) + 1);
    }
    for (const m of eq.mods) {
      const val = m.values[forgeIdx] ?? m.values[0] ?? 0;
      if (!val) continue;
      if (m.attr === "FireAndNaturalDamageIncrease") {
        add("fire_dmg", "equip", val);
        add("nat_dmg", "equip", val);
        continue;
      }
      if (m.attr === "CrystAndPulseDamageIncrease") {
        add("cryst_dmg", "equip", val);
        add("pulse_dmg", "equip", val);
        continue;
      }
      const meta = resolveEquipModMeta(m.attr, val, mainAttr, subAttr);
      add(meta.statKey, "equip", meta.effectiveDelta, meta.label, meta.isPercent);
    }
  }

  // 2. Active 3-Piece Set Bonus (permanent panel stats)
  for (const [sid, cnt] of suitCounts) {
    const suit = COMBAT_CATALOG.suits[sid];
    if (!suit || cnt < suit.equipCount) continue;
    const bb = suit.bb;
    if (bb.str_up) add("attr_str", "suit", bb.str_up);
    if (bb.agi_up) add("attr_agi", "suit", bb.agi_up);
    if (bb.wisd_up) add("attr_wisd", "suit", bb.wisd_up);
    if (bb.will_up) add("attr_will", "suit", bb.will_up);
    if (bb.hp_up) add("hp_flat", "suit", bb.hp_up);
    if (bb.comboskill_cooldown) {
      add("combo_cd", "suit", Math.max(0, 1 - bb.comboskill_cooldown));
    }
    if (bb.ultimate_gain_up) add("ult_charge", "suit", bb.ultimate_gain_up);
    if (bb.phy_spell_up && suit.id !== "suit_spellburst") {
      add("arts_intensity", "suit", bb.phy_spell_up);
    }
    if (bb.crit_up) add("crit_rate", "suit", bb.crit_up);
    if (bb.poise_up) add("poise_up", "suit", bb.poise_up);
    if (
      (suit.id === "suit_atk02" ||
        suit.id === "suit_attri01" ||
        suit.id === "suit_crush_fracture" ||
        suit.id === "suit_expend_spell01" ||
        suit.id === "suit_poise01") &&
      bb.atk_up
    ) {
      add("atk_pct", "suit", bb.atk_up);
    }
    if (suit.id === "suit_burst01" && bb.skill_dmg_up) {
      add("all_skill_dmg", "suit", bb.skill_dmg_up);
    }
    if (suit.id === "suit_generaltype") {
      if (bb.dmg_up) add("all_dmg", "suit", bb.dmg_up);
      if (bb.dmg_taken_down && bb.dmg_taken_down < 1) {
        add("dmg_red", "suit", 1 - bb.dmg_taken_down);
      }
    }
    if (suit.id === "suit_heal01" && bb.heal_up) {
      add("heal_out", "suit", bb.heal_up);
    }
    if (suit.id === "suit_spellburst" && bb.spell_dmg_up) {
      add("spell_dmg", "suit", bb.spell_dmg_up);
    }
    break;
  }

  // 3. Equipped Weapon Base ATK & Skills 1..2 + Permanent Skill 3 Stats
  const wpn = COMBAT_CATALOG.weapons[effectiveWeaponId];
  if (wpn) {
    const wLvIdx = Math.max(0, Math.min(89, (loadout.weaponLevel || 90) - 1));
    const baseAtk = wpn.baseAtk[wLvIdx] ?? wpn.baseAtk[wpn.baseAtk.length - 1] ?? 0;
    if (baseAtk > 0) {
      add("wpn_base_atk", "weapon", baseAtk);
    }

    wpn.skills.forEach((sk, idx) => {
      if (!sk.ranks.length) return;
      const rank = Math.max(1, Math.min(sk.ranks.length, loadout.weaponRanks[idx] ?? 4));
      const bb = sk.ranks[rank - 1] ?? {};
      const isTermStat = idx < 2;

      // Skills 1 & 2 are always permanent attribute terms; Skill 3 includes leading permanent clause if unconditional
      const firstSentence = (sk.rawDesc || sk.desc || "").split("\n")[0] ?? "";
      const firstClauseIsPermanent =
        isTermStat ||
        (!firstSentence.includes("时") &&
          !firstSentence.includes("后") &&
          !firstSentence.includes("期间") &&
          !firstSentence.includes("高于") &&
          !firstSentence.includes("低于"));

      if (!firstClauseIsPermanent) return;

      const pickFirstClauseKeys = (key: string): number | undefined => {
        if (isTermStat) return bb[key];
        return firstSentence.includes(`{${key}`) ? bb[key] : undefined;
      };

      const vStr = pickFirstClauseKeys("str");
      if (vStr) add("attr_str", "weapon", vStr);
      const vAgi = pickFirstClauseKeys("agi");
      if (vAgi) add("attr_agi", "weapon", vAgi);
      const vWisd = pickFirstClauseKeys("wisd");
      if (vWisd) add("attr_wisd", "weapon", vWisd);
      const vWill = pickFirstClauseKeys("will");
      if (vWill) add("attr_will", "weapon", vWill);
      const vMain = pickFirstClauseKeys("mainattr");
      if (vMain) add(`attr_${mainAttr}`, "weapon", vMain);
      const vMainPct = pickFirstClauseKeys("primary_attr_up");
      if (vMainPct) add(`pct_${mainAttr}`, "weapon", vMainPct);
      const vSubPct = pickFirstClauseKeys("second_attr_up");
      if (vSubPct) add(`pct_${subAttr}`, "weapon", vSubPct);
      const vAllPct = pickFirstClauseKeys("all_attr_up");
      if (vAllPct) {
        add("pct_str", "weapon", vAllPct);
        add("pct_agi", "weapon", vAllPct);
        add("pct_wisd", "weapon", vAllPct);
        add("pct_will", "weapon", vAllPct);
      }

      for (const k of ["atk", "atk_up", "atk_up1"] as const) {
        const v = pickFirstClauseKeys(k);
        if (v) add(v < 2 ? "atk_pct" : "atk_flat", "weapon", v);
      }
      for (const k of ["crirate", "crit_up"] as const) {
        const v = pickFirstClauseKeys(k);
        if (v) add("crit_rate", "weapon", v);
      }
      for (const k of ["usgs", "usp", "ultimate_gain_up"] as const) {
        const v = pickFirstClauseKeys(k);
        if (v) add("ult_charge", "weapon", v);
      }
      for (const k of ["physpell", "phy_spell_up"] as const) {
        const v = pickFirstClauseKeys(k);
        if (v) add("arts_intensity", "weapon", v);
      }
      const vHp = pickFirstClauseKeys("hp_up");
      if (vHp) add("hp_pct", "weapon", vHp);
      for (const k of ["heal", "heal_up"] as const) {
        const v = pickFirstClauseKeys(k);
        if (v) add("heal_out", "weapon", v);
      }
      for (const k of ["phydam", "phy_damage_up"] as const) {
        const v = pickFirstClauseKeys(k);
        if (v) add("phys_dmg", "weapon", v);
      }
      const vPhySk = pickFirstClauseKeys("phy_dmg_up");
      if (vPhySk) {
        if (firstSentence.includes("战技和终结技")) {
          add("battle_skill_dmg", "weapon", vPhySk);
          add("ult_skill_dmg", "weapon", vPhySk);
        } else {
          add("phys_dmg", "weapon", vPhySk);
        }
      }
      for (const k of ["firedam", "fire_dmg_up"] as const) {
        const v = pickFirstClauseKeys(k);
        if (v) add("fire_dmg", "weapon", v);
      }
      for (const k of ["electrondam", "pulse_dmg_up"] as const) {
        const v = pickFirstClauseKeys(k);
        if (v) add("pulse_dmg", "weapon", v);
      }
      for (const k of ["crystdam", "cryst_dmg_up"] as const) {
        const v = pickFirstClauseKeys(k);
        if (v) add("cryst_dmg", "weapon", v);
      }
      for (const k of ["naturaldam", "nature_dmg_up"] as const) {
        const v = pickFirstClauseKeys(k);
        if (v) add("nat_dmg", "weapon", v);
      }
      for (const k of ["spelldam", "spell_dmg_up"] as const) {
        const v = pickFirstClauseKeys(k);
        if (v) add("spell_dmg", "weapon", v);
      }
      const vDmgUp = pickFirstClauseKeys("dmg_up");
      if (vDmgUp) {
        if (firstSentence.includes("终结技")) add("ult_skill_dmg", "weapon", vDmgUp);
        else if (firstSentence.includes("连携技")) add("combo_skill_dmg", "weapon", vDmgUp);
        else if (firstSentence.includes("战技")) add("battle_skill_dmg", "weapon", vDmgUp);
        else add("all_skill_dmg", "weapon", vDmgUp);
      }
    });
  }

  return Array.from(map.values()).sort((a, b) => a.order - b.order);
}

interface StatRowSpec {
  label: string;
  valueText: string;
  subNote?: string;
  isBoosted: boolean;
  highlightElem?: CombatElement;
}

function StatTableSection({
  title,
  rows,
  onlyBoosted,
}: {
  title: string;
  rows: readonly StatRowSpec[];
  onlyBoosted: boolean;
}) {
  const visible = onlyBoosted ? rows.filter((r) => r.isBoosted) : rows;
  if (visible.length === 0) return null;

  return (
    <div className="rounded-md border border-[var(--border)] bg-[var(--surface)]">
      <div className="border-b border-[var(--border-subtle)] bg-[var(--surface-subtle)]/65 px-3 py-1.5 text-xs font-bold text-[var(--ink)]">
        {title}
      </div>
      <dl className="divide-y divide-[var(--border-subtle)]">
        {visible.map((row) => (
          <div
            key={row.label}
            className="flex items-center justify-between gap-3 px-3 py-1.5 text-xs tabular-nums"
          >
            <dt className="min-w-0">
              <span
                className={
                  row.isBoosted
                    ? "font-semibold text-[var(--ink)]"
                    : "text-[var(--ink-muted)]"
                }
                style={
                  row.highlightElem && row.isBoosted
                    ? { color: ELEMENT_COLORS[row.highlightElem] }
                    : undefined
                }
              >
                {row.label}
              </span>
              {row.subNote && (
                <span className="ml-1.5 text-[10.5px] text-[var(--ink-muted)]">
                  {row.subNote}
                </span>
              )}
            </dt>
            <dd
              className={`shrink-0 font-display-num text-xs ${
                row.isBoosted
                  ? "font-bold text-[var(--ink)]"
                  : "font-medium text-[var(--ink-muted)]"
              }`}
            >
              {row.valueText}
            </dd>
          </div>
        ))}
      </dl>
    </div>
  );
}

export interface CombatStatsInspectorSlotData {
  slotIndex: number;
  loadout: SlotLoadoutState;
  effectiveWeaponId: string;
  effectiveEquipIds: readonly string[];
  panel: OperatorPanelReport | null;
}

export function CombatStatsInspectorModal({
  open,
  initialTab = "attributes",
  activeSlotIndex,
  slots,
  gearScope,
  onSelectSlot,
  onClose,
}: {
  open: boolean;
  initialTab?: StatsInspectorTab;
  activeSlotIndex: number;
  slots: readonly CombatStatsInspectorSlotData[];
  gearScope: GearScope;
  onSelectSlot: (slotIdx: number) => void;
  onClose: () => void;
}) {
  const [tab, setTab] = useState<StatsInspectorTab>(initialTab);
  const [onlyBoostedAttrs, setOnlyBoostedAttrs] = useState(false);
  const [gearSummaryScope, setGearSummaryScope] = useState<"equips_only" | "all_gear">(
    "all_gear"
  );

  useEffect(() => {
    if (open) {
      setTab(initialTab);
    }
  }, [open, initialTab]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose]);

  const currentSlot =
    slots.find((s) => s.slotIndex === activeSlotIndex && s.loadout.operatorName) ??
    slots.find((s) => s.loadout.operatorName) ??
    null;

  const op = currentSlot
    ? getCombatOperator(currentSlot.loadout.operatorId || currentSlot.loadout.operatorName)
    : undefined;
  const shipOp = currentSlot
    ? getShipCatalogOperator(
        currentSlot.loadout.operatorId || currentSlot.loadout.operatorName
      )
    : undefined;
  const panel = currentSlot?.panel ?? null;

  const aggregatedGearRows = useMemo(() => {
    if (!currentSlot || !op) return [];
    return computeAggregatedGearStats(
      currentSlot.loadout,
      currentSlot.effectiveWeaponId,
      currentSlot.effectiveEquipIds,
      op.mainAttr,
      op.subAttr
    );
  }, [currentSlot, op]);

  if (!open || !currentSlot || !op) return null;

  const { loadout, effectiveWeaponId, effectiveEquipIds } = currentSlot;
  const weapon = COMBAT_CATALOG.weapons[effectiveWeaponId];
  const weaponPotInfo = decomposeWeaponRanks(loadout.weaponRanks);
  const isEquipAutoScope = gearScope !== "locked_only";
  const isWeaponAutoScope = gearScope === "weapons_and_equips";

  // Count suit distribution across 4 pieces
  const suitPieceIndices = new Map<string, number[]>();
  effectiveEquipIds.slice(0, 4).forEach((eid, idx) => {
    const eq = EQUIP_BY_ID.get(eid);
    if (eq?.suitId) {
      const prev = suitPieceIndices.get(eq.suitId) ?? [];
      prev.push(idx);
      suitPieceIndices.set(eq.suitId, prev);
    }
  });
  let primarySuitId: string | null = null;
  let primarySuitSlots: number[] = [];
  for (const [sid, idxs] of suitPieceIndices) {
    if (idxs.length > primarySuitSlots.length) {
      primarySuitId = sid;
      primarySuitSlots = idxs;
    }
  }
  const primarySuit = primarySuitId ? COMBAT_CATALOG.suits[primarySuitId] : undefined;
  const isPrimarySuitActive = Boolean(
    primarySuit && primarySuitSlots.length >= primarySuit.equipCount
  );

  // Build in-game attribute tables when panel is available
  const advancedRows: StatRowSpec[] = panel
    ? [
        {
          label: "暴击率",
          valueText: `${(panel.critRate * 100).toFixed(1)}%`,
          subNote:
            panel.critRate > 0.0505
              ? `基础 5.0% + ${((panel.critRate - 0.05) * 100).toFixed(1)}%`
              : "基础 5.0%",
          isBoosted: panel.critRate > 0.0505,
        },
        {
          label: "暴击伤害",
          valueText: `${(panel.critDmg * 100).toFixed(1)}%`,
          subNote:
            panel.critDmg > 0.5005
              ? `基础 50.0% + ${((panel.critDmg - 0.5) * 100).toFixed(1)}%`
              : "基础 50.0%",
          isBoosted: panel.critDmg > 0.5005,
        },
        {
          label: "终结技充能效率",
          valueText: `${(panel.ultChargeEff * 100).toFixed(1)}%`,
          subNote: `终结技能量 ${panel.effectiveUltCost}`,
          isBoosted: panel.ultChargeEff > 1.0005,
        },
        {
          label: "源石技艺强度",
          valueText: `${panel.artsIntensity}`,
          subNote:
            panel.artsIntensity > 0
              ? `法术爆发/异常反应 +${panel.artsIntensity}.0%`
              : undefined,
          isBoosted: panel.artsIntensity > 0,
        },
        {
          label: "失衡效率加成",
          valueText: `+${(panel.poiseBonus * 100).toFixed(1)}%`,
          isBoosted: panel.poiseBonus > 1e-4,
        },
        {
          label: "连携技冷却缩减",
          valueText: `+${(panel.comboCdReduction * 100).toFixed(1)}%`,
          subNote:
            Math.abs(panel.potentialComboCdDelta) > 1e-4
              ? `潜能 ${panel.potentialComboCdDelta > 0 ? `+${panel.potentialComboCdDelta}` : panel.potentialComboCdDelta}s`
              : undefined,
          isBoosted:
            panel.comboCdReduction > 1e-4 ||
            Math.abs(panel.potentialComboCdDelta) > 1e-4,
        },
        {
          label: "治疗效率加成",
          valueText: `+${(panel.healOutputBonus * 100).toFixed(1)}%`,
          isBoosted: panel.healOutputBonus > 1e-4,
        },
        {
          label: "承受治疗效率加成",
          valueText: `+${(panel.healTakenBonus * 100).toFixed(1)}%`,
          subNote: "意志转化",
          isBoosted: panel.healTakenBonus > 1e-4,
        },
      ]
    : [];

  const defenseRows: StatRowSpec[] = panel
    ? [
        {
          label: "全类型伤害减免",
          valueText: `+${(panel.dmgTakenReduction * 100).toFixed(1)}%`,
          isBoosted: panel.dmgTakenReduction > 1e-4,
        },
        {
          label: "物理抗性",
          valueText: `${(panel.physRes * 100).toFixed(1)}%`,
          subNote: "敏捷转化 (上限 90%)",
          isBoosted: panel.physRes > 1e-4,
        },
        {
          label: "法术抗性 (灼热/电磁/寒冷/自然)",
          valueText: `${(panel.spellRes * 100).toFixed(1)}%`,
          subNote: "智识转化 (上限 90%)",
          isBoosted: panel.spellRes > 1e-4,
        },
      ]
    : [];

  const elemDamageRows: StatRowSpec[] = panel
    ? [
        {
          label: "物理伤害加成",
          valueText: `+${(panel.elemDmgBonus.Physical * 100).toFixed(1)}%`,
          isBoosted: panel.elemDmgBonus.Physical > 1e-4,
          highlightElem: "Physical",
        },
        {
          label: "灼热伤害加成",
          valueText: `+${(panel.elemDmgBonus.Fire * 100).toFixed(1)}%`,
          isBoosted: panel.elemDmgBonus.Fire > 1e-4,
          highlightElem: "Fire",
        },
        {
          label: "电磁伤害加成",
          valueText: `+${(panel.elemDmgBonus.Pulse * 100).toFixed(1)}%`,
          isBoosted: panel.elemDmgBonus.Pulse > 1e-4,
          highlightElem: "Pulse",
        },
        {
          label: "寒冷伤害加成",
          valueText: `+${(panel.elemDmgBonus.Cryst * 100).toFixed(1)}%`,
          isBoosted: panel.elemDmgBonus.Cryst > 1e-4,
          highlightElem: "Cryst",
        },
        {
          label: "自然伤害加成",
          valueText: `+${(panel.elemDmgBonus.Natural * 100).toFixed(1)}%`,
          isBoosted: panel.elemDmgBonus.Natural > 1e-4,
          highlightElem: "Natural",
        },
        {
          label: "法术伤害加成",
          valueText: `+${(panel.spellDmgBonus * 100).toFixed(1)}%`,
          subNote: "作用于灼热/电磁/寒冷/自然",
          isBoosted: panel.spellDmgBonus > 1e-4,
        },
        {
          label: "全类型伤害加成",
          valueText: `+${(panel.allDmgBonus * 100).toFixed(1)}%`,
          isBoosted: panel.allDmgBonus > 1e-4,
        },
      ]
    : [];

  const skillDamageRows: StatRowSpec[] = panel
    ? [
        {
          label: "普通攻击伤害加成",
          valueText: `+${(panel.normalAttackDmgBonus * 100).toFixed(1)}%`,
          isBoosted: panel.normalAttackDmgBonus > 1e-4,
        },
        {
          label: "战技伤害加成",
          valueText: `+${(panel.battleSkillDmgBonus * 100).toFixed(1)}%`,
          isBoosted: panel.battleSkillDmgBonus > 1e-4,
        },
        {
          label: "连携技伤害加成",
          valueText: `+${(panel.comboSkillDmgBonus * 100).toFixed(1)}%`,
          isBoosted: panel.comboSkillDmgBonus > 1e-4,
        },
        {
          label: "终结技伤害加成",
          valueText: `+${(panel.ultSkillDmgBonus * 100).toFixed(1)}%`,
          isBoosted: panel.ultSkillDmgBonus > 1e-4,
        },
        {
          label: "全技能伤害加成",
          valueText: `+${(panel.allSkillDmgBonus * 100).toFixed(1)}%`,
          subNote: "作用于战技/连携/终结",
          isBoosted: panel.allSkillDmgBonus > 1e-4,
        },
        {
          label: "对失衡目标伤害加成",
          valueText: `+${(panel.brokenDmgBonus * 100).toFixed(1)}%`,
          subNote: "失衡基础易伤另计 +30.0%",
          isBoosted: panel.brokenDmgBonus > 1e-4,
        },
      ]
    : [];

  const fourAttrs: readonly {
    key: AttrKey;
    idx: 0 | 1 | 2 | 3;
    val: number;
    base: number;
    derivedNote: string;
  }[] = panel
    ? [
        {
          key: "str",
          idx: 0,
          val: panel.strVal,
          base: panel.baseAttrs?.[0] ?? panel.strVal,
          derivedNote: `生命上限 +${(panel.strVal * 5).toLocaleString()}`,
        },
        {
          key: "agi",
          idx: 1,
          val: panel.agiVal,
          base: panel.baseAttrs?.[1] ?? panel.agiVal,
          derivedNote: `物理抗性 +${(panel.physRes * 100).toFixed(1)}%`,
        },
        {
          key: "wisd",
          idx: 2,
          val: panel.wisdVal,
          base: panel.baseAttrs?.[2] ?? panel.wisdVal,
          derivedNote: `法术抗性 +${(panel.spellRes * 100).toFixed(1)}%`,
        },
        {
          key: "will",
          idx: 3,
          val: panel.willVal,
          base: panel.baseAttrs?.[3] ?? panel.willVal,
          derivedNote: `受治疗 +${(panel.healTakenBonus * 100).toFixed(1)}%`,
        },
      ]
    : [];

  const visibleAggregatedGear = aggregatedGearRows.filter((row) => {
    const total =
      gearSummaryScope === "equips_only"
        ? row.equipVal + row.suitVal
        : row.equipVal + row.suitVal + row.weaponVal;
    return Math.abs(total) > 1e-5;
  });

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={`${op.name} 属性与装备加成详情`}
      onClick={onClose}
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-2 sm:p-4"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="flex max-h-[90vh] w-full max-w-4xl flex-col overflow-hidden rounded-lg border border-[var(--border-strong)] bg-[var(--surface)] shadow-2xl"
      >
        {/* Sticky Top Bar: 01..04 Squad Switcher + 2 View Tabs + Close */}
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border)] bg-[var(--surface-subtle)]/75 px-3 py-2">
          <div
            role="tablist"
            aria-label="切换查看小队干员"
            className="flex flex-wrap items-center gap-1"
          >
            {slots.map((s) => {
              if (!s.loadout.operatorName) return null;
              const active = s.slotIndex === currentSlot.slotIndex;
              return (
                <button
                  key={s.slotIndex}
                  type="button"
                  role="tab"
                  aria-selected={active}
                  onClick={() => onSelectSlot(s.slotIndex)}
                  className={`inline-flex h-7 items-center gap-1.5 rounded border px-2 text-xs transition-colors ${
                    active
                      ? "border-[var(--accent)] bg-[var(--accent-bg)] font-bold text-[var(--ink)]"
                      : "border-[var(--border)] bg-[var(--surface)] font-medium text-[var(--ink-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
                  }`}
                >
                  <span className="font-display-num text-[11px] text-[var(--ink-muted)]">
                    0{s.slotIndex + 1}
                  </span>
                  <OperatorAvatar name={s.loadout.operatorName} size="xs" />
                  <span>{s.loadout.operatorName}</span>
                </button>
              );
            })}
          </div>

          <div className="flex w-full items-center justify-between gap-2 sm:w-auto sm:justify-end">
            <div
              role="tablist"
              aria-label="面板视图切换"
              className="inline-flex h-7 items-center rounded border border-[var(--border)] bg-[var(--surface)] p-0.5 text-xs"
            >
              <button
                type="button"
                role="tab"
                aria-selected={tab === "attributes"}
                onClick={() => setTab("attributes")}
                className={`h-full rounded-xs px-2.5 transition-colors ${
                  tab === "attributes"
                    ? "bg-[var(--ink)] font-bold text-[var(--surface)]"
                    : "font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
                }`}
              >
                干员属性面板
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={tab === "equipment"}
                onClick={() => setTab("equipment")}
                className={`h-full rounded-xs px-2.5 transition-colors ${
                  tab === "equipment"
                    ? "bg-[var(--ink)] font-bold text-[var(--surface)]"
                    : "font-medium text-[var(--ink-secondary)] hover:text-[var(--ink)]"
                }`}
              >
                装备属性加成
              </button>
            </div>

            <button
              type="button"
              aria-label="关闭属性与装备详情"
              onClick={onClose}
              className="inline-flex h-7 w-7 items-center justify-center rounded border border-[var(--border)] bg-[var(--surface)] text-[var(--ink-muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--ink)]"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        {/* Operator Identity Strip */}
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--surface)] px-3.5 py-2.5">
          <div className="flex min-w-0 items-center gap-2.5">
            <OperatorAvatar name={op.name} size="md" />
            <div className="min-w-0">
              <div className="flex flex-wrap items-center gap-1.5">
                <h2 className="text-sm font-bold text-[var(--ink)]">{op.name}</h2>
                <span
                  className="text-xs font-bold"
                  style={{ color: rarityColorVar(op.rarity) }}
                >
                  {op.rarity}★
                </span>
                <span
                  className="rounded-xs px-1.5 py-0.2 text-[11px] font-semibold"
                  style={{
                    color: ELEMENT_COLORS[op.element],
                    backgroundColor: "var(--surface-subtle)",
                  }}
                >
                  {ELEMENT_LABELS[op.element]}
                </span>
                <span className="text-xs text-[var(--ink-secondary)]">
                  {shipOp?.profession ? `${shipOp.profession} / ` : ""}
                  {WEAPON_TYPE_LABEL[op.weaponType] ?? "武器"}
                </span>
                {panel?.activeStance && (
                  <span className="rounded border border-[var(--border)] bg-[var(--surface-subtle)] px-1.5 py-0.2 text-[11px] font-semibold text-[var(--ink)]">
                    {panel.activeStance}
                  </span>
                )}
              </div>
              <div className="mt-0.5 flex flex-wrap items-center gap-2 text-[11px] tabular-nums text-[var(--ink-muted)]">
                <span>
                  {ZH_ELITE_STAGE_NAMES[loadout.elite] ??
                    ELITE_LABELS[loadout.elite] ??
                    `精${loadout.elite}`}{" "}
                  Lv.{loadout.level}
                </span>
                <span>/</span>
                <span>干员 {loadout.potential}潜</span>
                {weapon && (
                  <>
                    <span>/</span>
                    <span>
                      {weapon.name} Lv.{loadout.weaponLevel}{" "}
                      {formatWeaponPotentialLabel(weaponPotInfo.potential)}
                    </span>
                  </>
                )}
                <span>/</span>
                <span>金装精锻 +{loadout.equipForge ?? 3}</span>
              </div>
            </div>
          </div>

          {tab === "attributes" ? (
            <div
              role="group"
              aria-label="属性行筛选"
              className="inline-flex h-6 items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5 text-[11px]"
            >
              <button
                type="button"
                onClick={() => setOnlyBoostedAttrs(false)}
                className={`h-full rounded-xs px-2 transition-colors ${
                  !onlyBoostedAttrs
                    ? "bg-[var(--surface)] font-bold text-[var(--ink)] shadow-2xs"
                    : "font-medium text-[var(--ink-muted)] hover:text-[var(--ink)]"
                }`}
              >
                全部属性
              </button>
              <button
                type="button"
                onClick={() => setOnlyBoostedAttrs(true)}
                className={`h-full rounded-xs px-2 transition-colors ${
                  onlyBoostedAttrs
                    ? "bg-[var(--surface)] font-bold text-[var(--ink)] shadow-2xs"
                    : "font-medium text-[var(--ink-muted)] hover:text-[var(--ink)]"
                }`}
              >
                仅加成项
              </button>
            </div>
          ) : (
            <div
              role="group"
              aria-label="装备加成汇总口径"
              className="inline-flex h-6 items-center rounded border border-[var(--border)] bg-[var(--surface-subtle)] p-0.5 text-[11px]"
            >
              <button
                type="button"
                onClick={() => setGearSummaryScope("all_gear")}
                className={`h-full rounded-xs px-2 transition-colors ${
                  gearSummaryScope === "all_gear"
                    ? "bg-[var(--surface)] font-bold text-[var(--ink)] shadow-2xs"
                    : "font-medium text-[var(--ink-muted)] hover:text-[var(--ink)]"
                }`}
              >
                含武器全部穿戴
              </button>
              <button
                type="button"
                onClick={() => setGearSummaryScope("equips_only")}
                className={`h-full rounded-xs px-2 transition-colors ${
                  gearSummaryScope === "equips_only"
                    ? "bg-[var(--surface)] font-bold text-[var(--ink)] shadow-2xs"
                    : "font-medium text-[var(--ink-muted)] hover:text-[var(--ink)]"
                }`}
              >
                仅4件装备+套装
              </button>
            </div>
          )}
        </div>

        {/* Scrollable Content Body */}
        <div className="flex-1 space-y-3.5 overflow-y-auto p-3.5">
          {tab === "attributes" ? (
            panel ? (
              <>
                {/* 1. Primary Combat Stats: HP / ATK / DEF */}
                <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-3">
                  <div className="rounded-md border border-[var(--border)] bg-[var(--surface-subtle)]/45 px-3 py-2 tabular-nums">
                    <div className="flex items-baseline justify-between gap-2">
                      <span className="text-xs font-semibold text-[var(--ink-secondary)]">
                        最大生命值
                      </span>
                      <span className="font-display-num text-lg font-bold text-[var(--ink)]">
                        {panel.hp.toLocaleString()}
                      </span>
                    </div>
                    <div className="mt-1 text-[11px] text-[var(--ink-muted)]">
                      基础 {panel.baseHp.toLocaleString()} + 加成{" "}
                      <span className="font-semibold text-[var(--ok)]">
                        +{Math.max(0, panel.hp - panel.baseHp).toLocaleString()}
                      </span>{" "}
                      (力量 +{(panel.strVal * 5).toLocaleString()})
                    </div>
                  </div>

                  <div className="rounded-md border border-[var(--accent)]/60 bg-[var(--accent-bg)]/35 px-3 py-2 tabular-nums">
                    <div className="flex items-baseline justify-between gap-2">
                      <span className="text-xs font-semibold text-[var(--ink)]">
                        攻击力
                      </span>
                      <span className="font-display-num text-lg font-bold text-[var(--ink)]">
                        {Math.round(panel.panelAtk).toLocaleString()}
                      </span>
                    </div>
                    <div className="mt-1 flex flex-wrap items-center gap-x-1.5 gap-y-0.5 text-[11px] text-[var(--ink-secondary)]">
                      <span className="whitespace-nowrap">
                        白值 {panel.baseAtkTotal} ({panel.baseOpAtk}+{panel.baseWeaponAtk})
                      </span>
                      <span className="text-[var(--ink-muted)]">/</span>
                      <span className="whitespace-nowrap">
                        攻加成 +{(panel.permanentAtkPct * 100).toFixed(1)}%
                        {panel.flatAtk > 0 ? ` (+${Math.round(panel.flatAtk)})` : ""}
                      </span>
                      <span className="text-[var(--ink-muted)]">/</span>
                      <span className="whitespace-nowrap">
                        能力倍率 +{(panel.abilityAtkScalar * 100).toFixed(1)}%
                      </span>
                    </div>
                  </div>

                  <div className="rounded-md border border-[var(--border)] bg-[var(--surface-subtle)]/45 px-3 py-2 tabular-nums">
                    <div className="flex items-baseline justify-between gap-2">
                      <span className="text-xs font-semibold text-[var(--ink-secondary)]">
                        防御力
                      </span>
                      <span className="font-display-num text-lg font-bold text-[var(--ink)]">
                        {panel.def.toLocaleString()}
                      </span>
                    </div>
                    <div className="mt-1 text-[11px] text-[var(--ink-muted)]">
                      基础 {Math.max(0, panel.def - panel.equipDef)} + 装备{" "}
                      <span className="font-semibold text-[var(--ok)]">
                        +{panel.equipDef}
                      </span>{" "}
                      (防御承伤减免{" "}
                      {(
                        (Math.max(0, panel.def) / (100 + Math.max(0, panel.def))) *
                        100
                      ).toFixed(1)}
                      %)
                    </div>
                  </div>
                </div>

                {/* 2. Four Core Attributes: STR / AGI / WISD / WILL */}
                <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
                  {fourAttrs.map((item) => {
                    const isMain = op.mainAttr === item.key;
                    const isSub = op.subAttr === item.key;
                    const bonus = item.val - item.base;
                    const atkRateBonus = isMain
                      ? item.val * 0.5
                      : isSub
                        ? item.val * 0.2
                        : 0;

                    return (
                      <div
                        key={item.key}
                        className={`rounded-md border px-2.5 py-2 tabular-nums ${
                          isMain
                            ? "border-[var(--accent)] bg-[var(--accent-bg)]/30"
                            : isSub
                              ? "border-[var(--border-strong)] bg-[var(--surface-subtle)]/60"
                              : "border-[var(--border)] bg-[var(--surface-subtle)]/30"
                        }`}
                      >
                        <div className="flex items-center justify-between gap-1">
                          <span className="inline-flex items-center gap-1 text-xs font-bold text-[var(--ink)]">
                            <span>{ATTR_LABELS[item.key]}</span>
                            {isMain ? (
                              <span className="rounded-xs bg-[var(--accent-bright)] px-1 py-0.2 text-[10px] font-bold text-[var(--accent-ink)]">
                                主能力
                              </span>
                            ) : isSub ? (
                              <span className="rounded-xs border border-[var(--border)] bg-[var(--surface)] px-1 py-0.2 text-[10px] font-semibold text-[var(--ink-secondary)]">
                                副能力
                              </span>
                            ) : null}
                          </span>
                          <span className="font-display-num text-base font-bold text-[var(--ink)]">
                            {item.val}
                          </span>
                        </div>
                        <div className="mt-0.5 text-[11px] text-[var(--ink-muted)]">
                          基础 {item.base}
                          {bonus > 0 ? (
                            <span className="font-semibold text-[var(--ok)]">
                              {" "}
                              +{bonus}
                            </span>
                          ) : null}
                        </div>
                        <div className="mt-1 space-y-0.5 border-t border-[var(--border-subtle)] pt-1 text-[10.5px] text-[var(--ink-secondary)]">
                          {atkRateBonus > 0 && (
                            <div className="font-semibold text-[var(--ink)]">
                              攻击倍率 +{atkRateBonus.toFixed(1)}%
                            </div>
                          )}
                          <div>{item.derivedNote}</div>
                        </div>
                      </div>
                    );
                  })}
                </div>

                {/* 3. Full Grouped In-Game Attribute Sheet */}
                <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
                  <div className="space-y-3">
                    <StatTableSection
                      title="进阶战斗与充能属性"
                      rows={advancedRows}
                      onlyBoosted={onlyBoostedAttrs}
                    />
                    <StatTableSection
                      title="防御与抗性属性"
                      rows={defenseRows}
                      onlyBoosted={onlyBoostedAttrs}
                    />
                  </div>
                  <div className="space-y-3">
                    <StatTableSection
                      title="属性与法术伤害加成"
                      rows={elemDamageRows}
                      onlyBoosted={onlyBoostedAttrs}
                    />
                    <StatTableSection
                      title="技能与失衡伤害加成"
                      rows={skillDamageRows}
                      onlyBoosted={onlyBoostedAttrs}
                    />
                  </div>
                </div>
              </>
            ) : (
              <div className="rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] p-6 text-center text-xs text-[var(--ink-muted)]">
                正在同步计算干员完整属性面板…
              </div>
            )
          ) : (
            <>
              {/* TAB 2: Full In-Game Equipment & Weapon Stat Bonuses */}
              {/* 1. Aggregated Equipment Bonus Summary */}
              <div className="rounded-md border border-[var(--border)] bg-[var(--surface)]">
                <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--surface-subtle)]/65 px-3 py-1.5">
                  <span className="text-xs font-bold text-[var(--ink)]">
                    {gearSummaryScope === "all_gear"
                      ? "穿戴装备与武器常驻属性加成总计"
                      : "4件金装与套装常驻属性加成总计"}
                  </span>
                  <span className="text-[11px] text-[var(--ink-muted)]">
                    共 {visibleAggregatedGear.length} 项有效常驻加成（战斗触发特效见下方套装与武器卡）
                  </span>
                </div>

                {visibleAggregatedGear.length > 0 ? (
                  <div className="grid grid-cols-1 divide-y divide-[var(--border-subtle)] sm:grid-cols-2 sm:divide-y-0">
                    {visibleAggregatedGear.map((row, idx) => {
                      const gearSum = row.equipVal + row.suitVal;
                      const total =
                        gearSummaryScope === "equips_only"
                          ? gearSum
                          : gearSum + row.weaponVal;
                      const parts: string[] = [];
                      if (Math.abs(row.equipVal) > 1e-5) {
                        parts.push(`装备 ${formatBonusVal(row.equipVal, row.isPercent)}`);
                      }
                      if (Math.abs(row.suitVal) > 1e-5) {
                        parts.push(`套装 ${formatBonusVal(row.suitVal, row.isPercent)}`);
                      }
                      if (
                        gearSummaryScope === "all_gear" &&
                        Math.abs(row.weaponVal) > 1e-5
                      ) {
                        parts.push(`武器 ${formatBonusVal(row.weaponVal, row.isPercent)}`);
                      }

                      return (
                        <div
                          key={row.key}
                          className={`flex items-center justify-between gap-2 border-[var(--border-subtle)] px-3 py-1.5 text-xs tabular-nums ${
                            idx >= 2 ? "sm:border-t" : ""
                          } ${idx % 2 === 1 ? "sm:border-l" : ""}`}
                        >
                          <span className="font-semibold text-[var(--ink)]">
                            {row.label}
                          </span>
                          <span className="flex items-baseline gap-1.5">
                            {parts.length > 1 && (
                              <span className="text-[10.5px] text-[var(--ink-muted)]">
                                ({parts.join(" / ")})
                              </span>
                            )}
                            <strong className="font-display-num text-xs font-bold text-[var(--ok)]">
                              {formatBonusVal(total, row.isPercent)}
                            </strong>
                          </span>
                        </div>
                      );
                    })}
                  </div>
                ) : (
                  <div className="px-3 py-4 text-center text-xs text-[var(--ink-muted)]">
                    当前未穿戴提供常驻属性加成的装备
                  </div>
                )}
              </div>

              {/* 2. 3-Piece Set Effect Panel */}
              <div
                className={`rounded-md border px-3 py-2.5 ${
                  isPrimarySuitActive
                    ? "border-[var(--accent)] bg-[var(--accent-bg)]/30"
                    : "border-[var(--border)] bg-[var(--surface-subtle)]/40"
                }`}
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-2">
                    {primarySuit ? (
                      <img
                        src={resolveSuitIcon(primarySuit.id)}
                        alt={primarySuit.name}
                        loading="lazy"
                        draggable={false}
                        className="h-7 w-7 shrink-0 rounded border border-[var(--border)] bg-[var(--surface)] object-contain p-0.5"
                      />
                    ) : null}
                    <span className="text-xs font-bold text-[var(--ink)]">
                      {primarySuit ? `${primarySuit.name} 套组效果` : "散搭金装配置"}
                    </span>
                    {primarySuit ? (
                      <span
                        className={`rounded px-1.5 py-0.2 text-[10.5px] font-bold tabular-nums ${
                          isPrimarySuitActive
                            ? "bg-[var(--accent-bright)] text-[var(--accent-ink)]"
                            : "border border-[var(--border)] bg-[var(--surface)] text-[var(--ink-muted)]"
                        }`}
                      >
                        {primarySuitSlots.length} / {primarySuit.equipCount} 件
                        {isPrimarySuitActive ? "已激活" : "未凑齐"}
                      </span>
                    ) : (
                      <span className="rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.2 text-[10.5px] text-[var(--ink-muted)]">
                        无激活套装
                      </span>
                    )}
                  </div>

                  {primarySuitSlots.length > 0 && (
                    <span className="text-[11px] text-[var(--ink-muted)]">
                      套件部位：
                      {primarySuitSlots.map((i) => EQUIP_SLOT_TITLES[i]).join(" / ")}
                    </span>
                  )}
                </div>

                {primarySuit && (
                  <p className="mt-1.5 text-xs leading-relaxed whitespace-pre-line text-[var(--ink-secondary)]">
                    {primarySuit.desc}
                  </p>
                )}
              </div>

              {/* 3. Four Gold Equipment Piece Detail Cards */}
              <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                {EQUIP_SLOT_TITLES.map((slotTitle, idx) => {
                  const eid = effectiveEquipIds[idx] ?? "";
                  const eq = EQUIP_BY_ID.get(eid);
                  const part = EQUIP_SLOT_PARTS[idx] ?? 2;
                  const forge = loadout.equipForge ?? 3;
                  const isLocked = Boolean(loadout.equipLocked[idx]);
                  const eqSuit = eq?.suitId ? COMBAT_CATALOG.suits[eq.suitId] : undefined;
                  const inActiveSuit = Boolean(
                    isPrimarySuitActive && eq?.suitId && eq.suitId === primarySuitId
                  );
                  const modRows = formatEquipModsDetailed(
                    eq,
                    forge,
                    op.mainAttr,
                    op.subAttr
                  );

                  return (
                    <div
                      key={`${slotTitle}-${idx}`}
                      className="flex flex-col rounded-md border border-[var(--border)] bg-[var(--surface)] p-2.5"
                    >
                      <div className="flex items-start justify-between gap-2 border-b border-[var(--border-subtle)] pb-2">
                        <div className="flex min-w-0 items-center gap-2">
                          <EquipThumb
                            equipOrId={eq}
                            part={part}
                            size="lg"
                            inActiveSuit={inActiveSuit}
                          />
                          <div className="min-w-0">
                            <div className="flex flex-wrap items-center gap-1">
                              <span className="text-[10.5px] font-semibold text-[var(--ink-muted)]">
                                {slotTitle}
                              </span>
                              {eqSuit ? (
                                <span
                                  className={`rounded-xs px-1 py-0.2 text-[10px] font-semibold ${
                                    inActiveSuit
                                      ? "bg-[var(--accent-bg)] text-[var(--ink)]"
                                      : "bg-[var(--surface-subtle)] text-[var(--ink-secondary)]"
                                  }`}
                                >
                                  {eqSuit.name}
                                </span>
                              ) : eq ? (
                                <span className="rounded-xs bg-[var(--surface-subtle)] px-1 py-0.2 text-[10px] text-[var(--ink-muted)]">
                                  独立散件
                                </span>
                              ) : null}
                            </div>
                            <div className="mt-0.5 truncate text-xs font-bold text-[var(--ink)]">
                              {eq ? eq.name : "未穿戴装备"}
                            </div>
                            {eq && (
                              <div className="text-[10.5px] tabular-nums text-[var(--ink-muted)]">
                                Lv.{eq.minWearLv ?? 70} 金装 / 精锻 +{forge}
                              </div>
                            )}
                          </div>
                        </div>

                        {isEquipAutoScope && (
                          <span
                            className={`inline-flex shrink-0 items-center gap-0.5 rounded px-1.5 py-0.5 text-[10px] font-semibold ${
                              isLocked
                                ? "border border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
                                : "border border-dashed border-[var(--auto-border)] bg-[var(--auto-bg)] text-[var(--auto)]"
                            }`}
                          >
                            {isLocked ? (
                              <>
                                <Lock className="h-2.5 w-2.5" />
                                <span>已锁定</span>
                              </>
                            ) : (
                              <>
                                <Sparkles className="h-2.5 w-2.5" />
                                <span>自动</span>
                              </>
                            )}
                          </span>
                        )}
                      </div>

                      {eq ? (
                        <dl className="mt-2 space-y-1.5 text-xs tabular-nums">
                          {/* Base Stat: Defense */}
                          <div className="flex items-center justify-between gap-2 rounded bg-[var(--surface-subtle)]/65 px-2 py-1">
                            <dt className="inline-flex items-center gap-1 font-medium text-[var(--ink-secondary)]">
                              <Shield className="h-3 w-3 text-[var(--ink-muted)]" />
                              <span>基础属性：防御力</span>
                            </dt>
                            <dd className="font-display-num font-bold text-[var(--ink)]">
                              +{eq.baseDef ?? 0}
                            </dd>
                          </div>

                          {/* All Sub-Attribute Modifiers */}
                          {modRows.map((mRow) => (
                            <div
                              key={mRow.key}
                              className="flex items-center justify-between gap-2 px-1"
                            >
                              <dt className="min-w-0 font-medium text-[var(--ink)]">
                                <span>{mRow.label}</span>
                                {mRow.rangeNote && (
                                  <span className="ml-1.5 text-[10.5px] font-normal text-[var(--ink-muted)]">
                                    ({mRow.rangeNote})
                                  </span>
                                )}
                              </dt>
                              <dd className="shrink-0 font-display-num font-bold text-[var(--ink)]">
                                {mRow.currentText}
                              </dd>
                            </div>
                          ))}
                        </dl>
                      ) : (
                        <div className="mt-3 text-center text-xs text-[var(--ink-muted)]">
                          该部位未选择装备
                        </div>
                      )}
                    </div>
                  );
                })}
              </div>

              {/* 4. Equipped Weapon Base ATK & 3 Interpolated Weapon Skills */}
              {weapon && (
                <div className="rounded-md border border-[var(--border)] bg-[var(--surface)] p-3">
                  <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2">
                    <div className="flex items-center gap-2.5">
                      {weapon.icon && (
                        <img
                          src={weapon.icon}
                          alt={weapon.name}
                          loading="lazy"
                          draggable={false}
                          className="h-9 w-9 shrink-0 rounded border border-[var(--border)] bg-[var(--surface-subtle)] object-contain p-0.5"
                        />
                      )}
                      <div>
                        <div className="flex flex-wrap items-center gap-1.5">
                          <span className="text-xs font-bold text-[var(--ink)]">
                            {weapon.name}
                          </span>
                          <span
                            className="text-xs font-bold"
                            style={{ color: rarityColorVar(weapon.rarity) }}
                          >
                            {weapon.rarity}★
                          </span>
                          <span className="rounded bg-[var(--surface-subtle)] px-1.5 py-0.2 text-[10.5px] font-semibold tabular-nums text-[var(--ink)]">
                            Lv.{loadout.weaponLevel} /{" "}
                            {formatWeaponPotentialLabel(weaponPotInfo.potential)}
                          </span>
                          <span className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)] px-1.5 py-0.2 text-[10.5px] tabular-nums text-[var(--ink-secondary)]">
                            词条 {loadout.weaponRanks.join(" / ")}
                          </span>
                          {isWeaponAutoScope && (
                            <span
                              className={`inline-flex items-center gap-0.5 rounded px-1.5 py-0.2 text-[10px] font-semibold ${
                                loadout.weaponLocked
                                  ? "border border-[var(--accent)] bg-[var(--accent-bg)] text-[var(--ink)]"
                                  : "border border-dashed border-[var(--auto-border)] bg-[var(--auto-bg)] text-[var(--auto)]"
                              }`}
                            >
                              {loadout.weaponLocked ? "已锁定" : "自动"}
                            </span>
                          )}
                        </div>
                        <div className="mt-0.5 text-[11px] text-[var(--ink-muted)]">
                          {WEAPON_TYPE_LABEL[weapon.weaponType] ?? "武器"} / 基质档位：
                          {weaponPotInfo.essencePreset === "flawless"
                            ? "无瑕毕业基质 (+5/+5/+3)"
                            : weaponPotInfo.essencePreset === "transitional"
                              ? "过渡基质 (+2/+2/+1)"
                              : weaponPotInfo.essencePreset === "none"
                                ? "无基质 (+0/+0/+0)"
                                : "自定义基质等级"}
                        </div>
                      </div>
                    </div>

                    <div className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/75 px-2.5 py-1 text-right tabular-nums">
                      <div className="text-[10px] text-[var(--ink-muted)]">
                        基础攻击力
                      </div>
                      <div className="font-display-num text-sm font-bold text-[var(--ink)]">
                        +
                        {weapon.baseAtk[
                          Math.max(0, Math.min(89, (loadout.weaponLevel || 90) - 1))
                        ] ??
                          weapon.baseAtk[weapon.baseAtk.length - 1] ??
                          0}
                      </div>
                    </div>
                  </div>

                  <div className="mt-2.5 space-y-2">
                    {weapon.skills.map((sk, sIdx) => {
                      const rank = Math.max(
                        1,
                        Math.min(
                          Math.max(1, sk.ranks.length),
                          loadout.weaponRanks[sIdx] ?? 4
                        )
                      );
                      const bb = sk.ranks[rank - 1];
                      const exactDesc = interpolateGameDesc(sk.rawDesc, bb, sk.desc);

                      return (
                        <div
                          key={`${sk.id}-${sIdx}`}
                          className="rounded border border-[var(--border-subtle)] bg-[var(--surface-subtle)]/45 px-2.5 py-1.5 text-xs"
                        >
                          <div className="flex items-center justify-between gap-2">
                            <span className="inline-flex items-center gap-1.5 font-bold text-[var(--ink)]">
                              <span className="rounded-xs border border-[var(--border)] bg-[var(--surface)] px-1 py-0.2 text-[10px] font-medium text-[var(--ink-muted)]">
                                {WEAPON_SKILL_TAGS[sIdx] ?? `词条${sIdx + 1}`}
                              </span>
                              <span>{sk.name}</span>
                            </span>
                            <span className="font-display-num text-xs font-bold tabular-nums text-[var(--ink)]">
                              Lv.{rank}
                            </span>
                          </div>
                          <p className="mt-1 leading-relaxed whitespace-pre-line text-[var(--ink-secondary)]">
                            {exactDesc}
                          </p>
                        </div>
                      );
                    })}
                  </div>
                </div>
              )}
            </>
          )}
        </div>
      </div>
    </div>
  );
}
