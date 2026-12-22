<script lang="ts">
  import {
    COMBAT_CATALOG,
    ELEMENT_COLORS,
    ELEMENT_LABELS,
    type CombatElement,
  } from "#lib/combat";
  import { ALL_ATLAS_OPERATOR_IDS } from "#lib/operator-atlas";
  import type { OperatorId } from "#lib/operators.gen";
  import { account } from "#stores/account.svelte";
  import {
    OperatorAvatar,
    rarityColorVar,
    SearchInput,
    SegmentedControl,
    WEAPON_TYPE_LABEL,
  } from "#ui/index";

  let {
    selectedOperatorId,
    onPick,
  }: {
    selectedOperatorId: OperatorId;
    onPick: (id: OperatorId) => void;
  } = $props();

  const ELEMENT_OPTIONS: readonly { value: "ALL" | CombatElement; label: string }[] = [
    { value: "ALL", label: "全部" },
    { value: "Physical", label: "物理" },
    { value: "Fire", label: "灼热" },
    { value: "Pulse", label: "电磁" },
    { value: "Cryst", label: "寒冷" },
    { value: "Natural", label: "自然" },
  ];

  const RARITY_OPTIONS = [
    { value: 0, label: "全部" },
    { value: 6, label: "6★" },
    { value: 5, label: "5★" },
    { value: 4, label: "4★" },
  ] as const;

  const OWNED_OPTIONS = [
    { value: "all", label: "全部" },
    { value: "owned", label: "已持有" },
    { value: "unowned", label: "未持有" },
  ] as const;

  let query = $state("");
  let elemFilter = $state<"ALL" | CombatElement>("ALL");
  let rarityFilter = $state<number>(0);
  let ownedFilter = $state<"all" | "owned" | "unowned">("all");

  const filteredIds = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return ALL_ATLAS_OPERATOR_IDS.filter((id) => {
      const op = COMBAT_CATALOG.operators[id];
      if (!op) return false;
      const isOwned = Boolean(account.profileRoster[op.name]?.owned);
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

  <div class="dir-elems">
    {#each ELEMENT_OPTIONS as opt (opt.value)}
      <button
        type="button"
        class={["dir-elem-btn", elemFilter === opt.value && "is-active"]}
        onclick={() => (elemFilter = opt.value)}
      >
        {opt.label}
      </button>
    {/each}
  </div>

  <div class="dir-segs">
    <SegmentedControl value={rarityFilter} options={RARITY_OPTIONS} ariaLabel="按星级筛选" onchange={(v) => (rarityFilter = v)} />
    <SegmentedControl value={ownedFilter} options={OWNED_OPTIONS} ariaLabel="按持有状态筛选" onchange={(v) => (ownedFilter = v)} />
  </div>

  <div class="dir-count tabular-nums">匹配 {filteredIds.length} / {ALL_ATLAS_OPERATOR_IDS.length} 名</div>

  <div class="dir-list">
    {#if filteredIds.length === 0}
      <div class="ef-empty">没有匹配的干员</div>
    {:else}
      {#each filteredIds as id (id)}
        {const op = $derived(COMBAT_CATALOG.operators[id]!)}
        {const active = $derived(id === selectedOperatorId)}
        {const owned = $derived(Boolean(account.profileRoster[op.name]?.owned))}
        <button
          type="button"
          class={["dir-item", active && "is-active"]}
          onclick={() => onPick(id)}
        >
          <OperatorAvatar name={op.name} size="sm" />
          <div class="dir-item-info">
            <div class="dir-item-top">
              <span class="ef-trunc dir-item-name">{op.name}</span>
              <span class="dir-item-rarity tabular-nums" style:color={rarityColorVar(op.rarity)}>{op.rarity}★</span>
            </div>
            <div class="dir-item-sub">
              <span style:color={ELEMENT_COLORS[op.element]}>{ELEMENT_LABELS[op.element]}</span>
              <span>{WEAPON_TYPE_LABEL[op.weaponType] ?? ""}</span>
            </div>
          </div>
          {#if owned}
            <span class="dir-owned-dot" title="名册已持有"></span>
          {/if}
        </button>
      {/each}
    {/if}
  </div>
</div>

<style>
  .dir-root { display: flex; flex-direction: column; gap: 0.55rem; min-height: 0; flex: 1; }
  .dir-elems { display: flex; flex-wrap: wrap; gap: 0.25rem; }
  .dir-elem-btn {
    padding: 0.22rem 0.5rem; border-radius: 4px; border: 0;
    background: var(--surface-subtle); color: var(--ink-muted);
    font-size: 0.6875rem; font-weight: 600;
  }
  .dir-elem-btn:hover { color: var(--ink); }
  .dir-elem-btn.is-active { background: var(--ink); color: var(--surface); }
  .dir-segs { display: flex; flex-wrap: wrap; gap: 0.35rem; }
  .dir-count { font-size: 0.6875rem; color: var(--ink-muted); }
  .dir-list {
    display: flex; flex-direction: column; gap: 0.2rem;
    flex: 1; min-height: 0; overflow-y: auto; overscroll-behavior: contain; padding-right: 2px;
  }
  @media (min-width: 1024px) { .dir-list { max-height: calc(100vh - 280px); } }
  .dir-item {
    display: flex; align-items: center; gap: 0.5rem; width: 100%;
    padding: 0.375rem 0.5rem; border-radius: 6px;
    border: 1px solid transparent; background: transparent; text-align: left;
  }
  .dir-item:hover { border-color: var(--border); background: var(--surface-subtle); }
  .dir-item.is-active { border-color: var(--ink); background: color-mix(in srgb, var(--accent-bg) 55%, transparent); }
  .dir-item-info { flex: 1; min-width: 0; }
  .dir-item-top { display: flex; align-items: center; gap: 0.25rem; }
  .dir-item-name { font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  .dir-item-rarity { font-size: 0.65rem; font-weight: 700; flex-shrink: 0; }
  .dir-item-sub { display: flex; align-items: center; gap: 0.375rem; font-size: 0.65rem; color: var(--ink-muted); }
  .dir-owned-dot { width: 6px; height: 6px; border-radius: 999px; background: var(--ok); flex-shrink: 0; }
</style>
