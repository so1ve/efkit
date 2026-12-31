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
  /** Probability of hitting >=1 target weapon 3/3 per gold drop */
  hitProbPerDrop: number;
  /** Distinct target 3-term combinations matched by this plan */
  hitOutcomes: number;
  /** Total uniform 3-term combinations under this spot's term pool and lock choice */
  totalOutcomes: number;
  /** Other 5★/6★ non-target weapons whose 3/3 graduate Essence can also drop in remaining outcomes */
  bonusWeapons: EssenceWeapon[];
}

export interface SpotRecommendation {
  spot: EnergySpot;
  /** All target weapons whose 3 terms exist in this spot's raw pool */
  rawCompatibleTargets: EssenceWeapon[];
  /** Hit probability per gold drop without engraving (rawOutcomes / rawTotalOutcomes) */
  rawHitProbPerDrop: number;
  rawOutcomes: number;
  rawTotalOutcomes: number;
  /** Globally optimal Pre-Engraving configuration for this spot */
  bestEngrave: PreEngravePlan;
}

export interface EssenceRouteOption {
  spot: EnergySpot;
  plan: PreEngravePlan;
  rawCompatibleTargets: EssenceWeapon[];
  rawOutcomes: number;
  rawTotalOutcomes: number;
  rawHitProbPerDrop: number;
  rawBonusWeapons: EssenceWeapon[];
}

export interface EssenceRouteStop extends EssenceRouteOption {
  /** Equivalent spots covering the exact same target subset at the same drop probability */
  alternatives: EssenceRouteOption[];
  /** Zero-based index of an earlier stop that uses the same physical spot, if any */
  sameSpotStopIndex?: number;
}

export interface EssenceFarmingRoute {
  stops: EssenceRouteStop[];
  byWeaponId: Record<string, EssenceRouteStop>;
  /** Target weapons unavailable under the active region filter */
  uncoveredTargets: EssenceWeapon[];
  /** Distinct physical spots across `stops` */
  distinctSpotCount: number;
}

export interface EssenceRouteOptions {
  mode?: "engrave" | "raw";
  regionFilter?: string;
}

export interface BonusEssenceGroup {
  /** Canonical 3-term signature (`prim+sec+skill`) */
  key: string;
  /** Exact 3 termIds `[prim, sec, skill]` displayed on the dropped Essence */
  terms: [string, string, string];
  /** Weapons sharing this exact 3/3 graduate Essence, sorted by rarity desc then name */
  weapons: EssenceWeapon[];
}

const MAX_SEARCH_NODES = 60_000;
const MAX_TIE_BREAK_NODES = 15_000;
const PROB_EPS = 1e-9;

function compareProbDesc(a: number, b: number): number {
  const diff = b - a;
  return Math.abs(diff) > PROB_EPS ? (diff > 0 ? 1 : -1) : 0;
}

function compareExpectedDropsAsc(a: number, b: number): number {
  const diff = a - b;
  return Math.abs(diff) > PROB_EPS ? (diff > 0 ? 1 : -1) : 0;
}

function engraveTotalOutcomesForSpot(
  spot: Pick<EnergySpot, "secTerms" | "skillTerms">,
  lockKind: "sec" | "skill",
  primPickCount: number,
): number {
  const unlockedLen =
    lockKind === "sec" ? spot.skillTerms.length : spot.secTerms.length;
  return primPickCount * unlockedLen;
}

function rawTotalOutcomesForSpot(
  spot: Pick<EnergySpot, "primTerms" | "secTerms" | "skillTerms">,
): number {
  return spot.primTerms.length * spot.secTerms.length * spot.skillTerms.length;
}

function targetRarityScore(weapons: readonly EssenceWeapon[]): number {
  let score = 0;
  for (const w of weapons) {
    score += w.rarity >= 6 ? 2 : 1;
  }
  return score;
}

function comparePreEngravePlans(
  a: PreEngravePlan,
  b: PreEngravePlan,
  requireFocusHit: boolean,
): number {
  if (requireFocusHit) {
    const aFocus = a.hitOutcomes > 0 ? 1 : 0;
    const bFocus = b.hitOutcomes > 0 ? 1 : 0;
    if (aFocus !== bFocus) return bFocus - aFocus;
  }
  return (
    compareProbDesc(a.hitProbPerDrop, b.hitProbPerDrop) ||
    b.matchedTargets.length - a.matchedTargets.length ||
    targetRarityScore(b.matchedTargets) - targetRarityScore(a.matchedTargets) ||
    scoreBonusWeapons(b.bonusWeapons) - scoreBonusWeapons(a.bonusWeapons) ||
    b.bonusWeapons.length - a.bonusWeapons.length
  );
}

function choose3Subsets(arr: readonly string[]): [string, string, string][] {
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

function scoreBonusWeapons(weapons: readonly EssenceWeapon[]): number {
  let score = 0;
  for (const w of weapons) {
    score += w.rarity >= 6 ? 10 : 3;
  }
  return score;
}

/**
 * Groups weapons by their exact 3-term graduate Essence combination (`[prim, sec, skill]`)
 * so players can scan dropped Essences directly and see every weapon that can use each drop.
 */
export function groupWeaponsByEssence(
  weapons: readonly EssenceWeapon[],
): BonusEssenceGroup[] {
  const map = new Map<string, BonusEssenceGroup>();
  for (const w of weapons) {
    const key = w.terms.join("+");
    const existing = map.get(key);
    if (existing) {
      existing.weapons.push(w);
    } else {
      map.set(key, {
        key,
        terms: [w.terms[0], w.terms[1], w.terms[2]],
        weapons: [w],
      });
    }
  }
  const groups = [...map.values()];
  for (const g of groups) {
    g.weapons.sort(
      (a, b) =>
        b.rarity - a.rarity ||
        Number(Boolean(b.foresight)) - Number(Boolean(a.foresight)) ||
        a.name.localeCompare(b.name, "zh-Hans-CN"),
    );
  }
  groups.sort((a, b) => {
    const aMaxRarity = a.weapons[0]?.rarity ?? 0;
    const bMaxRarity = b.weapons[0]?.rarity ?? 0;
    return (
      bMaxRarity - aMaxRarity ||
      scoreBonusWeapons(b.weapons) - scoreBonusWeapons(a.weapons) ||
      b.weapons.length - a.weapons.length ||
      a.key.localeCompare(b.key)
    );
  });
  return groups;
}

function countDistinctTermSignatures(weapons: readonly EssenceWeapon[]): number {
  const sigs = new Set<string>();
  for (const w of weapons) {
    sigs.add(w.terms.join("+"));
  }
  return sigs.size;
}

function matchesPreEngraveConfig(
  weapon: EssenceWeapon,
  primThree: readonly [string, string, string],
  lockKind: "sec" | "skill",
  lockTermId: string,
): boolean {
  const prim = weapon.terms[0];
  if (prim !== primThree[0] && prim !== primThree[1] && prim !== primThree[2]) {
    return false;
  }
  return lockKind === "sec"
    ? weapon.terms[1] === lockTermId
    : weapon.terms[2] === lockTermId;
}

function filterSpotCompatibleWeapons(
  spot: EnergySpot,
  targets: readonly EssenceWeapon[],
  highRarityPool: readonly EssenceWeapon[],
): { compatibleTargets: EssenceWeapon[]; spotBonusPool: EssenceWeapon[] } {
  const primSet = new Set(spot.primTerms);
  const secSet = new Set(spot.secTerms);
  const skillSet = new Set(spot.skillTerms);
  const isInSpot = (w: EssenceWeapon) =>
    primSet.has(w.terms[0]) && secSet.has(w.terms[1]) && skillSet.has(w.terms[2]);
  return {
    compatibleTargets: targets.filter(isInSpot),
    spotBonusPool: highRarityPool.filter(isInSpot),
  };
}

function forEachSpotPreEngraveConfig(
  spot: EnergySpot,
  visit: (
    primThree: [string, string, string],
    lockKind: "sec" | "skill",
    lockTermId: string,
  ) => void,
): void {
  const primSubsets = choose3Subsets(spot.primTerms);
  for (const primThree of primSubsets) {
    for (const secId of spot.secTerms) {
      visit(primThree, "sec", secId);
    }
    for (const skId of spot.skillTerms) {
      visit(primThree, "skill", skId);
    }
  }
}

function buildPreEngravePlan(
  spot: Pick<EnergySpot, "secTerms" | "skillTerms">,
  primThree: [string, string, string],
  lockKind: "sec" | "skill",
  lockTermId: string,
  matchedTargets: EssenceWeapon[],
  bonusWeapons: EssenceWeapon[],
): PreEngravePlan {
  const hitOutcomes = countDistinctTermSignatures(matchedTargets);
  const totalOutcomes = engraveTotalOutcomesForSpot(spot, lockKind, primThree.length);
  return {
    primThree,
    lockKind,
    lockTermId,
    matchedTargets,
    hitOutcomes,
    totalOutcomes,
    hitProbPerDrop: totalOutcomes > 0 ? hitOutcomes / totalOutcomes : 0,
    bonusWeapons,
  };
}

function orderWithFocusFirst(
  weapons: readonly EssenceWeapon[],
  focusId: string | null,
): EssenceWeapon[] {
  if (!focusId) return [...weapons];
  const focused: EssenceWeapon[] = [];
  const rest: EssenceWeapon[] = [];
  for (const w of weapons) {
    if (w.id === focusId) focused.push(w);
    else rest.push(w);
  }
  return focused.length > 0 ? [...focused, ...rest] : [];
}

/**
 * Exhaustively evaluates all Energy Alluvium spots and their 3+1 Pre-Engraving
 * configurations to find the exact highest-yield farming spot and engraving setup.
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
    const { compatibleTargets, spotBonusPool } = filterSpotCompatibleWeapons(
      spot,
      targets,
      highRarityPool,
    );
    const rawCompatibleTargets = orderWithFocusFirst(compatibleTargets, validFocusId);
    const rawOutcomes = countDistinctTermSignatures(rawCompatibleTargets);
    const rawTotal = rawTotalOutcomesForSpot(spot);

    let bestPlan: PreEngravePlan | null = null;

    forEachSpotPreEngraveConfig(spot, (primThree, lockKind, lockTermId) => {
      const rawMatched = rawCompatibleTargets.filter((w) =>
        matchesPreEngraveConfig(w, primThree, lockKind, lockTermId),
      );
      const matchedTargets = orderWithFocusFirst(rawMatched, validFocusId);
      const bonusWeapons = spotBonusPool.filter((w) =>
        matchesPreEngraveConfig(w, primThree, lockKind, lockTermId),
      );
      const plan = buildPreEngravePlan(
        spot,
        primThree,
        lockKind,
        lockTermId,
        matchedTargets,
        bonusWeapons,
      );

      if (
        bestPlan === null ||
        comparePreEngravePlans(plan, bestPlan, validFocusId !== null) < 0
      ) {
        bestPlan = plan;
      }
    });

    results.push({
      spot,
      rawCompatibleTargets,
      rawOutcomes,
      rawTotalOutcomes: rawTotal,
      rawHitProbPerDrop: rawTotal > 0 ? rawOutcomes / rawTotal : 0,
      bestEngrave: bestPlan!,
    });
  }

  return results.sort((a, b) => {
    if (mode === "raw") {
      return (
        compareProbDesc(a.rawHitProbPerDrop, b.rawHitProbPerDrop) ||
        b.rawCompatibleTargets.length - a.rawCompatibleTargets.length ||
        compareProbDesc(
          a.bestEngrave.hitProbPerDrop,
          b.bestEngrave.hitProbPerDrop,
        ) ||
        scoreBonusWeapons(b.bestEngrave.bonusWeapons) -
          scoreBonusWeapons(a.bestEngrave.bonusWeapons)
      );
    }
    return (
      compareProbDesc(
        a.bestEngrave.hitProbPerDrop,
        b.bestEngrave.hitProbPerDrop,
      ) ||
      b.bestEngrave.matchedTargets.length - a.bestEngrave.matchedTargets.length ||
      b.rawCompatibleTargets.length - a.rawCompatibleTargets.length ||
      scoreBonusWeapons(b.bestEngrave.bonusWeapons) -
        scoreBonusWeapons(a.bestEngrave.bonusWeapons) ||
      b.bestEngrave.bonusWeapons.length - a.bestEngrave.bonusWeapons.length
    );
  });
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
  const res = buildEssenceFarmingRoute([weaponId], []).stops[0] ?? null;
  singleWeaponBestCache.set(weaponId, res);
  return res;
}

interface CoverCandidate {
  spot: EnergySpot;
  plan: PreEngravePlan;
  rawCompatibleTargets: EssenceWeapon[];
  rawOutcomes: number;
  rawTotalOutcomes: number;
  rawHitProbPerDrop: number;
  rawBonusWeapons: EssenceWeapon[];
  mask: bigint;
  coverProb: number;
  matchedCount: number;
  minQueueIndex: number;
  rawCompatCount: number;
  bonusScore: number;
  bonusLen: number;
  spotOrder: number;
}

function toRouteOption(c: CoverCandidate): EssenceRouteOption {
  return {
    spot: c.spot,
    plan: c.plan,
    rawCompatibleTargets: c.rawCompatibleTargets,
    rawOutcomes: c.rawOutcomes,
    rawTotalOutcomes: c.rawTotalOutcomes,
    rawHitProbPerDrop: c.rawHitProbPerDrop,
    rawBonusWeapons: c.rawBonusWeapons,
  };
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
    compareProbDesc(a.coverProb, b.coverProb) ||
    b.matchedCount - a.matchedCount ||
    a.minQueueIndex - b.minQueueIndex ||
    b.rawCompatCount - a.rawCompatCount ||
    b.bonusScore - a.bonusScore ||
    b.bonusLen - a.bonusLen ||
    a.spotOrder - b.spotOrder
  );
}

function compareCoverSolutions(
  a: readonly CoverCandidate[],
  b: readonly CoverCandidate[],
): number {
  let aProbSum = 0;
  let bProbSum = 0;
  let aExpDrops = 0;
  let bExpDrops = 0;
  let aMatched = 0;
  let bMatched = 0;
  let aRawCompat = 0;
  let bRawCompat = 0;
  let aBonus = 0;
  let bBonus = 0;
  let aBonusLen = 0;
  let bBonusLen = 0;

  for (const c of a) {
    aProbSum += c.coverProb;
    aExpDrops += c.coverProb > 0 ? 1 / c.coverProb : Number.POSITIVE_INFINITY;
    aMatched += c.matchedCount;
    aRawCompat += c.rawCompatCount;
    aBonus += c.bonusScore;
    aBonusLen += c.bonusLen;
  }
  for (const c of b) {
    bProbSum += c.coverProb;
    bExpDrops += c.coverProb > 0 ? 1 / c.coverProb : Number.POSITIVE_INFINITY;
    bMatched += c.matchedCount;
    bRawCompat += c.rawCompatCount;
    bBonus += c.bonusScore;
    bBonusLen += c.bonusLen;
  }

  const aggDiff =
    compareProbDesc(aProbSum, bProbSum) ||
    compareExpectedDropsAsc(aExpDrops, bExpDrops) ||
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

function minBitIndex(
  weapons: readonly EssenceWeapon[],
  indexById: ReadonlyMap<string, number>,
): number {
  let min = Number.POSITIVE_INFINITY;
  for (const w of weapons) {
    const idx = indexById.get(w.id);
    if (idx !== undefined && idx < min) min = idx;
  }
  return min;
}

function collectCoverCandidates(
  spots: readonly EnergySpot[],
  allWeapons: readonly EssenceWeapon[],
  targets: readonly EssenceWeapon[],
  targetSet: ReadonlySet<string>,
  indexById: ReadonlyMap<string, number>,
  mode: "engrave" | "raw",
): {
  candidates: CoverCandidate[];
  optionsByMask: Map<bigint, CoverCandidate[]>;
} {
  const highRarityPool = allWeapons.filter(
    (w) => w.rarity >= 5 && !targetSet.has(w.id),
  );
  const bestByMaskAndSpot = new Map<bigint, Map<string, CoverCandidate>>();

  const recordOption = (cand: CoverCandidate) => {
    let bySpot = bestByMaskAndSpot.get(cand.mask);
    if (!bySpot) {
      bySpot = new Map<string, CoverCandidate>();
      bestByMaskAndSpot.set(cand.mask, bySpot);
    }
    const prev = bySpot.get(cand.spot.id);
    if (!prev || compareCoverCandidates(cand, prev) < 0) {
      bySpot.set(cand.spot.id, cand);
    }
  };

  for (let spotOrder = 0; spotOrder < spots.length; spotOrder++) {
    const spot = spots[spotOrder];
    const { compatibleTargets, spotBonusPool } = filterSpotCompatibleWeapons(
      spot,
      targets,
      highRarityPool,
    );
    if (compatibleTargets.length === 0) continue;

    const rawOutcomes = countDistinctTermSignatures(compatibleTargets);
    const rawTotal = rawTotalOutcomesForSpot(spot);
    const rawHitProbPerDrop = rawTotal > 0 ? rawOutcomes / rawTotal : 0;

    if (mode === "raw") {
      let mask = 0n;
      for (const w of compatibleTargets) {
        mask |= 1n << BigInt(indexById.get(w.id)!);
      }
      // Also attach best engrave plan for reference, while cover scoring uses raw drop rate
      let bestEngrave: PreEngravePlan | null = null;
      forEachSpotPreEngraveConfig(spot, (primThree, lockKind, lockTermId) => {
        const matchedTargets = compatibleTargets.filter((w) =>
          matchesPreEngraveConfig(w, primThree, lockKind, lockTermId),
        );
        const bonusWeapons = spotBonusPool.filter((w) =>
          matchesPreEngraveConfig(w, primThree, lockKind, lockTermId),
        );
        const plan = buildPreEngravePlan(
          spot,
          primThree,
          lockKind,
          lockTermId,
          matchedTargets,
          bonusWeapons,
        );
        if (
          bestEngrave === null ||
          comparePreEngravePlans(plan, bestEngrave, false) < 0
        ) {
          bestEngrave = plan;
        }
      });

      recordOption({
        spot,
        plan: bestEngrave!,
        rawCompatibleTargets: compatibleTargets,
        rawOutcomes,
        rawTotalOutcomes: rawTotal,
        rawHitProbPerDrop,
        rawBonusWeapons: spotBonusPool,
        mask,
        coverProb: rawHitProbPerDrop,
        matchedCount: compatibleTargets.length,
        minQueueIndex: minBitIndex(compatibleTargets, indexById),
        rawCompatCount: compatibleTargets.length,
        bonusScore: scoreBonusWeapons(spotBonusPool),
        bonusLen: spotBonusPool.length,
        spotOrder,
      });
      continue;
    }

    forEachSpotPreEngraveConfig(spot, (primThree, lockKind, lockTermId) => {
      const matchedTargets = compatibleTargets.filter((w) =>
        matchesPreEngraveConfig(w, primThree, lockKind, lockTermId),
      );
      if (matchedTargets.length === 0) return;

      let mask = 0n;
      for (const w of matchedTargets) {
        mask |= 1n << BigInt(indexById.get(w.id)!);
      }

      const bonusWeapons = spotBonusPool.filter((w) =>
        matchesPreEngraveConfig(w, primThree, lockKind, lockTermId),
      );
      const plan = buildPreEngravePlan(
        spot,
        primThree,
        lockKind,
        lockTermId,
        matchedTargets,
        bonusWeapons,
      );

      recordOption({
        spot,
        plan,
        rawCompatibleTargets: compatibleTargets,
        rawOutcomes,
        rawTotalOutcomes: rawTotal,
        rawHitProbPerDrop,
        rawBonusWeapons: spotBonusPool,
        mask,
        coverProb: plan.hitProbPerDrop,
        matchedCount: matchedTargets.length,
        minQueueIndex: minBitIndex(matchedTargets, indexById),
        rawCompatCount: compatibleTargets.length,
        bonusScore: scoreBonusWeapons(bonusWeapons),
        bonusLen: bonusWeapons.length,
        spotOrder,
      });
    });
  }

  const optionsByMask = new Map<bigint, CoverCandidate[]>();
  const bestByMask: CoverCandidate[] = [];
  for (const [mask, bySpot] of bestByMaskAndSpot) {
    const list = [...bySpot.values()].sort(compareCoverCandidates);
    const maxProb = list[0].coverProb;
    // Keep only spots that achieve the optimal drop probability for this exact target subset
    const equalBest = list.filter((c) => Math.abs(c.coverProb - maxProb) <= PROB_EPS);
    optionsByMask.set(mask, equalBest);
    bestByMask.push(equalBest[0]);
  }

  // Inclusion-maximal coverage subsets strictly dominate subsets on both stop count and ranking rules.
  const candidates = bestByMask
    .filter(
      (a) =>
        !bestByMask.some(
          (b) => b.mask !== a.mask && (a.mask & b.mask) === a.mask,
        ),
    )
    .sort(compareCoverCandidates);

  return { candidates, optionsByMask };
}

/**
 * Given the winning target-subset masks, picks one equivalent-rate spot per stop
 * to minimize the number of distinct physical Energy Alluvium spots the player
 * needs to visit (allowing "same spot, swap pre-engrave lock"), breaking ties by
 * total raw compatibility, bonus score, bonus count, and catalog order.
 */
function consolidateRouteSpots(
  chosen: readonly CoverCandidate[],
  optionsByMask: ReadonlyMap<bigint, readonly CoverCandidate[]>,
): CoverCandidate[] {
  const stopCount = chosen.length;
  if (stopCount <= 1) return [...chosen];

  const optsPerStop: (readonly CoverCandidate[])[] = chosen.map(
    (c) => optionsByMask.get(c.mask) ?? [c],
  );

  // Build spot -> bitmask of stops it can serve at the exact same optimal drop rate
  const spotMeta = new Map<
    string,
    { id: string; coverMask: bigint; order: number }
  >();
  for (let si = 0; si < stopCount; si++) {
    const bit = 1n << BigInt(si);
    for (const opt of optsPerStop[si]) {
      const entry = spotMeta.get(opt.spot.id);
      if (entry) {
        entry.coverMask |= bit;
      } else {
        spotMeta.set(opt.spot.id, {
          id: opt.spot.id,
          coverMask: bit,
          order: opt.spotOrder,
        });
      }
    }
  }

  const allSpots = [...spotMeta.values()].sort(
    (a, b) => popcountBigInt(b.coverMask) - popcountBigInt(a.coverMask) || a.order - b.order,
  );
  const fullStopMask = (1n << BigInt(stopCount)) - 1n;

  const evaluateSpotSet = (spotIds: ReadonlySet<string>): CoverCandidate[] =>
    optsPerStop.map((opts) => opts.find((o) => spotIds.has(o.spot.id))!);

  const compareAssignments = (
    a: readonly CoverCandidate[],
    b: readonly CoverCandidate[],
  ): number => {
    let aRaw = 0;
    let bRaw = 0;
    let aBonus = 0;
    let bBonus = 0;
    let aLen = 0;
    let bLen = 0;
    let aOrd = 0;
    let bOrd = 0;
    for (let i = 0; i < a.length; i++) {
      aRaw += a[i].rawCompatCount;
      bRaw += b[i].rawCompatCount;
      aBonus += a[i].bonusScore;
      bBonus += b[i].bonusScore;
      aLen += a[i].bonusLen;
      bLen += b[i].bonusLen;
      aOrd += a[i].spotOrder;
      bOrd += b[i].spotOrder;
    }
    return (
      bRaw - aRaw ||
      bBonus - aBonus ||
      bLen - aLen ||
      aOrd - bOrd
    );
  };

  // Iterative deepening over number of distinct spots (bounded by <= 14 spots in game)
  const picked = new Set<string>();
  let bestAssignment: CoverCandidate[] | null = null;
  const maxSpots = Math.min(stopCount, allSpots.length);

  const search = (uncovered: bigint, startIdx: number, budget: number) => {
    if (uncovered === 0n) {
      const assignment = evaluateSpotSet(picked);
      if (
        bestAssignment === null ||
        compareAssignments(assignment, bestAssignment) < 0
      ) {
        bestAssignment = assignment;
      }
      return;
    }
    if (budget === 0) return;

    // Lower bound: remaining spots with largest gain must cover uncovered bits
    const needed = popcountBigInt(uncovered);
    let maxGain = 0;
    for (let i = startIdx; i < allSpots.length; i++) {
      const g = popcountBigInt(allSpots[i].coverMask & uncovered);
      if (g > maxGain) maxGain = g;
    }
    if (maxGain * budget < needed) return;

    for (let i = startIdx; i < allSpots.length; i++) {
      const sp = allSpots[i];
      const res = sp.coverMask & uncovered;
      if (res === 0n) continue;
      picked.add(sp.id);
      search(uncovered & ~res, i + 1, budget - 1);
      picked.delete(sp.id);
    }
  };

  for (let k = 1; k <= maxSpots; k++) {
    search(fullStopMask, 0, k);
    if (bestAssignment !== null) return bestAssignment;
  }
  return [...chosen];
}

function extractForcedCandidates(
  candidates: readonly CoverCandidate[],
  weaponCount: number,
  fullMask: bigint,
): {
  forcedCandidates: CoverCandidate[];
  forcedMask: bigint;
  coversByBit: number[][];
} {
  const coversByBit: number[][] = Array.from({ length: weaponCount }, () => []);
  for (let ci = 0; ci < candidates.length; ci++) {
    const mask = candidates[ci].mask;
    for (let bit = 0; bit < weaponCount; bit++) {
      if ((mask & (1n << BigInt(bit))) !== 0n) {
        coversByBit[bit].push(ci);
      }
    }
  }

  const forcedSet = new Set<number>();
  let forcedMask = 0n;
  for (let bit = 0; bit < weaponCount; bit++) {
    if ((fullMask & (1n << BigInt(bit))) === 0n) continue;
    if (coversByBit[bit].length === 1) {
      const ci = coversByBit[bit][0];
      if (!forcedSet.has(ci)) {
        forcedSet.add(ci);
        forcedMask |= candidates[ci].mask;
      }
    }
  }

  return {
    forcedCandidates: [...forcedSet].map((ci) => candidates[ci]),
    forcedMask,
    coversByBit,
  };
}

function findGreedyCover(
  candidates: readonly CoverCandidate[],
  initialUncovered: bigint,
): CoverCandidate[] {
  const out: CoverCandidate[] = [];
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
    out.push(bestCand);
    rem &= ~bestCand.mask;
  }
  return out;
}

function computeCoverLowerBound(
  candidates: readonly CoverCandidate[],
  uncovered: bigint,
): number {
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
}

/**
 * Memoized IDA* exact minimum set-cover solver with tie-breaking on spot/plan quality.
 */
class MinimumCoverSolver {
  private readonly infeasibleBudget = new Map<bigint, number>();
  private totalNodes = 0;
  private tieNodes = 0;
  private bestAtLimit: CoverCandidate[] | null = null;
  private readonly chosen: CoverCandidate[] = [];

  constructor(
    private readonly candidates: readonly CoverCandidate[],
    private readonly activeBits: readonly number[],
    private readonly coversByBit: readonly (readonly number[])[],
  ) {}

  solve(
    initialUncovered: bigint,
    greedyExtra: readonly CoverCandidate[],
  ): CoverCandidate[] {
    const startLimit = Math.max(
      1,
      computeCoverLowerBound(this.candidates, initialUncovered),
    );
    const maxLimit = greedyExtra.length;

    for (let limit = startLimit; limit <= maxLimit; limit++) {
      this.bestAtLimit = limit === maxLimit ? [...greedyExtra] : null;
      this.tieNodes = 0;
      this.chosen.length = 0;
      this.dfs(initialUncovered, limit);
      if (this.bestAtLimit !== null) return this.bestAtLimit;
      if (this.totalNodes >= MAX_SEARCH_NODES) return [...greedyExtra];
    }
    return [...greedyExtra];
  }

  private pickPivotCandidates(uncovered: bigint): readonly number[] | null {
    let pivotCandidates: readonly number[] | null = null;
    let pivotCount = Number.POSITIVE_INFINITY;
    for (const bit of this.activeBits) {
      if ((uncovered & (1n << BigInt(bit))) === 0n) continue;
      const cov = this.coversByBit[bit];
      if (cov.length < pivotCount) {
        pivotCount = cov.length;
        pivotCandidates = cov;
        if (pivotCount <= 1) break;
      }
    }
    return pivotCandidates && pivotCount > 0 ? pivotCandidates : null;
  }

  private dfs(uncovered: bigint, budget: number): boolean {
    if (this.bestAtLimit !== null && this.tieNodes >= MAX_TIE_BREAK_NODES) {
      return false;
    }
    if (this.bestAtLimit === null && this.totalNodes >= MAX_SEARCH_NODES) {
      return false;
    }
    this.totalNodes++;
    if (this.bestAtLimit !== null) this.tieNodes++;

    if (uncovered === 0n) {
      if (
        this.bestAtLimit === null ||
        compareCoverSolutions(this.chosen, this.bestAtLimit) < 0
      ) {
        this.bestAtLimit = [...this.chosen];
      }
      return true;
    }
    if (budget === 0) return false;

    const knownInfeasible = this.infeasibleBudget.get(uncovered);
    if (knownInfeasible !== undefined && budget <= knownInfeasible) {
      return false;
    }

    if (computeCoverLowerBound(this.candidates, uncovered) > budget) {
      if (knownInfeasible === undefined || budget > knownInfeasible) {
        this.infeasibleBudget.set(uncovered, budget);
      }
      return false;
    }

    const pivotCandidates = this.pickPivotCandidates(uncovered);
    if (!pivotCandidates) return false;

    const ordered =
      pivotCandidates.length <= 1
        ? pivotCandidates
        : [...pivotCandidates].sort((aIdx, bIdx) => {
            const gainDiff =
              popcountBigInt(this.candidates[bIdx].mask & uncovered) -
              popcountBigInt(this.candidates[aIdx].mask & uncovered);
            return gainDiff !== 0
              ? gainDiff
              : compareCoverCandidates(this.candidates[aIdx], this.candidates[bIdx]);
          });

    let foundHere = false;
    const triedMasks: bigint[] = [];
    for (const ci of ordered) {
      const cand = this.candidates[ci];
      const resMask = cand.mask & uncovered;
      if (resMask === 0n) continue;
      if (
        this.bestAtLimit === null &&
        triedMasks.some((m) => (resMask & m) === resMask)
      ) {
        continue;
      }
      triedMasks.push(resMask);
      this.chosen.push(cand);
      if (this.dfs(uncovered & ~resMask, budget - 1)) {
        foundHere = true;
      }
      this.chosen.pop();
    }

    if (!foundHere && this.bestAtLimit === null && this.totalNodes < MAX_SEARCH_NODES) {
      if (knownInfeasible === undefined || budget > knownInfeasible) {
        this.infeasibleBudget.set(uncovered, budget);
      }
    }
    return foundHere;
  }
}

/**
 * Computes an exact minimum-stop farming route covering all ungraduated target
 * weapons (in engrave or raw mode, optionally filtered by region), consolidates
 * equivalent spots to minimize spot hops, and attaches equal-efficiency
 * alternative spots to each stop.
 */
export function buildEssenceFarmingRoute(
  weaponIds: string[],
  graduatedWeaponIds: string[],
  options?: EssenceRouteOptions,
): EssenceFarmingRoute {
  const mode = options?.mode ?? "engrave";
  const regionFilter = options?.regionFilter ?? "all";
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
    return { stops: [], byWeaponId: {}, uncoveredTargets: [], distinctSpotCount: 0 };
  }

  const indexById = new Map<string, number>(remaining.map((id, idx) => [id, idx]));
  const targets = remaining.map((id) => catalog.weapons[id]);
  const eligibleSpots =
    regionFilter === "all"
      ? catalog.spots
      : catalog.spots.filter((s) => s.region === regionFilter);

  const { candidates, optionsByMask } = collectCoverCandidates(
    eligibleSpots,
    allWeapons,
    targets,
    remainingSet,
    indexById,
    mode,
  );
  if (candidates.length === 0) {
    return {
      stops: [],
      byWeaponId: {},
      uncoveredTargets: targets,
      distinctSpotCount: 0,
    };
  }

  let fullMask = 0n;
  for (const c of candidates) fullMask |= c.mask;

  const uncoveredTargets = targets.filter(
    (w) => (fullMask & (1n << BigInt(indexById.get(w.id)!))) === 0n,
  );

  const { forcedCandidates, forcedMask, coversByBit } = extractForcedCandidates(
    candidates,
    remaining.length,
    fullMask,
  );
  const initialUncovered = fullMask & ~forcedMask;

  let bestExtra: CoverCandidate[] = [];
  if (initialUncovered !== 0n) {
    const activeBits: number[] = [];
    for (let bit = 0; bit < remaining.length; bit++) {
      if ((initialUncovered & (1n << BigInt(bit))) !== 0n) {
        activeBits.push(bit);
      }
    }
    const greedyExtra = findGreedyCover(candidates, initialUncovered);
    const solver = new MinimumCoverSolver(candidates, activeBits, coversByBit);
    bestExtra = solver.solve(initialUncovered, greedyExtra);
  }

  const consolidated = consolidateRouteSpots(
    [...forcedCandidates, ...bestExtra],
    optionsByMask,
  ).sort(compareCoverCandidates);

  const stops: EssenceRouteStop[] = [];
  const byWeaponId: Record<string, EssenceRouteStop> = {};
  const firstStopBySpot = new Map<string, number>();

  for (let i = 0; i < consolidated.length; i++) {
    const cand = consolidated[i];
    const allOpts = optionsByMask.get(cand.mask) ?? [cand];
    const alternatives = allOpts
      .filter((o) => o.spot.id !== cand.spot.id)
      .map(toRouteOption);
    const prevStopIdx = firstStopBySpot.get(cand.spot.id);
    if (prevStopIdx === undefined) {
      firstStopBySpot.set(cand.spot.id, i);
    }
    const stop: EssenceRouteStop = {
      ...toRouteOption(cand),
      alternatives,
      sameSpotStopIndex: prevStopIdx,
    };
    stops.push(stop);
    const coveredWeapons =
      mode === "raw" ? stop.rawCompatibleTargets : stop.plan.matchedTargets;
    for (const w of coveredWeapons) {
      if (!Object.hasOwn(byWeaponId, w.id)) {
        byWeaponId[w.id] = stop;
      }
    }
  }
  return {
    stops,
    byWeaponId,
    uncoveredTargets,
    distinctSpotCount: firstStopBySpot.size,
  };
}
