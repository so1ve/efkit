import {
  getAllEssenceWeapons,
  getEssenceCatalog,
  hasEssenceWeapon,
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

  const uniqueTargetIds: string[] = [];
  const targetSet = new Set<string>();
  for (const id of targetWeaponIds) {
    if (!hasEssenceWeapon(catalog, id) || targetSet.has(id)) continue;
    targetSet.add(id);
    uniqueTargetIds.push(id);
  }
  const validFocusId =
    focusWeaponId && targetSet.has(focusWeaponId) ? focusWeaponId : null;
  const targets = uniqueTargetIds.map((id) => catalog.weapons[id]);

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
  const catalog = getEssenceCatalog();
  if (!hasEssenceWeapon(catalog, weaponId)) {
    return null;
  }
  if (singleWeaponBestCache.has(weaponId)) {
    return singleWeaponBestCache.get(weaponId)!;
  }
  const top = recommendEssenceSpots([weaponId], "engrave")[0];
  const res =
    top && top.bestEngrave.hitOutcomesOutOf24 > 0
      ? { spot: top.spot, plan: top.bestEngrave }
      : null;
  singleWeaponBestCache.set(weaponId, res);
  return res;
}

interface CoverCandidate {
  spot: EnergySpot;
  plan: PreEngravePlan;
  mask: bigint;
  rawCompatCount: number;
  bonusScore: number;
  spotOrder: number;
}

function popcountBigInt(mask: bigint): number {
  let m = mask;
  let count = 0;
  while (m > 0n) {
    m &= m - 1n;
    count++;
  }
  return count;
}

function compareCoverCandidates(a: CoverCandidate, b: CoverCandidate): number {
  return (
    b.plan.hitOutcomesOutOf24 - a.plan.hitOutcomesOutOf24 ||
    b.plan.matchedTargets.length - a.plan.matchedTargets.length ||
    b.rawCompatCount - a.rawCompatCount ||
    b.bonusScore - a.bonusScore ||
    b.plan.bonusWeapons.length - a.plan.bonusWeapons.length ||
    a.spotOrder - b.spotOrder
  );
}

function compareCoverSolutions(
  a: readonly CoverCandidate[],
  b: readonly CoverCandidate[],
): number {
  let aOutcomes = 0;
  let bOutcomes = 0;
  let aMatched = 0;
  let bMatched = 0;
  let aRawCompat = 0;
  let bRawCompat = 0;
  let aBonus = 0;
  let bBonus = 0;
  let aBonusLen = 0;
  let bBonusLen = 0;

  for (const c of a) {
    aOutcomes += c.plan.hitOutcomesOutOf24;
    aMatched += c.plan.matchedTargets.length;
    aRawCompat += c.rawCompatCount;
    aBonus += c.bonusScore;
    aBonusLen += c.plan.bonusWeapons.length;
  }
  for (const c of b) {
    bOutcomes += c.plan.hitOutcomesOutOf24;
    bMatched += c.plan.matchedTargets.length;
    bRawCompat += c.rawCompatCount;
    bBonus += c.bonusScore;
    bBonusLen += c.plan.bonusWeapons.length;
  }

  const aggDiff =
    bOutcomes - aOutcomes ||
    bMatched - aMatched ||
    bRawCompat - aRawCompat ||
    bBonus - aBonus ||
    bBonusLen - aBonusLen;
  if (aggDiff !== 0) return aggDiff;

  const aSorted = [...a].sort(compareCoverCandidates);
  const bSorted = [...b].sort(compareCoverCandidates);
  const len = Math.min(aSorted.length, bSorted.length);
  for (let i = 0; i < len; i++) {
    const diff = compareCoverCandidates(aSorted[i], bSorted[i]);
    if (diff !== 0) return diff;
  }
  return 0;
}

/**
 * Computes an exact minimum-stop joint Pre-Engraving farming route covering all
 * ungraduated target weapons, breaking ties with the standard spot/plan ranking rules.
 */
export function buildEssenceFarmingRoute(
  weaponIds: string[],
  graduatedWeaponIds: string[],
): EssenceFarmingRoute {
  const catalog = getEssenceCatalog();
  const allWeapons = getAllEssenceWeapons();
  const gradSet = new Set(graduatedWeaponIds);
  const remaining: string[] = [];
  const remainingSet = new Set<string>();
  for (const id of weaponIds) {
    if (!hasEssenceWeapon(catalog, id) || gradSet.has(id) || remainingSet.has(id)) {
      continue;
    }
    remainingSet.add(id);
    remaining.push(id);
  }

  if (remaining.length === 0) {
    return { stops: [], byWeaponId: {} };
  }

  const indexById = new Map<string, number>(remaining.map((id, idx) => [id, idx]));
  const targets = remaining.map((id) => catalog.weapons[id]);
  const highRarityPool = allWeapons.filter(
    (w) => w.rarity >= 5 && !remainingSet.has(w.id),
  );

  const bestByMask = new Map<bigint, CoverCandidate>();

  for (let spotOrder = 0; spotOrder < catalog.spots.length; spotOrder++) {
    const spot = catalog.spots[spotOrder];
    const primSet = new Set(spot.primTerms);
    const secSet = new Set(spot.secTerms);
    const skillSet = new Set(spot.skillTerms);

    const rawCompatibleTargets = targets.filter(
      (w) =>
        primSet.has(w.terms[0]) &&
        secSet.has(w.terms[1]) &&
        skillSet.has(w.terms[2]),
    );
    if (rawCompatibleTargets.length === 0) continue;

    const spotBonusPool = highRarityPool.filter(
      (w) =>
        primSet.has(w.terms[0]) &&
        secSet.has(w.terms[1]) &&
        skillSet.has(w.terms[2]),
    );

    const primSubsets = choose3Subsets(spot.primTerms);

    const consider = (
      primThree: [string, string, string],
      lockKind: "sec" | "skill",
      lockTermId: string,
    ) => {
      const [p0, p1, p2] = primThree;
      const inPrim = (id: string) => id === p0 || id === p1 || id === p2;

      const matchedTargets = rawCompatibleTargets.filter((w) => {
        if (!inPrim(w.terms[0])) return false;
        return lockKind === "sec"
          ? w.terms[1] === lockTermId
          : w.terms[2] === lockTermId;
      });
      if (matchedTargets.length === 0) return;

      let mask = 0n;
      for (const w of matchedTargets) {
        mask |= 1n << BigInt(indexById.get(w.id)!);
      }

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
      const hitOutcomesOutOf24 = new Set(
        matchedTargets.map((w) => w.terms.join("+")),
      ).size;

      const cand: CoverCandidate = {
        spot,
        plan: {
          primThree,
          lockKind,
          lockTermId,
          matchedTargets,
          hitOutcomesOutOf24,
          hitProbPerDrop: hitOutcomesOutOf24 / 24,
          bonusWeapons,
        },
        mask,
        rawCompatCount: rawCompatibleTargets.length,
        bonusScore,
        spotOrder,
      };

      const prev = bestByMask.get(mask);
      if (!prev || compareCoverCandidates(cand, prev) < 0) {
        bestByMask.set(mask, cand);
      }
    };

    for (const primThree of primSubsets) {
      for (const secId of spot.secTerms) {
        consider(primThree, "sec", secId);
      }
      for (const skId of spot.skillTerms) {
        consider(primThree, "skill", skId);
      }
    }
  }

  const deduped = [...bestByMask.values()];
  if (deduped.length === 0) {
    return { stops: [], byWeaponId: {} };
  }

  // Inclusion-maximal coverage subsets strictly dominate subsets on both stop count and ranking rules.
  const candidates = deduped
    .filter(
      (a) =>
        !deduped.some(
          (b) => b.mask !== a.mask && (a.mask & b.mask) === a.mask,
        ),
    )
    .sort(compareCoverCandidates);

  let fullMask = 0n;
  for (const c of candidates) fullMask |= c.mask;

  const coversByBit: number[][] = Array.from({ length: remaining.length }, () => []);
  for (let ci = 0; ci < candidates.length; ci++) {
    const mask = candidates[ci].mask;
    for (let bit = 0; bit < remaining.length; bit++) {
      if ((mask & (1n << BigInt(bit))) !== 0n) {
        coversByBit[bit].push(ci);
      }
    }
  }

  // Exact forced-candidate preprocessing (iterative unit propagation + greedy upper bound + memoized IDA*).
  const forcedSet = new Set<number>();
  let forcedMask = 0n;
  for (let bit = 0; bit < remaining.length; bit++) {
    if ((fullMask & (1n << BigInt(bit))) === 0n) continue;
    if (coversByBit[bit].length === 1) {
      const ci = coversByBit[bit][0];
      if (!forcedSet.has(ci)) {
        forcedSet.add(ci);
        forcedMask |= candidates[ci].mask;
      }
    }
  }

  const forcedCandidates = [...forcedSet].map((ci) => candidates[ci]);
  const initialUncovered = fullMask & ~forcedMask;
  let bestExtra: CoverCandidate[] = [];

  if (initialUncovered !== 0n) {
    const activeBits: number[] = [];
    for (let bit = 0; bit < remaining.length; bit++) {
      if ((initialUncovered & (1n << BigInt(bit))) !== 0n) {
        activeBits.push(bit);
      }
    }

    // Fast greedy upper bound guarantees a valid fallback and caps IDA* depth.
    const greedyExtra: CoverCandidate[] = [];
    {
      let rem = initialUncovered;
      while (rem !== 0n) {
        let bestCand: CoverCandidate | null = null;
        let bestGain = 0;
        for (const cand of candidates) {
          const gain = popcountBigInt(cand.mask & rem);
          if (
            gain > bestGain ||
            (gain > 0 &&
              gain === bestGain &&
              bestCand !== null &&
              compareCoverCandidates(cand, bestCand) < 0)
          ) {
            bestGain = gain;
            bestCand = cand;
          }
        }
        if (!bestCand || bestGain === 0) break;
        greedyExtra.push(bestCand);
        rem &= ~bestCand.mask;
      }
    }

    const computeLowerBound = (uncovered: bigint): number => {
      const needed = popcountBigInt(uncovered);
      if (needed === 0) return 0;
      const gains: number[] = [];
      for (let ci = 0; ci < candidates.length; ci++) {
        const g = popcountBigInt(candidates[ci].mask & uncovered);
        if (g > 0) gains.push(g);
      }
      if (gains.length === 0) return Number.POSITIVE_INFINITY;
      gains.sort((a, b) => b - a);
      let sum = 0;
      for (let i = 0; i < gains.length; i++) {
        sum += gains[i];
        if (sum >= needed) return i + 1;
      }
      return Number.POSITIVE_INFINITY;
    };

    const startLimit = Math.max(1, computeLowerBound(initialUncovered));
    const maxLimit = greedyExtra.length;
    const MAX_SEARCH_NODES = 60_000;
    const MAX_TIE_BREAK_NODES = 15_000;

    // Memoizes the highest `budget` proven infeasible for a given `uncovered` mask.
    const infeasibleBudget = new Map<bigint, number>();
    let foundOptimal: CoverCandidate[] | null = null;
    let totalNodes = 0;

    for (let limit = startLimit; limit <= maxLimit; limit++) {
      let bestAtLimit: CoverCandidate[] | null =
        limit === maxLimit ? [...greedyExtra] : null;
      let tieNodes = 0;
      const chosen: CoverCandidate[] = [];

      const dfs = (uncovered: bigint, budget: number): boolean => {
        if (bestAtLimit !== null && tieNodes >= MAX_TIE_BREAK_NODES) return false;
        if (bestAtLimit === null && totalNodes >= MAX_SEARCH_NODES) return false;
        totalNodes++;
        if (bestAtLimit !== null) tieNodes++;

        if (uncovered === 0n) {
          if (
            bestAtLimit === null ||
            compareCoverSolutions(chosen, bestAtLimit) < 0
          ) {
            bestAtLimit = [...chosen];
          }
          return true;
        }
        if (budget === 0) return false;

        const knownInfeasible = infeasibleBudget.get(uncovered);
        if (knownInfeasible !== undefined && budget <= knownInfeasible) {
          return false;
        }

        const lb = computeLowerBound(uncovered);
        if (lb > budget) {
          if (knownInfeasible === undefined || budget > knownInfeasible) {
            infeasibleBudget.set(uncovered, budget);
          }
          return false;
        }

        // Pick the most constrained uncovered bit (minimum residual cover count).
        let pivotBit = -1;
        let pivotCandidates: number[] = [];
        let pivotCount = Number.POSITIVE_INFINITY;

        for (const bit of activeBits) {
          if ((uncovered & (1n << BigInt(bit))) === 0n) continue;
          const cov = coversByBit[bit];
          if (cov.length < pivotCount) {
            pivotCount = cov.length;
            pivotBit = bit;
            pivotCandidates = cov;
            if (pivotCount <= 1) break;
          }
        }
        if (pivotBit === -1 || pivotCount === 0) return false;

        // Order branching candidates covering `pivotBit` by largest residual coverage first.
        const ordered =
          pivotCandidates.length <= 1
            ? pivotCandidates
            : [...pivotCandidates].sort((aIdx, bIdx) => {
                const gainDiff =
                  popcountBigInt(candidates[bIdx].mask & uncovered) -
                  popcountBigInt(candidates[aIdx].mask & uncovered);
                return gainDiff !== 0
                  ? gainDiff
                  : compareCoverCandidates(candidates[aIdx], candidates[bIdx]);
              });

        // Skip candidates whose residual mask is strictly dominated by an earlier better candidate.
        let foundHere = false;
        const triedMasks: bigint[] = [];
        for (const ci of ordered) {
          const cand = candidates[ci];
          const resMask = cand.mask & uncovered;
          if (resMask === 0n) continue;
          if (
            bestAtLimit === null &&
            triedMasks.some((m) => (resMask & m) === resMask)
          ) {
            continue;
          }
          triedMasks.push(resMask);
          chosen.push(cand);
          if (dfs(uncovered & ~resMask, budget - 1)) {
            foundHere = true;
          }
          chosen.pop();
        }

        if (!foundHere && bestAtLimit === null && totalNodes < MAX_SEARCH_NODES) {
          if (knownInfeasible === undefined || budget > knownInfeasible) {
            infeasibleBudget.set(uncovered, budget);
          }
        }
        return foundHere;
      };

      dfs(initialUncovered, limit);
      if (bestAtLimit !== null) {
        foundOptimal = bestAtLimit;
        break;
      }
      if (totalNodes >= MAX_SEARCH_NODES) {
        foundOptimal = greedyExtra;
        break;
      }
    }

    bestExtra = foundOptimal ?? greedyExtra;
  }

  const finalCandidates = [...forcedCandidates, ...bestExtra].sort(
    compareCoverCandidates,
  );
  const stops: EssenceRouteStop[] = [];
  const byWeaponId: Record<string, EssenceRouteStop> = {};

  for (const cand of finalCandidates) {
    const stop: EssenceRouteStop = { spot: cand.spot, plan: cand.plan };
    stops.push(stop);
    for (const w of cand.plan.matchedTargets) {
      if (!Object.hasOwn(byWeaponId, w.id)) {
        byWeaponId[w.id] = stop;
      }
    }
  }

  return { stops, byWeaponId };
}
