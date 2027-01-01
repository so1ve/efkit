import { describe, expect, it } from "vitest";
import {
  getCombatCatalog,
  interpolateGameDesc,
  resolveCueSkillIcon,
} from "#lib/domains/combat/catalog";
import {
  clearAllSlotOverrides,
  createSlotUserInput,
  lockResolvedIntoUserInput,
  resolveSquadLoadout,
} from "#lib/domains/combat/loadout";
import {
  getCombatPresets,
  getFeaturedCombatPresets,
} from "#lib/domains/combat/presets";
import {
  buildCombatReplayRequest,
  buildCombatSolveQuery,
  createDefaultCombatState,
  resetCombatOverridesToAuto,
  resolveTargetForEnemy,
  sanitizeCombatState,
} from "#lib/domains/combat/state";
import {
  ALL_OPERATOR_IDS,
  OPERATOR_ID,
  OPERATOR_META,
} from "#lib/domains/operators/operators.gen";
import {
  decomposeWeaponRanks,
  isWeaponEssenceFlawless,
  weaponRanksForEssencePreset,
  weaponRanksForPotential,
} from "#lib/domains/operators/progression";
import {
  createDefaultProfileRoster,
  projectProfileToCombatRoster,
} from "#lib/domains/roster/profile";
import { createDefaultWeaponProgressMap } from "#lib/domains/roster/weapons";

describe("combat catalog, presets, nullable override loadout, and structured icons", () => {
  it("loads all catalog operators and interpolates ranked weapon skill descriptions", () => {
    const catalog = getCombatCatalog();
    expect(Object.keys(catalog.operators).length).toBe(ALL_OPERATOR_IDS.length);
    expect(Object.keys(catalog.weapons).length).toBeGreaterThan(0);
    expect(Object.keys(catalog.suits).length).toBeGreaterThan(0);

    const sword6 = catalog.weapons["wpn_sword_0006"]!;
    const rank4Desc = interpolateGameDesc(
      sword6.skills[2]?.rawDesc,
      sword6.skills[2]?.ranks[3],
    );
    expect(rank4Desc).toContain("25.6%");
    expect(rank4Desc).toContain("120.0%");
  });

  it("verifies preset coverage across all operators, deduplicates featured archetypes, and keeps 4-char abbreviations aligned with slot order", () => {
    const presets = getCombatPresets();
    const featured = getFeaturedCombatPresets();
    expect(presets.length).toBeGreaterThan(0);
    expect(featured.length).toBeGreaterThan(0);
    expect(featured.length).toBeLessThan(presets.length);

    const featuredKeys = new Set<string>();
    for (const fp of featured) {
      expect(featuredKeys.has(fp.archetypeKey)).toBe(false);
      featuredKeys.add(fp.archetypeKey);
    }

    const nicknameShorthand: Partial<Record<string, string>> = {
      da_pan: "潘",
      ardelia: "羊",
      kay: "刻",
    };

    const coveredIds = new Set<string>();
    for (const p of presets) {
      expect(p.members.length).toBe(4);
      for (const m of p.members) {
        expect(m.portrait.length).toBeGreaterThan(0);
        expect(m.weaponIcon.length).toBeGreaterThan(0);
        coveredIds.add(m.operatorId);
      }
      for (const label of [p.name, p.shortName]) {
        if (/^[\u4e00-\u9fff]{4}$/.test(label)) {
          for (let i = 0; i < 4; i++) {
            const member = p.members[i]!;
            const expectedChar =
              nicknameShorthand[member.slug] ?? OPERATOR_META[member.operatorId].name[0];
            expect(
              label[i],
              `${p.id} "${label}" char[${i}]='${label[i]}' should match slot ${i} (${member.slug})`,
            ).toBe(expectedChar);
          }
        }
      }
    }
    expect(coveredIds.size).toBe(ALL_OPERATOR_IDS.length);
  });

  it("migrates, sanitizes and preserves scene conditions (including pickupFootworkMs) across enemy changes", () => {
    const initial = createDefaultCombatState();
    const off = {
      enemyAttacks: false, enableFinisher: false, targetBelowHalfHp: false,
      allowTargetKill: false, assumeOverheal: false, pickupFootworkMs: 1100,
    };
    expect(initial.target.conditions).toEqual(off);
    const legacy = { ...initial, target: { enemyId: initial.target.enemyId, level: 75 } };
    const restored = sanitizeCombatState(JSON.parse(JSON.stringify(legacy)));
    expect(restored.target.level).toBe(75);
    expect(restored.target.conditions).toEqual(off);

    const flags = {
      enemyAttacks: true, enableFinisher: true, targetBelowHalfHp: true,
      allowTargetKill: true, assumeOverheal: true, pickupFootworkMs: 750,
    };
    restored.target.conditions = flags;
    const saved = sanitizeCombatState(JSON.parse(JSON.stringify(restored)));
    const enemy = getCombatCatalog().enemies.find((e) => e.id !== saved.target.enemyId)!;
    const next = resolveTargetForEnemy(enemy.id, saved.target);
    expect(next.enemyId).toBe(enemy.id);
    expect(next.conditions).toEqual(flags);
    expect(next.conditions).not.toBe(saved.target.conditions);
    expect(sanitizeCombatState({
      ...saved,
      target: { ...next, conditions: { enemyAttacks: "false", enableFinisher: 1, assumeOverheal: true, unknown: true } },
    }).target.conditions).toEqual({ ...off, assumeOverheal: true });
  });

  it("defaults, sanitizes, and routes hotBurstSeconds independently from timedSeconds", () => {
    const initial = createDefaultCombatState();
    expect(initial.hotBurstSeconds).toBe(20);
    expect(initial.timedSeconds).toBe(45);

    const legacyV10 = JSON.parse(JSON.stringify(initial)) as Record<string, unknown>;
    delete legacyV10.hotBurstSeconds;
    const restored = sanitizeCombatState(legacyV10);
    expect(restored.hotBurstSeconds).toBe(20);
    expect(sanitizeCombatState({ ...initial, hotBurstSeconds: 1 }).hotBurstSeconds).toBe(3);
    expect(sanitizeCombatState({ ...initial, hotBurstSeconds: 999 }).hotBurstSeconds).toBe(300);

    const hotState = { ...initial, scenario: "hot_burst" as const, hotBurstSeconds: 15, timedSeconds: 45 };
    expect(buildCombatSolveQuery(hotState).teams[0]?.timedSeconds).toBe(15);
    expect(
      buildCombatReplayRequest(hotState, {
        squad: resolveSquadLoadout(hotState.squad, null),
        program: [],
      }).timedSeconds,
    ).toBe(15);

    const timedState = { ...hotState, scenario: "timed" as const };
    expect(buildCombatSolveQuery(timedState).teams[0]?.timedSeconds).toBe(45);
  });

  it("enforces one-way Nullable Overrides without mutating user input", () => {
    const roster = projectProfileToCombatRoster(
      createDefaultProfileRoster("maxed"),
      createDefaultWeaponProgressMap("maxed"),
    );
    const st = createDefaultCombatState(roster);
    const slot0 = st.squad[0];
    expect(slot0.weaponOverride).toBeNull();
    expect(slot0.suitOverride).toBeNull();
    expect(slot0.equipOverrides).toEqual([null, null, null, null]);

    const solverChoice = {
      slot: 0,
      operatorId: slot0.operatorId,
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

    const resetFullAuto = resetCombatOverridesToAuto({
      ...st,
      gearScope: "weapons_and_equips",
      squad: [locked, st.squad[1], st.squad[2], st.squad[3]],
    });
    expect(resetFullAuto.squad[0].weaponOverride).toBeNull();
    expect(resetFullAuto.squad[0].equipOverrides).toEqual([null, null, null, null]);

    const resetKeepWeapons = resetCombatOverridesToAuto({
      ...st,
      gearScope: "keep_weapons",
      squad: [locked, st.squad[1], st.squad[2], st.squad[3]],
    });
    expect(resetKeepWeapons.squad[0].weaponOverride).toBe("wpn_sword_0006");
    expect(resetKeepWeapons.squad[0].equipOverrides).toEqual([null, null, null, null]);

    const sanitized = sanitizeCombatState(st, roster);
    expect(sanitized.version).toBe(11);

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

    // 2-skill 3-star weapons store passive rank at index 1 (matching Rust stats.rs)
    expect(decomposeWeaponRanks([9, 4, 1], 2)).toEqual({
      potential: 0,
      essencePreset: "flawless",
      ess3: 3,
      ranks: [9, 4, 1],
    });
    expect(decomposeWeaponRanks([9, 9, 1], 2)).toEqual({
      potential: 5,
      essencePreset: "flawless",
      ess3: 3,
      ranks: [9, 9, 1],
    });
    expect(weaponRanksForPotential(3, [6, 2, 1], 2)).toEqual([6, 5, 1]);
    expect(weaponRanksForEssencePreset("none", 2, 2)).toEqual([4, 3, 1]);
    expect(isWeaponEssenceFlawless([9, 4, 1], 2)).toBe(true);
    expect(isWeaponEssenceFlawless([4, 1, 1], 2)).toBe(false);
  });

  it("resolves structured cue skill icons without Chinese heuristics", () => {
    const plungeIcon = resolveCueSkillIcon(OPERATOR_ID.tangtang, "plunge");
    expect(plungeIcon).toContain("down");
    const camilleHunt = resolveCueSkillIcon(
      OPERATOR_ID.camille,
      "battle",
      "camille_hunt",
      "combo",
    );
    expect(camilleHunt).toBe(getCombatCatalog().operators[OPERATOR_ID.camille].skills.combo.icon);
  });
});
