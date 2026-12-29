<script lang="ts">
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import TabsBar, { type TabItem } from "#lib/components/ui/TabsBar.svelte";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { combatStore } from "#lib/stores/combat.svelte";

  let {
    activeSlotIdx,
    onSelectSlot,
  }: {
    activeSlotIdx: number;
    onSelectSlot: (slotIdx: number) => void;
  } = $props();

  const slotItems = $derived<readonly TabItem<string>[]>(
    combatStore.resolvedSquad.map((slot, idx) => ({
      value: String(idx),
      label: OPERATOR_META[slot.operatorId].name,
    })),
  );
</script>

<TabsBar
  value={String(activeSlotIdx)}
  items={slotItems}
  variant="pill"
  size="sm"
  ariaLabel="切换拉表目标干员"
  class="tst-tabs"
  onchange={(v) => onSelectSlot(Number(v))}
>
  {#snippet item({ item: entry })}
    {const idx = $derived(Number(entry.value))}
    {const slot = $derived(combatStore.resolvedSquad[idx])}
    <span class="tst-num font-display-num">0{idx + 1}</span>
    {#if slot}
      <OperatorAvatar name={slot.operatorId} size="xs" />
    {/if}
    <span class="ef-trunc">{entry.label}</span>
  {/snippet}
</TabsBar>

<style>
  :global(.tst-tabs .ef-tabs-list) {
    display: grid;
    width: 100%;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    overflow: visible;
  }
  :global(.tst-tabs .ef-tabs-trigger) {
    height: 2.125rem;
    min-width: 0;
    justify-content: center;
    padding: 0 0.375rem;
  }
  .tst-num {
    display: none;
    font-size: 0.6875rem;
    opacity: 0.72;
  }
  @media (min-width: 640px) {
    :global(.tst-tabs .ef-tabs-list) {
      display: flex;
      flex-wrap: wrap;
      width: auto;
      gap: 0.375rem;
    }
    :global(.tst-tabs .ef-tabs-trigger) {
      height: 2rem;
      justify-content: flex-start;
      padding: 0 0.625rem;
    }
    .tst-num {
      display: inline;
    }
  }
</style>
