<script module lang="ts">
  export type WeaponOwnedFilter = "all" | "owned" | "unowned" | "equipped" | "idle";
  export type WeaponRarityFilter = "all" | "6" | "5" | "4" | "3";
  export type WeaponEssenceFilter = "all" | "graduated" | "queued" | "pending";
</script>

<script lang="ts">
  import FilterChipBar, { type FilterChipOption } from "#lib/components/ui/FilterChipBar.svelte";
  import SearchInput from "#lib/components/ui/SearchInput.svelte";
  import SelectMenu from "#lib/components/ui/SelectMenu.svelte";
  import { WEAPON_TYPE_LABEL } from "#lib/utils/format";

  let {
    query,
    ownedFilter = $bindable<WeaponOwnedFilter>("all"),
    rarityFilter = $bindable<WeaponRarityFilter>("all"),
    typeFilter = $bindable<string>("all"),
    essenceFilter = $bindable<WeaponEssenceFilter>("all"),
    onQueryChange,
  }: {
    query: string;
    ownedFilter: WeaponOwnedFilter;
    rarityFilter: WeaponRarityFilter;
    typeFilter: string;
    essenceFilter: WeaponEssenceFilter;
    onQueryChange: (next: string) => void;
  } = $props();

  const OWNED_OPTIONS: readonly FilterChipOption<WeaponOwnedFilter>[] = [
    { key: "all", label: "全部" },
    { key: "owned", label: "已持有" },
    { key: "unowned", label: "未持有" },
    { key: "equipped", label: "已装备" },
    { key: "idle", label: "闲置" },
  ];

  const RARITY_OPTIONS: readonly FilterChipOption<WeaponRarityFilter>[] = [
    { key: "all", label: "全星级" },
    { key: "6", label: "6★", color: "var(--rarity-6)" },
    { key: "5", label: "5★", color: "var(--rarity-5)" },
    { key: "4", label: "4★", color: "var(--rarity-4)" },
    { key: "3", label: "3★", color: "var(--cat-op)" },
  ];

  const ESSENCE_OPTIONS: readonly FilterChipOption<WeaponEssenceFilter>[] = [
    { key: "all", label: "全部基质" },
    { key: "graduated", label: "已毕业" },
    { key: "queued", label: "联刷中" },
    { key: "pending", label: "未毕业" },
  ];

  const TYPE_OPTIONS = [
    { value: "all", label: "全部武器类型" },
    ...Object.entries(WEAPON_TYPE_LABEL).map(([code, label]) => ({
      value: code,
      label,
    })),
  ];
</script>

<div class="wf-wrap">
  <div class="wf-top">
    <SearchInput
      value={query}
      size="md"
      allowClear
      ariaLabel="搜索武器"
      placeholder="搜索武器名、基质词条、专武或装备干员..."
      class="wf-search"
      oninput={onQueryChange}
    />
    <SelectMenu
      size="md"
      surface="subtle"
      ariaLabel="按武器类型筛选"
      value={typeFilter}
      options={TYPE_OPTIONS}
      class="wf-type-sel"
      onchange={(v) => (typeFilter = v)}
    />
  </div>

  <div class="wf-chips">
    <FilterChipBar bind:value={ownedFilter} options={OWNED_OPTIONS} wrap ariaLabel="按持有与装备状态筛选" />
    <span class="ef-vdiv wf-sep" aria-hidden="true"></span>
    <FilterChipBar bind:value={rarityFilter} options={RARITY_OPTIONS} wrap ariaLabel="按星级筛选" />
    <span class="ef-vdiv wf-sep" aria-hidden="true"></span>
    <FilterChipBar bind:value={essenceFilter} options={ESSENCE_OPTIONS} wrap ariaLabel="按基质状态筛选" />
  </div>
</div>

<style>
  .wf-wrap { display: flex; flex-direction: column; gap: 0.5rem; }
  .wf-top { display: flex; flex-wrap: wrap; align-items: center; gap: 0.5rem; }
  :global(.wf-search) { flex: 1; min-width: 13rem; }
  @media (max-width: 639px) { :global(.wf-type-sel) { height: 2.25rem; } }
  .wf-chips { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem 0.5rem; }
  .wf-sep { display: none; }
  @media (min-width: 640px) { .wf-sep { display: inline-block; } }
</style>
