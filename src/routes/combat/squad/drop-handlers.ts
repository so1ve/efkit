import { snapshotClone } from "#lib/utils/snapshot.svelte";
import { getCombatOperator } from "#lib/domains/combat/catalog";
import type { ResolvedSlotLoadout } from "#lib/domains/combat/types";
import { resolveOperatorId } from "#lib/domains/operators/operators.gen";
import { combatStore } from "#lib/stores/combat.svelte";
import type {
  CombatEquipPieceDragPayload,
  CombatMainControlDragPayload,
  CombatOperatorDragPayload,
  CombatSquadSlotDragPayload,
  CombatSuitDragPayload,
  CombatWeaponDragPayload,
  EfkitDragPayload,
} from "#lib/utils/dnd.svelte";

export type SquadCardDropPayload =
  | CombatSquadSlotDragPayload
  | CombatMainControlDragPayload
  | CombatOperatorDragPayload
  | CombatWeaponDragPayload
  | CombatSuitDragPayload
  | CombatEquipPieceDragPayload;

export function canAcceptSquadCardDrop(
  p: EfkitDragPayload,
  slotIndex: number,
  resolved: ResolvedSlotLoadout,
  isMainControl: boolean,
): p is SquadCardDropPayload {
  switch (p.channel) {
    case "combat-squad-slot":
      return p.fromSlotIndex !== slotIndex;
    case "combat-main-control":
      return !isMainControl;
    case "combat-operator":
      return p.operatorName !== resolved.operatorName;
    case "combat-weapon": {
      const op = getCombatOperator(resolved.operatorId);
      return Boolean(op && op.weaponType === p.weaponType) && p.fromSlotIndex !== slotIndex;
    }
    case "combat-suit":
    case "combat-equip-piece":
      return p.fromSlotIndex !== slotIndex;
    default:
      return false;
  }
}

export function describeSquadCardDropHint(
  d: SquadCardDropPayload,
  squadNames: readonly string[],
): string {
  switch (d.channel) {
    case "combat-squad-slot":
      return `与 0${d.fromSlotIndex + 1} 互换站位`;
    case "combat-main-control":
      return "松开锁为主控";
    case "combat-operator":
      return squadNames.includes(d.operatorName) ? "互换干员站位" : `换入 ${d.operatorName}`;
    case "combat-weapon":
      return d.fromSlotIndex != null ? "互换武器" : "换装并锁定武器";
    case "combat-suit":
      return d.fromSlotIndex != null ? "互换全套金装" : "套用并锁定套装";
    case "combat-equip-piece":
      return "装入对应部位并锁定";
  }
}

export function applySquadCardDrop(
  p: SquadCardDropPayload,
  slotIndex: number,
  resolved: ResolvedSlotLoadout,
): void {
  switch (p.channel) {
    case "combat-squad-slot":
      combatStore.swapSlots(p.fromSlotIndex, slotIndex);
      return;
    case "combat-main-control":
      combatStore.setPinnedMainControl(resolved.userInput.operatorId);
      return;
    case "combat-operator": {
      const id = resolveOperatorId(p.operatorName);
      if (id) combatStore.replaceSlotOperator(slotIndex, id);
      return;
    }
    case "combat-weapon": {
      if (p.fromSlotIndex != null && p.fromSlotIndex !== slotIndex) {
        const snap = snapshotClone(combatStore.state);
        const src = combatStore.resolvedSquad[p.fromSlotIndex];
        snap.squad[p.fromSlotIndex] = {
          ...snap.squad[p.fromSlotIndex],
          weaponOverride: resolved.weaponId,
          weaponRanks: [...resolved.weaponRanks],
        };
        snap.squad[slotIndex] = {
          ...snap.squad[slotIndex],
          weaponOverride: src.weaponId,
          weaponRanks: [...src.weaponRanks],
        };
        combatStore.replaceState(snap);
      } else {
        combatStore.updateSlot(slotIndex, {
          weaponOverride: p.weaponId,
          ...(p.weaponRanks ? { weaponRanks: [...p.weaponRanks] } : {}),
        });
      }
      return;
    }
    case "combat-suit": {
      if (p.fromSlotIndex != null && p.fromSlotIndex !== slotIndex) {
        const snap = snapshotClone(combatStore.state);
        const src = combatStore.resolvedSquad[p.fromSlotIndex];
        snap.squad[p.fromSlotIndex] = {
          ...snap.squad[p.fromSlotIndex],
          suitOverride: null,
          equipOverrides: [...resolved.equipIds],
        };
        snap.squad[slotIndex] = {
          ...snap.squad[slotIndex],
          suitOverride: null,
          equipOverrides: [...src.equipIds],
        };
        combatStore.replaceState(snap);
      } else if (p.equipIds) {
        combatStore.updateSlot(slotIndex, {
          suitOverride: null,
          equipOverrides: [...p.equipIds],
        });
      } else {
        combatStore.setSlotSuitOverride(
          slotIndex,
          p.suitId,
          combatStore.state.gearScope === "locked_only",
        );
      }
      return;
    }
    case "combat-equip-piece": {
      const dest = (p.part === 0 ? 0 : p.part === 1 ? 1 : 2) as 0 | 1 | 2 | 3;
      combatStore.setSlotEquipOverride(slotIndex, dest, p.equipId);
    }
  }
}
