<script lang="ts">
  import CollapsibleSection from "#lib/components/ui/CollapsibleSection.svelte";
  import UnitNumberInput from "#lib/components/ui/UnitNumberInput.svelte";
  import { hasExtraStats } from "#lib/domains/combat/loadout";
  import { EXTRA_STAT_BOUNDS } from "#lib/domains/combat/state";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { CONSUMABLE_LABELS } from "#lib/i18n/combat-consumables";
  import { combatStore } from "#lib/stores/combat.svelte";

  const EXTRA_FIELDS = [
    ["extraAtkPct", "攻击%"],
    ["extraElemDmg", "增伤%"],
    ["extraCritRate", "暴击%"],
    ["extraCritDmg", "暴伤%"],
    ["extraUltCharge", "充能%"],
    ["extraArtsIntensity", "技艺"],
  ] as const;

  let {
    slotIndex,
  }: {
    slotIndex: number;
  } = $props();

  let expanded = $state(false);

  const slot = $derived(combatStore.resolvedSquad[slotIndex]);
  const hasExtras = $derived(hasExtraStats(slot.userInput));

  function clearAll() {
    combatStore.updateSlot(slotIndex, {
      extraAtkPct: 0,
      extraElemDmg: 0,
      extraCritRate: 0,
      extraCritDmg: 0,
      extraUltCharge: 0,
      extraArtsIntensity: 0,
    });
  }
</script>

<CollapsibleSection
  bind:open={expanded}
  title={CONSUMABLE_LABELS.manualStats}
  summary={hasExtras ? "已填入" : ""}
  class="ese-root"
>
  <div class="ese-body">
    <div class="ese-grid">
      {#each EXTRA_FIELDS as [field, label] (field)}
        {const bounds = $derived(EXTRA_STAT_BOUNDS[field])}
        <UnitNumberInput
          value={slot[field]}
          min={bounds.min}
          max={bounds.max}
          step={0.1}
          prefix={label}
          surface="subtle"
          commitMode="blur"
          ariaLabel="{OPERATOR_META[slot.operatorId].name} 额外{label}"
          class="ese-in"
          inputClass="ese-num"
          onchange={(next) => combatStore.updateSlot(slotIndex, { [field]: next })}
        />
      {/each}
    </div>
    {#if hasExtras}
      <div class="ese-foot">
        <button type="button" class="ef-btn ef-btn--xs" onclick={clearAll}>清零</button>
      </div>
    {/if}
  </div>
</CollapsibleSection>

<style>
  :global(.ese-root) { margin-top: 0.25rem; }
  .ese-body { display: flex; flex-direction: column; gap: 0.5rem; padding-top: 0.55rem; }
  .ese-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0.375rem; }
  @media (min-width: 640px) { .ese-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
  .ese-foot { display: flex; justify-content: flex-end; }
  :global(.ese-in) { width: 100%; height: 1.85rem; }
  :global(.ese-num) { width: 3rem; font-size: 0.72rem; }
</style>
