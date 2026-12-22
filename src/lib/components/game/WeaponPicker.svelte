<script lang="ts">
  import { ChevronDown } from "@lucide/svelte";
  import {
    getEssenceCatalog,
    isEssenceCatalogLoaded,
    shortPrimName,
    termName,
  } from "#lib/domains/essence/catalog";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
  import {
    getPlannerCatalog,
    getPlannerOperator,
    weaponsForOperator,
    type CatalogWeapon,
  } from "#lib/domains/planner/catalog";
  import { getWeaponPicture } from "#lib/utils/assets/weapons";
  import { efDraggable } from "#lib/utils/dnd.svelte";
  import { rarityColorVar, WEAPON_TYPE_LABEL } from "#lib/utils/format";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import SearchablePicker from "#lib/components/ui/SearchablePicker.svelte";

  let {
    operatorId,
    weaponId,
    fullWidth = false,
    surface = "raised",
    compactTrigger = false,
    borderless = false,
    onchange,
  }: {
    operatorId: OperatorId;
    weaponId: string;
    fullWidth?: boolean;
    surface?: "raised" | "subtle";
    compactTrigger?: boolean;
    borderless?: boolean;
    onchange: (nextWeaponId: string) => void;
  } = $props();

  let open = $state(false);
  let query = $state("");

  const operatorLabel = $derived(OPERATOR_META[operatorId].name);
  const op = $derived(getPlannerOperator(operatorId));
  const recIds = $derived(new Set(op?.recommendedWeapons ?? []));
  const signatureId = $derived(op?.recommendedWeapons?.[0] ?? "");
  const options = $derived(weaponsForOperator(operatorId));
  const selected = $derived<CatalogWeapon | undefined>(
    getPlannerCatalog().weapons[weaponId] ?? options[0],
  );
  const essenceWeapons = $derived(
    isEssenceCatalogLoaded() ? getEssenceCatalog().weapons : null,
  );

  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return options;
    return options.filter((w) => {
      const ew = essenceWeapons?.[w.id];
      const termStr = ew
        ? `${ew.terms.map(termName).join(" ")} ${ew.specialtySkill}`
        : "";
      return `${w.name} ${termStr}`.toLowerCase().includes(q);
    });
  });
</script>

<div class={fullWidth ? "wp-wrap wp-wrap--full" : "wp-wrap"}>
  <SearchablePicker
    bind:open
    bind:query
    title="{operatorLabel} 选择武器"
    placeholder="搜索{WEAPON_TYPE_LABEL[op?.weaponType ?? 1] ?? '武器'}或词条..."
    emptyText="未找到匹配武器"
    items={filtered}
    getKey={(w) => w.id}
    getLabel={(w) => w.name}
    selectedKey={selected?.id ?? ""}
    panelClass="wp-popover"
    onSelect={(w) => {
      onchange(w.id);
      open = false;
      query = "";
    }}
  >
    {#snippet trigger({ props })}
      <button
        {...props}
        type="button"
        class={[
          `wp-trigger wp-trigger--${surface}`,
          fullWidth && "is-full",
          compactTrigger && "is-compact",
          borderless && "is-borderless",
        ]}
      >
        <span class="wp-trigger-inner">
          {#if selected}
            <EnhancedImg
              picture={getWeaponPicture(selected.icon)}
              alt={selected.name}
              class="wp-trigger-icon"
            />
          {/if}
          <span class="wp-name ef-trunc">
            {selected ? selected.name : "选择武器"}
          </span>
          {#if selected}
            <span class="wp-rarity tabular-nums" style:color={rarityColorVar(selected.rarity)}>
              {selected.rarity}★
            </span>
          {/if}
          {#if !compactTrigger && selected && selected.id === signatureId}
            <span class="ef-badge ef-badge--accent">首推</span>
          {:else if !compactTrigger && selected && recIds.has(selected.id)}
            <span class="ef-badge">适配</span>
          {/if}
        </span>
        <span class={["wp-chev", open && "is-open"]}><ChevronDown size={14} /></span>
      </button>
    {/snippet}

    {#snippet item({ item: w, active })}
      {const isSig = $derived(w.id === signatureId)}
      {const isRec = $derived(recIds.has(w.id))}
      {const ew = $derived(essenceWeapons?.[w.id])}
      {const statLine = $derived(
        ew ? `${shortPrimName(ew.terms[0])} / ${shortPrimName(ew.terms[1])} / ${ew.specialtySkill}` : "",
      )}
      <div
        class={["wp-item", active && "is-active"]}
        {@attach efDraggable({
          payload: {
            channel: "combat-weapon",
            weaponId: w.id,
            weaponName: w.name,
            weaponType: w.weaponType,
          },
          ghost: { kind: "pill", badge: "武器", label: w.name },
        })}
      >
        <EnhancedImg picture={getWeaponPicture(w.icon)} alt={w.name} class="wp-item-icon" />
        <div class="wp-item-meta">
          <div class="wp-item-top">
            <span class="ef-trunc wp-item-name">{w.name}</span>
            {#if isSig}
              <span class="ef-badge ef-badge--solid-accent">首推</span>
            {:else if isRec}
              <span class="ef-badge">推荐</span>
            {/if}
          </div>
          {#if statLine}
            <div class="wp-item-sub ef-trunc">{statLine}</div>
          {/if}
        </div>
        <span class="wp-item-rarity tabular-nums" style:color={rarityColorVar(w.rarity)}>
          {w.rarity}★
        </span>
      </div>
    {/snippet}
  </SearchablePicker>
</div>

<style>
  .wp-wrap { display: inline-flex; min-width: 0; }
  .wp-wrap--full { flex: 1; display: flex; }
  .wp-trigger {
    display: inline-flex; align-items: center; justify-content: space-between; gap: 0.375rem;
    min-height: 1.75rem; max-width: 100%; padding: 0 0.5rem;
    border-radius: 4px; border: 1px solid var(--border); background: var(--surface-raised);
    color: var(--ink); font-size: 0.75rem;
  }
  .wp-trigger--subtle { background: var(--surface-subtle); }
  .wp-trigger.is-full { width: 100%; }
  .wp-trigger.is-compact { gap: 0.25rem; padding: 0 0.375rem; }
  .wp-trigger.is-borderless { border: 0; background: transparent; }
  .wp-trigger:hover:not(.is-borderless) { border-color: var(--border-strong); }
  .wp-trigger-inner { display: flex; align-items: center; gap: 0.375rem; min-width: 0; }
  :global(.wp-trigger-icon) { width: 1.125rem; height: 1.125rem; flex-shrink: 0; object-fit: contain; }
  .wp-name { font-weight: 600; }
  .wp-rarity { flex-shrink: 0; font-size: 0.6875rem; font-weight: 600; }
  .wp-chev { display: inline-flex; flex-shrink: 0; color: var(--ink-muted); transition: transform 0.14s ease; }
  .wp-chev.is-open { transform: rotate(180deg); }
  :global(.wp-popover) { --sp-width: 20rem; --sp-max-height: 360px; }
  .wp-item {
    display: flex; align-items: center; gap: 0.5rem; width: 100%;
    padding: 0.4rem 0.5rem; border-radius: 4px; color: var(--ink); font-size: 0.75rem;
  }
  .wp-item:hover { background: var(--surface-subtle); }
  .wp-item.is-active { background: var(--accent-bg); font-weight: 600; }
  :global(.wp-item-icon) {
    width: 1.75rem; height: 1.75rem; flex-shrink: 0; border-radius: 3px;
    background: var(--surface-subtle); object-fit: contain;
  }
  .wp-item-meta { flex: 1; min-width: 0; }
  .wp-item-top { display: flex; align-items: center; gap: 0.25rem; }
  .wp-item-name { font-weight: 600; }
  .wp-item-sub { margin-top: 2px; font-size: 0.65rem; font-weight: 400; color: var(--ink-muted); }
  .wp-item-rarity { width: 1.5rem; flex-shrink: 0; text-align: right; font-size: 0.6875rem; font-weight: 600; }
</style>
