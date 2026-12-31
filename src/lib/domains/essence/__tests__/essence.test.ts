import { describe, expect, it } from "vitest";
import {
  getAllEssenceWeapons,
  getEssenceCatalog,
  getEssenceTermsByType,
  getUnfarmableForesightWeapons,
  hasEssenceWeapon,
  hasUnreleasedTerm,
  sanitizeEssenceState,
} from "#lib/domains/essence/catalog";
import {
  buildEssenceFarmingRoute,
  getBestSpotForSingleWeapon,
  groupWeaponsByEssence,
  lookupWeaponsByTerms,
  recommendEssenceSpots,
} from "#lib/domains/essence/route";

describe("essence engrave enumeration & anti-dismantle lookup", () => {
  it("finds valid 3+1 pre-engrave recommendations and respects focusWeaponId", () => {
    const weapons = getAllEssenceWeapons().filter((w) => w.rarity === 6).slice(0, 4);
    const ids = weapons.map((w) => w.id);
    const recs = recommendEssenceSpots(ids, "engrave");
    expect(recs.length).toBe(getEssenceCatalog().spots.length);
    expect(recs[0].bestEngrave.hitOutcomes).toBeGreaterThan(0);
    expect(recs[0].bestEngrave.totalOutcomes).toBeGreaterThan(0);
    expect(recs[0].bestEngrave.primThree.length).toBe(3);

    const focusedId = ids[2]!;
    const focused = recommendEssenceSpots(ids, "engrave", focusedId);
    expect(focused[0].bestEngrave.matchedTargets.some((w) => w.id === focusedId)).toBe(true);
  });

  it("matches exact 3-term combinations in raw anti-dismantle lookup", () => {
    const sample = getAllEssenceWeapons()[0]!;
    const matches = lookupWeaponsByTerms(sample.terms[0], sample.terms[1], sample.terms[2]);
    expect(matches.some((w) => w.id === sample.id)).toBe(true);
    expect(lookupWeaponsByTerms("", "", "")).toEqual([]);
  });

  it("builds minimal multi-stop farming routes and excludes graduated weapons", () => {
    const ids = getAllEssenceWeapons().filter((w) => w.rarity === 6).slice(0, 5).map((w) => w.id);
    const route = buildEssenceFarmingRoute(ids, [ids[0]!]);
    expect(route.byWeaponId[ids[0]!]).toBeUndefined();
    for (const id of ids.slice(1)) {
      const single = getBestSpotForSingleWeapon(id);
      if (single) {
        expect(route.byWeaponId[id]).toBeTruthy();
      }
    }
    const clean = sanitizeEssenceState({
      selectedWeaponIds: [ids[0]!, "nonexistent_wpn"],
      graduatedWeaponIds: [ids[0]!],
      mode: "raw",
    });
    expect(clean.selectedWeaponIds).toEqual([ids[0]!]);
    expect(clean.mode).toBe("raw");
  });

  it("E-P0-1 & P2 #19: rejects prototype keys safely and deduplicates targetWeaponIds before scoring", () => {
    const validIds = getAllEssenceWeapons().filter((w) => w.rarity === 6).slice(0, 2).map((w) => w.id);

    const sanitized = sanitizeEssenceState({
      selectedWeaponIds: ["constructor", "toString", "__proto__", validIds[0]!],
      graduatedWeaponIds: ["constructor", "valueOf"],
      mode: "engrave",
    });
    expect(sanitized.selectedWeaponIds).toEqual([validIds[0]!]);
    expect(sanitized.graduatedWeaponIds).toEqual([]);

    expect(getBestSpotForSingleWeapon("constructor")).toBeNull();
    expect(() => recommendEssenceSpots(["constructor", validIds[0]!], "engrave", "constructor")).not.toThrow();
    expect(buildEssenceFarmingRoute(["constructor", "toString"], []).stops).toEqual([]);

    // Deduplication: repeating target weapons must not double matchedTargets or alter ranking
    const dedupRecs = recommendEssenceSpots(validIds, "engrave");
    const dupRecs = recommendEssenceSpots([validIds[0]!, validIds[0]!, validIds[0]!, validIds[1]!], "engrave");
    expect(dupRecs.map((r) => r.spot.id)).toEqual(dedupRecs.map((r) => r.spot.id));
    expect(dupRecs[0].bestEngrave.matchedTargets.map((w) => w.id)).toEqual(
      dedupRecs[0].bestEngrave.matchedTargets.map((w) => w.id),
    );
  });

  it("E-P1-1: exact minimum set cover finds 2-stop cover for the greedy 3-stop counterexample", () => {
    // 昔日精品, 骑士精神, 曜夜的首演, 沧溟星梦
    const counterexample = [
      "wpn_claym_0006",
      "wpn_funnel_0010",
      "wpn_lance_0014",
      "wpn_funnel_0013",
    ];
    const route = buildEssenceFarmingRoute(counterexample, []);
    expect(route.stops.length).toBe(2);
    for (const wid of counterexample) {
      expect(route.byWeaponId[wid]).toBeTruthy();
    }
  });

  it("P-P0-1: produces distinct composite spot + lock keys when two stops share the same spot", () => {
    // J.E.T. (wpn_lance_0011) + 白夜新星 (wpn_sword_0014) share the same spot with different engrave locks
    const route = buildEssenceFarmingRoute(["wpn_lance_0011", "wpn_sword_0014"], []);
    const keys = route.stops.map(
      (st) => `${st.spot.id}:${st.plan.lockKind}:${st.plan.lockTermId}:${st.plan.primThree.join(",")}`,
    );
    expect(new Set(keys).size).toBe(keys.length);
  });

  it("consolidates co-farmable stops onto the same spot, honors region/raw/priority, and keeps unreleased terms out of live lookup", () => {
    const catalog = getEssenceCatalog();
    const trioIds = ["wpn_pistol_0014", "wpn_pistol_0015", "wpn_sword_0027"];

    // 惊雷 + 辉光 share Stop 1, 赤红道标 consolidates onto the same physical spot as Stop 2
    const duoRoute = buildEssenceFarmingRoute(["wpn_pistol_0014", "wpn_pistol_0015"], []);
    expect(duoRoute.stops.length).toBe(1);
    expect(duoRoute.stops[0]!.alternatives.length).toBeGreaterThanOrEqual(4);
    expect(duoRoute.byWeaponId["wpn_pistol_0014"]).toBeTruthy();
    expect(duoRoute.byWeaponId["wpn_pistol_0015"]).toBeTruthy();

    const fullRoute = buildEssenceFarmingRoute(trioIds, []);
    expect(fullRoute.stops.length).toBe(2);
    expect(fullRoute.distinctSpotCount).toBe(1);
    expect(fullRoute.uncoveredTargets).toEqual([]);
    expect(fullRoute.stops[0]!.plan.matchedTargets.map((w) => w.id)).toEqual([
      "wpn_pistol_0014",
      "wpn_pistol_0015",
    ]);
    expect(fullRoute.stops[1]!.plan.matchedTargets.map((w) => w.id)).toEqual(["wpn_sword_0027"]);
    expect(fullRoute.stops[1]!.spot.id).toBe(fullRoute.stops[0]!.spot.id);
    expect(fullRoute.stops[1]!.sameSpotStopIndex).toBe(0);

    // Region filter consolidates inside 武陵 and raw mode covers all 3 in 1 stop
    const wulingRoute = buildEssenceFarmingRoute(trioIds, [], { regionFilter: "武陵" });
    expect(wulingRoute.stops.length).toBe(2);
    expect(wulingRoute.distinctSpotCount).toBe(1);
    expect(wulingRoute.stops.every((s) => s.spot.region === "武陵")).toBe(true);

    const rawRoute = buildEssenceFarmingRoute(trioIds, [], { mode: "raw" });
    expect(rawRoute.stops.length).toBe(1);
    expect(rawRoute.stops[0]!.rawCompatibleTargets.length).toBe(3);
    expect(rawRoute.stops[0]!.alternatives.length).toBeGreaterThanOrEqual(1);

    for (const wid of trioIds) {
      expect(fullRoute.byWeaponId[wid]).toBeTruthy();
    }

    // Queue priority order breaks ties among equal-rate stops so drag-reordering in Step 1 takes effect.
    const nonCoFarmPair = ["wpn_pistol_0014", "wpn_sword_0027"];
    const forward = buildEssenceFarmingRoute(nonCoFarmPair, []);
    const reversed = buildEssenceFarmingRoute([...nonCoFarmPair].reverse(), []);
    expect(forward.stops.map((s) => s.plan.matchedTargets[0]!.id)).toEqual(nonCoFarmPair);
    expect(reversed.stops.map((s) => s.plan.matchedTargets[0]!.id)).toEqual(
      [...nonCoFarmPair].reverse(),
    );

    // Unfarmable foresight weapons (when present) must stay excluded from live lookup & live term pickers
    for (const w of getUnfarmableForesightWeapons()) {
      expect(hasEssenceWeapon(catalog, w.id)).toBe(false);
      expect(w.terms.length).toBe(3);
      if (hasUnreleasedTerm(w.terms)) {
        expect(w.terms.some((tid) => catalog.terms[tid]?.unreleased)).toBe(true);
      }
    }

    const liveTermsByType = getEssenceTermsByType();
    const allLiveTermIds = [
      ...liveTermsByType.prim,
      ...liveTermsByType.sec,
      ...liveTermsByType.skill,
    ].map((t) => t.id);
    expect(allLiveTermIds.some((tid) => catalog.terms[tid]?.unreleased)).toBe(false);
  });

  it("groups bonus side-drop weapons by distinct 3-term Essence with high-value groups first", () => {
    const route = buildEssenceFarmingRoute(
      ["wpn_pistol_0014", "wpn_pistol_0015", "wpn_sword_0027"],
      [],
    );
    const stop1Groups = groupWeaponsByEssence(route.stops[0]!.plan.bonusWeapons);
    const stop2Groups = groupWeaponsByEssence(route.stops[1]!.plan.bonusWeapons);

    // Every bonus weapon appears in exactly one group matching its exact 3 terms
    for (const [bonusWeapons, groups] of [
      [route.stops[0]!.plan.bonusWeapons, stop1Groups],
      [route.stops[1]!.plan.bonusWeapons, stop2Groups],
    ] as const) {
      const flatIds = groups.flatMap((g) => g.weapons.map((w) => w.id));
      expect(flatIds.length).toBe(bonusWeapons.length);
      expect(new Set(flatIds)).toEqual(new Set(bonusWeapons.map((w) => w.id)));
      for (const g of groups) {
        for (const w of g.weapons) {
          expect(w.terms).toEqual(g.terms);
        }
      }
    }

    // Multi-weapon 6★ shared essence sorts ahead of single 5★ essence
    expect(stop1Groups.length).toBeLessThan(route.stops[0]!.plan.bonusWeapons.length);
    expect(stop1Groups[0]!.weapons.length).toBeGreaterThanOrEqual(2);
    expect(stop1Groups[0]!.weapons[0]!.rarity).toBe(6);
    expect(stop1Groups[stop1Groups.length - 1]!.weapons[0]!.rarity).toBe(5);
    expect(stop2Groups.length).toBeLessThan(route.stops[1]!.plan.bonusWeapons.length);
  });

  it("ranks spots by real hitProbPerDrop across heterogeneous term-pool denominators", () => {
    const catalog = getEssenceCatalog();
    // Find 3 weapons with distinct 3-term signatures that share the same skill term
    const bySkill = new Map<string, (typeof catalog.weapons)[string][]>();
    for (const w of getAllEssenceWeapons()) {
      const list = bySkill.get(w.terms[2]) ?? [];
      if (!list.some((x) => x.terms.join("+") === w.terms.join("+"))) {
        list.push(w);
        bySkill.set(w.terms[2], list);
      }
    }
    const group = [...bySkill.values()].find((list) => {
      if (list.length < 3) return false;
      const prims = new Set(list.slice(0, 3).map((w) => w.terms[0]));
      const secs = new Set(list.slice(0, 3).map((w) => w.terms[1]));
      return prims.size <= 3 && secs.size === 3;
    });
    expect(group).toBeDefined();
    const [w1, w2, w3] = group!.slice(0, 3);
    const sharedSkill = w1.terms[2];
    const basePrims = [...new Set([w1.terms[0], w2.terms[0], w3.terms[0]])];
    const allPrimTerms = catalog.spots[0]!.primTerms;
    while (basePrims.length < 3) {
      const next = allPrimTerms.find((p) => !basePrims.includes(p))!;
      basePrims.push(next);
    }
    const fillerSec = (needed: number, seed: string[], exclude: readonly string[] = []) => {
      const out = [...new Set(seed)];
      for (const s of Object.keys(catalog.terms)) {
        if (out.length >= needed) break;
        if (catalog.terms[s]!.termType === 1 && !out.includes(s) && !exclude.includes(s)) {
          out.push(s);
        }
      }
      let idx = 0;
      while (out.length < needed) {
        out.push(`synthetic_sec_${idx++}`);
      }
      return out;
    };
    const fillerSkill = (needed: number, seed: string[]) => {
      const out = [...new Set(seed)];
      for (const s of Object.keys(catalog.terms)) {
        if (out.length >= needed) break;
        if (catalog.terms[s]!.termType === 2 && !out.includes(s)) out.push(s);
      }
      let idx = 0;
      while (out.length < needed) {
        out.push(`synthetic_skill_${idx++}`);
      }
      return out;
    };

    const origSpots = catalog.spots;
    try {
      // Spot Wide: covers all 3 weapons, but has 10 secTerms => locking sharedSkill yields 3/(3*10) = 3/30 = 10.0%
      // Spot Narrow: covers only w1 + w2, with 6 secTerms => locking sharedSkill yields 2/(3*6) = 2/18 = 11.11%
      catalog.spots = [
        {
          id: "spot_wide",
          shortName: "宽池点位",
          fullName: "重度能量淤积点 宽池点位",
          region: "白垩洲",
          stamina: 80,
          ticketName: origSpots[0]!.ticketName,
          ticketIcon: origSpots[0]!.ticketIcon,
          primTerms: [...basePrims],
          secTerms: fillerSec(10, [w1.terms[1], w2.terms[1], w3.terms[1]]),
          skillTerms: fillerSkill(10, [sharedSkill]),
        },
        {
          id: "spot_narrow",
          shortName: "窄池点位",
          fullName: "重度能量淤积点 窄池点位",
          region: "白垩洲",
          stamina: 80,
          ticketName: origSpots[0]!.ticketName,
          ticketIcon: origSpots[0]!.ticketIcon,
          primTerms: [...basePrims],
          secTerms: fillerSec(6, [w1.terms[1], w2.terms[1]], [w3.terms[1]]),
          skillTerms: fillerSkill(10, [sharedSkill]),
        },
      ];
      const narrowSpot = catalog.spots[1]!;
      expect(narrowSpot.secTerms).not.toContain(w3.terms[1]);

      const recs = recommendEssenceSpots([w1.id, w2.id, w3.id], "engrave");
      expect(recs[0]!.spot.id).toBe("spot_narrow");
      expect(recs[0]!.bestEngrave.hitOutcomes).toBe(2);
      expect(recs[0]!.bestEngrave.totalOutcomes).toBe(18);
      expect(recs[0]!.bestEngrave.hitProbPerDrop).toBeCloseTo(2 / 18, 6);
      expect(recs[1]!.spot.id).toBe("spot_wide");
      expect(recs[1]!.bestEngrave.hitOutcomes).toBe(3);
      expect(recs[1]!.bestEngrave.totalOutcomes).toBe(30);
      expect(recs[1]!.bestEngrave.hitProbPerDrop).toBeCloseTo(3 / 30, 6);

      // For w1 + w2 only, both spots cover the same mask, and Narrow (2/18) must strictly beat Wide (2/30)
      const route = buildEssenceFarmingRoute([w1.id, w2.id], []);
      expect(route.stops).toHaveLength(1);
      expect(route.stops[0]!.spot.id).toBe("spot_narrow");
      expect(route.stops[0]!.alternatives).toHaveLength(0);
      expect(route.stops[0]!.plan.totalOutcomes).toBe(18);
      expect(route.stops[0]!.rawTotalOutcomes).toBe(
        narrowSpot.primTerms.length *
          narrowSpot.secTerms.length *
          narrowSpot.skillTerms.length,
      );
    } finally {
      catalog.spots = origSpots;
    }
  });
});
