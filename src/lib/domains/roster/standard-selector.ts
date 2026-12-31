import type { CombatSquadPreset } from "#lib/domains/combat/presets";
import { getBestSpotForSingleWeapon, type EssenceRouteStop } from "#lib/domains/essence/route";
import {
  ALL_OPERATOR_IDS,
  OPERATOR_META,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import type { ProfileRosterMap } from "#lib/domains/roster/profile";
import type { WeaponProgressMap } from "#lib/domains/roster/weapons";
import type { WeaponMeta } from "#lib/domains/weapons/catalog";

export interface StandardOperatorRecommendation {
  readonly operatorId: OperatorId;
  readonly owned: boolean;
  readonly potential: number;
  readonly unlockablePresets: readonly CombatSquadPreset[];
  readonly totalPresetCount: number;
  readonly featuredPresetCount: number;
  readonly score: number;
}

export interface StandardWeaponRecommendation {
  readonly weapon: WeaponMeta;
  readonly owned: boolean;
  readonly ownedCount: number;
  readonly matchedOwnedOperators: readonly OperatorId[];
  readonly matchedPresetCount: number;
  readonly bestEssenceStop: EssenceRouteStop | null;
  readonly score: number;
}

/**
 * Ranks permanent 6★ standard-pool operators by concrete roster gap value:
 * unowned operators first, prioritizing those that complete 3/4 meta squads.
 */
export function rankStandard6StarOperators(
  roster: Partial<ProfileRosterMap>,
  presets: readonly CombatSquadPreset[],
): StandardOperatorRecommendation[] {
  const candidates = ALL_OPERATOR_IDS.filter(
    (id) => OPERATOR_META[id].rarity === 6 && OPERATOR_META[id].obtainSource === "standard",
  );

  return candidates
    .map((operatorId) => {
      const entry = roster[operatorId];
      const owned = Boolean(entry?.owned);
      const potential = owned ? (entry?.potential ?? 0) : 0;

      const matching = presets.filter((p) =>
        p.members.some((m) => m.operatorId === operatorId),
      );
      const unlockablePresets = owned
        ? []
        : matching.filter((p) => {
            const ownedOthers = p.members.filter(
              (m) => m.operatorId !== operatorId && roster[m.operatorId]?.owned,
            ).length;
            return ownedOthers === 3;
          });
      const featuredPresetCount = matching.filter((p) => p.featured).length;

      const score =
        (owned ? 0 : 1000) +
        unlockablePresets.length * 120 +
        featuredPresetCount * 15 +
        matching.length * 5 -
        potential * 2;

      return {
        operatorId,
        owned,
        potential,
        unlockablePresets,
        totalPresetCount: matching.length,
        featuredPresetCount,
        score,
      };
    })
    .sort((a, b) => b.score - a.score || a.operatorId.localeCompare(b.operatorId));
}

/**
 * Ranks permanent 6★ standard / standard-signature weapons by how many owned
 * operators lack them and how strongly they cover active squad presets.
 */
export function rankStandard6StarWeapons(opts: {
  readonly roster: Partial<ProfileRosterMap>;
  readonly weapons: Readonly<WeaponProgressMap>;
  readonly allWeapons: readonly WeaponMeta[];
  readonly presets: readonly CombatSquadPreset[];
  readonly recommendedByOp: ReadonlyMap<OperatorId, readonly string[]>;
  readonly includeEssenceSpot?: boolean;
}): StandardWeaponRecommendation[] {
  const { roster, weapons, allWeapons, presets, recommendedByOp, includeEssenceSpot = true } =
    opts;

  const ownedOps = ALL_OPERATOR_IDS.filter((id) => Boolean(roster[id]?.owned));
  const standardWeapons = allWeapons.filter(
    (w) =>
      w.rarity === 6 &&
      (w.obtainSource === "standard" || w.obtainSource === "standard_signature"),
  );

  return standardWeapons
    .map((weapon) => {
      const wEntry = weapons[weapon.id];
      const owned = Boolean(wEntry?.owned);
      const ownedCount = owned ? Math.max(1, wEntry?.count ?? 1) : 0;

      const matchedOwnedOperators = ownedOps.filter((opId) => {
        if (weapon.signatureFor.includes(opId)) return true;
        const recs = recommendedByOp.get(opId);
        return Boolean(recs?.includes(weapon.id));
      });

      const matchedPresetCount = presets.filter((p) =>
        p.members.some(
          (m) =>
            matchedOwnedOperators.includes(m.operatorId) &&
            (weapon.signatureFor.includes(m.operatorId) ||
              recommendedByOp.get(m.operatorId)?.[0] === weapon.id),
        ),
      ).length;

      const signatureOwnedCount = matchedOwnedOperators.filter((opId) =>
        weapon.signatureFor.includes(opId),
      ).length;

      const bestEssenceStop = includeEssenceSpot
        ? getBestSpotForSingleWeapon(weapon.id)
        : null;

      const score =
        (owned ? 0 : 1000) +
        signatureOwnedCount * 140 +
        matchedOwnedOperators.length * 40 +
        matchedPresetCount * 15 -
        ownedCount * 20;

      return {
        weapon,
        owned,
        ownedCount,
        matchedOwnedOperators,
        matchedPresetCount,
        bestEssenceStop,
        score,
      };
    })
    .sort((a, b) => b.score - a.score || a.weapon.id.localeCompare(b.weapon.id));
}
