<script module lang="ts">
  export type WeaponPickerFilter = "roster" | "6" | "5" | "4" | "all";
</script>

<script lang="ts">
  import { Check, Plus } from "@lucide/svelte";
  import { getAllEssenceWeapons, termName, type EssenceWeapon } from "#lib/domains/essence/catalog";
  import { OPERATOR_META } from "#lib/domains/operators/operators.gen";
  import { essenceStore } from "#lib/stores/essence.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import type { FilterChipOption } from "#lib/components/ui/FilterChipBar.svelte";
  import SearchablePicker from "#lib/components/ui/SearchablePicker.svelte";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { efDraggable } from "#lib/utils/dnd.svelte";
  import { rarityColorVar, WEAPON_TYPE_LABEL } from "#lib/utils/format";

  let {
    open = $bindable(false),
    filter = $bindable<WeaponPickerFilter>("6"),
    rosterWeaponSet,
    selectedSet,
  }: {
    open?: boolean;
    filter?: WeaponPickerFilter;
    rosterWeaponSet: ReadonlySet<string>;
    selectedSet: ReadonlySet<string>;
  } = $props();

  let query = $state("");

  const allWeapons = $derived(getAllEssenceWeapons());

  const filterChips = $derived<readonly FilterChipOption<WeaponPickerFilter>[]>([
    ...(rosterWeaponSet.size > 0
      ? [{ key: "roster" as const, label: "名册已配", count: rosterWeaponSet.size }]
      : []),
    { key: "6", label: "6★" },
    { key: "5", label: "5★" },
    { key: "4", label: "4★" },
    { key: "all", label: "全部", count: allWeapons.length },
  ]);

  const filteredWeapons = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return allWeapons.filter((w) => {
      if (filter === "roster" && !rosterWeaponSet.has(w.id)) return false;
      if (filter === "6" && w.rarity !== 6) return false;
      if (filter === "5" && w.rarity !== 5) return false;
      if (filter === "4" && w.rarity !== 4) return false;
      if (!q) return true;
      const hay = `${w.name} ${w.signatureFor.map((id) => OPERATOR_META[id].name).join(" ")} ${w.recommendedFor
        .map((id) => OPERATOR_META[id].name)
        .join(" ")} ${w.terms.map(termName).join(" ")}`.toLowerCase();
      return hay.includes(q);
    });
  });

  const missingFilteredIds = $derived(
    filteredWeapons.map((w) => w.id).filter((id) => !selectedSet.has(id)),
  );

  function handleSelect(weapon: EssenceWeapon) {
    essenceStore.toggleSelected(weapon.id);
  }
</script>

<SearchablePicker
  bind:open
  bind:query
  bind:filter
  title="添加待刷基质武器"
  placeholder="搜索武器名、适配干员或词条..."
  emptyText="未找到匹配武器"
  items={filteredWeapons}
  getKey={(w) => w.id}
  getLabel={(w) => w.name}
  {filterChips}
  showDesktopHeader={true}
  align="end"
  panelClass="ewp-popover"
  onSelect={handleSelect}
>
  {#snippet trigger({ props })}
    <button
      {...props}
      type="button"
      class={["ef-btn ef-btn--sm", open ? "ef-btn--primary" : "ef-btn--dark"]}
    >
      {#if open}
        <Check size={13} /><span>完成点选</span>
      {:else}
        <Plus size={13} /><span>添加武器</span>
      {/if}
    </button>
  {/snippet}

  {#snippet item({ item: w })}
    {const picked = $derived(selectedSet.has(w.id))}
    {const pic = $derived(getWeaponPicture(w.icon))}
    <div
      class={["ewp-row", picked && "is-picked"]}
      {@attach efDraggable({
        payload: { channel: "essence-weapon", mode: "add", weaponId: w.id, weaponName: w.name },
        ghost: { kind: "pill", badge: "+基质", label: w.name, iconUrl: pic?.img.src },
      })}
    >
      <div class="ewp-box" style:border-bottom-color={rarityColorVar(w.rarity)}>
        <EnhancedImg picture={pic} alt={w.name} class="ewp-img" />
      </div>
      <div class="ewp-meta">
        <div class="ewp-name">
          <strong class="ef-trunc">{w.name}</strong>
          <span class="tabular-nums" style:color={rarityColorVar(w.rarity)}>{w.rarity}★</span>
          <span class="ewp-muted">{WEAPON_TYPE_LABEL[w.weaponType] ?? ""}</span>
        </div>
        <div class="ewp-muted ef-trunc">{w.terms.map(termName).join(" + ")}</div>
      </div>
      <span class={["ef-badge", picked && "ewp-picked-badge"]}>
        {picked ? "已选" : "加入"}
      </span>
    </div>
  {/snippet}

  {#snippet footer()}
    <span class="ewp-muted tabular-nums">匹配 {filteredWeapons.length} 把武器</span>
    <div class="ewp-foot-btns">
      {#if missingFilteredIds.length > 0}
        <button
          type="button"
          class="ef-btn ef-btn--xs"
          onclick={() => essenceStore.mergeWeapons(missingFilteredIds)}
        >
          <Plus size={11} /><span>并入筛选 (+{missingFilteredIds.length})</span>
        </button>
      {/if}
      <button type="button" class="ef-btn ef-btn--xs ef-btn--dark" onclick={() => (open = false)}>
        完成
      </button>
    </div>
  {/snippet}
</SearchablePicker>

<style>
  :global(.ewp-popover) { width: min(25rem, calc(100vw - 1.5rem)); max-height: min(480px, 78vh); }
  .ewp-row { display: flex; align-items: center; gap: 0.5rem; width: 100%; padding: 0.4rem 0.5rem; border-radius: 4px; font-size: 0.75rem; color: var(--ink); }
  .ewp-row:hover { background: var(--surface-subtle); }
  .ewp-row.is-picked { background: var(--accent-bg); }
  .ewp-box { display: flex; align-items: center; justify-content: center; width: 1.85rem; height: 1.85rem; padding: 2px; flex-shrink: 0; border-radius: 4px; border: 1px solid var(--border); border-bottom-width: 2px; background: var(--surface-subtle); }
  :global(.ewp-img) { width: 100%; height: 100%; object-fit: contain; }
  .ewp-meta { flex: 1; min-width: 0; }
  .ewp-name { display: flex; align-items: center; gap: 0.35rem; }
  .ewp-muted { font-size: 0.65rem; color: var(--ink-muted); }
  .ewp-picked-badge { background: var(--ink); border-color: var(--ink); color: var(--surface); }
  .ewp-foot-btns { display: flex; align-items: center; gap: 0.3rem; }
</style>
