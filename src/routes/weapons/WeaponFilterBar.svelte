<script module lang="ts">
  import type { WeaponObtainSource } from "#lib/domains/weapons/catalog";

  export type WeaponOwnedFilter = "all" | "owned" | "unowned" | "equipped" | "idle";
  export type WeaponRarityFilter = "all" | "6" | "5" | "4" | "3";
  export type WeaponEssenceFilter = "all" | "graduated" | "queued" | "pending";
  export type WeaponSourceFilter = "all" | WeaponObtainSource;
  export type WeaponSortKey = "default" | "level" | "rarity" | "name";
</script>

<script lang="ts">
  import { RotateCcw } from "@lucide/svelte";
  import FilterChipBar, { type FilterChipOption } from "#lib/components/ui/FilterChipBar.svelte";
  import SearchInput from "#lib/components/ui/SearchInput.svelte";
  import SelectMenu from "#lib/components/ui/SelectMenu.svelte";
  import { WEAPON_OBTAIN_SOURCE_META } from "#lib/domains/weapons/catalog";
  import { WEAPON_TYPE_LABEL } from "#lib/utils/format";

  let {
    query,
    ownedFilter = $bindable<WeaponOwnedFilter>("all"),
    rarityFilter = $bindable<WeaponRarityFilter>("all"),
    sourceFilter = $bindable<WeaponSourceFilter>("all"),
    typeFilter = $bindable<string>("all"),
    essenceFilter = $bindable<WeaponEssenceFilter>("all"),
    sortBy = $bindable<WeaponSortKey>("default"),
    onQueryChange,
    onReset,
  }: {
    query: string;
    ownedFilter: WeaponOwnedFilter;
    rarityFilter: WeaponRarityFilter;
    sourceFilter: WeaponSourceFilter;
    typeFilter: string;
    essenceFilter: WeaponEssenceFilter;
    sortBy: WeaponSortKey;
    onQueryChange: (next: string) => void;
    onReset: () => void;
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

  const TYPE_OPTIONS = [
    { value: "all", label: "全部类型" },
    ...Object.entries(WEAPON_TYPE_LABEL).map(([code, label]) => ({
      value: code,
      label,
    })),
  ];

  const SOURCE_OPTIONS: readonly { value: WeaponSourceFilter; label: string }[] = [
    { value: "all", label: "全部来源" },
    { value: "limited_signature", label: WEAPON_OBTAIN_SOURCE_META.limited_signature.label },
    { value: "standard_signature", label: WEAPON_OBTAIN_SOURCE_META.standard_signature.label },
    { value: "battle_pass", label: WEAPON_OBTAIN_SOURCE_META.battle_pass.label },
    { value: "standard", label: WEAPON_OBTAIN_SOURCE_META.standard.label },
    { value: "activity", label: WEAPON_OBTAIN_SOURCE_META.activity.label },
    { value: "explore", label: WEAPON_OBTAIN_SOURCE_META.explore.label },
  ];

  const ESSENCE_OPTIONS: readonly { value: WeaponEssenceFilter; label: string }[] = [
    { value: "all", label: "基质：全部" },
    { value: "graduated", label: "基质：已毕业" },
    { value: "queued", label: "基质：待刷中" },
    { value: "pending", label: "基质：未标毕业" },
  ];

  const SORT_OPTIONS: readonly { value: WeaponSortKey; label: string }[] = [
    { value: "default", label: "排序：默认" },
    { value: "level", label: "排序：练度优先" },
    { value: "rarity", label: "排序：星级优先" },
    { value: "name", label: "排序：名称 A-Z" },
  ];

  const hasActiveFilter = $derived(
    Boolean(query.trim()) ||
      ownedFilter !== "all" ||
      rarityFilter !== "all" ||
      sourceFilter !== "all" ||
      typeFilter !== "all" ||
      essenceFilter !== "all",
  );
</script>

<div class="wf-wrap">
  <div class="wf-top">
    <SearchInput
      value={query}
      size="md"
      allowClear
      ariaLabel="搜索武器"
      placeholder="搜索武器名、专武/月卡/常驻、基质词条或装备干员..."
      class="wf-search"
      oninput={onQueryChange}
    />
    <SelectMenu
      size="md"
      surface="subtle"
      ariaLabel="按武器类型筛选"
      value={typeFilter}
      options={TYPE_OPTIONS}
      class="wf-sel"
      onchange={(v) => (typeFilter = v)}
    />
    <SelectMenu
      size="md"
      surface="subtle"
      ariaLabel="按获取来源筛选"
      value={sourceFilter}
      options={SOURCE_OPTIONS}
      class="wf-sel"
      onchange={(v) => (sourceFilter = v)}
    />
    <SelectMenu
      size="md"
      surface="subtle"
      ariaLabel="武器排序方式"
      value={sortBy}
      options={SORT_OPTIONS}
      class="wf-sel"
      onchange={(v) => (sortBy = v)}
    />
  </div>

  <div class="wf-chips">
    <FilterChipBar bind:value={ownedFilter} options={OWNED_OPTIONS} wrap ariaLabel="按持有与装备状态筛选" />
    <span class="ef-vdiv wf-sep" aria-hidden="true"></span>
    <FilterChipBar bind:value={rarityFilter} options={RARITY_OPTIONS} wrap ariaLabel="按星级筛选" />
    <span class="ef-vdiv wf-sep" aria-hidden="true"></span>
    <SelectMenu
      size="sm"
      surface="subtle"
      ariaLabel="按基质状态筛选"
      value={essenceFilter}
      options={ESSENCE_OPTIONS}
      onchange={(v) => (essenceFilter = v)}
    />
    {#if hasActiveFilter}
      <button type="button" class="ef-btn ef-btn--xs ef-btn--ghost wf-reset" onclick={onReset}>
        <RotateCcw size={11} /><span>清空筛选</span>
      </button>
    {/if}
  </div>
</div>

<style>
  .wf-wrap { display: flex; flex-direction: column; gap: 0.45rem; }
  .wf-top { display: flex; flex-wrap: wrap; align-items: center; gap: 0.45rem; }
  .wf-top :global(.wf-search) { flex: 1 0 100%; min-width: 0; }
  @media (min-width: 640px) {
    .wf-top :global(.wf-search) { flex: 1 1 14rem; min-width: 14rem; }
  }
  @media (max-width: 639px) {
    .wf-top :global(.wf-sel) { flex: 1 1 calc(33.33% - 0.35rem); min-width: 6.25rem; height: 2.25rem; }
  }
  .wf-chips { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem 0.5rem; }
  .wf-sep { display: none; }
  @media (min-width: 640px) { .wf-sep { display: inline-block; } }
  .wf-reset { margin-left: auto; }
</style>
