<script lang="ts">
  import { Check, ChevronDown, Info, Lock, Sparkles } from "@lucide/svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import ResponsivePopover from "#lib/components/ui/ResponsivePopover.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import {
    formatPrebattlePotionEffects,
    formatTacticalItemRule,
    formatTacticalItemSummary,
    getCombatCatalog,
    PREBATTLE_POTION_CATEGORY_LABELS,
    type CombatPrebattlePotion,
    type CombatTacticalItem,
    type PrebattlePotionCategory,
  } from "#lib/domains/combat/catalog";
  import { CONSUMABLE_EDITOR_LABELS, CONSUMABLE_LABELS as labels } from "#lib/i18n/combat-consumables";
  import { combatStore } from "#lib/stores/combat.svelte";
  import { getItemPicture } from "#lib/utils/assets/items";
  import { rarityColorVar } from "#lib/utils/format";

  type Category = "all" | PrebattlePotionCategory;
  const categories: { value: Category; label: string }[] = [
    { value: "all", label: labels.allCategories },
    ...(Object.entries(PREBATTLE_POTION_CATEGORY_LABELS) as [PrebattlePotionCategory, string][])
      .map(([value, label]) => ({ value, label })),
  ];

  let { slotIndex }: { slotIndex: number } = $props();
  type ConsumableKind = "tactical" | "potion";
  let open = $state({ tactical: false, potion: false });
  let category = $state<Category>("all");

  const { tacticalItems, prebattlePotions } = getCombatCatalog();
  const auto = $derived(combatStore.state.autoConsumables);
  const equipped = $derived(combatStore.activeConsumablesBySlot[slotIndex]);
  const chargeReport = $derived(combatStore.activeSolution?.chargeBySlot.find((ch) => ch.slot === slotIndex));
  const filteredPotions = $derived(category === "all"
    ? prebattlePotions
    : prebattlePotions.filter((item) => item.category === category));

  function select(kind: ConsumableKind, id: string | null, locked: boolean) {
    open[kind] = false;
    if (kind === "tactical") combatStore.setSlotTacticalItem(slotIndex, id, locked);
    else combatStore.setSlotPrebattlePotion(slotIndex, id, locked);
  }
</script>

{#snippet itemFace(item: CombatTacticalItem | CombatPrebattlePotion)}
  <span class="ce-icon" style:--item-rarity={rarityColorVar(item.rarity)}>
    <EnhancedImg picture={getItemPicture(item.icon)} class="ce-img" />
  </span>
  <span class="ce-item-text">
    <strong>{item.name}</strong>
    <span class="ce-effects">
      {#each "category" in item ? formatPrebattlePotionEffects(item) : [formatTacticalItemSummary(item)] as effect (effect)}
        <small>{effect}</small>
      {/each}
    </span>
  </span>
{/snippet}

{#snippet potionFilters()}
  <div class="ce-filters">
    <SegmentedControl value={category} options={categories} ariaLabel={labels.filterCategories} onchange={(next) => (category = next)} />
  </div>
{/snippet}

{#snippet consumableRow(kind: ConsumableKind)}
  {const tactical = $derived(kind === "tactical")}
  {const copy = $derived(CONSUMABLE_EDITOR_LABELS[kind])}
  {const item = $derived(tactical ? equipped.tacticalItem : equipped.prebattlePotion)}
  {const source = $derived(tactical ? equipped.tacticalItemSource : equipped.prebattlePotionSource)}
  {const locked = $derived(source === "locked")}
  {const empty = $derived(auto ? (locked ? copy.lockedEmpty : copy.autoEmpty) : copy.empty)}
  {const emptySelected = $derived(!item && (!auto || locked))}
  {const toggleLabel = $derived(locked ? (auto ? copy.unlock : copy.clear) : copy.lock)}
  <div class="ce-field">
    <strong>{copy.label}</strong>
    <div class="ce-controls">
      <div class={["ce-box", locked && "is-locked", auto && !locked && "is-auto"]}>
        <ResponsivePopover
          bind:open={open[kind]}
          title={copy.label}
          showDesktopHeader={tactical}
          toolbar={tactical ? undefined : potionFilters}
          panelStyle={tactical ? "width: 19rem;" : "width: 22rem;"}
        >
          {#snippet trigger({ props })}
            <button {...props} type="button" class="ce-trigger" aria-label={`${copy.label} / ${item?.name ?? empty}`}>
              {#if item}{@render itemFace(item)}{:else}<span>{empty}</span>{/if}
              <ChevronDown size={13} class="ce-chevron" />
            </button>
          {/snippet}
          <div class="ce-options">
            {#if auto}
              <button type="button" class="ce-option is-auto" aria-pressed={!locked} onclick={() => select(kind, null, false)}>
                <span class="ce-option-label"><Sparkles size={13} />{labels.restoreAuto}</span>
                {#if !locked}<Check size={14} />{/if}
              </button>
            {/if}
            <button type="button" class="ce-option" aria-pressed={emptySelected} onclick={() => select(kind, null, auto)}>
              {auto ? copy.lockEmpty : copy.remove}
              {#if emptySelected}<Check size={14} />{/if}
            </button>
            {#each tactical ? tacticalItems : filteredPotions as option (option.id)}
              {const selected = $derived(locked && item?.id === option.id)}
              <button type="button" class="ce-option" aria-pressed={selected} onclick={() => select(kind, option.id, true)}>
                {@render itemFace(option)}
                {#if selected}<Check size={14} />{/if}
              </button>
            {/each}
          </div>
        </ResponsivePopover>
        {#if auto || item}
          <button
            type="button"
            class="ce-lock-toggle"
            aria-label={toggleLabel}
            title={toggleLabel}
            onclick={() => select(kind, locked ? null : item?.id ?? null, !locked)}
          >
            {#if locked}<Lock size={11} />{:else}<Sparkles size={11} />{/if}
          </button>
        {/if}
      </div>
      {#if !tactical && item}
        <button type="button" class="ef-btn ef-btn--sm ce-action" onclick={() => combatStore.applyPrebattlePotionToSquad(item.id)}>
          {labels.syncPotion}
        </button>
      {/if}
    </div>
    {#if tactical}
      {#if equipped.tacticalItem}
        <p class="ce-rule">{formatTacticalItemRule(equipped.tacticalItem)}</p>
      {/if}
      {#if chargeReport && !chargeReport.acceptsSpConvert}
        <p class="ce-warning"><Info size={13} class="ce-warning-icon" />{labels.ineligible}</p>
      {/if}
    {/if}
  </div>
{/snippet}

<div class="ce-editor">
  {@render consumableRow("tactical")}
  {@render consumableRow("potion")}
</div>

<style>
  .ce-editor { display: grid; gap: 0.55rem; }
  .ce-field { display: grid; min-width: 0; gap: 0.25rem; font-size: 0.75rem; }
  .ce-controls { display: flex; align-items: center; gap: 0.25rem; }
  .ce-trigger, .ce-option {
    display: flex; min-width: 0; align-items: center; gap: 0.4rem;
    min-height: 2rem; border: 1px solid var(--border); border-radius: 4px;
    padding: 0.25rem 0.45rem; font-size: 0.75rem; text-align: left; color: var(--ink);
  }
  .ce-box {
    display: flex; flex: 1; align-items: stretch; min-width: 0;
    border: 1px solid var(--border); border-radius: 4px; background: var(--surface-subtle);
  }
  .ce-box.is-auto { border-style: dashed; border-color: var(--auto-border); background: var(--auto-bg); }
  .ce-box.is-locked { border-color: var(--accent); background: var(--accent-bg); }
  .ce-trigger { flex: 1; border: 0; background: transparent; }
  .ce-lock-toggle {
    display: grid; flex: 0 0 2rem; place-items: center; padding: 0;
    border: 0; border-left: 1px solid color-mix(in srgb, var(--auto-border) 70%, transparent);
    border-radius: 0 3px 3px 0; background: transparent; color: var(--auto);
  }
  .is-locked .ce-lock-toggle { border-left-color: color-mix(in srgb, var(--accent) 55%, transparent); color: var(--ink); }
  .ce-trigger:hover, .ce-trigger[aria-expanded="true"], .ce-lock-toggle:hover { background: color-mix(in srgb, var(--ink) 6%, transparent); }
  .ce-trigger:focus-visible, .ce-lock-toggle:focus-visible { outline: 2px solid var(--ink); outline-offset: -2px; }
  .ce-action { flex-shrink: 0; min-height: 2rem; white-space: nowrap; }
  .ce-options { display: grid; gap: 2px; }
  .ce-option { width: 100%; justify-content: space-between; border-color: transparent; background: transparent; }
  .ce-option:hover { background: var(--surface-subtle); }
  .ce-option[aria-pressed="true"] { border-color: var(--accent); background: var(--accent-bg); }
  .ce-option.is-auto { color: var(--auto); }
  .ce-option.is-auto[aria-pressed="true"] { border-color: var(--auto-border); background: var(--auto-bg); }
  .ce-option-label { display: flex; align-items: center; gap: 0.4rem; }
  .ce-icon {
    display: grid; width: 1.75rem; height: 1.75rem; flex-shrink: 0; place-items: center;
    overflow: hidden; border-radius: 3px; border-bottom: 2px solid var(--item-rarity);
    background: var(--surface-subtle);
  }
  .ce-icon :global(.ce-img) { display: block; width: 1.5rem; height: 1.5rem; object-fit: contain; }
  .ce-item-text { display: grid; flex: 1; min-width: 0; gap: 2px; }
  .ce-effects { display: flex; flex-wrap: wrap; gap: 2px 0.25rem; }
  .ce-effects small { border-radius: 3px; background: var(--surface); padding: 0 0.25rem; color: var(--ink-secondary); }
  .ce-filters :global(.seg-item) { padding-inline: 0.32rem; }
  :global(.ce-chevron) { margin-left: auto; flex-shrink: 0; color: var(--ink-muted); }
  .ce-rule, .ce-warning { margin: 0; font-size: 0.6875rem; color: var(--ink-secondary); }
  .ce-warning { display: flex; align-items: flex-start; gap: 0.3rem; color: var(--warn); }
  :global(.ce-warning-icon) { flex-shrink: 0; margin-top: 1px; }
</style>
