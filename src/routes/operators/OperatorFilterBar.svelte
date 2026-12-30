<script module lang="ts">
  export type OwnedFilter = "all" | "owned" | "unowned" | "planned";
  export type RarityFilter = "all" | "6" | "5" | "4";
  export type OperatorSortKey = "default" | "rarity" | "level" | "planned" | "element";
</script>

<script lang="ts">
  import { RotateCcw } from "@lucide/svelte";
  import FilterChipBar, { type FilterChipOption } from "#lib/components/ui/FilterChipBar.svelte";
  import SearchInput from "#lib/components/ui/SearchInput.svelte";
  import SelectMenu from "#lib/components/ui/SelectMenu.svelte";
  import { ELEMENT_COLORS } from "#lib/domains/combat/catalog";

  let {
    query,
    ownedFilter = $bindable<OwnedFilter>("all"),
    rarityFilter = $bindable<RarityFilter>("all"),
    elementFilter = $bindable<string>("all"),
    roomFilter = $bindable<string>("all"),
    sortBy = $bindable<OperatorSortKey>("default"),
    onQueryChange,
    onReset,
  }: {
    query: string;
    ownedFilter: OwnedFilter;
    rarityFilter: RarityFilter;
    elementFilter: string;
    roomFilter: string;
    sortBy: OperatorSortKey;
    onQueryChange: (next: string) => void;
    onReset: () => void;
  } = $props();

  const OWNED_OPTIONS: readonly FilterChipOption<OwnedFilter>[] = [
    { key: "all", label: "全部" },
    { key: "owned", label: "已持有" },
    { key: "unowned", label: "未持有" },
    { key: "planned", label: "养成中" },
  ];

  const RARITY_OPTIONS: readonly FilterChipOption<RarityFilter>[] = [
    { key: "all", label: "全星级" },
    { key: "6", label: "6★", color: "var(--rarity-6)" },
    { key: "5", label: "5★", color: "var(--rarity-5)" },
    { key: "4", label: "4★", color: "var(--rarity-4)" },
  ];

  const ELEMENT_OPTIONS: readonly FilterChipOption<string>[] = [
    { key: "all", label: "全属性" },
    { key: "Physical", label: "物理", color: ELEMENT_COLORS.Physical },
    { key: "Fire", label: "灼热", color: ELEMENT_COLORS.Fire },
    { key: "Cryst", label: "寒冷", color: ELEMENT_COLORS.Cryst },
    { key: "Pulse", label: "电磁", color: ELEMENT_COLORS.Pulse },
    { key: "Natural", label: "自然", color: ELEMENT_COLORS.Natural },
  ];

  const ROOM_OPTIONS = [
    { value: "all", label: "全部舱室" },
    { value: "总控中枢", label: "总控中枢" },
    { value: "会客室", label: "会客室" },
    { value: "制造舱", label: "制造舱" },
    { value: "培养舱", label: "培养舱" },
  ] as const;

  const SORT_OPTIONS: readonly { value: OperatorSortKey; label: string }[] = [
    { value: "default", label: "排序：默认" },
    { value: "level", label: "排序：练度优先" },
    { value: "rarity", label: "排序：星级优先" },
    { value: "planned", label: "排序：养成优先" },
    { value: "element", label: "排序：属性分组" },
  ];

  const hasActiveFilter = $derived(
    Boolean(query.trim()) ||
      ownedFilter !== "all" ||
      rarityFilter !== "all" ||
      elementFilter !== "all" ||
      roomFilter !== "all",
  );
</script>

<div class="rf-wrap">
  <div class="rf-top">
    <SearchInput
      value={query}
      size="md"
      allowClear
      ariaLabel="搜索干员"
      placeholder="搜索干员名、职业、武器类型或基建舱室..."
      class="rf-search"
      oninput={onQueryChange}
    />
    <SelectMenu
      size="md"
      surface="subtle"
      ariaLabel="按基建舱室筛选"
      value={roomFilter}
      options={ROOM_OPTIONS}
      class="rf-sel"
      onchange={(v) => (roomFilter = v)}
    />
    <SelectMenu
      size="md"
      surface="subtle"
      ariaLabel="干员排序方式"
      value={sortBy}
      options={SORT_OPTIONS}
      class="rf-sel"
      onchange={(v) => (sortBy = v)}
    />
  </div>

  <div class="rf-chips">
    <FilterChipBar bind:value={ownedFilter} options={OWNED_OPTIONS} wrap ariaLabel="按持有状态筛选" />
    <span class="ef-vdiv rf-sep" aria-hidden="true"></span>
    <FilterChipBar bind:value={rarityFilter} options={RARITY_OPTIONS} wrap ariaLabel="按星级筛选" />
    <span class="ef-vdiv rf-sep" aria-hidden="true"></span>
    <FilterChipBar bind:value={elementFilter} options={ELEMENT_OPTIONS} wrap ariaLabel="按属性筛选" />
    {#if hasActiveFilter}
      <button type="button" class="ef-btn ef-btn--xs ef-btn--ghost rf-reset" onclick={onReset}>
        <RotateCcw size={11} /><span>清空筛选</span>
      </button>
    {/if}
  </div>
</div>

<style>
  .rf-wrap { display: flex; flex-direction: column; gap: 0.45rem; }
  .rf-top { display: flex; flex-wrap: wrap; align-items: center; gap: 0.45rem; }
  .rf-top :global(.rf-search) { flex: 1 0 100%; min-width: 0; }
  @media (min-width: 640px) {
    .rf-top :global(.rf-search) { flex: 1 1 14rem; min-width: 14rem; }
  }
  @media (max-width: 639px) {
    .rf-top :global(.rf-sel) { flex: 1 1 calc(50% - 0.25rem); height: 2.25rem; }
  }
  .rf-chips { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem 0.5rem; }
  .rf-sep { display: none; }
  @media (min-width: 640px) { .rf-sep { display: inline-block; } }
  .rf-reset { margin-left: auto; }
</style>
