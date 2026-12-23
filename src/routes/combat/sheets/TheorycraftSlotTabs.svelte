<script lang="ts">
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { useCombatUi } from "../context";

  let {
    activeSlotIdx,
    onSelectSlot,
  }: {
    activeSlotIdx: number;
    onSelectSlot: (slotIdx: number) => void;
  } = $props();

  const store = useCombatUi().store;
</script>

<div class="tst-tabs">
  {#each store.resolvedSquad as slot, idx (`sheet-op-${idx}`)}
    {const opLabel = $derived(OPERATOR_META[slot.operatorId].name)}
    <button
      type="button"
      class={["tst-tab", idx === activeSlotIdx && "is-active"]}
      onclick={() => onSelectSlot(idx)}
    >
      <span class="tst-num font-display-num">0{idx + 1}</span>
      <OperatorAvatar name={slot.operatorId} size="xs" />
      <span class="ef-trunc">{opLabel}</span>
    </button>
  {/each}
</div>

<style>
  .tst-tabs { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 0.25rem; }
  @media (min-width: 640px) { .tst-tabs { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; } }
  .tst-tab {
    display: inline-flex; height: 2.125rem; min-width: 0; user-select: none;
    align-items: center; justify-content: center; gap: 0.25rem; border-radius: 4px;
    border: 1px solid var(--border); background: var(--surface-subtle); padding: 0 0.375rem;
    font-size: 0.75rem; font-weight: 500; color: var(--ink-secondary);
  }
  .tst-tab:hover { border-color: var(--border-strong); color: var(--ink); }
  .tst-tab.is-active { border-color: var(--accent); background: var(--accent-bg); font-weight: 700; color: var(--ink); }
  .tst-num { display: none; font-size: 0.6875rem; color: var(--ink-muted); }
  @media (min-width: 640px) {
    .tst-tab { height: 2rem; justify-content: flex-start; gap: 0.375rem; padding: 0 0.625rem; }
    .tst-num { display: inline; }
  }
</style>
