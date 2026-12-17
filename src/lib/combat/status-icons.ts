import { COMBAT_CATALOG, type CombatElement } from "./catalog";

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
  opName: string,
  slot: "attack" | "battle" | "combo" | "ultimate"
): string {
  return (
    COMBAT_CATALOG.operators[opName]?.skills[slot].icon ??
    "/images/status/icon_term_ba_vulnerable.png"
  );
}

/**
 * Maps runtime enemy status badges into official Endfield square dark-translucent
 * debuff/anomaly tiles displayed directly underneath the Boss Stagger bar.
 */
export function resolveEnemyOfficialStatusTiles(
  badges: readonly string[]
): OfficialHudStatusTile[] {
  const byId = new Map<string, OfficialHudStatusTile>();
  let vulnCount = 0;
  const vulnLabels: string[] = [];

  for (const raw of badges) {
    // Infliction & Break stacks are displayed in the 4-arc ring to the right of Boss HP
    if (/^(寒冷|灼热|电磁|自然)附着\s*\d+层/.test(raw)) continue;
    if (/^破防\s*\d+层/.test(raw)) continue;
    // Self/squad mechanism counters belong on the bottom SP/HP mechanism medallions
    if (
      raw.startsWith("青霆剑") ||
      raw.startsWith("熔火") ||
      raw.startsWith("涡流")
    ) {
      continue;
    }

    if (raw.startsWith("失衡易伤")) {
      byId.set("stagger-vuln", {
        id: "stagger-vuln",
        icon: "/images/status/icon_term_ba_weak.png",
        label: raw,
        accent: "#fbbf24",
      });
      continue;
    }
    if (raw === "冻结") {
      byId.set("frozen", {
        id: "frozen",
        icon: "/images/status/icon_battle_frozen.png",
        label: raw,
        accent: "#38bdf8",
      });
      continue;
    }
    if (raw === "燃烧") {
      byId.set("burning", {
        id: "burning",
        icon: "/images/status/icon_battle_burning.png",
        label: raw,
        accent: "#ff6438",
      });
      continue;
    }
    if (raw.startsWith("导电") || raw.startsWith("全伤导电")) {
      byId.set("conduct", {
        id: "conduct",
        icon: "/images/status/icon_battle_conduct.png",
        label: raw,
        accent: "#facc15",
      });
      continue;
    }
    if (raw.startsWith("腐蚀")) {
      byId.set("corrupt", {
        id: "corrupt",
        icon: "/images/status/icon_battle_corrupt.png",
        label: raw,
        accent: "#a3e635",
      });
      continue;
    }
    if (raw.startsWith("碎甲")) {
      byId.set("fracture", {
        id: "fracture",
        icon: "/images/status/icon_guide_battle_fracture.png",
        label: raw,
        accent: "#e3c19a",
      });
      continue;
    }
    // Check vulnerability / damage-taken / res-shred BEFORE operator name prefixes (e.g. "破晦阵寒冷脆弱 +13%")
    if (raw.includes("脆弱") || raw.includes("易伤") || raw.includes("减抗")) {
      vulnCount += 1;
      vulnLabels.push(raw);
      continue;
    }
    if (raw.startsWith("笔意真伤池")) {
      byId.set("jsspsi-ink", {
        id: "jsspsi-ink",
        icon: opSkillIcon("祀", "battle"),
        label: raw,
        accent: "#86efac",
      });
      continue;
    }
    if (raw.startsWith("古老图形")) {
      byId.set("tang-graphic", {
        id: "tang-graphic",
        icon: opSkillIcon("汤汤", "ultimate"),
        label: raw,
        accent: "#38bdf8",
      });
      continue;
    }
    if (raw.startsWith("囹圄")) {
      byId.set("jue-prison", {
        id: "jue-prison",
        icon: opSkillIcon("诀", "combo"),
        label: raw,
        accent: "#a3e635",
      });
      continue;
    }
    if (raw.startsWith("源石结晶")) {
      byId.set("endmin-crystal", {
        id: "endmin-crystal",
        icon: opSkillIcon("管理员", "combo"),
        label: raw,
        accent: "#cbd5e1",
      });
      continue;
    }
    if (raw.startsWith("自制炸弹")) {
      byId.set("bounda-bomb", {
        id: "bounda-bomb",
        icon: opSkillIcon("萤石", "battle"),
        label: raw,
        accent: "#a3e635",
      });
      continue;
    }
    if (raw.startsWith("守备单元")) {
      byId.set("mimino-unit", {
        id: "mimino-unit",
        icon: opSkillIcon("米米诺", "battle"),
        label: raw,
        accent: "#cbd5e1",
      });
      continue;
    }
    if (raw.startsWith("殷雷")) {
      const stMatch = /^殷雷\s*(\d+)层/.exec(raw);
      byId.set("minghe-yinlei", {
        id: "minghe-yinlei",
        icon: opSkillIcon("明河", "ultimate"),
        label: raw,
        stackText: stMatch ? stMatch[1] : undefined,
        accent: "#facc15",
      });
      continue;
    }
    if (raw.startsWith("爪印斫痕")) {
      byId.set("rossi-claw", {
        id: "rossi-claw",
        icon: opSkillIcon("洛茜", "battle"),
        label: raw,
        accent: "#ff6438",
      });
      continue;
    }
  }

  if (vulnCount > 0) {
    byId.set("vuln-stack", {
      id: "vuln-stack",
      icon: "/images/status/icon_term_ba_vulnerable.png",
      label: vulnLabels.join(" / "),
      stackText: vulnCount > 1 ? String(vulnCount) : undefined,
      accent: "#e2e8f0",
    });
  }

  return Array.from(byId.values());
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
    subNote.includes("挂冰")
  ) {
    return "/images/status/icon_term_ba_crystinflict.png";
  }
  if (
    subNote.includes("层火") ||
    subNote.includes("层灼") ||
    subNote.includes("挂火")
  ) {
    return "/images/status/icon_term_ba_fireinflict.png";
  }
  if (
    subNote.includes("层电") ||
    subNote.includes("层磁") ||
    subNote.includes("挂电")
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
