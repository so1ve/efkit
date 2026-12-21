import {
  ALL_OPERATOR_IDS,
  type OperatorId,
} from "./operators.gen";
import {
  COMBAT_CATALOG,
  COMBAT_SQUAD_PRESETS,
  interpolateGameDesc,
  PROFESSION_LABELS,
  resolveInterpolatedTriggerHint,
  type AttrKey,
  type CombatCatalogOperator,
  type CombatCatalogWeapon,
  type CombatSquadPreset,
} from "./combat";
import {
  ESSENCE_CATALOG,
  getBestSpotForSingleWeapon,
  type EssenceRouteStop,
  type EssenceWeapon,
} from "./essence-data";
import { getShipCatalogOperator, type CatalogOperator } from "./game-data";
import { getPlannerOperator, type PlannerOperatorCatalog } from "./planner-data";

export interface AtlasWeaponEntry {
  weaponId: string;
  combatWeapon: CombatCatalogWeapon;
  essenceWeapon?: EssenceWeapon;
  bestStop: EssenceRouteStop | null;
  isPrimaryRecommended: boolean;
  isSignature: boolean;
  atkAt90: number;
  skillDescsAtBase: Array<{ name: string; desc: string }>;
}

export interface OperatorAtlasEntry {
  id: OperatorId;
  combatOp: CombatCatalogOperator;
  shipOp?: CatalogOperator;
  plannerOp?: PlannerOperatorCatalog;
  professionLabel: string;
  comboTriggerRule: string;
  recommendedWeapons: AtlasWeaponEntry[];
  matchingPresets: CombatSquadPreset[];
}

export interface AtlasBaseStats {
  hp: number;
  atk: number;
  str: number;
  agi: number;
  wisd: number;
  will: number;
  mainBonus: number;
}

export const ALL_ATLAS_OPERATOR_IDS: readonly OperatorId[] = [...ALL_OPERATOR_IDS].sort(
  (a, b) => {
    const oa = COMBAT_CATALOG.operators[a];
    const ob = COMBAT_CATALOG.operators[b];
    if (!oa || !ob) return 0;
    return ob.rarity - oa.rarity || oa.name.localeCompare(ob.name, "zh-CN");
  }
);

export function computeAtlasBaseStats(
  op: CombatCatalogOperator,
  level: number,
  elite: number
): AtlasBaseStats {
  const idx = Math.max(0, Math.min(89, Math.round(level) - 1));
  const clampedElite = Math.max(0, Math.min(4, Math.round(elite)));
  let mainBonus = 0;
  for (let i = 0; i < clampedElite; i += 1) {
    mainBonus += op.attrNodeBonuses[i] ?? 0;
  }

  const baseAttr: Record<AttrKey, number> = {
    str: Math.round(op.baseCurves.str[idx] ?? 0),
    agi: Math.round(op.baseCurves.agi[idx] ?? 0),
    wisd: Math.round(op.baseCurves.wisd[idx] ?? 0),
    will: Math.round(op.baseCurves.will[idx] ?? 0),
  };
  baseAttr[op.mainAttr] += mainBonus;

  return {
    hp: Math.round(op.baseCurves.hp[idx] ?? 0),
    atk: Math.round(op.baseCurves.atk[idx] ?? 0),
    str: baseAttr.str,
    agi: baseAttr.agi,
    wisd: baseAttr.wisd,
    will: baseAttr.will,
    mainBonus,
  };
}

export function getOperatorAtlasEntry(id: OperatorId): OperatorAtlasEntry | null {
  const combatOp = COMBAT_CATALOG.operators[id];
  if (!combatOp) return null;

  const shipOp = getShipCatalogOperator(id);
  const plannerOp = getPlannerOperator(combatOp.name);
  const professionLabel =
    shipOp?.profession || PROFESSION_LABELS[combatOp.profession] || "";
  const comboTriggerRule = resolveInterpolatedTriggerHint(combatOp);

  const seenWeapons = new Set<string>();
  const orderedWeaponIds: string[] = [];
  for (const wid of combatOp.recommendedWeapons) {
    if (wid && COMBAT_CATALOG.weapons[wid] && !seenWeapons.has(wid)) {
      seenWeapons.add(wid);
      orderedWeaponIds.push(wid);
    }
  }
  if (
    combatOp.defaultWeaponId &&
    COMBAT_CATALOG.weapons[combatOp.defaultWeaponId] &&
    !seenWeapons.has(combatOp.defaultWeaponId)
  ) {
    seenWeapons.add(combatOp.defaultWeaponId);
    orderedWeaponIds.push(combatOp.defaultWeaponId);
  }

  const recommendedWeapons: AtlasWeaponEntry[] = orderedWeaponIds.map(
    (wid, index) => {
      const combatWeapon = COMBAT_CATALOG.weapons[wid]!;
      const essenceWeapon = ESSENCE_CATALOG.weapons[wid];
      const bestStop = essenceWeapon ? getBestSpotForSingleWeapon(wid) : null;
      const isSignature = Boolean(essenceWeapon?.signatureFor.includes(id));
      const skillDescsAtBase = combatWeapon.skills.map((sk) => {
        const bb = sk.ranks[0];
        const desc = interpolateGameDesc(sk.rawDesc, bb, sk.desc).replace(
          /\u00b7/g,
          " "
        );
        return {
          name: sk.name.replace(/\u00b7/g, " "),
          desc,
        };
      });
      return {
        weaponId: wid,
        combatWeapon,
        essenceWeapon,
        bestStop,
        isPrimaryRecommended: index === 0,
        isSignature,
        atkAt90: Math.round(combatWeapon.baseAtk[89] ?? combatWeapon.baseAtk[combatWeapon.baseAtk.length - 1] ?? 0),
        skillDescsAtBase,
      };
    }
  );

  const matchingPresets = COMBAT_SQUAD_PRESETS.filter((p) =>
    p.members.some((m) => m.operatorId === id)
  ).sort((a, b) => {
    const aMain = a.pinnedMainControl === combatOp.name ? 1 : 0;
    const bMain = b.pinnedMainControl === combatOp.name ? 1 : 0;
    if (aMain !== bMain) return bMain - aMain;
    if (a.featured !== b.featured) return a.featured ? -1 : 1;
    return 0;
  });

  return {
    id,
    combatOp,
    shipOp,
    plannerOp,
    professionLabel,
    comboTriggerRule,
    recommendedWeapons,
    matchingPresets,
  };
}
