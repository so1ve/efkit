import { describe, expect, it } from "vitest";
import {
  clearAllSlotOverrides,
  computeCombatPanelsSync,
  createDefaultCombatState,
  createSlotUserInput,
  getCombatCatalog,
  getCombatPresets,
  getFeaturedCombatPresets,
  interpolateGameDesc,
  lockResolvedIntoUserInput,
  resetCombatOverridesToAuto,
  resolveCueSkillIcon,
  resolveCueStatusIcon,
  resolveSquadLoadout,
  sanitizeCombatState,
  toSolverSlotInput,
} from "#lib/domains/combat";
import { ALL_OPERATOR_IDS, OPERATOR_ID } from "#lib/domains/operators/operators.gen";
import { createDefaultProfileRoster } from "#lib/domains/roster";
import { stateForPreset } from "./test-helpers";

describe("combat catalog, panels, presets, and nullable override loadout", () => {
  it("computes exact panels and gear contributions for all 36 operators", () => {
    const catalog = getCombatCatalog();
    const allIds = Object.keys(catalog.operators);
    expect(allIds.length).toBe(36);

    for (let i = 0; i < allIds.length; i += 4) {
      const chunk = [0, 1, 2, 3].map((k) =>
        toSolverSlotInput(createSlotUserInput(allIds[(i + k) % allIds.length]!)),
      );
      const res = computeCombatPanelsSync(chunk);
      expect(res.ok, res.error).toBe(true);
      expect(res.panels.length).toBe(4);
      for (const p of res.panels) {
        expect(p).toBeTruthy();
        expect(p!.panelAtk).toBeGreaterThan(400);
        expect(p!.ultChargeEff).toBeGreaterThanOrEqual(0.999);
        expect(p!.baseHp).toBeGreaterThanOrEqual(4000);
        expect(p!.hp).toBeGreaterThanOrEqual(p!.baseHp + p!.strVal * 5);
        expect(p!.equipDef).toBeGreaterThan(80);
        expect(p!.gearStatContributions.length).toBeGreaterThanOrEqual(3);
      }
    }

    const sword6 = catalog.weapons["wpn_sword_0006"]!;
    const rank4Desc = interpolateGameDesc(
      sword6.skills[2]?.rawDesc,
      sword6.skills[2]?.ranks[3],
      sword6.skills[2]?.desc,
    );
    expect(rank4Desc).toContain("25.6%");
    expect(rank4Desc).toContain("120.0%");

    const iceBase = stateForPreset("cryst_si_last_rite");
    const willArcaneEquips = [
      "item_equip_t4_suit_usp02_body_03",
      "item_equip_t4_suit_usp02_hand_04",
      "item_equip_t4_suit_usp02_edc_04",
      "item_equip_t4_suit_usp02_edc_05",
    ] as [string, string, string, string];
    const iceWillPanels = computeCombatPanelsSync(
      iceBase.squad.map((s, idx) =>
        toSolverSlotInput(idx === 3 ? { ...s, equipOverrides: willArcaneEquips } : s),
      ),
    );
    expect(iceWillPanels.panels[3]?.activeStance).toBe("阵诀 意");

    const arcaneMainPanels = computeCombatPanelsSync(
      stateForPreset("natural_arcane_main").squad.map((s) => toSolverSlotInput(s)),
    );
    expect(arcaneMainPanels.panels[0]?.activeStance).toBe("阵诀 智");

    const kayPanels = computeCombatPanelsSync(
      stateForPreset("natural_kay_jet_offmeta").squad.map((s) => toSolverSlotInput(s)),
    );
    expect(
      kayPanels.resolvedRoles.find((r) => r.operatorId === OPERATOR_ID.kay)?.resolved,
    ).toBe("sub_core");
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
      operatorName: slot0.operatorName,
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
    // User input must remain untouched!
    expect(st.squad[0].weaponOverride).toBeNull();

    const locked = lockResolvedIntoUserInput(slot0, resolved[0]);
    expect(locked.weaponOverride).toBe("wpn_sword_0006");
    expect(locked.equipOverrides).toEqual(solverChoice.equipIds);

    const cleared = clearAllSlotOverrides(locked);
    expect(cleared.weaponOverride).toBeNull();
    expect(cleared.equipOverrides).toEqual([null, null, null, null]);

    const reset = resetCombatOverridesToAuto({ ...st, squad: [locked, st.squad[1], st.squad[2], st.squad[3]] });
    expect(reset.squad[0].weaponOverride).toBeNull();

    const sanitized = sanitizeCombatState(st, roster);
    expect(sanitized.version).toBe(10);
  });

  it("resolves structured cue skill and status icons without Chinese heuristics", () => {
    const plungeIcon = resolveCueSkillIcon(OPERATOR_ID.tangtang, "plunge");
    expect(plungeIcon).toContain("down");
    const camilleHunt = resolveCueSkillIcon(OPERATOR_ID.camille, "battle", "camille_hunt", "combo_icon");
    expect(camilleHunt).toBe(getCombatCatalog().operators[OPERATOR_ID.camille].skills.combo.icon);
    expect(resolveCueStatusIcon("Fire", "burn")).toBeTruthy();
    expect(resolveCueStatusIcon("Cryst", "freeze")).toBeTruthy();
    expect(resolveCueStatusIcon("Pulse", "")).toBeTruthy();
  });
});
