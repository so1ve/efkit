<script lang="ts">
  import { ELEMENT_COLORS, ELEMENT_LABELS, getCombatCatalog } from "#lib/domains/combat/catalog";
  import type { CombatElement } from "#lib/domains/combat/types";
  import { getAllAtlasOperatorIds } from "#lib/domains/operators/atlas";
  import type { OperatorId } from "#lib/domains/operators/operators.gen";
  import { operatorAtlasHref } from "#lib/routes";
  import { rosterStore } from "#lib/stores/roster.svelte";
  import FilterChipBar, { type FilterChipOption } from "#lib/components/ui/FilterChipBar.svelte";
  import SearchInput from "#lib/components/ui/SearchInput.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import { rarityColorVar, WEAPON_TYPE_LABEL } from "#lib/utils/format";

  type ElementFilter = "ALL" | CombatElement;

  let {
    selectedOperatorId,
    onNavigate,
  }: {
    selectedOperatorId: OperatorId;
    onNavigate?: () => void;
  } = $props();

  const ELEMENT_CHIPS: readonly FilterChipOption<ElementFilter>[] = [
    { key: "ALL", label: "全部" },
    { key: "Physical", label: "物理", color: ELEMENT_COLORS.Physical },
    { key: "Fire", label: "灼热", color: ELEMENT_COLORS.Fire },
    { key: "Pulse", label: "电磁", color: ELEMENT_COLORS.Pulse },
    { key: "Cryst", label: "寒冷", color: ELEMENT_COLORS.Cryst },
    { key: "Natural", label: "自然", color: ELEMENT_COLORS.Natural },
  ];

  const RARITY_OPTIONS = [
    { value: 0, label: "全部" },
    { value: 6, label: "6★" },
    { value: 5, label: "5★" },
    { value: 4, label: "4★" },
  ] as const;

  const OWNED_OPTIONS = [
    { value: "all" as const, label: "全部" },
    { value: "owned" as const, label: "已持有" },
    { value: "unowned" as const, label: "未持有" },
  ];

  let query = $state("");
  let elemFilter = $state<ElementFilter>("ALL");
  let rarityFilter = $state(0);
  let ownedFilter = $state<"all" | "owned" | "unowned">("all");

  const allIds = $derived(getAllAtlasOperatorIds());
  const combatOps = $derived(getCombatCatalog().operators);

  const filteredIds = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return allIds.filter((id) => {
      const op = combatOps[id];
      if (!op) return false;
      const isOwned = Boolean(rosterStore.roster[id]?.owned);
      if (elemFilter !== "ALL" && op.element !== elemFilter) return false;
      if (rarityFilter > 0 && op.rarity !== rarityFilter) return false;
      if (ownedFilter === "owned" && !isOwned) return false;
      if (ownedFilter === "unowned" && isOwned) return false;
      if (!q) return true;
      const hay = `${op.name} ${op.enName} ${ELEMENT_LABELS[op.element]} ${
        WEAPON_TYPE_LABEL[op.weaponType] ?? ""
      }`.toLowerCase();
      return hay.includes(q);
    });
  });
</script>

<div class="dir-root">
  <SearchInput bind:value={query} allowClear placeholder="搜索干员、属性或武器..." />

  <FilterChipBar bind:value={elemFilter} options={ELEMENT_CHIPS} wrap ariaLabel="按属性筛选干员" />

  <div class="dir-segs">
    <SegmentedControl
      value={rarityFilter}
      options={RARITY_OPTIONS}
      ariaLabel="按星级筛选"
      onchange={(v) => (rarityFilter = v)}
    />
    <SegmentedControl
      value={ownedFilter}
      options={OWNED_OPTIONS}
      ariaLabel="按持有状态筛选"
      onchange={(v) => (ownedFilter = v)}
    />
  </div>

  <div class="dir-count tabular-nums">匹配 {filteredIds.length} / {allIds.length} 名</div>

  <div class="dir-list">
    {#if filteredIds.length === 0}
      <div class="ef-empty">没有匹配的干员</div>
    {:else}
      {#each filteredIds as id (id)}
        {const op = $derived(combatOps[id]!)}
        {const active = $derived(id === selectedOperatorId)}
        {const owned = $derived(Boolean(rosterStore.roster[id]?.owned))}
        <a
          href={operatorAtlasHref(id)}
          class={["dir-item", active && "is-active"]}
          aria-current={active ? "page" : undefined}
          onclick={() => onNavigate?.()}
        >
          <OperatorAvatar name={id} size="sm" />
          <div class="dir-item-info">
            <div class="dir-item-top">
              <span class="ef-trunc dir-item-name">{op.name}</span>
              <span class="dir-item-rarity tabular-nums" style:color={rarityColorVar(op.rarity)}>
                {op.rarity}★
              </span>
            </div>
            <div class="dir-item-sub">
              <span style:color={ELEMENT_COLORS[op.element]}>{ELEMENT_LABELS[op.element]}</span>
              <span>{WEAPON_TYPE_LABEL[op.weaponType] ?? ""}</span>
            </div>
          </div>
          {#if owned}
            <span class="dir-owned-dot" title="名册已持有"></span>
          {/if}
        </a>
      {/each}
    {/if}
  </div>
</div>

<style>
  .dir-root { display: flex; flex-direction: column; gap: 0.55rem; min-height: 0; flex: 1; }
  .dir-segs { display: flex; flex-wrap: wrap; gap: 0.35rem; }
  .dir-count { font-size: 0.6875rem; color: var(--ink-muted); }
  .dir-list { display: flex; flex-direction: column; gap: 0.2rem; flex: 1; min-height: 0; overflow-y: auto; overscroll-behavior: contain; padding-right: 2px; }
  @media (min-width: 1024px) { .dir-list { max-height: calc(100vh - 280px); } }
  .dir-item { display: flex; align-items: center; gap: 0.5rem; width: 100%; padding: 0.375rem 0.5rem; border-radius: 6px; border: 1px solid transparent; background: transparent; text-align: left; }
  .dir-item:hover { border-color: var(--border); background: var(--surface-subtle); }
  .dir-item.is-active { border-color: var(--ink); background: color-mix(in srgb, var(--accent-bg) 55%, transparent); }
  .dir-item-info { flex: 1; min-width: 0; }
  .dir-item-top { display: flex; align-items: center; gap: 0.25rem; }
  .dir-item-name { font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  .dir-item-rarity { font-size: 0.65rem; font-weight: 700; flex-shrink: 0; }
  .dir-item-sub { display: flex; align-items: center; gap: 0.375rem; font-size: 0.65rem; color: var(--ink-muted); }
  .dir-owned-dot { width: 6px; height: 6px; border-radius: 999px; background: var(--ok); flex-shrink: 0; }
</style>
