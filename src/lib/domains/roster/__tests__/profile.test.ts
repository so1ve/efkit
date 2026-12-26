import { describe, expect, it } from "vitest";
import { getShipCatalog } from "#lib/domains/dijiang/catalog";
import { ALL_OPERATOR_IDS, OPERATOR_ID, OPERATOR_META } from "#lib/domains/operators/operators.gen";
import { defaultWeaponForOperator } from "#lib/domains/planner/catalog";
import {
  createDefaultProfileRoster,
  mergeSolverEntriesIntoProfile,
  profileRosterToSolverEntries,
  sanitizeProfileEntry,
  sanitizeProfileRoster,
} from "#lib/domains/roster/profile";
import { rosterStore } from "#lib/stores/roster.svelte";

describe("canonical OperatorId profile roster", () => {
  it("clamps elite, level, skills, and weapon break consistently", () => {
    const entry = sanitizeProfileEntry({
      id: OPERATOR_ID.endministrator,
      owned: true,
      elite: 1,
      level: 75, // forces elite >= 3
      skills: [12, 0, 99, 5],
      weaponBreak: 0,
      weaponLevel: 85, // forces weaponBreak >= 4
    });
    expect(entry.id).toBe(OPERATOR_ID.endministrator);
    expect(entry.elite).toBe(3);
    expect(entry.level).toBe(75);
    expect(entry.skills).toEqual([9, 1, 9, 5]);
    expect(entry.weaponBreak).toBe(4);
    expect(entry.weaponLevel).toBe(85);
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
});
