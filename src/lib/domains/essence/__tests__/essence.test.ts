import { describe, expect, it } from "vitest";
import {
  getAllEssenceWeapons,
  getEssenceCatalog,
  sanitizeEssenceState,
} from "#lib/domains/essence/catalog";
import {
  buildEssenceFarmingRoute,
  getBestSpotForSingleWeapon,
  lookupWeaponsByTerms,
  prioritizeSpotCoverage,
  recommendEssenceSpots,
} from "#lib/domains/essence/route";

describe("essence engrave enumeration & anti-dismantle lookup", () => {
  it("finds valid 3+1 pre-engrave recommendations and respects focusWeaponId", () => {
    const weapons = getAllEssenceWeapons().filter((w) => w.rarity === 6).slice(0, 4);
    const ids = weapons.map((w) => w.id);
    const recs = recommendEssenceSpots(ids, "engrave");
    expect(recs.length).toBe(getEssenceCatalog().spots.length);
    expect(recs[0].bestEngrave.hitOutcomesOutOf24).toBeGreaterThan(0);
    expect(recs[0].bestEngrave.primThree.length).toBe(3);

    const focusedId = ids[2]!;
    const focused = recommendEssenceSpots(ids, "engrave", focusedId);
    expect(focused[0].bestEngrave.matchedTargets.some((w) => w.id === focusedId)).toBe(true);

    const prioritized = prioritizeSpotCoverage(recs, "engrave");
    expect(prioritized.length).toBe(recs.length);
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
});
