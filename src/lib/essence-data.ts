import rawEssence from "../data/essence-catalog.json";

export interface EssenceTerm {
  id: string;
  tagId: string;
  name: string;
  /** 0 = 基础属性 (5种), 1 = 附加属性 (12种), 2 = 技能属性 (14种) */
  termType: 0 | 1 | 2;
  sortOrder: number;
}

export interface EssenceWeapon {
  id: string;
  name: string;
  rarity: number;
  weaponType: number;
  icon: string;
  /** [primTermId, secTermId, skillTermId] */
  terms: [string, string, string];
  specialtySkill: string;
  signatureFor: string[];
  recommendedFor: string[];
}

export interface EnergySpot {
  id: string;
  shortName: string;
  fullName: string;
  region: "四号谷地" | "武陵";
  stamina: number;
  ticketName: string;
  ticketIcon: string;
  primTerms: string[];
  secTerms: string[];
  skillTerms: string[];
}

interface RawEssenceCatalog {
  version: string;
  essenceIcon: string;
  terms: Record<string, EssenceTerm>;
  weapons: Record<string, EssenceWeapon>;
  spots: EnergySpot[];
}

export const ESSENCE_CATALOG = rawEssence as unknown as RawEssenceCatalog;

export const ESSENCE_TERMS_BY_TYPE = {
  prim: Object.values(ESSENCE_CATALOG.terms)
    .filter((t) => t.termType === 0)
    .sort((a, b) => a.sortOrder - b.sortOrder),
  sec: Object.values(ESSENCE_CATALOG.terms)
    .filter((t) => t.termType === 1)
    .sort((a, b) => a.sortOrder - b.sortOrder),
  skill: Object.values(ESSENCE_CATALOG.terms)
    .filter((t) => t.termType === 2)
    .sort((a, b) => a.sortOrder - b.sortOrder),
};

export const ALL_ESSENCE_WEAPONS: EssenceWeapon[] = Object.values(
  ESSENCE_CATALOG.weapons
).sort(
  (a, b) =>
    b.rarity - a.rarity ||
    b.signatureFor.length - a.signatureFor.length ||
    a.weaponType - b.weaponType ||
    a.name.localeCompare(b.name, "zh-CN")
);

export function termName(termId: string): string {
  return ESSENCE_CATALOG.terms[termId]?.name ?? termId;
}

export function shortPrimName(termId: string): string {
  return termName(termId).replace(/提升$/, "");
}

export interface PreEngravePlan {
  /** Exact 3 basic attribute termIds to select in game */
  primThree: [string, string, string];
  /** Whether to lock an additional stat ("sec") or skill stat ("skill") */
  lockKind: "sec" | "skill";
  /** The locked additional or skill termId */
  lockTermId: string;
  /** Target weapons that can roll 3/3 graduate Essence under this pre-engrave plan */
  matchedTargets: EssenceWeapon[];
  /** Probability (out of 24 uniform outcomes per gold drop) of hitting >=1 target weapon 3/3 */
  hitProbPerDrop: number;
  /** Distinct target 3-term combinations out of 24 */
  hitOutcomesOutOf24: number;
  /** Other 5★/6★ non-target weapons whose 3/3 graduate Essence can ALSO drop in the remaining outcomes (anti-dismantle alert!) */
  bonusWeapons: EssenceWeapon[];
}

export interface SpotRecommendation {
  spot: EnergySpot;
  /** All target weapons whose 3 terms exist in this spot's raw pool (without engraving constraints) */
  rawCompatibleTargets: EssenceWeapon[];
  /** Hit probability per gold drop without engraving (distinctRawSigs / 320) */
  rawHitProbPerDrop: number;
  rawOutcomesOutOf320: number;
  /** Globally optimal Pre-Engraving configuration for this spot */
  bestEngrave: PreEngravePlan;
}

function choose3Subsets(arr: string[]): [string, string, string][] {
  const out: [string, string, string][] = [];
  for (let i = 0; i < arr.length; i++) {
    for (let j = i + 1; j < arr.length; j++) {
      for (let k = j + 1; k < arr.length; k++) {
        out.push([arr[i], arr[j], arr[k]]);
      }
    }
  }
  return out;
}

/**
 * Exhaustively evaluates all 14 Energy Alluvium spots x 160 Pre-Engraving configurations
 * (2,240 total strategies) to find the exact highest-yield farming spot and 3+1 engraving setup.
 */
export function recommendEssenceSpots(
  targetWeaponIds: string[],
  mode: "engrave" | "raw" = "engrave"
): SpotRecommendation[] {
  const targetSet = new Set(targetWeaponIds);
  const targets = targetWeaponIds
    .map((id) => ESSENCE_CATALOG.weapons[id])
    .filter((w): w is EssenceWeapon => Boolean(w));

  const highRarityPool = ALL_ESSENCE_WEAPONS.filter(
    (w) => w.rarity >= 5 && !targetSet.has(w.id)
  );

  const results: SpotRecommendation[] = [];

  for (const spot of ESSENCE_CATALOG.spots) {
    const primSet = new Set(spot.primTerms);
    const secSet = new Set(spot.secTerms);
    const skillSet = new Set(spot.skillTerms);

    const rawCompatibleTargets = targets.filter(
      (w) =>
        primSet.has(w.terms[0]) &&
        secSet.has(w.terms[1]) &&
        skillSet.has(w.terms[2])
    );
    const rawDistinctSigs = new Set(
      rawCompatibleTargets.map((w) => w.terms.join("+"))
    ).size;

    const spotBonusPool = highRarityPool.filter(
      (w) =>
        primSet.has(w.terms[0]) &&
        secSet.has(w.terms[1]) &&
        skillSet.has(w.terms[2])
    );

    const primSubsets = choose3Subsets(spot.primTerms);
    let bestPlan: PreEngravePlan | null = null;
    let bestScore = -1;

    const evaluateCandidate = (
      primThree: [string, string, string],
      lockKind: "sec" | "skill",
      lockTermId: string
    ) => {
      const p0 = primThree[0];
      const p1 = primThree[1];
      const p2 = primThree[2];
      const inPrim = (id: string) => id === p0 || id === p1 || id === p2;

      const matchedTargets = rawCompatibleTargets.filter((w) => {
        if (!inPrim(w.terms[0])) return false;
        return lockKind === "sec"
          ? w.terms[1] === lockTermId
          : w.terms[2] === lockTermId;
      });

      const hitOutcomesOutOf24 = new Set(
        matchedTargets.map((w) => w.terms.join("+"))
      ).size;

      const bonusWeapons = spotBonusPool.filter((w) => {
        if (!inPrim(w.terms[0])) return false;
        return lockKind === "sec"
          ? w.terms[1] === lockTermId
          : w.terms[2] === lockTermId;
      });

      const bonusScore = bonusWeapons.reduce(
        (s, w) => s + (w.rarity >= 6 ? 10 : 3),
        0
      );
      const targetRarityScore = matchedTargets.reduce(
        (s, w) => s + (w.rarity >= 6 ? 2 : 1),
        0
      );

      // Lexicographic composite score:
      // 1) Distinct target outcomes out of 24 (maximizes actual probability of getting a target 3/3 drop!)
      // 2) Total matched target weapons (covers duplicate-signature targets too)
      // 3) Target rarity weight (6★ prioritized over 5★/4★)
      // 4) Free 6★/5★ byproduct graduate weapons in remaining outcomes!
      const score =
        hitOutcomesOutOf24 * 1_000_000 +
        matchedTargets.length * 10_000 +
        targetRarityScore * 500 +
        bonusScore;

      if (score > bestScore) {
        bestScore = score;
        bestPlan = {
          primThree,
          lockKind,
          lockTermId,
          matchedTargets,
          hitOutcomesOutOf24,
          hitProbPerDrop: hitOutcomesOutOf24 / 24,
          bonusWeapons,
        };
      }
    };

    for (const primThree of primSubsets) {
      for (const secId of spot.secTerms) {
        evaluateCandidate(primThree, "sec", secId);
      }
      for (const skId of spot.skillTerms) {
        evaluateCandidate(primThree, "skill", skId);
      }
    }

    results.push({
      spot,
      rawCompatibleTargets,
      rawOutcomesOutOf320: rawDistinctSigs,
      rawHitProbPerDrop: rawDistinctSigs / 320,
      bestEngrave: bestPlan!,
    });
  }

  return results.sort((a, b) => {
    if (mode === "raw") {
      return (
        b.rawOutcomesOutOf320 - a.rawOutcomesOutOf320 ||
        b.rawCompatibleTargets.length - a.rawCompatibleTargets.length ||
        b.bestEngrave.hitOutcomesOutOf24 - a.bestEngrave.hitOutcomesOutOf24
      );
    }
    return (
      b.bestEngrave.hitOutcomesOutOf24 - a.bestEngrave.hitOutcomesOutOf24 ||
      b.bestEngrave.matchedTargets.length - a.bestEngrave.matchedTargets.length ||
      b.rawCompatibleTargets.length - a.rawCompatibleTargets.length ||
      b.bestEngrave.bonusWeapons.length - a.bestEngrave.bonusWeapons.length
    );
  });
}

/**
 * Lookup which weapons match any selected combination of 1–3 Essence terms
 * (for checking whether a dropped 5★ Flawless Essence is a 3/3 graduate roll before dismantling).
 */
export function lookupWeaponsByTerms(
  primId: string,
  secId: string,
  skillId: string
): EssenceWeapon[] {
  if (!primId && !secId && !skillId) return [];
  return ALL_ESSENCE_WEAPONS.filter((w) => {
    if (primId && w.terms[0] !== primId) return false;
    if (secId && w.terms[1] !== secId) return false;
    if (skillId && w.terms[2] !== skillId) return false;
    return true;
  });
}

export interface EssenceRouteStop {
  spot: EnergySpot;
  plan: PreEngravePlan;
}

export interface EssenceFarmingRoute {
  stops: EssenceRouteStop[];
  byWeaponId: Record<string, EssenceRouteStop>;
}

const singleWeaponBestCache = new Map<string, EssenceRouteStop | null>();

/**
 * Returns the highest-yield single-weapon pre-engraving spot (cached O(1) after first lookup).
 */
export function getBestSpotForSingleWeapon(
  weaponId: string
): EssenceRouteStop | null {
  if (singleWeaponBestCache.has(weaponId)) {
    return singleWeaponBestCache.get(weaponId)!;
  }
  if (!ESSENCE_CATALOG.weapons[weaponId]) {
    singleWeaponBestCache.set(weaponId, null);
    return null;
  }
  const top = recommendEssenceSpots([weaponId], "engrave")[0];
  const res =
    top && top.bestEngrave.hitOutcomesOutOf24 > 0
      ? { spot: top.spot, plan: top.bestEngrave }
      : null;
  singleWeaponBestCache.set(weaponId, res);
  return res;
}

/**
 * Computes a minimal-stop joint Pre-Engraving farming route covering all ungraduated
 * target weapons (e.g. active UpgradePlanner goals + custom Essence targets without wiping either).
 */
export function buildEssenceFarmingRoute(
  weaponIds: string[],
  graduatedWeaponIds: string[]
): EssenceFarmingRoute {
  const gradSet = new Set(graduatedWeaponIds);
  let remaining = [...new Set(weaponIds)].filter(
    (id) => ESSENCE_CATALOG.weapons[id] && !gradSet.has(id)
  );

  const stops: EssenceRouteStop[] = [];
  const byWeaponId: Record<string, EssenceRouteStop> = {};

  while (remaining.length > 0) {
    const top = recommendEssenceSpots(remaining, "engrave")[0];
    if (!top || top.bestEngrave.matchedTargets.length === 0) break;
    const stop: EssenceRouteStop = {
      spot: top.spot,
      plan: top.bestEngrave,
    };
    stops.push(stop);
    const coveredSet = new Set(top.bestEngrave.matchedTargets.map((w) => w.id));
    for (const wid of coveredSet) {
      byWeaponId[wid] = stop;
    }
    const nextRemaining = remaining.filter((id) => !coveredSet.has(id));
    if (nextRemaining.length === remaining.length) break;
    remaining = nextRemaining;
  }

  return { stops, byWeaponId };
}

const ESSENCE_STATE_KEY = "efkit:essence:v1";

export interface EssencePlannerState {
  /** Custom selected weaponIds when user manually adds/toggles weapons */
  selectedWeaponIds: string[];
  /** Weapons user already graduated (excluded from active farming recommendations) */
  graduatedWeaponIds: string[];
  mode: "engrave" | "raw";
  initialized: boolean;
}

export function loadEssenceState(fallbackWeaponIds: string[]): EssencePlannerState {
  try {
    const raw = localStorage.getItem(ESSENCE_STATE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<EssencePlannerState>;
      if (Array.isArray(parsed.selectedWeaponIds)) {
        return {
          selectedWeaponIds: parsed.selectedWeaponIds.filter(
            (id) => ESSENCE_CATALOG.weapons[id]
          ),
          graduatedWeaponIds: Array.isArray(parsed.graduatedWeaponIds)
            ? parsed.graduatedWeaponIds
            : [],
          mode: parsed.mode === "raw" ? "raw" : "engrave",
          initialized: true,
        };
      }
    }
  } catch {
    // ignore
  }
  return {
    selectedWeaponIds: fallbackWeaponIds.filter((id) => ESSENCE_CATALOG.weapons[id]),
    graduatedWeaponIds: [],
    mode: "engrave",
    initialized: false,
  };
}

export function saveEssenceState(state: EssencePlannerState): void {
  try {
    localStorage.setItem(ESSENCE_STATE_KEY, JSON.stringify(state));
  } catch {
    // ignore
  }
}
