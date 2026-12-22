<script lang="ts">
  import { ChevronDown } from "@lucide/svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import type { FilterChipOption } from "#lib/components/ui/FilterChipBar.svelte";
  import SearchablePicker from "#lib/components/ui/SearchablePicker.svelte";
  import {
    ELEMENT_COLORS,
    ELEMENT_LABELS,
    getCombatCatalog,
    getCombatOperator,
  } from "#lib/domains/combat/catalog";
  import type { CombatElement } from "#lib/domains/combat/types";
  import type { OperatorId } from "#lib/domains/operators/operators.gen";
  import { compareOperatorsFeaturedFirst } from "#lib/domains/operators/sort";
  import { efDraggable } from "#lib/utils/dnd.svelte";
  import { rarityColorVar } from "#lib/utils/format";

  type ElemFilter = "ALL" | CombatElement;

  const ELEMENT_CHIPS: readonly FilterChipOption<ElemFilter>[] = [
    { key: "ALL", label: "全部" },
    { key: "Physical", label: "物理", color: ELEMENT_COLORS.Physical },
    { key: "Fire", label: "灼热", color: ELEMENT_COLORS.Fire },
    { key: "Pulse", label: "电磁", color: ELEMENT_COLORS.Pulse },
    { key: "Cryst", label: "寒冷", color: ELEMENT_COLORS.Cryst },
    { key: "Natural", label: "自然", color: ELEMENT_COLORS.Natural },
  ];

  let {
    operatorId,
    squadOperatorIds,
    onSelect,
  }: {
    operatorId: OperatorId;
    squadOperatorIds: readonly OperatorId[];
    onSelect: (nextOperatorId: OperatorId) => void;
  } = $props();

  let open = $state(false);
  let query = $state("");
  let elemFilter = $state<ElemFilter>("ALL");

  const currentOp = $derived(getCombatOperator(operatorId));
  const allOps = $derived(
    Object.values(getCombatCatalog().operators).sort(compareOperatorsFeaturedFirst),
  );
  const filteredOps = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return allOps.filter((o) => {
      if (elemFilter !== "ALL" && o.element !== elemFilter) return false;
      if (
        q &&
        !o.name.toLowerCase().includes(q) &&
        !o.enName.toLowerCase().includes(q) &&
        !o.slug.toLowerCase().includes(q)
      ) {
        return false;
      }
      return true;
    });
  });
</script>

<div class="opp-wrap">
  <SearchablePicker
    bind:open
    bind:query
    bind:filter={elemFilter}
    title="切换干员（当前: {currentOp?.name ?? ''}）"
    placeholder="搜索干员名称..."
    emptyText="未找到匹配干员"
    items={filteredOps}
    getKey={(o) => o.id}
    getLabel={(o) => o.name}
    filterChips={ELEMENT_CHIPS}
    selectedKey={operatorId}
    panelClass="opp-popover"
    onSelect={(o) => {
      onSelect(o.id);
      open = false;
      query = "";
    }}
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
                {ELEMENT_LABELS[currentOp.element]}
              </span>
            {/if}
          </span>
        </span>
        <ChevronDown size={13} />
      </button>
    {/snippet}

    {#snippet item({ item: o, active })}
      {const inOther = $derived(!active && squadOperatorIds.includes(o.id))}
      <div
        class={["opp-row", active && "is-cur"]}
        {@attach efDraggable({
          payload: { channel: "combat-operator", operatorName: o.name },
          ghost: { kind: "pill", badge: ELEMENT_LABELS[o.element], label: o.name },
        })}
      >
        <OperatorAvatar name={o.id} size="sm" />
        <span class="ef-trunc opp-row-name">{o.name}</span>
        <span class="opp-row-elem" style:color={ELEMENT_COLORS[o.element]}>
          {ELEMENT_LABELS[o.element]}
        </span>
        <span class="opp-row-rar tabular-nums" style:color={rarityColorVar(o.rarity)}>
          {o.rarity}★
        </span>
        {#if inOther}
          <span class="ef-badge">互换</span>
        {/if}
      </div>
    {/snippet}
  </SearchablePicker>
</div>

<style>
  .opp-wrap { min-width: 0; flex: 1; }
  .opp-trigger {
    display: flex;
    height: 2rem;
    width: 100%;
    align-items: center;
    justify-content: space-between;
    gap: 0.25rem;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 0 0.375rem;
    text-align: left;
    color: var(--ink);
  }
  .opp-trigger:hover { border-color: var(--border-strong); }
  .opp-inner { display: flex; min-width: 0; align-items: center; gap: 0.375rem; }
  .opp-line { display: flex; min-width: 0; align-items: baseline; gap: 0.25rem; white-space: nowrap; }
  .opp-name { font-size: 0.75rem; font-weight: 700; }
  .opp-rar { font-size: 0.6875rem; font-weight: 600; flex-shrink: 0; }
  .opp-elem { font-size: 0.625rem; font-weight: 600; flex-shrink: 0; }
  :global(.opp-popover) { width: 20rem; max-height: 24rem; }
  .opp-row {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    width: 100%;
    border-radius: 4px;
    padding: 0.35rem 0.45rem;
    font-size: 0.75rem;
    color: var(--ink);
    cursor: grab;
  }
  .opp-row:hover { background: var(--surface-subtle); }
  .opp-row.is-cur { background: var(--accent-bg); font-weight: 700; }
  .opp-row-name { flex: 1; font-weight: 600; }
  .opp-row-elem { font-size: 0.6875rem; font-weight: 600; }
  .opp-row-rar { font-size: 0.6875rem; font-weight: 600; }
</style>
