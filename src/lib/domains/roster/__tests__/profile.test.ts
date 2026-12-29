import { describe, expect, it } from "vitest";
import { getShipCatalog } from "#lib/domains/dijiang/catalog";
import {
  ALL_OPERATOR_IDS,
  defaultWeaponForOperator,
  OPERATOR_ID,
  OPERATOR_META,
} from "#lib/domains/operators/operators.gen";
import { sanitizeWeaponProgressEntry } from "#lib/domains/roster/weapons";
import {
  createDefaultProfileRoster,
  mergeSolverEntriesIntoProfile,
  profileRosterToSolverEntries,
  sanitizeProfileEntry,
  sanitizeProfileRoster,
} from "#lib/domains/roster/profile";
import { rosterStore } from "#lib/stores/roster.svelte";

describe("canonical OperatorId profile roster", () => {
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

  it("preserves independent weapon progress across switches, supports undo/redo, and scopes applyMaxedDijiang", () => {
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
      breakStage: 4,
      level: 85,
      ranks: [9, 9, 6],
    });

    rosterStore.applyMaxedDijiang(ship);
    expect(rosterStore.roster[OPERATOR_ID.laevatain].elite).toBe(4);
    expect(rosterStore.roster[OPERATOR_ID.laevatain].level).toBe(80);
    expect(rosterStore.roster[OPERATOR_ID.laevatain].potential).toBe(2);
    expect(rosterStore.roster[OPERATOR_ID.laevatain].skills).toEqual([6, 8, 6, 8]);
    expect(rosterStore.roster[OPERATOR_ID.laevatain].weaponId).toBe("wpn_sword_0014");

    expect(rosterStore.canUndo).toBe(true);
    rosterStore.undo();
    expect(rosterStore.roster[OPERATOR_ID.laevatain].elite).toBe(3);
    expect(rosterStore.roster[OPERATOR_ID.laevatain].level).toBe(70);
    rosterStore.redo();
    expect(rosterStore.roster[OPERATOR_ID.laevatain].elite).toBe(4);
  });
});
