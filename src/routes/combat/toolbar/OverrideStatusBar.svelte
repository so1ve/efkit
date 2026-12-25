<script lang="ts">
  import { RotateCcw } from "@lucide/svelte";
  import type { ComponentProps } from "svelte";
  import ConstraintPill from "#lib/components/ui/ConstraintPill.svelte";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { CONSTRAINT_LABELS as labels, CONSUMABLE_EDITOR_LABELS, CONSUMABLE_LABELS as medicines } from "#lib/i18n/combat-consumables";
  import { useCombatUi } from "../context";

  const ui = useCombatUi();
  const store = ui.store;

  function summarizeAutoConsumables() {
    let slotCount = 0;
    const lines = store.activeConsumablesBySlot.flatMap((slot, index) => {
      const items: string[] = [];
      if (slot.tacticalItemAuto) {
        slotCount += 1;
        items.push(slot.tacticalItem?.name ?? CONSUMABLE_EDITOR_LABELS.tactical.autoEmpty);
      }
      if (slot.prebattlePotionAuto) {
        slotCount += 1;
        items.push(slot.prebattlePotion?.name ?? CONSUMABLE_EDITOR_LABELS.potion.autoEmpty);
      }
      const name = OPERATOR_META[store.resolvedSquad[index].operatorId].name;
      return items.length ? [`${name}：${items.join(" / ")}`] : [];
    });
    return { slotCount, title: lines.join("\n") };
  }

  function summarizeManualConsumables() {
    let count = 0;
    const lines = store.activeConsumablesBySlot.flatMap((slot, index) => {
      const items: string[] = [];
      if (!slot.tacticalItemAuto && slot.tacticalItem) {
        items.push(slot.tacticalItem.name);
      }
      if (!slot.prebattlePotionAuto && slot.prebattlePotion) {
        items.push(slot.prebattlePotion.name);
      }
      count += items.length;
      const name = OPERATOR_META[store.resolvedSquad[index].operatorId].name;
      return items.length ? [`${name}：${items.join(" / ")}`] : [];
    });
    return { count, title: lines.join("\n") };
  }

  function exitCustom() {
    ui.selectedStepIndex = null;
    store.exitCustomProgram();
  }

  function clearAll() {
    ui.selectedStepIndex = null;
    store.clearAllConstraints();
  }

  const eligibleConsumableSlots = $derived(
    store.state.squad.reduce((sum, slot, idx) => {
      const charge = store.activeSolution?.chargeBySlot.find(
        (c) => c.slot === idx && c.operatorId === slot.operatorId,
      );
      return sum + (charge && !charge.acceptsSpConvert ? 1 : 2);
    }, 0),
  );

  const pills = $derived.by(() => {
    const { pinnedMainControl, roleCount, weaponCount, equipLockCount, policyCount, customProgram } = store.overrideSummary;
    const auto = summarizeAutoConsumables();
    const manual = summarizeManualConsumables();
    const entries: ComponentProps<typeof ConstraintPill>[] = [];
    if (pinnedMainControl) {
      entries.push({ label: labels.mainControl, detail: OPERATOR_META[pinnedMainControl].name, clearLabel: labels.clearMainControl, onClear: () => store.clearPinnedMainControl() });
    }
    if (roleCount) {
      entries.push({ label: labels.role, detail: String(roleCount), clearLabel: labels.clearRoles, onClear: () => store.clearRoleIntents() });
    }
    if (weaponCount) {
      entries.push({ label: labels.weapon, detail: String(weaponCount), clearLabel: labels.clearWeapons, onClear: () => store.clearWeaponOverrides() });
    }
    if (equipLockCount) {
      entries.push({ label: labels.equip, detail: String(equipLockCount), clearLabel: labels.clearEquips, onClear: () => store.clearEquipOverrides() });
    }
    if (auto.slotCount) {
      entries.push({
        tone: "auto", label: medicines.auto,
        detail: auto.slotCount >= eligibleConsumableSlots ? medicines.allSquadBadge : `${auto.slotCount}/${eligibleConsumableSlots}`,
        title: auto.title || medicines.autoHelp, clearLabel: medicines.disableAuto,
        onClear: () => store.clearAutoConsumables(),
      });
    }
    if (manual.count) {
      entries.push({
        label: auto.slotCount ? medicines.lockedPill : medicines.equippedPill, detail: String(manual.count),
        title: manual.title, clearLabel: auto.slotCount ? medicines.clearManual : medicines.clearAll,
        onClear: () => store.clearManualConsumables(),
      });
    }
    if (policyCount) {
      entries.push({ label: labels.policies, detail: String(policyCount), clearLabel: labels.clearPolicies, onClear: () => store.clearDerivedPolicies() });
    }
    if (customProgram) {
      entries.push({ tone: "custom", label: labels.customProgram, clearLabel: labels.exitCustomProgram, onClear: exitCustom });
    }
    return entries;
  });
</script>

{#if pills.length}
  <div class="constraint-bar" role="group" aria-label={labels.group}>
    {#each pills as pill (pill.label)}
      <ConstraintPill {...pill} />
    {/each}
    {#if pills.length > 1}
      <button type="button" class="clear-all" onclick={clearAll}><RotateCcw size={11} />{labels.clearAll}</button>
    {/if}
  </div>
{/if}

<style>
  .constraint-bar {
    display: flex; min-width: 0; flex-wrap: wrap; align-items: center; gap: 0.3rem;
    padding: 0.4rem 1rem; border-bottom: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 50%, var(--surface));
  }
  .clear-all {
    display: inline-flex; height: 1.625rem; align-items: center; gap: 0.25rem;
    border: 0; border-radius: 5px; background: transparent; padding: 0 0.4rem;
    color: var(--ink-secondary); font-size: 0.7rem; font-weight: 600; white-space: nowrap;
  }
  .clear-all:hover { background: var(--surface-subtle); color: var(--ink); }
</style>
