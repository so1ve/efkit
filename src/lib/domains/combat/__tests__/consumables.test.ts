import { existsSync } from "node:fs";
import { describe, expect, it } from "vitest";
import {
  formatPrebattlePotionEffects,
  formatTacticalItemRule,
  formatTacticalItemSummary,
  PREBATTLE_POTION_CATEGORY_LABELS,
} from "#lib/i18n/combat-consumables";
import {
  getCombatCatalog,
  getPrebattlePotionById,
  getTacticalItemById,
} from "../catalog";
import { clearAllSlotOverrides, lockResolvedIntoUserInput, resolveSquadLoadout, toPlainSlotLoadoutInput } from "../loadout";
import { buildCombatSolveRequest, hydrateCombatStateWithCatalog, resetCombatOverridesToAuto, sanitizeCombatState } from "../state";
import { OPERATOR_ID } from "#lib/domains/operators/operators.gen";

const stew = "item_dog_1_slimeml_1_1";
const legacy = "item_agrange_1_erhound_1_sp_1_1";

describe("combat consumable catalog", () => {
  it("loads all 29 distinct items and their icons with valid stats", () => {
    const { tacticalItems, prebattlePotions } = getCombatCatalog();
    expect(tacticalItems).toHaveLength(4);
    expect(prebattlePotions).toHaveLength(25);
    const items = [...tacticalItems, ...prebattlePotions];
    expect(new Set(items.map((item) => item.id)).size).toBe(items.length);
    for (const item of items) {
      expect(item.icon).toMatch(/^\/images\/items\/[a-z0-9_]+\.png$/);
      expect(existsSync(`src/lib/assets${item.icon}`)).toBe(true);
      expect(item.name).toBeTruthy();
      expect(item.rarity).toBeGreaterThanOrEqual(2);
      expect(item.rarity).toBeLessThanOrEqual(5);
    }
    for (const { id, name, icon, rarity, isTeam, ...stats } of tacticalItems) {
      expect(typeof isTeam).toBe("boolean");
      expect(stats.thresholdRatio).toBeLessThanOrEqual(1);
      expect(stats.energyRatio).toBeLessThanOrEqual(1);
      expect(Number.isInteger(stats.charges)).toBe(true);
      expect(Object.values(stats).every((n) => Number.isFinite(n) && n > 0)).toBe(true);
    }
    for (const { id, name, icon, rarity, category, ...stats } of prebattlePotions) {
      expect(Object.values(stats).every(Number.isFinite)).toBe(true);
      expect(stats.durationSec).toBe(300);
      expect(stats.comboCdMult).toBeGreaterThan(0);
      expect(stats.comboCdMult).toBeLessThanOrEqual(1);
      expect(PREBATTLE_POTION_CATEGORY_LABELS[category]).toBeTruthy();
    }
  });

  it("formats rules, percentage and flat buffs, and penalties", () => {
    expect(formatTacticalItemSummary(getTacticalItemById(stew)!)).toBe("单人 +20% 能量 / 4次");
    expect(formatTacticalItemSummary(getTacticalItemById("item_slimeml_1_agrange_1_moss_2_1")!)).toBe("全队 +8% 能量 / 4次");
    expect(formatTacticalItemRule(getTacticalItemById(stew)!)).toBe("能量 <50% 自动触发 / 读条 2s / 冷却 3s / 耗尽后 60s 恢复 1 次");
    for (const item of getCombatCatalog().tacticalItems) {
      expect(`${formatTacticalItemRule(item)} ${formatTacticalItemSummary(item)}`).not.toContain("\u00b7");
    }
    for (const item of getCombatCatalog().prebattlePotions) {
      const effects = formatPrebattlePotionEffects(item);
      expect(effects.length).toBeGreaterThan(0);
      expect(effects.join(" ")).not.toContain("\u00b7");
    }
  });

  it.each([
    [legacy, ["攻击 +27.0%"]],
    ["item_corp3_animal_1", ["攻击 +180", "暴击 +11.4%"]],
    ["item_ethillu_1_wgslime_1_wgthorns_1_1", ["连携冷却 -25.8%"]],
    ["item_klcreatures_1_wgthorns_1_1", ["终结技充能 +48.9%"]],
    ["item_inn_drink_8", ["物理伤害 +32.6%"]],
    ["item_inn_drink_5", ["全能力 +27"]],
    ["item_jzmonk_1_hsmob_1_1", ["暴击 +25.5%", "防御 -4.9%"]],
  ] as const)("formats potion %s", (id, effects) => {
    expect(formatPrebattlePotionEffects(getPrebattlePotionById(id)!)).toEqual(effects);
  });
});

describe("combat consumable loadouts", () => {
  const version10 = {
    version: 10,
    squad: [OPERATOR_ID.perlica, OPERATOR_ID.si, OPERATOR_ID.tangtang, OPERATOR_ID.arcane].map((operatorId) => ({ operatorId })),
  };

  it("preserves legacy v10 squads and omits empty consumables from requests", () => {
    const state = sanitizeCombatState(version10);
    expect(state.version).toBe(10);
    expect(state.squad.map((slot) => slot.operatorId)).toEqual(version10.squad.map((slot) => slot.operatorId));
    for (const slot of state.squad) expect(slot).toMatchObject({ tacticalItemId: null, prebattlePotionId: null });
    for (const slot of buildCombatSolveRequest(state).squad) {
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
    expect(buildCombatSolveRequest(state).autoConsumables).toBe(false);
    expect(buildCombatSolveRequest(state).squad[0]).toMatchObject(equippedFfi);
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
    const request = buildCombatSolveRequest(state);
    expect(request.autoConsumables).toBe(true);
    const [first, second] = request.squad;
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
    const singleReq = buildCombatSolveRequest(singleSlot);
    expect(singleReq.autoConsumables).toBe(true);
    expect(singleReq.squad[0]).toMatchObject({ tacticalItemLocked: false, prebattlePotionLocked: true });
    for (const s of singleReq.squad.slice(1)) {
      expect(s).toMatchObject({ tacticalItemLocked: true, prebattlePotionLocked: true });
    }
  });
});
