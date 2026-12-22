import { formatAttachmentKey, formatFieldKey } from "#lib/i18n/combat-keys";
import { getSkillImageUrl, getStatusImageUrl } from "#lib/utils/assets/urls";
import type { Elem } from "./api.gen";
import { getCombatOperator } from "./catalog";
import type {
  CombatElement,
  OperatorCombatLoadout,
  StepEnemySnapshot,
} from "./types";

function statusIconUrl(logicalPath: string): string {
  return getStatusImageUrl(logicalPath) || logicalPath;
}

function skillIconUrl(logicalPath: string | null | undefined): string {
  if (!logicalPath) return "";
  return getSkillImageUrl(logicalPath) || logicalPath;
}

export interface OfficialInflictionIconMeta {
  hudIcon: string;
  termIcon: string;
  accent: string;
  plateBg: string;
  label: string;
}

/**
 * Official Arknights: Endfield status, infliction, physical break, and anomaly
 * icons resolved through Vite bundled assets.
 */
export const OFFICIAL_INFLICTION_ICONS: Record<
  Exclude<CombatElement, "Physical"> | "Break",
  OfficialInflictionIconMeta
> = {
  Cryst: {
    hudIcon: statusIconUrl("/images/status/icon_energy_fusion_cryst.png"),
    termIcon: statusIconUrl("/images/status/icon_term_ba_crystinflict.png"),
    accent: "#25d0e4",
    plateBg: "rgba(18, 52, 62, 0.92)",
    label: "寒冷附着",
  },
  Fire: {
    hudIcon: statusIconUrl("/images/status/icon_energy_fusion_fire.png"),
    termIcon: statusIconUrl("/images/status/icon_term_ba_fireinflict.png"),
    accent: "#ff6438",
    plateBg: "rgba(66, 26, 18, 0.92)",
    label: "灼热附着",
  },
  Pulse: {
    hudIcon: statusIconUrl("/images/status/icon_energy_fusion_pulse.png"),
    termIcon: statusIconUrl("/images/status/icon_term_ba_pulseinflict.png"),
    accent: "#facc15",
    plateBg: "rgba(62, 50, 14, 0.92)",
    label: "电磁附着",
  },
  Natural: {
    hudIcon: statusIconUrl("/images/status/icon_infliction_nature.png"),
    termIcon: statusIconUrl("/images/status/icon_term_ba_naturalinflict.png"),
    accent: "#a3e635",
    plateBg: "rgba(34, 56, 18, 0.92)",
    label: "自然附着",
  },
  Break: {
    hudIcon: statusIconUrl("/images/status/icon_battle_no_guard.png"),
    termIcon: statusIconUrl("/images/status/icon_term_ba_noguard.png"),
    accent: "#e3c19a",
    plateBg: "rgba(56, 44, 30, 0.92)",
    label: "破防",
  },
};

export interface OfficialHudStatusTile {
  icon: string;
  label: string;
  stackText?: string;
  accent?: string;
}

const ELEMENT_TILE_ACCENTS: Record<CombatElement, string> = {
  Physical: "#cbd5e1",
  Fire: "#ff6438",
  Pulse: "#facc15",
  Cryst: "#38bdf8",
  Natural: "#a3e635",
};

const VISUAL_TAG_ACCENTS: Record<string, string> = {
  water_field: "#38bdf8",
  arcane_matrix: "#a3e635",
  originium_crystal: "#cbd5e1",
  frozen: "#38bdf8",
  freeze: "#38bdf8",
  burning: "#ff6438",
  burn: "#ff6438",
  conduct: "#facc15",
  corrupt: "#a3e635",
  fracture: "#e3c19a",
  crush: "#e3c19a",
  break: "#e3c19a",
  armor_break: "#e3c19a",
  vuln: "#e2e8f0",
  shred: "#e2e8f0",
  amp: "#fbbf24",
};

const FALLBACK_STATUS_ICON = statusIconUrl(
  "/images/status/icon_term_ba_vulnerable.png",
);

function resolveOwnerSkillIcon(
  ownerSlot: number,
  preferredSlot: "battle" | "combo" | "ultimate",
  squad?: readonly OperatorCombatLoadout[],
): string {
  const member = squad?.[ownerSlot];
  if (!member) return FALLBACK_STATUS_ICON;
  const op = getCombatOperator(member.operatorId);
  if (!op) return FALLBACK_STATUS_ICON;
  return skillIconUrl(op.skills[preferredSlot].icon) || FALLBACK_STATUS_ICON;
}

function resolveMarkerAccent(
  ownerSlot: number,
  visualTag: string,
  squad?: readonly OperatorCombatLoadout[],
): string {
  if (visualTag && VISUAL_TAG_ACCENTS[visualTag]) {
    return VISUAL_TAG_ACCENTS[visualTag];
  }
  const member = squad?.[ownerSlot];
  if (member) {
    const op = getCombatOperator(member.operatorId);
    if (op) return ELEMENT_TILE_ACCENTS[op.element];
  }
  return "#e2e8f0";
}

/**
 * Projects structured `StepEnemySnapshot` into official square debuff/anomaly tiles
 * displayed underneath the Boss Stagger bar, iterating attachments and fields generically.
 */
export function resolveEnemyOfficialStatusTiles(
  enemy: StepEnemySnapshot,
  squad?: readonly OperatorCombatLoadout[],
): OfficialHudStatusTile[] {
  const tiles: OfficialHudStatusTile[] = [];

  if (enemy.isStaggered) {
    tiles.push({
      icon: statusIconUrl("/images/status/icon_term_ba_weak.png"),
      label: "失衡易伤 +30%",
      accent: "#fbbf24",
    });
  }
  if (enemy.isFrozen) {
    tiles.push({
      icon: statusIconUrl("/images/status/icon_battle_frozen.png"),
      label: "冻结",
      accent: "#38bdf8",
    });
  }
  if (enemy.isBurning) {
    tiles.push({
      icon: statusIconUrl("/images/status/icon_battle_burning.png"),
      label: "燃烧",
      accent: "#ff6438",
    });
  }
  if (enemy.isConduct) {
    tiles.push({
      icon: statusIconUrl("/images/status/icon_battle_conduct.png"),
      label: enemy.isOmniConduct
        ? `全伤导电 Lv.${enemy.conductLevel}`
        : `导电 Lv.${enemy.conductLevel}`,
      accent: "#facc15",
    });
  }
  if (enemy.isCorrupt) {
    tiles.push({
      icon: statusIconUrl("/images/status/icon_battle_corrupt.png"),
      label: `腐蚀 -${enemy.corruptResShred}全抗`,
      accent: "#a3e635",
    });
  }
  if (enemy.fractureBonus > 0) {
    tiles.push({
      icon: statusIconUrl("/images/status/icon_guide_battle_fracture.png"),
      label: `碎甲 +${(enemy.fractureBonus * 100).toFixed(0)}%物易伤`,
      accent: "#e3c19a",
    });
  }
  if (enemy.damagePoolAmount > 0 || enemy.damagePoolRemainSec > 0.01) {
    const rem =
      enemy.damagePoolRemainSec > 0.01
        ? ` (${enemy.damagePoolRemainSec.toFixed(1)}s)`
        : "";
    tiles.push({
      icon: statusIconUrl("/images/status/icon_term_ba_combo.png"),
      label: `伤害池 ${Math.round(enemy.damagePoolAmount)}${rem}`,
      accent: "#86efac",
    });
  }

  for (const att of enemy.attachments) {
    tiles.push({
      icon: resolveOwnerSkillIcon(att.ownerSlot, "combo", squad),
      label: formatAttachmentKey(att.key),
      accent: resolveMarkerAccent(att.ownerSlot, att.visualTag, squad),
    });
  }

  for (const field of enemy.fields) {
    const rem =
      field.remainSec > 0.01 ? ` (${field.remainSec.toFixed(1)}s)` : "";
    tiles.push({
      icon: resolveOwnerSkillIcon(field.ownerSlot, "ultimate", squad),
      label: `${formatFieldKey(field.key)}${rem}`,
      accent: resolveMarkerAccent(field.ownerSlot, field.visualTag, squad),
    });
  }

  if (enemy.vulnLabels.length > 0) {
    tiles.push({
      icon: FALLBACK_STATUS_ICON,
      label: enemy.vulnLabels.join(" / "),
      stackText:
        enemy.vulnLabels.length > 1 ? String(enemy.vulnLabels.length) : undefined,
      accent: "#e2e8f0",
    });
  }

  return tiles;
}

const VISUAL_TAG_ICONS: Record<string, string> = {
  shatter: statusIconUrl("/images/status/icon_term_ba_crystbreak.png"),
  crystbreak: statusIconUrl("/images/status/icon_term_ba_crystbreak.png"),
  frozen: statusIconUrl("/images/status/icon_term_ba_frozen.png"),
  freeze: statusIconUrl("/images/status/icon_term_ba_frozen.png"),
  burning: statusIconUrl("/images/status/icon_term_ba_burning.png"),
  burn: statusIconUrl("/images/status/icon_term_ba_burning.png"),
  conduct: statusIconUrl("/images/status/icon_term_ba_conduct.png"),
  corrupt: statusIconUrl("/images/status/icon_term_ba_corrupt.png"),
  crush: statusIconUrl("/images/status/icon_term_ba_crush.png"),
  fracture: statusIconUrl("/images/status/icon_term_ba_fracture.png"),
  airborne: statusIconUrl("/images/status/icon_term_ba_airborne.png"),
  knockdown: statusIconUrl("/images/status/icon_term_ba_knockdown.png"),
  break: statusIconUrl("/images/status/icon_term_ba_noguard.png"),
  armor_break: statusIconUrl("/images/status/icon_term_ba_noguard.png"),
  vuln: statusIconUrl("/images/status/icon_term_ba_vulnerable.png"),
  shred: statusIconUrl("/images/status/icon_term_ba_vulnerable.png"),
  fragile: statusIconUrl("/images/status/icon_term_ba_vulnerable.png"),
  amp: statusIconUrl("/images/status/icon_term_ba_combo.png"),
};

const ELEM_HINT_ICONS: Record<Elem, string> = {
  Cryst: statusIconUrl("/images/status/icon_term_ba_crystinflict.png"),
  Fire: statusIconUrl("/images/status/icon_term_ba_fireinflict.png"),
  Pulse: statusIconUrl("/images/status/icon_term_ba_pulseinflict.png"),
  Natural: statusIconUrl("/images/status/icon_term_ba_naturalinflict.png"),
  Physical: statusIconUrl("/images/status/icon_term_ba_noguard.png"),
};

/**
 * Resolves an inline official status icon driven by structured `visualTag`
 * and `elemHint` emitted by the Rust combat solver.
 */
export function resolveCueStatusIcon(
  elemHint?: Elem,
  visualTag?: string,
  _cueHintKey?: string,
): string | null {
  const tag = visualTag?.trim().toLowerCase() ?? "";
  if (tag && tag !== "inflict" && VISUAL_TAG_ICONS[tag]) {
    return VISUAL_TAG_ICONS[tag];
  }
  if (elemHint && ELEM_HINT_ICONS[elemHint]) {
    return ELEM_HINT_ICONS[elemHint];
  }
  return null;
}
