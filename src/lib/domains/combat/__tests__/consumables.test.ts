import { describe, expect, it } from "vitest";
import { formatPrebattlePotionEffects } from "#lib/i18n/combat-consumables";
import { clearAllSlotOverrides, lockResolvedIntoUserInput, resolveSquadLoadout, toPlainSlotLoadoutInput } from "../loadout";
import { buildCombatSolveQuery, hydrateCombatStateWithCatalog, resetCombatOverridesToAuto, sanitizeCombatState } from "../state";
import { OPERATOR_ID } from "#lib/domains/operators/operators.gen";

const stew = "item_dog_1_slimeml_1_1";
const legacy = "item_agrange_1_erhound_1_sp_1_1";

describe("combat consumable formatting", () => {
  it("formats signed percentages, flat bonuses, cooldown delta, and omits zero stats", () => {
    expect(
      formatPrebattlePotionEffects({
        id: "synthetic_potion",
        name: "Synthetic",
        icon: "/images/items/synthetic.png",
        rarity: 5,
        category: "crit",
        durationSec: 300,
        atkPct: 0,
        flatAtk: 180,
        allDmgBonus: 0,
        physDmgBonus: 0,
        critRate: 0.255,
        ultChargeEff: 0,
        comboCdMult: 0.742,
        allAttrs: 0,
        defPct: -0.049,
      }),
    ).toEqual(["攻击 +180", "暴击 +25.5%", "连携冷却 -25.8%", "防御 -4.9%"]);
  });
});

describe("combat consumable loadouts", () => {
  const version10 = {
    version: 10,
    squad: [OPERATOR_ID.perlica, OPERATOR_ID.si, OPERATOR_ID.tangtang, OPERATOR_ID.arcane].map((operatorId) => ({ operatorId })),
  };

  it("migrates legacy v10 squads to v11 and omits empty consumables from requests", () => {
    const state = sanitizeCombatState(version10);
    expect(state.version).toBe(11);
    expect(state.savedSquads).toEqual([]);
    expect(state.squad.map((slot) => slot.operatorId)).toEqual(version10.squad.map((slot) => slot.operatorId));
    for (const slot of state.squad) expect(slot).toMatchObject({ tacticalItemId: null, prebattlePotionId: null });
    const team0 = buildCombatSolveQuery(state).teams[0]!;
    const slots = team0.members.kind === "fixed" ? team0.members.slots : [];
    for (const slot of slots) {
      expect(slot).not.toHaveProperty("tacticalItemId");
      expect(slot).not.toHaveProperty("prebattlePotionId");
    }
  });

  it("validates each item against its own catalog and forwards valid IDs", () => {
    const raw = {
      ...version10,
      squad: [
        { ...version10.squad[0], tacticalItemId: stew, prebattlePotionId: legacy },
        { ...version10.squad[1], tacticalItemId: legacy, prebattlePotionId: stew },
        { ...version10.squad[2], tacticalItemId: "unknown", prebattlePotionId: 12 },
        version10.squad[3],
      ],
    };
    const state = sanitizeCombatState(raw);
    const equippedInput = { tacticalItemId: stew, prebattlePotionId: legacy, tacticalItemAuto: false, prebattlePotionAuto: false };
    const equippedFfi = { tacticalItemId: stew, prebattlePotionId: legacy, tacticalItemLocked: true, prebattlePotionLocked: true };
    expect(state.squad[0]).toMatchObject(equippedInput);
    for (const slot of state.squad.slice(1)) expect(slot).toMatchObject({ tacticalItemId: null, prebattlePotionId: null, tacticalItemAuto: false, prebattlePotionAuto: false });
    const qTeam = buildCombatSolveQuery(state).teams[0]!;
    const qSlots = qTeam.members.kind === "fixed" ? qTeam.members.slots : [];
    expect(qTeam.autoConsumables).toBe(false);
    expect(qSlots[0]).toMatchObject(equippedFfi);
    expect(toPlainSlotLoadoutInput(resolveSquadLoadout(state.squad)[0])).toMatchObject(equippedFfi);
    const cleared = { tacticalItemId: null, prebattlePotionId: null, tacticalItemAuto: false, prebattlePotionAuto: false };
    expect(clearAllSlotOverrides(state.squad[0])).toMatchObject(cleared);
    expect(resetCombatOverridesToAuto(state).squad[0]).toMatchObject(cleared);

    state.squad[1].prebattlePotionId = "unknown";
    const hydrated = hydrateCombatStateWithCatalog(state);
    expect(hydrated.squad[0]).toMatchObject(equippedInput);
    expect(hydrated.squad[1]).toMatchObject(cleared);
  });

  it("supports per-slot auto consumables and sends resolved IDs", () => {
    const state = sanitizeCombatState({
      ...version10,
      squad: [
        { ...version10.squad[0], tacticalItemId: stew, tacticalItemAuto: true, prebattlePotionAuto: false },
        { ...version10.squad[1], tacticalItemId: stew, tacticalItemAuto: false, prebattlePotionAuto: true },
        { ...version10.squad[2], tacticalItemAuto: true, prebattlePotionAuto: true },
        { ...version10.squad[3], tacticalItemAuto: true, prebattlePotionAuto: true },
      ],
    });
    expect(state.squad[0]).toMatchObject({ tacticalItemId: null, tacticalItemAuto: true, prebattlePotionId: null, prebattlePotionAuto: false });
    expect(state.squad[1]).toMatchObject({ tacticalItemId: stew, tacticalItemAuto: false, prebattlePotionId: null, prebattlePotionAuto: true });
    expect(state.squad[2]).toMatchObject({ tacticalItemAuto: true, prebattlePotionAuto: true });

    const alternate = "item_inkbiter_1_wgshoal_1_1";
    const team0 = buildCombatSolveQuery(state).teams[0]!;
    expect(team0.autoConsumables).toBe(true);
    const [first, second] = team0.members.kind === "fixed" ? team0.members.slots : [];
    expect(first).toMatchObject({ tacticalItemLocked: false, prebattlePotionLocked: true });
    expect(first).not.toHaveProperty("tacticalItemId");
    expect(first).not.toHaveProperty("prebattlePotionId");
    expect(second).toMatchObject({ tacticalItemId: stew, tacticalItemLocked: true, prebattlePotionLocked: false });

    const choices = [first, second].map((slot, index) => ({
      slot: index, operatorId: slot.operatorId, weaponId: slot.weaponId, equipIds: slot.equipIds,
      changedWeapon: false, changedEquips: false, tacticalItemId: alternate, prebattlePotionId: legacy,
    }));
    const [auto, locked, none] = resolveSquadLoadout(state.squad, choices);
    expect(auto).toMatchObject({ tacticalItemId: alternate, tacticalItemSource: "auto", prebattlePotionSource: "locked" });
    expect(auto.prebattlePotionId).toBeUndefined();
    expect(locked).toMatchObject({ tacticalItemId: stew, tacticalItemSource: "locked", prebattlePotionId: legacy, prebattlePotionSource: "auto" });
    expect(none).toMatchObject({ tacticalItemSource: "auto", prebattlePotionSource: "auto" });
    expect(toPlainSlotLoadoutInput(locked)).toMatchObject({ tacticalItemId: stew, prebattlePotionId: legacy, prebattlePotionLocked: false });
    expect(toPlainSlotLoadoutInput(locked)).not.toHaveProperty("prebattlePotionSource");
    expect(lockResolvedIntoUserInput(state.squad[0], auto)).toMatchObject({
      tacticalItemId: alternate, tacticalItemAuto: false, prebattlePotionId: null, prebattlePotionAuto: false,
    });

    // Single-slot auto without enabling other slots
    const singleSlot = sanitizeCombatState({
      ...version10,
      squad: [
        { ...version10.squad[0], tacticalItemAuto: true },
        ...version10.squad.slice(1),
      ],
    });
    const singleTeam = buildCombatSolveQuery(singleSlot).teams[0]!;
    const singleSlots = singleTeam.members.kind === "fixed" ? singleTeam.members.slots : [];
    expect(singleTeam.autoConsumables).toBe(true);
    expect(singleSlots[0]).toMatchObject({ tacticalItemLocked: false, prebattlePotionLocked: true });
    for (const s of singleSlots.slice(1)) {
      expect(s).toMatchObject({ tacticalItemLocked: true, prebattlePotionLocked: true });
    }
  });
});
