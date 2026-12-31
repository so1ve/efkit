import { describe, expect, it } from "vitest";
import { interpolateGameDesc } from "#lib/domains/combat/catalog";
import { ensureCombatPresets, getCombatPresets } from "#lib/domains/combat/presets";
import { OPERATOR_ID, type OperatorId } from "#lib/domains/operators/operators.gen";
import {
  rankStandard6StarOperators,
  rankStandard6StarWeapons,
} from "#lib/domains/roster/standard-selector";
import {
  ensureWeaponsMeta,
  getAllWeaponsMeta,
  getOperatorWeaponPrefs,
} from "#lib/domains/weapons/catalog";

describe("standard 6-star selector & catalog bb expression precedence", () => {
  it("prioritizes unowned standard 6-star operators that complete 3/4 meta squads", async () => {
    await ensureCombatPresets();
    const presets = getCombatPresets();
    const lastRitePreset = presets.find((p) =>
      p.members.some((m) => m.operatorId === OPERATOR_ID.last_rite),
    )!;
    expect(lastRitePreset).toBeDefined();

    // Own the other 3 members of Last Rite's preset, plus own Ardelia/Ember/Lifeng/Pogranichnik
    const roster: Record<string, { owned: true; elite: 4; level: 90; potential: 0 }> = {
      [OPERATOR_ID.ardelia]: { owned: true, elite: 4, level: 90, potential: 0 },
      [OPERATOR_ID.ember]: { owned: true, elite: 4, level: 90, potential: 0 },
      [OPERATOR_ID.lifeng]: { owned: true, elite: 4, level: 90, potential: 0 },
      [OPERATOR_ID.pogranichnik]: { owned: true, elite: 4, level: 90, potential: 0 },
    };
    for (const m of lastRitePreset.members) {
      if (m.operatorId !== OPERATOR_ID.last_rite) {
        roster[m.operatorId] = { owned: true, elite: 4, level: 90, potential: 0 };
      }
    }

    const recs = rankStandard6StarOperators(roster as never, presets);
    expect(recs).toHaveLength(5);
    expect(recs[0].operatorId).toBe(OPERATOR_ID.last_rite);
    expect(recs[0].owned).toBe(false);
    expect(recs[0].unlockablePresets.some((p) => p.id === lastRitePreset.id)).toBe(true);
  });

  it("ranks unowned standard 6-star signature weapons for owned operators first", async () => {
    await Promise.all([ensureCombatPresets(), ensureWeaponsMeta()]);
    const presets = getCombatPresets();
    const allWeapons = getAllWeaponsMeta();
    const recommendedByOp = new Map<OperatorId, readonly string[]>();
    const pogPrefs = getOperatorWeaponPrefs(OPERATOR_ID.pogranichnik);
    if (pogPrefs?.recommended) {
      recommendedByOp.set(OPERATOR_ID.pogranichnik, pogPrefs.recommended);
    }

    const recs = rankStandard6StarWeapons({
      roster: {
        [OPERATOR_ID.pogranichnik]: { owned: true, elite: 4, level: 90 } as never,
      },
      weapons: {},
      allWeapons,
      presets,
      recommendedByOp,
      includeEssenceSpot: false,
    });
    expect(recs.length).toBe(20);
    // Pogranichnik's standard signature weapon should rank at the very top
    expect(recs[0].weapon.signatureFor).toContain(OPERATOR_ID.pogranichnik);
    expect(recs[0].owned).toBe(false);
  });

  it("evaluates multiplication/division before addition/subtraction in interpolateGameDesc", () => {
    const out = interpolateGameDesc("伤害 {a+b*c:0%} / {x-y*2:0}", {
      a: 0.1,
      b: 0.2,
      c: 3,
      x: 10,
      y: 3,
    });
    expect(out).toBe("伤害 70% / 4");
  });
});
