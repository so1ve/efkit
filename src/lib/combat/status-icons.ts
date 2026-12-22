import { OPERATOR_ID, type OperatorId } from "../operators.gen";
import { getCombatOperator, type CombatElement } from "./catalog";
import type { StepEnemySnapshot } from "./types";

/**
 * Official Arknights: Endfield status, infliction, physical break, and anomaly
 * icons extracted directly from official gameplay UI sprites (`BuffIcon` & `TermIcon`).
 */
export const OFFICIAL_INFLICTION_ICONS: Record<
  Exclude<CombatElement, "Physical"> | "Break",
  {
    hudIcon: string;
    termIcon: string;
    accent: string;
    plateBg: string;
    label: string;
  }
> = {
  Cryst: {
    hudIcon: "/images/status/icon_energy_fusion_cryst.png",
    termIcon: "/images/status/icon_term_ba_crystinflict.png",
    accent: "#25d0e4",
    plateBg: "rgba(18, 52, 62, 0.92)",
    label: "寒冷附着",
  },
  Fire: {
    hudIcon: "/images/status/icon_energy_fusion_fire.png",
    termIcon: "/images/status/icon_term_ba_fireinflict.png",
    accent: "#ff6438",
    plateBg: "rgba(66, 26, 18, 0.92)",
    label: "灼热附着",
  },
  Pulse: {
    hudIcon: "/images/status/icon_energy_fusion_pulse.png",
    termIcon: "/images/status/icon_term_ba_pulseinflict.png",
    accent: "#facc15",
    plateBg: "rgba(62, 50, 14, 0.92)",
    label: "电磁附着",
  },
  Natural: {
    hudIcon: "/images/status/icon_infliction_nature.png",
    termIcon: "/images/status/icon_term_ba_naturalinflict.png",
    accent: "#a3e635",
    plateBg: "rgba(34, 56, 18, 0.92)",
    label: "自然附着",
  },
  Break: {
    hudIcon: "/images/status/icon_battle_no_guard.png",
    termIcon: "/images/status/icon_term_ba_noguard.png",
    accent: "#e3c19a",
    plateBg: "rgba(56, 44, 30, 0.92)",
    label: "破防",
  },
};

export interface OfficialHudStatusTile {
  id: string;
  icon: string;
  label: string;
  stackText?: string;
  accent?: string;
}

function opSkillIcon(
  opId: OperatorId,
  slot: "attack" | "battle" | "combo" | "ultimate"
): string {
  return (
    getCombatOperator(opId)?.skills[slot].icon ??
    "/images/status/icon_term_ba_vulnerable.png"
  );
}

/**
 * Projects structured `StepEnemySnapshot` directly into official Endfield square
 * dark-translucent debuff/anomaly tiles displayed underneath the Boss Stagger bar.
 */
export function resolveEnemyOfficialStatusTiles(
  enemy: StepEnemySnapshot
): OfficialHudStatusTile[] {
  const tiles: OfficialHudStatusTile[] = [];

  if (enemy.isStaggered) {
    tiles.push({
      id: "stagger-vuln",
      icon: "/images/status/icon_term_ba_weak.png",
      label: "失衡易伤 +30%",
      accent: "#fbbf24",
    });
  }
  if (enemy.isFrozen) {
    tiles.push({
      id: "frozen",
      icon: "/images/status/icon_battle_frozen.png",
      label: "冻结",
      accent: "#38bdf8",
    });
  }
  if (enemy.isBurning) {
    tiles.push({
      id: "burning",
      icon: "/images/status/icon_battle_burning.png",
      label: "燃烧",
      accent: "#ff6438",
    });
  }
  if (enemy.isConduct) {
    tiles.push({
      id: "conduct",
      icon: "/images/status/icon_battle_conduct.png",
      label: enemy.isOmniConduct
        ? `全伤导电 Lv.${enemy.conductLevel}`
        : `导电 Lv.${enemy.conductLevel}`,
      accent: "#facc15",
    });
  }
  if (enemy.isCorrupt) {
    tiles.push({
      id: "corrupt",
      icon: "/images/status/icon_battle_corrupt.png",
      label: `腐蚀 -${enemy.corruptResShred}全抗`,
      accent: "#a3e635",
    });
  }
  if (enemy.fractureBonus > 0) {
    tiles.push({
      id: "fracture",
      icon: "/images/status/icon_guide_battle_fracture.png",
      label: `碎甲 +${(enemy.fractureBonus * 100).toFixed(0)}%物易伤`,
      accent: "#e3c19a",
    });
  }
  if (enemy.hasSiInkPool) {
    tiles.push({
      id: "si-ink",
      icon: opSkillIcon(OPERATOR_ID.si, "battle"),
      label: enemy.siInkPoolText,
      accent: "#86efac",
    });
  }
  if (enemy.hasTangWaterField) {
    tiles.push({
      id: "tang-graphic",
      icon: opSkillIcon(OPERATOR_ID.tangtang, "ultimate"),
      label: "古老图形 (可下落爆浪)",
      accent: "#38bdf8",
    });
  }
  if (enemy.hasJuePrison) {
    tiles.push({
      id: "jue-prison",
      icon: opSkillIcon(OPERATOR_ID.arcane, "combo"),
      label: "囹圄 (可提前引爆)",
      accent: "#a3e635",
    });
  }
  if (enemy.hasEndminCrystal) {
    tiles.push({
      id: "endmin-crystal",
      icon: opSkillIcon(OPERATOR_ID.endministrator, "combo"),
      label: "源石结晶",
      accent: "#cbd5e1",
    });
  }
  if (enemy.hasFluoriteBomb) {
    tiles.push({
      id: "fluorite-bomb",
      icon: opSkillIcon(OPERATOR_ID.fluorite, "battle"),
      label: "自制炸弹黏附",
      accent: "#a3e635",
    });
  }
  if (enemy.hasMiminoUnit) {
    tiles.push({
      id: "mimino-unit",
      icon: opSkillIcon(OPERATOR_ID.mimino, "battle"),
      label: "守备单元黏附",
      accent: "#cbd5e1",
    });
  }
  if (enemy.argentFlowYinleiStacks > 0) {
    tiles.push({
      id: "argent-flow-yinlei",
      icon: opSkillIcon(OPERATOR_ID.argent_flow, "ultimate"),
      label: `殷雷 ${enemy.argentFlowYinleiStacks}/12层`,
      stackText: String(enemy.argentFlowYinleiStacks),
      accent: "#facc15",
    });
  }
  if (enemy.hasRossiClaw) {
    tiles.push({
      id: "rossi-claw",
      icon: opSkillIcon(OPERATOR_ID.rossi, "battle"),
      label: "爪印斫痕 (流血+物/火易伤)",
      accent: "#ff6438",
    });
  }
  if (enemy.vulnLabels.length > 0) {
    tiles.push({
      id: "vuln-stack",
      icon: "/images/status/icon_term_ba_vulnerable.png",
      label: enemy.vulnLabels.join(" / "),
      stackText:
        enemy.vulnLabels.length > 1 ? String(enemy.vulnLabels.length) : undefined,
      accent: "#e2e8f0",
    });
  }

  return tiles;
}

/**
 * Resolves an inline 12x12 official Endfield status icon for rotation track
 * orb sub-notes (e.g. `1层冰`, `2层自然`, `冻结`, `1级导电`, `腐蚀`, `2层破防`, `碎甲`, `猛击`).
 */
export function resolveOfficialSubNoteIcon(subNote: string): string | null {
  if (!subNote) return null;
  if (subNote.includes("碎冰")) return "/images/status/icon_term_ba_crystbreak.png";
  if (subNote.includes("冻结")) return "/images/status/icon_term_ba_frozen.png";
  if (subNote.includes("燃烧")) return "/images/status/icon_term_ba_burning.png";
  if (subNote.includes("导电")) return "/images/status/icon_term_ba_conduct.png";
  if (subNote.includes("腐蚀")) return "/images/status/icon_term_ba_corrupt.png";
  if (subNote.includes("猛击")) return "/images/status/icon_term_ba_crush.png";
  if (subNote.includes("碎甲")) return "/images/status/icon_term_ba_fracture.png";
  if (subNote.includes("击飞")) return "/images/status/icon_term_ba_airborne.png";
  if (subNote.includes("倒地")) return "/images/status/icon_term_ba_knockdown.png";
  if (subNote.includes("破防")) return "/images/status/icon_term_ba_noguard.png";
  if (
    subNote.includes("层冰") ||
    subNote.includes("层寒") ||
    subNote.includes("挂冰") ||
    subNote.includes("挂寒冷")
  ) {
    return "/images/status/icon_term_ba_crystinflict.png";
  }
  if (
    subNote.includes("层火") ||
    subNote.includes("层灼") ||
    subNote.includes("挂火") ||
    subNote.includes("挂灼热")
  ) {
    return "/images/status/icon_term_ba_fireinflict.png";
  }
  if (
    subNote.includes("层电") ||
    subNote.includes("层磁") ||
    subNote.includes("挂电") ||
    subNote.includes("挂电磁")
  ) {
    return "/images/status/icon_term_ba_pulseinflict.png";
  }
  if (subNote.includes("层自然") || subNote.includes("挂自然")) {
    return "/images/status/icon_term_ba_naturalinflict.png";
  }
  if (subNote.includes("脆弱") || subNote.includes("易伤")) {
    return "/images/status/icon_term_ba_vulnerable.png";
  }
  return null;
}
