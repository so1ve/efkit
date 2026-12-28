<script lang="ts">
  import { RotateCcw } from "@lucide/svelte";
  import type { CombatLockItem } from "#lib/domains/combat/locks";
  import { CONSTRAINT_LABELS as labels } from "#lib/i18n/combat-consumables";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { useCombatUi } from "../context";
  import ConstraintPill from "./ConstraintPill.svelte";

  const ui = useCombatUi();

  const items = $derived(combatStore.lockItems);

  function clearItem(item: CombatLockItem) {
    switch (item.kind) {
      case "main_control":
        combatStore.clearPinnedMainControl();
        return;
      case "role":
        if (item.slotIndex !== undefined) {
          combatStore.setSlotRoleIntent(item.slotIndex, "auto");
        }
        return;
      case "weapon":
        if (item.slotIndex !== undefined) {
          combatStore.setSlotWeaponOverride(item.slotIndex, null);
        }
        return;
      case "suit":
      case "equip_full":
        if (item.slotIndex !== undefined) {
          combatStore.setSlotSuitOverride(item.slotIndex, null);
        }
        return;
      case "equip_piece":
        if (item.slotIndex !== undefined && item.equipSlot !== undefined) {
          combatStore.setSlotEquipOverride(item.slotIndex, item.equipSlot, null);
        }
        return;
      case "tactical":
        if (item.slotIndex !== undefined) {
          combatStore.setSlotTacticalItem(item.slotIndex, null, false);
        }
        return;
      case "potion":
        if (item.slotIndex !== undefined) {
          combatStore.setSlotPrebattlePotion(item.slotIndex, null, false);
        } else {
          combatStore.applyPrebattlePotionToSquad(null);
        }
        return;
      case "auto_consumables":
        combatStore.clearAutoConsumables();
        return;
      case "policy":
        if (item.policyKey) {
          combatStore.setDerivedPolicy(item.policyKey, "auto");
        }
        return;
      case "custom_program":
        ui.selectedStepIndex = null;
        combatStore.exitCustomProgram();
        return;
    }
  }

  function clearAll() {
    ui.selectedStepIndex = null;
    combatStore.clearAllConstraints();
  }
</script>

{#if items.length > 0}
  <div class="constraint-bar" role="group" aria-label={labels.group}>
    {#each items as item (item.id)}
      <ConstraintPill
        tag={item.tag}
        operatorId={item.operatorId}
        detail={item.value || undefined}
        tone={item.tone}
        title={item.title}
        clearLabel={item.clearLabel}
        onClick={item.actionTarget === "fine_tune" && item.slotIndex !== undefined
          ? () => ui.openFineTune(item.slotIndex!)
          : undefined}
        onClear={() => clearItem(item)}
      />
    {/each}
    {#if items.length > 1}
      <button type="button" class="clear-all" onclick={clearAll}>
        <RotateCcw size={11} />
        <span>{labels.clearAll}</span>
      </button>
    {/if}
  </div>
{/if}

<style>
  .constraint-bar {
    display: flex; min-width: 0; flex-wrap: wrap; align-items: center; gap: 0.3rem;
    padding: 0.45rem 1rem; border-bottom: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 50%, var(--surface));
  }
  .clear-all {
    display: inline-flex; height: 1.625rem; align-items: center; gap: 0.25rem;
    border: 0; border-radius: 5px; background: transparent; padding: 0 0.45rem;
    color: var(--ink-secondary); font-size: 0.7rem; font-weight: 600; white-space: nowrap;
    cursor: pointer;
  }
  .clear-all:hover { background: var(--surface-subtle); color: var(--ink); }
</style>
