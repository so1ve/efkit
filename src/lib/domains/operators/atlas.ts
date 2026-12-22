import {
  getCombatCatalog,
  interpolateGameDesc,
  PROFESSION_LABELS,
  resolveInterpolatedTriggerHint,
  type AttrKey,
  type CombatCatalogOperator,
  type CombatCatalogWeapon,
} from "#lib/domains/combat/catalog";
import { getCombatPresets, type CombatSquadPreset } from "#lib/domains/combat/presets";
import { getShipCatalogOperator, type CatalogOperator } from "#lib/domains/dijiang/catalog";
import { getEssenceCatalog, type EssenceWeapon } from "#lib/domains/essence/catalog";
import {
  getBestSpotForSingleWeapon,
  type EssenceRouteStop,
} from "#lib/domains/essence/route";
import { getPlannerOperator, type PlannerOperatorCatalog } from "#lib/domains/planner/catalog";
import { clampInt } from "#lib/utils/math";
import { ALL_OPERATOR_IDS, OPERATOR_META, type OperatorId } from "./operators.gen";
import { compareOperatorsDefault } from "./sort";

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

export function getAllAtlasOperatorIds(): OperatorId[] {
  return [...ALL_OPERATOR_IDS].sort((a, b) =>
    compareOperatorsDefault(OPERATOR_META[a], OPERATOR_META[b]),
  );
}

export function computeAtlasBaseStats(
  op: CombatCatalogOperator,
  level: number,
  elite: number,
): AtlasBaseStats {
  const idx = clampInt(level, 1, 90, 1) - 1;
  const clampedElite = clampInt(elite, 0, 4, 0);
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
  const combatCatalog = getCombatCatalog();
  const combatOp = combatCatalog.operators[id];
  if (!combatOp) return null;

  const shipOp = getShipCatalogOperator(id);
  const plannerOp = getPlannerOperator(id);
  const essenceCatalog = getEssenceCatalog();
  const professionLabel =
    shipOp?.profession || PROFESSION_LABELS[combatOp.profession] || "";
  const comboTriggerRule = resolveInterpolatedTriggerHint(combatOp);

  const seenWeapons = new Set<string>();
  const orderedWeaponIds: string[] = [];
  for (const wid of combatOp.recommendedWeapons) {
    if (wid && combatCatalog.weapons[wid] && !seenWeapons.has(wid)) {
      seenWeapons.add(wid);
      orderedWeaponIds.push(wid);
    }
  }
  if (
    combatOp.defaultWeaponId &&
    combatCatalog.weapons[combatOp.defaultWeaponId] &&
    !seenWeapons.has(combatOp.defaultWeaponId)
  ) {
    seenWeapons.add(combatOp.defaultWeaponId);
    orderedWeaponIds.push(combatOp.defaultWeaponId);
  }

  const recommendedWeapons: AtlasWeaponEntry[] = orderedWeaponIds.map(
    (wid, index) => {
      const combatWeapon = combatCatalog.weapons[wid]!;
      const essenceWeapon = essenceCatalog.weapons[wid];
      const bestStop = essenceWeapon ? getBestSpotForSingleWeapon(wid) : null;
      const isSignature = Boolean(essenceWeapon?.signatureFor.includes(id));
      const skillDescsAtBase = combatWeapon.skills.map((sk) => {
        const bb = sk.ranks[0];
        const desc = interpolateGameDesc(sk.rawDesc, bb, sk.desc);
        return { name: sk.name, desc };
      });
      return {
        weaponId: wid,
        combatWeapon,
        essenceWeapon,
        bestStop,
        isPrimaryRecommended: index === 0,
        isSignature,
        atkAt90: Math.round(
          combatWeapon.baseAtk[89] ??
            combatWeapon.baseAtk[combatWeapon.baseAtk.length - 1] ??
            0,
        ),
        skillDescsAtBase,
      };
    },
  );

  const matchingPresets = getCombatPresets()
    .filter((p) => p.members.some((m) => m.operatorId === id))
    .sort((a, b) => {
      const aMain = a.pinnedMainControl === id ? 1 : 0;
      const bMain = b.pinnedMainControl === id ? 1 : 0;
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
