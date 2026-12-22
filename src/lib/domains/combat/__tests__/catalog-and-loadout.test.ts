import { describe, expect, it } from "vitest";
import {
  getCombatCatalog,
  interpolateGameDesc,
  resolveCueSkillIcon,
} from "#lib/domains/combat/catalog";
import {
  clearAllSlotOverrides,
  createSlotUserInput,
  decomposeWeaponRanks,
  lockResolvedIntoUserInput,
  resolveSquadLoadout,
  weaponRanksForEssencePreset,
  weaponRanksForPotential,
} from "#lib/domains/combat/loadout";
import {
  getCombatPresets,
  getFeaturedCombatPresets,
} from "#lib/domains/combat/presets";
import {
  createDefaultCombatState,
  resetCombatOverridesToAuto,
  sanitizeCombatState,
} from "#lib/domains/combat/state";
import { resolveCueStatusIcon } from "#lib/domains/combat/status-icons";
import { ALL_OPERATOR_IDS, OPERATOR_ID, OPERATOR_META } from "#lib/domains/operators/operators.gen";
import { createDefaultProfileRoster } from "#lib/domains/roster/profile";

describe("combat catalog, presets, nullable override loadout, and structured icons", () => {
  it("loads all 36 operators and interpolates ranked weapon skill descriptions", () => {
    const catalog = getCombatCatalog();
    expect(Object.keys(catalog.operators).length).toBe(36);
    expect(Object.keys(catalog.weapons).length).toBeGreaterThan(30);
    expect(Object.keys(catalog.suits).length).toBeGreaterThan(5);

    const sword6 = catalog.weapons["wpn_sword_0006"]!;
    const rank4Desc = interpolateGameDesc(
      sword6.skills[2]?.rawDesc,
      sword6.skills[2]?.ranks[3],
      sword6.skills[2]?.desc,
    );
    expect(rank4Desc).toContain("25.6%");
    expect(rank4Desc).toContain("120.0%");
  });

  it("verifies preset coverage across all 36 operators and deduplicates featured archetypes", () => {
    const presets = getCombatPresets();
    const featured = getFeaturedCombatPresets();
    expect(presets.length).toBe(38);
    expect(featured.length).toBeGreaterThanOrEqual(8);
    expect(featured.length).toBeLessThan(presets.length);

    const featuredKeys = new Set<string>();
    for (const fp of featured) {
      expect(featuredKeys.has(fp.archetypeKey)).toBe(false);
      featuredKeys.add(fp.archetypeKey);
    }

    const coveredIds = new Set<string>();
    for (const p of presets) {
      expect(p.members.length).toBe(4);
      for (const m of p.members) {
        expect(m.portrait.length).toBeGreaterThan(0);
        expect(m.weaponIcon.length).toBeGreaterThan(0);
        coveredIds.add(m.operatorId);
      }
    }
    expect(coveredIds.size).toBe(ALL_OPERATOR_IDS.length);
  });

  it("enforces one-way Nullable Overrides without mutating user input", () => {
    const roster = createDefaultProfileRoster("maxed");
    const st = createDefaultCombatState(roster);
    const slot0 = st.squad[0];
    expect(slot0.weaponOverride).toBeNull();
    expect(slot0.suitOverride).toBeNull();
    expect(slot0.equipOverrides).toEqual([null, null, null, null]);

    const solverChoice = {
      slot: 0,
      operatorId: slot0.operatorId,
      operatorName: OPERATOR_META[slot0.operatorId].name,
      weaponId: "wpn_sword_0006",
      equipIds: [
        "item_equip_t4_suit_atk02_body_01",
        "item_equip_t4_suit_atk02_hand_01",
        "item_equip_t4_suit_atk02_edc_01",
        "item_equip_t4_suit_attri01_edc_01",
      ] as [string, string, string, string],
      changedWeapon: true,
      changedEquips: true,
    };

    const resolved = resolveSquadLoadout(st.squad, [solverChoice]);
    expect(resolved[0].weaponId).toBe("wpn_sword_0006");
    expect(resolved[0].weaponSource).toBe("auto");
    expect(resolved[0].equipSources).toEqual(["auto", "auto", "auto", "auto"]);
    expect(st.squad[0].weaponOverride).toBeNull();

    const locked = lockResolvedIntoUserInput(slot0, resolved[0]);
    expect(locked.weaponOverride).toBe("wpn_sword_0006");
    expect(locked.equipOverrides).toEqual(solverChoice.equipIds);

    const cleared = clearAllSlotOverrides(locked);
    expect(cleared.weaponOverride).toBeNull();
    expect(cleared.equipOverrides).toEqual([null, null, null, null]);

    const reset = resetCombatOverridesToAuto({
      ...st,
      squad: [locked, st.squad[1], st.squad[2], st.squad[3]],
    });
    expect(reset.squad[0].weaponOverride).toBeNull();

    const sanitized = sanitizeCombatState(st, roster);
    expect(sanitized.version).toBe(10);

    const freshSlot = createSlotUserInput(OPERATOR_ID.si);
    expect(freshSlot.operatorId).toBe(OPERATOR_ID.si);
  });

  it("decomposes and updates weapon potential & essence rank tuples accurately", () => {
    expect(decomposeWeaponRanks([9, 9, 4])).toEqual({
      potential: 0,
      essencePreset: "flawless",
      ess3: 3,
      ranks: [9, 9, 4],
    });
    expect(decomposeWeaponRanks([9, 9, 9])).toEqual({
      potential: 5,
      essencePreset: "flawless",
      ess3: 3,
      ranks: [9, 9, 9],
    });
    expect(weaponRanksForPotential(3, [6, 6, 2])).toEqual([6, 6, 5]);
    expect(weaponRanksForEssencePreset("none", 2)).toEqual([4, 4, 3]);
  });

  it("resolves structured cue skill and status icons without Chinese heuristics", () => {
    const plungeIcon = resolveCueSkillIcon(OPERATOR_ID.tangtang, "plunge");
    expect(plungeIcon).toContain("down");
    const camilleHunt = resolveCueSkillIcon(
      OPERATOR_ID.camille,
      "battle",
      "camille_hunt",
      "combo_icon",
    );
    expect(camilleHunt).toBe(getCombatCatalog().operators[OPERATOR_ID.camille].skills.combo.icon);
    expect(resolveCueStatusIcon("Fire", "burn")).toBeTruthy();
    expect(resolveCueStatusIcon("Cryst", "freeze")).toBeTruthy();
    expect(resolveCueStatusIcon("Pulse", "")).toBeTruthy();
  });
});
