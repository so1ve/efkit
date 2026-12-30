import { beforeEach, describe, expect, it } from "vitest";
import { getShipCatalog } from "#lib/domains/dijiang/catalog";
import {
  ALL_OPERATOR_IDS,
  defaultWeaponForOperator,
  OPERATOR_ID,
  OPERATOR_META,
} from "#lib/domains/operators/operators.gen";
import {
  createDefaultWeaponProgressMap,
  isWeaponOwned,
  sanitizeWeaponProgressEntry,
  type WeaponProgressEntry,
  type WeaponProgressMap,
} from "#lib/domains/roster/weapons";
import {
  createDefaultProfileRoster,
  hasPersonalRosterData,
  isLegacyUntouchedMaxedRoster,
  mergeSolverEntriesIntoProfile,
  profileRosterToSolverEntries,
  sanitizeProfileEntry,
  sanitizeProfileRoster,
} from "#lib/domains/roster/profile";
import { appHistory, type WriteReason } from "#lib/stores/history.svelte";
import { onRosterAfterWrite, rosterStore } from "#lib/stores/roster.svelte";

describe("canonical OperatorId profile roster", () => {
  beforeEach(() => {
    appHistory.clear();
  });

  it("clamps elite, level, skills, potential, equipForge, and weapon progress consistently", () => {
    const entry = sanitizeProfileEntry({
      id: OPERATOR_ID.endministrator,
      owned: true,
      elite: 1,
      level: 75, // forces elite >= 3
      potential: 9 as never,
      skills: [12, 0, 99, 5],
      equipForge: 7 as never,
    });
    expect(entry.id).toBe(OPERATOR_ID.endministrator);
    expect(entry.elite).toBe(3);
    expect(entry.level).toBe(75);
    expect(entry.potential).toBe(5);
    expect(entry.skills).toEqual([9, 1, 9, 5]);
    expect(entry.equipForge).toBe(3);

    const wpn = sanitizeWeaponProgressEntry("wpn_sword_0006", {
      breakStage: 0,
      level: 85, // forces breakStage >= 4
      ranks: [12, 0, 5],
    });
    expect(wpn.breakStage).toBe(4);
    expect(wpn.level).toBe(85);
    expect(wpn.ranks).toEqual([9, 1, 5]);
  });

  it("normalizes Chinese-name keys into canonical OperatorId keys and projects solver entries", () => {
    const fresh = createDefaultProfileRoster("fresh");
    expect(Object.keys(fresh).length).toBe(ALL_OPERATOR_IDS.length);
    expect(fresh[OPERATOR_ID.endministrator].owned).toBe(true);
    expect(fresh[OPERATOR_ID.laevatain].owned).toBe(false);

    const byNameInput = {
      [OPERATOR_META[OPERATOR_ID.laevatain].name]: {
        owned: true,
        elite: 4,
        level: 90,
        skills: [12, 12, 12, 12],
      },
    };
    const normalized = sanitizeProfileRoster(byNameInput);
    expect(normalized[OPERATOR_ID.laevatain].owned).toBe(true);
    expect(normalized[OPERATOR_ID.laevatain].level).toBe(90);

    const ship = getShipCatalog();
    const solverEntries = profileRosterToSolverEntries(normalized, ship);
    expect(solverEntries.some((e) => e.id === OPERATOR_ID.laevatain)).toBe(true);

    const merged = mergeSolverEntriesIntoProfile(fresh, [
      { id: OPERATOR_ID.laevatain, name: OPERATOR_META[OPERATOR_ID.laevatain].name, elite: 4 },
    ], ship);
    expect(merged[OPERATOR_ID.laevatain].owned).toBe(true);
    expect(merged[OPERATOR_ID.laevatain].elite).toBe(4);
  });

  it("P0-8: populates defaultWeaponForOperator on maxed roster and resolves fallback weaponIds on legacy empty weaponId entries", () => {
    const maxed = createDefaultProfileRoster("maxed");
    for (const id of ALL_OPERATOR_IDS) {
      const expectedWpn = defaultWeaponForOperator(id);
      expect(expectedWpn).not.toBe("");
      expect(maxed[id].weaponId).toBe(expectedWpn);
    }

    // Legacy saved roster where owned operators had weaponId: "" still resolves effective weaponIds in rosterStore
    const legacy = createDefaultProfileRoster("maxed");
    for (const id of ALL_OPERATOR_IDS) {
      legacy[id] = { ...legacy[id], weaponId: "" };
    }
    rosterStore.replaceRoster(legacy);
    expect(rosterStore.weaponIds.length).toBeGreaterThan(20);
    expect(rosterStore.weaponIds).toContain(defaultWeaponForOperator(OPERATOR_ID.laevatain));

    // applyMaxedAll populates canonical default weaponId on all entries
    rosterStore.applyMaxedAll();
    expect(rosterStore.roster[OPERATOR_ID.laevatain].weaponId).toBe(
      defaultWeaponForOperator(OPERATOR_ID.laevatain),
    );
  });

  it("toggles spaceship skill nodes per slot and upgrades elite/level when unlocking higher nodes", () => {
    const ship = getShipCatalog();
    const shipOp = ship.find((o) => o.skills.length >= 2)!;
    const firstSkill = shipOp.skills[0]!;
    rosterStore.applyFreshStart();
    rosterStore.updateEntry(shipOp.id, { owned: true, elite: 0, level: 1, latestSpaceshipSkillNodes: [] });

    rosterStore.toggleShipSkillNode(shipOp.id, firstSkill.skillId, shipOp);
    expect(rosterStore.roster[shipOp.id].latestSpaceshipSkillNodes).toContain(firstSkill.skillId);
    expect(rosterStore.roster[shipOp.id].elite).toBeGreaterThanOrEqual(firstSkill.unlock);

    rosterStore.toggleShipSkillNode(shipOp.id, firstSkill.skillId, shipOp);
    expect(rosterStore.roster[shipOp.id].latestSpaceshipSkillNodes).not.toContain(firstSkill.skillId);
  });

  it("preserves independent weapon progress across switches, supports appHistory undo/redo with after-write notifications, and scopes applyMaxedDijiang", () => {
    const ship = getShipCatalog();
    rosterStore.applyFreshStart();
    rosterStore.updateEntry(OPERATOR_ID.laevatain, {
      owned: true,
      elite: 3,
      level: 70,
      potential: 2,
      skills: [6, 8, 6, 8],
    });
    rosterStore.equipWeapon(OPERATOR_ID.laevatain, "wpn_sword_0006");
    rosterStore.updateWeaponProgress("wpn_sword_0006", {
      breakStage: 4,
      level: 85,
      ranks: [9, 9, 6],
    });
    rosterStore.equipWeapon(OPERATOR_ID.laevatain, "wpn_sword_0014");
    expect(rosterStore.weapons["wpn_sword_0006"]).toEqual({
      weaponId: "wpn_sword_0006",
      owned: true,
      count: 1,
      breakStage: 4,
      level: 85,
      ranks: [9, 9, 6],
    });

    const reasons: WriteReason[] = [];
    const unsubscribe = onRosterAfterWrite((reason) => reasons.push(reason));
    try {
      rosterStore.applyMaxedDijiang(ship);
      expect(rosterStore.roster[OPERATOR_ID.laevatain].elite).toBe(4);
      expect(rosterStore.roster[OPERATOR_ID.laevatain].level).toBe(80);
      expect(rosterStore.roster[OPERATOR_ID.laevatain].potential).toBe(2);
      expect(rosterStore.roster[OPERATOR_ID.laevatain].skills).toEqual([6, 8, 6, 8]);
      expect(rosterStore.roster[OPERATOR_ID.laevatain].weaponId).toBe("wpn_sword_0014");

      expect(appHistory.canUndo).toBe(true);
      appHistory.undo();
      expect(rosterStore.roster[OPERATOR_ID.laevatain].elite).toBe(3);
      expect(rosterStore.roster[OPERATOR_ID.laevatain].level).toBe(70);
      appHistory.redo();
      expect(rosterStore.roster[OPERATOR_ID.laevatain].elite).toBe(4);
      expect(reasons).toEqual(["edit", "undo", "redo"]);
    } finally {
      unsubscribe();
    }
  });

  it("manages independent weapon ownership, shared equippedByWeapon, atomic unequip on unown, and weapon-only presets", () => {
    rosterStore.applyFreshStart();
    expect(rosterStore.ownedWeaponCount).toBe(0);

    rosterStore.updateEntry(OPERATOR_ID.laevatain, { owned: true, elite: 4, level: 90 });
    rosterStore.updateEntry(OPERATOR_ID.endministrator, { owned: true, elite: 4, level: 90 });

    // Equip the same sword on two operators -> shared in equippedByWeapon and marked owned
    rosterStore.equipWeapon(OPERATOR_ID.laevatain, "wpn_sword_0006");
    rosterStore.equipWeapon(OPERATOR_ID.endministrator, "wpn_sword_0006");
    expect(rosterStore.isWeaponOwned("wpn_sword_0006")).toBe(true);
    expect(rosterStore.ownedWeaponCount).toBe(1);
    expect(rosterStore.equippedByWeapon.get("wpn_sword_0006")).toEqual(
      expect.arrayContaining([OPERATOR_ID.laevatain, OPERATOR_ID.endministrator]),
    );

    // Level weapon, then mark unowned -> atomically unequips both operators while retaining saved progress
    rosterStore.updateWeaponProgress("wpn_sword_0006", { breakStage: 3, level: 75 });
    rosterStore.setWeaponOwned("wpn_sword_0006", false);
    expect(rosterStore.isWeaponOwned("wpn_sword_0006")).toBe(false);
    expect(rosterStore.roster[OPERATOR_ID.laevatain].weaponId).toBe("");
    expect(rosterStore.roster[OPERATOR_ID.endministrator].weaponId).toBe("");
    expect(rosterStore.equippedByWeapon.has("wpn_sword_0006")).toBe(false);

    // Re-marking owned preserves previous Lv.75 progress
    rosterStore.setWeaponOwned("wpn_sword_0006", true);
    expect(rosterStore.weapons["wpn_sword_0006"]?.level).toBe(75);
    expect(rosterStore.weapons["wpn_sword_0006"]?.breakStage).toBe(3);

    // Undo restores unowned, second undo restores owned + both operators equipped
    appHistory.undo();
    appHistory.undo();
    expect(rosterStore.isWeaponOwned("wpn_sword_0006")).toBe(true);
    expect(rosterStore.roster[OPERATOR_ID.laevatain].weaponId).toBe("wpn_sword_0006");
    expect(rosterStore.roster[OPERATOR_ID.endministrator].weaponId).toBe("wpn_sword_0006");

    // Resetting weapons does not overwrite operator ownership
    rosterStore.resetWeapons();
    expect(rosterStore.ownedWeaponCount).toBe(0);
    expect(rosterStore.roster[OPERATOR_ID.laevatain].owned).toBe(true);
    expect(rosterStore.roster[OPERATOR_ID.laevatain].weaponId).toBe("");

    // Legacy weapon entries lacking explicit `owned` field still count as owned (only `owned: false` is unowned)
    const legacyMap: WeaponProgressMap = {
      wpn_sword_0006: {
        weaponId: "wpn_sword_0006",
        breakStage: 4,
        level: 90,
        ranks: [9, 9, 4],
      } as unknown as WeaponProgressEntry,
      wpn_sword_0014: {
        weaponId: "wpn_sword_0014",
        owned: false,
        count: 0,
        breakStage: 0,
        level: 1,
        ranks: [1, 1, 1],
      },
    };
    expect(isWeaponOwned("wpn_sword_0006", legacyMap)).toBe(true);
    expect(isWeaponOwned("wpn_sword_0014", legacyMap)).toBe(false);
    expect(isWeaponOwned("wpn_sword_9999", legacyMap)).toBe(false);
  });

  it("distinguishes untouched factory maxed defaults from personal roster/weapon data", () => {
    const maxedRoster = createDefaultProfileRoster("maxed");
    const maxedWeapons = createDefaultWeaponProgressMap("maxed");
    expect(hasPersonalRosterData(maxedRoster, maxedWeapons)).toBe(false);

    // Operator potential change counts as personal data
    const potRoster = {
      ...maxedRoster,
      [OPERATOR_ID.endministrator]: {
        ...maxedRoster[OPERATOR_ID.endministrator],
        potential: 2 as const,
      },
    };
    expect(hasPersonalRosterData(potRoster, maxedWeapons)).toBe(true);

    // Weapon potential change counts as personal data
    const defaultEndminWpn = defaultWeaponForOperator(OPERATOR_ID.endministrator);
    const potWeapons = {
      ...maxedWeapons,
      [defaultEndminWpn]: {
        ...maxedWeapons[defaultEndminWpn],
        ranks: [9, 9, 6] as [number, number, number],
      },
    };
    expect(hasPersonalRosterData(maxedRoster, potWeapons)).toBe(true);

    // Weapon copy count > 1 counts as personal data and sanitizes consistently with ownership
    const dupWeapons = {
      ...maxedWeapons,
      [defaultEndminWpn]: {
        ...maxedWeapons[defaultEndminWpn],
        count: 2,
      },
    };
    expect(hasPersonalRosterData(maxedRoster, dupWeapons)).toBe(true);

    const sanitizedOwned = sanitizeWeaponProgressEntry("wpn_sword_0006", {
      owned: true,
      count: 0,
    });
    expect(sanitizedOwned.count).toBe(1);
    const sanitizedUnowned = sanitizeWeaponProgressEntry("wpn_sword_0006", {
      owned: false,
      count: 3,
    });
    expect(sanitizedUnowned.count).toBe(0);

    rosterStore.applyFreshStart();
    rosterStore.setWeaponOwned("wpn_sword_0006", true);
    expect(rosterStore.weapons["wpn_sword_0006"]?.count).toBe(1);
    rosterStore.setWeaponCount("wpn_sword_0006", 3);
    expect(rosterStore.weapons["wpn_sword_0006"]?.count).toBe(3);
    rosterStore.setWeaponCount("wpn_sword_0006", 0);
    expect(rosterStore.isWeaponOwned("wpn_sword_0006")).toBe(false);

    // Legacy pre-armory maxed roster (all 36 ops maxed with empty weaponId + empty weapons map)
    // must NOT be treated as personal BOX data
    const legacyMaxed = createDefaultProfileRoster("maxed");
    for (const id of ALL_OPERATOR_IDS) {
      legacyMaxed[id] = { ...legacyMaxed[id], weaponId: "" };
    }
    expect(isLegacyUntouchedMaxedRoster(legacyMaxed, {})).toBe(true);
    expect(hasPersonalRosterData(legacyMaxed, {})).toBe(false);
    // Once a user explicitly owns/unowns an operator, it becomes real personal data
    const editedLegacy = {
      ...legacyMaxed,
      [OPERATOR_ID.laevatain]: { ...legacyMaxed[OPERATOR_ID.laevatain], owned: false },
    };
    expect(isLegacyUntouchedMaxedRoster(editedLegacy, {})).toBe(false);
    expect(hasPersonalRosterData(editedLegacy, {})).toBe(true);
  });
});
