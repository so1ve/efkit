<script lang="ts">
  import { ChevronDown } from "@lucide/svelte";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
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

  let manualExpand = $state<boolean | null>(null);

  const slot = $derived(combatStore.resolvedSquad[slotIndex]);
  const hasExtras = $derived(
    slot.extraAtkPct !== 0 ||
      slot.extraElemDmg !== 0 ||
      slot.extraCritRate !== 0 ||
      slot.extraCritDmg !== 0 ||
      slot.extraUltCharge !== 0 ||
      slot.extraArtsIntensity !== 0,
  );
  const expanded = $derived(manualExpand ?? hasExtras);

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

<div class="ese-root">
  <div class="ese-head">
    <button
      type="button"
      class="ese-toggle"
      aria-expanded={expanded}
      onclick={() => (manualExpand = !expanded)}
    >
      <span class={["ese-chev", expanded && "is-open"]}><ChevronDown size={12} /></span>
      <span>料理与额外面板输入</span>
      {#if hasExtras}<span class="ef-badge ef-badge--accent">已填入</span>{/if}
    </button>
    {#if hasExtras}
      <button type="button" class="ef-btn ef-btn--xs" onclick={clearAll}>清零</button>
    {/if}
  </div>

  {#if expanded}
    <div class="ese-grid">
      {#each EXTRA_FIELDS as [field, label] (field)}
        <label class="ese-in">
          <span>{label}</span>
          <input
            type="number"
            step="0.1"
            value={slot[field]}
            aria-label="{OPERATOR_META[slot.operatorId].name} 额外{label}"
            onchange={(e) => {
              const val = Number((e.currentTarget as HTMLInputElement).value);
              combatStore.updateSlot(slotIndex, { [field]: Number.isFinite(val) ? val : 0 });
            }}
          />
        </label>
      {/each}
    </div>
  {/if}
</div>

<style>
  .ese-root { display: flex; flex-direction: column; gap: 0.375rem; padding-top: 0.25rem; }
  .ese-head { display: flex; align-items: center; justify-content: space-between; gap: 0.375rem; }
  .ese-toggle {
    display: inline-flex; align-items: center; gap: 0.25rem; border: 0; background: transparent;
    padding: 0; font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary);
  }
  .ese-toggle:hover { color: var(--ink); }
  .ese-chev { display: inline-flex; transform: rotate(-90deg); transition: transform 0.14s ease; }
  .ese-chev.is-open { transform: rotate(0deg); }
  .ese-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0.375rem; }
  @media (min-width: 640px) { .ese-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
  .ese-in {
    display: flex; height: 1.85rem; align-items: center; justify-content: space-between;
    border-radius: 4px; border: 1px solid var(--border); background: var(--surface-subtle);
    padding: 0 0.45rem; font-size: 0.6875rem; color: var(--ink-muted);
  }
  .ese-in input {
    width: 3rem; border: 0; background: transparent; text-align: right;
    font-size: 0.72rem; font-weight: 600; color: var(--ink); outline: none;
  }
</style>
