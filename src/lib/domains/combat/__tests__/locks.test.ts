import { describe, expect, it } from "vitest";
import {
  ensureCombatCatalog,
  getActiveT4Suits,
  getCombatCatalog,
} from "#lib/domains/combat/catalog";
import {
  clearAllSlotOverrides,
  lockResolvedIntoUserInput,
  pickRecommendedEquipSetForSuit,
  resolveSquadLoadout,
} from "#lib/domains/combat/loadout";
import {
  buildCombatLockItems,
  hasLockableAutoGear,
  inspectSlotLocks,
} from "#lib/domains/combat/locks";
import { ensureCombatPresets } from "#lib/domains/combat/presets";
import {
  resetCombatOverridesToAuto,
  summarizeCombatOverrides,
} from "#lib/domains/combat/state";
import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
import { stateForPreset } from "./test-helpers";

await Promise.all([ensureCombatCatalog(), ensureCombatPresets()]);

describe("Unified combat locking model", () => {
  it("never produces phantom weapon locks in keep_weapons and preserves manual weapons on unlock-all", () => {
    const state = stateForPreset("cryst_si_last_rite");
    state.gearScope = "keep_weapons";
    const resolved = resolveSquadLoadout(state.squad, null);

    // Manually choosing a weapon in keep_weapons is NOT an auto-override lock
    state.squad[0].weaponOverride = resolved[0].weaponId;
    const slot0Locks = inspectSlotLocks(state.squad[0], "keep_weapons");
    expect(slot0Locks.isWeaponAutoScope).toBe(false);
    expect(slot0Locks.weaponLocked).toBe(false);
    expect(slot0Locks.hasAnyLock).toBe(false);

    const items = buildCombatLockItems({
      state,
      resolvedSquad: resolved,
      activeSolution: null,
      derivedPolicyMetas: [],
    });
    expect(items).toHaveLength(0);

    // Locking current loadout in keep_weapons locks equips ONLY, never weapons
    const lockedSlot0 = lockResolvedIntoUserInput(state.squad[0], resolved[0], "keep_weapons");
    expect(lockedSlot0.weaponOverride).toBe(resolved[0].weaponId);
    expect(lockedSlot0.equipOverrides.every((id) => id !== null)).toBe(true);

    const lockedSlot1 = lockResolvedIntoUserInput(state.squad[1], resolved[1], "keep_weapons");
    expect(lockedSlot1.weaponOverride).toBeNull();
    expect(lockedSlot1.equipOverrides.every((id) => id !== null)).toBe(true);

    // Unlocking all in keep_weapons unlocks equips/roles/mainControl while preserving chosen manual weapons
    state.pinnedMainControl = state.squad[1].operatorId;
    state.squad[0] = lockedSlot0;
    const reset = resetCombatOverridesToAuto(state);
    expect(reset.pinnedMainControl).toBeNull();
    expect(reset.squad[0].weaponOverride).toBe(resolved[0].weaponId);
    expect(reset.squad[0].equipOverrides).toEqual([null, null, null, null]);
  });

  it("shows per-operator weapon and equip lock items (never coarse 16-piece blobs) in weapons_and_equips", () => {
    const state = stateForPreset("cryst_si_last_rite");
    state.gearScope = "weapons_and_equips";
    const suits = getActiveT4Suits();
    const suitA = suits[0]!;
    const suitB = suits[1]!;
    const piecesA = pickRecommendedEquipSetForSuit(state.squad[0], suitA.id);
    const piecesB = pickRecommendedEquipSetForSuit(state.squad[1], suitB.id);
    const resolved = resolveSquadLoadout(state.squad, null);
    const wpn0 = resolved[0].weaponId;

    // Slot 0: locked weapon + all 4 pieces forming suitA
    state.squad[0].weaponOverride = wpn0;
    state.squad[0].equipOverrides = [...piecesA];
    // Slot 1: locked 3pc suit only
    state.squad[1].suitOverride = suitB.id;
    // Slot 2: locked 2 individual pieces (护甲 + 配件1)
    state.squad[2].equipOverrides = [piecesB[0], null, piecesB[2], null];
    // Slot 3: locked role
    state.squad[3].roleIntent = "pure_support";

    const items = buildCombatLockItems({
      state,
      resolvedSquad: resolveSquadLoadout(state.squad, null),
      activeSolution: null,
      derivedPolicyMetas: [],
    });

    const wpnItem = items.find((i) => i.kind === "weapon");
    expect(wpnItem).toMatchObject({
      operatorId: state.squad[0].operatorId,
      tag: "武器",
      value: getCombatCatalog().weapons[wpn0]?.name,
    });

    const fullEquipItem = items.find((i) => i.kind === "equip_full");
    expect(fullEquipItem).toMatchObject({
      operatorId: state.squad[0].operatorId,
      tag: "金装",
      value: `${suitA.name} 3件`,
    });

    const suitItem = items.find((i) => i.kind === "suit");
    expect(suitItem).toMatchObject({
      operatorId: state.squad[1].operatorId,
      tag: "套装",
      value: `${suitB.name} 3件`,
    });

    const pieceItems = items.filter((i) => i.kind === "equip_piece");
    expect(pieceItems).toHaveLength(2);
    expect(pieceItems.map((i) => i.tag)).toEqual(["护甲", "配件1"]);
    expect(pieceItems.every((i) => i.operatorId === state.squad[2].operatorId)).toBe(true);

    const roleItem = items.find((i) => i.kind === "role");
    expect(roleItem).toMatchObject({
      operatorId: state.squad[3].operatorId,
      tag: "定位",
      value: "辅助",
    });

    // Summary counts slots, never summing 4 pieces + suit into 16/20
    const summary = summarizeCombatOverrides(state);
    expect(summary.weaponCount).toBe(1);
    expect(summary.equipLockCount).toBe(3);
    expect(summary.roleCount).toBe(1);
  });

  it("reports zero gear locks in locked_only while keeping main-control, potion, and policy locks visible", () => {
    const state = stateForPreset("cryst_si_last_rite");
    state.gearScope = "locked_only";
    const resolved = resolveSquadLoadout(state.squad, null);
    for (let i = 0; i < 4; i += 1) {
      state.squad[i].weaponOverride = resolved[i].weaponId;
      state.squad[i].equipOverrides = [...resolved[i].equipIds];
    }
    state.pinnedMainControl = state.squad[2].operatorId;
    state.derivedPolicies = { si_ink_soul: "forbid" };

    expect(hasLockableAutoGear(state, resolved)).toBe(false);
    for (const slot of state.squad) {
      const locks = inspectSlotLocks(slot, "locked_only");
      expect(locks.weaponLocked).toBe(false);
      expect(locks.equipLockKind).toBe("none");
      expect(locks.hasAnyLock).toBe(false);
    }

    const items = buildCombatLockItems({
      state,
      resolvedSquad: resolved,
      activeSolution: null,
      derivedPolicyMetas: [
        { key: "si_ink_soul", operatorId: state.squad[0].operatorId },
      ],
    });
    expect(items.map((i) => i.kind)).toEqual(["main_control", "policy"]);
    expect(items[0].clearLabel).toContain(OPERATOR_META[state.squad[2].operatorId].name);
    expect(items[1].value).toContain("不使用");

    // Clearing slot overrides in locked_only preserves manual weapon and manual equips
    const cleared = clearAllSlotOverrides(state.squad[0], "locked_only");
    expect(cleared.weaponOverride).toBe(resolved[0].weaponId);
    expect(cleared.equipOverrides).toEqual(resolved[0].equipIds);
  });

  it("collapses identical full-squad manual potion into one pill while listing per-operator potions individually", () => {
    const state = stateForPreset("cryst_si_last_rite");
    const potion = getCombatCatalog().prebattlePotions[0]!;
    for (const slot of state.squad) {
      slot.prebattlePotionId = potion.id;
    }
    const resolved = resolveSquadLoadout(state.squad, null);

    const sharedItems = buildCombatLockItems({
      state,
      resolvedSquad: resolved,
      activeSolution: null,
      derivedPolicyMetas: [],
    });
    expect(sharedItems.filter((i) => i.kind === "potion")).toHaveLength(1);
    expect(sharedItems[0].value).toBe(`全队 ${potion.name}`);

    state.squad[3].prebattlePotionId = null;
    const splitItems = buildCombatLockItems({
      state,
      resolvedSquad: resolveSquadLoadout(state.squad, null),
      activeSolution: null,
      derivedPolicyMetas: [],
    });
    expect(splitItems.filter((i) => i.kind === "potion")).toHaveLength(3);
  });
});
