<script lang="ts">
  import { ELEMENT_COLORS } from "#lib/domains/combat/catalog";
  import FilterChipBar, { type FilterChipOption } from "#lib/components/ui/FilterChipBar.svelte";
  import SearchInput from "#lib/components/ui/SearchInput.svelte";
  import SelectMenu from "#lib/components/ui/SelectMenu.svelte";

  export type OwnedFilter = "all" | "owned" | "unowned";
  export type RarityFilter = "all" | "6" | "5" | "4";

  let {
    query,
    ownedFilter = $bindable<OwnedFilter>("all"),
    rarityFilter = $bindable<RarityFilter>("all"),
    elementFilter = $bindable<string>("all"),
    roomFilter = $bindable<string>("all"),
    onQueryChange,
  }: {
    query: string;
    ownedFilter: OwnedFilter;
    rarityFilter: RarityFilter;
    elementFilter: string;
    roomFilter: string;
    onQueryChange: (next: string) => void;
  } = $props();

  const OWNED_OPTIONS: readonly FilterChipOption<OwnedFilter>[] = [
    { key: "all", label: "全部" },
    { key: "owned", label: "已持有" },
    { key: "unowned", label: "未持有" },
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
      class="rf-room-sel"
      onchange={(v) => (roomFilter = v)}
    />
  </div>

  <div class="rf-chips">
    <FilterChipBar bind:value={ownedFilter} options={OWNED_OPTIONS} wrap ariaLabel="按持有状态筛选" />
    <span class="ef-vdiv rf-sep" aria-hidden="true"></span>
    <FilterChipBar bind:value={rarityFilter} options={RARITY_OPTIONS} wrap ariaLabel="按星级筛选" />
    <span class="ef-vdiv rf-sep" aria-hidden="true"></span>
    <FilterChipBar bind:value={elementFilter} options={ELEMENT_OPTIONS} wrap ariaLabel="按属性筛选" />
  </div>
</div>

<style>
  .rf-wrap { display: flex; flex-direction: column; gap: 0.5rem; }
  .rf-top { display: flex; flex-wrap: wrap; align-items: center; gap: 0.5rem; }
  :global(.rf-search) { flex: 1; min-width: 13rem; }
  @media (max-width: 639px) { :global(.rf-room-sel) { height: 2.25rem; } }
  .rf-chips { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem 0.5rem; }
  .rf-sep { display: none; }
  @media (min-width: 640px) { .rf-sep { display: inline-block; } }
</style>
