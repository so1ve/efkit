import {
  getAllEssenceWeapons,
  getEssenceCatalog,
  type EnergySpot,
  type EssenceWeapon,
} from "./catalog";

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
  /** Other 5★/6★ non-target weapons whose 3/3 graduate Essence can also drop in remaining outcomes */
  bonusWeapons: EssenceWeapon[];
}

export interface SpotRecommendation {
  spot: EnergySpot;
  /** All target weapons whose 3 terms exist in this spot's raw pool */
  rawCompatibleTargets: EssenceWeapon[];
  /** Hit probability per gold drop without engraving (distinctRawSigs / 320) */
  rawHitProbPerDrop: number;
  rawOutcomesOutOf320: number;
  /** Globally optimal Pre-Engraving configuration for this spot */
  bestEngrave: PreEngravePlan;
}

export interface EssenceRouteStop {
  spot: EnergySpot;
  plan: PreEngravePlan;
}

export interface EssenceFarmingRoute {
  stops: EssenceRouteStop[];
  byWeaponId: Record<string, EssenceRouteStop>;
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
 * When `focusWeaponId` is provided, every recommended plan must cover that specific weapon first,
 * while breaking ties in favor of plans that also co-farm other pending weapons in `targetWeaponIds`.
 */
export function recommendEssenceSpots(
  targetWeaponIds: string[],
  mode: "engrave" | "raw" = "engrave",
  focusWeaponId?: string | null,
): SpotRecommendation[] {
  const catalog = getEssenceCatalog();
  const allWeapons = getAllEssenceWeapons();

  const validFocusId =
    focusWeaponId && targetWeaponIds.includes(focusWeaponId)
      ? focusWeaponId
      : null;
  const targetSet = new Set(targetWeaponIds);
  const targets = targetWeaponIds
    .map((id) => catalog.weapons[id])
    .filter((w): w is EssenceWeapon => Boolean(w));

  const highRarityPool = allWeapons.filter(
    (w) => w.rarity >= 5 && !targetSet.has(w.id),
  );

  const results: SpotRecommendation[] = [];

  for (const spot of catalog.spots) {
    const primSet = new Set(spot.primTerms);
    const secSet = new Set(spot.secTerms);
    const skillSet = new Set(spot.skillTerms);

    const allRawCompatible = targets.filter(
      (w) =>
        primSet.has(w.terms[0]) &&
        secSet.has(w.terms[1]) &&
        skillSet.has(w.terms[2]),
    );
    const rawHitsFocus =
      !validFocusId || allRawCompatible.some((w) => w.id === validFocusId);
    const rawCompatibleTargets = !rawHitsFocus
      ? []
      : validFocusId
        ? [
            ...allRawCompatible.filter((w) => w.id === validFocusId),
            ...allRawCompatible.filter((w) => w.id !== validFocusId),
          ]
        : allRawCompatible;

    const rawDistinctSigs = new Set(
      rawCompatibleTargets.map((w) => w.terms.join("+")),
    ).size;

    const spotBonusPool = highRarityPool.filter(
      (w) =>
        primSet.has(w.terms[0]) &&
        secSet.has(w.terms[1]) &&
        skillSet.has(w.terms[2]),
    );

    const primSubsets = choose3Subsets(spot.primTerms);
    let bestPlan: PreEngravePlan | null = null;
    let bestScore = -1;

    const evaluateCandidate = (
      primThree: [string, string, string],
      lockKind: "sec" | "skill",
      lockTermId: string,
    ) => {
      const p0 = primThree[0];
      const p1 = primThree[1];
      const p2 = primThree[2];
      const inPrim = (id: string) => id === p0 || id === p1 || id === p2;

      const rawMatched = rawCompatibleTargets.filter((w) => {
        if (!inPrim(w.terms[0])) return false;
        return lockKind === "sec"
          ? w.terms[1] === lockTermId
          : w.terms[2] === lockTermId;
      });

      const hitsFocus =
        !validFocusId || rawMatched.some((w) => w.id === validFocusId);
      const matchedTargets = hitsFocus
        ? validFocusId
          ? [
              ...rawMatched.filter((w) => w.id === validFocusId),
              ...rawMatched.filter((w) => w.id !== validFocusId),
            ]
          : rawMatched
        : [];

      const hitOutcomesOutOf24 = new Set(
        matchedTargets.map((w) => w.terms.join("+")),
      ).size;

      const bonusWeapons = spotBonusPool.filter((w) => {
        if (!inPrim(w.terms[0])) return false;
        return lockKind === "sec"
          ? w.terms[1] === lockTermId
          : w.terms[2] === lockTermId;
      });

      const bonusScore = bonusWeapons.reduce(
        (s, w) => s + (w.rarity >= 6 ? 10 : 3),
        0,
      );
      const targetRarityScore = matchedTargets.reduce(
        (s, w) => s + (w.rarity >= 6 ? 2 : 1),
        0,
      );

      const focusHitBonus =
        validFocusId && hitsFocus && hitOutcomesOutOf24 > 0 ? 100_000_000 : 0;
      const score =
        focusHitBonus +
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
    const aBonusScore = a.bestEngrave.bonusWeapons.reduce(
      (s, w) => s + (w.rarity >= 6 ? 10 : 3),
      0,
    );
    const bBonusScore = b.bestEngrave.bonusWeapons.reduce(
      (s, w) => s + (w.rarity >= 6 ? 10 : 3),
      0,
    );
    return (
      b.bestEngrave.hitOutcomesOutOf24 - a.bestEngrave.hitOutcomesOutOf24 ||
      b.bestEngrave.matchedTargets.length - a.bestEngrave.matchedTargets.length ||
      b.rawCompatibleTargets.length - a.rawCompatibleTargets.length ||
      bBonusScore - aBonusScore ||
      b.bestEngrave.bonusWeapons.length - a.bestEngrave.bonusWeapons.length
    );
  });
}

/**
 * Within equal-probability tiers, prioritizes spots that cover not-yet-represented
 * target weapons first so a single weapon with higher byproduct count never buries
 * other target weapons that have the same drop probability.
 */
export function prioritizeSpotCoverage(
  spots: SpotRecommendation[],
  mode: "engrave" | "raw",
): SpotRecommendation[] {
  if (spots.length <= 1) return spots;
  const getTierKey = (r: SpotRecommendation) =>
    mode === "engrave" ? r.bestEngrave.hitOutcomesOutOf24 : r.rawOutcomesOutOf320;
  const getCoveredIds = (r: SpotRecommendation) =>
    (mode === "engrave" ? r.bestEngrave.matchedTargets : r.rawCompatibleTargets).map(
      (w) => w.id,
    );

  const coveredSoFar = new Set<string>();
  const out: SpotRecommendation[] = [];
  let i = 0;

  while (i < spots.length) {
    const tierVal = getTierKey(spots[i]);
    let j = i + 1;
    while (j < spots.length && getTierKey(spots[j]) === tierVal) {
      j++;
    }
    const bucket = spots.slice(i, j);
    if (tierVal <= 0 || bucket.length <= 1) {
      for (const item of bucket) {
        out.push(item);
        for (const id of getCoveredIds(item)) coveredSoFar.add(id);
      }
    } else {
      const remaining = [...bucket];
      while (remaining.length > 0) {
        let bestIdx = 0;
        let bestNewCount = -1;
        for (let k = 0; k < remaining.length; k++) {
          let newCount = 0;
          for (const id of getCoveredIds(remaining[k])) {
            if (!coveredSoFar.has(id)) newCount++;
          }
          if (newCount > bestNewCount) {
            bestNewCount = newCount;
            bestIdx = k;
          }
        }
        const [picked] = remaining.splice(bestIdx, 1);
        out.push(picked);
        for (const id of getCoveredIds(picked)) coveredSoFar.add(id);
      }
    }
    i = j;
  }

  return out;
}

/**
 * Lookup which weapons match any selected combination of 1-3 Essence terms
 * (for checking whether a dropped 5★ Flawless Essence is a 3/3 graduate roll before dismantling).
 */
export function lookupWeaponsByTerms(
  primId: string,
  secId: string,
  skillId: string,
): EssenceWeapon[] {
  if (!primId && !secId && !skillId) return [];
  return getAllEssenceWeapons().filter((w) => {
    if (primId && w.terms[0] !== primId) return false;
    if (secId && w.terms[1] !== secId) return false;
    if (skillId && w.terms[2] !== skillId) return false;
    return true;
  });
}

const singleWeaponBestCache = new Map<string, EssenceRouteStop | null>();

export function clearEssenceRouteCache(): void {
  singleWeaponBestCache.clear();
}

/**
 * Returns the highest-yield single-weapon pre-engraving spot (cached O(1) after first lookup).
 */
export function getBestSpotForSingleWeapon(
  weaponId: string,
): EssenceRouteStop | null {
  if (singleWeaponBestCache.has(weaponId)) {
    return singleWeaponBestCache.get(weaponId)!;
  }
  const catalog = getEssenceCatalog();
  if (!catalog.weapons[weaponId]) {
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
 * target weapons.
 */
export function buildEssenceFarmingRoute(
  weaponIds: string[],
  graduatedWeaponIds: string[],
): EssenceFarmingRoute {
  const catalog = getEssenceCatalog();
  const gradSet = new Set(graduatedWeaponIds);
  let remaining = [...new Set(weaponIds)].filter(
    (id) => catalog.weapons[id] && !gradSet.has(id),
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
