<script lang="ts">
  import { ChevronDown } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import OperatorPicker from "#lib/components/game/OperatorPicker.svelte";
  import {
    ELEMENT_COLORS,
    getCombatOperator,
  } from "#lib/domains/combat/catalog";
  import type { OperatorId } from "#lib/domains/operators/operators.gen";
  import { ELEM_LABELS } from "#lib/i18n/combat-core";
  import { rarityColorVar } from "#lib/utils/format";

  let {
    operatorId,
    squadOperatorIds,
    onSelect,
  }: {
    operatorId: OperatorId;
    squadOperatorIds: readonly OperatorId[];
    onSelect: (nextOperatorId: OperatorId) => void;
  } = $props();

  const currentOp = $derived(getCombatOperator(operatorId));
</script>

<div class="opp-wrap">
  <OperatorPicker
    selectedId={operatorId}
    title="切换干员（当前: {currentOp?.name ?? ''}）"
    showRosterStatus
    {onSelect}
  >
    {#snippet trigger({ props })}
      <button
        {...props}
        type="button"
        class="opp-trigger"
        aria-label="切换干员 {currentOp?.name ?? ''}"
      >
        <span class="opp-inner">
          <OperatorAvatar name={operatorId} size="sm" />
          <span class="opp-line">
            <span class="ef-trunc opp-name">{currentOp?.name ?? operatorId}</span>
            {#if currentOp}
              <span class="opp-rar tabular-nums" style:color={rarityColorVar(currentOp.rarity)}>
                {currentOp.rarity}★
              </span>
              <span class="opp-elem" style:color={ELEMENT_COLORS[currentOp.element]}>
                {ELEM_LABELS[currentOp.element]}
              </span>
            {/if}
          </span>
        </span>
        <ChevronDown size={13} />
      </button>
    {/snippet}

    {#snippet trailing({ op, active })}
      {#if !active && squadOperatorIds.includes(op.id)}
        <span class="ef-badge">互换</span>
      {/if}
    {/snippet}
  </OperatorPicker>
</div>

<style>
  .opp-wrap { min-width: 0; flex: 1; }
  .opp-trigger {
    display: flex;
    height: 2.125rem;
    width: 100%;
    align-items: center;
    justify-content: space-between;
    gap: 0.25rem;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--surface-raised);
    padding: 0 0.4rem;
    text-align: left;
    color: var(--ink);
    transition: border-color var(--motion-fast) ease, background-color var(--motion-fast) ease;
  }
  .opp-trigger:hover { border-color: var(--border-strong); background: var(--surface); }
  .opp-inner { display: flex; min-width: 0; align-items: center; gap: 0.4rem; }
  .opp-line { display: flex; min-width: 0; align-items: baseline; gap: 0.25rem; white-space: nowrap; }
  .opp-name { font-size: 0.8125rem; font-weight: 700; }
  .opp-rar { font-size: 0.6875rem; font-weight: 600; flex-shrink: 0; }
  .opp-elem { font-size: 0.625rem; font-weight: 600; flex-shrink: 0; }
</style>
